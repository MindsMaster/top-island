use std::ops::{Add, Sub};
use std::time::Duration;

use jiff::ZonedDateTime;

/// 开机至今的毫秒 含睡眠
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Mono(pub i64);

impl Add<i64> for Mono {
    type Output = Self;

    fn add(self, ms: i64) -> Self {
        Self(self.0 + ms)
    }
}

impl Sub for Mono {
    type Output = i64;

    fn sub(self, from: Self) -> i64 {
        self.0 - from.0
    }
}

#[derive(Debug, Clone)]
pub struct Now {
    /// 会被用户与对时改动
    pub wall: ZonedDateTime,
    pub mono: Mono,
    /// 开机至今 不含睡眠
    pub awake: Duration,
}

impl Now {
    pub fn ms(&self) -> i64 {
        self.wall.timestamp().as_millisecond()
    }
}

/// 被盖住时不计时 悬停时停住
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Stay {
    span: i64,
    linger: i64,
    due: Mono,
    shown: bool,
    hovered: bool,
}

impl Stay {
    /// linger 为悬停离开后至少再留的毫秒
    pub(crate) fn start(&mut self, span: i64, linger: i64, now: Mono) {
        self.span = span;
        self.linger = linger;
        self.due = now + span;
    }

    pub(crate) fn show(&mut self, shown: bool, hovered: bool, now: Mono) {
        if shown && !self.shown {
            self.due = now + self.span;
        }
        if self.hovered && !hovered {
            self.due = self.due.max(now + self.linger);
        }
        self.shown = shown;
        self.hovered = hovered;
    }

    pub(crate) fn due(&self) -> Option<Mono> {
        (self.shown && !self.hovered).then_some(self.due)
    }

    pub(crate) fn over(&self, now: Mono) -> bool {
        self.due().is_some_and(|at| at <= now)
    }
}

#[cfg(test)]
pub(crate) fn wake(wall: ZonedDateTime) -> Now {
    let ms = wall.timestamp().as_millisecond();
    Now {
        wall,
        mono: Mono(ms),
        awake: Duration::from_millis(ms as u64),
    }
}

#[cfg(test)]
pub(crate) fn at(ms: i64) -> Now {
    let wall = jiff::Timestamp::from_millisecond(ms).unwrap();
    wake(wall.to_zoned_datetime(jiff::tz::TimeZone::UTC))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn time_counts_only_while_seen() {
        let mut stay = Stay::default();
        stay.start(5_000, 2_000, Mono(0));
        assert_eq!(stay.due(), None);
        stay.show(true, false, Mono(60_000));
        assert_eq!(stay.due(), Some(Mono(65_000)));
        stay.show(true, false, Mono(62_000));
        assert!(!stay.over(Mono(64_999)) && stay.over(Mono(65_000)));
        stay.show(false, false, Mono(63_000));
        stay.show(true, false, Mono(70_000));
        assert_eq!(stay.due(), Some(Mono(75_000)));
    }

    #[test]
    fn time_stops_under_the_pointer() {
        let mut stay = Stay::default();
        stay.start(5_000, 2_000, Mono(0));
        stay.show(true, true, Mono(0));
        assert!(!stay.over(Mono(60_000)));
        stay.show(true, false, Mono(1_000));
        assert_eq!(stay.due(), Some(Mono(5_000)));
        stay.show(true, true, Mono(4_000));
        stay.show(true, false, Mono(9_000));
        assert_eq!(stay.due(), Some(Mono(11_000)));
    }
}
