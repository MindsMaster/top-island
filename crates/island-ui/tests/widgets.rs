use std::cell::RefCell;
use std::rc::Rc;

use gpui::prelude::*;
use gpui::{div, point, px, Context, Div, Entity, EntityInputHandler, Focusable, Pixels, Window};
use island_ui::widgets::rig::Rig;
use island_ui::widgets::*;
use island_ui::{set_reduced, strings as s, Lang, Look};

const DARK: Look = Look {
    lang: Lang::Zh,
    light: false,
};

fn rig<V: 'static>(
    model: impl FnOnce(&mut Window, &mut Context<V>) -> V,
    draw: impl Fn(&mut V, &mut Window, &mut Context<V>) -> Div + 'static,
) -> Rig<V> {
    Rig::new(DARK, 1.0, (400.0, 300.0), model, draw).unwrap()
}

struct Form {
    input: Entity<TextInput>,
    events: Rc<RefCell<Vec<InputEvent>>>,
}

fn form(make: fn(TextInput) -> TextInput) -> Rig<Form> {
    let mut rig = rig(
        move |_, cx| {
            let input = cx.new(|cx| make(TextInput::new(cx).hint(s::tasks_new_placeholder)));
            let events = Rc::<RefCell<Vec<_>>>::default();
            let log = events.clone();
            cx.subscribe(&input, move |_, _, event, _| log.borrow_mut().push(*event))
                .detach();
            Form { input, events }
        },
        |form, _, _| {
            div()
                .p(px(20.0))
                .w(px(200.0))
                .debug_selector(|| "form".into())
                .child(form.input.clone())
        },
    );
    rig.change(|form, window, cx| form.input.update(cx, |i, cx| i.edit(window, cx)));
    rig.run(32);
    rig
}

impl Form {
    fn take(&self) -> Vec<InputEvent> {
        std::mem::take(&mut self.events.borrow_mut())
    }
}

fn text(rig: &mut Rig<Form>) -> String {
    rig.change(|form, _, cx| form.input.read(cx).text().to_string())
}

fn selected(rig: &mut Rig<Form>) -> String {
    rig.change(|form, _, cx| form.input.read(cx).selected().to_string())
}

fn compose(rig: &mut Rig<Form>, text: &str) {
    rig.change(|form, window, cx| {
        form.input.update(cx, |input, cx| {
            input.replace_and_mark_text_in_range(None, text, None, window, cx);
        });
    });
    rig.run(16);
}

fn commit(rig: &mut Rig<Form>, text: &str) {
    rig.change(|form, window, cx| {
        form.input.update(cx, |input, cx| {
            input.replace_text_in_range(None, text, window, cx);
        });
    });
    rig.run(16);
}

#[test]
fn composing_replaces_only_the_marked_part() {
    let mut r = form(|i| i);
    r.write("ab");
    r.keys("left");
    r.change(|form, _, _| form.take());
    for step in ["d", "di", "di'zhi"] {
        compose(&mut r, step);
        assert_eq!(text(&mut r), format!("a{step}b"));
    }
    assert!(r.change(|form, _, _| form.take()).is_empty());
    r.keys("backspace left delete");
    assert_eq!(text(&mut r), "adi'zhib");
    assert!(r.change(|form, _, _| form.take()).is_empty());

    commit(&mut r, "地址");
    assert_eq!(text(&mut r), "a地址b");
    assert_eq!(r.change(|form, _, _| form.take()), [InputEvent::Change]);
    r.keys("backspace");
    assert_eq!(text(&mut r), "a地b");
}

#[test]
fn enter_while_composing_submits_nothing() {
    let mut r = form(|i| i);
    compose(&mut r, "di'zhi");
    r.keys("enter");
    let events = r.change(|form, _, _| form.take());
    assert!(!events.contains(&InputEvent::Submit), "{events:?}");
}

#[test]
fn cancelled_composition_leaves_no_trace() {
    let mut r = form(|i| i);
    commit(&mut r, "回家");
    compose(&mut r, "che");
    compose(&mut r, "");
    assert_eq!(text(&mut r), "回家");
    assert!(!r.change(|form, _, cx| form.input.read(cx).composing()));
}

#[test]
fn losing_focus_commits_what_was_being_spelled() {
    let mut r = form(|i| i.limit(4));
    r.write("a");
    compose(&mut r, "di'zhi");
    r.change(|form, _, _| form.take());
    r.change(|_, window, cx| window.blur(cx));
    r.run(32);
    assert_eq!(text(&mut r), "adi'");
    let events = r.change(|form, _, _| form.take());
    assert_eq!(events, [InputEvent::Change, InputEvent::Blur]);
}

#[test]
fn a_search_drops_what_was_being_spelled() {
    let mut r = form(|i| i.search());
    commit(&mut r, "地址");
    compose(&mut r, "wen'jian");
    r.change(|_, window, cx| window.blur(cx));
    r.run(32);
    assert_eq!(text(&mut r), "地址");
}

#[test]
fn a_late_result_after_leaving_the_window_is_not_typed_twice() {
    let mut r = form(|i| i);
    compose(&mut r, "di'zhi");
    r.cx.deactivate_window();
    r.run(32);
    commit(&mut r, "地址");
    assert_eq!(text(&mut r), "di'zhi");

    let mut r = form(|i| i);
    compose(&mut r, "di'zhi");
    r.cx.deactivate_window();
    commit(&mut r, "地址");
    r.run(32);
    assert_eq!(text(&mut r), "地址");
}

#[test]
fn candidates_follow_the_caret() {
    let mut r = form(|i| i);
    commit(&mut r, "😀订票");
    compose(&mut r, "ming'tian");
    let (from, to) = r.change(|form, window, cx| {
        form.input.update(cx, |input, cx| {
            let marked = input.marked_text_range(window, cx).unwrap();
            assert_eq!(marked, 4..13);
            let at = |i: usize, input: &mut TextInput, window: &mut Window, cx: &mut Context<_>| {
                let whole = Default::default();
                let found = input.bounds_for_range(i..i, whole, window, cx);
                f32::from(found.unwrap().left())
            };
            let from = at(marked.start, input, window, cx);
            (from, at(marked.end, input, window, cx))
        })
    });
    assert!(from > 50.0 && to > from + 40.0, "{from} {to}");
}

#[test]
fn keys_move_by_whole_characters_and_words() {
    let mut r = form(|i| i);
    commit(&mut r, "买 cat food 👩‍👩‍👧 猫粮");
    r.keys("left left left");
    r.keys("backspace");
    assert_eq!(text(&mut r), "买 cat food  猫粮");
    r.keys("ctrl-left");
    r.keys("shift-end");
    assert_eq!(selected(&mut r), "food  猫粮");
    r.keys("ctrl-backspace");
    assert_eq!(text(&mut r), "买 cat ");
    r.keys("ctrl-backspace");
    assert_eq!(text(&mut r), "买 ");
    r.keys("home ctrl-delete");
    assert_eq!(text(&mut r), "");
    r.keys("backspace delete left right");
    assert_eq!(text(&mut r), "");
}

#[test]
fn clipboard_round_trip() {
    let mut r = form(|i| i);
    commit(&mut r, "把周报发给小何");
    r.keys("ctrl-a ctrl-c end ctrl-v");
    assert_eq!(text(&mut r), "把周报发给小何把周报发给小何");
    r.keys("ctrl-a ctrl-x");
    assert_eq!(text(&mut r), "");
    let two = gpui::ClipboardItem::new_string("第一行\r\n第二行\n".into());
    r.change(|_, _, cx| cx.write_clipboard(gpui::ClipboardKind::Standard, two));
    r.keys("ctrl-v");
    assert_eq!(text(&mut r), "第一行  第二行");
}

#[test]
fn enter_submits_and_escape_cancels() {
    let mut r = form(|i| i);
    r.write("abc");
    r.change(|form, _, _| form.take());
    r.keys("enter");
    assert_eq!(r.change(|form, _, _| form.take()), [InputEvent::Submit]);
    assert_eq!(text(&mut r), "abc");
    r.keys("escape");
    r.run(32);
    let events = r.change(|form, _, _| form.take());
    assert_eq!(events, [InputEvent::Cancel, InputEvent::Blur]);
    r.write("d");
    assert_eq!(text(&mut r), "abc");
}

#[test]
fn digits_and_limit_filter_every_source() {
    let mut r = form(|i| i.digits(3));
    r.write("1a2");
    commit(&mut r, "x3四45");
    assert_eq!(text(&mut r), "123");
    r.keys("ctrl-a");
    r.write("9");
    assert_eq!(text(&mut r), "9");
}

#[test]
fn mouse_selects_by_drag_and_double_click() {
    let mut r = form(|i| i);
    commit(&mut r, "把周报发给 reader 小何");
    let form = r.bounds("form");
    let y = form.center().y;
    let at = |x: f32| point(form.left() + px(20.0 + x), y);
    r.hold(at(0.0));
    r.drag_to(at(27.0));
    r.drag_to(at(500.0));
    assert_eq!(selected(&mut r), "把周报发给 reader 小何");
    r.drag_to(at(27.0));
    r.release(at(27.0));
    assert_eq!(selected(&mut r), "把周");
    r.drag_to(at(100.0));
    assert_eq!(selected(&mut r), "把周");

    r.click_again(at(80.0), 2);
    assert_eq!(selected(&mut r), "reader");
    r.click_again(at(20.0), 2);
    assert_eq!(selected(&mut r), "把周报发给");
    r.click_again(at(20.0), 3);
    assert_eq!(selected(&mut r), "把周报发给 reader 小何");
}

#[test]
fn long_text_scrolls_to_the_caret() {
    let mut r = form(|i| i);
    let long = "整理照片备份到移动硬盘 顺便把去年的重复照片删掉";
    commit(&mut r, long);
    let right = f32::from(r.bounds("form").right()) - 20.0;
    let caret = |r: &mut Rig<Form>, i: usize| {
        r.run(16);
        r.change(|form, window, cx| {
            form.input.update(cx, |input, cx| {
                let found = input.bounds_for_range(i..i, Default::default(), window, cx);
                f32::from(found.unwrap().left())
            })
        })
    };
    let end = caret(&mut r, long.chars().count());
    assert!((right - 2.0..right).contains(&end), "{end} {right}");
    r.keys("home");
    assert_eq!(caret(&mut r, 0), 20.0);
}

struct Panel {
    on: bool,
    at: usize,
    size: i32,
    minutes: u32,
    seconds: f32,
    drags: Vec<f32>,
    changes: Vec<f32>,
    time: (u32, u32),
    open: bool,
    clicks: usize,
    rows: Vec<u64>,
    count: u32,
}

fn panel(draw: impl Fn(&mut Panel, &mut Context<Panel>) -> Div + 'static) -> Rig<Panel> {
    rig(
        |_, _| Panel {
            on: false,
            at: 0,
            size: 100,
            minutes: 5,
            seconds: 50.0,
            drags: Vec::new(),
            changes: Vec::new(),
            time: (7, 30),
            open: false,
            clicks: 0,
            rows: (1..=6).collect(),
            count: 9,
        },
        move |panel, _, cx| {
            div()
                .p(px(20.0))
                .flex()
                .flex_col()
                .items_start()
                .child(draw(panel, cx))
        },
    )
}

fn switch() -> Rig<Panel> {
    panel(|p, cx| {
        div().child(
            Switch::new("switch", s::settings_auto_launch(Lang::Zh), p.on).on_change(cx.listener(
                |p, on, _, cx| {
                    p.on = *on;
                    p.clicks += 1;
                    cx.notify();
                },
            )),
        )
    })
}

/// 圆钮最右的亮点
fn knob(r: &mut Rig<Panel>) -> f32 {
    let bounds = r.bounds("switch");
    let image = r.shot().unwrap();
    let y = f32::from(bounds.center().y) as u32;
    let (left, right) = (
        f32::from(bounds.left()) as u32,
        f32::from(bounds.right()) as u32,
    );
    let track = *image.get_pixel(right - 2, y);
    let first = *image.get_pixel(left + 1, y);
    let is_knob = |x: &u32| {
        let pixel = image.get_pixel(*x, y);
        *pixel != track && *pixel != first
    };
    (left..right)
        .rev()
        .find(is_knob)
        .map_or(0.0, |x| (x - left) as f32)
}

#[test]
fn switch_toggled_repeatedly_never_jumps() {
    let mut r = switch();
    let at = r.center("switch");
    r.point_to(at);
    r.settle();
    let mut last = knob(&mut r);
    for frame in 0..60 {
        if frame % 5 == 0 && frame < 35 {
            r.click(at);
        }
        r.run(16);
        let now = knob(&mut r);
        assert!((now - last).abs() < 7.0, "{frame} 帧从 {last} 跳到 {now}");
        last = now;
    }
    assert_eq!(r.change(|p, _, _| (p.on, p.clicks)), (true, 7));
    assert!(last > 32.0);
    r.settle();
    assert!(!r.wants_frame());
}

#[test]
fn keyboard_reaches_and_presses() {
    let mut r = switch();
    r.keys("tab space");
    assert!(r.change(|p, _, _| p.on));
    r.keys("enter");
    assert!(!r.change(|p, _, _| p.on));
}

#[test]
fn press_shows_at_once_and_releasing_outside_does_nothing() {
    let mut r = panel(|p, _| {
        let clicks = p.clicks;
        div().child(Button::new("button", format!("{clicks}")).on_click(|_, _, _| panic!("点到了")))
    });
    let at = r.center("button");
    r.point_to(at);
    r.settle();
    let rest = r.shot().unwrap();
    r.hold(at);
    r.run(32);
    assert!(r.shot().unwrap() != rest);
    let away = point(px(300.0), px(200.0));
    r.drag_to(away);
    r.release(away);
    r.settle();
    assert!(!r.wants_frame());
}

#[test]
fn highlight_follows_content_under_a_still_mouse() {
    let mut r = panel(|p, _| {
        div()
            .mt(px(if p.open { 60.0 } else { 0.0 }))
            .child(Button::new("button", "x").on_click(|_, _, _| {}))
    });
    let away = point(px(300.0), px(200.0));
    r.point_to(away);
    r.change(|p, _, _| p.open = true);
    r.settle();
    let clean = r.shot().unwrap();
    let spot = r.center("button");
    r.change(|p, _, _| p.open = false);
    r.settle();
    r.point_to(spot);
    r.settle();
    r.change(|p, _, _| p.open = true);
    r.settle();
    assert!(r.shot().unwrap() != clean);
    r.point_to(away);
    r.settle();
    assert!(r.shot().unwrap() == clean);
}

#[test]
fn slider_follows_the_drag_outside() {
    let mut r = panel(|p, cx| {
        div().w(px(200.0)).flex().child(
            Slider::new("slider", p.seconds, 0.0..=100.0)
                .step(5.0)
                .on_drag(cx.listener(|p, at, _, _| p.drags.push(*at)))
                .on_change(cx.listener(|p, at, _, cx| {
                    p.seconds = *at;
                    p.changes.push(*at);
                    cx.notify();
                })),
        )
    });
    let bounds = r.bounds("slider");
    let at = |x: f32, y: f32| point(bounds.left() + px(x), bounds.top() + px(y));
    r.hold(at(20.0, 12.0));
    r.drag_to(at(100.0, 80.0));
    r.change(|p, _, _| p.seconds = 60.0);
    r.run(32);
    r.drag_to(at(900.0, -10.0));
    assert!(r.change(|p, _, _| p.changes.is_empty()));
    r.release(at(150.0, 12.0));
    r.drag_to(at(10.0, 12.0));
    let (drags, changes) = r.change(|p, _, _| (p.drags.clone(), p.changes.clone()));
    assert_eq!(drags, [10.0, 50.0, 100.0]);
    assert_eq!(changes, [75.0]);
    r.keys("right right left home");
    let changes = r.change(|p, _, _| p.changes.clone());
    assert_eq!(changes, [75.0, 80.0, 85.0, 80.0, 0.0]);
}

#[test]
fn ruler_picks_stops_and_steps_by_one() {
    let mut r = panel(|p, cx| {
        div()
            .w(px(192.0))
            .child(Ruler::new("ruler", p.minutes, 720).on_change(cx.listener(
                |p, minutes, _, cx| {
                    p.minutes = *minutes;
                    cx.notify();
                },
            )))
    });
    let bounds = r.bounds("ruler");
    let stop = |i: f32| point(bounds.left() + px(8.0 * i + 4.0), bounds.center().y);
    r.hold(stop(9.0));
    assert_eq!(r.change(|p, _, _| p.minutes), 10);
    r.drag_to(stop(13.0));
    assert_eq!(r.change(|p, _, _| p.minutes), 30);
    r.drag_to(stop(60.0));
    r.release(stop(60.0));
    assert_eq!(r.change(|p, _, _| p.minutes), 120);
    r.keys("up up");
    assert_eq!(r.change(|p, _, _| p.minutes), 122);
    r.wheel(stop(3.0), 3.0);
    assert_eq!(r.change(|p, _, _| p.minutes), 121);
}

#[test]
fn stepper_types_steps_and_clamps() {
    let mut r = panel(|p, cx| {
        div().child(
            Stepper::new("size", p.size, 50..=150)
                .step(5)
                .unit("%")
                .on_change(cx.listener(|p, size, _, cx| {
                    p.size = *size;
                    cx.notify();
                })),
        )
    });
    let size = |r: &mut Rig<Panel>| r.change(|p, _, _| p.size);
    let plus = r.center("size-plus");
    r.click(plus);
    assert_eq!(size(&mut r), 105);
    let value = plus - point(px(42.0), px(0.0));
    r.click_again(value, 2);
    r.write("990");
    assert_eq!(size(&mut r), 105);
    r.keys("enter");
    r.run(32);
    assert_eq!(size(&mut r), 150);
    r.click(plus);
    assert_eq!(size(&mut r), 150);
    r.click_again(value, 2);
    r.write("60");
    r.keys("escape");
    r.run(32);
    assert_eq!(size(&mut r), 150);
    r.click(value);
    r.keys("down down");
    assert_eq!(size(&mut r), 140);
}

fn sizer() -> Rig<Panel> {
    let mut r = panel(|p, cx| {
        div().child(
            Stepper::new("size", p.size, 50..=150)
                .step(5)
                .on_change(cx.listener(|p, size, _, cx| {
                    p.size = *size;
                    cx.notify();
                })),
        )
    });
    let value = r.center("size-plus") - point(px(42.0), px(0.0));
    r.click(value);
    r
}

#[test]
fn emptying_the_number_puts_the_old_one_back() {
    let mut r = sizer();
    r.keys("ctrl-a backspace");
    r.run(32);
    r.keys("enter");
    r.run(32);
    assert_eq!(r.change(|p, _, _| p.size), 100);
}

#[test]
fn stepper_steps_from_a_half_typed_number() {
    let mut r = sizer();
    for (typed, key, want) in [
        ("60", "up", 65),
        ("60", "up up", 70),
        ("999", "down", 145),
        ("", "up", 150),
    ] {
        r.keys("ctrl-a backspace");
        r.write(typed);
        r.keys(key);
        assert_eq!(r.change(|p, _, _| p.size), want, "{typed} {key}");
    }
}

#[test]
fn time_jumps_to_minutes_when_hours_are_done() {
    let mut r = panel(|p, cx| {
        let done = cx.listener(|p, _, _, _| p.clicks += 1);
        div().child(
            TimeInput::new("time", p.time.0, p.time.1)
                .on_change(cx.listener(|p, time, _, cx| {
                    p.time = *time;
                    cx.notify();
                }))
                .on_enter(done),
        )
    });
    let hour = r.center("hour");
    r.click(hour);
    for (keys, time) in [
        ("1 8 0 5", (18, 5)),
        ("shift-tab 9 4 2", (9, 42)),
        ("left up", (10, 42)),
        ("right 9", (10, 9)),
        ("down down", (10, 7)),
    ] {
        r.keys(keys);
        assert_eq!(r.change(|p, _, _| p.time), time, "{keys}");
    }
    r.wheel(hour, 3.0);
    assert_eq!(r.change(|p, _, _| p.time), (9, 7));
    r.keys("enter");
    assert_eq!(r.change(|p, _, _| p.clicks), 1);
}

#[test]
fn open_select_rests_at_any_scale() {
    for (scale, height, count) in [(1.5, 190.0, 12), (1.3, 300.0, 5), (1.1, 190.0, 12)] {
        let mut r = Rig::new(
            DARK,
            scale,
            (400.0, height),
            |_, _| (),
            move |_, _, _| {
                let labels: Vec<_> = (0..count).map(|i| format!("第 {i} 项")).collect();
                let select = Select::new("select", labels, 0).on_change(|_, _, _| {});
                div().p(px(20.0)).child(select)
            },
        )
        .unwrap();
        let button = r.center("select");
        r.click(button);
        for key in ["end", "up up up up up up up", "home"] {
            r.keys(key);
            r.settle();
            assert!(!r.wants_frame(), "{scale} {key}");
        }
    }
}

#[test]
fn select_by_mouse_and_keys() {
    let mut r = panel(|p, cx| {
        let labels: Vec<_> = (0..12).map(|i| format!("第 {i} 项")).collect();
        div().child(
            Select::new("select", labels, p.at).on_change(cx.listener(|p, at, _, cx| {
                p.at = *at;
                cx.notify();
            })),
        )
    });
    let at = |r: &mut Rig<Panel>| r.change(|p, _, _| p.at);
    let button = r.center("select");
    r.click(button);
    r.settle();
    assert!(r.find("select-2").is_some());
    r.click(button);
    r.settle();
    assert!(r.find("select-2").is_none());

    r.keys("down");
    r.settle();
    r.keys("down down enter");
    r.settle();
    assert_eq!(at(&mut r), 2);
    assert!(r.find("select-2").is_none());

    r.keys("enter");
    r.settle();
    r.keys("end");
    r.settle();
    let (last, menu) = (r.bounds("select-11"), r.bounds("select-items"));
    assert!(last.bottom() <= menu.bottom() && last.top() >= menu.top());
    r.keys("escape");
    r.settle();
    assert_eq!(at(&mut r), 2);

    r.click(button);
    r.settle();
    let first = r.center("select-1");
    r.click(first);
    r.settle();
    assert_eq!(at(&mut r), 1);
    r.click(button);
    r.settle();
    r.click(point(px(350.0), px(280.0)));
    r.settle();
    assert!(r.find("select-2").is_none());
    assert!(!r.wants_frame());
}

#[test]
fn arrows_move_the_segment() {
    let mut r = panel(|p, cx| {
        div().child(
            Segmented::new("seg", ["关闭", "只读", "读写"], p.at).on_change(cx.listener(
                |p, at, _, cx| {
                    p.at = *at;
                    cx.notify();
                },
            )),
        )
    });
    let second = r.center("seg-1");
    r.click(second);
    assert_eq!(r.change(|p, _, _| p.at), 1);
    r.keys("right right left left left");
    assert_eq!(r.change(|p, _, _| p.at), 0);
}

fn list(columns: usize) -> Rig<Panel> {
    panel(move |p, cx| {
        let me = cx.entity();
        div().w(px(300.0)).child(
            List::new(
                "list",
                p.rows.clone(),
                |id| *id,
                move |id, _, cx| {
                    let (id, me) = (*id, me.clone());
                    row(("row", id), cx)
                        .child(format!("{id}"))
                        .on_click(move |_, _, cx| {
                            me.update(cx, |p, cx| {
                                p.rows.retain(|row| *row != id);
                                p.clicks += 1;
                                cx.notify();
                            });
                        })
                },
            )
            .columns(columns),
        )
    })
}

const ROWS: [&str; 9] = [
    "row-1", "row-2", "row-3", "row-4", "row-5", "row-6", "row-7", "row-8", "row-9",
];

fn tops(r: &mut Rig<Panel>) -> Vec<Option<(Pixels, Pixels)>> {
    ROWS.iter()
        .map(|name| r.find(name).map(|b| (b.left(), b.top())))
        .collect()
}

#[test]
fn rows_added_and_removed_together_glide() {
    for columns in [1, 2] {
        let mut r = list(columns);
        let mut last = tops(&mut r);
        for frame in 0..70 {
            match frame {
                0 => r.change(|p, _, _| p.rows = vec![2, 7, 4, 5, 6]),
                6 => r.change(|p, _, _| p.rows = vec![8, 2, 6, 5, 9]),
                10 => r.change(|p, _, _| p.rows = vec![1, 2, 7, 4, 5, 6]),
                _ => {}
            }
            r.run(16);
            let now = tops(&mut r);
            for (name, (a, b)) in ROWS.iter().zip(last.iter().zip(&now)) {
                if let (Some(a), Some(b)) = (a, b) {
                    let y = f32::from((a.1 - b.1).abs());
                    assert!(
                        a.0 != b.0 || y < 24.0,
                        "{columns} 列 {name} {frame} 帧跳 {y}"
                    );
                }
            }
            last = now;
        }
        let shown: Vec<_> = last.iter().map(Option::is_some).collect();
        let expect = [true, true, false, true, true, true, true, false, false];
        assert_eq!(shown, expect);
        let mut spots: Vec<_> = last.into_iter().flatten().collect();
        spots.dedup();
        assert_eq!(spots.len(), 6);
        assert!(!r.wants_frame());
    }
}

#[test]
fn rows_fill_across_then_down_after_any_change() {
    let mut r = list(2);
    for rows in [
        vec![7, 1, 2, 3, 4, 5, 6],
        vec![7, 1, 3, 4, 5, 6],
        vec![6, 7, 1, 3, 4, 5],
    ] {
        r.change(|p, _, _| p.rows = rows.clone());
        r.settle();
        for (i, id) in rows.iter().enumerate() {
            let at = r.bounds(ROWS[*id as usize - 1]);
            assert_eq!(at.left() > px(100.0), i % 2 == 1, "{rows:?} {id}");
            assert_eq!(at.top(), px(20.0 + 36.0 * (i / 2) as f32), "{rows:?} {id}");
        }
    }
}

#[test]
fn a_row_changing_columns_never_crosses_the_gap() {
    let mut r = list(2);
    let right = r.bounds("row-2").left();
    r.change(|p, _, _| p.rows = vec![7, 1, 2, 3, 4, 5, 6]);
    for _ in 0..40 {
        r.run(16);
        let left = r.bounds("row-1").left();
        assert!(left == right || left < px(16.0), "{left:?}");
    }
}

#[test]
fn row_in_front_covers_the_ones_it_passes() {
    let mut r = panel(|p, _| {
        div().w(px(200.0)).child(
            List::new(
                "list",
                p.rows.clone(),
                |id| *id,
                |id, _, _| {
                    let color = if *id == 1 { 0xff0000 } else { 0x00ff00 };
                    div().size_full().bg(gpui::rgb(color))
                },
            )
            .front(Some(1_u64)),
        )
    });
    r.change(|p, _, _| p.rows = vec![2, 1, 3, 4, 5, 6]);
    r.run(64);
    let shot = r.shot().unwrap();
    let red = (0..shot.height()).filter(|y| shot.get_pixel(60, *y).0[0] > 200);
    assert_eq!(red.count(), 36);
}

#[test]
fn leaving_row_takes_no_more_clicks() {
    let mut r = list(1);
    let last = r.center("row-6");
    r.click(last);
    r.run(32);
    assert!(r.find("row-6").is_some());
    r.click(last);
    r.settle();
    assert_eq!(r.change(|p, _, _| (p.clicks, p.rows.len())), (1, 5));
}

#[test]
fn arriving_row_takes_no_clicks_until_shown() {
    let mut r = list(2);
    let spot = r.center("row-2");
    r.change(|p, _, _| p.rows = vec![1, 7, 3, 4, 5, 6]);
    r.run(16);
    r.click(spot);
    assert_eq!(r.change(|p, _, _| p.clicks), 0);
    r.settle();
    r.click(spot);
    assert_eq!(r.change(|p, _, _| p.clicks), 1);
}

#[test]
fn undo_during_leave_brings_the_same_row_back() {
    let mut r = list(1);
    r.change(|p, _, _| p.rows = vec![1, 2, 4, 5, 6]);
    r.run(48);
    let mid = r.bounds("row-3");
    r.change(|p, _, _| p.rows = vec![1, 2, 3, 4, 5, 6]);
    r.run(16);
    assert!((r.bounds("row-3").top() - mid.top()).abs() < px(1.0));
    r.settle();
    assert_eq!(r.bounds("row-4").top() - r.bounds("row-3").top(), px(36.0));
}

fn scroller() -> Rig<Panel> {
    panel(|_, cx| {
        div().w(px(200.0)).child(
            Scroll::new("scroll")
                .bar()
                .h(px(100.0))
                .children((1..=9u64).map(|id| {
                    row(("row", id), cx)
                        .child(format!("{id}"))
                        .on_click(|_, _, _| {})
                })),
        )
    })
}

#[test]
fn wheel_glides_and_stops_at_the_ends() {
    let mut r = scroller();
    let at = r.center("scroll");
    let top = |r: &mut Rig<Panel>| f32::from(r.bounds("row-1").top()) - 20.0;
    r.wheel(at, 3.0);
    r.run(32);
    let part = top(&mut r);
    assert!(part < 0.0 && part > -72.0, "{part}");
    r.settle();
    assert_eq!(top(&mut r), -72.0);
    for _ in 0..9 {
        r.wheel(at, 3.0);
    }
    r.settle();
    assert_eq!(top(&mut r), -224.0);
    r.wheel(at, -30.0);
    r.settle();
    assert_eq!(top(&mut r), 0.0);
    assert!(!r.wants_frame());
}

#[test]
fn thumb_drags_the_content() {
    let mut r = scroller();
    let at = r.center("scroll");
    r.point_to(at);
    r.settle();
    let thumb = r.center("thumb");
    r.hold(thumb);
    r.drag_to(thumb + point(px(40.0), px(20.0)));
    r.run(32);
    let moved = f32::from(r.center("thumb").y - thumb.y);
    assert!((moved - 20.0).abs() < 0.5, "{moved}");
    let end = thumb + point(px(0.0), px(500.0));
    r.drag_to(end);
    r.release(end);
    r.settle();
    assert_eq!(f32::from(r.bounds("row-9").bottom()), 120.0);
}

#[test]
fn tab_brings_the_focused_row_into_view() {
    let mut r = scroller();
    for _ in 0..8 {
        r.keys("tab");
        r.settle();
    }
    let (row, view) = (r.bounds("row-8"), r.bounds("scroll"));
    assert!(
        row.bottom() <= view.bottom() && row.top() >= view.top(),
        "{row:?}"
    );
}

fn feed(columns: usize, count: u64) -> Rig<Panel> {
    let mut r = panel(move |p, _| {
        let list = List::new(
            "list",
            p.rows.clone(),
            |id| *id,
            |id, _, cx| {
                row(("row", *id), cx)
                    .child(format!("{id}"))
                    .on_click(|_, _, _| {})
            },
        );
        div().w(px(200.0)).child(
            Scroll::new("scroll")
                .h(px(100.0))
                .child(list.columns(columns)),
        )
    });
    r.change(|p, _, _| p.rows = (0..count).collect());
    r.settle();
    r
}

fn name(id: u64) -> &'static str {
    format!("row-{id}").leak()
}

/// 视口里从上到下没有空缺
fn covered(r: &mut Rig<Panel>, columns: usize) -> bool {
    let view = r.bounds("scroll");
    let ids = r.change(|p, _, _| p.rows.clone());
    let mut spots: Vec<_> = ids.iter().filter_map(|id| r.find(name(*id))).collect();
    spots.sort_by_key(|spot| f32::from(spot.top()) as i32);
    let lefts = [view.left(), view.center().x];
    lefts[..columns].iter().all(|left| {
        let mut at = view.top();
        for spot in spots.iter().filter(|spot| spot.left() >= *left - px(1.0)) {
            if spot.top() <= at + px(1.0) && spot.left() < *left + px(9.0) {
                at = at.max(spot.bottom());
            }
        }
        at >= view.bottom()
    })
}

#[test]
fn only_rows_near_the_view_are_built() {
    for columns in [1, 2] {
        let mut r = feed(columns, 100);
        let built = |r: &mut Rig<Panel>| (0..100).filter(|id| r.find(name(*id)).is_some()).count();
        assert!(
            (3..=5 * columns).contains(&built(&mut r)),
            "{}",
            built(&mut r)
        );
        let at = r.center("scroll");
        for _ in 0..60 {
            r.wheel(at, 9.0);
        }
        r.settle();
        assert_eq!(r.bounds(name(99)).bottom(), r.bounds("scroll").bottom());
        assert!(built(&mut r) <= 5 * columns);
        assert!(!r.wants_frame());
    }
}

#[test]
fn fast_wheel_never_shows_a_gap() {
    for columns in [1, 2] {
        let mut r = feed(columns, 100);
        let at = r.center("scroll");
        for frame in 0..60 {
            let lines = if frame / 15 % 2 == 0 { 30.0 } else { -45.0 };
            r.wheel(at, lines);
            assert!(covered(&mut r, columns), "{columns} 列 {frame} 事件后");
            r.run(16);
            assert!(covered(&mut r, columns), "{columns} 列 {frame} 帧后");
        }
        r.settle();
        assert!(!r.wants_frame());
    }
}

#[test]
fn rows_leaving_during_a_scroll_never_strand_the_view() {
    for columns in [1, 2] {
        let mut r = feed(columns, 60);
        let at = r.center("scroll");
        for round in 0..56 {
            r.wheel(at, if round % 7 == 6 { -4.0 } else { 6.0 });
            r.change(|p, _, _| p.rows.pop());
            r.run(48);
            let (first, view) = (r.change(|p, _, _| p.rows.clone()), r.bounds("scroll"));
            let some = first.iter().any(|id| {
                let spot = r.find(name(*id));
                spot.is_some_and(|b| b.intersects(&view))
            });
            assert!(some, "{columns} 列第 {round} 轮空了");
        }
        r.settle();
        assert_eq!(
            r.bounds(name(0)).top(),
            px(if columns == 1 { -24.0 } else { 20.0 })
        );
        assert!(!r.wants_frame());
    }
}

#[test]
fn a_shorter_body_pulls_the_view_back_at_once() {
    for instant in [true, false] {
        let mut r = feed(1, 60);
        let at = r.center("scroll");
        r.wheel(at, 900.0);
        r.settle();
        if instant {
            r.wheel(at, 1.0);
        }
        r.change(|p, _, _| p.rows = vec![0, 1, 2, 3]);
        r.settle();
        assert_eq!(r.bounds(name(3)).bottom(), r.bounds("scroll").bottom());
        assert!(!r.wants_frame());
        r.wheel(at, -1.0);
        r.settle();
        assert_eq!(r.bounds(name(0)).top(), px(0.0));
    }
}

#[test]
fn body_changing_in_one_step_leaves_nothing_stale() {
    let tall = |count: i32| {
        let mut r = panel(|p, _| {
            div().w(px(200.0)).child(
                Scroll::new("scroll").h(px(100.0)).children(
                    (0..p.size).map(|i| div().flex_none().h(px(36.0)).child(format!("{i}"))),
                ),
            )
        });
        r.change(|p, _, _| p.size = count);
        r.settle();
        r
    };
    for (from, to) in [(30, 4), (2, 30), (30, 2)] {
        let mut r = tall(from);
        r.change(|p, _, _| p.size = to);
        r.settle();
        assert!(
            r.shot().unwrap() == tall(to).shot().unwrap(),
            "{from} 到 {to}"
        );
        assert!(!r.wants_frame());
    }
    let mut r = tall(30);
    let at = r.center("scroll");
    r.wheel(at, 90.0);
    r.settle();
    r.change(|p, _, _| p.size = 4);
    r.settle();
    r.away();
    r.settle();
    let mut fresh = tall(4);
    fresh.wheel(at, 90.0);
    fresh.settle();
    fresh.away();
    fresh.settle();
    assert!(r.shot().unwrap() == fresh.shot().unwrap());
}

#[test]
fn wheel_leaves_a_focused_row_behind() {
    let mut r = feed(1, 60);
    r.keys("tab");
    r.settle();
    let at = r.center("scroll");
    for lines in [1.0, 8.0] {
        r.wheel(at, lines);
        r.settle();
        assert!(!r.wants_frame());
    }
    assert!(r.find(name(0)).is_none());
    assert_eq!(r.bounds(name(6)).top(), px(20.0));
}

#[test]
fn tab_walks_past_the_last_visible_row() {
    for columns in [1, 2] {
        let mut r = feed(columns, 40);
        for step in 0..16 {
            r.keys("tab");
            r.settle();
            let (row, view) = (r.bounds(name(step)), r.bounds("scroll"));
            assert!(row.top() >= view.top() && row.bottom() <= view.bottom());
        }
        for step in (0..15).rev() {
            r.keys("shift-tab");
            r.settle();
            let (row, view) = (r.bounds(name(step)), r.bounds("scroll"));
            assert!(row.top() >= view.top() && row.bottom() <= view.bottom());
        }
    }
}

#[test]
fn focus_taller_than_the_view_settles() {
    let mut r = panel(|_, cx| {
        div().w(px(200.0)).child(
            Scroll::new("scroll")
                .h(px(100.0))
                .child(row("tall", cx).h(px(300.0)).on_click(|_, _, _| {})),
        )
    });
    r.keys("tab");
    r.settle();
    assert!(!r.wants_frame());
}

#[test]
fn fold_reverses_midway() {
    let mut r = panel(|p, _| {
        div()
            .w(px(200.0))
            .child(Fold::new("fold", p.open).child(div().h(px(80.0)).child("x")))
            .child(div().h(px(10.0)).debug_selector(|| "below".into()))
    });
    let top = |r: &mut Rig<Panel>| f32::from(r.bounds("below").top()) - 20.0;
    assert_eq!(top(&mut r), 0.0);
    let mut last = 0.0f32;
    let mut peak = 0.0f32;
    for frame in 0..60 {
        if frame == 0 || frame == 14 {
            r.change(|p, _, _| p.open = true);
        } else if frame == 7 {
            r.change(|p, _, _| p.open = false);
        }
        r.run(16);
        let now = top(&mut r);
        assert!((now - last).abs() < 14.0, "{frame} 帧从 {last} 跳到 {now}");
        peak = peak.max(now);
        last = now;
    }
    assert_eq!((last, peak), (80.0, 80.0));
    r.change(|p, _, _| p.open = false);
    r.settle();
    assert_eq!(top(&mut r), 0.0);
    assert!(!r.wants_frame());
}

#[test]
fn rolling_digits_settle() {
    let mut r = panel(|p, _| div().child(Roll::new("roll", p.count.to_string())));
    for count in [10, 11, 99, 100, 7] {
        r.change(|p, _, _| p.count = count);
        r.run(48);
    }
    r.settle();
    let settled = r.shot().unwrap();
    assert!(!r.wants_frame());
    let mut fresh = panel(|_, _| div().child(Roll::new("roll", "7")));
    assert!(settled == fresh.shot().unwrap());
}

#[test]
fn ticking_digits_keep_their_places() {
    let mut r = panel(|p, _| {
        div().child(
            div()
                .debug_selector(|| "digits".into())
                .child(Roll::new("roll", format!("{}:00", p.count))),
        )
    });
    r.change(|p, _, _| p.count = 11);
    r.settle();
    let narrow = r.bounds("digits").size;
    r.change(|p, _, _| p.count = 48);
    r.settle();
    assert_eq!(r.bounds("digits").size, narrow);
}

#[test]
fn long_text_reads_out_then_returns() {
    let mut r = panel(|_, _| {
        div()
            .w(px(100.0))
            .debug_selector(|| "box".into())
            .child(LongText::new("long", "整理照片备份到移动硬盘"))
    });
    let rest = r.shot().unwrap();
    let at = r.center("box");
    r.point_to(at);
    r.run(300);
    assert!(r.shot().unwrap() == rest);
    r.run(2000);
    let end = r.shot().unwrap();
    assert!(end != rest);
    assert!(!r.wants_frame());
    r.away();
    r.settle();
    assert!(r.shot().unwrap() == rest);
    assert!(!r.wants_frame());
}

#[test]
fn long_text_starts_over_when_the_words_change() {
    let words = |open: bool| {
        let mut r = panel(|p, _| {
            let text = if p.open {
                "把旧版本存档迁移到新的格式"
            } else {
                "整理照片备份到移动硬盘"
            };
            div()
                .w(px(100.0))
                .debug_selector(|| "box".into())
                .child(LongText::new("long", text))
        });
        r.change(|p, _, _| p.open = open);
        r.settle();
        r
    };
    let mut fresh = words(true);
    let rest = fresh.shot().unwrap();
    let at = fresh.center("box");
    fresh.point_to(at);
    fresh.run(3000);
    let end = fresh.shot().unwrap();

    let mut r = words(false);
    r.point_to(at);
    r.run(3000);
    r.change(|p, _, _| p.open = true);
    r.run(300);
    assert!(r.shot().unwrap() == rest);
    r.run(3000);
    assert!(r.shot().unwrap() == end);
    assert!(!r.wants_frame());
}

#[test]
fn long_text_keeps_its_tail_on_one_line() {
    let draw = |tail: &'static str| {
        let mut r = panel(move |_, _| {
            let text = LongText::new("long", "末班车窗").tail(tail, gpui::white());
            div().w(px(300.0)).child(text)
        });
        r.shot().unwrap()
    };
    assert!(draw("南湖\n站台") == draw("南湖 站台"));
}

#[test]
fn blurred_input_asks_for_no_frames() {
    let mut r = form(|i| i);
    r.write("abc");
    r.change(|form, window, cx| {
        let focus = form.input.focus_handle(cx);
        assert!(focus.is_focused(window));
        window.blur(cx);
    });
    r.settle();
    assert!(!r.wants_frame());
}

#[test]
fn hint_leaves_room_above_and_below() {
    let draw = |low: bool| {
        move |(): &mut (), _: &mut Window, _: &mut Context<()>| {
            div()
                .size_full()
                .flex()
                .when(low, |el| el.items_end())
                .child(
                    div()
                        .id("spot")
                        .debug_selector(|| "spot".into())
                        .size(px(40.0))
                        .tooltip(hint("说明")),
                )
        }
    };
    for low in [false, true] {
        let mut r = rig(|_, _| (), draw(low));
        let at = r.center("spot");
        r.point_to(at);
        r.run(1200);
        let card = r.bounds("hint");
        let gap = if low {
            at.y - card.bottom()
        } else {
            card.top() - at.y
        };
        assert!(gap >= px(14.0) && gap < px(17.0), "{low} {gap:?}");
    }
}

#[test]
fn both_ends_of_a_list_fade_over_twenty() {
    let mut r = rig(
        |_, _| (),
        |(), _, _| {
            div().size_full().child(
                Scroll::new("scroll")
                    .size_full()
                    .child(div().flex_none().h(px(900.0)).bg(gpui::white())),
            )
        },
    );
    let at = point(px(200.0), px(150.0));
    r.wheel(at, 10.0);
    r.settle();
    let shot = r.shot().unwrap();
    let dim = |y: &u32| shot.get_pixel(200, *y).0[0] < 254;
    assert_eq!((0..150).filter(dim).count(), 20);
    assert_eq!((150..300).filter(dim).count(), 20);
}

#[test]
fn long_text_jumps_when_motion_is_reduced() {
    set_reduced(true);
    let mut r = rig(
        |_, _| (),
        |(), _, _| {
            div()
                .w(px(60.0))
                .debug_selector(|| "box".into())
                .child(LongText::new("long", "整理照片备份到移动硬盘"))
        },
    );
    let at = r.center("box");
    r.point_to(at);
    r.run(450);
    assert!(!r.wants_frame());
}
