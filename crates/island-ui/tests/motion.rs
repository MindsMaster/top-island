use std::time::Duration;

use gpui::{point, px, Bounds, Pixels, Point, TestBackgroundExecutorExt};
use island_core::NotificationItem;
use island_state::message::{Clip, Update};
use island_state::{Command, Event, Mode, Page};
use island_ui::headless::{agents_sample, Desk, Stage};
use island_ui::{set_reduced, Feel, Lang, Look, Spring, WINDOW};

const DARK: Look = Look {
    lang: Lang::Zh,
    light: false,
};

const FAR: Point<Pixels> = point(px(4.0), px(200.0));

fn stage() -> Stage {
    let settings = Default::default();
    Stage::build(Desk::Plain(0x0000ff), DARK, 1.0, settings, |_| None).unwrap()
}

fn restless(s: &mut Stage) -> bool {
    (0..4).all(|_| s.wants_frame())
}

fn ready() -> Event {
    Event::Update(Update::Ready("0.1.0".into()))
}

fn web() -> Event {
    Event::Clipboard(Clip::Text("https://example.com/a".into()))
}

fn give(s: &mut Stage, event: Event) {
    s.data(|store, cx| store.receive(event, cx));
}

fn ring(s: &mut Stage) {
    s.data(|store, cx| {
        store.act(cx, |model, now, _| {
            model.alarms.set_minutes(1);
            model.alarms.start(now);
        });
    });
    s.cx.background_executor()
        .advance_clock(Duration::from_secs(61));
    s.run(32);
    assert!(s.data(|store, _| store.model.alarms.ringing.is_some()));
}

/// 区域里亮的像素数 即白字
fn ink(s: &mut Stage, at: Bounds<Pixels>) -> usize {
    let shot = s.shot().unwrap();
    let (x, y) = (f32::from(at.left()) as u32, f32::from(at.top()) as u32);
    let (w, h) = (
        f32::from(at.size.width) as u32,
        f32::from(at.size.height) as u32,
    );
    let area = (x..x + w).flat_map(|x| (y..y + h).map(move |y| (x, y)));
    area.map(|(x, y)| shot.get_pixel(x, y).0)
        .filter(|p| p[..3].iter().all(|v| *v > 60))
        .count()
}

#[test]
fn cutting_a_flight_short_does_not_keep_drawing() {
    for wait in [112, 160, 208, 256, 304, 400] {
        let mut s = stage();
        let at = s.center("pill");
        s.point_to(at);
        s.run(wait);
        s.click(at);
        s.point_to(FAR);
        s.run(5000);
        assert_eq!(s.island(|i| i.mode()), Mode::Large);
        assert!(!restless(&mut s), "悬停 {wait} 毫秒后点开");
    }
}

#[test]
fn peek_ends_after_a_drag_that_leaves_the_island() {
    let mut s = stage();
    s.change(|i, window, cx| i.set_fullscreen(true, window, cx));
    s.settle();
    s.point_to(FAR);
    s.point_to(point(px(WINDOW.width / 2.0), px(1.0)));
    s.run(1500);
    assert!(!s.island(|i| i.hidden()));

    let from = s.center("time");
    s.hold(from);
    s.drag_to(point(from.x - px(300.0), from.y + px(10.0)));
    s.change(|i, window, cx| i.set_hovered(false, window, cx));
    s.release(point(from.x - px(300.0), from.y + px(10.0)));
    s.point_to(FAR);
    s.run(5000);
    assert!(s.island(|i| i.hidden()));
}

#[test]
fn opening_follows_the_open_feel() {
    let mut s = stage();
    let at = s.center("pill");
    let open = Feel {
        duration: 0.4,
        bounce: 0.12,
    };
    s.hold(at);
    s.release(at);
    let mut now = std::time::Instant::now();
    let mut want = Spring::at(170.0, now);
    want.aim(480.0, open, now);
    let mut worst = 0.0f32;
    for _ in 1..30 {
        s.run(16);
        now += Duration::from_millis(16);
        want.advance(now);
        let is = f32::from(s.bounds("pill").size.width);
        worst = worst.max((is - want.value()).abs());
    }
    assert!(worst < 4.0, "差 {worst}");
}

#[test]
fn a_swiped_page_leaves_from_where_it_was_dragged() {
    let mut s = stage();
    s.open(Page::Tasks);
    let from = s.center("pill");
    let from = point(from.x + px(100.0), from.y + px(80.0));
    s.hold(from);
    let to = point(from.x - px(200.0), from.y);
    s.drag_to(to);
    s.run(16);
    let before = s.bounds("tasks-new").left();
    s.release(to);
    s.run(16);
    let after = s.bounds("tasks-new").left();
    assert!(after < before + px(2.0), "从 {before:?} 跳到 {after:?}");
}

#[test]
fn a_flying_time_fades_when_nothing_takes_it() {
    let mut s = stage();
    let at = s.center("pill");
    s.point_to(at);
    s.run(144);
    let area = Bounds::centered_at(
        point(px(WINDOW.width / 2.0), px(30.0)),
        gpui::size(px(160.0), px(32.0)),
    );
    let before = ink(&mut s, area);
    assert!(before > 20, "{before}");
    s.click(at);
    s.run(16);
    let after = ink(&mut s, area);
    assert!(after * 3 > before, "时间一帧内消失 {before} 到 {after}");
}

#[test]
fn leaving_question_keeps_its_words() {
    let mut s = stage();
    let at = s.center("pill");
    s.point_to(at);
    s.settle();
    let quit = s.center("quit");
    s.click(quit);
    s.settle();
    s.point_to(FAR);
    s.run(16);
    assert!(s.find("settings").is_none(), "离场途中变回悬停条");
}

#[test]
fn leaving_alarm_bar_keeps_its_words() {
    let mut s = stage();
    ring(&mut s);
    s.run(2500);
    let stop = s.center("stop");
    s.click(stop);
    s.run(16);
    let now = s.center("stop");
    assert!(
        f32::from(now.x - stop.x).abs() < 4.0,
        "离场途中从 {stop:?} 跳到 {now:?}"
    );
}

#[test]
fn reduced_motion_has_no_sweep() {
    set_reduced(true);
    let mut s = stage();
    s.settle();
    give(&mut s, web());
    s.run(400);
    let restless = restless(&mut s);
    set_reduced(false);
    assert!(!restless, "扫光还在转");
}

#[test]
fn reduced_motion_changes_content_in_place() {
    set_reduced(true);
    let mut s = Stage::new(DARK, 4.0).unwrap();
    let at = s.center("pill");
    s.point_to(at);
    let mut tops = Vec::new();
    for _ in 0..40 {
        s.run(16);
        tops.extend(s.find("date").map(|b| b.top()));
    }
    set_reduced(false);
    tops.dedup();
    assert_eq!(tops.len(), 1, "{tops:?}");
}

#[test]
fn reduced_motion_keeps_the_time_in_every_frame() {
    set_reduced(true);
    let mut s = stage();
    let at = s.center("pill");
    let first = s.bounds("time");
    let full = ink(&mut s, first);
    let mut seen = Vec::new();
    for to in [at, FAR] {
        s.point_to(to);
        for _ in 0..40 {
            s.run(16);
            let time = s.bounds("time");
            seen.push(ink(&mut s, time));
        }
    }
    set_reduced(false);
    assert!(seen.iter().all(|n| n * 2 > full), "{full} {seen:?}");
}

#[test]
fn alert_buttons_wait_a_moment_after_appearing() {
    for hidden in [false, true] {
        for (wait, taken) in [(48, false), (220, true)] {
            let fresh = || {
                let mut s = stage();
                s.change(|i, window, cx| i.set_fullscreen(hidden, window, cx));
                s.settle();
                s
            };
            let press = |s: &mut Stage, name| {
                s.run(wait);
                let at = s.center(name);
                s.click(at);
            };
            let mut s = fresh();
            give(&mut s, ready());
            if !hidden {
                press(&mut s, "restart");
                assert_eq!(s.sent().contains(&Command::InstallUpdate), taken, "{wait}");
            }

            for name in ["stop", "snooze"] {
                let mut s = fresh();
                s.data(|store, cx| {
                    let start = store
                        .now(cx)
                        .saturating_sub(jiff::SignedDuration::from_secs(61));
                    store.model.alarms.set_minutes(1);
                    store.model.alarms.start(&start);
                    store.wake(cx);
                });
                press(&mut s, name);
                let rings = s.data(|store, _| store.model.alarms.ringing.is_some());
                assert_eq!(!rings, taken, "{name} {wait}");
            }
        }
    }
}

#[test]
fn one_alert_turning_into_another_waits_again() {
    let mut s = stage();
    give(&mut s, web());
    s.settle();
    give(&mut s, ready());
    s.run(48);
    let at = s.center("restart");
    s.click(at);
    assert!(!s.sent().contains(&Command::InstallUpdate));
    s.run(176);
    s.click(at);
    assert!(s.sent().contains(&Command::InstallUpdate));
}

#[test]
fn pill_still_feels_the_mouse_while_old_content_leaves() {
    let mut s = stage();
    let at = s.center("pill");
    give(&mut s, web());
    s.run(16);
    s.point_to(at);
    s.data(|store, cx| store.act(cx, |m, _, _| m.dismiss()));
    s.settle();
    assert_eq!(s.island(|i| i.mode()), Mode::Quick);

    s.point_to(FAR);
    s.settle();
    s.point_to(at);
    s.run(128);
    assert_eq!(s.island(|i| i.mode()), Mode::Quick);
    s.click(at);
    s.settle();
    assert_eq!(s.island(|i| i.mode()), Mode::Large);
}

#[test]
fn leaving_buttons_take_no_second_click() {
    let mut s = stage();
    give(&mut s, ready());
    s.settle();
    let at = s.center("restart");
    s.click(at);
    s.run(16);
    s.click_again(at, 2);
    let sent = s.sent();
    let count = sent.iter().filter(|c| **c == Command::InstallUpdate);
    assert_eq!(count.count(), 1);
}

#[test]
fn an_alert_after_a_long_rest_still_nudges() {
    let mut s = Stage::new(DARK, 4.0).unwrap();
    s.settle();
    s.cx.background_executor()
        .advance_clock(Duration::from_secs(10));
    give(&mut s, web());
    let mut tallest = 0.0f32;
    for _ in 0..20 {
        s.run(16);
        tallest = tallest.max(s.bounds("pill").size.height.into());
    }
    assert!(tallest > 40.5, "最高 {tallest}");
}

#[test]
fn agents_waiting_in_fullscreen_only_lights_the_edge() {
    let mut s = stage();
    s.change(|i, window, cx| i.set_fullscreen(true, window, cx));
    s.settle();
    assert!(s.island(|i| i.hidden()));
    let mut one = agents_sample::work();
    one.phase = island_agents::hub::Phase::Waiting;
    give(&mut s, Event::AgentSessions(vec![one]));
    s.settle();
    assert!(s.island(|i| i.hidden()));
    assert_eq!(s.hot().hover.size.width, px(96.0));
    let island = s.model.clone();
    assert!(!s.cx.update(|_, cx| island.read(cx).buried(cx)));
}

#[test]
fn time_never_steps_back_at_whole_scale() {
    let mut s = Stage::new(DARK, 1.0).unwrap();
    let at = s.center("pill");
    for (leg, way) in [(at, -1.0), (FAR, 1.0)] {
        let mut last = s.bounds("time").left();
        s.point_to(leg);
        for _ in 0..45 {
            s.run(16);
            let now = s.bounds("time").left();
            assert!(f32::from(now - last) * way >= 0.0, "{last:?} 到 {now:?}");
            last = now;
        }
    }
}

#[test]
fn capsule_content_glides_when_its_width_changes() {
    let changes: [fn(&mut Stage); 2] = [
        |s| {
            s.data(|store, cx| {
                store.act(cx, |m, now, out| {
                    let now = now.timestamp().as_millisecond();
                    m.music.seek(36_600, now, out);
                });
            });
        },
        |s| s.data(|store, cx| store.act(cx, |m, now, _| m.alarms.start(now))),
    ];
    for (i, change) in changes.into_iter().enumerate() {
        let mut s = Stage::full(DARK, 1.0).unwrap();
        s.data(|store, cx| {
            agents_sample::show(store, vec![], 12, cx);
            store.act(cx, |m, _, _| m.alarms.cancel());
        });
        s.settle();
        let first = f32::from(s.bounds("cover").left());
        let mut last = first;
        change(&mut s);
        for frame in 0..60 {
            s.run(16);
            let now = f32::from(s.bounds("cover").left());
            assert!((now - last).abs() < 6.0, "{i} {frame} 帧 {last} 到 {now}");
            last = now;
        }
        assert!((last - first).abs() > 4.0, "{i} 宽度没变");
    }
}

#[test]
fn double_click_on_a_popup_does_not_expand() {
    let mut s = stage();
    give(
        &mut s,
        Event::Notifications(vec![NotificationItem {
            id: 1,
            arrival: 1,
            app: "微信".into(),
            title: "林然".into(),
            body: "晚上还打球吗".into(),
            ..Default::default()
        }]),
    );
    s.settle();
    let at = s.center("pill");
    s.click(at);
    s.run(128);
    s.click_again(at, 2);
    s.settle();
    let sent = s.sent();
    assert!(sent.iter().any(|c| matches!(c, Command::Activate { .. })));
    assert_ne!(s.island(|i| i.mode()), Mode::Large);
}

#[test]
fn days_later_it_still_rests() {
    let mut s = stage();
    let at = s.center("pill");
    let first = s.bounds("pill");
    for day in 0..5 {
        for _ in 0..6 {
            s.cx.background_executor()
                .advance_clock(Duration::from_secs(4 * 3600));
            s.run(32);
            assert!(!restless(&mut s), "第 {day} 天");
        }
        s.click(at);
        s.settle();
        s.wheel(point(px(WINDOW.width / 2.0), px(30.0)), 3.0);
        s.settle();
        s.keys("escape");
        s.point_to(FAR);
        s.settle();
        assert_eq!(s.bounds("pill"), first);
        assert!(!restless(&mut s));
    }
}

/// 每个字号都会在字形缓存里留一份
#[test]
fn flying_text_uses_few_sizes() {
    for (page, name, most) in [
        (Page::Alarm, "remain", 90),
        (Page::Agents, "stage", 20),
        (Page::Music, "lyric", 20),
    ] {
        let mut s = Stage::full(DARK, 8.0).unwrap();
        s.data(|store, cx| {
            store.act(cx, |m, now, _| {
                m.alarms.cancel();
                if page != Page::Music {
                    m.music = Default::default();
                }
                if page == Page::Alarm {
                    m.alarms.start(now);
                }
            });
            if page != Page::Agents {
                agents_sample::show(store, vec![], 12, cx);
            }
        });
        s.open(page);
        s.change(|i, window, cx| i.collapse(window, cx));
        let mut seen = Vec::new();
        for _ in 0..400 {
            s.cx.background_executor()
                .advance_clock(Duration::from_millis(1));
            s.cx.run_until_parked_with_frame();
            seen.push(s.bounds(name).size.height);
        }
        seen.sort_by(|a, b| a.partial_cmp(b).unwrap());
        seen.dedup();
        assert!((10..most).contains(&seen.len()), "{name} {}", seen.len());
    }
}

#[test]
fn flying_letter_uses_few_sizes() {
    let mut s = Stage::new(DARK, 64.0).unwrap();
    let item = NotificationItem {
        id: 1,
        aumid: "app".into(),
        app: "微信".into(),
        title: "南湖".into(),
        arrival: s.data(|store, cx| store.ms(cx)),
        ..Default::default()
    };
    give(&mut s, Event::Notifications(vec![item]));
    s.run(1000);
    let mut seen = vec![s.bounds("letter").size.width];
    s.change(|i, window, cx| i.open(Page::Messages, window, cx));
    for _ in 0..500 {
        s.cx.background_executor()
            .advance_clock(Duration::from_millis(1));
        s.cx.run_until_parked_with_frame();
        seen.push(s.bounds("letter").size.width);
    }
    seen.sort_by(|a, b| a.partial_cmp(b).unwrap());
    seen.dedup();
    assert!((4..20).contains(&seen.len()), "{} {seen:?}", seen.len());
}

#[test]
fn a_long_alert_reads_out_under_the_pointer() {
    let mut s = stage();
    let link = "https://example.com/a/very/long/path/that/never/fits/in/the/bar";
    give(&mut s, Event::Clipboard(Clip::Text(link.into())));
    s.run(1500);
    let at = s.center("pill");
    let words = |s: &mut Stage| -> Vec<_> {
        let shot = s.shot().unwrap();
        let middle = WINDOW.width as u32 / 2;
        (middle - 120..middle + 70)
            .map(|x| *shot.get_pixel(x, 30))
            .collect()
    };
    s.point_to(at);
    s.run(350);
    let rest = words(&mut s);
    s.run(1500);
    assert!(words(&mut s) != rest);
}

#[test]
fn companion_dots_grow_in() {
    for reduced in [false, true] {
        set_reduced(reduced);
        let mut s = Stage::full(DARK, 4.0).unwrap();
        s.click(point(px(WINDOW.width / 2.0), px(30.0)));
        s.settle();
        s.keys("escape");
        s.away();
        s.run(192);
        let wide = f32::from(s.bounds("companion-0").size.width);
        assert_eq!(wide == 6.0, reduced, "{wide}");
        s.settle();
        assert_eq!(s.bounds("companion-0").size.width, px(6.0));
        set_reduced(false);
    }
}

#[test]
fn hover_bar_comes_back_after_an_alert() {
    for full in [false, true] {
        let mut s = stage();
        s.change(|i, window, cx| i.set_fullscreen(full, window, cx));
        s.settle();
        let at = point(px(WINDOW.width / 2.0), px(if full { 1.0 } else { 30.0 }));
        s.point_to(FAR);
        s.point_to(at);
        s.settle();
        assert_eq!(s.island(|i| i.mode()), Mode::Quick);
        give(&mut s, web());
        s.settle();
        assert!(s.find("open").is_some() && s.find("settings").is_none());
        s.data(|store, cx| store.act(cx, |m, _, _| m.dismiss()));
        s.settle();
        assert_eq!(s.island(|i| i.mode()), Mode::Quick);
        assert!(s.find("settings").is_some());
        s.point_to(FAR);
        s.settle();
        assert_eq!(s.island(|i| i.mode()), Mode::Still);
        assert_eq!(s.island(|i| i.hidden()), full);
    }
}

#[test]
fn hover_buttons_work_through_a_nudge() {
    let mut s = stage();
    let mut one = agents_sample::work();
    give(&mut s, Event::AgentSessions(vec![one.clone()]));
    let at = s.center("pill");
    s.point_to(at);
    s.settle();
    one.phase = island_agents::hub::Phase::Idle;
    give(&mut s, Event::AgentSessions(vec![one]));
    s.run(32);
    assert!(s.island(|i| i.moving()));
    let gear = s.center("settings");
    s.click(gear);
    assert!(s.sent().contains(&Command::OpenSettings(None)));
}

#[test]
fn edge_color_never_flips_in_one_frame() {
    let mut s = stage();
    let at = s.center("pill");
    s.drag(at, 0.0, -30.0);
    s.point_to(FAR);
    s.settle();
    let edge = |s: &mut Stage| s.shot().unwrap().get_pixel(WINDOW.width as u32 / 2, 1).0;
    let far = |a: [u8; 4], b: [u8; 4]| (0..3).map(|i| a[i].abs_diff(b[i])).max().unwrap();
    let mut one = agents_sample::work();
    one.phase = island_agents::hub::Phase::Waiting;
    for sessions in [vec![one], vec![]] {
        let first = edge(&mut s);
        let mut last = first;
        let mut most = 0;
        give(&mut s, Event::AgentSessions(sessions));
        for _ in 0..60 {
            s.run(16);
            let now = edge(&mut s);
            most = most.max(far(now, last));
            last = now;
        }
        assert!(most < far(first, last) / 2, "{most} {first:?} {last:?}");
    }
}
