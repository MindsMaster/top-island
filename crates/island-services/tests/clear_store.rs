use std::sync::mpsc::channel;
use std::time::Duration;

use island_services::dispatch::{self, Leave};
use island_services::persist;
use island_state::Command;
use island_windows::banner;
use winreg::enums::HKEY_CURRENT_USER;
use winreg::RegKey;

const AUMID: &str = "top-island-test";

#[test]
fn clearing_the_store_leaves_nothing_behind() {
    let data = std::env::temp_dir().join(format!("top-island-clear-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&data);
    std::env::set_var("APPDATA", &data);
    banner::set_banner(AUMID, Some(0)).unwrap();
    persist::set("clips", serde_json::json!(["secret"])).unwrap();
    persist::set("notifySuppressedApps", serde_json::json!({ AUMID: -1 })).unwrap();
    let dir = data.join("top-island");
    assert!(dir.join("store.json.bak").exists());
    std::fs::write(dir.join("wechat.key"), b"key").unwrap();
    std::fs::create_dir(dir.join("watchdog")).unwrap();
    std::fs::write(dir.join("watchdog/hang-1.dmp"), b"secret").unwrap();

    let (tx, rx) = channel();
    dispatch::run(Command::ClearStore, move |leave| tx.send(leave).unwrap());
    assert_eq!(rx.recv_timeout(Duration::from_secs(5)), Ok(Leave::Restart));
    assert_eq!(banner::get_banner(AUMID).unwrap(), None);
    let left: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert_eq!(left, ["store.json"]);
    assert_eq!(std::fs::read(dir.join("store.json")).unwrap(), b"{}");

    let settings = r"Software\Microsoft\Windows\CurrentVersion\Notifications\Settings";
    RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey(settings)
        .and_then(|k| k.delete_subkey(AUMID))
        .unwrap();
    std::fs::remove_dir_all(&data).unwrap();
}
