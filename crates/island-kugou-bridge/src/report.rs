//! 协议须与 services/music/kugou 同步
//! 上行 `{type:"progress", positionMs, anchorEpochMs, playing, durationMs?}`
//! 上行 `{type:"lyrics", title, artist, lengthMs, lines:[[timeMs, text]]}`
//! 下行 `{type:"control", action:"seek", positionMs}`

use std::io::{BufRead, BufReader, ErrorKind, Write};
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use island_pipe::Pipe;
use serde_json::{json, Value};

use crate::hooks::{epoch_ms, LYRIC, POSITION_MS, SLIDERS, TICK_EPOCH_MS};
use crate::seek;

const SAMPLE_EVERY: Duration = Duration::from_millis(200);
/// 回调停这么久视为暂停
const PAUSED_AFTER_MS: i64 = 500;
/// 超出即视为拖动或切歌
const DRIFT_MS: i64 = 1000;
const HEARTBEAT: Duration = Duration::from_secs(5);
const RETRY_EVERY: Duration = Duration::from_secs(2);
const CONNECT_WAIT: Duration = Duration::from_secs(1);

#[derive(Debug, Clone, Copy, PartialEq)]
struct Sample {
    position_ms: i64,
    anchor_epoch_ms: i64,
    playing: bool,
    duration_ms: Option<i64>,
}

fn sample(now_ms: i64) -> Option<Sample> {
    let tick = TICK_EPOCH_MS.load(Ordering::Acquire);
    if tick == 0 {
        return None;
    }
    let position_ms = POSITION_MS.load(Ordering::Relaxed);
    let duration_ms = {
        let mut sliders = SLIDERS.lock().unwrap_or_else(|e| e.into_inner());
        sliders.observe(position_ms);
        sliders.duration_ms()
    };
    Some(Sample {
        position_ms,
        anchor_epoch_ms: tick,
        playing: now_ms - tick < PAUSED_AFTER_MS,
        duration_ms,
    })
}

/// 匀速走动不算变化
fn changed(prev: &Sample, cur: &Sample) -> bool {
    if prev.playing != cur.playing || prev.duration_ms != cur.duration_ms {
        return true;
    }
    let elapsed = if prev.playing {
        cur.anchor_epoch_ms - prev.anchor_epoch_ms
    } else {
        0
    };
    (cur.position_ms - (prev.position_ms + elapsed)).abs() > DRIFT_MS
}

pub fn run() {
    loop {
        if let Ok(pipe) = Pipe::connect(island_pipe::KUGOU, CONNECT_WAIT) {
            session(pipe);
        }
        std::thread::sleep(RETRY_EVERY);
    }
}

fn session(mut pipe: Pipe) {
    // 读超时兼作采样节拍
    pipe.set_read_timeout(Some(SAMPLE_EVERY));
    let mut pipe = BufReader::new(pipe);
    let mut line = Vec::new();
    let mut last: Option<Sample> = None;
    let mut last_sent = Instant::now();
    let mut lyric_sent = 0u64;
    loop {
        match pipe.read_until(b'\n', &mut line) {
            Ok(0) => return,
            Ok(_) => {
                if let Some(ms) = seek_target(&line) {
                    seek::request(ms);
                }
                line.clear();
            }
            // 半行留在 line 里
            Err(e) if e.kind() == ErrorKind::TimedOut => {}
            Err(_) => return,
        }
        if let Some(frame) = lyric_frame(&mut lyric_sent) {
            if send(&mut pipe, &frame).is_err() {
                return;
            }
        }
        let Some(cur) = sample(epoch_ms()) else {
            continue;
        };
        let due = last.is_none_or(|prev| changed(&prev, &cur)) || last_sent.elapsed() >= HEARTBEAT;
        if !due {
            continue;
        }
        let frame = json!({
            "type": "progress",
            "positionMs": cur.position_ms,
            "anchorEpochMs": cur.anchor_epoch_ms,
            "playing": cur.playing,
            "durationMs": cur.duration_ms,
        });
        if send(&mut pipe, &frame).is_err() {
            return;
        }
        last = Some(cur);
        last_sent = Instant::now();
    }
}

fn send(pipe: &mut BufReader<Pipe>, frame: &Value) -> std::io::Result<()> {
    pipe.get_mut().write_all(format!("{frame}\n").as_bytes())
}

fn seek_target(line: &[u8]) -> Option<i64> {
    let v: Value = serde_json::from_slice(line).ok()?;
    if v.get("type")?.as_str()? != "control" || v.get("action")?.as_str()? != "seek" {
        return None;
    }
    v.get("positionMs")?.as_i64()
}

/// 只在代号变时出帧
fn lyric_frame(sent: &mut u64) -> Option<Value> {
    let cur = LYRIC.lock().unwrap_or_else(|e| e.into_inner());
    let (generation, l) = cur.as_ref()?;
    if *generation == *sent {
        return None;
    }
    *sent = *generation;
    Some(json!({
        "type": "lyrics",
        "title": l.title,
        "artist": l.artist,
        "lengthMs": l.length_ms,
        "lines": l.lines,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(position_ms: i64, anchor_epoch_ms: i64, playing: bool) -> Sample {
        Sample {
            position_ms,
            anchor_epoch_ms,
            playing,
            duration_ms: Some(200_000),
        }
    }

    #[test]
    fn parses_seek_control_only() {
        assert_eq!(
            seek_target(br#"{"type":"control","action":"seek","positionMs":42000}"#),
            Some(42_000)
        );
        assert_eq!(seek_target(br#"{"type":"control","action":"pause"}"#), None);
        assert_eq!(seek_target(b"not json"), None);
    }

    #[test]
    fn steady_playback_is_not_a_change() {
        assert!(!changed(&s(10_000, 1_000, true), &s(10_200, 1_200, true)));
    }

    #[test]
    fn seek_or_track_change_is_a_change() {
        assert!(changed(&s(82_900, 1_000, true), &s(44_050, 1_200, true)));
        assert!(changed(&s(47_500, 1_000, true), &s(40, 1_200, true)));
    }

    #[test]
    fn pause_resume_and_duration_are_changes() {
        assert!(changed(&s(10_000, 1_000, true), &s(10_000, 1_000, false)));
        let mut cur = s(10_200, 1_200, true);
        cur.duration_ms = Some(193_750);
        assert!(changed(&s(10_000, 1_000, true), &cur));
    }
}
