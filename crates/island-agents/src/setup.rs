use std::io;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

const EXE: &str = "top-island-agent.exe";
const PROMPT: &str = include_str!("../setup/prompt.md");
const FILES: [(&str, &str); 4] = [
    (
        "claude-code/.claude-plugin/plugin.json",
        include_str!("../setup/claude-code/.claude-plugin/plugin.json"),
    ),
    (
        "claude-code/.mcp.json",
        include_str!("../setup/claude-code/.mcp.json"),
    ),
    (
        "claude-code/hooks/hooks.json",
        include_str!("../setup/claude-code/hooks/hooks.json"),
    ),
    (
        "codex-hooks.json",
        include_str!("../setup/codex-hooks.json"),
    ),
];

/// 目录不能变 用户的配置里写着
pub fn install(dir: &Path, exe: &[u8]) -> io::Result<()> {
    for (name, text) in FILES {
        let path = dir.join(name);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(path, fill(text, dir))?;
    }
    install_exe(dir, exe)
}

fn install_exe(dir: &Path, exe: &[u8]) -> io::Result<()> {
    for entry in std::fs::read_dir(dir)?.flatten() {
        if entry.path().extension().is_some_and(|e| e == "old") {
            // 还在运行的删不掉
            let _ = std::fs::remove_file(entry.path());
        }
    }
    let path = dir.join(EXE);
    if std::fs::read(&path).is_ok_and(|now| now == exe) {
        return Ok(());
    }
    let fresh = dir.join(format!("{EXE}.new"));
    std::fs::write(&fresh, exe)?;
    if path.exists() {
        // 运行中的 exe 只能改名
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_millis());
        let old = dir.join(format!("{EXE}.{stamp}.old"));
        std::fs::rename(&path, &old)?;
        if let Err(e) = std::fs::rename(&fresh, &path) {
            std::fs::rename(old, path)?;
            return Err(e);
        }
        return Ok(());
    }
    std::fs::rename(fresh, path)
}

pub fn prompt(dir: &Path) -> String {
    fill(PROMPT, dir)
}

fn fill(text: &str, dir: &Path) -> String {
    let exe = dir.join(EXE).to_string_lossy().into_owned();
    // TOML 双引号字符串与 JSON 转义相同
    let quoted = serde_json::Value::from(exe.clone()).to_string();
    text.replace("{{EXE_JSON}}", &quoted)
        .replace("{{EXE}}", &exe)
        .replace("{{DIR}}", &dir.to_string_lossy())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir()
            .join("top island 测试")
            .join(format!("{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn files_are_valid_json_and_point_to_the_exe() {
        let dir = temp("files");
        install(&dir, b"one").unwrap();
        for (name, _) in FILES {
            let text = std::fs::read_to_string(dir.join(name)).unwrap();
            let json: serde_json::Value = serde_json::from_str(&text).unwrap();
            if name.ends_with(".mcp.json") {
                let command = json["mcpServers"]["agents"]["command"].as_str().unwrap();
                assert_eq!(Path::new(command), dir.join(EXE));
            }
        }
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn new_exe_replaces_the_old_one_and_leftovers_go() {
        let dir = temp("exe");
        install(&dir, b"one").unwrap();
        install(&dir, b"two").unwrap();
        assert_eq!(std::fs::read(dir.join(EXE)).unwrap(), b"two");
        install(&dir, b"two").unwrap();
        let old = std::fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .filter(|e| e.path().extension().is_some_and(|x| x == "old"))
            .count();
        assert_eq!(old, 0);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn prompt_has_no_placeholder_left() {
        let text = prompt(Path::new(r"C:\Users\an o'k\AppData"));
        assert!(!text.contains("{{"));
        assert!(text.contains(r"an o'k"));
    }
}
