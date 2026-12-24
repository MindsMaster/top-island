use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

// camelCase 兼容旧版 store.json

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    #[default]
    Auto,
    Light,
    Dark,
}

impl Theme {
    fn saved(id: &str) -> Self {
        match id {
            "" | "auto" => Self::Auto,
            // 旧版主题 id
            "light" | "cream" | "pink" | "cyberpink" | "sunset" | "mint" => Self::Light,
            _ => Self::Dark,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AgentAccess {
    #[default]
    Off,
    Read,
    Write,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AgentsConfig {
    /// 待办与日历同一份数据
    pub tasks: AgentAccess,
    pub alarms: AgentAccess,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IslandLayout {
    /// 百分比 45~300
    pub scale: f64,
    /// 隐藏时顶边线粗细 px 2~6
    pub hidden_peek: f64,
    /// 'primary' 或 GDI 设备名
    pub display_id: String,
}

impl Default for IslandLayout {
    fn default() -> Self {
        Self {
            scale: 100.0,
            hidden_peek: 3.0,
            display_id: "primary".into(),
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum LangPref {
    #[default]
    #[serde(rename = "auto")]
    Auto,
    #[serde(rename = "zh-CN")]
    ZhCn,
    #[serde(rename = "en-US")]
    EnUs,
}

/// 故障排查用 逐项停用定位问题来源
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct DiagnosticsToggles {
    pub clipboard_poll: bool,
    pub music_poll: bool,
    /// 岛上显示帧率
    pub dev_overlay: bool,
}

impl Default for DiagnosticsToggles {
    fn default() -> Self {
        Self {
            clipboard_poll: true,
            music_poll: true,
            dev_overlay: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NotificationsPrivacy {
    pub enabled: bool,
    pub blur_avatar: bool,
    pub blur_name: bool,
    pub replace_body: bool,
    /// 空则用内置默认文案
    pub body_text: String,
}

impl Default for NotificationsPrivacy {
    fn default() -> Self {
        Self {
            enabled: false,
            blur_avatar: true,
            blur_name: true,
            replace_body: true,
            body_text: String::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NotificationsConfig {
    pub enabled: bool,
    pub popup: bool,
    pub privacy: NotificationsPrivacy,
    /// 改来源应用 ShowBanner 注册表
    pub suppress_banner: bool,
    /// 需先在设置里获取密钥
    pub wechat: bool,
}

impl Default for NotificationsConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            popup: true,
            privacy: NotificationsPrivacy::default(),
            suppress_banner: false,
            wechat: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct MusicConfig {
    /// 网易云进程内增强
    pub netease_bridge: bool,
    pub kugou_bridge: bool,
    pub qqmusic_bridge: bool,
}

impl Default for MusicConfig {
    fn default() -> Self {
        Self {
            netease_bridge: true,
            kugou_bridge: true,
            qqmusic_bridge: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WeatherCity {
    /// OSM 对象如 r2769829 GeoNames 如 g1816670
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub admin: String,
    #[serde(default)]
    pub country: String,
    pub lat: f64,
    pub lon: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct WeatherConfig {
    pub auto: bool,
    pub cities: Vec<WeatherCity>,
    /// "auto" 或 cities 里的 id
    pub active: String,
}

impl Default for WeatherConfig {
    fn default() -> Self {
        Self {
            auto: true,
            cities: Vec::new(),
            active: "auto".into(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppSettings {
    pub theme: Theme,
    pub island: IslandLayout,
    pub lang: LangPref,
    pub notifications: NotificationsConfig,
    pub diagnostics: DiagnosticsToggles,
    pub music: MusicConfig,
    pub agents: AgentsConfig,
    /// 仅打包版实际生效
    pub auto_launch: bool,
    pub weather: WeatherConfig,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self::from_value(Value::Null)
    }
}

impl AppSettings {
    pub fn from_value(saved: Value) -> Self {
        let mut island: IslandLayout = patch(&saved["island"]);
        island.scale = island.scale.clamp(45.0, 300.0);
        // 旧版可存到 20
        island.hidden_peek = island.hidden_peek.clamp(2.0, 6.0);

        let mut notifications: NotificationsConfig = patch(&saved["notifications"]);
        notifications.privacy = match &saved["notifications"]["privacy"] {
            // 旧版为布尔
            Value::Bool(enabled) => NotificationsPrivacy {
                enabled: *enabled,
                ..Default::default()
            },
            privacy => patch(privacy),
        };

        let mut weather: WeatherConfig = patch(&saved["weather"]);
        weather.cities = saved["weather"]["cities"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|city| WeatherCity::deserialize(city).ok())
            .collect();

        Self {
            theme: Theme::saved(saved["theme"].as_str().unwrap_or_default()),
            island,
            lang: LangPref::deserialize(&saved["lang"]).unwrap_or_default(),
            notifications,
            diagnostics: patch(&saved["diagnostics"]),
            music: patch(&saved["music"]),
            agents: patch(&saved["agents"]),
            auto_launch: saved["autoLaunch"].as_bool().unwrap_or(true),
            weather,
        }
    }
}

pub fn patch<T: Default + Serialize + DeserializeOwned>(saved: &Value) -> T {
    let mut out = T::default();
    for (key, value) in saved.as_object().into_iter().flatten() {
        let mut next = json!(out);
        next[key] = value.clone();
        if let Ok(good) = T::deserialize(next) {
            out = good;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 0.0.4 写出的形状
    fn released() -> Value {
        json!({
            "theme": "cyberpink",
            "customTheme": { "a": "#6d4bce", "b": "#e0508f", "accent": "#ff7ab8" },
            "island": { "scale": 125.0, "hiddenPeek": 20.0, "displayId": r"\\.\DISPLAY2" },
            "lang": "en-US",
            "notifications": {
                "enabled": true,
                "popup": false,
                "privacy": {
                    "enabled": true,
                    "blurAvatar": false,
                    "blurName": true,
                    "replaceBody": false,
                    "bodyText": "有新消息"
                },
                "suppressBanner": true,
                "wechat": true
            },
            "diagnostics": { "clipboardPoll": false, "musicPoll": true, "devOverlay": true },
            "music": { "neteaseBridge": false, "kugouBridge": true, "qqmusicBridge": false },
            "autoLaunch": false,
            "weatherSky": true,
            "weather": {
                "auto": false,
                "cities": [{
                    "id": "r2769824", "name": "朝阳县", "admin": "辽宁省 朝阳市",
                    "country": "中国", "lat": 41.57, "lon": 120.43
                }],
                "active": "r2769824"
            }
        })
    }

    /// 重新设计后写出的形状
    fn current() -> Value {
        let mut v = released();
        let map = v.as_object_mut().unwrap();
        map.remove("customTheme");
        map.remove("weatherSky");
        v["theme"] = json!("light");
        v["island"]["hiddenPeek"] = json!(4.0);
        v["agents"] = json!({ "tasks": "write", "alarms": "read" });
        v
    }

    #[test]
    fn current_store_round_trips() {
        let s = AppSettings::from_value(current());
        assert_eq!(serde_json::to_value(&s).unwrap(), current());
    }

    #[test]
    fn released_store_keeps_every_setting_still_in_use() {
        let s = AppSettings::from_value(released());
        let mut want = current();
        want["island"]["hiddenPeek"] = json!(6.0);
        want["agents"] = json!({ "tasks": "off", "alarms": "off" });
        assert_eq!(serde_json::to_value(&s).unwrap(), want);
    }

    #[test]
    fn defaults_match_old_frontend() {
        let want = json!({
            "theme": "auto",
            "island": { "scale": 100.0, "hiddenPeek": 3.0, "displayId": "primary" },
            "lang": "auto",
            "notifications": {
                "enabled": false,
                "popup": true,
                "privacy": {
                    "enabled": false,
                    "blurAvatar": true,
                    "blurName": true,
                    "replaceBody": true,
                    "bodyText": ""
                },
                "suppressBanner": false,
                "wechat": false
            },
            "diagnostics": { "clipboardPoll": true, "musicPoll": true, "devOverlay": false },
            "music": { "neteaseBridge": true, "kugouBridge": true, "qqmusicBridge": true },
            "agents": { "tasks": "off", "alarms": "off" },
            "autoLaunch": true,
            "weather": { "auto": true, "cities": [], "active": "auto" }
        });
        assert_eq!(serde_json::to_value(AppSettings::default()).unwrap(), want);
        for broken in [json!({}), json!([1]), json!("x"), json!(3)] {
            assert_eq!(AppSettings::from_value(broken), AppSettings::default());
        }
    }

    #[test]
    fn missing_field_keeps_its_neighbours() {
        let s = AppSettings::from_value(json!({
            "island": { "scale": 150 },
            "notifications": { "enabled": true, "privacy": { "enabled": true } },
            "music": { "neteaseBridge": false },
            "agents": { "tasks": "read" }
        }));
        assert_eq!((s.island.scale, s.island.hidden_peek), (150.0, 3.0));
        assert_eq!(s.island.display_id, "primary");
        assert!(s.notifications.enabled && s.notifications.popup);
        assert!(s.notifications.privacy.enabled && s.notifications.privacy.replace_body);
        assert!(!s.music.netease_bridge && s.music.kugou_bridge);
        assert_eq!(s.agents.tasks, AgentAccess::Read);
        assert_eq!(s.agents.alarms, AgentAccess::Off);
        assert!(s.auto_launch);
    }

    #[test]
    fn broken_field_falls_back_alone() {
        let mut raw = current();
        raw["theme"] = json!(7);
        raw["island"]["scale"] = json!("大");
        raw["lang"] = json!("fr");
        raw["notifications"]["popup"] = json!(null);
        raw["notifications"]["privacy"]["blurName"] = json!([]);
        raw["agents"]["tasks"] = json!("all");
        raw["autoLaunch"] = json!("no");
        raw["diagnostics"] = json!(null);
        raw["weather"]["active"] = json!(1);
        let cities = raw["weather"]["cities"].as_array_mut().unwrap();
        cities.insert(0, json!({ "id": "r1" }));
        cities.push(json!(null));

        let mut want = AppSettings::from_value(current());
        want.theme = Theme::Auto;
        want.island.scale = 100.0;
        want.lang = LangPref::Auto;
        want.notifications.popup = true;
        want.notifications.privacy.blur_name = true;
        want.agents.tasks = AgentAccess::Off;
        want.auto_launch = true;
        want.diagnostics = DiagnosticsToggles::default();
        want.weather.active = "auto".into();
        assert_eq!(AppSettings::from_value(raw), want);
    }

    #[test]
    fn privacy_was_once_a_boolean() {
        let read = |v: Value| {
            AppSettings::from_value(json!({ "notifications": { "wechat": true, "privacy": v } }))
                .notifications
        };
        assert!(read(json!(true)).privacy.enabled);
        assert!(read(json!(true)).privacy.blur_avatar);
        assert!(read(json!(true)).wechat);
        assert_eq!(read(json!(false)).privacy, NotificationsPrivacy::default());
        assert_eq!(read(json!(null)).privacy, NotificationsPrivacy::default());
    }

    #[test]
    fn old_themes_become_light_or_dark() {
        let read = |id: &str| AppSettings::from_value(json!({ "theme": id })).theme;
        for id in ["light", "cream", "pink", "cyberpink", "sunset", "mint"] {
            assert_eq!(read(id), Theme::Light, "{id}");
        }
        for id in ["dark", "graphite", "aurora", "ocean", "custom"] {
            assert_eq!(read(id), Theme::Dark, "{id}");
        }
        assert_eq!(read("auto"), Theme::Auto);
        assert_eq!(read(""), Theme::Auto);
    }

    #[test]
    fn layout_numbers_stay_in_range() {
        let read = |scale: f64, peek: f64| {
            let s = json!({ "island": { "scale": scale, "hiddenPeek": peek } });
            let island = AppSettings::from_value(s).island;
            (island.scale, island.hidden_peek)
        };
        assert_eq!(read(10.0, 0.0), (45.0, 2.0));
        assert_eq!(read(900.0, 20.0), (300.0, 6.0));
        assert_eq!(read(45.0, 5.0), (45.0, 5.0));
    }
}
