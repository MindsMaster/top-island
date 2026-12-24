use windows::core::HSTRING;
use windows::Win32::Foundation::{LPARAM, WPARAM};
use windows::Win32::UI::Shell::THBN_CLICKED;
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowExW, GetWindowThreadProcessId, PostMessageW, WM_COMMAND,
};

use crate::smtc::process_exe_matches;

/// 按任务栏缩略图按钮 exe 不带后缀
pub fn press(exe: &str, class: &str, id: u16) -> bool {
    let class = HSTRING::from(class);
    let mut last = None;
    while let Ok(hwnd) = unsafe { FindWindowExW(None, last, &class, None) } {
        let mut pid = 0u32;
        unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
        if process_exe_matches(pid, exe) {
            let press = WPARAM((THBN_CLICKED as usize) << 16 | usize::from(id));
            return unsafe { PostMessageW(Some(hwnd), WM_COMMAND, press, LPARAM(0)) }.is_ok();
        }
        last = Some(hwnd);
    }
    false
}
