use island_core::AppSettings;
use serde_json::Value;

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
    let saved = persist::set(KEY, merged(persist::get(KEY).unwrap_or_default(), value));
    apply(settings)?;
    saved
}

/// 不认识的旧字段原样留下
fn merged(saved: Value, new: Value) -> Value {
    match (saved, new) {
        (Value::Object(mut saved), Value::Object(new)) => {
            for (key, value) in new {
                let old = saved.remove(&key).unwrap_or_default();
                saved.insert(key, merged(old, value));
            }
            saved.into()
        }
        (_, new) => new,
    }
}

/// 新增受设置驱动的服务在此登记
pub fn apply(settings: &AppSettings) -> AppResult<()> {
    music::sync(settings);
    notify::sync(settings);
    wechat::sync(settings);
    agents::sync(settings);
    autolaunch::sync(settings.auto_launch)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn saving_keeps_fields_this_version_does_not_know() {
        let saved = json!({
            "theme": "cyberpink",
            "customTheme": { "a": "#6d4bce" },
            "weatherSky": true,
            "island": { "scale": 125.0, "glow": 2 },
            "notifications": { "privacy": true },
            "weather": { "cities": [{ "id": "r1" }, { "id": "r2" }] }
        });
        let settings = AppSettings::from_value(json!({ "theme": "light" }));
        let new = serde_json::to_value(&settings).unwrap();
        let mut want = new.clone();
        want["customTheme"] = json!({ "a": "#6d4bce" });
        want["weatherSky"] = json!(true);
        want["island"]["glow"] = json!(2);
        let kept = merged(saved, new.clone());
        assert_eq!(kept, want);
        assert_eq!(AppSettings::from_value(kept), settings);
        assert_eq!(merged(Value::Null, new.clone()), new);
    }
}
