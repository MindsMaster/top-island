use std::cell::Cell;
use std::f32::consts::TAU;
use std::time::{Duration, Instant};

use gpui::{SpringConfig, SpringState};

/// Spring 低于 0.3 即停 比例须放大
pub const FULL: f32 = 100.0;
/// 尺寸和字号须停得更准
pub const FINE: f32 = 10.0;

/// 时长单位秒 回弹 0 为不过冲
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Feel {
    pub duration: f32,
    pub bounce: f32,
}

pub const HOVER: Feel = feel(0.26, 0.0);
pub const OPEN: Feel = feel(0.4, 0.12);
pub const CLOSE: Feel = feel(0.3, 0.0);
pub const SWAP: Feel = feel(0.34, 0.0);

const fn feel(duration: f32, bounce: f32) -> Feel {
    Feel { duration, bounce }
}

impl Feel {
    fn config(self) -> SpringConfig {
        let w = TAU / self.duration;
        SpringConfig::new(w * w, 2.0 * (1.0 - self.bounce) * w, 1.0)
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Spring {
    at: Instant,
    position: f32,
    velocity: f32,
    target: f32,
    feel: Feel,
}

thread_local! {
    static STILL: Cell<bool> = const { Cell::new(false) };
}

pub fn set_reduced(on: bool) {
    STILL.set(on);
}

pub fn reduced() -> bool {
    STILL.get()
}

impl Spring {
    pub fn at(value: f32, now: Instant) -> Self {
        Self {
            at: now,
            position: value,
            velocity: 0.0,
            target: value,
            feel: CLOSE,
        }
    }

    pub fn aim(&mut self, target: f32, feel: Feel, now: Instant) {
        self.advance(now);
        self.target = target;
        self.feel = feel;
        if reduced() {
            self.place(target, now);
        }
    }

    pub fn push(&mut self, speed: f32, now: Instant) {
        self.advance(now);
        if !reduced() {
            self.velocity += speed;
        }
    }

    pub fn speed(&self) -> f32 {
        self.velocity
    }

    /// 换参照系 位置与终点一起挪
    pub fn shift(&mut self, by: f32) {
        self.position += by;
        self.target += by;
    }

    pub fn place(&mut self, value: f32, now: Instant) {
        *self = Self::at(value, now);
    }

    pub fn advance(&mut self, now: Instant) {
        let elapsed = now.saturating_duration_since(self.at).as_secs_f32();
        self.at = now;
        if self.settled() {
            return;
        }
        let state = SpringState {
            position: self.position,
            velocity: self.velocity,
        };
        let next = self.feel.config().step(state, self.target, elapsed);
        self.position = next.position;
        self.velocity = next.velocity;
        if (self.position - self.target).abs() + self.velocity.abs() * 0.05 < 0.3 {
            self.position = self.target;
            self.velocity = 0.0;
        }
    }

    pub fn value(&self) -> f32 {
        self.position
    }

    pub fn target(&self) -> f32 {
        self.target
    }

    pub fn settled(&self) -> bool {
        self.position == self.target && self.velocity == 0.0
    }
}

pub type Curve = (f32, f32, f32, f32);

/// CSS 的 ease
pub const EASE: Curve = (0.25, 0.1, 0.25, 1.0);

/// CSS 的 cubic-bezier 首尾固定
pub fn curve(t: f32, (x1, y1, x2, y2): Curve) -> f32 {
    let at = |a: f32, b: f32, s: f32| {
        let r = 1.0 - s;
        3.0 * r * r * s * a + 3.0 * r * s * s * b + s * s * s
    };
    let (mut lo, mut hi) = (0.0, 1.0);
    for _ in 0..16 {
        let mid = (lo + hi) / 2.0;
        if at(x1, x2, mid) < t {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    at(y1, y2, (lo + hi) / 2.0)
}

#[derive(Debug, Clone, Copy)]
pub struct Fade {
    pub start: Instant,
    pub delay: u64,
    pub length: u64,
}

impl Fade {
    pub fn new(start: Instant, delay: u64, length: u64) -> Self {
        Self {
            start,
            delay,
            length,
        }
    }

    /// 未缓动
    pub fn linear(&self, now: Instant) -> f32 {
        let begin = self.start + Duration::from_millis(self.delay);
        let t = now.saturating_duration_since(begin).as_secs_f32() * 1000.0 / self.length as f32;
        t.min(1.0)
    }

    pub fn progress(&self, now: Instant) -> f32 {
        let t = self.linear(now);
        t * (2.0 - t)
    }
}
