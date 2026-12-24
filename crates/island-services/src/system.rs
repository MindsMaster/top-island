use std::path::Path;

use island_state::message::Display;
use windows::core::{w, HSTRING, PCWSTR};
use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
use windows::Win32::UI::Shell::{AssocIsDangerous, ShellExecuteW};
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

use crate::error::{AppError, AppResult};
use crate::notify::strip_file_scheme;
use crate::paths;

/// 点开会运行代码的类型
const PROGRAMS: [&str; 41] = [
    "appinstaller",
    "application",
    "appref-ms",
    "appx",
    "appxbundle",
    "bat",
    "chm",
    "cmd",
    "com",
    "cpl",
    "diagcab",
    "exe",
    "gadget",
    "hta",
    "inf",
    "jar",
    "js",
    "jse",
    "library-ms",
    "lnk",
    "msc",
    "msi",
    "msix",
    "msixbundle",
    "msp",
    "pif",
    "ps1",
    "py",
    "pyw",
    "reg",
    "scf",
    "scr",
    "search-ms",
    "settingcontent-ms",
    "sh",
    "url",
    "vbe",
    "vbs",
    "wsf",
    "wsh",
    "xll",
];

#[derive(Debug, PartialEq, Eq)]
enum Target {
    Web,
    File(String),
    Denied,
}

impl Target {
    fn of(address: &str) -> Self {
        let lower = address.to_ascii_lowercase();
        if ["https://", "http://", "mailto:"]
            .iter()
            .any(|scheme| lower.starts_with(scheme))
        {
            return Self::Web;
        }
        // 剪贴板来的 file 地址多半没编码
        let raw = lower
            .starts_with("file://")
            .then(|| address[7..].trim_start_matches('/'));
        let path = match raw {
            Some(raw) if Path::new(raw).exists() => raw.to_owned(),
            Some(_) => strip_file_scheme(address),
            None => address.to_owned(),
        };
        let path = path.trim().replace('/', "\\");
        // 盘符以外的冒号是备用数据流
        match path.as_bytes() {
            [drive, b':', b'\\', rest @ ..]
                if drive.is_ascii_alphabetic() && !rest.contains(&b':') =>
            {
                Self::File(path)
            }
            _ => Self::Denied,
        }
    }
}

fn is_program(path: &str) -> bool {
    // 系统打开时忽略末尾的点和空格
    let Some((_, extension)) = path.trim_end_matches(['.', ' ']).rsplit_once('.') else {
        return false;
    };
    let extension = extension.to_ascii_lowercase();
    PROGRAMS.contains(&extension.as_str())
        || unsafe { AssocIsDangerous(&HSTRING::from(format!(".{extension}"))) }.as_bool()
}

/// 程序和脚本只选中不运行
pub fn open_external(address: &str) -> AppResult<()> {
    match Target::of(address) {
        Target::Web => open(address, None),
        Target::File(path) if !Path::new(&path).exists() => {
            Err(AppError::new("error.not_found: 文件不存在"))
        }
        Target::File(path) if is_program(&path) && !Path::new(&path).is_dir() => {
            open("explorer.exe", Some(&format!("/select,\"{path}\"")))
        }
        Target::File(path) => open(&path, None),
        Target::Denied => Err(AppError::new("error.denied: 不允许打开的地址")),
    }
}

pub fn reveal_data_dir() -> AppResult<()> {
    open(&paths::data_dir()?.to_string_lossy(), None)
}

/// 点通知回到来源应用
pub fn activate(aumid: &str, launch: &str, kind: &str) -> AppResult<()> {
    // 微信无系统激活器 走协议唤起
    if aumid == "wechat" {
        return open("weixin://", None);
    }
    if island_windows::activate::activate_toast(aumid, launch, kind) == "failed" {
        return Err(AppError::new(format!("error.io: 唤起 {aumid} 失败")));
    }
    Ok(())
}

pub fn displays() -> Vec<Display> {
    let labels = island_windows::displays::monitor_friendly_names();
    island_windows::overlay::displays()
        .into_iter()
        .map(|d| Display {
            label: labels.get(&d.name).unwrap_or(&d.name).clone(),
            primary: d.primary,
            id: d.name,
        })
        .collect()
}

fn open(target: &str, args: Option<&str>) -> AppResult<()> {
    let args = args.map(HSTRING::from);
    let done = unsafe {
        // ShellExecute 可能转交 COM 扩展
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        ShellExecuteW(
            None,
            w!("open"),
            &HSTRING::from(target),
            args.as_ref().map_or(PCWSTR::null(), |a| PCWSTR(a.as_ptr())),
            None,
            SW_SHOWNORMAL,
        )
    };
    // 不大于 32 即失败
    if done.0 as isize <= 32 {
        return Err(AppError::new(format!(
            "error.io: 打开失败 {}",
            done.0 as isize
        )));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn web_and_local_addresses_pass() {
        for web in ["https://a.b", "HTTP://a.b", "mailto:me@a.b"] {
            assert_eq!(Target::of(web), Target::Web, "{web}");
        }
        for (address, path) in [
            (r"C:\a b.txt", r"C:\a b.txt"),
            ("d:/a/b.pdf", r"d:\a\b.pdf"),
            (r"file:///C:\a.txt", r"C:\a.txt"),
            ("file:///C:/a%20b.txt", r"C:\a b.txt"),
        ] {
            assert_eq!(Target::of(address), Target::File(path.into()), "{address}");
        }
    }

    #[test]
    fn other_addresses_are_denied() {
        for address in [
            "",
            "/a.txt",
            "你好",
            "tel:123",
            "javascript:alert(1)",
            "ms-settings:",
            r"\\host\share\a.txt",
            "file://host/share/a.txt",
            "file:///你好",
            "C:a.txt",
            r"C:\a.exe::$DATA",
        ] {
            assert_eq!(Target::of(address), Target::Denied, "{address}");
        }
    }

    #[test]
    fn existing_file_address_is_not_decoded_twice() {
        let file = std::env::temp_dir().join("top-island-100%25.txt");
        std::fs::write(&file, "").unwrap();
        let path = file.to_string_lossy().into_owned();
        assert_eq!(
            Target::of(&format!("file:///{path}")),
            Target::File(path.clone())
        );
        std::fs::remove_file(&file).ok();
    }

    #[test]
    fn missing_file_is_told_without_its_path() {
        let e = open_external(r"C:\top-island-none\私人.txt").unwrap_err();
        assert_eq!(e.to_string(), "error.not_found: 文件不存在");
    }

    #[test]
    fn programs_and_scripts_are_recognized() {
        for path in [
            r"C:\a.exe",
            r"C:\a.BAT",
            r"C:\a.txt.lnk",
            r"C:\a.exe.",
            r"C:\a.exe . ",
            r"C:\a.ps1",
            r"C:\a.msi",
        ] {
            assert!(is_program(path), "{path}");
        }
        for path in [r"C:\a.txt", r"C:\exe", r"C:\a.exe.png", r"C:\a.exe\b"] {
            assert!(!is_program(path), "{path}");
        }
    }
}
