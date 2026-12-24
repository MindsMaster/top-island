use std::sync::Arc;

use island_core::{LyricLine, LyricsData, MusicAction, MusicState};

use crate::message::Command;
use crate::tone::Tone;
use crate::{Mono, Now};

const PLAY_HOLD_MS: i64 = 2000;
const SEEK_HOLD_MS: i64 = 3000;
/// 切换会话时会短暂推来空状态
const CLEAR_DELAY_MS: i64 = 4000;
const COVER_RETRY_MS: i64 = 30_000;

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Anchor {
    pub position: i64,
    pub epoch: i64,
    pub rate: f64,
}

pub fn extrapolate(anchor: Anchor, now: i64, duration: i64) -> i64 {
    let moved = (now - anchor.epoch) as f64 * anchor.rate;
    let raw = anchor.position + moved as i64;
    let capped = if duration > 0 { raw.min(duration) } else { raw };
    capped.max(0)
}

/// 未到首句为 None
pub fn lyric_at(lines: &[LyricLine], position: i64) -> Option<usize> {
    lines
        .partition_point(|l| l.time_ms <= position)
        .checked_sub(1)
}

pub fn format_time(ms: i64) -> String {
    let total = ms.max(0) / 1000;
    format!("{}:{:02}", total / 60, total % 60)
}

fn identity(song_id: &str, title: &str, artist: &str) -> String {
    if song_id.is_empty() {
        format!("{title}|{artist}")
    } else {
        song_id.into()
    }
}

/// 界面排一行 换行符要去掉
fn flat(text: &str) -> String {
    text.trim().replace(['\r', '\n'], " ")
}

fn bare(name: Option<&str>) -> String {
    let name = name.unwrap_or_default();
    flat(name.trim_matches(|c: char| c == '"' || c.is_whitespace()))
}

#[derive(Debug, Clone, Default)]
pub struct Music {
    pub loaded: bool,
    pub playing: bool,
    pub track: String,
    pub artist: String,
    pub album: String,
    pub duration: i64,
    pub lyrics: Vec<LyricLine>,
    pub cover: Option<Arc<[u8]>>,
    /// 界面解出封面后写入
    pub tone: Option<Tone>,
    song_id: String,
    seek_supported: bool,
    cover_key: String,
    lyrics_id: String,
    anchor: Anchor,
    scrub: Option<i64>,
    last: Option<MusicState>,
    played_at: Option<Mono>,
    sought_at: Option<Mono>,
    clear_at: Option<Mono>,
    recheck_at: Option<Mono>,
    cover_at: Option<Mono>,
    paused_for_ring: bool,
}

impl Music {
    pub fn take(&mut self, state: MusicState, now: &Now, out: &mut Vec<Command>) {
        self.apply(&state, now, out);
        self.last = Some(state);
    }

    fn apply(&mut self, state: &MusicState, now: &Now, out: &mut Vec<Command>) {
        if state.track.as_ref().is_none_or(String::is_empty) {
            self.clear_at.get_or_insert(now.mono + CLEAR_DELAY_MS);
            return;
        }
        self.clear_at = None;
        let track = bare(state.track.as_deref());
        let artist = bare(state.artist.as_deref());
        let song_id = state.song_id.as_deref().unwrap_or_default();
        let changed = self.loaded
            && identity(song_id, &track, &artist)
                != identity(&self.song_id, &self.track, &self.artist);

        self.loaded = true;
        self.track = track;
        self.artist = artist;
        self.album = state.album.clone().unwrap_or_default();
        self.song_id = song_id.into();
        self.duration = state.duration_ms.unwrap_or(0);
        self.seek_supported = state.seek_supported;

        // 点击后暂以本地为准 防推送回跳
        if changed || !held(self.played_at, PLAY_HOLD_MS, now) {
            self.playing = state.is_playing;
        }

        let sources = [&state.artwork_url, &state.artwork_hash];
        let cover_key = sources
            .into_iter()
            .flatten()
            .find(|s| !s.is_empty())
            .cloned()
            .unwrap_or_default();
        if (changed || !cover_key.is_empty()) && cover_key != self.cover_key {
            if cover_key.is_empty() {
                self.cover = None;
                self.tone = None;
            } else {
                out.push(Command::Artwork(cover_key.clone()));
            }
            self.cover_key = cover_key;
            self.cover_at = None;
        }

        if changed {
            self.scrub = None;
            self.sought_at = None;
            self.lyrics.clear();
            self.lyrics_id.clear();
        }

        // 防服务端旧位置拽回锚点
        let rate = if self.playing { speed(state.rate) } else { 0.0 };
        if self.scrub.is_none() && !held(self.sought_at, SEEK_HOLD_MS, now) {
            self.anchor = Anchor {
                position: state.position_ms,
                epoch: match state.anchor_epoch_ms {
                    0 => now.ms(),
                    epoch => epoch,
                },
                rate,
            };
        } else {
            self.anchor.rate = rate;
        }

        if let Some(id) = state.lyrics_id.as_ref().filter(|id| **id != self.lyrics_id) {
            self.lyrics_id.clone_from(id);
            out.push(Command::Lyrics(id.clone()));
        }
    }

    fn clear(&mut self) {
        *self = Self {
            scrub: self.scrub,
            last: self.last.take(),
            played_at: self.played_at,
            sought_at: self.sought_at,
            recheck_at: self.recheck_at,
            paused_for_ring: self.paused_for_ring,
            ..Self::default()
        };
    }

    pub fn set_lyrics(&mut self, id: &str, data: Option<LyricsData>) {
        if let Some(data) = data.filter(|_| id == self.lyrics_id) {
            self.lyrics = data.lines;
            for line in &mut self.lyrics {
                line.text = flat(&line.text);
            }
        }
    }

    pub fn is_cover(&self, key: &str) -> bool {
        !self.cover_key.is_empty() && key == self.cover_key
    }

    pub fn set_cover(&mut self, key: &str, bytes: Option<Arc<[u8]>>, now: Mono) {
        if self.is_cover(key) {
            self.cover_at = bytes.is_none().then_some(now + COVER_RETRY_MS);
            self.cover = bytes;
            if self.cover.is_none() {
                self.tone = None;
            }
        }
    }

    pub fn position(&self, now: i64) -> i64 {
        self.scrub
            .unwrap_or_else(|| extrapolate(self.anchor, now, self.duration))
    }

    pub fn line(&self, now: i64) -> Option<usize> {
        lyric_at(&self.lyrics, self.position(now))
    }

    pub fn lyric(&self, now: i64) -> &str {
        self.line(now).map_or("", |i| &self.lyrics[i].text)
    }

    pub fn has_timeline(&self) -> bool {
        self.duration > 0
    }

    pub fn seekable(&self) -> bool {
        self.seek_supported && self.has_timeline()
    }

    pub fn showing(&self) -> bool {
        self.loaded && self.playing
    }

    pub fn due(&self) -> Option<Mono> {
        [self.clear_at, self.recheck_at, self.cover_at]
            .into_iter()
            .flatten()
            .min()
    }

    /// 只含歌词切行 进度条另行刷新
    pub fn next(&self, now: i64) -> Option<i64> {
        let Anchor {
            position,
            epoch,
            rate,
        } = self.anchor;
        if rate <= 0.0 || self.scrub.is_some() {
            return None;
        }
        let line = self.lyrics.get(self.line(now).map_or(0, |i| i + 1))?;
        if self.has_timeline() && line.time_ms > self.duration {
            return None;
        }
        let wait = (line.time_ms - position) as f64 / rate;
        Some((epoch + wait.ceil() as i64).max(now + 1))
    }

    pub fn tick(&mut self, now: &Now, out: &mut Vec<Command>) {
        if self.clear_at.is_some_and(|at| now.mono >= at) {
            self.clear();
        }
        if self.cover_at.take_if(|at| now.mono >= *at).is_some() {
            out.push(Command::Artwork(self.cover_key.clone()));
        }
        if self.recheck_at.is_some_and(|at| now.mono >= at) {
            self.recheck_at = None;
            // 推送去重 操作失败时不会再推
            if let Some(last) = self.last.clone() {
                self.apply(&last, now, out);
            }
        }
    }

    fn play(&mut self, on: bool, now: &Now, out: &mut Vec<Command>) {
        out.push(Command::Music(if on {
            MusicAction::Play
        } else {
            MusicAction::Pause
        }));
        self.playing = on;
        self.played_at = Some(now.mono);
        self.recheck_at = self.recheck_at.max(Some(now.mono + PLAY_HOLD_MS));
        // 重设锚点防进度跳变
        let now = now.ms();
        self.rest_at(extrapolate(self.anchor, now, self.duration), now);
    }

    fn rest_at(&mut self, position: i64, now: i64) {
        self.anchor = Anchor {
            position,
            epoch: now,
            rate: if self.playing {
                speed(self.anchor.rate)
            } else {
                0.0
            },
        };
    }

    pub fn toggle(&mut self, now: &Now, out: &mut Vec<Command>) {
        self.play(!self.playing, now, out);
    }

    /// 只恢复自己暂停的那次
    pub fn ring(&mut self, on: bool, now: &Now, out: &mut Vec<Command>) {
        if on {
            if self.playing {
                self.play(false, now, out);
                self.paused_for_ring = true;
            }
        } else if std::mem::take(&mut self.paused_for_ring) && !self.playing {
            self.play(true, now, out);
        }
    }

    pub fn scrub(&mut self, position: i64) {
        self.scrub = Some(position);
    }

    pub fn scrubbing(&self) -> bool {
        self.scrub.is_some()
    }

    pub fn drop_scrub(&mut self) {
        self.scrub = None;
    }

    pub fn seek(&mut self, position: i64, now: &Now, out: &mut Vec<Command>) {
        let end = if self.has_timeline() {
            self.duration
        } else {
            i64::MAX
        };
        let position = position.clamp(0, end);
        self.scrub = None;
        self.sought_at = Some(now.mono);
        self.recheck_at = self.recheck_at.max(Some(now.mono + SEEK_HOLD_MS));
        self.rest_at(position, now.ms());
        out.push(Command::Seek(position));
    }
}

fn held(since: Option<Mono>, ms: i64, now: &Now) -> bool {
    since.is_some_and(|at| now.mono - at < ms)
}

fn speed(rate: f64) -> f64 {
    if rate == 0.0 {
        1.0
    } else {
        rate
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::time::at;

    fn anchor(position: i64, epoch: i64, rate: f64) -> Anchor {
        Anchor {
            position,
            epoch,
            rate,
        }
    }

    #[test]
    fn playing_moves_with_time() {
        assert_eq!(extrapolate(anchor(10_000, 1_000, 1.0), 3_500, 0), 12_500);
        assert_eq!(extrapolate(anchor(10_000, 1_000, 2.0), 3_500, 0), 15_000);
    }

    #[test]
    fn paused_stays_put() {
        assert_eq!(extrapolate(anchor(10_000, 1_000, 0.0), 99_000, 0), 10_000);
    }

    #[test]
    fn position_stops_at_the_end() {
        let end = extrapolate(anchor(170_000, 0, 1.0), 20_000, 177_900);
        assert_eq!(end, 177_900);
    }

    #[test]
    fn unknown_duration_has_no_end() {
        assert_eq!(extrapolate(anchor(170_000, 0, 1.0), 20_000, 0), 190_000);
    }

    #[test]
    fn position_never_goes_negative() {
        assert_eq!(extrapolate(anchor(500, 10_000, 1.0), 0, 0), 0);
    }

    fn lines() -> Vec<LyricLine> {
        [(0, "a"), (8_275, "b"), (11_793, "c"), (13_597, "d")]
            .map(|(time_ms, text)| LyricLine {
                time_ms,
                text: text.into(),
            })
            .into()
    }

    #[test]
    fn no_lyrics_no_line() {
        assert_eq!(lyric_at(&[], 5_000), None);
    }

    #[test]
    fn nothing_before_the_first_line() {
        assert_eq!(lyric_at(&lines()[1..], 1_000), None);
    }

    #[test]
    fn takes_the_last_line_reached() {
        assert_eq!(lyric_at(&lines(), 9_000), Some(1));
        assert_eq!(lyric_at(&lines(), 11_793), Some(2));
        assert_eq!(lyric_at(&lines(), 999_999), Some(3));
    }

    #[test]
    fn zero_hits_a_line_at_zero() {
        assert_eq!(lyric_at(&lines(), 0), Some(0));
    }

    #[test]
    fn times_read_as_minutes_and_seconds() {
        assert_eq!(format_time(0), "0:00");
        assert_eq!(format_time(65_000), "1:05");
        assert_eq!(format_time(177_900), "2:57");
        assert_eq!(format_time(-5_000), "0:00");
    }

    #[test]
    fn track_is_known_by_song_id_first() {
        assert_eq!(identity("2088141882", "Upset", "Brent"), "2088141882");
        assert_eq!(identity("", "Upset", "Brent"), "Upset|Brent");
    }

    const NOW: i64 = 1_790_000_000_000;

    fn state(track: &str, position: i64, at: i64, playing: bool) -> MusicState {
        MusicState {
            provider: "netease".into(),
            is_playing: playing,
            track: Some(format!(" \"{track}\" ")),
            artist: Some("歌手".into()),
            song_id: Some(format!("ncm:{track}")),
            position_ms: position,
            anchor_epoch_ms: at,
            rate: if playing { 1.0 } else { 0.0 },
            duration_ms: Some(60_000),
            seek_supported: true,
            artwork_hash: Some(format!("cover-{track}")),
            lyrics_id: Some(format!("lyric-{track}")),
            ..MusicState::default()
        }
    }

    fn next(m: &Music, now: i64) -> Option<i64> {
        m.due().map(|at| at.0).into_iter().chain(m.next(now)).min()
    }

    fn lyrics() -> Option<LyricsData> {
        Some(LyricsData { lines: lines() })
    }

    fn started() -> Music {
        let mut m = Music::default();
        let mut out = Vec::new();
        m.take(state("甲", 9_000, NOW, true), &at(NOW), &mut out);
        assert_eq!(
            out,
            [
                Command::Artwork("cover-甲".into()),
                Command::Lyrics("lyric-甲".into())
            ]
        );
        m.set_lyrics("lyric-甲", lyrics());
        m
    }

    #[test]
    fn follows_the_pushed_anchor() {
        let m = started();
        assert!(m.showing() && m.seekable());
        assert_eq!((m.track.as_str(), m.artist.as_str()), ("甲", "歌手"));
        assert_eq!(m.position(NOW + 1_500), 10_500);
        assert_eq!(m.lyric(NOW), "b");
        assert_eq!(m.position(NOW + 999_999), 60_000);
    }

    #[test]
    fn every_text_fits_one_line() {
        let mut m = Music::default();
        m.take(state("甲\n乙", 0, NOW, true), &at(NOW), &mut Vec::new());
        assert_eq!(m.track, "甲 乙");
        let mut data = lyrics().unwrap();
        data.lines[0].text = " 一\n二 ".into();
        m.set_lyrics("lyric-甲\n乙", Some(data));
        assert_eq!(m.lyrics[0].text, "一 二");
    }

    #[test]
    fn wakes_when_the_lyric_changes() {
        let mut m = started();
        assert_eq!(next(&m, NOW), Some(NOW + 2_793));
        assert_eq!(m.lyric(NOW + 2_792), "b");
        assert_eq!(m.lyric(NOW + 2_793), "c");
        assert_eq!(next(&m, NOW + 2_793), Some(NOW + 4_597));
        assert_eq!(next(&m, NOW + 4_597), None);
        let mut fast = state("甲", 9_000, NOW, true);
        fast.rate = 1.3;
        m.take(fast, &at(NOW), &mut Vec::new());
        let turn = next(&m, NOW).unwrap();
        assert_eq!((m.lyric(turn - 1), m.lyric(turn)), ("b", "c"));
        m.take(state("甲", 9_000, NOW, false), &at(NOW), &mut Vec::new());
        assert_eq!(next(&m, NOW), None);
    }

    #[test]
    fn same_track_asks_for_nothing_again() {
        let mut m = started();
        let mut out = Vec::new();
        m.take(
            state("甲", 20_000, NOW + 100, true),
            &at(NOW + 100),
            &mut out,
        );
        let mut bare = state("甲", 20_000, NOW + 100, true);
        bare.artwork_hash = None;
        bare.lyrics_id = None;
        m.take(bare, &at(NOW + 100), &mut out);
        assert!(out.is_empty());
        assert_eq!(m.lyrics.len(), 4);
        m.set_cover("cover-甲", Some(Arc::from([1u8])), Mono(NOW));
    }

    #[test]
    fn next_track_drops_lyrics_and_late_answers() {
        let mut m = started();
        m.set_cover("cover-甲", Some(Arc::from([1u8])), Mono(NOW));
        m.tone = Some(crate::tone::DONE);
        let mut out = Vec::new();
        m.take(state("乙", 0, NOW, true), &at(NOW), &mut out);
        assert_eq!(out.len(), 2);
        assert!(m.lyrics.is_empty());
        m.set_lyrics("lyric-甲", lyrics());
        assert!(m.lyrics.is_empty());
        m.set_cover("cover-甲", None, Mono(NOW));
        assert!(m.cover.is_some() && m.tone.is_some());
        m.set_cover("cover-乙", None, Mono(NOW));
        assert!(m.cover.is_none() && m.tone.is_none());
        let mut plain = state("丙", 0, NOW, true);
        plain.artwork_hash = None;
        plain.artwork_url = Some("https://p1.music.126.net/x.jpg".into());
        out.clear();
        m.take(plain, &at(NOW), &mut out);
        assert_eq!(
            out[0],
            Command::Artwork("https://p1.music.126.net/x.jpg".into())
        );
    }

    #[test]
    fn missing_cover_on_a_new_track_clears_the_old() {
        let mut m = started();
        m.set_cover("cover-甲", Some(Arc::from([1u8])), Mono(NOW));
        let mut bare = state("乙", 0, NOW, true);
        bare.artwork_hash = None;
        m.take(bare, &at(NOW), &mut Vec::new());
        assert!(m.cover.is_none());
        m.set_cover("", Some(Arc::from([1u8])), Mono(NOW));
    }

    #[test]
    fn brief_empty_state_is_ignored() {
        let mut m = started();
        let mut out = Vec::new();
        m.take(MusicState::default(), &at(NOW), &mut out);
        m.take(MusicState::default(), &at(NOW + 3_000), &mut out);
        m.tick(&at(NOW + 3_999), &mut out);
        assert!(m.loaded);
        m.take(state("甲", 0, NOW, true), &at(NOW + 3_999), &mut out);
        m.tick(&at(NOW + 9_000), &mut out);
        assert!(m.loaded);
        m.take(MusicState::default(), &at(NOW + 9_000), &mut out);
        assert_eq!(next(&m, NOW + 50_000), Some(NOW + 13_000));
        m.tick(&at(NOW + 13_000), &mut out);
        assert!(!m.loaded && !m.playing && m.track.is_empty());
        assert_eq!(m.position(NOW + 20_000), 0);
        assert_eq!(next(&m, NOW + 13_000), None);
    }

    #[test]
    fn local_pause_holds_against_stale_pushes() {
        let mut m = started();
        let mut out = Vec::new();
        m.toggle(&at(NOW + 1_000), &mut out);
        assert_eq!(out, [Command::Music(MusicAction::Pause)]);
        assert!(!m.playing && !m.showing());
        m.take(
            state("甲", 10_100, NOW + 1_100, true),
            &at(NOW + 1_100),
            &mut out,
        );
        assert!(!m.playing);
        assert_eq!(m.position(NOW + 1_900), 10_100);
        m.take(
            state("乙", 0, NOW + 1_200, true),
            &at(NOW + 1_200),
            &mut out,
        );
        assert!(m.playing);
    }

    #[test]
    fn failed_pause_is_undone_after_the_hold() {
        let mut m = started();
        let mut out = Vec::new();
        m.toggle(&at(NOW + 1_000), &mut out);
        assert_eq!(next(&m, NOW + 1_000), Some(NOW + 3_000));
        m.tick(&at(NOW + 2_999), &mut out);
        assert!(!m.playing);
        m.tick(&at(NOW + 3_000), &mut out);
        assert!(m.playing);
        assert_eq!(m.position(NOW + 3_000), 12_000);
    }

    #[test]
    fn pausing_and_resuming_keeps_the_place() {
        let mut m = started();
        let mut out = Vec::new();
        m.toggle(&at(NOW + 1_000), &mut out);
        assert_eq!(m.position(NOW + 9_000), 10_000);
        m.toggle(&at(NOW + 9_000), &mut out);
        assert_eq!(out.last(), Some(&Command::Music(MusicAction::Play)));
        assert_eq!(m.position(NOW + 9_500), 10_500);
    }

    #[test]
    fn seeking_holds_against_stale_positions() {
        let mut m = started();
        let mut out = Vec::new();
        m.scrub(30_000);
        assert_eq!(m.position(NOW + 500), 30_000);
        m.take(
            state("甲", 9_500, NOW + 500, true),
            &at(NOW + 500),
            &mut out,
        );
        assert_eq!(m.position(NOW + 500), 30_000);
        m.seek(40_000, &at(NOW + 1_000), &mut out);
        assert_eq!(out, [Command::Seek(40_000)]);
        m.take(
            state("甲", 9_900, NOW + 1_100, true),
            &at(NOW + 1_100),
            &mut out,
        );
        assert_eq!(m.position(NOW + 1_500), 40_500);
        assert_eq!(next(&m, NOW + 1_500), Some(NOW + 4_000));
        m.take(
            state("甲", 40_100, NOW + 1_600, true),
            &at(NOW + 1_600),
            &mut out,
        );
        m.tick(&at(NOW + 4_000), &mut out);
        assert_eq!(m.position(NOW + 4_000), 42_500);
    }

    #[test]
    fn next_track_after_a_seek_starts_at_its_own_place() {
        let mut m = started();
        let mut out = Vec::new();
        m.seek(40_000, &at(NOW + 1_000), &mut out);
        m.scrub(50_000);
        m.take(
            state("乙", 0, NOW + 2_000, true),
            &at(NOW + 2_000),
            &mut out,
        );
        assert!(!m.scrubbing());
        assert_eq!(m.position(NOW + 2_500), 500);
    }

    #[test]
    fn giving_up_a_drag_goes_back_to_playing() {
        let mut m = started();
        m.scrub(30_000);
        assert!(m.scrubbing());
        assert_eq!(next(&m, NOW), None);
        m.drop_scrub();
        assert!(!m.scrubbing());
        assert_eq!(m.position(NOW + 500), 9_500);
        assert_eq!(next(&m, NOW), Some(NOW + 2_793));
    }

    #[test]
    fn seeking_stays_inside_the_track() {
        let mut m = started();
        let mut out = Vec::new();
        m.seek(-5, &at(NOW), &mut out);
        m.seek(99_000, &at(NOW), &mut out);
        assert_eq!(out, [Command::Seek(0), Command::Seek(60_000)]);
    }

    #[test]
    fn alarm_pauses_and_gives_back() {
        let mut m = started();
        let mut out = Vec::new();
        m.ring(true, &at(NOW), &mut out);
        assert!(!m.playing);
        m.ring(false, &at(NOW + 5_000), &mut out);
        assert!(m.playing);
        assert_eq!(
            out,
            [
                Command::Music(MusicAction::Pause),
                Command::Music(MusicAction::Play)
            ]
        );
        m.ring(false, &at(NOW + 6_000), &mut out);
        assert_eq!(out.len(), 2);
    }

    #[test]
    fn alarm_leaves_other_pauses_alone() {
        let mut m = started();
        let mut out = Vec::new();
        m.toggle(&at(NOW), &mut out);
        m.ring(true, &at(NOW), &mut out);
        m.ring(false, &at(NOW), &mut out);
        assert!(!m.playing);
        m.toggle(&at(NOW), &mut out);
        m.ring(true, &at(NOW), &mut out);
        m.toggle(&at(NOW), &mut out);
        out.clear();
        m.ring(false, &at(NOW), &mut out);
        assert!(m.playing && out.is_empty());
    }

    #[test]
    fn changing_the_clock_keeps_every_hold() {
        let mut m = started();
        let mut out = Vec::new();
        m.toggle(&at(NOW), &mut out);
        let moved = |by: i64| Now {
            mono: Mono(NOW + by),
            ..at(NOW + 3_600_000)
        };
        m.take(state("甲", 0, NOW, true), &moved(1_999), &mut out);
        assert!(!m.playing);
        m.take(MusicState::default(), &moved(2_000), &mut out);
        m.tick(&moved(5_999), &mut out);
        assert!(m.loaded);
        m.tick(&moved(6_000), &mut out);
        assert!(!m.loaded);
    }

    #[test]
    fn a_missing_cover_is_asked_for_again() {
        let mut m = started();
        let mut out = Vec::new();
        m.take(state("甲", 9_000, NOW, false), &at(NOW), &mut out);
        m.set_cover("cover-甲", None, Mono(NOW));
        assert_eq!(next(&m, NOW), Some(NOW + COVER_RETRY_MS));
        m.tick(&at(NOW + COVER_RETRY_MS - 1), &mut out);
        assert!(out.is_empty());
        m.tick(&at(NOW + COVER_RETRY_MS), &mut out);
        assert_eq!(out, [Command::Artwork("cover-甲".into())]);
        assert_eq!(next(&m, NOW + COVER_RETRY_MS), None);
        m.set_cover("cover-甲", None, Mono(NOW));
        m.set_cover("cover-甲", Some(Arc::from([1u8])), Mono(NOW));
        assert_eq!(next(&m, NOW), None);
        m.set_cover("cover-甲", None, Mono(NOW));
        m.take(state("乙", 0, NOW, false), &at(NOW), &mut out);
        assert_eq!(next(&m, NOW), None);
    }
}
