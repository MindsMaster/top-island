use crate::error::{AppError, AppResult};

pub mod alarm;
pub mod app;
pub mod clipboard;
pub mod media;
pub mod music;
pub mod notify;
pub mod settings;
pub mod store;
pub mod update;
pub mod weather;
pub mod wechat;
pub mod window;

/// 耗时命令走阻塞线程池
async fn off_thread<T: Send + 'static>(
    f: impl FnOnce() -> AppResult<T> + Send + 'static,
) -> AppResult<T> {
    tauri::async_runtime::spawn_blocking(f)
        .await
        .unwrap_or_else(|e| Err(AppError::from(format!("error.io: {e}"))))
}

/// 写 crate:: 因本宏只在内部展开
#[macro_export]
macro_rules! ipc_handlers {
    () => {
        tauri::generate_handler![
            crate::ipc::store::store_get,
            crate::ipc::store::store_set,
            crate::ipc::store::store_clear,
            crate::ipc::settings::settings_update,
            crate::ipc::settings::settings_open,
            crate::ipc::app::app_quit,
            crate::ipc::app::app_get_locale,
            crate::ipc::app::app_get_version,
            crate::ipc::app::displays_list,
            crate::ipc::app::shell_open_external,
            crate::ipc::app::diag_reveal,
            crate::ipc::app::diag_advise_reload,
            crate::ipc::window::window_set_hot_rect,
            crate::ipc::window::window_reload,
            crate::ipc::window::window_reload_advice,
            crate::ipc::weather::weather_ip_city,
            crate::ipc::weather::weather_geocode,
            crate::ipc::weather::weather_search_city,
            crate::ipc::weather::weather_query,
            crate::ipc::weather::weather_msn_overview,
            crate::ipc::update::update_status,
            crate::ipc::update::update_check,
            crate::ipc::update::update_install,
            crate::ipc::music::music_state,
            crate::ipc::music::music_control,
            crate::ipc::music::music_seek,
            crate::ipc::music::music_lyrics,
            crate::ipc::music::music_integrations,
            crate::ipc::music::music_integration_grant,
            crate::ipc::notify::notify_activate,
            crate::ipc::clipboard::clipboard_read_text,
            crate::ipc::clipboard::clipboard_write_text,
            crate::ipc::clipboard::clipboard_has_image,
            crate::ipc::clipboard::clipboard_read_file_paths,
            crate::ipc::alarm::alarm_sound_list,
            crate::ipc::alarm::alarm_sound_data,
            crate::ipc::alarm::alarm_sound_pick,
            crate::ipc::wechat::wechat_acquire_key,
            crate::ipc::wechat::wechat_has_key,
        ]
    };
}
