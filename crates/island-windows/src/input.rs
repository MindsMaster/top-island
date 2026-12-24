use std::sync::atomic::{AtomicIsize, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Mutex, MutexGuard};

use windows::core::w;
use windows::Win32::Devices::HumanInterfaceDevice::{
    HID_USAGE_GENERIC_KEYBOARD, HID_USAGE_GENERIC_MOUSE, HID_USAGE_PAGE_GENERIC,
};
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::System::DataExchange::AddClipboardFormatListener;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::GetCurrentProcessId;
use windows::Win32::UI::Input::KeyboardAndMouse::VK_ESCAPE;
use windows::Win32::UI::Input::{
    GetRawInputData, RegisterRawInputDevices, HRAWINPUT, RAWINPUT, RAWINPUTDEVICE,
    RAWINPUTDEVICE_FLAGS, RAWINPUTHEADER, RIDEV_INPUTSINK, RIDEV_REMOVE, RID_INPUT,
    RIM_TYPEKEYBOARD, RIM_TYPEMOUSE,
};
use windows::Win32::UI::WindowsAndMessaging::*;

/// 五个鼠标键的按下
const PRESSED: u32 = RI_MOUSE_BUTTON_1_DOWN
    | RI_MOUSE_BUTTON_2_DOWN
    | RI_MOUSE_BUTTON_3_DOWN
    | RI_MOUSE_BUTTON_4_DOWN
    | RI_MOUSE_BUTTON_5_DOWN;

const WATCH_CHANGED: u32 = WM_APP;

const RECHECK: usize = 1;
const RECHECK_MS: u32 = 10;

/// 岛以外最近的前台窗口
static FRONT: AtomicIsize = AtomicIsize::new(0);

/// 物理像素 屏幕坐标
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl Rect {
    fn contains(&self, pt: POINT) -> bool {
        pt.x >= self.left && pt.x < self.right && pt.y >= self.top && pt.y < self.bottom
    }
}

#[derive(Default)]
pub struct InputHandlers {
    pub interactive_rect: Option<Rect>,
    pub on_hover: Option<Box<dyn Fn(HoverChange) + Send>>,
    pub on_outside: Option<Box<dyn Fn() + Send>>,
    pub on_clipboard: Option<Box<dyn Fn() + Send>>,
}

impl std::fmt::Debug for InputHandlers {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("InputHandlers")
            .field("interactive_rect", &self.interactive_rect)
            .field("on_hover", &self.on_hover.is_some())
            .field("on_outside", &self.on_outside.is_some())
            .field("on_clipboard", &self.on_clipboard.is_some())
            .finish()
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct HoverChange {
    pub interactive: bool,
    pub hover: bool,
}

struct HoverState {
    /// None 为全程可交互
    interactive: Option<Vec<Rect>>,
    hover: Option<Rect>,
    last: HoverChange,
    watching: bool,
    keyboard: bool,
    tx: Sender<HoverChange>,
    outside_tx: Option<Sender<()>>,
}

impl HoverState {
    fn at(&self, pt: POINT) -> HoverChange {
        let interactive = self
            .interactive
            .as_ref()
            .is_none_or(|rects| rects.iter().any(|r| r.contains(pt)));
        HoverChange {
            interactive,
            hover: self.hover.map_or(interactive, |r| r.contains(pt)),
        }
    }

    fn evaluate(&mut self, pt: POINT) {
        let now = self.at(pt);
        if now != self.last {
            self.last = now;
            let _ = self.tx.send(now);
        }
    }

    /// 自家窗口在前台时 Esc 由界面处理
    fn leaves(&self, input: &RAWINPUT, pt: POINT, ours: fn() -> bool) -> bool {
        // SAFETY: 联合体按 dwType 取
        unsafe {
            if input.header.dwType == RIM_TYPEMOUSE.0 {
                let flags = input.data.mouse.Anonymous.Anonymous.usButtonFlags;
                u32::from(flags) & PRESSED != 0 && !self.at(pt).interactive
            } else if input.header.dwType == RIM_TYPEKEYBOARD.0 {
                let key = input.data.keyboard;
                key.VKey == VK_ESCAPE.0 && key.Message == WM_KEYDOWN && !ours()
            } else {
                false
            }
        }
    }

    fn leave(&self) {
        if let Some(tx) = &self.outside_tx {
            let _ = tx.send(());
        }
    }
}

static HOVER: Mutex<Option<HoverState>> = Mutex::new(None);
static CLIPBOARD_TX: Mutex<Option<Sender<()>>> = Mutex::new(None);
static WINDOW: AtomicIsize = AtomicIsize::new(0);

fn lock_hover() -> MutexGuard<'static, Option<HoverState>> {
    HOVER.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn set_hover_rect(interactive: Option<Vec<Rect>>, hover: Option<Rect>) {
    if let Some(st) = lock_hover().as_mut() {
        st.interactive = interactive;
        st.hover = hover;
        st.evaluate(cursor_position());
    }
}

/// 须先报好展开后的矩形再打开
pub fn watch_outside(on: bool) {
    {
        let mut guard = lock_hover();
        let Some(st) = guard.as_mut() else {
            return;
        };
        if st.watching == on {
            return;
        }
        st.watching = on;
    }
    let hwnd = WINDOW.load(Ordering::SeqCst);
    if hwnd != 0 {
        let _ = unsafe {
            PostMessageW(
                Some(HWND(hwnd as *mut _)),
                WATCH_CHANGED,
                WPARAM(0),
                LPARAM(0),
            )
        };
    }
}

pub(crate) fn front() -> HWND {
    HWND(FRONT.load(Ordering::Relaxed) as *mut _)
}

pub(crate) fn is_ours(hwnd: HWND) -> bool {
    let mut pid = 0;
    unsafe {
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        pid == GetCurrentProcessId()
    }
}

pub(crate) fn foreground_changed(hwnd: HWND) {
    if is_ours(hwnd) {
        return;
    }
    FRONT.store(hwnd.0 as isize, Ordering::Relaxed);
    if let Some(st) = lock_hover().as_ref().filter(|st| st.watching) {
        st.leave();
    }
}

fn listen_keyboard(hwnd: HWND) {
    let on = {
        let mut guard = lock_hover();
        let Some(st) = guard.as_mut().filter(|st| st.keyboard != st.watching) else {
            return;
        };
        st.keyboard = st.watching;
        st.watching
    };
    // 注销时窗口句柄须为空
    let done = if on {
        register(HID_USAGE_GENERIC_KEYBOARD, RIDEV_INPUTSINK, hwnd)
    } else {
        register(HID_USAGE_GENERIC_KEYBOARD, RIDEV_REMOVE, HWND::default())
    };
    if let Err(e) = done {
        eprintln!("[input] 切换 Raw Input 键盘失败: {e}");
    }
}

fn register(usage: u16, flags: RAWINPUTDEVICE_FLAGS, hwnd: HWND) -> windows::core::Result<()> {
    let device = RAWINPUTDEVICE {
        usUsagePage: HID_USAGE_PAGE_GENERIC,
        usUsage: usage,
        dwFlags: flags,
        hwndTarget: hwnd,
    };
    unsafe { RegisterRawInputDevices(&[device], std::mem::size_of::<RAWINPUTDEVICE>() as u32) }
}

fn read_raw(lparam: LPARAM) -> Option<RAWINPUT> {
    let mut input = RAWINPUT::default();
    let mut size = std::mem::size_of::<RAWINPUT>() as u32;
    let read = unsafe {
        GetRawInputData(
            HRAWINPUT(lparam.0 as *mut _),
            RID_INPUT,
            Some((&raw mut input).cast()),
            &mut size,
            std::mem::size_of::<RAWINPUTHEADER>() as u32,
        )
    };
    (read != u32::MAX).then_some(input)
}

fn cursor_position() -> POINT {
    let mut pt = POINT::default();
    let _ = unsafe { GetCursorPos(&mut pt) };
    pt
}

/// 突发时只取最新
fn start_hover_dispatch(rx: Receiver<HoverChange>, on_change: Box<dyn Fn(HoverChange) + Send>) {
    std::thread::Builder::new()
        .name("island-hover".into())
        .spawn(move || {
            while let Ok(mut change) = rx.recv() {
                while let Ok(later) = rx.try_recv() {
                    change = later;
                }
                on_change(change);
            }
        })
        .expect("spawn island-hover");
}

fn start_dispatch(name: &str, on_signal: Box<dyn Fn() + Send>) -> Sender<()> {
    let (tx, rx) = channel::<()>();
    std::thread::Builder::new()
        .name(name.into())
        .spawn(move || {
            while rx.recv().is_ok() {
                while rx.try_recv().is_ok() {}
                on_signal();
            }
        })
        .expect("spawn input dispatch");
    tx
}

unsafe extern "system" fn input_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    unsafe {
        match msg {
            WM_INPUT => {
                if let Some(st) = lock_hover().as_mut() {
                    // Raw Input 给相对位移 命中判定读 GetCursorPos
                    let pt = cursor_position();
                    st.evaluate(pt);
                    let ours = || is_ours(GetForegroundWindow());
                    if st.watching && read_raw(lparam).is_some_and(|raw| st.leaves(&raw, pt, ours))
                    {
                        st.leave();
                    }
                }
                // 光标位置可能晚于这条消息更新
                SetTimer(Some(hwnd), RECHECK, RECHECK_MS, None);
                // WM_INPUT 必须交 DefWindowProc 清理
                DefWindowProcW(hwnd, msg, wparam, lparam)
            }
            WM_TIMER => {
                let _ = KillTimer(Some(hwnd), RECHECK);
                if let Some(st) = lock_hover().as_mut() {
                    st.evaluate(cursor_position());
                }
                LRESULT(0)
            }
            WATCH_CHANGED => {
                listen_keyboard(hwnd);
                LRESULT(0)
            }
            WM_CLIPBOARDUPDATE => {
                if let Ok(guard) = CLIPBOARD_TX.try_lock() {
                    if let Some(tx) = guard.as_ref() {
                        let _ = tx.send(());
                    }
                }
                LRESULT(0)
            }
            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }
}

pub fn start_input(handlers: InputHandlers) {
    let InputHandlers {
        interactive_rect,
        on_hover,
        on_outside,
        on_clipboard,
    } = handlers;
    let want_hover = if let (Some(rect), Some(on_hover)) = (interactive_rect, on_hover) {
        let (tx, rx) = channel::<HoverChange>();
        start_hover_dispatch(rx, on_hover);
        *lock_hover() = Some(HoverState {
            interactive: Some(vec![rect]),
            hover: None,
            last: HoverChange::default(),
            watching: false,
            keyboard: false,
            tx,
            outside_tx: on_outside.map(|cb| start_dispatch("island-outside", cb)),
        });
        true
    } else {
        false
    };
    let want_clip = if let Some(cb) = on_clipboard {
        *CLIPBOARD_TX.lock().unwrap_or_else(|e| e.into_inner()) =
            Some(start_dispatch("island-clip", cb));
        true
    } else {
        false
    };
    if !want_hover && !want_clip {
        return;
    }

    std::thread::Builder::new()
        .name("island-input".into())
        .spawn(move || unsafe {
            let hmod = GetModuleHandleW(None).expect("module handle");
            let hinst = HINSTANCE::from(hmod);
            let class = WNDCLASSEXW {
                cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                lpfnWndProc: Some(input_wnd_proc),
                hInstance: hinst,
                lpszClassName: w!("TopIslandInput"),
                ..Default::default()
            };
            RegisterClassExW(&class);
            let hwnd = CreateWindowExW(
                WINDOW_EX_STYLE::default(),
                w!("TopIslandInput"),
                w!(""),
                WINDOW_STYLE::default(),
                0,
                0,
                0,
                0,
                Some(HWND_MESSAGE),
                None,
                Some(hinst),
                None,
            )
            .expect("message window");

            // WH_MOUSE_LL 超时会被系统静默卸载
            if want_hover {
                if let Err(e) = register(HID_USAGE_GENERIC_MOUSE, RIDEV_INPUTSINK, hwnd) {
                    eprintln!("[input] 注册 Raw Input 鼠标失败，悬停不可用: {e}");
                }
                WINDOW.store(hwnd.0 as isize, Ordering::SeqCst);
                listen_keyboard(hwnd);
            }
            if want_clip {
                if let Err(e) = AddClipboardFormatListener(hwnd) {
                    eprintln!("[input] 注册剪贴板监听失败: {e}");
                }
            }

            let mut msg = MSG::default();
            while GetMessageW(&mut msg, None, 0, 0).into() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        })
        .expect("spawn island-input");
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn rect(left: i32, top: i32, right: i32, bottom: i32) -> Rect {
        Rect {
            left,
            top,
            right,
            bottom,
        }
    }

    fn state(interactive: Option<Vec<Rect>>, hover: Option<Rect>) -> HoverState {
        HoverState {
            interactive,
            hover,
            last: HoverChange::default(),
            watching: true,
            keyboard: true,
            tx: channel().0,
            outside_tx: None,
        }
    }

    fn at(x: i32, y: i32) -> POINT {
        POINT { x, y }
    }

    fn mouse(flags: u32) -> RAWINPUT {
        let mut input = RAWINPUT::default();
        input.header.dwType = RIM_TYPEMOUSE.0;
        input.data.mouse.Anonymous.Anonymous.usButtonFlags = flags as u16;
        input
    }

    fn key(vkey: u16, message: u32) -> RAWINPUT {
        let mut input = RAWINPUT::default();
        input.header.dwType = RIM_TYPEKEYBOARD.0;
        input.data.keyboard.VKey = vkey;
        input.data.keyboard.Message = message;
        input
    }

    /// 副屏在主屏左侧时坐标为负
    fn two_parts() -> HoverState {
        state(
            Some(vec![rect(-900, 10, -700, 50), rect(-1000, 58, -600, 400)]),
            None,
        )
    }

    #[test]
    fn gap_between_parts_is_outside() {
        let st = two_parts();
        let press = mouse(RI_MOUSE_BUTTON_1_DOWN);
        assert!(!st.leaves(&press, at(-800, 30), || false));
        assert!(!st.leaves(&press, at(-990, 60), || false));
        assert!(st.leaves(&press, at(-800, 54), || false));
        assert!(st.leaves(&press, at(-990, 30), || false));
        assert!(st.leaves(&press, at(800, 30), || false));
    }

    #[test]
    fn only_presses_count() {
        let st = two_parts();
        for down in [1, 4, 16, 64, 256] {
            assert!(st.leaves(&mouse(down), at(0, 0), || false), "{down}");
        }
        for other in [0, 2, 8, 32, 128, 512, RI_MOUSE_WHEEL, RI_MOUSE_HWHEEL] {
            assert!(!st.leaves(&mouse(other), at(0, 0), || false), "{other}");
        }
    }

    #[test]
    fn escape_is_the_only_key() {
        let st = two_parts();
        assert!(st.leaves(&key(VK_ESCAPE.0, WM_KEYDOWN), at(-800, 30), || false));
        assert!(!st.leaves(&key(VK_ESCAPE.0, WM_KEYUP), at(0, 0), || false));
        assert!(!st.leaves(&key(u16::from(b'A'), WM_KEYDOWN), at(0, 0), || false));
        assert!(!st.leaves(&key(VK_ESCAPE.0, WM_KEYDOWN), at(0, 0), || true));
    }

    #[test]
    fn whole_window_mode_has_no_outside() {
        let st = state(None, None);
        assert!(!st.leaves(&mouse(RI_MOUSE_BUTTON_1_DOWN), at(0, 0), || false));
        assert!(st.at(at(0, 0)).hover);
    }

    #[test]
    fn hover_defaults_to_the_clickable_parts() {
        let mut st = two_parts();
        assert!(st.at(at(-800, 30)).hover);
        st.hover = Some(rect(-1000, 0, -600, 400));
        let gap = st.at(at(-800, 54));
        assert!(gap.hover && !gap.interactive);
    }
}
