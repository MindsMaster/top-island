use std::cell::{Cell, RefCell};

use windows::core::{Result, BOOL};
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{
    DwmSetWindowAttribute, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DONOTROUND,
};
use windows::Win32::Graphics::Gdi::{
    EnumDisplayMonitors, GetMonitorInfoW, MonitorFromWindow, HDC, HMONITOR, MONITORINFO,
    MONITORINFOEXW, MONITOR_DEFAULTTONEAREST,
};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, GetDpiForWindow, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::*;

use crate::Rect;

const SUBCLASS: usize = 1;

thread_local! {
    static ON_LAYOUT: RefCell<Option<Box<dyn Fn()>>> = const { RefCell::new(None) };
    static DPI: Cell<u32> = const { Cell::new(96) };
    static PANEL: Cell<Panel> = const { Cell::new(Panel { size: (0.0, 0.0), scale: 100.0 }) };
}

/// 逻辑宽高与设置里的大小百分比
#[derive(Debug, Clone, Copy)]
pub struct Panel {
    pub size: (f32, f32),
    pub scale: f64,
}

impl Panel {
    fn fit(self, dpi: u32, at: RECT) -> (u32, RECT) {
        let dpi = (f64::from(dpi) * self.scale / 100.0).round() as u32;
        let long = |v: f32| (v * dpi as f32 / 96.0).round() as i32;
        let rect = RECT {
            right: at.left + long(self.size.0),
            bottom: at.top + long(self.size.1),
            ..at
        };
        (dpi, rect)
    }
}

#[derive(Debug, Clone)]
pub struct Display {
    pub name: String,
    pub primary: bool,
    pub area: Rect,
    pub dpi: u32,
}

/// 须在窗口线程 GPUI 借用之外 随后续 place 生效
pub fn attach(hwnd: isize, on_layout: impl Fn() + 'static) -> Result<()> {
    let hwnd = HWND(hwnd as *mut _);
    ON_LAYOUT.set(Some(Box::new(on_layout)));
    unsafe {
        DPI.set(GetDpiForWindow(hwnd));
        strip(hwnd);
        let extra = WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW;
        let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex | extra.0 as isize);
        // 分层窗口未设透明度前不显示
        SetLayeredWindowAttributes(hwnd, COLORREF(0), 255, LWA_ALPHA)?;
        SetWindowSubclass(hwnd, Some(subclass), SUBCLASS, 0).ok()
    }
}

/// 随后续摆放生效
unsafe fn strip(hwnd: HWND) {
    let corner = DWMWCP_DONOTROUND;
    unsafe {
        let visible = GetWindowLongPtrW(hwnd, GWL_STYLE) & WS_VISIBLE.0 as isize;
        let style = (WS_POPUP | WS_CLIPSIBLINGS).0 as isize | visible;
        SetWindowLongPtrW(hwnd, GWL_STYLE, style);
        let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) & !(WS_EX_WINDOWEDGE.0 as isize);
        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex);
        // Win10 无此属性
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            (&raw const corner).cast(),
            std::mem::size_of_val(&corner) as u32,
        );
    }
}

unsafe extern "system" fn subclass(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _id: usize,
    _data: usize,
) -> LRESULT {
    if msg == WM_MOUSEACTIVATE {
        return LRESULT(MA_NOACTIVATE as isize);
    }
    if msg == WM_DPICHANGED {
        DPI.set((wparam.0 & 0xffff) as u32);
    }
    let result = unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) };
    if matches!(msg, WM_DPICHANGED | WM_DISPLAYCHANGE | WM_SETTINGCHANGE) {
        ON_LAYOUT.with_borrow(|f| {
            if let Some(f) = f {
                f();
            }
        });
    }
    result
}

/// 系统只给屏的缩放 须补大小百分比
unsafe extern "system" fn panel_subclass(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    id: usize,
    _data: usize,
) -> LRESULT {
    unsafe {
        match msg {
            WM_DPICHANGED => {
                // SAFETY: 消息处理期间矩形有效
                let at = *(lparam.0 as *const RECT);
                let (dpi, rect) = PANEL.get().fit((wparam.0 & 0xffff) as u32, at);
                let rect = LPARAM(&raw const rect as isize);
                DefSubclassProc(hwnd, msg, both(dpi), rect)
            }
            WM_NCDESTROY => {
                let _ = RemoveWindowSubclass(hwnd, Some(panel_subclass), id);
                DefSubclassProc(hwnd, msg, wparam, lparam)
            }
            _ => DefSubclassProc(hwnd, msg, wparam, lparam),
        }
    }
}

/// 顶边居中 宽高为逻辑像素
fn frame(display: &Display, (width, height): (f32, f32), top: f32) -> RECT {
    let scale = display.dpi as f32 / 96.0;
    let [w, h, top] = [width, height, top].map(|v| (v * scale).round() as i32);
    let left = display.area.left + (display.area.right - display.area.left - w) / 2;
    let top = display.area.top + top;
    RECT {
        left,
        top,
        right: left + w,
        bottom: top + h,
    }
}

fn set_frame(hwnd: HWND, rect: RECT) -> Result<()> {
    let (w, h) = (rect.right - rect.left, rect.bottom - rect.top);
    let flags = SWP_NOACTIVATE | SWP_FRAMECHANGED;
    unsafe { SetWindowPos(hwnd, Some(HWND_TOPMOST), rect.left, rect.top, w, h, flags) }
}

fn both(dpi: u32) -> WPARAM {
    WPARAM((dpi | dpi << 16) as usize)
}

/// GPUI 只从这条消息得知缩放
fn set_dpi(hwnd: HWND, dpi: u32, rect: RECT) {
    let rect = LPARAM(&raw const rect as isize);
    unsafe { SendMessageW(hwnd, WM_DPICHANGED, Some(both(dpi)), Some(rect)) };
}

/// 摆岛 不可在 GPUI 借用期间调用
pub fn place(hwnd: isize, display: &Display, size: (f32, f32)) -> Result<()> {
    let hwnd = HWND(hwnd as *mut _);
    let rect = frame(display, size, 0.0);
    set_frame(hwnd, rect)?;
    if DPI.get() != display.dpi {
        set_dpi(hwnd, display.dpi, rect);
    }
    Ok(())
}

/// 摆设置窗 不可在 GPUI 借用期间调用
pub fn place_panel(hwnd: isize, display: &Display, panel: Panel, top: f32) -> Result<()> {
    let window = HWND(hwnd as *mut _);
    PANEL.set(panel);
    unsafe {
        strip(window);
        SetWindowSubclass(window, Some(panel_subclass), SUBCLASS, 0).ok()?;
    }
    set_frame(window, frame(display, panel.size, top))?;
    fit_panel(hwnd, panel)
}

/// 只收回这次长出屏幕的部分
fn pull_in(old: RECT, new: RECT, screen: RECT) -> RECT {
    let shift = |old_end: i32, new: (i32, i32), screen: (i32, i32)| {
        let grown = (new.1 - old_end).max(0);
        let over = (new.1 - screen.1).clamp(0, grown);
        over.min((new.0 - screen.0).max(0))
    };
    let x = shift(
        old.right,
        (new.left, new.right),
        (screen.left, screen.right),
    );
    let y = shift(
        old.bottom,
        (new.top, new.bottom),
        (screen.top, screen.bottom),
    );
    RECT {
        left: new.left - x,
        top: new.top - y,
        right: new.right - x,
        bottom: new.bottom - y,
    }
}

/// 不可在 GPUI 借用期间调用
pub fn fit_panel(hwnd: isize, panel: Panel) -> Result<()> {
    let hwnd = HWND(hwnd as *mut _);
    PANEL.set(panel);
    let mut old = RECT::default();
    let mut info = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    let dpi = unsafe {
        GetWindowRect(hwnd, &mut old)?;
        let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
        GetMonitorInfoW(monitor, &mut info).ok()?;
        GetDpiForWindow(hwnd)
    };
    let rect = pull_in(old, panel.fit(dpi, old).1, info.rcMonitor);
    // 岛重摆后会盖住设置窗
    set_frame(hwnd, rect)?;
    set_dpi(hwnd, dpi, rect);
    Ok(())
}

/// 焦点还给原来的窗口 不可在 GPUI 借用期间调用
pub fn give_back_focus(hwnd: isize) {
    unsafe {
        if GetForegroundWindow() == HWND(hwnd as *mut _)
            && !SetForegroundWindow(crate::input::front()).as_bool()
        {
            // 原窗口已关闭
            let _ = SetForegroundWindow(GetShellWindow());
        }
    }
}

pub fn set_click_through(hwnd: isize, on: bool) {
    let hwnd = HWND(hwnd as *mut _);
    unsafe {
        let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        let flag = WS_EX_TRANSPARENT.0 as isize;
        let next = if on { ex | flag } else { ex & !flag };
        if next != ex {
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, next);
        }
    }
}

pub fn set_shown(hwnd: isize, on: bool) {
    let hwnd = HWND(hwnd as *mut _);
    unsafe {
        if IsWindowVisible(hwnd).as_bool() != on {
            let _ = ShowWindow(hwnd, if on { SW_SHOWNA } else { SW_HIDE });
        }
    }
}

/// 逻辑矩形转屏幕物理坐标
pub fn to_screen(hwnd: isize, x: f32, y: f32, width: f32, height: f32) -> Result<Rect> {
    let mut origin = RECT::default();
    unsafe { GetWindowRect(HWND(hwnd as *mut _), &mut origin)? };
    let scale = DPI.get() as f32 / 96.0;
    let at = |base: i32, v: f32| base + (v * scale).round() as i32;
    Ok(Rect {
        left: at(origin.left, x),
        top: at(origin.top, y),
        right: at(origin.left, x + width),
        bottom: at(origin.top, y + height),
    })
}

/// 光标在窗口里的位置
pub fn pointer(hwnd: isize) -> Option<(f32, f32)> {
    let (mut origin, mut at) = (RECT::default(), POINT::default());
    unsafe {
        GetWindowRect(HWND(hwnd as *mut _), &mut origin).ok()?;
        GetCursorPos(&mut at).ok()?;
    }
    let scale = DPI.get() as f32 / 96.0;
    let within = |v: i32, base: i32| (v - base) as f32 / scale;
    Some((within(at.x, origin.left), within(at.y, origin.top)))
}

pub fn displays() -> Vec<Display> {
    unsafe extern "system" fn each(monitor: HMONITOR, _: HDC, _: *mut RECT, list: LPARAM) -> BOOL {
        // SAFETY: 指针来自下方调用 枚举期间有效
        let list = unsafe { &mut *(list.0 as *mut Vec<Display>) };
        let mut info = MONITORINFOEXW::default();
        info.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
        let (mut dpi, mut dpi_y) = (96, 96);
        unsafe {
            if GetMonitorInfoW(monitor, (&raw mut info).cast::<MONITORINFO>()).as_bool() {
                let _ = GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut dpi_y);
                let area = info.monitorInfo.rcMonitor;
                let end = info.szDevice.iter().position(|c| *c == 0);
                let name = &info.szDevice[..end.unwrap_or(info.szDevice.len())];
                list.push(Display {
                    name: String::from_utf16_lossy(name),
                    primary: info.monitorInfo.dwFlags & MONITORINFOF_PRIMARY != 0,
                    area: Rect {
                        left: area.left,
                        top: area.top,
                        right: area.right,
                        bottom: area.bottom,
                    },
                    dpi,
                });
            }
        }
        true.into()
    }

    let mut list: Vec<Display> = Vec::new();
    unsafe {
        let _ = EnumDisplayMonitors(None, None, Some(each), LPARAM(&raw mut list as isize));
    }
    list
}

/// 系统是否允许动画
pub fn animated() -> bool {
    let mut on = BOOL(1);
    let get = SPI_GETCLIENTAREAANIMATION;
    let none = SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0);
    let _ = unsafe { SystemParametersInfoW(get, 0, Some((&raw mut on).cast()), none) };
    on.as_bool()
}

/// 滚轮一格的行数
pub fn wheel_lines() -> u32 {
    let mut lines = 3u32;
    let get = SPI_GETWHEELSCROLLLINES;
    let none = SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0);
    let _ = unsafe { SystemParametersInfoW(get, 0, Some((&raw mut lines).cast()), none) };
    // 设为按屏滚动时是全一
    if (1..=100).contains(&lines) {
        lines
    } else {
        3
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn panel_keeps_its_scale_on_another_screen() {
        let panel = Panel {
            size: (720.0, 480.0),
            scale: 125.0,
        };
        let at = |left, top, right, bottom| RECT {
            left,
            top,
            right,
            bottom,
        };
        let suggested = at(-900, 40, 899, 1241);
        assert_eq!(panel.fit(192, suggested), (240, at(-900, 40, 900, 1240)));
        assert_eq!(panel.fit(96, suggested), (120, at(-900, 40, 0, 640)));
    }

    #[test]
    fn growing_panel_stays_on_its_screen() {
        let at = |left, top, right, bottom| RECT {
            left,
            top,
            right,
            bottom,
        };
        let screen = at(-1920, 0, 0, 1080);
        let middle = at(-1300, 100, -700, 500);
        assert_eq!(
            pull_in(middle, at(-1300, 100, -500, 600), screen),
            at(-1300, 100, -500, 600)
        );
        let corner = at(-600, 680, 0, 1080);
        assert_eq!(
            pull_in(corner, at(-600, 680, 200, 1200), screen),
            at(-800, 560, 0, 1080)
        );
        assert_eq!(
            pull_in(corner, at(-600, 680, 2400, 2180), screen),
            at(-1920, 0, 1080, 1500)
        );
    }

    #[test]
    fn panel_dragged_past_the_edge_is_left_there() {
        let at = |left, right| RECT {
            left,
            top: 0,
            right,
            bottom: 100,
        };
        let screen = at(0, 1920);
        let out = at(1800, 2400);
        assert_eq!(pull_in(out, out, screen), out);
        assert_eq!(pull_in(out, at(1800, 2200), screen), at(1800, 2200));
        assert_eq!(pull_in(out, at(1800, 2500), screen), at(1700, 2400));
        let left = at(-300, 300);
        assert_eq!(pull_in(left, at(-300, 400), screen), at(-300, 400));
    }
}
