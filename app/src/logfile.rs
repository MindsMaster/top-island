use std::fs::{File, OpenOptions};
use std::os::windows::io::IntoRawHandle;
use std::time::Duration;

use windows::Win32::Foundation::HANDLE;
use windows::Win32::System::Console::{SetStdHandle, STD_ERROR_HANDLE};

const LIMIT: u64 = 10 << 20;
const CHECK: Duration = Duration::from_secs(600);

struct Stderr;

impl log::Log for Stderr {
    fn enabled(&self, meta: &log::Metadata) -> bool {
        meta.level() <= log::Level::Warn
    }

    fn log(&self, record: &log::Record) {
        if self.enabled(record.metadata()) {
            let (level, target) = (record.level(), record.target());
            eprintln!("[{target}] {level} {}", record.args());
        }
    }

    fn flush(&self) {}
}

/// 接住各处的 eprintln
pub fn init() {
    // 清空数据时按此名删除 见 persist.rs
    let path = std::env::temp_dir().join("top-island.log");
    let _ = std::fs::rename(&path, path.with_extension("old.log"));
    // 须为追加 截断后才从头写
    if let Ok(file) = OpenOptions::new().create(true).append(true).open(&path) {
        let _ = unsafe { SetStdHandle(STD_ERROR_HANDLE, HANDLE(file.into_raw_handle())) };
        std::thread::spawn(move || loop {
            std::thread::sleep(CHECK);
            if path.metadata().is_ok_and(|meta| meta.len() > LIMIT) {
                let _ = File::create(&path);
            }
        });
    }
    if log::set_logger(&Stderr).is_ok() {
        log::set_max_level(log::LevelFilter::Warn);
    }
}
