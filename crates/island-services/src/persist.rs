use std::fs::File;
use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard, Once, OnceLock};
use std::time::Duration;

use crate::error::{AppError, AppResult};

struct Store {
    path: PathBuf,
    data: Mutex<serde_json::Map<String, serde_json::Value>>,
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

const RETRY_EVERY: Duration = Duration::from_secs(30);

fn read_json(path: &std::path::Path) -> Option<serde_json::Map<String, serde_json::Value>> {
    let text = std::fs::read_to_string(path).ok()?;
    match serde_json::from_str(&text) {
        Ok(serde_json::Value::Object(map)) => Some(map),
        _ => None,
    }
}

fn load() -> AppResult<Store> {
    let path = crate::paths::data_dir()?.join("store.json");
    let bak = path.with_file_name("store.json.bak");
    let data = read_json(&path)
        .or_else(|| read_json(&bak))
        .unwrap_or_default();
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
                data: Mutex::new(serde_json::Map::new()),
            }
        })
    })
}

fn lock() -> MutexGuard<'static, serde_json::Map<String, serde_json::Value>> {
    store().data.lock().unwrap_or_else(|e| e.into_inner())
}

fn flush(guard: &serde_json::Map<String, serde_json::Value>) -> AppResult<()> {
    let path = &store().path;
    if path.as_os_str().is_empty() {
        // 内存退化模式
        return Ok(());
    }
    let tmp = path.with_file_name("store.json.tmp");
    let bak = path.with_file_name("store.json.bak");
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

fn save(guard: &serde_json::Map<String, serde_json::Value>) -> AppResult<()> {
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
    let bak = store().path.with_file_name("store.json.bak");
    let done = flush(&serde_json::Map::new())
        .and_then(|()| crate::paths::remove(&bak))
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
