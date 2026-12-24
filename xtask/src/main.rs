use std::fs::File;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result};
use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use sha2::{Digest, Sha256};

/// 工作区版本 岛自身也读它
const VERSION: &str = env!("CARGO_PKG_VERSION");

const NEXUS_BASE: &str = "https://repo.azuramc.cc/repository/raw-public/top-island";
/// raw-public 是聚合组只读 PUT 会 405
const NEXUS_UPLOAD_RELEASES: &str = "https://repo.azuramc.cc/repository/raw-releases/top-island";
const NEXUS_UPLOAD_SNAPSHOTS: &str = "https://repo.azuramc.cc/repository/raw-snapshots/top-island";
/// 已有私钥以此加密 换掉就读不出
const KEY_PASSWORD: &str = "topisland-updater";
/// 干净系统没有 vcruntime140.dll
const STATIC_CRT: &str =
    r#"target.x86_64-pc-windows-msvc.rustflags=["-C","target-feature=+crt-static"]"#;

const NSIS_URL: &str =
    "https://github.com/tauri-apps/binary-releases/releases/download/nsis-3.11/nsis-3.11.zip";
const NSIS_SHA256: &str = "c7d27f780ddb6cffb4730138cd1591e841f4b7edb155856901cdf5f214394fa1";
const NSIS_UTILS_URL: &str = "https://github.com/tauri-apps/nsis-tauri-utils/releases/download/nsis_tauri_utils-v0.5.3/nsis_tauri_utils.dll";
const NSIS_UTILS_SHA256: &str = "5ba143b5db4a87d32d6e7802e033330aae56cbceabe0d1e3ba41948385ad4709";

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args.first().map(String::as_str) {
        Some("bridge") => build_bridge(),
        Some("dev") => dev(),
        Some("keygen") => keygen(),
        Some("keycheck") => keycheck(),
        Some("build") => build(),
        Some("publish") => publish(),
        _ => {
            eprintln!("usage: cargo xtask <bridge|dev|keygen|keycheck|build|publish>");
            std::process::exit(2);
        }
    };
    if let Err(e) = result {
        eprintln!("xtask: {e:#}");
        std::process::exit(1);
    }
}

fn key_dir() -> PathBuf {
    PathBuf::from(std::env::var("USERPROFILE").expect("USERPROFILE")).join(".tauri")
}

fn cargo(args: &[&str]) -> Result<()> {
    let status = Command::new("cargo")
        .args(args)
        .args(["--config", STATIC_CRT])
        .status()
        .context("启动 cargo")?;
    anyhow::ensure!(status.success(), "cargo {} 失败", args.join(" "));
    Ok(())
}

/// island-services 的 build.rs 嵌入这里的产物 须先编
fn build_bridge() -> Result<()> {
    println!("编译播放器 bridge 与 Agent 接入程序 (release)…");
    cargo(&[
        "build",
        "-p",
        "island-cloudmusic-bridge",
        "-p",
        "island-kugou-bridge",
        "-p",
        "island-agents",
        "--release",
    ])
}

fn dev() -> Result<()> {
    build_bridge()?;
    cargo(&["run", "-p", "top-island-gpui"])
}

fn keygen() -> Result<()> {
    let dir = key_dir();
    std::fs::create_dir_all(&dir).context("创建 ~/.tauri")?;
    let sk = dir.join("topisland.key");
    let pk = dir.join("topisland.key.pub");
    if sk.exists() {
        anyhow::bail!("{} 已存在，覆盖请先手动删除", sk.display());
    }
    let keypair = minisign::KeyPair::generate_encrypted_keypair(Some(KEY_PASSWORD.into()))
        .context("生成密钥对")?;
    let pk_text = keypair.pk.to_box()?.to_string();
    let sk_text = keypair
        .sk
        .to_box(Some("topisland updater secret key"))?
        .to_string();
    std::fs::write(&pk, &pk_text).context("写公钥文件")?;
    std::fs::write(&sk, &sk_text).context("写私钥文件")?;
    let pubkey = STANDARD.encode(pk_text.trim_end());
    println!("私钥: {}", sk.display());
    println!("island-services 的 update.rs 中 PUBKEY 填：\n{pubkey}");
    Ok(())
}

fn secret_key() -> Result<minisign::SecretKey> {
    let path = key_dir().join("topisland.key");
    let text = std::fs::read_to_string(&path)
        .with_context(|| format!("读签名私钥 {}（先 cargo xtask keygen）", path.display()))?;
    minisign::SecretKeyBox::from_string(&text)
        .and_then(|b| b.into_secret_key(Some(KEY_PASSWORD.into())))
        .context("解开签名私钥")
}

fn keycheck() -> Result<()> {
    secret_key()?;
    println!("密码解得开");
    Ok(())
}

fn channel_of(version: &str) -> &'static str {
    if version.to_uppercase().ends_with("-SNAPSHOT") {
        "snapshot"
    } else {
        "latest"
    }
}

fn fetch(url: &str, sha256: &str) -> Result<Vec<u8>> {
    println!("下载 {url}");
    let data = ureq::get(url)
        .call()
        .and_then(|mut r| r.body_mut().read_to_vec())
        .with_context(|| format!("下载 {url}"))?;
    let hash: String = Sha256::digest(&data)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    anyhow::ensure!(hash == sha256, "{url} 校验和不符: {hash}");
    Ok(data)
}

/// 与 Tauri 命令行共用同一缓存
fn nsis_dir() -> Result<PathBuf> {
    let tools =
        PathBuf::from(std::env::var("LOCALAPPDATA").context("缺 LOCALAPPDATA")?).join("tauri");
    let dir = tools.join("NSIS");
    if !dir.join("makensis.exe").exists() {
        zip::ZipArchive::new(Cursor::new(fetch(NSIS_URL, NSIS_SHA256)?))
            .and_then(|mut z| z.extract(&tools))
            .context("解压 NSIS")?;
        std::fs::rename(tools.join("nsis-3.11"), &dir).context("安放 NSIS")?;
    }
    let plugins = dir.join("Plugins/x86-unicode/additional");
    let utils = plugins.join("nsis_tauri_utils.dll");
    if !utils.exists() {
        std::fs::create_dir_all(&plugins).context("创建 NSIS 插件目录")?;
        std::fs::write(&utils, fetch(NSIS_UTILS_URL, NSIS_UTILS_SHA256)?)
            .context("写 NSIS 插件")?;
    }
    Ok(dir)
}

fn installer(app: &Path, out: &Path) -> Result<()> {
    let nsis = nsis_dir()?;
    let core = VERSION.split(['-', '+']).next().unwrap_or(VERSION);
    let define = |name: &str, path: &Path| -> Result<String> {
        Ok(format!("/D{name}={}", std::path::absolute(path)?.display()))
    };
    let status = Command::new(nsis.join("makensis.exe"))
        .args(["/V2", "/INPUTCHARSET", "UTF8"])
        .arg(format!("/DVERSION={VERSION}"))
        .arg(format!("/DFILEVERSION={core}.0"))
        .arg(define("BINARY", app)?)
        .arg(define("OUTFILE", out)?)
        .arg(define(
            "PLUGINS",
            &nsis.join("Plugins/x86-unicode/additional"),
        )?)
        .arg("build/installer.nsi")
        .status()
        .context("启动 makensis")?;
    anyhow::ensure!(status.success(), "makensis 失败");
    Ok(())
}

/// 0.0.4 会核对 version 与 feed
fn sign(file: &Path, key: &minisign::SecretKey) -> Result<String> {
    let name = file.file_name().unwrap_or_default().to_string_lossy();
    let now = time::OffsetDateTime::now_utc().unix_timestamp();
    let signature = minisign::sign(
        None,
        key,
        File::open(file).context("读安装包")?,
        Some(&format!("timestamp:{now}\tfile:{name}\tversion:{VERSION}")),
        Some("signature from tauri secret key"),
    )
    .context("签名")?;
    Ok(STANDARD.encode(signature.to_string()))
}

/// 依上传顺序 清单一到就会被更新检查读到
fn release_names(version: &str) -> [String; 3] {
    let installer = format!("TopIsland_{version}_x64-setup.exe");
    let signature = format!("{installer}.sig");
    [
        installer,
        signature,
        format!("{}.json", channel_of(version)),
    ]
}

fn build() -> Result<()> {
    let key = secret_key()?;
    build_bridge()?;
    cargo(&["build", "-p", "top-island-gpui", "--release"])?;

    let out = PathBuf::from("release-feed");
    std::fs::create_dir_all(&out).context("创建 release-feed/")?;
    let [name, sig, manifest] = release_names(VERSION);
    let exe = out.join(&name);
    installer(Path::new("target/release/top-island-gpui.exe"), &exe)?;
    let signature = sign(&exe, &key)?;
    std::fs::write(out.join(sig), &signature).context("写签名")?;

    let feed = serde_json::json!({
        "version": VERSION,
        "notes": "",
        "pub_date": time::OffsetDateTime::now_utc()
            .format(&time::format_description::well_known::Rfc3339)
            .unwrap_or_default(),
        "platforms": {
            "windows-x86_64": {
                "signature": signature,
                "url": format!("{NEXUS_BASE}/{name}"),
            }
        }
    });
    std::fs::write(out.join(manifest), serde_json::to_string_pretty(&feed)?)
        .context("写 feed json")?;

    println!("渠道: {}，产物在 release-feed/", channel_of(VERSION));
    println!("检查无误后手动执行 cargo xtask publish 上传 Nexus");
    Ok(())
}

/// 凭证链路与老 dist 脚本一致
fn repo_creds() -> Result<(String, String)> {
    if let (Ok(u), Ok(p)) = (
        std::env::var("AZURA_REPO_USERNAME"),
        std::env::var("AZURA_REPO_PASSWORD"),
    ) {
        return Ok((u, p));
    }
    let userprofile = std::env::var("USERPROFILE").context("缺 USERPROFILE")?;
    let mut homes = vec![
        std::env::var("GRADLE_USER_HOME").unwrap_or_default(),
        std::env::var("GRADLE_HOME").unwrap_or_default(),
        format!("{userprofile}/.gradle"),
    ];
    homes.retain(|h| !h.is_empty());
    let (mut user, mut pass) = (None, None);
    for home in homes {
        let Ok(text) = std::fs::read_to_string(format!("{home}/gradle.properties")) else {
            continue;
        };
        for line in text.lines() {
            let t = line.trim();
            if let Some(v) = t.strip_prefix("azuraRepoUsername") {
                user = user.or(Some(v.trim_start_matches('=').trim().to_string()));
            }
            if let Some(v) = t.strip_prefix("azuraRepoPassword") {
                pass = pass.or(Some(v.trim_start_matches('=').trim().to_string()));
            }
        }
    }
    match (user, pass) {
        (Some(u), Some(p)) => Ok((u, p)),
        _ => anyhow::bail!("缺凭证：设 AZURA_REPO_USERNAME/PASSWORD 或写进 gradle.properties"),
    }
}

fn read_release(dir: &Path, version: &str) -> Result<Vec<(String, Vec<u8>)>> {
    let read = |name: String| {
        let path = dir.join(&name);
        let body = std::fs::read(&path)
            .with_context(|| format!("读 {}（先 cargo xtask build）", path.display()))?;
        Ok((name, body))
    };
    release_names(version).into_iter().map(read).collect()
}

fn publish() -> Result<()> {
    let (user, pass) = repo_creds()?;
    let files = read_release(Path::new("release-feed"), VERSION)?;
    let base = match channel_of(VERSION) {
        "snapshot" => NEXUS_UPLOAD_SNAPSHOTS,
        _ => NEXUS_UPLOAD_RELEASES,
    };
    let token = STANDARD.encode(format!("{user}:{pass}"));
    for (name, body) in files {
        let url = format!("{base}/{name}");
        println!("PUT {url}");
        let resp = ureq::put(&url)
            .header("Authorization", format!("Basic {token}"))
            .content_type("application/octet-stream")
            .send(&body[..])
            .with_context(|| format!("上传 {name}"))?;
        anyhow::ensure!(
            resp.status().is_success(),
            "上传 {name} 失败: HTTP {}",
            resp.status()
        );
    }
    println!("全部上传完成");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_this_version_is_uploaded_and_the_manifest_goes_last() {
        let dir = std::env::temp_dir().join(format!("ti-release-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for (version, manifest) in [
            ("0.1.0", "latest.json"),
            ("0.1.1-SNAPSHOT", "snapshot.json"),
        ] {
            let exe = format!("TopIsland_{version}_x64-setup.exe");
            let sig = format!("{exe}.sig");
            let names = [exe.as_str(), sig.as_str(), manifest];
            for name in names {
                assert!(read_release(&dir, version).is_err(), "{name}");
                std::fs::write(dir.join(name), name).unwrap();
            }
            let files = read_release(&dir, version).unwrap();
            assert!(files.iter().map(|(name, _)| name).eq(names));
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
