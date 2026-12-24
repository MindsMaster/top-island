use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Condvar, Mutex};
use std::time::Duration;

use island_core::MusicState;

use crate::event::{self, Event};
use crate::watchdog::{self, Heartbeat};

/// 事件漏发时的兜底重算 未变不推
pub const FALLBACK_INTERVAL: Duration = Duration::from_secs(2);

#[derive(Debug)]
pub struct PushSignal {
    flag: Mutex<bool>,
    cv: Condvar,
    enabled: AtomicBool,
    last: Mutex<Option<MusicState>>,
}

impl PushSignal {
    pub const fn new() -> Self {
        Self {
            flag: Mutex::new(false),
            cv: Condvar::new(),
            enabled: AtomicBool::new(false),
            last: Mutex::new(None),
        }
    }

    pub fn set_enabled(&self, on: bool) {
        if self.enabled.swap(on, Ordering::Relaxed) == on {
            return;
        }
        if on {
            self.request();
        } else {
            *self.last.lock().unwrap_or_else(|e| e.into_inner()) = None;
        }
    }

    pub fn enabled(&self) -> bool {
        self.enabled.load(Ordering::Relaxed)
    }

    pub fn request(&self) {
        if !self.enabled() {
            return;
        }
        let mut flag = self.flag.lock().unwrap_or_else(|e| e.into_inner());
        *flag = true;
        self.cv.notify_one();
    }

    fn fresh(&self, state: &MusicState) -> bool {
        let mut last = self.last.lock().unwrap_or_else(|e| e.into_inner());
        // 计算途中可能已关
        if !self.enabled() || last.as_ref() == Some(state) {
            return false;
        }
        *last = Some(state.clone());
        true
    }

    /// 先清位 计算期新请求再置位
    fn wait(&self, timeout: Duration) {
        let flag = self.flag.lock().unwrap_or_else(|e| e.into_inner());
        let (mut flag, _) = self
            .cv
            .wait_timeout_while(flag, timeout, |f| !*f)
            .unwrap_or_else(|e| e.into_inner());
        *flag = false;
    }
}

pub fn start(signal: &'static PushSignal) {
    let hb: &'static Heartbeat = watchdog::register("music-push", Duration::from_secs(10));
    let spawned = std::thread::Builder::new()
        .name("music-push".into())
        .spawn(move || loop {
            signal.wait(FALLBACK_INTERVAL);
            if !signal.enabled() {
                hb.beat();
                continue;
            }
            hb.busy(true);
            let state = super::current_state();
            hb.busy(false);
            hb.beat();
            if signal.fresh(&state) {
                event::emit(Event::Music(state));
            }
        });
    if let Err(e) = spawned {
        eprintln!("[push] 推送线程启动失败: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn switching_back_on_pushes_the_same_state_again() {
        let signal = PushSignal::new();
        let state = MusicState::default();
        assert!(!signal.fresh(&state));
        for _ in 0..2 {
            signal.set_enabled(true);
            assert!(*signal.flag.lock().unwrap());
            assert!(signal.fresh(&state));
            signal.set_enabled(true);
            assert!(!signal.fresh(&state));
            signal.wait(Duration::ZERO);
            signal.set_enabled(false);
        }
    }
}
