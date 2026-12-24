use gpui::{px, Bounds, Pixels};
use island_agents::hub::Phase;
use island_agents::{AgentSession, AgentTool, PlannerCall};
use island_state::message::Update;
use island_state::{Command, Event, Mode, Page};
use island_ui::headless::agents_sample::{count, more, session, show, work, LONG, STAGES};
use island_ui::headless::Stage;
use island_ui::{Lang, Look};
use serde_json::json;

const DARK: Look = Look {
    lang: Lang::Zh,
    light: false,
};

fn stage() -> Stage {
    Stage::new(DARK, 1.0).unwrap()
}

/// 量到的位置取整 放大才看得出连续
fn fine(list: Vec<AgentSession>) -> Stage {
    open(Stage::new(DARK, 4.0).unwrap(), list)
}

fn opened(list: Vec<AgentSession>) -> Stage {
    open(stage(), list)
}

fn open(mut s: Stage, list: Vec<AgentSession>) -> Stage {
    s.data(|store, cx| show(store, list, 12, cx));
    s.open(Page::Agents);
    s
}

fn capsule(list: Vec<AgentSession>) -> Stage {
    let mut s = stage();
    s.data(|store, cx| show(store, list, 12, cx));
    s.settle();
    s
}

fn many(n: usize) -> Vec<AgentSession> {
    std::iter::once(work()).chain(more()).take(n).collect()
}

fn asks() -> AgentSession {
    AgentSession {
        phase: Phase::Waiting,
        ask: "permission".into(),
        detail: "运行 pnpm test".into(),
        ..work()
    }
}

fn finished() -> AgentSession {
    AgentSession {
        phase: Phase::Idle,
        detail: String::new(),
        ..session(1, "top-island", STAGES, 5)
    }
}

fn send(s: &mut Stage, list: Vec<AgentSession>) {
    s.data(|store, cx| {
        let now = store.ms(cx);
        let live = |s: AgentSession| AgentSession {
            active_at: now,
            updated_at: now,
            ..s
        };
        let list = list.into_iter().map(live).collect();
        store.receive(Event::AgentSessions(list), cx);
    });
}

fn edit(s: &mut Stage) {
    let call = PlannerCall {
        id: 1,
        source: "Codex".into(),
        name: "edit_planner".into(),
        args: json!({ "todos": [{ "text": "迁移旧存档格式" }] }),
        allow: island_agents::server::Allow {
            tasks: true,
            alarms: true,
        },
    };
    s.data(|store, cx| store.receive(Event::Planner(call), cx));
}

fn press(s: &mut Stage, name: &'static str) {
    let at = s.center(name);
    s.click(at);
}

fn wide(b: Bounds<Pixels>) -> f32 {
    b.size.width.into()
}

fn left(b: Bounds<Pixels>) -> f32 {
    b.left().into()
}

const FILLS: [&str; 12] = [
    "bar-fill-0",
    "bar-fill-1",
    "bar-fill-2",
    "bar-fill-3",
    "bar-fill-4",
    "bar-fill-5",
    "bar-fill-6",
    "bar-fill-7",
    "bar-fill-8",
    "bar-fill-9",
    "bar-fill-10",
    "bar-fill-11",
];
const PARTS: [&str; 12] = [
    "bar-0", "bar-1", "bar-2", "bar-3", "bar-4", "bar-5", "bar-6", "bar-7", "bar-8", "bar-9",
    "bar-10", "bar-11",
];

/// 各段的宽 与填了多少
fn bar(s: &mut Stage) -> (Vec<f32>, f32) {
    let parts: Vec<f32> = PARTS
        .iter()
        .filter_map(|name| s.find(name).map(wide))
        .collect();
    let fill = FILLS.iter().filter_map(|name| s.find(name).map(wide));
    let fill = fill.sum::<f32>();
    (parts, fill)
}

/// 填充占各段总长的几成
fn filled(s: &mut Stage) -> f32 {
    let (parts, fill) = bar(s);
    fill / parts.iter().sum::<f32>()
}

fn watch(s: &mut Stage, frames: usize) -> Vec<f32> {
    let mut seen = vec![filled(s)];
    for _ in 0..frames {
        s.run(16);
        seen.push(filled(s));
    }
    seen
}

#[track_caller]
fn smooth(seen: &[f32], to: f32) {
    let (from, last) = (seen[0], *seen.last().unwrap());
    assert!((last - to).abs() < 0.005, "停在 {last} 应为 {to}");
    let way = to - from;
    for pair in seen.windows(2) {
        let by = pair[1] - pair[0];
        assert!(by * way.signum() >= -0.002, "回头 {seen:?}");
        assert!(by.abs() <= way.abs() * 0.3 + 0.002, "跳了 {by} {seen:?}");
    }
}

#[test]
fn bar_is_equal_and_matches_the_numbers() {
    let mut s = fine(vec![work()]);
    let (parts, _) = bar(&mut s);
    assert_eq!(parts.len(), 5);
    assert!(parts.iter().all(|w| (w - parts[0]).abs() < 0.1));
    assert!((filled(&mut s) - 1.375 / 5.0).abs() < 0.005);

    let mut one = session(1, "top-island", LONG, 5);
    one.count = count(12, 30, "个文件");
    send(&mut s, vec![one]);
    s.settle();
    assert_eq!(bar(&mut s).0.len(), 12);
    assert!((filled(&mut s) - 4.4 / 12.0).abs() < 0.005);
}

#[test]
fn bar_goes_forward_and_back_in_one_move() {
    let mut s = fine(vec![work()]);
    let mut at = work();
    for (step, done, total) in [(2, 7, 8), (2, 7, 20), (3, 0, 4), (1, 2, 4)] {
        at.step = step;
        at.count = count(done, total, "小步");
        send(&mut s, vec![at.clone()]);
        let seen = watch(&mut s, 60);
        let want = (step as f32 - 1.0 + done as f32 / total as f32) / 5.0;
        smooth(&seen, want);
    }
}

#[test]
fn added_steps_grow_from_nothing_at_the_right() {
    let mut s = fine(vec![work()]);
    let mut longer = work();
    longer.stages.insert(3, "兼容旧登录凭证".into());
    longer.stages.insert(4, "处理登录过期".into());
    send(&mut s, vec![longer]);
    let end = left(s.bounds("bar")) + wide(s.bounds("bar"));
    let mut first = wide(s.bounds("bar-0"));
    let mut grown = 0.0;
    let mut seen = vec![filled(&mut s)];
    for _ in 0..60 {
        s.run(16);
        seen.push(filled(&mut s));
        let now = wide(s.bounds("bar-0"));
        assert!(now <= first && first - now < 6.0);
        first = now;
        let tail = s.find("bar-5").map_or(0.0, wide) + s.find("bar-6").map_or(0.0, wide);
        assert!(tail + 0.3 >= grown && tail - grown < 14.0, "{grown} {tail}");
        grown = tail;
        let last = PARTS.iter().rev().find_map(|name| s.find(name)).unwrap();
        assert!((f32::from(last.right()) - end).abs() < 0.6);
    }
    smooth(&seen, 1.375 / 7.0);
    assert!((grown - first * 2.0).abs() < 0.6);

    send(&mut s, vec![work()]);
    smooth(&watch(&mut s, 60), 1.375 / 5.0);
    assert!(s.find("bar-5").is_none());
}

#[test]
fn finishing_fills_every_step_then_joins_them() {
    let mut s = fine(vec![work()]);
    send(&mut s, vec![finished()]);
    let mut last = 0.0;
    while s.find("bar-0").is_some() {
        let now = filled(&mut s);
        assert!(now + 0.002 >= last && now - last < 0.3, "{last} {now}");
        last = now;
        s.run(16);
    }
    assert!(last > 0.98, "{last}");
    s.settle();
    assert!(!s.wants_frame());
}

#[test]
fn a_report_halfway_through_continues_from_there() {
    let mut s = fine(vec![work()]);
    let mut at = work();
    at.count = count(8, 8, "小步");
    send(&mut s, vec![at.clone()]);
    s.run(80);
    let before = filled(&mut s);
    at.count = count(0, 8, "小步");
    send(&mut s, vec![at]);
    let mut last = before;
    for _ in 0..60 {
        s.run(16);
        let now = filled(&mut s);
        assert!((now - last).abs() < 0.04, "{last} {now}");
        last = now;
    }
    assert!((last - 0.2).abs() < 0.005);
}

#[test]
fn bar_stays_full_between_finished_sessions() {
    let done = |id: u64, stages: &str| AgentSession {
        phase: Phase::Idle,
        ..session(id, "top-island", stages, 1)
    };
    let list = [(21, "测试"), (22, "修复 测试 打包"), (23, STAGES)];
    let list = list.map(|(id, stages)| done(id, stages)).to_vec();
    let mut s = open(Stage::new(DARK, 4.0).unwrap(), list);
    for id in [22, 21, 23, 22, 23, 21] {
        s.data(|store, cx| {
            store.act(cx, |model, _, _| model.agents.selected = Some(id));
        });
        for frame in 0..50 {
            s.run(16);
            let full = s.find("bar-0").is_none() || filled(&mut s) > 0.998;
            assert!(full, "切到 {id} 第 {frame} 帧");
        }
    }
}

#[test]
fn growing_bar_fills_its_last_segment_evenly() {
    let at = |id: u64, stages: &str, step: usize| AgentSession {
        count: count(4, 8, "小步"),
        ..session(id, "top-island", stages, step)
    };
    let mut s = fine(vec![at(21, "测试", 1), at(22, "修复 测试 打包", 3)]);
    s.data(|store, cx| {
        store.act(cx, |model, _, _| model.agents.selected = Some(22));
    });
    let mut last = filled(&mut s);
    for _ in 0..60 {
        s.run(16);
        let now = filled(&mut s);
        assert!(now + 0.004 >= last && now - last < 0.1, "{last} {now}");
        last = now;
    }
    assert!((last - 5.0 / 6.0).abs() < 0.005, "{last}");
}

#[test]
fn same_report_again_moves_nothing() {
    let mut s = opened(vec![work()]);
    let before = s.shot().unwrap();
    send(&mut s, vec![work()]);
    for _ in 0..3 {
        s.run(16);
        assert!(before == s.shot().unwrap());
    }
}

#[test]
fn time_of_the_step_is_only_on_the_open_page() {
    let mut s = opened(many(3));
    assert!(s.find("spent").is_some());
    assert!(s.bounds("spent").left() > s.bounds("amount").left());
    send(&mut s, vec![asks()]);
    s.run(16);
    assert!(s.find("spent").is_none());
    let mut late = work();
    late.id = 9;
    send(&mut s, vec![late]);
    s.run(16);
    assert!(s.find("spent").is_none());
}

#[test]
fn dismiss_and_clear_send_the_session() {
    for one in [asks(), finished()] {
        let mut s = opened(vec![one]);
        s.sent();
        press(&mut s, "settle");
        assert_eq!(s.sent(), [Command::SettleAgent(1)]);
        assert_eq!(s.island(|i| i.mode()), Mode::Large);
    }
}

#[test]
fn picking_another_session_starts_its_list_at_the_top() {
    let mut s = opened(many(6));
    let list = s.bounds("hero");
    assert_eq!(s.find("bar-3").map(wide), Some(40.0));
    let over = s.center("bar-3");
    s.wheel(over, 9.0);
    s.settle();
    let top = s.bounds("bar-4").top() - list.bottom();
    let row = f32::from(top);
    assert!((0.0..28.0).contains(&row), "没对齐整行 {row}");
    press(&mut s, "bar-5");
    s.settle();
    let first = s.bounds("bar-1").top() - s.bounds("hero").bottom();
    assert!((0.0..28.0).contains(&f32::from(first)));
    let now = s.data(|store, cx| store.model.agents.hero(store.ms(cx)).map(|s| s.id));
    assert_eq!(now, Some(5));
}

#[test]
fn pick_is_forgotten_when_the_panel_closes() {
    let mut s = opened(many(3));
    press(&mut s, "bar-3");
    s.settle();
    s.keys("escape");
    s.settle();
    assert_eq!(s.data(|store, _| store.model.agents.selected), None);
}

#[test]
fn list_scrolls_to_the_end_by_whole_rows() {
    let mut s = opened(many(6));
    let over = s.center("bar-2");
    for _ in 0..8 {
        s.wheel(over, 1.0);
        s.run(32);
    }
    s.settle();
    let last = s.bounds("bar-6");
    let panel = s.bounds("pill");
    assert!(last.bottom() < panel.bottom() && last.top() > s.bounds("hero").bottom());
}

#[test]
fn steps_follow_the_current_one() {
    let one = |step| session(1, "top-island", LONG, step);
    let mut s = opened(vec![one(5)]);
    let view = s.bounds("steps");
    let at = |s: &mut Stage, name| f32::from(s.bounds(name).top() - view.top());
    assert_eq!(at(&mut s, "step-4"), 56.0);
    send(&mut s, vec![one(6)]);
    let mut last = at(&mut s, "step-5");
    for _ in 0..50 {
        s.run(16);
        let now = at(&mut s, "step-5");
        assert!(now <= last + 0.01 && last - now < 8.0);
        last = now;
    }
    assert_eq!(last, 56.0);
    send(&mut s, vec![one(12)]);
    s.settle();
    assert_eq!(at(&mut s, "step-11"), 140.0);
    let over = view.center();
    s.wheel(over, -99.0);
    s.settle();
    assert_eq!(at(&mut s, "step-0"), 0.0);
}

#[test]
fn blocked_actions_open_and_close() {
    let mut one = work();
    one.denied = vec!["删除 dist 目录".into(), "推送到 master".into()];
    let mut s = opened(vec![one]);
    let shut = s.shot().unwrap();
    for same in [false, true] {
        press(&mut s, "denied");
        s.away();
        s.settle();
        assert_eq!(shut == s.shot().unwrap(), same);
    }
}

#[test]
fn a_new_tool_is_announced_for_six_seconds() {
    let tools = |ids: &[&str]| {
        let tool = |id: &&str| AgentTool {
            id: id.to_string(),
            name: id.to_uppercase(),
            online: true,
        };
        Event::AgentTools(ids.iter().map(tool).collect())
    };
    let mut s = stage();
    s.data(|store, cx| store.receive(tools(&["codex"]), cx));
    s.settle();
    assert!(s.find("linked").is_none(), "启动时就有的不弹");
    s.data(|store, cx| store.receive(tools(&["codex", "claude"]), cx));
    s.run(300);
    assert!(s.find("linked").is_some());
    s.run(5400);
    assert!(s.find("linked").is_some());
    s.run(1000);
    assert!(s.find("linked").is_none());
    assert!(!s.wants_frame());
}

#[test]
fn waiting_capsule_keeps_its_content_and_adds_the_name() {
    let mut s = capsule(vec![asks()]);
    assert!(s.find("extra").is_none());
    let at = s.center("pill");
    s.point_to(at);
    s.settle();
    assert_eq!(s.island(|i| i.mode()), Mode::Quick);
    assert!(s.find("extra").is_some());
    s.away();
    s.settle();
    assert!(s.find("extra").is_none());
}

#[test]
fn undo_takes_the_edit_back() {
    let mut s = capsule(vec![work()]);
    edit(&mut s);
    s.settle();
    s.sent();
    press(&mut s, "undo");
    assert_eq!(s.sent(), [Command::Store("tasks", json!([]))]);
    s.away();
    s.run(600);
    assert!(s.find("undo").is_none());
    s.run(1200);
    assert!(s.find("bar").is_some());
}

#[test]
fn double_click_on_undo_does_not_expand() {
    let mut s = capsule(vec![work()]);
    edit(&mut s);
    s.settle();
    let at = s.center("undo");
    s.click(at);
    s.run(128);
    s.click_again(at, 2);
    s.settle();
    assert_ne!(s.island(|i| i.mode()), Mode::Large);
}

#[test]
fn undo_waits_a_moment_after_appearing() {
    for (wait, taken) in [(48, false), (220, true)] {
        for before in [vec![], vec![work()]] {
            let mut s = capsule(before);
            edit(&mut s);
            s.run(wait);
            s.sent();
            press(&mut s, "undo");
            assert_eq!(!s.sent().is_empty(), taken, "{wait}");
        }
    }
}

#[test]
fn undo_takes_no_clicks_while_leaving() {
    let mut s = capsule(vec![]);
    edit(&mut s);
    s.settle();
    s.sent();
    let at = s.center("undo");
    s.data(|store, cx| store.receive(Event::Update(Update::Ready("0.1.0".into())), cx));
    s.run(16);
    s.click(at);
    assert_eq!(s.sent(), []);
}

#[test]
fn bar_stays_off_the_words_in_flight() {
    let mut s = capsule(vec![work()]);
    for leg in ["展开", "收起"] {
        if leg == "展开" {
            press(&mut s, "pill");
        } else {
            s.keys("escape");
        }
        for frame in 0..40 {
            s.run(16);
            let (bar, words) = (s.bounds("bar"), s.bounds("stage"));
            let over = bar.intersect(&words).size;
            let clear = over.height < px(4.0) || over.width < px(28.0);
            assert!(clear, "{leg} {frame} 帧压住 {over:?}");
        }
    }
}

#[test]
fn bar_flies_between_capsule_and_panel() {
    let mut s = capsule(vec![work()]);
    let mut last = s.bounds("bar");
    for leg in ["展开", "收起"] {
        if leg == "展开" {
            press(&mut s, "pill");
        } else {
            s.keys("escape");
        }
        for _ in 0..50 {
            s.run(16);
            let now = s.bounds("bar");
            assert!((wide(now) - wide(last)).abs() < 40.0, "{leg}");
            assert!((left(now) - left(last)).abs() < 60.0, "{leg}");
            last = now;
        }
        assert!((filled(&mut s) - 1.375 / 5.0).abs() < 0.02);
    }
    assert_eq!(wide(last), 48.0);
}

#[test]
fn odd_data_draws() {
    let mut bare = session(1, "", "", 0);
    bare.count = count(3, 0, "");
    let mut far = session(1, "p", "a b", 9);
    far.count = count(1, 2, &"单位".repeat(40));
    far.project = "很长的项目名".repeat(20);
    far.denied = vec!["x".repeat(300)];
    let mut line = asks();
    line.detail = "第一行\n第二行\n第三行\n第四行".into();
    for one in [bare, far, line] {
        let mut s = opened(vec![one.clone()]);
        assert!(s.bounds("hero").bottom() <= s.bounds("pill").bottom());
        s.keys("escape");
        s.settle();
        assert!(s.find("bar").is_some());
    }
}

#[test]
fn last_session_fades_out_before_the_empty_page() {
    let mut s = opened(many(3));
    s.data(|store, cx| store.receive(Event::AgentSessions(vec![]), cx));
    for name in ["hero", "steps", "other-2"] {
        assert!(s.find(name).is_some(), "{name} 一帧没了");
    }
    s.run(64);
    let at = s.center("hero");
    s.click(at);
    s.settle();
    assert!(s.find("hero").is_none());
    assert!(!s.wants_frame());
    send(&mut s, vec![work()]);
    s.settle();
    assert!(s.find("hero").is_some());
}

#[test]
fn settled_page_asks_for_no_frames() {
    for list in [vec![], vec![work()], vec![finished()], vec![asks()]] {
        let mut s = opened(list);
        s.settle();
        assert!(!s.wants_frame());
    }
    let mut s = capsule(vec![session(1, "top-island", STAGES, 2)]);
    s.settle();
    assert!(!s.wants_frame(), "流光只走一遍");
}

#[test]
fn undo_keeps_away_from_the_companion_dots() {
    let mut s = stage();
    edit(&mut s);
    s.settle();
    assert_eq!(s.bounds("pill").right() - s.bounds("undo").right(), px(4.0));
    s.data(|store, cx| {
        store.act(cx, |model, now, _| model.alarms.start(now.mono));
    });
    s.settle();
    let gap = s.bounds("companion-0").left() - s.bounds("undo").right();
    assert_eq!(gap, px(12.0));
}

#[test]
fn a_title_as_tall_as_its_lines() {
    let mut s = opened(vec![work()]);
    let one = s.bounds("hero").size.height;
    let mut long = work();
    long.stages[1] = "修复登录后偶尔跳回首页的问题".into();
    send(&mut s, vec![long]);
    s.settle();
    assert_eq!(s.bounds("hero").size.height, one + px(28.0));
}

#[test]
fn a_title_shrinks_only_when_two_lines_cannot_hold_it() {
    let mut s = opened(vec![work()]);
    let one = s.bounds("hero").size.height;
    for (text, more) in [
        ("修复登录之后偶尔会跳回首页的问题并且补上测试", 16.8),
        ("Tidy up the release checklist", 28.0),
    ] {
        let mut long = work();
        long.stages[1] = text.into();
        send(&mut s, vec![long]);
        s.settle();
        let grown = f32::from(s.bounds("hero").size.height - one);
        assert!((grown - more).abs() < 0.5, "{text} {grown}");
    }
}
