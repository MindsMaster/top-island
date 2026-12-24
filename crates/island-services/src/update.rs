use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard};
use std::time::Duration;

use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use island_state::message::{Event, Update};
use minisign_verify::{PublicKey, Signature};
use semver::Version;
use serde::Deserialize;
use windows::core::{w, HSTRING};
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOW;

use crate::error::{AppError, AppResult};
use crate::net::agent;
use crate::{event, persist};

const VERSION: &str = env!("CARGO_PKG_VERSION");
const FEED_BASE: &str = "https://repo.azuramc.cc/repository/raw-public/top-island";
/// 与发布私钥成对 见 xtask keygen
const PUBKEY: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IDRGRjcxQjZFQTUzMTQzOUUKUldTZVF6R2xiaHYzVHlMMWVYbm4yOXV4Zk4zNDh4ak5VeHFQZWZMeEtHanpuRXhwMWFEZHNDblE=";
const PLATFORM: &str = "windows-x86_64";
const CHECK_INTERVAL: Duration = Duration::from_secs(3600);
const FEED_TIMEOUT: Duration = Duration::from_secs(20);
const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(30 * 60);
/// ureq 默认只读 10 MB
const PACKAGE_LIMIT: u64 = 256 * 1024 * 1024;
const LAST_CHECK_KEY: &str = "updateLastCheckDate";

static CHECKING: Mutex<()> = Mutex::new(());
static PENDING: Mutex<Option<Pending>> = Mutex::new(None);

struct Pending {
    version: String,
    bytes: Vec<u8>,
}

enum Outcome {
    Latest,
    Ready(String),
    Failed(AppError),
    /// 包已下载 验签不过
    Rejected(AppError),
}

#[derive(Deserialize)]
struct Feed {
    version: String,
    platforms: HashMap<String, Package>,
}

#[derive(Debug, PartialEq, Deserialize)]
struct Package {
    url: String,
    signature: String,
}

fn pending() -> MutexGuard<'static, Option<Pending>> {
    PENDING.lock().unwrap_or_else(|e| e.into_inner())
}

fn channel(version: &str) -> &'static str {
    if version.to_uppercase().ends_with("-SNAPSHOT") {
        "snapshot"
    } else {
        "latest"
    }
}

fn newer(feed: &str, current: &str) -> AppResult<Option<(String, Package)>> {
    let mut feed: Feed = serde_json::from_str(feed)
        .map_err(|e| AppError::new(format!("error.network: 更新信息: {e}")))?;
    let parse = |v: &str| {
        Version::parse(v).map_err(|e| AppError::new(format!("error.network: 版本号 {v}: {e}")))
    };
    if parse(&feed.version)? <= parse(current)? {
        return Ok(None);
    }
    let package = feed
        .platforms
        .remove(PLATFORM)
        .ok_or_else(|| AppError::new(format!("error.network: 更新信息缺少 {PLATFORM}")))?;
    Ok(Some((feed.version, package)))
}

fn verify(bytes: &[u8], signature: &str, pubkey: &str, version: &str) -> AppResult<()> {
    let bad = |e: &dyn std::fmt::Display| AppError::new(format!("error.io: 更新包签名: {e}"));
    let text = |s: &str| -> AppResult<String> {
        String::from_utf8(STANDARD.decode(s).map_err(|e| bad(&e))?).map_err(|e| bad(&e))
    };
    let key = PublicKey::decode(&text(pubkey)?).map_err(|e| bad(&e))?;
    let signature = Signature::decode(&text(signature)?).map_err(|e| bad(&e))?;
    key.verify(bytes, &signature, false).map_err(|e| bad(&e))?;

    // 验签之前注释不可信
    let signed = signature
        .trusted_comment()
        .split('\t')
        .find_map(|f| f.strip_prefix("version:"));
    if signed != Some(version) {
        return Err(bad(&format!("版本不符 {}", signed.unwrap_or_default())));
    }
    Ok(())
}

fn find() -> AppResult<Option<(String, Package)>> {
    let feed = agent(FEED_TIMEOUT)
        .get(format!("{FEED_BASE}/{}.json", channel(VERSION)))
        .call()
        .and_then(|mut r| r.body_mut().read_to_string())
        .map_err(|e| AppError::new(format!("error.network: 检查更新: {e}")))?;
    newer(&feed, VERSION)
}

fn download(package: &Package) -> AppResult<Vec<u8>> {
    agent(DOWNLOAD_TIMEOUT)
        .get(&package.url)
        .call()
        .and_then(|mut r| {
            r.body_mut()
                .with_config()
                .limit(PACKAGE_LIMIT)
                .read_to_vec()
        })
        .map_err(|e| AppError::new(format!("error.network: 下载更新: {e}")))
}

fn accept(version: String, signature: &str, pubkey: &str, bytes: Vec<u8>) -> Outcome {
    if let Err(e) = verify(&bytes, signature, pubkey, &version) {
        return Outcome::Rejected(e);
    }
    *pending() = Some(Pending {
        version: version.clone(),
        bytes,
    });
    Outcome::Ready(version)
}

fn today() -> String {
    let t = unsafe { GetLocalTime() };
    format!("{:04}-{:02}-{:02}", t.wYear, t.wMonth, t.wDay)
}

fn run() -> Outcome {
    let (version, package) = match find() {
        Ok(Some(found)) => found,
        Ok(None) => return Outcome::Latest,
        Err(e) => return Outcome::Failed(e),
    };
    event::emit(Event::Update(Update::Downloading(version.clone())));
    match download(&package) {
        Ok(bytes) => accept(version, &package.signature, PUBKEY, bytes),
        Err(e) => Outcome::Failed(e),
    }
}

/// 阻塞到下载完
pub fn check(force: bool) {
    let _checking = CHECKING.lock().unwrap_or_else(|e| e.into_inner());
    let ready = pending().as_ref().map(|p| p.version.clone());
    if let Some(version) = ready {
        event::emit(Event::Update(Update::Ready(version)));
        return;
    }
    let today = serde_json::Value::String(today());
    if !force && persist::get(LAST_CHECK_KEY).as_ref() == Some(&today) {
        return;
    }
    if cfg!(debug_assertions) {
        event::emit(Event::Update(Update::Idle));
        return;
    }
    event::emit(Event::Update(Update::Checking));
    finish(run(), today);
}

fn finish(outcome: Outcome, today: serde_json::Value) {
    let day = match outcome {
        Outcome::Failed(_) => None,
        // 重启后须能再次提示
        Outcome::Ready(_) => Some(serde_json::Value::Null),
        Outcome::Latest | Outcome::Rejected(_) => Some(today),
    };
    if let Some(day) = day {
        let _ = persist::set(LAST_CHECK_KEY, day);
    }
    event::emit(Event::Update(match outcome {
        Outcome::Latest => Update::Latest,
        Outcome::Ready(version) => Update::Ready(version),
        Outcome::Failed(e) | Outcome::Rejected(e) => Update::Failed(e.to_string()),
    }));
}

/// 成功后须立刻退出 安装器会强杀
pub fn install() -> AppResult<()> {
    let pending = pending();
    let Some(Pending { version, bytes }) = pending.as_ref() else {
        return Err(AppError::new("error.io: 没有已下载的更新"));
    };
    let dir = std::env::temp_dir().join(format!(
        "TopIsland-{version}-updater-{}",
        std::process::id()
    ));
    let path = dir.join(format!("TopIsland-{version}-installer.exe"));
    std::fs::create_dir_all(&dir)
        .and_then(|()| std::fs::write(&path, bytes))
        .map_err(|e| AppError::io_at("写更新包", &e))?;
    // 安装器参数见 build/installer.nsi
    let started = unsafe {
        ShellExecuteW(
            None,
            w!("open"),
            &HSTRING::from(path.as_os_str()),
            w!("/P /UPDATE /R /ARGS"),
            None,
            SW_SHOW,
        )
    };
    // 32 及以下为错误码
    if started.0 as isize <= 32 {
        return Err(AppError::io_at(
            "启动安装器",
            &std::io::Error::last_os_error(),
        ));
    }
    Ok(())
}

fn clean_stale_downloads() {
    let Ok(entries) = std::fs::read_dir(std::env::temp_dir()) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with("TopIsland-") && name.contains("-updater-") {
            let _ = std::fs::remove_dir_all(entry.path());
        }
    }
}

pub fn start() {
    std::thread::Builder::new()
        .name("update-check".into())
        .spawn(|| {
            clean_stale_downloads();
            check(false);
            loop {
                std::thread::sleep(CHECK_INTERVAL);
                if pending().is_some() {
                    break;
                }
                check(false);
            }
        })
        .expect("spawn update-check");
}

#[cfg(test)]
mod tests {
    use super::*;

    const DATA: &[u8] = b"installer";

    fn feed(version: &str) -> String {
        serde_json::json!({
            "version": version,
            "notes": "",
            "pub_date": "2026-11-16T15:16:56.1523553Z",
            "platforms": { PLATFORM: { "url": "https://a/b.exe", "signature": "s" } },
        })
        .to_string()
    }

    fn is_newer(version: &str, current: &str) -> bool {
        newer(&feed(version), current).unwrap().is_some()
    }

    fn pair() -> (minisign::KeyPair, String) {
        let pair = minisign::KeyPair::generate_unencrypted_keypair().unwrap();
        let public = STANDARD.encode(pair.pk.to_box().unwrap().to_string());
        (pair, public)
    }

    fn sign(pair: &minisign::KeyPair, comment: &str) -> String {
        let signature = minisign::sign(None, &pair.sk, DATA, Some(comment), None).unwrap();
        STANDARD.encode(signature.to_string())
    }

    #[test]
    fn only_a_settled_check_counts_for_the_day() {
        let data = std::env::temp_dir().join(format!("top-island-update-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&data);
        std::env::set_var("APPDATA", &data);
        let day = serde_json::Value::from("2026-01-01");
        let counted = || persist::get(LAST_CHECK_KEY).as_ref() == Some(&day);
        let (pair, public) = pair();
        let signature = sign(&pair, "version:0.1.0");
        let take = |bytes: &[u8]| accept("0.1.0".into(), &signature, &public, bytes.to_vec());

        finish(Outcome::Failed("error.network".into()), day.clone());
        assert!(!counted());
        finish(take(DATA), day.clone());
        assert!(pending().take().is_some());
        assert!(!counted());

        finish(take(b"installes"), day.clone());
        assert!(pending().is_none());
        assert!(counted());
        finish(Outcome::Failed("error.network".into()), day.clone());
        assert!(counted());

        finish(take(DATA), day.clone());
        assert!(pending().take().is_some());
        assert!(!counted());
        finish(Outcome::Latest, day.clone());
        assert!(counted());
        std::fs::remove_dir_all(&data).unwrap();
    }

    #[test]
    fn only_higher_versions_update() {
        assert!(is_newer("0.1.0", "0.0.4"));
        assert!(is_newer("0.0.10", "0.0.9"));
        assert!(!is_newer("0.0.4", "0.0.4"));
        assert!(!is_newer("0.0.3", "0.0.4"));
        assert!(is_newer("0.1.0", "0.1.0-SNAPSHOT"));
        assert!(!is_newer("0.1.0-SNAPSHOT", "0.1.0"));
    }

    #[test]
    fn feed_yields_package() {
        let (version, package) = newer(&feed("0.1.0"), "0.0.4").unwrap().unwrap();
        assert_eq!(version, "0.1.0");
        assert_eq!(package.url, "https://a/b.exe");
        assert_eq!(package.signature, "s");
    }

    #[test]
    fn broken_feed_is_an_error() {
        for text in [
            "",
            "<html>",
            "{}",
            r#"{"version":"x","platforms":{}}"#,
            r#"{"version":"9.0.0","platforms":{}}"#,
        ] {
            assert!(newer(text, "0.0.4").is_err(), "{text}");
        }
    }

    #[test]
    fn snapshot_has_its_own_channel() {
        assert_eq!(channel("0.1.0"), "latest");
        assert_eq!(channel("0.1.0-SNAPSHOT"), "snapshot");
    }

    #[test]
    fn good_signature_passes() {
        let (pair, public) = pair();
        let signature = sign(&pair, "timestamp:1\tfile:a.exe\tversion:0.1.0");
        verify(DATA, &signature, &public, "0.1.0").unwrap();
    }

    #[test]
    fn changed_package_is_rejected() {
        let (pair, public) = pair();
        let signature = sign(&pair, "version:0.1.0");
        assert!(verify(b"installes", &signature, &public, "0.1.0").is_err());
        assert!(verify(DATA, "", &public, "0.1.0").is_err());
        assert!(verify(DATA, "bm90IGEgc2lnbmF0dXJl", &public, "0.1.0").is_err());
    }

    #[test]
    fn other_key_is_rejected() {
        let signature = sign(&pair().0, "version:0.1.0");
        assert!(verify(DATA, &signature, &pair().1, "0.1.0").is_err());
        assert!(verify(DATA, &signature, PUBKEY, "0.1.0").is_err());
    }

    #[test]
    fn signature_of_another_version_is_rejected() {
        let (pair, public) = pair();
        let old = sign(&pair, "timestamp:1\tfile:a.exe\tversion:0.0.4");
        assert!(verify(DATA, &old, &public, "0.1.0").is_err());
        let unnamed = sign(&pair, "timestamp:1\tfile:a.exe");
        assert!(verify(DATA, &unnamed, &public, "0.1.0").is_err());
    }

    #[test]
    fn edited_comment_is_rejected() {
        let (pair, public) = pair();
        let text = STANDARD.decode(sign(&pair, "version:0.0.4")).unwrap();
        let text = String::from_utf8(text).unwrap().replace("0.0.4", "0.1.0");
        assert!(verify(DATA, &STANDARD.encode(text), &public, "0.1.0").is_err());
    }
}
