/// 磁盘满时标准库的 eprintln 会 panic
#[macro_export]
macro_rules! eprintln {
    ($($arg:tt)*) => {{
        use std::io::Write as _;
        let _ = writeln!(std::io::stderr(), $($arg)*);
    }};
}

pub mod activate;
pub mod appid;
pub mod banner;
pub mod clipboard;
pub mod coreaudio;
pub mod dialog;
pub mod displays;
pub mod error;
pub mod fullscreen;
pub mod input;
pub mod overlay;
pub mod smtc;
pub mod thumb;
pub mod uptime;
pub mod wide;
pub mod wpn;

pub use error::{Result, WinError};
pub use input::{start_input, HoverChange, InputHandlers, Rect};

#[cfg(test)]
mod tests {
    use std::fs::File;
    use std::process::{Command, Stdio};

    #[test]
    fn unwritable_stderr_does_not_panic() {
        const CHILD: &str = "TOP_ISLAND_STDERR_CHILD";
        if std::env::var_os(CHILD).is_some() {
            eprintln!("lost");
            return;
        }
        let exe = std::env::current_exe().unwrap();
        let name = "tests::unwritable_stderr_does_not_panic";
        let status = Command::new(&exe)
            .args(["--exact", name, "--nocapture"])
            .env(CHILD, "1")
            .stdout(Stdio::null())
            // 只读句柄写入必失败
            .stderr(File::open(&exe).unwrap())
            .status()
            .unwrap();
        assert!(status.success(), "{status}");
    }
}
