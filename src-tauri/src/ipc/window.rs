use tauri::WebviewWindow;

use crate::error::AppResult;
use crate::infra;
use crate::infra::input::HotRect;

#[tauri::command]
pub fn window_set_hot_rect(
    window: WebviewWindow,
    interactive: Option<HotRect>,
    hover: Option<HotRect>,
) -> AppResult<()> {
    infra::input::set_hot_rect(&window, interactive, hover)
}

/// 异步执行 避开 IPC 回调内重载
#[tauri::command]
pub async fn window_reload(window: WebviewWindow, reason: String) -> AppResult<bool> {
    infra::heal::reload(&window, &reason)
}

#[tauri::command]
pub fn window_reload_advice() -> Option<String> {
    infra::heal::advice()
}
