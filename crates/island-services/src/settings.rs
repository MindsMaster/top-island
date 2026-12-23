use island_core::AppSettings;

use crate::error::{AppError, AppResult};
use crate::{agents, autolaunch, music, notify, persist, wechat};

const KEY: &str = "settings";

pub fn load() -> AppSettings {
    persist::get(KEY)
        .map(AppSettings::from_value)
        .unwrap_or_default()
}

pub fn save(settings: &AppSettings) -> AppResult<()> {
    let value = serde_json::to_value(settings)
        .map_err(|e| AppError::new(format!("error.io: 序列化设置: {e}")))?;
    persist::set(KEY, value)?;
    apply(settings)
}

/// 新增受设置驱动的服务在此登记
pub fn apply(settings: &AppSettings) -> AppResult<()> {
    music::sync(settings);
    notify::sync(settings);
    wechat::sync(settings);
    agents::sync(settings);
    autolaunch::sync(settings.auto_launch)
}
