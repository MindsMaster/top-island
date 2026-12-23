/// position_ms 为 anchor_epoch_ms 时刻位置 按 rate 外推
#[derive(Debug, Clone, Default, PartialEq)]
pub struct MusicState {
    /// MusicProvider::name 无源为空
    pub provider: String,
    pub is_playing: bool,
    pub track: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub source_app_id: Option<String>,
    /// 带曲库前缀 如 ncm:123
    pub song_id: Option<String>,
    pub position_ms: i64,
    pub anchor_epoch_ms: i64,
    /// 播放 1 暂停或无时间轴 0
    pub rate: f64,
    pub duration_ms: Option<i64>,
    pub seek_supported: bool,
    pub artwork_url: Option<String>,
    /// 随 Command::Artwork 发回取图
    pub artwork_hash: Option<String>,
    pub lyrics_id: Option<String>,
}

#[derive(Debug, Clone)]
pub struct LyricLine {
    pub time_ms: i64,
    pub text: String,
}

#[derive(Debug, Clone)]
pub struct LyricsData {
    pub lines: Vec<LyricLine>,
    /// SMTC 无时间轴时用于估算进度
    pub duration_ms: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MusicAction {
    Play,
    Pause,
    Next,
    Prev,
    Volume,
}
