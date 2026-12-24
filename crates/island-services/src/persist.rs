use std::fs::File;
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard, Once, OnceLock};
use std::time::Duration;

use crate::error::{AppError, AppResult};

type Map = serde_json::Map<String, serde_json::Value>;

struct Store {
    path: PathBuf,
    data: Mutex<Map>,
}

impl std::fmt::Debug for Store {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Store")
            .field("path", &self.path)
            .finish_non_exhaustive()
    }
}

static STORE: OnceLock<Store> = OnceLock::new();
static CLEARED: AtomicBool = AtomicBool::new(false);
static DIRTY: AtomicBool = AtomicBool::new(false);

const BAK: &str = "store.json.bak";
const CORRUPT: &str = "store.json.corrupt";
const RETRY_EVERY: Duration = Duration::from_secs(30);

/// 文件不存在为 None
fn read_json(path: &Path) -> std::io::Result<Option<Map>> {
    match std::fs::read(path) {
        Ok(bytes) => Ok(Some(serde_json::from_slice(&bytes)?)),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

fn read(path: &Path) -> AppResult<Map> {
    let mut unreadable = None;
    match read_json(path) {
        Ok(Some(data)) => return Ok(data),
        Ok(None) => {}
        // serde_json 的错误转成这两类
        Err(e) if matches!(e.kind(), ErrorKind::InvalidData | ErrorKind::UnexpectedEof) => {
            eprintln!("[persist] store.json 损坏，改名保留: {e}");
            if let Err(e) = std::fs::rename(path, path.with_file_name(CORRUPT)) {
                eprintln!("[persist] 保留损坏的 store.json 失败: {e}");
            }
        }
        Err(e) => {
            eprintln!("[persist] 读 store.json 失败: {e}");
            unreadable = Some(AppError::io_at("读 store.json", &e));
        }
    }
    let bak = read_json(&path.with_file_name(BAK)).unwrap_or_else(|e| {
        eprintln!("[persist] 读 store.json.bak 失败: {e}");
        None
    });
    match (bak, unreadable) {
        (Some(data), _) => Ok(data),
        (None, Some(e)) => Err(e),
        (None, None) => Ok(Map::new()),
    }
}

fn load() -> AppResult<Store> {
    let path = crate::paths::data_dir()?.join("store.json");
    let data = read(&path)?;
    Ok(Store {
        path,
        data: Mutex::new(data),
    })
}

fn store() -> &'static Store {
    STORE.get_or_init(|| {
        load().unwrap_or_else(|e| {
            eprintln!("[persist] store 初始化失败，退化为内存空库: {e}");
            Store {
                path: PathBuf::new(),
                data: Mutex::new(Map::new()),
            }
        })
    })
}

fn lock() -> MutexGuard<'static, Map> {
    store().data.lock().unwrap_or_else(|e| e.into_inner())
}

fn flush(guard: &Map) -> AppResult<()> {
    let path = &store().path;
    if path.as_os_str().is_empty() {
        // 内存退化模式
        return Ok(());
    }
    let tmp = path.with_file_name("store.json.tmp");
    let bak = path.with_file_name(BAK);
    let text = serde_json::to_string(guard)
        .map_err(|e| AppError::new(format!("error.io: 序列化 store: {e}")))?;
    File::create(&tmp)
        .and_then(|mut f| {
            f.write_all(text.as_bytes())?;
            f.sync_all()
        })
        .map_err(|e| AppError::io_at("写 store.tmp", &e))?;
    if path.exists() {
        if let Err(e) = std::fs::copy(path, &bak) {
            eprintln!("[persist] 备份 store.bak 失败: {e}");
        }
    }
    std::fs::rename(&tmp, path).map_err(|e| AppError::io_at("替换 store.json", &e))?;
    Ok(())
}

pub fn get(key: &str) -> Option<serde_json::Value> {
    lock().get(key).cloned()
}

pub fn set(key: &str, value: serde_json::Value) -> AppResult<()> {
    let mut guard = lock();
    if CLEARED.load(Ordering::Relaxed) {
        return Ok(());
    }
    guard.insert(key.to_string(), value);
    save(&guard)
}

fn save(guard: &Map) -> AppResult<()> {
    let done = flush(guard);
    DIRTY.store(done.is_err(), Ordering::Relaxed);
    if done.is_err() {
        static START: Once = Once::new();
        START.call_once(|| {
            let _ = std::thread::Builder::new()
                .name("store-retry".into())
                .spawn(|| loop {
                    std::thread::sleep(RETRY_EVERY);
                    let _ = retry();
                });
        });
    }
    done
}

/// 补写上次没存成的
pub(crate) fn retry() -> AppResult<()> {
    let guard = lock();
    if !DIRTY.load(Ordering::Relaxed) || CLEARED.load(Ordering::Relaxed) {
        return Ok(());
    }
    save(&guard)
}

/// 成功后不再存盘 须随即重启
pub fn clear(last: impl FnOnce() -> AppResult<()>) -> AppResult<()> {
    let mut guard = lock();
    let path = &store().path;
    let done = flush(&Map::new())
        .and_then(|()| crate::paths::remove(&path.with_file_name(BAK)))
        .and_then(|()| crate::paths::remove(&path.with_file_name(CORRUPT)))
        .and_then(|()| last());
    if done.is_err() {
        // 盘上可能已是空表
        let _ = save(&guard);
        return done;
    }
    guard.clear();
    let _ = std::fs::remove_dir_all(store().path.with_file_name("watchdog"));
    // 文件名见 app 的 logfile.rs
    let log = std::env::temp_dir().join("top-island.log");
    let _ = std::fs::remove_file(log.with_extension("old.log"));
    // 重启后会改名为旧日志
    let _ = File::options().write(true).truncate(true).open(&log);
    CLEARED.store(true, Ordering::Relaxed);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("top-island-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn missing_store_is_a_first_run() {
        let dir = dir("first-run");
        assert!(read(&dir.join("store.json")).unwrap().is_empty());
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 0);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn corrupt_store_is_kept_aside_before_the_backup_is_used() {
        let dir = dir("corrupt");
        let store = dir.join("store.json");
        std::fs::write(dir.join("store.json.bak"), r#"{"a":1}"#).unwrap();
        for broken in [&b"{\"a\":2"[..], b"[]", b"\0\0\0\0"] {
            std::fs::write(&store, broken).unwrap();
            assert_eq!(read(&store).unwrap()["a"], 1);
            assert!(!store.exists());
            assert_eq!(
                std::fs::read(dir.join("store.json.corrupt")).unwrap(),
                broken
            );
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn unreadable_store_is_not_taken_for_an_empty_one() {
        let dir = dir("unreadable");
        let store = dir.join("store.json");
        std::fs::create_dir(&store).unwrap();
        assert!(read(&store).is_err());
        std::fs::write(dir.join("store.json.bak"), r#"{"a":1}"#).unwrap();
        assert_eq!(read(&store).unwrap()["a"], 1);
        assert!(store.exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
