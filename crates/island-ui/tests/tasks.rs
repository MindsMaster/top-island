use gpui::{point, px};
use island_state::tasks::{Task, Tasks};
use island_state::{Command, Mode, Page};
use island_ui::headless::Stage;
use island_ui::{set_reduced, Lang, Look};
use serde_json::{json, Value};

const DARK: Look = Look {
    lang: Lang::Zh,
    light: false,
};

fn stage(tasks: Value) -> Stage {
    let mut s = Stage::new(DARK, 1.0).unwrap();
    put(&mut s, tasks);
    s.settle();
    s
}

fn opened(tasks: Value) -> Stage {
    let mut s = stage(tasks);
    s.open(Page::Tasks);
    s.sent();
    s
}

fn put(s: &mut Stage, tasks: Value) {
    let list = Tasks::load(Some(&tasks), None).list;
    s.data(|store, cx| store.act(cx, |model, _, out| model.tasks.replace(list, out)));
}

fn tap(s: &mut Stage, name: &'static str) {
    let at = s.center(name);
    s.click(at);
}

fn tasks(s: &mut Stage) -> Vec<Task> {
    s.data(|store, _| store.model.tasks.list.clone())
}

fn texts(s: &mut Stage) -> Vec<String> {
    tasks(s).into_iter().map(|t| t.text).collect()
}

fn saved(s: &mut Stage) -> Vec<Value> {
    s.sent()
        .into_iter()
        .filter_map(|command| match command {
            Command::Store("tasks", list) => Some(list),
            _ => None,
        })
        .collect()
}

fn three() -> Value {
    json!([
        { "id": "a", "text": "甲" },
        { "id": "b", "text": "乙" },
        { "id": "c", "text": "丙", "done": true },
    ])
}

fn many(n: usize) -> Value {
    let list = (0..n).map(|i| json!({ "id": format!("m{i}"), "text": format!("第 {i} 条") }));
    list.collect()
}

fn due(id: &str, minute: u32) -> Value {
    json!({ "id": id, "text": id, "due_time": format!("2026-12-23T21:{minute:02}:00") })
}

#[test]
fn enter_adds_and_keeps_typing() {
    let mut s = opened(three());
    tap(&mut s, "tasks-new");
    s.write("  丁 ");
    assert!(saved(&mut s).is_empty());
    s.keys("enter");
    s.write("戊");
    s.keys("enter");
    s.keys("enter");
    assert_eq!(texts(&mut s), ["甲", "乙", "丙", "丁", "戊"]);
    assert_eq!(saved(&mut s).len(), 2);
}

#[test]
fn unsent_text_survives_closing() {
    let mut s = opened(three());
    tap(&mut s, "tasks-new");
    s.write("写一半");
    s.keys("escape");
    s.settle();
    assert_eq!(s.island(|i| i.mode()), Mode::Still);
    s.open(Page::Tasks);
    tap(&mut s, "tasks-new");
    s.keys("end enter");
    assert_eq!(texts(&mut s).last().unwrap(), "写一半");
}

#[test]
fn whole_row_ticks_after_a_beat() {
    let mut s = opened(three());
    for name in ["task-a", "tick-b"] {
        tap(&mut s, name);
        s.run(96);
        tap(&mut s, name);
        assert!(saved(&mut s).is_empty(), "{name}");
        s.run(96);
        assert_eq!(saved(&mut s).len(), 1, "{name}");
        s.settle();
        assert!(s.find(name).is_none(), "{name}");
    }
    assert!(tasks(&mut s).iter().all(|t| t.done));
}

#[test]
fn tick_lands_even_if_the_panel_closes() {
    let mut s = opened(three());
    tap(&mut s, "task-a");
    s.keys("escape");
    s.settle();
    assert!(tasks(&mut s)[0].done);
}

#[test]
fn tick_does_not_undo_what_an_agent_did_meanwhile() {
    let mut s = opened(three());
    tap(&mut s, "task-a");
    s.run(32);
    s.data(|store, cx| store.act(cx, |model, _, out| model.tasks.mark("a", true, out)));
    s.settle();
    assert!(tasks(&mut s)[0].done);
}

#[test]
fn tick_stays_on_when_an_agent_ticks_too() {
    set_reduced(true);
    let mut s = opened(three());
    tap(&mut s, "task-a");
    s.data(|store, cx| store.act(cx, |model, _, out| model.tasks.mark("a", true, out)));
    tap(&mut s, "tasks-view-1");
    s.run(128);
    let early = s.shot().unwrap();
    s.settle();
    let late = s.shot().unwrap();
    set_reduced(false);
    assert!(early == late);
}

#[test]
fn delete_shows_on_hover_only() {
    let mut s = opened(three());
    assert!(s.find("remove-a").is_none());
    let at = s.center("task-a");
    s.point_to(at);
    s.settle();
    let (row, button) = (s.bounds("task-a"), s.bounds("remove-a"));
    assert_eq!(row.right() - button.right(), px(4.0));
    s.click(button.center());
    assert_eq!(texts(&mut s), ["乙", "丙"]);
    assert_eq!(saved(&mut s).len(), 1);
    s.away();
    s.settle();
    s.keys("escape");
    assert_eq!(s.island(|i| i.mode()), Mode::Still);
}

#[test]
fn finished_page_restores_and_hides_the_input() {
    let mut s = opened(three());
    let input = s.center("tasks-new");
    tap(&mut s, "tasks-view-1");
    s.settle();
    assert!(s.find("tasks-new").is_none() && s.find("task-a").is_none());
    s.click(input);
    s.write("x");
    tap(&mut s, "task-c");
    s.settle();
    assert!(s.find("task-c").is_none());
    assert!(!tasks(&mut s)[2].done);
    assert!(!s.wants_frame());
    tap(&mut s, "tasks-view-0");
    s.settle();
    assert!(s.find("task-c").is_some());
    assert_eq!(texts(&mut s).len(), 3);
}

#[test]
fn rows_fill_across_then_down() {
    let mut s = opened(many(5));
    let spots = ["task-m0", "task-m1", "task-m2"].map(|name| s.bounds(name));
    assert_eq!(spots[0].size.width, px(224.0));
    assert_eq!(spots[1].left() - spots[0].left(), px(232.0));
    assert_eq!(spots[2].left(), spots[0].left());
    assert_eq!(spots[2].top() - spots[0].top(), px(36.0));
}

#[test]
fn wheel_reaches_the_last_of_many() {
    let mut s = opened(many(61));
    let view = s.bounds("tasks-todo");
    for _ in 0..40 {
        s.wheel(view.center(), 3.0);
        s.run(32);
    }
    s.settle();
    let last = s.bounds("task-m60");
    assert_eq!(last.bottom(), view.bottom());
    assert_eq!(s.island(|i| i.page()), Page::Tasks);
    s.click(last.center());
    s.settle();
    assert!(tasks(&mut s)[60].done);
    assert!(!s.wants_frame());
}

#[test]
fn far_rows_are_drawn_once_reached() {
    let mut s = opened(many(400));
    assert!(s.find("task-m0").is_some() && s.find("task-m399").is_none());
    let view = s.bounds("tasks-todo");
    s.wheel(view.center(), 900.0);
    s.settle();
    assert_eq!(s.bounds("task-m399").bottom(), view.bottom());
    assert!(s.find("task-m0").is_none() && !s.wants_frame());
    s.wheel(view.center(), -900.0);
    s.settle();
    assert_eq!(s.bounds("task-m0").top(), view.top());
}

#[test]
fn a_new_task_scrolls_into_view() {
    let mut s = opened(many(40));
    tap(&mut s, "tasks-new");
    s.write("新的");
    s.keys("enter");
    s.settle();
    let view = s.bounds("tasks-todo");
    let at = point(view.left() + px(60.0), view.bottom() - px(18.0));
    s.click(at);
    s.settle();
    assert!(tasks(&mut s)[40].done);
}

#[test]
fn wheel_right_after_adding_is_not_pulled_back() {
    let mut s = opened(many(40));
    tap(&mut s, "tasks-new");
    s.write("新的");
    s.keys("enter");
    s.run(96);
    let view = s.bounds("tasks-todo");
    s.wheel(view.center(), -900.0);
    s.settle();
    assert_eq!(s.find("task-m0").map(|row| row.top()), Some(view.top()));
}

#[test]
fn dragging_a_row_turns_the_page_without_ticking() {
    let mut s = opened(three());
    let at = s.center("task-a");
    s.drag(at, -60.0, 4.0);
    s.settle();
    assert_eq!(s.island(|i| i.page()), Page::Calendar);
    assert!(!tasks(&mut s)[0].done);
}

#[test]
fn keyboard_ticks_and_deletes() {
    let mut s = opened(three());
    tap(&mut s, "tasks-new");
    s.keys("tab tab enter");
    s.settle();
    assert!(tasks(&mut s)[0].done);
    tap(&mut s, "tasks-new");
    s.keys("tab tab tab");
    s.keys("enter");
    s.settle();
    assert_eq!(texts(&mut s), ["甲", "丙"]);
}

#[test]
fn odd_text_does_not_break_the_page() {
    let mut s = opened(json!([
        { "id": "a", "text": "第一行\r\n第二行", "due_time": "乱写" },
        { "id": "b", "text": "长".repeat(4000), "source": "ai" },
        { "id": "c", "text": "" },
        { "id": "d", "text": "👩‍👩‍👧".repeat(60), "due_time": "2026-12-22T09:00:00" },
    ]));
    for name in ["task-a", "task-b", "task-c", "task-d"] {
        assert_eq!(s.bounds(name).size.height, px(36.0), "{name}");
        let at = s.center(name);
        s.point_to(at);
        s.run(600);
    }
}

#[test]
fn reminder_takes_the_pill_and_queues_the_next() {
    let mut s = stage(json!([due("a", 48), due("b", 48)]));
    assert!(s.find("remind-a").is_none());
    s.run(61_000);
    s.settle();
    assert!(s.find("remind-b").is_none());
    let rest = s.bounds("pill");
    s.point_to(rest.center());
    s.settle();
    assert_eq!(s.bounds("pill"), rest);
    tap(&mut s, "remind-a");
    s.settle();
    assert!(tasks(&mut s)[0].done && s.find("remind-a").is_none());
    assert!(!s.wants_frame());
    tap(&mut s, "remind-b");
    s.settle();
    assert!(tasks(&mut s)[1].done && s.find("remind-b").is_none());
    assert_eq!(s.island(|i| i.mode()), Mode::Quick);
}

#[test]
fn clicking_the_reminder_opens_tasks() {
    let mut s = stage(json!([due("a", 47)]));
    let at = s.bounds("pill").center();
    s.click(at);
    s.settle();
    assert_eq!(s.island(|i| i.page()), Page::Tasks);
    assert!(s.find("task-a").is_some());
    assert!(!tasks(&mut s)[0].done);
}

#[test]
fn reminder_leaves_when_the_event_ends() {
    let mut s = stage(json!([due("a", 0)]));
    assert!(s.find("remind-a").is_some());
    s.run(14 * 60_000);
    assert!(s.find("remind-a").is_none());
    assert!(!tasks(&mut s)[0].done);
}

#[test]
fn double_click_ticks_one_row() {
    let mut s = opened(many(9));
    let at = s.center("task-m0");
    s.click(at);
    s.run(112);
    s.click(at);
    s.run(80);
    s.click(at);
    s.settle();
    assert_eq!(tasks(&mut s).iter().filter(|t| t.done).count(), 1);
}

#[test]
fn plus_lines_up_with_the_circles() {
    let mut s = opened(three());
    let (plus, circle) = (s.bounds("lead"), s.bounds("tick-a"));
    assert_eq!(
        (plus.left(), plus.size.width),
        (circle.left(), circle.size.width)
    );
}
