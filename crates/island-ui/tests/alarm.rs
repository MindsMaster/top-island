use gpui::{point, px, Pixels, Point};
use island_core::AppSettings;
use island_state::alarm::Alarm;
use island_state::message::Sound;
use island_state::{Command, Event, Mode, Page};
use island_ui::headless::{Desk, Stage};
use island_ui::{Lang, Look};
use serde_json::{json, Value};

const DARK: Look = Look {
    lang: Lang::Zh,
    light: false,
};

fn stage(alarms: Value) -> Stage {
    scaled(alarms, 1.0)
}

fn scaled(alarms: Value, scale: f32) -> Stage {
    let saved = json!({ "alarms": alarms });
    let read = move |key: &str| (key == "alarmData").then(|| saved.clone());
    let settings = AppSettings::default();
    let mut s = Stage::build(Desk::Plain(0), DARK, scale, settings, read).unwrap();
    let sounds = ["a", "b"].map(sound);
    s.data(|store, cx| store.receive(Event::Sounds(sounds.into()), cx));
    s
}

fn sound(name: &str) -> Sound {
    Sound {
        path: format!("{name}.wav"),
        name: name.into(),
    }
}

fn opened(alarms: Value) -> Stage {
    let mut s = stage(alarms);
    s.open(Page::Alarm);
    s.sent();
    s
}

fn two() -> Value {
    json!([
        { "id": "a", "time": "08:00", "enabled": true, "label": "起床", "days": [1, 2] },
        { "id": "b", "time": "13:30", "enabled": false },
    ])
}

fn many() -> Value {
    let alarm = |i| json!({ "id": format!("n{i}"), "time": format!("{i:02}:00"), "enabled": true });
    (0..20).map(alarm).collect()
}

fn press(s: &mut Stage, name: &'static str) {
    let at = s.center(name);
    s.click(at);
    s.settle();
}

fn list(s: &mut Stage) -> Vec<Alarm> {
    s.data(|store, _| store.model.alarms.list.clone())
}

fn minutes(s: &mut Stage) -> u32 {
    s.data(|store, _| store.model.alarms.minutes)
}

/// 未开始为 None 否则为是否暂停
fn running(s: &mut Stage) -> Option<bool> {
    s.data(|store, _| store.model.alarms.countdown.map(|c| c.paused()))
}

fn begin(s: &mut Stage, minutes: u32) {
    s.data(|store, cx| {
        store.act(cx, |model, now, _| {
            model.alarms.set_minutes(minutes);
            model.alarms.start(now.mono);
        });
    });
    s.settle();
}

fn stores(s: &mut Stage) -> usize {
    let sent = s.sent();
    let store = |c: &&Command| matches!(c, Command::Store("alarmData", _));
    sent.iter().filter(store).count()
}

fn blank(s: &mut Stage) -> Point<Pixels> {
    let pill = s.bounds("pill");
    point(pill.left() + px(220.0), pill.bottom() - px(8.0))
}

#[test]
fn countdown_starts_pauses_and_cancels() {
    let mut s = opened(json!([]));
    assert!(s.find("stop").is_none());
    press(&mut s, "start");
    assert_eq!(running(&mut s), Some(false));
    assert!(s.find("ruler").is_none());
    press(&mut s, "start");
    assert_eq!(running(&mut s), Some(true));
    press(&mut s, "start");
    assert_eq!(running(&mut s), Some(false));
    press(&mut s, "stop");
    assert_eq!(running(&mut s), None);
    assert!(s.find("stop").is_none() && s.find("line").is_none());
}

#[test]
fn typed_minutes_start_with_enter() {
    let mut s = opened(json!([]));
    press(&mut s, "pick");
    s.write("4a5");
    s.keys("enter");
    s.settle();
    assert_eq!((minutes(&mut s), running(&mut s)), (45, Some(false)));
}

#[test]
fn typed_minutes_save_on_blur_and_clamp() {
    let mut s = opened(json!([]));
    let blank = blank(&mut s);
    for (text, want) in [("999", 720), ("0", 720), ("25", 25)] {
        press(&mut s, "pick");
        s.write(text);
        s.click(blank);
        s.settle();
        assert_eq!(minutes(&mut s), want);
        assert!(s.find("minutes").is_none() && running(&mut s).is_none());
    }
    press(&mut s, "pick");
    s.keys("backspace");
    s.click(blank);
    s.settle();
    assert_eq!(minutes(&mut s), 25);
}

#[test]
fn start_button_takes_what_was_typed() {
    let mut s = opened(json!([]));
    press(&mut s, "pick");
    s.write("33");
    press(&mut s, "start");
    assert_eq!((minutes(&mut s), running(&mut s)), (33, Some(false)));
}

#[test]
fn escape_drops_the_typed_minutes_then_closes() {
    let mut s = opened(json!([]));
    press(&mut s, "pick");
    s.write("77");
    s.keys("escape");
    s.settle();
    assert_eq!(minutes(&mut s), 10);
    assert_eq!(s.island(|i| i.mode()), Mode::Large);
    s.keys("escape");
    s.settle();
    assert_eq!(s.island(|i| i.mode()), Mode::Still);
}

#[test]
fn closing_keeps_the_typed_minutes() {
    let mut s = opened(json!([]));
    press(&mut s, "pick");
    s.write("77");
    s.change(|i, window, cx| i.outside(window, cx));
    s.settle();
    assert_eq!(minutes(&mut s), 77);
}

#[test]
fn ruler_steps_by_one_up_to_the_limit() {
    let mut s = opened(json!([]));
    let ruler = s.center("ruler");
    s.wheel(ruler, -3.0);
    assert_eq!(minutes(&mut s), 11);
    s.wheel(ruler, 3.0);
    assert_eq!(minutes(&mut s), 10);
    assert_eq!(s.island(|i| i.page()), Page::Alarm);
    let end = s.bounds("ruler");
    s.click(point(end.right() - px(2.0), end.center().y));
    assert_eq!(minutes(&mut s), 120);
    s.keys("right up");
    assert_eq!(minutes(&mut s), 122);
    s.data(|store, cx| store.act(cx, |model, _, _| model.alarms.set_minutes(720)));
    s.settle();
    s.keys("right");
    assert_eq!(minutes(&mut s), 720);
    s.settle();
    assert!(!s.wants_frame());
}

#[test]
fn ruler_keeps_its_place_when_hidden_mid_drag() {
    let mut s = opened(json!([]));
    let ruler = s.bounds("ruler");
    s.hold(ruler.center());
    s.drag_to(point(ruler.right() - px(2.0), ruler.center().y));
    s.change(|i, window, cx| i.set_fullscreen(true, window, cx));
    s.point_to(point(px(-1.0), px(-1.0)));
    assert_eq!(minutes(&mut s), 120);
}

#[test]
fn running_countdown_wakes_once_a_second() {
    for large in [false, true] {
        let mut s = stage(two());
        begin(&mut s, 25);
        if large {
            s.open(Page::Alarm);
        }
        let frames = (0..250).filter(|_| s.wants_frame()).count();
        // 每次重画 GPUI 会多要一帧
        assert!((6..=10).contains(&frames), "{large} {frames}");
    }
}

#[test]
fn time_flies_between_capsule_and_panel() {
    let mut s = stage(two());
    begin(&mut s, 25);
    let small = s.bounds("remain");
    let at = s.center("pill");
    s.click(at);
    s.run(16);
    let start = s.bounds("remain");
    assert!((start.left() - small.left()).abs() < px(12.0));
    s.settle();
    let big = s.bounds("remain");
    assert!(big.size.width > small.size.width * 3.0 && big.left() < small.left());
    s.keys("escape");
    s.settle();
    assert_eq!(s.bounds("remain").size, small.size);
}

#[test]
fn alarm_is_typed_in_and_saved_once() {
    let mut s = opened(two());
    press(&mut s, "add");
    press(&mut s, "hour");
    s.keys("0 7 4 5");
    press(&mut s, "name");
    s.write("  站会 ");
    s.keys("enter enter");
    s.settle();
    s.keys("enter");
    s.settle();
    let made = list(&mut s).remove(0);
    assert_eq!((made.time.as_str(), made.label()), ("07:45", "站会"));
    assert!(made.enabled && made.days().is_empty());
    assert_eq!((list(&mut s).len(), stores(&mut s)), (3, 1));
    s.keys("escape");
    s.settle();
    assert_eq!(s.island(|i| i.mode()), Mode::Still);
}

#[test]
fn time_wheel_wraps_and_keeps_the_page() {
    let mut s = opened(two());
    press(&mut s, "alarm-b");
    let (hour, minute) = (s.center("hour"), s.center("minute"));
    s.wheel(minute, 3.0);
    for _ in 0..11 {
        s.wheel(hour, -3.0);
    }
    s.settle();
    press(&mut s, "save");
    let times: Vec<_> = list(&mut s).into_iter().map(|a| a.time).collect();
    assert_eq!(times, ["00:29", "08:00"]);
    assert_eq!(s.island(|i| i.page()), Page::Alarm);
}

#[test]
fn days_switch_and_cancel_changes_nothing() {
    let mut s = opened(two());
    press(&mut s, "alarm-a");
    press(&mut s, "day-0");
    press(&mut s, "day-1");
    press(&mut s, "save");
    assert_eq!(list(&mut s)[0].days(), [0, 2]);
    s.sent();
    press(&mut s, "alarm-a");
    press(&mut s, "day-5");
    press(&mut s, "cancel");
    assert_eq!(list(&mut s)[0].days(), [0, 2]);
    assert_eq!(stores(&mut s), 0);
}

#[test]
fn alarm_is_removed_from_its_editor() {
    let mut s = opened(two());
    press(&mut s, "alarm-a");
    press(&mut s, "delete");
    assert_eq!(list(&mut s).len(), 1);
    assert_eq!(stores(&mut s), 1);
    assert!(s.find("alarm-a").is_none() && s.find("alarm-b").is_some());
    press(&mut s, "add");
    assert!(s.find("delete").is_none());
}

#[test]
fn switch_does_not_open_the_editor() {
    let mut s = opened(two());
    press(&mut s, "switch-b");
    assert!(list(&mut s)[1].enabled);
    assert_eq!(stores(&mut s), 1);
    assert!(s.find("save").is_none());
    let at = s.center("switch-b");
    for _ in 0..5 {
        s.click(at);
        s.run(16);
    }
    s.settle();
    assert!(!list(&mut s)[1].enabled);
    assert!(!s.wants_frame());
}

#[test]
fn second_half_of_a_double_click_is_ignored() {
    let mut s = opened(two());
    let at = s.bounds("alarm-a");
    let chip = {
        press(&mut s, "alarm-a");
        let chip = s.center("day-3");
        press(&mut s, "cancel");
        point(chip.x, at.bottom() - px(1.0))
    };
    for wait in [0, 64, 400] {
        s.click(chip);
        s.run(wait);
        s.click_again(chip, 2);
        s.settle();
        press(&mut s, "save");
        assert_eq!(list(&mut s)[0].days(), [1, 2], "{wait}");
    }
    press(&mut s, "alarm-a");
    let save = s.center("save");
    s.click(save);
    s.run(64);
    s.click_again(save, 2);
    s.settle();
    assert!(s.find("save").is_none());
}

#[test]
fn sound_is_chosen_and_played() {
    let mut s = opened(two());
    press(&mut s, "sound");
    assert!(s.find("alarm-a").is_none());
    press(&mut s, "sound-1");
    let sent = s.sent();
    assert!(matches!(
        &sent[..],
        [Command::Store("alarmData", _), Command::Preview(path)] if path == "b.wav"
    ));
    press(&mut s, "custom");
    assert_eq!(s.sent(), [Command::PickSound]);
    s.data(|store, cx| store.receive(Event::SoundPicked(Some(sound("mine"))), cx));
    s.settle();
    assert!(s.find("sound-2").is_some());
    press(&mut s, "sound");
    assert!(s.find("alarm-a").is_some());
}

#[test]
fn long_list_scrolls_to_the_end() {
    let mut s = opened(many());
    let body = s.bounds("alarms");
    assert_eq!(body.size.height, px(148.0));
    s.wheel(body.center(), 60.0);
    s.settle();
    assert!((s.bounds("alarm-n19").bottom() - body.bottom()).abs() < px(0.5));
    assert_eq!(s.island(|i| i.page()), Page::Alarm);
    s.away();
    s.settle();
    assert!(!s.wants_frame());
}

#[test]
fn keyboard_walks_the_page_without_endless_frames() {
    for scale in [1.0, 1.25] {
        let mut s = scaled(many(), scale);
        s.open(Page::Alarm);
        for step in 0..24 {
            s.keys("tab");
            s.settle();
            assert!(!s.wants_frame(), "{scale} {step}");
        }
    }
}

#[test]
fn odd_saved_alarms_still_open() {
    let mut s = opened(json!([
        { "id": "x", "time": "x", "enabled": true, "label": "长".repeat(500), "days": [9, 1, 1] },
    ]));
    press(&mut s, "alarm-x");
    press(&mut s, "save");
    assert_eq!(list(&mut s)[0].time, "08:00");
}

#[test]
fn ringing_closes_the_panel_and_stops() {
    let mut s = opened(json!([]));
    begin(&mut s, 1);
    s.run(60_000);
    assert_eq!(s.island(|i| i.mode()), Mode::Still);
    assert!(s.sent().contains(&Command::Ring(Some("a.wav".into()))));
    press(&mut s, "stop");
    assert_eq!(s.sent(), [Command::Ring(None)]);
    assert!(s.find("snooze").is_none());
}

#[test]
fn nothing_redraws_while_still() {
    let mut s = opened(two());
    for name in ["sound", "sound", "alarm-a", "cancel", "add"] {
        press(&mut s, name);
        s.away();
        s.settle();
        assert!(!s.wants_frame(), "{name}");
    }
}

#[test]
fn only_the_ringing_bar_takes_clicks() {
    let mut s = stage(json!([]));
    begin(&mut s, 1);
    s.run(60_000);
    assert!(s.find("stop").is_some());
    let bar = s.bounds("pill");
    assert_eq!(s.hot().interactive, Some(vec![bar]));
}

#[test]
fn finished_countdown_fades_without_jumping_back() {
    let mut s = stage(json!([]));
    begin(&mut s, 720);
    s.data(|store, cx| {
        let long = jiff::SignedDuration::from_secs(720 * 60 - 2);
        let start = store.now(cx).saturating_sub(long);
        store.act(cx, |model, _, _| model.alarms.start(&start));
    });
    s.run(500);
    let last = s.bounds("remain").size.width;
    while s.find("stop").is_none() {
        s.run(16);
    }
    let mut frames = 0;
    while let Some(remain) = s.find("remain") {
        assert_eq!(remain.size.width, last);
        s.run(16);
        frames += 1;
    }
    assert!(frames > 2, "{frames}");
}
