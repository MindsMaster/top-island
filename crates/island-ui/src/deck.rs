use std::cell::Cell;
use std::time::{Duration, Instant};

use gpui::{Point, ScrollDelta};

const NOTCH: f32 = 100.0;
const PAD_FIRST: f32 = 40.0;
const PAD_NEXT: f32 = 180.0;
const PAD_STEP: f32 = 30.0;
const IDLE: Duration = Duration::from_millis(150);
pub const SETTLE: Duration = Duration::from_millis(100);

thread_local! {
    static LINES: Cell<f32> = const { Cell::new(3.0) };
}

/// 系统设置里滚一格的行数
pub fn set_wheel_lines(lines: f32) {
    LINES.set(lines);
}

/// 向上向左为正 触摸板为小数
pub fn notches(delta: ScrollDelta) -> Point<f32> {
    match delta {
        ScrollDelta::Lines(by) => by.map(|v| v / LINES.get()),
        ScrollDelta::Pages(by) => by,
        ScrollDelta::Pixels(by) => by.map(|v| f32::from(v) / NOTCH),
    }
}

#[derive(Debug, Default)]
pub struct Step(f32);

impl Step {
    pub fn turn(&mut self, delta: ScrollDelta) -> i32 {
        let by = notches(delta).y;
        if by * self.0 < 0.0 {
            self.0 = 0.0;
        }
        // 三分之一行乘三会差一点
        self.0 += by * 1.001;
        let whole = self.0.trunc();
        self.0 -= whole;
        whole as i32
    }
}

#[derive(Debug, Clone, Copy, Default)]
pub struct Wheel {
    at: Option<Instant>,
    last: f32,
    pad: bool,
    turned: bool,
    sum: f32,
    peak: f32,
}

impl Wheel {
    /// notches 向下为正 触摸板为小数
    pub fn turn(&mut self, notches: f32, now: Instant) -> i32 {
        if notches == 0.0 {
            return 0;
        }
        let idle = self
            .at
            .is_none_or(|at| now.saturating_duration_since(at) > IDLE);
        if idle || notches * self.last < 0.0 {
            *self = Self::default();
        }
        self.at = Some(now);
        self.last = notches;
        let whole = notches.round();
        if !self.pad && whole != 0.0 && (notches - whole).abs() < 1e-3 {
            return whole as i32;
        }
        self.pad = true;
        let size = notches.abs() * NOTCH;
        self.peak = size.max(self.peak * 0.98);
        // 惯性逐次变小 不计距离
        if self.turned && size < self.peak * 0.85 {
            return 0;
        }
        self.sum += if self.turned {
            size.min(PAD_STEP)
        } else {
            size
        };
        if self.sum < if self.turned { PAD_NEXT } else { PAD_FIRST } {
            return 0;
        }
        self.sum = 0.0;
        self.turned = true;
        notches.signum() as i32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Hand {
        wheel: Wheel,
        now: Instant,
        page: i32,
    }

    impl Hand {
        fn new() -> Self {
            Self {
                wheel: Wheel::default(),
                now: Instant::now(),
                page: 0,
            }
        }

        fn roll(&mut self, steps: &[f32], gap: u64) -> i32 {
            for step in steps {
                self.page = (self.page + self.wheel.turn(*step, self.now)).clamp(0, 7);
                self.now += Duration::from_millis(gap);
            }
            self.page
        }

        fn pad(&mut self, pixels: impl IntoIterator<Item = f32>) -> i32 {
            for step in pixels {
                self.roll(&[step / NOTCH], 16);
            }
            self.page
        }

        fn rest(&mut self) {
            self.now += Duration::from_millis(300);
        }
    }

    fn glide(peak: f32) -> impl Iterator<Item = f32> {
        (0..60).map(move |i| peak * 0.94f32.powi(i))
    }

    #[test]
    fn every_notch_is_a_page_however_fast() {
        let mut hand = Hand::new();
        assert_eq!(hand.roll(&[1.0; 7], 12), 7);
        assert_eq!(hand.roll(&[-1.0; 3], 0), 4);
        assert_eq!(hand.roll(&[1.0, -1.0, -1.0], 5), 3);
    }

    #[test]
    fn several_notches_at_once_turn_several_pages() {
        let mut hand = Hand::new();
        assert_eq!(hand.roll(&[3.0], 400), 3);
        assert_eq!(hand.roll(&[-2.0], 400), 1);
        assert_eq!(hand.roll(&[20.0], 400), 7);
    }

    #[test]
    fn a_light_swipe_turns_one_page() {
        let mut hand = Hand::new();
        assert_eq!(hand.pad(glide(90.0)), 1);
        hand.rest();
        assert_eq!(
            hand.pad([5.0, 20.0, 50.0, 90.0].into_iter().chain(glide(110.0))),
            2
        );
        hand.rest();
        assert_eq!(hand.pad([20.0, 120.0].into_iter().chain(glide(240.0))), 3);
    }

    #[test]
    fn a_long_swipe_keeps_turning_and_reverses_at_once() {
        let mut hand = Hand::new();
        assert_eq!(hand.pad([20.0; 40]), 5);
        assert_eq!(hand.pad([-20.0; 3]), 4);
    }
}
