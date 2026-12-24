use std::cell::Cell;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Once;

use windows::core::BOOL;
use windows::Win32::Foundation::{HWND, LPARAM, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{
    DwmGetWindowAttribute, DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS, DWMWINDOWATTRIBUTE,
};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST,
};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Accessibility::{SetWinEventHook, UnhookWinEvent, HWINEVENTHOOK};
use windows::Win32::UI::Shell::{SHQueryUserNotificationState, QUNS_RUNNING_D3D_FULL_SCREEN};
use windows::Win32::UI::WindowsAndMessaging::*;

const SETTLE_MS: u32 = 150;
const RECHECK: u32 = WM_APP;

static WATCHER: AtomicU32 = AtomicU32::new(0);

/// 桌面 任务视图与 Alt+Tab
const SHELL_CLASSES: [&str; 5] = [
    "Progman",
    "WorkerW",
    "XamlExplorerHostIslandWindow",
    "MultitaskingViewFrame",
    "ForegroundStaging",
];

thread_local! {
    static TIMER: Cell<usize> = const { Cell::new(0) };
}

pub fn start_watch(island: isize, on_change: impl Fn(bool) + Send + 'static) {
    static START: Once = Once::new();
    START.call_once(|| {
        if let Err(e) = std::thread::Builder::new()
            .name("fullscreen-watch".into())
            .spawn(move || watch_loop(island, on_change))
        {
            eprintln!("[fullscreen] 监听线程启动失败: {e}");
        }
    });
}

/// 岛换屏后没有窗口事件
pub fn recheck() {
    let watcher = WATCHER.load(Ordering::Relaxed);
    if watcher != 0 {
        let _ = unsafe { PostThreadMessageW(watcher, RECHECK, WPARAM(0), LPARAM(0)) };
    }
}

fn watch_loop(island: isize, on_change: impl Fn(bool)) {
    let island = HWND(island as *mut _);
    let mut full = HWND::default();
    let mut watched = 0;
    let mut moves = HWINEVENTHOOK::default();
    let mut last = false;
    unsafe {
        let focus = hook(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND, 0, 0);
        if focus.is_invalid() {
            eprintln!("[fullscreen] 注册前台窗口监听失败");
            return;
        }
        crate::input::foreground_changed(GetForegroundWindow());
        WATCHER.store(GetCurrentThreadId(), Ordering::Relaxed);
        schedule();
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).into() {
            if msg.message == RECHECK {
                schedule();
                continue;
            }
            if msg.message != WM_TIMER {
                DispatchMessageW(&msg);
                continue;
            }
            let _ = KillTimer(None, TIMER.replace(0));
            let front = GetForegroundWindow();
            // 焦点去了别处 全屏窗口可能还在
            if !is_elsewhere(front, island) {
                full = front;
            }
            if !is_fullscreen(full, island) {
                full = HWND::default();
            }
            let on = !full.is_invalid();

            let mut pid = 0;
            let thread = GetWindowThreadProcessId(if on { full } else { front }, Some(&mut pid));
            if thread != watched {
                watched = thread;
                if !moves.is_invalid() {
                    let _ = UnhookWinEvent(moves);
                }
                // 全局监听会收到每次光标移动
                moves = if thread == 0 {
                    HWINEVENTHOOK::default()
                } else {
                    hook(
                        EVENT_OBJECT_DESTROY,
                        EVENT_OBJECT_LOCATIONCHANGE,
                        pid,
                        thread,
                    )
                };
            }
            if on != last {
                last = on;
                on_change(on);
            }
        }
    }
}

unsafe fn hook(min: u32, max: u32, pid: u32, thread: u32) -> HWINEVENTHOOK {
    unsafe {
        SetWinEventHook(
            min,
            max,
            None,
            Some(on_event),
            pid,
            thread,
            WINEVENT_OUTOFCONTEXT,
        )
    }
}

unsafe extern "system" fn on_event(
    _hook: HWINEVENTHOOK,
    event: u32,
    hwnd: HWND,
    object: i32,
    _child: i32,
    _thread: u32,
    _time: u32,
) {
    let relevant = matches!(
        event,
        EVENT_SYSTEM_FOREGROUND
            | EVENT_OBJECT_DESTROY
            | EVENT_OBJECT_HIDE
            | EVENT_OBJECT_LOCATIONCHANGE
    );
    if relevant && object == OBJID_WINDOW.0 {
        if event == EVENT_SYSTEM_FOREGROUND {
            crate::input::foreground_changed(hwnd);
        }
        schedule();
    }
}

fn schedule() {
    if TIMER.get() == 0 {
        TIMER.set(unsafe { SetTimer(None, 0, SETTLE_MS, None) });
    }
}

fn is_elsewhere(hwnd: HWND, island: HWND) -> bool {
    unsafe {
        let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
        let mut class = [0u16; 64];
        let len = GetClassNameW(hwnd, &mut class) as usize;
        let class = String::from_utf16_lossy(&class[..len]);
        hwnd.is_invalid()
            || crate::input::is_ours(hwnd)
            || monitor != MonitorFromWindow(island, MONITOR_DEFAULTTONEAREST)
            || SHELL_CLASSES.contains(&class.as_str())
            // 截图遮罩多为工具窗口
            || GetWindowLongW(hwnd, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW.0 != 0
    }
}

fn is_fullscreen(hwnd: HWND, island: HWND) -> bool {
    unsafe {
        if hwnd.is_invalid()
            || !IsWindowVisible(hwnd).as_bool()
            || IsIconic(hwnd).as_bool()
            || is_cloaked(hwnd)
        {
            return false;
        }
        let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
        if monitor != MonitorFromWindow(island, MONITOR_DEFAULTTONEAREST) {
            return false;
        }
        if hwnd == GetForegroundWindow()
            && SHQueryUserNotificationState() == Ok(QUNS_RUNNING_D3D_FULL_SCREEN)
        {
            return true;
        }

        let mut info = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        let mut frame = RECT::default();
        if !GetMonitorInfoW(monitor, &mut info).as_bool()
            || !read(hwnd, DWMWA_EXTENDED_FRAME_BOUNDS, &mut frame)
        {
            return false;
        }
        let screen = info.rcMonitor;
        let covers = frame.left <= screen.left
            && frame.top <= screen.top
            && frame.right >= screen.right
            && frame.bottom >= screen.bottom;
        // 任务栏隐藏时 最大化也铺满
        let caption = GetWindowLongW(hwnd, GWL_STYLE) as u32 & WS_CAPTION.0 == WS_CAPTION.0;
        covers && !(info.rcWork == screen && caption)
    }
}

fn is_cloaked(hwnd: HWND) -> bool {
    let mut cloaked = BOOL::default();
    read(hwnd, DWMWA_CLOAKED, &mut cloaked) && cloaked.as_bool()
}

fn read<T>(hwnd: HWND, attribute: DWMWINDOWATTRIBUTE, out: &mut T) -> bool {
    unsafe {
        DwmGetWindowAttribute(
            hwnd,
            attribute,
            (out as *mut T).cast(),
            std::mem::size_of::<T>() as u32,
        )
        .is_ok()
    }
}
