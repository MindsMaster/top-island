use std::io::Cursor;
use std::sync::Arc;

use gpui::Context;
use image::imageops::{self, FilterType};
use image::{ImageFormat, Rgba, RgbaImage};
use island_core::{LyricLine, LyricsData, MusicState};
use island_state::Event;

use crate::Store;

const SIDE: u32 = 240;
const LINES: [&str; 8] = [
    "站台的灯一盏一盏往后退",
    "你把耳机分给我一半",
    "窗上的雾画了个小太阳",
    "它没到站就先化了",
    "我们都不急着回家",
    "列车开得很慢 夜晚开得很长",
    "手心里还留着一点光",
    "下一站的名字我没有听见",
];

fn song(now: i64) -> MusicState {
    MusicState {
        provider: "netease".into(),
        is_playing: true,
        track: Some("末班车窗".into()),
        artist: Some("南湖站台".into()),
        album: Some("夜行".into()),
        song_id: Some("demo:1".into()),
        position_ms: 25_500,
        anchor_epoch_ms: now,
        rate: 1.0,
        duration_ms: Some(214_000),
        seek_supported: true,
        artwork_hash: Some("metro".into()),
        lyrics_id: Some("demo:1".into()),
        ..MusicState::default()
    }
}

/// 依次为毫秒和句子
fn lyrics<'a>(lines: impl IntoIterator<Item = (i64, &'a str)>) -> LyricsData {
    let lines = lines.into_iter().map(|(time_ms, text)| LyricLine {
        time_ms,
        text: text.into(),
    });
    LyricsData {
        lines: lines.collect(),
        duration_ms: 214_000,
    }
}

pub fn fill(store: &mut Store, cx: &mut Context<Store>) {
    store.receive(Event::Music(song(store.ms(cx))), cx);
    let twice = LINES.iter().chain(&LINES).enumerate();
    let lines = lyrics(twice.map(|(i, text)| (6_000 + i as i64 * 6_200, *text)));
    store.receive(Event::Lyrics("demo:1".into(), Some(lines)), cx);
    store.receive(Event::Image("metro".into(), Some(metro())), cx);
}

fn hex(color: u32) -> [f32; 3] {
    [16, 8, 0].map(|by| (color >> by & 0xff) as f32)
}

fn boxed(x: f32, y: f32, (left, top): (f32, f32), (w, h): (f32, f32), round: f32) -> bool {
    let dx = (x - left - w / 2.0).abs() - w / 2.0 + round;
    let dy = (y - top - h / 2.0).abs() - h / 2.0 + round;
    dx.max(0.0).hypot(dy.max(0.0)) <= round && dx <= round && dy <= round
}

fn night(x: f32, y: f32) -> [f32; 3] {
    const HILLS: [(f32, f32); 7] = [
        (0.0, 150.0),
        (40.0, 118.0),
        (78.0, 146.0),
        (118.0, 108.0),
        (168.0, 150.0),
        (240.0, 122.0),
        (241.0, 122.0),
    ];
    if y >= 208.0 {
        return hex(0x1a1430);
    }
    if y >= 204.0 {
        return hex(0x120e22);
    }
    let window = (0..9).find(|i| boxed(x, y, (10.0 + *i as f32 * 26.0, 163.0), (17.0, 22.0), 3.0));
    if let Some(i) = window {
        let lit = 0b1_0110_1110 >> i & 1 == 1;
        return hex(if lit { 0xffd9a0 } else { 0x3a2f52 });
    }
    if boxed(x, y, (-10.0, 152.0), (260.0, 46.0), 8.0) {
        return hex(0x211a38);
    }
    let hill = HILLS
        .windows(2)
        .find(|pair| x < pair[1].0)
        .map_or(0.0, |pair| {
            let (from, to) = (pair[0], pair[1]);
            from.1 + (to.1 - from.1) * (x - from.0) / (to.0 - from.0)
        });
    if y > hill {
        return hex(0x4a2c5e);
    }
    if (x - 172.0).hypot(y - 92.0) < 34.0 {
        return hex(0xffe3b0);
    }
    let t = y / SIDE as f32;
    let (from, to, t) = if t < 0.62 {
        (hex(0x2a1f4e), hex(0xc0527a), t / 0.62)
    } else {
        (hex(0xc0527a), hex(0xf3a06a), (t - 0.62) / 0.38)
    };
    std::array::from_fn(|i| from[i] + (to[i] - from[i]) * t)
}

fn metro() -> Arc<[u8]> {
    let big = RgbaImage::from_fn(SIDE * 4, SIDE * 4, |x, y| {
        let [r, g, b] = night((x as f32 + 0.5) / 4.0, (y as f32 + 0.5) / 4.0).map(|v| v as u8);
        Rgba([r, g, b, 255])
    });
    let small = imageops::resize(&big, SIDE * 2, SIDE * 2, FilterType::Triangle);
    let mut bytes = Cursor::new(Vec::new());
    small
        .write_to(&mut bytes, ImageFormat::Png)
        .expect("内存里写图");
    bytes.into_inner().into()
}
