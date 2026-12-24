use gpui::{point, px};
use island_core::{LyricLine, LyricsData, MusicAction, MusicState};
use island_state::{Command, Event, Mode, Page};
use island_ui::headless::Stage;
use island_ui::{Lang, Look};

const LINES: [(i64, &str); 4] = [
    (0, "站台的灯一盏一盏往后退"),
    (12_000, "你把耳机分给我一半"),
    (18_000, "窗上的雾画了个小太阳"),
    (24_000, "它没到站就先化了"),
];

fn state(s: &mut Stage) -> MusicState {
    MusicState {
        is_playing: true,
        track: Some("末班车窗".into()),
        artist: Some("南湖站台".into()),
        song_id: Some("demo:1".into()),
        position_ms: 5_000,
        anchor_epoch_ms: s.data(|store, cx| store.ms(cx)),
        rate: 1.0,
        duration_ms: Some(200_000),
        seek_supported: true,
        lyrics_id: Some("demo:1".into()),
        ..MusicState::default()
    }
}

fn send(s: &mut Stage, event: Event) {
    s.data(|store, cx| store.receive(event, cx));
    s.settle();
}

fn sing(s: &mut Stage, lines: &[(i64, &str)]) {
    let lines = lines.iter().map(|(time_ms, text)| LyricLine {
        time_ms: *time_ms,
        text: (*text).into(),
    });
    let data = LyricsData {
        lines: lines.collect(),
        duration_ms: 0,
    };
    send(s, Event::Lyrics("demo:1".into(), Some(data)));
}

fn playing(change: impl FnOnce(&mut MusicState)) -> Stage {
    let look = Look {
        lang: Lang::Zh,
        light: false,
    };
    let mut s = Stage::new(look, 1.0).unwrap();
    let mut song = state(&mut s);
    change(&mut song);
    send(&mut s, Event::Music(song));
    sing(&mut s, &LINES);
    s
}

fn opened(change: impl FnOnce(&mut MusicState)) -> Stage {
    let mut s = playing(change);
    s.open(Page::Music);
    s.sent();
    s
}

fn press(s: &mut Stage, name: &'static str) {
    let at = s.center(name);
    s.click(at);
}

fn position(s: &mut Stage) -> i64 {
    s.data(|store, cx| store.model.music.position(store.ms(cx)))
}

#[test]
fn buttons_control_the_player() {
    let mut s = opened(|_| {});
    for (name, action) in [
        ("prev", MusicAction::Prev),
        ("next", MusicAction::Next),
        ("play", MusicAction::Pause),
        ("play", MusicAction::Play),
    ] {
        press(&mut s, name);
        assert_eq!(s.sent(), [Command::Music(action)], "{name}");
    }
    assert_eq!(s.island(|i| i.mode()), Mode::Large);
}

#[test]
fn fast_clicks_all_count() {
    let mut s = opened(|_| {});
    for _ in 0..5 {
        press(&mut s, "play");
    }
    for _ in 0..3 {
        press(&mut s, "next");
    }
    let sent = s.sent();
    assert_eq!(sent.len(), 8);
    assert_eq!(sent[4], Command::Music(MusicAction::Pause));
    assert!(!s.data(|store, _| store.model.music.playing));
}

#[test]
fn drag_keeps_going_outside_the_bar() {
    let mut s = opened(|_| {});
    let bar = s.bounds("progress");
    s.hold(bar.center());
    let below = point(bar.left() + bar.size.width * 0.75, bar.bottom() + px(120.0));
    s.drag_to(below);
    s.settle();
    let at = position(&mut s);
    assert!((at - 150_000).abs() < 1_000, "{at}");
    assert!(s.sent().is_empty());
    s.drag_to(point(px(690.0), px(300.0)));
    assert_eq!(position(&mut s), 200_000);
    s.drag_to(below);
    s.release(below);
    let sent = s.sent();
    assert!(
        matches!(sent[..], [Command::Seek(to)] if (to - 150_000).abs() < 1_000),
        "{sent:?}"
    );
    assert_eq!(s.island(|i| i.mode()), Mode::Large);
    assert_eq!(s.island(|i| i.page()), Page::Music);
}

#[test]
fn closing_mid_drag_gives_the_place_back() {
    let mut s = opened(|_| {});
    let bar = s.bounds("progress");
    s.hold(bar.center());
    s.settle();
    s.change(|i, window, cx| i.collapse(window, cx));
    s.settle();
    assert!(position(&mut s) < 30_000);
    let far = point(px(20.0), px(280.0));
    s.release(far);
    assert!(s.sent().is_empty());
}

#[test]
fn losing_seek_mid_drag_gives_the_place_back() {
    let mut s = opened(|_| {});
    let at = s.center("progress");
    s.hold(at);
    s.settle();
    let mut song = state(&mut s);
    song.seek_supported = false;
    send(&mut s, Event::Music(song.clone()));
    assert!(position(&mut s) < 30_000);
    s.release(at);
    song.seek_supported = true;
    send(&mut s, Event::Music(song));
    s.point_to(point(px(400.0), px(100.0)));
    s.release(at);
    s.settle();
    assert!(position(&mut s) < 30_000);
    assert!(s.sent().is_empty());
}

#[test]
fn move_without_a_button_drops_the_drag() {
    for full in [true, false] {
        let mut s = opened(|_| {});
        let at = s.center("progress");
        s.hold(at);
        s.settle();
        if full {
            s.change(|i, window, cx| i.set_fullscreen(true, window, cx));
        }
        s.point_to(point(px(-1.0), px(-1.0)));
        assert!(position(&mut s) < 30_000, "{full}");
        s.drag_to(at);
        s.release(at);
        assert!(position(&mut s) < 30_000, "{full}");
        let sent = s.sent();
        assert!(sent.is_empty(), "{full} {sent:?}");
    }
}

#[test]
fn next_song_mid_drag_ends_the_drag() {
    for wait in [0, 200] {
        let mut s = opened(|_| {});
        let at = s.center("progress");
        s.hold(at);
        s.drag_to(at + point(px(20.0), px(0.0)));
        s.settle();
        let song = MusicState {
            track: Some("下一站".into()),
            song_id: Some("demo:2".into()),
            position_ms: 0,
            ..state(&mut s)
        };
        s.data(|store, cx| store.receive(Event::Music(song), cx));
        s.run(wait);
        s.sent();
        s.drag_to(at);
        assert!(position(&mut s) < 30_000, "{wait}");
        s.release(at);
        let sent = s.sent();
        assert!(sent.is_empty(), "{wait} {sent:?}");

        s.click(at);
        assert!(matches!(s.sent()[..], [Command::Seek(_)]), "{wait}");
    }
}

#[test]
fn bar_is_read_only_without_seeking() {
    let mut s = opened(|m| m.seek_supported = false);
    press(&mut s, "progress");
    assert!(s.sent().is_empty());
}

#[test]
fn no_timeline_no_bar() {
    let mut s = opened(|m| m.duration_ms = None);
    assert!(s.find("progress").is_none());
    assert!(s.find("left").is_none());
    assert!(s.find("play").is_some());
}

#[test]
fn current_line_stays_in_the_middle() {
    let mut s = opened(|_| {});
    while position(&mut s) < 26_000 {
        let (all, line) = (s.bounds("lyrics"), s.bounds("lyric"));
        if position(&mut s) % 6_000 > 600 {
            let off = f32::from(line.center().y - all.center().y).abs();
            assert!(off < 1.0, "{off} at {}", position(&mut s));
        }
        s.run(400);
    }
}

#[test]
fn line_change_moves_without_jumps() {
    let mut s = opened(|m| m.position_ms = 13_000);
    while position(&mut s) < 17_900 {
        s.run(16);
    }
    let mut last = f32::from(s.bounds("lyrics").center().y);
    let mut far = 0.0_f32;
    while position(&mut s) < 18_700 {
        s.run(16);
        let now = f32::from(s.bounds("lyric").center().y);
        far = far.max(now - last);
        if now < last {
            assert!(last - now < 6.0, "{last} {now}");
        }
        last = now;
    }
    assert!((20.0..29.0).contains(&far), "{far}");
}

#[test]
fn cover_flies_from_the_capsule() {
    let mut s = playing(|_| {});
    assert_eq!(s.bounds("cover").size.width, px(28.0));
    press(&mut s, "pill");
    let mut last = px(28.0);
    for _ in 0..40 {
        s.run(16);
        let now = s.bounds("cover").size.width;
        assert!(
            now >= last - px(1.0) && now < last + px(30.0),
            "{last} {now}"
        );
        last = now;
    }
    assert_eq!(last, px(184.0));
}

#[test]
fn capsule_stops_growing() {
    let mut s = playing(|_| {});
    let line = "把旧版本存档迁移到新的分块格式并逐个校验损坏的条目";
    sing(&mut s, &[(0, line)]);
    let wide = s.bounds("pill").size.width;
    assert!(wide > px(350.0) && wide < px(500.0), "{wide}");
    sing(&mut s, &[(0, &line.repeat(4))]);
    assert_eq!(s.bounds("pill").size.width, px(800.0));
    sing(&mut s, &[(0, "好")]);
    assert_eq!(s.bounds("pill").size.width, px(190.0));
    let (pill, lyric) = (s.bounds("pill"), s.bounds("lyric"));
    let middle = (pill.left() + px(42.0) + pill.right() - px(16.0)) / 2.0;
    assert!((lyric.center().x - middle).abs() < px(1.0));
}

#[test]
fn hover_bar_is_the_same_from_every_side() {
    let mut s = playing(|_| {});
    let line = "把旧版本存档迁移到新的分块格式并逐个校验损坏的条目";
    sing(&mut s, &[(0, &line.repeat(4))]);
    let long = s.bounds("pill");
    s.point_to(long.center());
    s.settle();
    let bar = s.bounds("pill");
    assert!(bar.size.width < px(340.0), "{}", bar.size.width);
    for t in [0.01, 0.2, 0.5, 0.8, 0.99] {
        let x = long.left() + long.size.width * t;
        for y in [px(1.0), long.center().y, long.bottom() - px(1.0)] {
            s.away();
            s.settle();
            assert_eq!(s.bounds("pill"), long);
            s.point_to(point(x, y));
            s.settle();
            assert_eq!(s.island(|i| i.mode()), Mode::Quick, "{t} {y}");
            assert_eq!(s.bounds("pill"), bar, "{t} {y}");
            s.point_to(bar.center());
            s.point_to(point(x, y));
            s.settle();
            assert_eq!(s.bounds("pill"), bar, "{t} {y}");
        }
    }
}

#[test]
fn rests_between_seconds() {
    let mut s = opened(|_| {});
    s.run(320);
    let busy = (0..60).filter(|_| s.wants_frame()).count();
    assert!(busy <= 3, "{busy}");
}

#[test]
fn paused_song_draws_nothing() {
    let mut s = opened(|_| {});
    press(&mut s, "play");
    s.away();
    let mut song = state(&mut s);
    song.is_playing = false;
    song.rate = 0.0;
    send(&mut s, Event::Music(song));
    s.run(4_000);
    let left = position(&mut s);
    assert!((0..200).all(|_| !s.wants_frame()));
    assert_eq!(position(&mut s), left);
}

#[test]
fn capsule_draws_only_when_the_line_changes() {
    let mut s = playing(|_| {});
    s.settle();
    assert!((0..60).all(|_| !s.wants_frame()));
}

#[test]
fn stopped_player_leaves_an_empty_page() {
    let mut s = opened(|_| {});
    send(&mut s, Event::Music(MusicState::default()));
    assert!(s.find("play").is_some());
    let loaded = |s: &mut Stage| s.data(|store, _| store.model.music.loaded);
    while loaded(&mut s) {
        s.run(16);
    }
    s.sent();
    let mut left = 0;
    while s.find("play").is_some() {
        let play = s.center("play");
        s.click(play);
        s.run(16);
        left += 1;
    }
    assert!((4..40).contains(&left), "{left} 帧淡完");
    assert_eq!(s.sent(), []);
    assert!(s.find("cover").is_none());
    s.settle();
    assert!(s.data(|store, _| store.cover.is_none()));
    assert!(!s.wants_frame());
}

#[test]
fn cover_stays_until_the_stopped_song_has_faded() {
    let look = Look {
        lang: Lang::Zh,
        light: false,
    };
    let mut s = Stage::full(look, 1.0).unwrap();
    s.open(Page::Music);
    send(&mut s, Event::Music(MusicState::default()));
    while s.data(|store, _| store.model.music.loaded) {
        s.run(16);
    }
    while s.find("cover").is_some() {
        assert!(s.data(|store, _| store.cover.is_some()));
        s.run(16);
    }
    s.settle();
    assert!(s.data(|store, _| store.cover.is_none()));
}

#[test]
fn odd_texts_do_not_break_it() {
    let mut s = opened(|_| {});
    let long = "很长".repeat(4_000);
    let word = "x".repeat(4_000);
    for text in [
        "",
        " ",
        "\n",
        "一\n二\r\n三",
        "🌙👨‍👩‍👧‍👦",
        &long,
        &word,
        "مرحبا بالعالم",
    ] {
        sing(&mut s, &[(0, text), (0, text), (900_000, text)]);
        let mut song = state(&mut s);
        song.track = Some(format!("歌{text}"));
        song.artist = Some(text.into());
        send(&mut s, Event::Music(song));
        s.run(1_000);
        assert!(s.bounds("progress").right() < s.bounds("pill").right());
    }
}

#[test]
fn thousands_of_lines_still_find_their_place() {
    let mut s = opened(|m| (m.is_playing, m.rate) = (false, 0.0));
    let lines: Vec<_> = (0..3_000).map(|i| (i * 60, "一句")).collect();
    sing(&mut s, &lines);
    let bar = s.center("progress");
    s.click(bar);
    s.settle();
    let off = s.bounds("lyric").center().y - s.bounds("lyrics").center().y;
    assert!(f32::from(off).abs() < 1.0);
}

#[test]
fn a_line_growing_under_the_pointer_keeps_the_hover() {
    let mut s = playing(|_| {});
    sing(&mut s, &[(0, "好")]);
    let at = s.center("pill");
    s.point_to(at);
    s.settle();
    s.away();
    s.settle();
    let line = LyricLine {
        time_ms: 0,
        text: "把旧版本存档迁移到新的分块格式".repeat(4),
    };
    let data = LyricsData {
        lines: vec![line],
        duration_ms: 0,
    };
    s.data(|store, cx| store.receive(Event::Lyrics("demo:1".into(), Some(data)), cx));
    s.run(32);
    let side = at - point(px(300.0), px(0.0));
    s.point_to(side);
    s.run(160);
    assert!(s.island(|i| i.moving()));
    assert_eq!(s.island(|i| i.mode()), Mode::Quick);
    assert!(s.hot().hover.contains(&side));
}

#[test]
fn going_in_and_out_never_widens_the_hover() {
    let mut s = playing(|_| {});
    let long = "把旧版本存档迁移到新的分块格式".repeat(4);
    for line in ["好", &long] {
        sing(&mut s, &[(0, line)]);
        let rest = s.hot().hover;
        let at = s.center("pill");
        s.point_to(at);
        s.settle();
        let over = s.hot().hover;
        for wait in [16, 48, 96, 160, 240, 16, 48, 96] {
            s.away();
            s.run(wait);
            s.point_to(at);
            s.run(160);
            assert_eq!(s.hot().hover, over, "{wait}");
        }
        s.away();
        s.settle();
        assert_eq!(s.hot().hover, rest);
    }
}
