use std::time::Instant;

use crate::motion::{curve, reduced, Curve};

#[derive(Debug, Clone, Copy)]
pub struct Ease {
    from: f32,
    to: f32,
    start: Instant,
    /// 毫秒
    length: f32,
    curve: Curve,
}

impl Ease {
    pub fn at(value: f32, length: f32, curve: Curve, now: Instant) -> Self {
        Self {
            from: value,
            to: value,
            start: now,
            length,
            curve,
        }
    }

    pub fn aim(&mut self, to: f32, now: Instant) {
        self.from = if reduced() { to } else { self.value(now) };
        self.to = to;
        self.start = now;
    }

    fn passed(&self, now: Instant) -> f32 {
        now.saturating_duration_since(self.start).as_secs_f32() * 1000.0 / self.length
    }

    pub fn done(&self, now: Instant) -> bool {
        self.from == self.to || self.passed(now) >= 1.0
    }

    pub fn value(&self, now: Instant) -> f32 {
        if self.done(now) {
            return self.to;
        }
        self.from + (self.to - self.from) * curve(self.passed(now), self.curve)
    }
}
