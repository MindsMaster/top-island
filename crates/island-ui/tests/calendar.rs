use std::time::Duration;

use gpui::{px, Context, TestBackgroundExecutorExt};
use island_state::{Command, Page};
use island_ui::headless::{calendar_sample as sample, Stage};
use island_ui::{Lang, Look, Store};
use serde_json::{json, Value};

const DARK: Look = Look {
    lang: Lang::Zh,
    light: false,
};

fn opened(fill: fn(&mut Store, &mut Context<Store>)) -> Stage {
    let mut s = Stage::new(DARK, 1.0).unwrap();
    s.data(fill);
    s.open(Page::Calendar);
    s.sent();
    s
}

fn tap(s: &mut Stage, name: &'static str) {
    let at = s.center(name);
    s.click(at);
}

fn press(s: &mut Stage, name: &'static str) {
    tap(s, name);
    s.settle();
}

fn write(s: &mut Stage, text: &str) {
    press(s, "calendar-add");
    s.write(text);
    s.settle();
}

fn stored(s: &mut Stage) -> Option<Value> {
    s.sent()
        .into_iter()
        .rev()
        .find_map(|command| match command {
            Command::Store("tasks", value) => Some(value),
            _ => None,
        })
}

fn last(s: &mut Stage) -> Value {
    let list = stored(s).expect("没存");
    list.as_array().unwrap().last().unwrap().clone()
}

fn done(s: &mut Stage, id: &str) -> bool {
    s.data(|store, _| {
        let mut list = store.model.tasks.list.iter();
        list.any(|task| task.id == id && task.done)
    })
}

fn overnight(s: &mut Stage) {
    s.cx.background_executor()
        .advance_clock(Duration::from_secs(3 * 3600));
    s.settle();
}

#[test]
fn week_fits_seven_columns_from_monday() {
    let mut s = opened(sample::few);
    let first = s.bounds("2026-11-30");
    let sunday = s.bounds("2026-12-06");
    assert_eq!(first.top(), sunday.top());
    assert!(s.bounds("2026-12-07").left() == first.left());
    assert!(s.bounds("2026-12-07").top() > first.top());
    assert_eq!(first.size.height, px(28.0));
    assert!(s.find("2027-01-03").is_some() && s.find("2027-01-04").is_none());
}

#[test]
fn months_of_four_and_six_weeks_fit() {
    let mut s = opened(sample::few);
    press(&mut s, "calendar-next");
    press(&mut s, "calendar-next");
    let end = s.bounds("2027-02-28");
    assert!(s.find("2027-03-01").is_none());
    let mut s = opened(sample::few);
    for _ in 0..4 {
        press(&mut s, "calendar-prev");
    }
    let low = s.bounds("2026-09-06");
    let bottom = s.bounds("pill").bottom() - px(11.0);
    assert!(end.bottom() <= bottom && low.bottom() <= bottom);
}

#[test]
fn days_around_the_month_turn_the_page() {
    let mut s = opened(sample::month);
    press(&mut s, "2027-01-02");
    assert!(s.find("2027-01-31").is_some());
    assert!(s.find("m32-0").is_some() && s.find("m22-0").is_none());
    press(&mut s, "2026-12-28");
    assert!(s.find("2026-12-01").is_some());
}

#[test]
fn view_is_stored_and_weeks_keep_the_weekday() {
    let mut s = opened(sample::month);
    press(&mut s, "calendar-view-0");
    assert_eq!(s.sent(), [Command::Store("calendarView", json!("week"))]);
    assert!(s.find("2026-12-20").is_none() && s.find("2026-12-27").is_some());
    press(&mut s, "calendar-next");
    assert!(s.find("m29-0").is_some());
    press(&mut s, "calendar-view-1");
    assert_eq!(s.sent(), [Command::Store("calendarView", json!("month"))]);
    assert!(s.find("m29-0").is_some());
}

#[test]
fn paging_back_and_forth_quickly_lands_where_it_started() {
    let mut s = opened(sample::few);
    for _ in 0..12 {
        tap(&mut s, "calendar-next");
        s.run(16);
    }
    for _ in 0..12 {
        tap(&mut s, "calendar-prev");
        s.run(16);
    }
    s.away();
    s.settle();
    assert!(s.find("2026-12-23").is_some() && s.find("2027-01-31").is_none());
    assert!(s.find("t0").is_some());
    assert!(!s.wants_frame());
}

#[test]
fn enter_adds_an_hour_at_nine() {
    let mut s = opened(sample::few);
    press(&mut s, "2026-12-25");
    assert!(s.find("hour").is_none());
    write(&mut s, "  和发行商通话 ");
    s.keys("enter");
    let made = last(&mut s);
    assert_eq!(made["text"], "和发行商通话");
    assert_eq!(made["due_time"], "2026-12-25T09:00:00");
    assert_eq!(made["end_time"], "2026-12-25T02:00:00.000Z");
    assert_eq!(made["all_day"], false);
    s.settle();
    assert!(s.find("hour").is_none());

    s.write("接着写");
    s.keys("enter");
    assert_eq!(last(&mut s)["text"], "接着写");
}

#[test]
fn blank_text_adds_nothing() {
    let mut s = opened(sample::few);
    write(&mut s, "   ");
    assert!(s.find("calendar-all-day").is_none());
    s.keys("enter");
    s.settle();
    assert!(stored(&mut s).is_none());
}

#[test]
fn time_takes_wheel_arrows_and_digits() {
    let mut s = opened(sample::few);
    write(&mut s, "a");
    let hour = s.center("hour");
    s.wheel(hour, -3.0);
    s.run(32);
    let minute = s.center("minute");
    s.wheel(minute, 3.0);
    s.run(32);
    tap(&mut s, "hour");
    s.run(32);
    s.keys("up enter");
    assert_eq!(last(&mut s)["due_time"], "2026-12-23T11:59:00");
    s.settle();

    s.write("默认时间");
    s.keys("enter");
    assert_eq!(last(&mut s)["due_time"], "2026-12-23T09:00:00");
    s.settle();

    s.write("b");
    s.run(32);
    tap(&mut s, "hour");
    s.run(32);
    s.keys("2 3 0 5 enter");
    let made = last(&mut s);
    assert_eq!(made["due_time"], "2026-12-23T23:05:00");
    assert_eq!(made["end_time"], "2026-12-23T16:05:00.000Z");
}

#[test]
fn all_day_hides_the_time_and_resets_after_adding() {
    let mut s = opened(sample::few);
    write(&mut s, "交房租");
    press(&mut s, "calendar-all-day");
    assert!(s.find("hour").is_none());
    s.keys("enter");
    let made = last(&mut s);
    assert_eq!(made["due_time"], "2026-12-23T00:00:00");
    assert_eq!(made["all_day"], true);
    s.settle();
    s.write("开会");
    s.settle();
    assert!(s.find("hour").is_some());
}

#[test]
fn clicking_twice_quickly_ticks_once() {
    let mut s = opened(sample::few);
    for (i, name) in ["t0", "t1-tick"].into_iter().enumerate() {
        let at = s.center(name);
        s.click(at);
        assert_eq!(stored(&mut s).expect(name)[i]["done"], true);
        s.click_again(at, 2);
        assert!(stored(&mut s).is_none(), "{name}");
        s.settle();
    }
    press(&mut s, "t0-tick");
    assert_eq!(stored(&mut s).unwrap()[0]["done"], false);
}

#[test]
fn tick_lands_even_if_the_panel_closes() {
    let mut s = opened(sample::few);
    tap(&mut s, "t0");
    s.keys("escape");
    s.settle();
    assert!(done(&mut s, "t0"));
}

#[test]
fn tick_does_not_undo_what_an_agent_did_meanwhile() {
    let mut s = opened(sample::few);
    tap(&mut s, "t0");
    s.run(32);
    s.data(|store, cx| store.act(cx, |model, _, out| model.tasks.mark("t0", true, out)));
    s.settle();
    assert!(done(&mut s, "t0"));
}

#[test]
fn tick_stays_on_when_an_agent_ticks_too() {
    let watch = |agent: bool| {
        let mut s = opened(sample::few);
        tap(&mut s, "t0");
        let mut seen = Vec::new();
        for i in 0..20 {
            if agent && i == 3 {
                s.data(|store, cx| {
                    store.act(cx, |model, _, out| model.tasks.mark("t0", true, out));
                });
            }
            s.run(16);
            let row = s.bounds("t0-tick");
            let shot = s.shot().unwrap();
            let (x, y) = (f32::from(row.left()) as u32, f32::from(row.top()) as u32);
            let area = (0..18 * 18).map(|i| *shot.get_pixel(x + i % 18, y + i / 18));
            seen.push(area.collect::<Vec<_>>());
        }
        seen
    };
    assert!(watch(true) == watch(false));
}

#[test]
fn delete_shows_on_hover_and_leaves_the_rest() {
    let mut s = opened(sample::few);
    assert!(s.find("t0-delete").is_none());
    let at = s.center("t0");
    s.point_to(at);
    s.settle();
    press(&mut s, "t0-delete");
    let list = stored(&mut s).unwrap();
    assert_eq!(list.as_array().unwrap().len(), 3);
    assert_eq!(list[0]["done"], false);
    assert!(s.find("t0").is_none());
}

#[test]
fn busy_day_scrolls_to_the_end_and_a_new_day_starts_at_the_top() {
    let mut s = opened(sample::month);
    let view = s.bounds("calendar-list");
    assert_eq!(view.size.height, px(108.0));
    let add = s.bounds("calendar-add");
    assert_eq!(add.top(), view.bottom());
    s.wheel(view.center(), 40.0);
    s.settle();
    let end = s.bounds("m22-7");
    assert!(
        (f32::from(end.bottom() - view.bottom())).abs() < 1.0,
        "{end:?}"
    );
    press(&mut s, "2026-12-28");
    assert_eq!(s.bounds("m27-0").top(), view.top());
}

fn add_late(s: &mut Stage) -> &'static str {
    write(s, "夜宵");
    tap(s, "hour");
    s.run(32);
    s.keys("2 3 0 0 enter");
    s.settle();
    s.data(|store, _| store.model.tasks.list.last().unwrap().id.clone())
        .leak()
}

#[test]
fn a_new_event_scrolls_into_view() {
    let mut s = opened(sample::month);
    let id = add_late(&mut s);
    let view = s.bounds("calendar-list");
    let row = s.find(id).expect("没滚到");
    let off = f32::from(row.bottom() - view.bottom());
    assert!(off.abs() < 1.0, "{off}");
    assert!(!s.wants_frame());
}

#[test]
fn a_list_that_fits_does_not_scroll_later() {
    let mut s = opened(sample::few);
    let id = add_late(&mut s);
    assert_eq!(s.bounds(id).bottom(), s.bounds("calendar-list").bottom());
    s.data(sample::month);
    s.settle();
    assert_eq!(s.bounds("m22-0").top(), s.bounds("calendar-list").top());
}

#[test]
fn add_field_follows_the_last_row() {
    let mut s = opened(sample::few);
    assert_eq!(s.bounds("calendar-add").top(), s.bounds("t1").bottom());
    press(&mut s, "2026-12-25");
    let top = s.bounds("calendar-add").top();
    assert_eq!(top, s.bounds("calendar-list").top());
}

#[test]
fn arrows_walk_the_days() {
    let mut s = opened(sample::month);
    press(&mut s, "2026-12-23");
    s.keys("right down");
    s.settle();
    assert!(s.find("m30-0").is_some());
    s.keys("right");
    s.settle();
    assert!(s.find("2027-01-31").is_some());
    press(&mut s, "calendar-view-0");
    press(&mut s, "2027-01-01");
    s.keys("up left");
    s.settle();
    assert!(s.find("m23-0").is_none() && s.find("2026-12-21").is_some());
}

#[test]
fn today_moves_on_at_midnight() {
    let mut s = opened(sample::few);
    overnight(&mut s);
    assert!(s.find("t2").is_some() && s.find("t0").is_none());

    let mut s = opened(sample::few);
    press(&mut s, "2026-12-26");
    overnight(&mut s);
    assert!(s.find("t3").is_some());

    let mut s = opened(sample::few);
    write(&mut s, "写到一半");
    overnight(&mut s);
    s.keys("enter");
    assert_eq!(last(&mut s)["due_time"], "2026-12-23T09:00:00");
}

#[test]
fn long_text_stays_inside() {
    let mut s = opened(sample::long);
    let right = s.bounds("calendar-list").right();
    assert!(s.bounds("l0").right() <= right);
    write(&mut s, &"很长的日程".repeat(40));
    assert!(s.bounds("calendar-all-day").right() <= right);
    press(&mut s, "calendar-view-0");
    assert_eq!(s.bounds("2026-12-24").size.width, px(220.0));
}

#[test]
fn rests_without_frames() {
    for fill in [sample::fill, sample::few, sample::month, sample::long] {
        let mut s = opened(fill);
        assert!(!s.wants_frame());
        press(&mut s, "calendar-view-0");
        s.away();
        s.settle();
        assert!(!s.wants_frame());
    }
}
