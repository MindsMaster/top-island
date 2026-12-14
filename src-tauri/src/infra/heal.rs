use std::io::Write;
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

use tauri::{AppHandle, Emitter, WebviewWindow};

use crate::error::{AppError, AppResult};

/// 与 src/platform/window.ts onReloadAdvised 一致
const ADVISED_EVENT: &str = "island:reload-advised";
const COOLDOWN: Duration = Duration::from_secs(10 * 60);

#[derive(Debug)]
struct State {
    advice: Option<String>,
    last_reload: Option<Instant>,
}

static STATE: Mutex<State> = Mutex::new(State {
    advice: None,
    last_reload: None,
});

fn state() -> MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn advise(app: &AppHandle, reason: String) {
    record(&format!("建议重载 {reason}"));
    state().advice.get_or_insert_with(|| reason.clone());
    let _ = app.emit_to("island", ADVISED_EVENT, reason);
}

pub fn advice() -> Option<String> {
    state().advice.clone()
}

pub fn reload(win: &WebviewWindow, reason: &str) -> AppResult<bool> {
    let mut st = state();
    if st.last_reload.is_some_and(|t| t.elapsed() < COOLDOWN) {
        drop(st);
        record(&format!("冷却中 跳过重载 {reason}"));
        return Ok(false);
    }
    st.last_reload = Some(Instant::now());
    st.advice = None;
    drop(st);
    record(&format!("重载岛 {reason}"));
    win.reload()
        .map_err(|e| AppError::new(format!("error.io: 重载岛: {e}")))?;
    Ok(true)
}

fn record(line: &str) {
    eprintln!("[heal] {line}");
    let Ok(dir) = crate::infra::paths::data_dir() else {
        return;
    };
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(dir.join("heal.log"))
    {
        let _ = writeln!(file, "{secs} {line}");
    }
}
