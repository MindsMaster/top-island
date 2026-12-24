use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::Instant;

use island_windows::smtc::{MediaAction, SmtcClient, SmtcSessionInfo};

use super::provider::{Control, ProviderState};
use super::push::FALLBACK_INTERVAL;
use crate::clock::now_ms;

pub static SMTC: Smtc = Smtc::new();

#[derive(Debug)]
pub struct Smtc {
    client: Mutex<SmtcClient>,
    cache: Mutex<Option<(Instant, Vec<ProviderState>)>>,
    dirty: AtomicBool,
}

impl Smtc {
    const fn new() -> Self {
        Self {
            client: Mutex::new(SmtcClient::new()),
            cache: Mutex::new(None),
            dirty: AtomicBool::new(false),
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, SmtcClient> {
        self.client.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn invalidate(&self) {
        self.dirty.store(true, Ordering::Release);
    }

    pub fn sessions(&self) -> Vec<ProviderState> {
        self.refreshed(|| {
            // 持锁方可能在阻塞 回旧缓存
            let sessions = self.client.try_lock().ok()?.sessions();
            Some(sessions.into_iter().filter_map(state_from).collect())
        })
    }

    fn refreshed(&self, read: impl FnOnce() -> Option<Vec<ProviderState>>) -> Vec<ProviderState> {
        let mut cache = self.cache.lock().unwrap_or_else(|e| e.into_inner());
        let due = cache
            .as_ref()
            .is_none_or(|(at, _)| at.elapsed() >= FALLBACK_INTERVAL);
        // 先清位 读取期间的新事件再置位
        if self.dirty.swap(false, Ordering::AcqRel) || due {
            match read() {
                Some(sessions) => *cache = Some((Instant::now(), sessions)),
                None => self.invalidate(),
            }
        }
        cache.as_ref().map(|(_, s)| s.clone()).unwrap_or_default()
    }

    pub fn control(&self, app: &str, action: Control) -> bool {
        let mut client = self.lock();
        let action = match action {
            Control::Seek(ms) => return client.seek(app, ms.max(0)).is_ok(),
            Control::Play => MediaAction::Play,
            Control::Pause => MediaAction::Pause,
            Control::Next => MediaAction::Next,
            Control::Prev => MediaAction::Prev,
        };
        client.control(app, action);
        true
    }

    pub fn artwork(&self, app: &str) -> Option<Vec<u8>> {
        self.lock().thumbnail(app)
    }
}

fn state_from(info: SmtcSessionInfo) -> Option<ProviderState> {
    if info.title.is_empty() && info.app.is_empty() {
        return None;
    }
    let has_timeline = info.duration_ms > 0;
    Some(ProviderState {
        is_playing: info.playing,
        title: info.title,
        artist: info.artist,
        album: None,
        source_app_id: info.app,
        song_id: None,
        position_ms: if has_timeline { info.position_ms } else { 0 },
        anchor_epoch_ms: now_ms(),
        rate: if info.playing && has_timeline {
            1.0
        } else {
            0.0
        },
        duration_ms: has_timeline.then_some(info.duration_ms),
        seek_supported: info.seek_supported && has_timeline,
        artwork_url: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn song(title: &str) -> Option<Vec<ProviderState>> {
        let info = SmtcSessionInfo {
            title: title.into(),
            ..Default::default()
        };
        Some(state_from(info).into_iter().collect())
    }

    fn title(smtc: &Smtc, read: impl FnOnce() -> Option<Vec<ProviderState>>) -> String {
        smtc.refreshed(read)
            .pop()
            .map_or(String::new(), |s| s.title)
    }

    #[test]
    fn pushes_without_an_smtc_event_reuse_the_last_read() {
        let smtc = Smtc::new();
        assert_eq!(title(&smtc, || song("a")), "a");
        assert_eq!(title(&smtc, || panic!("read again")), "a");
    }

    #[test]
    fn an_event_is_read_at_once_even_after_a_busy_client() {
        let smtc = Smtc::new();
        assert_eq!(title(&smtc, || song("a")), "a");
        smtc.invalidate();
        assert_eq!(title(&smtc, || None), "a");
        assert_eq!(title(&smtc, || song("b")), "b");
        assert_eq!(title(&smtc, || panic!("read again")), "b");
    }

    #[test]
    fn an_event_during_a_read_is_not_lost() {
        let smtc = Smtc::new();
        let read = || {
            smtc.invalidate();
            song("a")
        };
        assert_eq!(title(&smtc, read), "a");
        assert_eq!(title(&smtc, || song("b")), "b");
    }
}
