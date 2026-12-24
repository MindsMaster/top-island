mod pipe;
mod qrc;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::OnceLock;

use island_core::MusicConfig;

use super::integration::{GrantResult, Integration, IntegrationStatus};
use super::provider::MusicProvider;
use super::sideload;
use crate::clock::now_ms;
use pipe::QqPipeProvider;

const EXE: &str = "QQMusic.exe";
/// 旧版无本机接口 会一直连不上
const CONNECT_GRACE_MS: i64 = 15_000;

#[derive(Debug)]
pub struct QqMusic {
    pipe: OnceLock<QqPipeProvider>,
    wanted: AtomicBool,
}

pub static QQMUSIC: QqMusic = QqMusic {
    pipe: OnceLock::new(),
    wanted: AtomicBool::new(false),
};

impl Integration for QqMusic {
    fn id(&self) -> &'static str {
        "qqmusic"
    }

    fn enabled(&self, music: &MusicConfig) -> bool {
        music.qqmusic_bridge
    }

    fn provider(&'static self, on_change: fn()) -> &'static dyn MusicProvider {
        self.pipe
            .get_or_init(|| QqPipeProvider::start(&self.wanted, on_change))
    }

    fn set_wanted(&self, want: bool) {
        self.wanted.store(want, Ordering::Release);
    }

    fn status(&self) -> IntegrationStatus {
        let pipe = self.pipe.get();
        if pipe.is_some_and(QqPipeProvider::is_connected) {
            return IntegrationStatus::Connected;
        }
        let Some(started) = sideload::started_ms(EXE) else {
            return IntegrationStatus::NotDetected;
        };
        let waited = pipe
            .and_then(QqPipeProvider::waiting_since_ms)
            .map_or(0, |since| now_ms() - since.max(started));
        if waited < CONNECT_GRACE_MS {
            IntegrationStatus::Connecting
        } else {
            IntegrationStatus::Unsupported
        }
    }

    /// 不写文件 无需授权
    fn grant(&self) -> GrantResult {
        GrantResult::Granted
    }
}
