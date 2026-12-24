pub mod music;
pub mod notify;
pub mod settings;
pub mod weather;

pub use music::{LyricLine, LyricsData, MusicAction, MusicState};
pub use notify::{parse_toast_payload, NotificationItem, ToastPayload};
pub use settings::{
    AgentAccess, AgentsConfig, AppSettings, DiagnosticsToggles, IslandLayout, LangPref,
    MusicConfig, NotificationsConfig, NotificationsPrivacy, WeatherCity,
};
pub use weather::{
    msn_api_key, msn_bundle_url, parse_open_meteo, parse_photon, rank_cities, CityHit, CityRank,
    IpCityInfo,
};
