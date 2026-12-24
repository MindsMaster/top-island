//! 从界面所有 TrackBar 里认出播放进度条

/// 播放进度条刻度为 10ms
pub const TICK_MS: i64 = 10;
/// 刻度与进度回调的允许偏差
const SYNC_TOLERANCE_MS: i64 = 1500;
const STEP_MS: i64 = 500;
/// 须让百格音量条走不满三步
const STEP_TOLERANCE_MS: i64 = 150;
const CONFIRM_STEPS: u32 = 3;
const LOST_SAMPLES: u32 = 15;
const CAPACITY: usize = 16;

#[derive(Debug, Clone, Copy, Default)]
struct Slider {
    this: usize,
    max: i32,
    pos: i32,
    /// 上一步的刻度与播放进度
    step_from: Option<(i32, i64)>,
    steps: u32,
    /// 认定过的换量程后只需一步
    proven: bool,
}

impl Slider {
    fn in_sync(&self, position_ms: i64) -> bool {
        self.max > 0
            && self.pos <= self.max
            && (i64::from(self.pos) * TICK_MS - position_ms).abs() <= SYNC_TOLERANCE_MS
    }

    fn restart(&mut self) {
        self.step_from = None;
        self.steps = 0;
    }

    fn follow(&mut self, position_ms: i64) {
        if !self.in_sync(position_ms) {
            self.restart();
            return;
        }
        let Some((pos, from_ms)) = self.step_from else {
            self.step_from = Some((self.pos, position_ms));
            return;
        };
        let played = position_ms - from_ms;
        if (0..STEP_MS).contains(&played) {
            return;
        }
        let moved = i64::from(self.pos - pos) * TICK_MS;
        let followed = played > 0 && (moved - played).abs() <= STEP_TOLERANCE_MS;
        self.steps = if followed { self.steps + 1 } else { 0 };
        self.step_from = Some((self.pos, position_ms));
    }

    fn confirmed(&self) -> bool {
        self.steps >= if self.proven { 1 } else { CONFIRM_STEPS }
    }
}

#[derive(Debug, Default)]
pub struct Sliders {
    items: Vec<Slider>,
    locked: Option<usize>,
    sampled_ms: i64,
    misses: u32,
}

impl Sliders {
    pub const fn new() -> Self {
        Self {
            items: Vec::new(),
            locked: None,
            sampled_ms: 0,
            misses: 0,
        }
    }

    fn entry(&mut self, this: usize) -> &mut Slider {
        let idx = match self.items.iter().position(|s| s.this == this) {
            Some(i) => i,
            None => {
                if self.items.len() >= CAPACITY {
                    let oldest = usize::from(self.locked == Some(self.items[0].this));
                    self.items.remove(oldest);
                }
                self.items.push(Slider {
                    this,
                    ..Slider::default()
                });
                self.items.len() - 1
            }
        };
        &mut self.items[idx]
    }

    /// 换歌或同地址重建都会改量程
    pub fn set_range(&mut self, this: usize, max: i32) {
        let slider = self.entry(this);
        if slider.max == max {
            return;
        }
        slider.max = max;
        slider.restart();
        if self.locked == Some(this) {
            self.locked = None;
        }
    }

    pub fn set_pos(&mut self, this: usize, pos: i32, position_ms: i64) {
        let free = self.locked.is_none();
        let slider = self.entry(this);
        slider.pos = pos;
        slider.follow(position_ms);
        if free && slider.confirmed() {
            slider.proven = true;
            self.locked = Some(this);
            self.misses = 0;
        }
    }

    /// 暂停时进度不变 不计入
    pub fn observe(&mut self, position_ms: i64) {
        if self.sampled_ms == position_ms {
            return;
        }
        self.sampled_ms = position_ms;
        let Some(this) = self.locked else {
            return;
        };
        if self.entry(this).in_sync(position_ms) {
            self.misses = 0;
            return;
        }
        self.misses += 1;
        if self.misses >= LOST_SAMPLES {
            self.locked = None;
            let slider = self.entry(this);
            slider.proven = false;
            slider.restart();
        }
    }

    fn play_slider(&self) -> Option<&Slider> {
        self.items.iter().find(|s| self.locked == Some(s.this))
    }

    pub fn duration_ms(&self) -> Option<i64> {
        self.play_slider().map(|s| i64::from(s.max) * TICK_MS)
    }

    /// 失步时控件可能已销毁
    pub fn seekable(&self, position_ms: i64) -> Option<(usize, i32)> {
        self.play_slider()
            .filter(|s| s.in_sync(position_ms))
            .map(|s| (s.this, s.max))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BAR: usize = 1;
    const VOLUME: usize = 2;
    const REBUILT: usize = 3;

    fn play(s: &mut Sliders, this: usize, from_ms: i64, to_ms: i64, every_ms: usize) {
        for ms in (from_ms..=to_ms).step_by(every_ms) {
            s.set_pos(this, (ms / TICK_MS) as i32, ms);
            s.observe(ms);
        }
    }

    fn play_without_slider(s: &mut Sliders, from_ms: i64, to_ms: i64) {
        for ms in (from_ms..=to_ms).step_by(200) {
            s.observe(ms);
        }
    }

    fn identified() -> Sliders {
        let mut s = Sliders::default();
        s.set_range(BAR, 25_647);
        play(&mut s, BAR, 33_000, 36_000, 200);
        assert_eq!(s.duration_ms(), Some(256_470));
        s
    }

    #[test]
    fn slider_following_playback_is_identified() {
        let s = identified();
        assert_eq!(s.seekable(36_000), Some((BAR, 25_647)));
    }

    #[test]
    fn single_match_is_not_enough() {
        let mut s = Sliders::default();
        s.set_range(BAR, 25_647);
        s.set_pos(BAR, 3361, 33_615);
        s.observe(33_615);
        assert_eq!(s.duration_ms(), None);
        assert_eq!(s.seekable(33_615), None);
    }

    #[test]
    fn volume_matching_near_start_is_not_picked() {
        let mut s = Sliders::default();
        s.set_range(VOLUME, 100);
        s.set_pos(VOLUME, 92, 0);
        for ms in (0..=2_400).step_by(200) {
            s.observe(ms);
            assert_eq!(s.duration_ms(), None);
            assert_eq!(s.seekable(ms), None);
        }
    }

    #[test]
    fn volume_rising_with_playback_is_not_picked() {
        let mut s = Sliders::default();
        s.set_range(VOLUME, 100);
        for ms in (0..=2_400).step_by(100) {
            s.set_pos(VOLUME, (ms / TICK_MS).min(100) as i32, ms);
            s.observe(ms);
            assert_eq!(s.seekable(ms), None);
        }
    }

    #[test]
    fn next_track_needs_one_step_on_the_same_slider() {
        let mut s = identified();
        s.set_range(BAR, 19_375);
        s.set_pos(BAR, 0, 36_200);
        s.observe(0);
        assert_eq!(s.duration_ms(), None);
        play(&mut s, BAR, 0, 600, 200);
        assert_eq!(s.duration_ms(), Some(193_750));
    }

    #[test]
    fn replay_of_same_track_keeps_slider() {
        let mut s = identified();
        play_without_slider(&mut s, 0, 400);
        assert_eq!(s.duration_ms(), Some(256_470));
        play(&mut s, BAR, 600, 800, 200);
        assert_eq!(s.seekable(800), Some((BAR, 25_647)));
    }

    #[test]
    fn placeholder_range_below_pos_is_ignored() {
        let mut s = Sliders::default();
        s.set_range(BAR, 1000);
        play(&mut s, BAR, 33_000, 39_000, 200);
        assert_eq!(s.duration_ms(), None);
    }

    #[test]
    fn pause_neither_identifies_nor_releases() {
        let mut s = Sliders::default();
        s.set_range(BAR, 25_647);
        for _ in 0..50 {
            s.set_pos(BAR, 3_000, 30_000);
            s.observe(30_000);
        }
        assert_eq!(s.duration_ms(), None);

        let mut s = identified();
        for _ in 0..50 {
            s.observe(36_000);
        }
        assert_eq!(s.seekable(36_000), Some((BAR, 25_647)));
    }

    #[test]
    fn jump_keeps_slider_but_waits_for_sync_to_seek() {
        let mut s = identified();
        play_without_slider(&mut s, 120_000, 120_400);
        assert_eq!(s.duration_ms(), Some(256_470));
        assert_eq!(s.seekable(120_400), None);
        s.set_pos(BAR, 12_060, 120_600);
        assert_eq!(s.seekable(120_600), Some((BAR, 25_647)));
    }

    #[test]
    fn vanished_slider_is_released_and_rebuilt_one_identified() {
        let mut s = identified();
        play_without_slider(&mut s, 36_200, 42_000);
        assert_eq!(s.duration_ms(), None);
        s.set_range(REBUILT, 25_647);
        play(&mut s, REBUILT, 42_200, 45_000, 200);
        assert_eq!(s.seekable(45_000), Some((REBUILT, 25_647)));
    }

    #[test]
    fn volume_reusing_the_address_is_not_picked() {
        let mut s = Sliders::default();
        s.set_range(BAR, 25_647);
        play(&mut s, BAR, 0, 2_000, 200);
        assert!(s.seekable(2_000).is_some());
        s.set_range(BAR, 100);
        s.set_pos(BAR, 92, 2_200);
        play_without_slider(&mut s, 2_200, 2_400);
        assert_eq!(s.duration_ms(), None);
        assert_eq!(s.seekable(2_400), None);
    }

    #[test]
    fn double_speed_with_sparse_updates_is_identified() {
        let mut s = Sliders::default();
        s.set_range(BAR, 25_647);
        for ms in (30_000..=40_000).step_by(400) {
            if ms % 2_000 == 0 {
                s.set_pos(BAR, (ms / TICK_MS) as i32, ms);
            }
            s.observe(ms);
        }
        assert_eq!(s.duration_ms(), Some(256_470));
    }

    #[test]
    fn jittered_updates_are_identified() {
        let mut s = Sliders::default();
        s.set_range(BAR, 25_647);
        let jitter = [0, 60, -50, 30, -60, 50, -20];
        for (i, ms) in (30_000..=34_000).step_by(170).enumerate() {
            s.set_pos(BAR, ((ms + jitter[i % 7]) / TICK_MS) as i32, ms);
            s.observe(ms);
        }
        assert_eq!(s.duration_ms(), Some(256_470));
    }

    #[test]
    fn identified_slider_outlives_newer_ones() {
        let mut s = identified();
        for this in 100..150 {
            s.set_range(this, 100);
        }
        s.set_range(REBUILT, 25_647);
        play(&mut s, REBUILT, 36_000, 37_000, 200);
        assert_eq!(s.seekable(37_000), Some((BAR, 25_647)));
    }
}
