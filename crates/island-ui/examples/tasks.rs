use gpui::{point, px};
use island_state::tasks::Tasks;
use island_state::Page;
use island_ui::headless::{draw, film, Stage, Step};
use serde_json::{json, Value};

const LONG: [&str; 3] = [
    "把旧版本存档迁移到新的分块格式并逐个校验损坏的条目然后重新生成索引文件再清理临时目录",
    "src/modules/notifications/providers/windows/ToastActivationService.ts",
    "Reticulating-Splines_AuthenticationMiddlewareConfigurationFactory",
];
const NAMES: [&str; 12] = [
    "整理第三章反馈",
    "更新商店页截图",
    "补充存档测试",
    "压测大存档",
    "联系配音",
    "核对本地化文本",
    "录制试玩视频",
    "检查手柄键位",
    "发布候选版本",
    "回收旧素材",
    "写周报",
    "预约会议室",
];

const STATES: [Step; 19] = [
    ("未完成", |s| s.open(Page::Tasks)),
    ("已完成", |s| {
        s.open(Page::Tasks);
        press(s, "tasks-view-1");
    }),
    ("正在输入", |s| {
        s.open(Page::Tasks);
        press(s, "tasks-new");
        s.write("买手柄电池");
        s.run(32);
    }),
    ("输入很长", |s| {
        s.open(Page::Tasks);
        press(s, "tasks-new");
        s.write(LONG[0]);
        s.run(32);
    }),
    ("悬停", |s| {
        s.open(Page::Tasks);
        hover(s, "task-t3");
    }),
    ("按下", |s| {
        s.open(Page::Tasks);
        let at = s.center("task-t3");
        s.hold(at);
        s.settle();
    }),
    ("悬停勾选圈", |s| {
        s.open(Page::Tasks);
        hover(s, "tick-t3");
    }),
    ("悬停已完成", |s| {
        s.open(Page::Tasks);
        press(s, "tasks-view-1");
        hover(s, "task-t6");
    }),
    ("很多条", |s| {
        put(s, many(14));
        s.open(Page::Tasks);
    }),
    ("很多条滚到中间", |s| {
        put(s, many(14));
        s.open(Page::Tasks);
        roll(s, 2.0);
    }),
    ("很多条滚到底", |s| {
        put(s, many(14));
        s.open(Page::Tasks);
        roll(s, 40.0);
    }),
    ("文字很长", |s| {
        put(s, long());
        s.open(Page::Tasks);
    }),
    ("文字很长悬停", |s| {
        put(s, long());
        s.open(Page::Tasks);
        hover(s, "task-l0");
        s.settle();
    }),
    ("未完成是空的", |s| {
        put(s, json!([]));
        s.open(Page::Tasks);
    }),
    ("已完成是空的", |s| {
        put(s, json!([]));
        s.open(Page::Tasks);
        press(s, "tasks-view-1");
    }),
    ("键盘选中", |s| {
        s.open(Page::Tasks);
        press(s, "tasks-new");
        s.keys("tab tab");
        s.settle();
    }),
    ("到点", |s| {
        due(s, json!([soon("r", "评审新关卡白盒", 47)]));
    }),
    ("到点全天", |s| {
        let day = json!({ "id": "r", "text": "交这个月的发票", "due_time": "2026-12-23T00:00:00", "all_day": true });
        due(s, json!([day]));
    }),
    ("到点文字很长", |s| {
        due(s, json!([soon("r", LONG[0], 47)]));
        hover(s, "pill");
        s.settle();
    }),
];

const MOTIONS: [Step; 11] = [
    ("勾选", |s| {
        put(s, many(14));
        s.open(Page::Tasks);
        tap(s, "task-m10");
        s.run(112);
    }),
    ("连着勾两条", |s| {
        put(s, many(14));
        s.open(Page::Tasks);
        tap(s, "task-m10");
        s.run(80);
        tap(s, "task-m1");
        s.run(80);
    }),
    ("删除", |s| {
        s.open(Page::Tasks);
        hover(s, "task-t1");
        tap(s, "remove-t1");
    }),
    ("添加", |s| {
        s.open(Page::Tasks);
        press(s, "tasks-new");
        s.write("买手柄电池");
        s.keys("enter");
    }),
    ("添加到底", |s| {
        put(s, many(14));
        s.open(Page::Tasks);
        press(s, "tasks-new");
        s.write("买手柄电池");
        s.keys("enter");
    }),
    ("切到已完成", |s| {
        s.open(Page::Tasks);
        tap(s, "tasks-view-1");
    }),
    ("切一半反悔", |s| {
        s.open(Page::Tasks);
        tap(s, "tasks-view-1");
        s.run(80);
        tap(s, "tasks-view-0");
    }),
    ("恢复最后一条", |s| {
        put(s, json!([{ "id": "a", "text": "写周报", "done": true }]));
        s.open(Page::Tasks);
        press(s, "tasks-view-1");
        tap(s, "task-a");
        s.run(112);
    }),
    ("提醒出现", |s| {
        put(s, json!([soon("r", "评审新关卡白盒", 48)]));
        while s.find("remind-r").is_none() {
            s.run(16);
        }
    }),
    ("提醒换下一条", |s| {
        due(
            s,
            json!([soon("r", "评审新关卡白盒", 46), soon("q", "联系配音", 47)]),
        );
        tap(s, "remind-r");
        s.run(112);
    }),
    ("提醒处理完", |s| {
        due(s, json!([soon("r", "评审新关卡白盒", 47)]));
        tap(s, "remind-r");
        s.run(112);
    }),
];

fn many(n: usize) -> Value {
    (0..n)
        .map(|i| {
            let due = (i % 3 > 0)
                .then(|| format!("2026-12-{}T{:02}:30:00", 23 + i % 5, 9 + i % 9));
            json!({ "id": format!("m{i}"), "text": NAMES[i % 12], "due_time": due, "notified": true })
        })
        .collect()
}

fn long() -> Value {
    json!([
        { "id": "l0", "text": LONG[0], "source": "ai" },
        { "id": "l1", "text": LONG[1], "due_time": "2026-12-26T10:00:00", "source": "ai" },
        { "id": "l2", "text": LONG[2] },
        { "id": "l3", "text": "第一行\n第二行", "due_time": "2026-12-22T10:00:00" },
    ])
}

/// 今天 21 点几分
fn soon(id: &str, text: &str, minute: u32) -> Value {
    json!({ "id": id, "text": text, "due_time": format!("2026-12-23T21:{minute}:00") })
}

fn put(s: &mut Stage, tasks: Value) {
    let list = Tasks::load(Some(&tasks), None).list;
    s.data(|store, cx| store.act(cx, |model, _, out| model.tasks.replace(list, out)));
}

fn due(s: &mut Stage, tasks: Value) {
    put(s, tasks);
    s.settle();
}

fn tap(s: &mut Stage, name: &'static str) {
    let at = s.center(name);
    s.click(at);
}

fn press(s: &mut Stage, name: &'static str) {
    tap(s, name);
    s.away();
    s.settle();
}

fn hover(s: &mut Stage, name: &'static str) {
    let at = s.center(name);
    s.point_to(at);
    s.settle();
}

fn roll(s: &mut Stage, lines: f32) {
    let at = s.center("tasks-todo");
    s.wheel(at, lines);
    s.point_to(point(px(1.0), px(1.0)));
    s.settle();
}

fn main() -> gpui::Result<()> {
    draw("tasks", &STATES)?;
    film("tasks", &MOTIONS)
}
