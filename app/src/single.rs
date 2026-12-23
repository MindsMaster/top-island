use std::process::Command;

use windows::core::{w, Owned};
use windows::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS, HANDLE};
use windows::Win32::System::Threading::{
    CreateEventW, CreateMutexW, SetEvent, WaitForSingleObject, INFINITE,
};

/// 持有期间别的岛起不来
pub struct Single(Owned<HANDLE>);

impl Single {
    /// 已有一座岛时叫它露出 自己返回 None
    pub fn claim() -> Option<Self> {
        unsafe {
            let made = CreateMutexW(None, false, w!("TopIslandInstance"));
            let taken = GetLastError() == ERROR_ALREADY_EXISTS;
            let mutex = Owned::new(made.ok()?);
            if taken {
                if let Ok(event) = CreateEventW(None, false, false, w!("TopIslandShow")) {
                    let _ = SetEvent(event);
                }
                return None;
            }
            Some(Self(mutex))
        }
    }

    pub fn on_second(&self, show: impl Fn() + Send + 'static) {
        std::thread::spawn(move || unsafe {
            let Ok(event) = CreateEventW(None, false, false, w!("TopIslandShow")) else {
                return;
            };
            while WaitForSingleObject(event, INFINITE).0 == 0 {
                show();
            }
        });
    }

    /// 先放手 新的一座才起得来
    pub fn restart(self) {
        drop(self.0);
        let exe = std::env::current_exe();
        if let Err(e) = exe.and_then(|exe| Command::new(exe).spawn()) {
            eprintln!("[app] 重启失败: {e}");
        }
    }
}
