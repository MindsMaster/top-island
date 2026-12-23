use island_core::MusicConfig;
pub use island_state::message::IntegrationStatus;

use super::provider::MusicProvider;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GrantResult {
    Granted,
    Cancelled,
    Failed,
}

pub trait Integration: Send + Sync {
    /// 与设置页集成表 id 一致
    fn id(&self) -> &'static str;

    fn enabled(&self, music: &MusicConfig) -> bool;

    /// 首次调用才启动
    fn provider(&'static self, on_change: fn()) -> &'static dyn MusicProvider;

    fn set_wanted(&self, want: bool);

    /// 清掉写进播放器目录的文件
    fn revert(&self) {}

    fn status(&self) -> IntegrationStatus;

    /// 可能弹 UAC
    fn grant(&self) -> GrantResult;
}
