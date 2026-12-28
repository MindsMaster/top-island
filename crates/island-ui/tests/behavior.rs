use gpui::{point, px, Pixels, Point};
use island_state::message::{Clip, Update};
use island_state::{Command, Event, Mode, Page};
use island_ui::headless::Stage;
use island_ui::{Lang, Look, WINDOW};

const DARK: Look = Look {
    lang: Lang::Zh,
    light: false,
};

const FAR: Point<Pixels> = point(px(4.0), px(200.0));

fn stage() -> Stage {
    Stage::new(DARK, 1.0).unwrap()
}

fn opened() -> Stage {
    let mut s = stage();
    let at = s.center("pill");
    s.click(at);
    s.settle();
    assert_eq!(s.island(|i| i.mode()), Mode::Large);
    s
}

fn left(s: &mut Stage) -> bool {
    s.sent().contains(&Command::Quit)
}

#[test]
fn hover_buttons_stay_outside_resting_pill() {
    for lang in [Lang::Zh, Lang::En] {
        let mut s = Stage::new(Look { lang, ..DARK }, 1.0).unwrap();
        let rest = s.bounds("pill");
        s.point_to(rest.center());
        s.settle();
        assert_eq!(s.island(|i| i.mode()), Mode::Quick);
        for name in ["settings", "quit"] {
            let button = s.bounds(name);
            assert!(button.left() > rest.right(), "{name} {button:?} {rest:?}");
            assert!(button.right() < s.bounds("pill").right());
        }
    }
}

#[test]
fn hover_buttons_ignore_clicks_until_settled() {
    let mut s = stage();
    let at = s.center("pill");
    s.point_to(at);
    s.settle();
    let quit = s.center("quit");
    s.point_to(FAR);
    s.settle();

    s.point_to(at);
    s.run(180);
    assert!(s.island(|i| i.moving()));

    s.click(quit);
    s.settle();
    assert!(!left(&mut s) && s.find("confirm").is_none());
}

#[test]
fn resting_area_always_opens() {
    let rest = stage().bounds("pill");
    let spots = [0.1, 0.5, 0.9].map(|t| point(rest.left() + rest.size.width * t, rest.center().y));
    for spot in spots {
        for wait in [0, 60, 120, 200, 320, 800] {
            let mut s = stage();
            s.point_to(spot);
            s.run(wait);
            s.click(spot);
            s.settle();
            assert_eq!(s.island(|i| i.mode()), Mode::Large, "{spot:?} {wait}ms");
            assert_eq!(s.island(|i| i.page()), Page::Weather);
        }
    }
}

#[test]
fn double_click_does_not_change_page() {
    let mut s = stage();
    let at = s.center("pill");
    for wait in [16, 120, 240, 480] {
        s.click(at);
        s.run(wait);
        s.click_again(at, 2);
        s.settle();
        assert_eq!(s.island(|i| i.mode()), Mode::Large);
        assert_eq!(s.island(|i| i.page()), Page::Weather, "{wait}");
        s.keys("escape");
        s.settle();
    }
}

#[test]
fn dock_takes_a_click_while_still_opening() {
    for wait in [160, 320] {
        let mut s = stage();
        let at = s.center("pill");
        s.click(at);
        s.run(wait);
        assert!(s.island(|i| i.moving()));
        let tasks = s.center("dock-tasks");
        s.click(tasks);
        s.settle();
        assert_eq!(s.island(|i| i.page()), Page::Tasks, "{wait}");
    }
}

#[test]
fn quit_asks_first() {
    let mut s = stage();
    let at = s.center("pill");
    s.point_to(at);
    s.settle();
    let quit = s.center("quit");
    s.click(quit);
    s.settle();
    assert!(!left(&mut s));
    let confirm = s.center("confirm");
    s.click(confirm);
    assert!(left(&mut s));
}

#[test]
fn double_click_on_quit_takes_it_back() {
    let mut s = stage();
    let at = s.center("pill");
    s.point_to(at);
    s.settle();
    let quit = s.center("quit");
    s.click(quit);
    s.run(120);
    assert!(s.bounds("cancel").contains(&quit));
    s.click(quit);
    s.settle();
    assert!(!left(&mut s));
    assert!(s.find("confirm").is_none());
}

#[test]
fn asking_stays_under_the_pointer() {
    for lang in [Lang::Zh, Lang::En] {
        let mut s = Stage::new(Look { lang, ..DARK }, 1.0).unwrap();
        let at = s.center("pill");
        s.point_to(at);
        s.settle();
        let quit = s.center("quit");
        s.click(quit);
        s.settle();
        s.point_to(quit);
        s.settle();
        assert!(s.bounds("pill").contains(&quit));
        assert!(s.find("confirm").is_some());
    }
}

#[test]
fn time_slides_without_jumps() {
    let mut s = stage();
    let rest = s.bounds("pill").center();
    let time = s.center("time");
    assert!((f32::from(time.x) - f32::from(rest.x)).abs() < 1.0);
    let mut last = time.x;
    for leg in [rest, FAR] {
        s.point_to(leg);
        for _ in 0..50 {
            s.run(16);
            let now = s.center("time").x;
            assert!(f32::from(now - last).abs() < 40.0);
            last = now;
        }
    }
    assert!(f32::from(last - time.x).abs() < 1.0);
}

#[test]
fn interrupted_motion_is_continuous() {
    let mut s = stage();
    let at = s.center("pill");
    s.click(at);
    let mut last = f32::from(s.bounds("pill").size.width);
    let mut fastest = 0.0f32;
    for frame in 0..60 {
        if frame == 6 {
            s.change(|i, window, cx| i.collapse(window, cx));
        }
        if frame == 10 {
            s.change(|i, window, cx| i.open(Page::Tasks, window, cx));
        }
        s.run(16);
        let width = f32::from(s.bounds("pill").size.width);
        fastest = fastest.max((width - last).abs());
        last = width;
    }
    assert!((last - 480.0).abs() < 1.0);
    assert!(fastest < 75.0, "一帧变了 {fastest}");
}

#[test]
fn drag_up_hides_and_edge_brings_back() {
    let mut s = stage();
    let at = s.center("pill");
    s.drag(at, 0.0, -30.0);
    s.settle();
    assert!(s.island(|i| i.hidden()));
    let hot = s.hot();
    assert_eq!(hot.interactive, Some(Vec::new()));

    s.point_to(FAR);
    s.point_to(point(px(WINDOW.width / 2.0), px(1.0)));
    s.run(400);
    assert!(s.island(|i| i.hidden()));
    s.run(400);
    assert!(!s.island(|i| i.hidden()));
    s.point_to(FAR);
    s.settle();
    assert!(!s.island(|i| i.hidden()));
}

#[test]
fn whole_resting_width_brings_it_back() {
    let rest = stage().bounds("pill");
    for x in [rest.left() + px(2.0), rest.right() - px(2.0)] {
        let mut s = stage();
        let at = s.center("pill");
        s.drag(at, 0.0, -30.0);
        s.settle();
        s.point_to(FAR);
        s.point_to(point(x, px(1.0)));
        s.run(800);
        assert!(!s.island(|i| i.hidden()));
    }
}

#[test]
fn old_link_is_gone_when_pulled_back() {
    let mut s = stage();
    let at = s.center("pill");
    s.drag(at, 0.0, -30.0);
    s.settle();
    s.point_to(FAR);
    let copied = Event::Clipboard(Clip::Text("https://example.com/a".into()));
    s.data(|store, cx| store.receive(copied, cx));
    s.run(10_000);
    s.point_to(point(px(WINDOW.width / 2.0), px(1.0)));
    s.settle();
    assert!(!s.island(|i| i.hidden()));
    assert!(s.find("open").is_none() && s.find("settings").is_some());
}

#[test]
fn fullscreen_peek_hides_again_on_leave() {
    let mut s = stage();
    s.change(|i, window, cx| i.set_fullscreen(true, window, cx));
    s.settle();
    s.point_to(FAR);
    s.point_to(point(px(WINDOW.width / 2.0), px(1.0)));
    s.run(800);
    assert!(!s.island(|i| i.hidden()));
    s.point_to(FAR);
    s.settle();
    assert!(s.island(|i| i.hidden()));
}

#[test]
fn fullscreen_hides_even_when_open() {
    let mut s = opened();
    s.change(|i, window, cx| i.set_fullscreen(true, window, cx));
    s.settle();
    assert!(s.island(|i| i.hidden()));
    s.change(|i, window, cx| i.set_fullscreen(false, window, cx));
    s.settle();
    assert!(!s.island(|i| i.hidden()));
}

#[test]
fn resting_island_asks_for_no_frames() {
    for mut s in [stage(), opened()] {
        s.settle();
        assert!(!s.wants_frame());
    }
}

#[test]
fn highlight_clears_when_pointer_leaves_first_time() {
    let mut s = opened();
    let away = point(px(WINDOW.width / 2.0), px(300.0));
    s.point_to(away);
    s.settle();
    let first = s.shot().unwrap();
    let calendar = s.center("dock-calendar");
    s.point_to(calendar);
    s.settle();
    s.point_to(away);
    s.settle();
    assert!(first == s.shot().unwrap());
}

#[test]
fn only_a_press_outside_collapses() {
    let mut s = opened();
    let at = s.center("dock");
    s.point_to(at);
    s.point_to(FAR);
    s.run(5000);
    assert_eq!(s.island(|i| i.mode()), Mode::Large);
    s.change(|i, window, cx| i.outside(window, cx));
    s.settle();
    assert_eq!(s.island(|i| i.mode()), Mode::Still);
}

#[test]
fn hover_bar_still_leaves_by_itself() {
    let mut s = stage();
    let at = s.center("pill");
    s.point_to(at);
    s.settle();
    assert_eq!(s.island(|i| i.mode()), Mode::Quick);
    s.change(|i, window, cx| i.outside(window, cx));
    assert_eq!(s.island(|i| i.mode()), Mode::Quick);
    s.point_to(FAR);
    s.settle();
    assert_eq!(s.island(|i| i.mode()), Mode::Still);
}

#[test]
fn escape_collapses() {
    let mut s = opened();
    s.keys("escape");
    assert_eq!(s.island(|i| i.mode()), Mode::Still);
}

#[test]
fn gap_between_dock_and_panel_is_outside() {
    let mut s = opened();
    let hot = s.hot();
    assert!(hot.open);
    let (dock, panel) = (s.bounds("dock"), s.bounds("pill"));
    let parts = hot.interactive.unwrap();
    assert_eq!(parts, [dock, panel]);
    let gap = point(dock.center().x, (dock.bottom() + panel.top()) / 2.0);
    assert!(parts.iter().all(|part| !part.contains(&gap)));
}

#[test]
fn every_notch_turns_one_page() {
    for pause in [16, 48, 200] {
        let mut s = opened();
        let at = s.center("dock");
        for turned in 1..=7 {
            s.wheel(at, 3.0);
            assert_eq!(s.island(|i| i.page().index()), turned, "间隔 {pause}");
            s.run(pause);
        }
        s.wheel(at, 3.0);
        s.settle();
        assert_eq!(s.island(|i| i.shown()), Page::Messages);
        for _ in 0..9 {
            s.wheel(at, -3.0);
        }
        s.settle();
        assert_eq!(s.island(|i| i.shown()), Page::Weather);
    }
}

#[test]
fn fast_roll_skips_pages_in_between() {
    let mut s = opened();
    let at = s.center("dock");
    let mut seen = vec![s.island(|i| i.shown())];
    for _ in 0..5 {
        s.wheel(at, 3.0);
        seen.push(s.island(|i| i.shown()));
        s.run(32);
    }
    s.settle();
    seen.push(s.island(|i| i.shown()));
    seen.dedup();
    assert_eq!(seen, [Page::Weather, Page::Music, Page::Alarm]);
}

#[test]
fn wheel_over_panel_keeps_the_page() {
    let mut s = opened();
    let at = s.center("pill");
    s.wheel(at, 9.0);
    s.settle();
    assert_eq!(s.island(|i| i.page()), Page::Weather);
}

#[test]
fn sideways_drag_turns_the_page() {
    let mut s = opened();
    let at = s.center("pill");
    s.drag(at, -60.0, 4.0);
    s.settle();
    assert_eq!(s.island(|i| i.page()), Page::Music);
    s.drag(at, 30.0, 0.0);
    assert_eq!(s.island(|i| i.page()), Page::Music);
}

#[test]
fn holding_a_control_keeps_the_whole_window_clickable() {
    let far = point(px(20.0), px(280.0));
    for (page, name) in [
        (Page::Music, "progress"),
        (Page::Alarm, "ruler"),
        (Page::Tasks, "tasks-new"),
    ] {
        let mut s = Stage::full(DARK, 1.0).unwrap();
        s.data(|store, cx| store.act(cx, |model, _, _| model.alarms.cancel()));
        s.open(page);
        let rest = s.hot();
        let at = s.center(name);
        s.hold(at);
        assert!(s.hot().interactive.is_none(), "{name}");
        s.drag_to(far);
        assert!(s.hot().interactive.is_none(), "{name}");
        s.release(far);
        assert_eq!(s.hot(), rest, "{name}");

        s.hold(at);
        s.point_to(far);
        s.point_to(far);
        assert_eq!(s.hot(), rest, "{name} 没收到松手");
    }
}

#[test]
fn hiding_mid_press_lets_go() {
    for page in [None, Some(Page::Alarm)] {
        let mut s = stage();
        let rest = s.hot();
        if let Some(page) = page {
            s.open(page);
        }
        let at = s.center(if page.is_some() { "ruler" } else { "pill" });
        s.hold(at);
        s.change(|i, window, cx| i.set_fullscreen(true, window, cx));
        s.point_to(point(px(-1.0), px(-1.0)));
        s.settle();
        s.change(|i, window, cx| i.set_fullscreen(false, window, cx));
        s.settle();
        assert_eq!(s.hot(), rest, "{page:?}");
    }
}

#[test]
fn alert_waits_until_the_panel_closes() {
    let mut s = opened();
    let ready = Event::Update(Update::Ready("0.1.0".into()));
    s.data(|store, cx| store.receive(ready, cx));
    s.run(30_000);
    assert_eq!(s.island(|i| i.mode()), Mode::Large);
    s.keys("escape");
    s.settle();
    let at = s.center("restart");
    s.click(at);
    assert!(s.sent().contains(&Command::InstallUpdate));
    s.settle();
    assert!(s.find("restart").is_none());
}

#[test]
fn update_stays_until_put_off() {
    let mut s = stage();
    let ready = Event::Update(Update::Ready("0.1.0".into()));
    s.data(|store, cx| store.receive(ready, cx));
    s.run(60_000);
    let at = s.center("later");
    s.click(at);
    s.settle();
    assert!(s.find("restart").is_none());
    assert!(!s.sent().contains(&Command::InstallUpdate));
}

#[test]
fn copied_link_can_be_opened_for_six_seconds() {
    let copied = || Event::Clipboard(Clip::Text("https://example.com/a".into()));
    let mut s = stage();
    s.data(|store, cx| store.receive(copied(), cx));
    s.run(5500);
    let at = s.center("open");
    s.click(at);
    let open = Command::OpenUrl("https://example.com/a".into());
    assert!(s.sent().contains(&open));

    let mut s = stage();
    s.data(|store, cx| store.receive(copied(), cx));
    s.run(7000);
    assert!(s.find("open").is_none());
}

#[test]
fn one_escape_closes_from_any_field() {
    let fields: [(Page, &[&str]); 8] = [
        (Page::Tasks, &["tasks-new"]),
        (Page::Tasks, &["tasks-view-1"]),
        (Page::Calendar, &["calendar-add"]),
        (Page::Clipboard, &["lead"]),
        (Page::Alarm, &["add", "name"]),
        (Page::Alarm, &["add", "hour"]),
        (Page::Alarm, &["ruler"]),
        (Page::Alarm, &["add", "cancel"]),
    ];
    for (page, path) in fields {
        let mut s = Stage::full(DARK, 1.0).unwrap();
        s.data(|store, cx| store.act(cx, |model, _, _| model.alarms.cancel()));
        s.open(page);
        for name in path {
            let at = s.center(name);
            s.click(at);
            s.settle();
        }
        s.keys("escape");
        assert_eq!(s.island(|i| i.mode()), Mode::Still, "{path:?}");
    }
}

#[test]
fn escape_after_a_click_shows_no_focus_ring() {
    let mut s = stage();
    let root = s.change(|_, window, cx| window.focused(cx));
    s.open(Page::Calendar);
    for name in ["dock-tasks", "tasks-view-1"] {
        let at = s.center(name);
        s.click(at);
        s.settle();
    }
    assert!(s.change(|_, window, cx| window.focused(cx)) != root);
    s.keys("escape");
    assert!(s.change(|_, window, cx| window.focused(cx)) == root);
}

#[test]
fn escape_reaches_the_island_after_tabbing_and_turning() {
    let mut s = opened();
    s.keys("tab tab tab");
    let at = s.center("dock");
    s.wheel(at, 9.0);
    s.settle();
    s.keys("escape");
    assert_eq!(s.island(|i| i.mode()), Mode::Still);
}

#[test]
fn tab_stops_at_the_current_page_and_settings_only() {
    let settings = |s: &mut Stage| {
        let sent = s.sent();
        sent.iter().any(|c| matches!(c, Command::OpenSettings(_)))
    };
    let mut s = opened();
    s.keys("tab tab enter");
    assert!(settings(&mut s));

    let mut s = opened();
    s.keys("tab right right left right");
    s.settle();
    assert_eq!(s.island(|i| i.page()), Page::Agents);
    s.keys("tab shift-tab left");
    s.settle();
    assert_eq!(s.island(|i| i.page()), Page::Music);
    s.keys("tab enter");
    assert!(settings(&mut s));
}

#[test]
fn waking_up_catches_up_at_once() {
    let mut s = stage();
    let ringing = s.data(|store, cx| {
        let start = store.now(cx).mono + -61_000;
        store.model.alarms.set_minutes(1);
        store.model.alarms.start(start);
        store.wake(cx);
        store.model.alarms.ringing.is_some()
    });
    assert!(ringing);
}

#[test]
fn fast_clicks_inside_a_page_all_count() {
    let shots = [true, false].map(|chain| {
        let mut s = Stage::full(DARK, 1.0).unwrap();
        for (dock, name) in [("dock-music", "next"), ("dock-calendar", "calendar-next")] {
            s.open(Page::Weather);
            let at = s.center(dock);
            s.click(at);
            s.settle();
            s.sent();
            let next = s.center(name);
            for count in 1..=3 {
                s.click_again(next, if chain { count } else { 1 });
                s.run(64);
            }
            if name == "next" {
                let sent = s.sent();
                let next = |c: &&Command| matches!(c, Command::Music(_));
                assert_eq!(sent.iter().filter(next).count(), 3);
            }
        }
        s.away();
        s.settle();
        s.shot().unwrap()
    });
    assert!(shots[0] == shots[1]);
}

#[test]
fn double_click_on_the_gear_opens_settings_once() {
    for wait in [0, 64, 400] {
        let mut s = opened();
        let gear = s.bounds("dock-message").center() + point(px(40.0), px(0.0));
        s.click(gear);
        s.run(wait);
        s.click_again(gear, 2);
        s.settle();
        let sent = s.sent();
        let settings = |c: &&Command| matches!(c, Command::OpenSettings(_));
        assert_eq!(sent.iter().filter(settings).count(), 1, "{wait}");
        assert_eq!(s.island(|i| i.mode()), Mode::Still, "{wait}");
    }
}
