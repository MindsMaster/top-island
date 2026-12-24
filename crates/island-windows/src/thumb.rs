use windows::core::{HSTRING, PWSTR};
use windows::Win32::Foundation::{CloseHandle, LPARAM, WPARAM};
use windows::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::Shell::THBN_CLICKED;
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowExW, GetWindowThreadProcessId, PostMessageW, WM_COMMAND,
};

/// 按任务栏缩略图按钮
pub fn press(exe: &str, class: &str, id: u16) -> bool {
    let class = HSTRING::from(class);
    let mut last = None;
    while let Ok(hwnd) = unsafe { FindWindowExW(None, last, &class, None) } {
        let mut pid = 0u32;
        unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
        if exe_of(pid).is_some_and(|name| name.eq_ignore_ascii_case(exe)) {
            let press = WPARAM((THBN_CLICKED as usize) << 16 | usize::from(id));
            return unsafe { PostMessageW(Some(hwnd), WM_COMMAND, press, LPARAM(0)) }.is_ok();
        }
        last = Some(hwnd);
    }
    false
}

fn exe_of(pid: u32) -> Option<String> {
    let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }.ok()?;
    let mut buf = [0u16; 1024];
    let mut len = buf.len() as u32;
    let name = PWSTR(buf.as_mut_ptr());
    let read = unsafe { QueryFullProcessImageNameW(handle, PROCESS_NAME_WIN32, name, &mut len) };
    let _ = unsafe { CloseHandle(handle) };
    read.ok()?;
    let full = String::from_utf16_lossy(&buf[..len as usize]);
    full.rsplit('\\').next().map(str::to_owned)
}
