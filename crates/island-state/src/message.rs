use std::sync::Arc;

use island_agents::{AgentSession, AgentTool, PlannerCall};
use island_core::{
    AppSettings, LyricsData, MusicAction, MusicState, NotificationItem, WeatherCity,
};
use serde_json::Value;

use crate::settings::Grant;

/// 后端到界面
#[derive(Debug, Clone)]
pub enum Event {
    Music(MusicState),
    /// 键为 MusicState 的 lyrics_id
    Lyrics(String, Option<LyricsData>),
    /// 键为 artwork_hash 或通知的图片地址
    Image(String, Option<Arc<[u8]>>),
    Integrations(Vec<Integration>),
    /// 首项为播放器 id
    Grant(String, Grant),
    Notifications(Vec<NotificationItem>),
    Clipboard(Clip),
    AgentSessions(Vec<AgentSession>),
    AgentTools(Vec<AgentTool>),
    Planner(PlannerCall),
    Weather(WeatherReply),
    /// 首项为所搜的词
    Cities(String, Vec<WeatherCity>),
    Displays(Vec<Display>),
    Sounds(Vec<Sound>),
    /// 用户取消时为 None
    SoundPicked(Option<Sound>),
    WechatKey(WechatKey),
    Update(Update),
    /// 仅由界面发起的操作失败时发
    Failed(Command, String),
}

/// 界面到后端
#[derive(Debug, Clone, PartialEq)]
pub enum Command {
    SaveSettings(Box<AppSettings>),
    /// 键名与旧版 store.json 一致
    Store(&'static str, Value),
    ClearStore,
    Music(MusicAction),
    Volume(u8),
    Seek(i64),
    Lyrics(String),
    Artwork(String),
    NotifyImage(String),
    Integrations,
    GrantIntegration(String),
    Activate {
        aumid: String,
        launch: String,
        kind: String,
    },
    Copy(String),
    /// 系统剪贴板里还是它才清空
    Uncopy(String),
    ReadClipboard,
    OpenUrl(String),
    /// None 走自动定位
    Weather(Option<Box<WeatherCity>>, Lang),
    SearchCity(String, Lang),
    Displays,
    SettleAgent(u64),
    RemoveAgentTool(String),
    CopyAgentPrompt,
    AnswerPlanner {
        id: u64,
        text: String,
        error: bool,
    },
    Sounds,
    PickSound,
    /// 循环播放 None 为停
    Ring(Option<String>),
    /// 只放一遍
    Preview(String),
    AcquireWechatKey,
    CheckUpdate,
    InstallUpdate,
    RevealData,
    OpenSettings(Option<Section>),
    Quit,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lang {
    Zh,
    En,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Clip {
    Text(String),
    Files(Vec<String>),
    Image,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sound {
    pub path: String,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Integration {
    pub id: &'static str,
    pub status: IntegrationStatus,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IntegrationStatus {
    NotDetected,
    NeedsRestart,
    Installed,
    Connecting,
    Connected,
    NoPermission,
    Conflict,
    Unsupported,
    Failed,
}

/// 定位 取数 换源都在后端做完
#[derive(Debug, Clone)]
pub struct WeatherReply {
    /// IP 定位到的城市 没定位过为空
    pub located: String,
    pub city: String,
    pub data: WeatherData,
}

#[derive(Debug, Clone)]
pub enum WeatherData {
    Msn(Value),
    /// Open-Meteo 只有当前与当天
    Basic(Value),
    Failed,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Display {
    /// GDI 设备名
    pub id: String,
    pub label: String,
    pub primary: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WechatKey {
    Missing,
    Working,
    Ready,
    Failed(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Update {
    Idle,
    Checking,
    Latest,
    Downloading(String),
    Ready(String),
    Failed(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Section {
    General,
    Appearance,
    Weather,
    Music,
    Agents,
    Messages,
    Diagnostics,
    About,
}
