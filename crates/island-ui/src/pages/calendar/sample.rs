use gpui::Context;
use island_state::tasks::Task;
use jiff::civil::{date, Date};
use serde_json::json;

use crate::Store;

/// 日程由待办页的样例放
pub fn fill(_: &mut Store, _: &mut Context<Store>) {}

const TEXTS: [&str; 7] = [
    "周会",
    "评审新关卡白盒",
    "回复发行商的邮件",
    "跑通新手关",
    "和美术确认标题画面字体",
    "玩家访谈",
    "整理录屏",
];

fn event(id: String, text: &str, due: &str, source: &str) -> Task {
    let all_day = due.len() == 10;
    let due = if all_day {
        format!("{due}T00:00:00")
    } else {
        format!("{due}:00")
    };
    let task = json!({
        "id": id, "text": text, "due_time": due, "all_day": all_day, "source": source, "notified": true,
    });
    serde_json::from_value(task).expect("写死的日程")
}

fn put(store: &mut Store, list: Vec<Task>, cx: &mut Context<Store>) {
    store.act(cx, |model, _, out| model.tasks.replace(list, out));
}

pub fn few(store: &mut Store, cx: &mut Context<Store>) {
    let list = [
        ("回复发行商的邮件", "2026-12-23T14:30", "user"),
        ("评审新关卡白盒", "2026-12-23T16:00", "user"),
        ("交这个月的发票", "2026-12-24", "user"),
        ("试玩第三章", "2026-12-26T10:00", "ai"),
    ];
    let list = list.into_iter().enumerate();
    let list = list.map(|(i, (text, due, source))| event(format!("t{i}"), text, due, source));
    put(store, list.collect(), cx);
}

pub fn week(store: &mut Store, cx: &mut Context<Store>) {
    let mut list = Vec::new();
    for (i, count) in [0, 1, 3, 2, 1, 2, 0].into_iter().enumerate() {
        for k in 0..count {
            let due = format!("2026-12-{}T{}:00", 21 + i, 10 + k * 3);
            let text = TEXTS[(i + 1 + k) % 7];
            list.push(event(format!("w{i}{k}"), text, &due, "user"));
        }
    }
    put(store, list, cx);
}

pub fn month(store: &mut Store, cx: &mut Context<Store>) {
    let days = date(2026, 12, 1).series(jiff::Span::new().days(1)).take(62);
    let mut list = Vec::new();
    for (i, day) in days.enumerate() {
        for k in 0..count(day) {
            let due = match k {
                0 => day.to_string(),
                _ => format!("{day}T{:02}:30", 7 + k * 2 % 16),
            };
            let source = if k % 3 == 1 { "ai" } else { "user" };
            let id = format!("m{i}-{k}");
            list.push(event(id, TEXTS[(i + k) % 7], &due, source));
        }
    }
    put(store, list, cx);
}

fn count(day: Date) -> usize {
    match (day.month(), day.day()) {
        (12, 23) => 9,
        (12, 28) => 6,
        (_, day) => day as usize % 4,
    }
}

pub fn long(store: &mut Store, cx: &mut Context<Store>) {
    let list = [
        (
            "把旧版本存档迁移到新的分块格式并逐个校验损坏的条目",
            "2026-12-23T09:00",
            "ai",
        ),
        (
            "src/modules/notifications/ToastActivationService.ts",
            "2026-12-23T10:00",
            "user",
        ),
        (
            "把旧版本存档迁移到新的分块格式并逐个校验损坏的条目",
            "2026-12-24",
            "user",
        ),
    ];
    let list = list.into_iter().enumerate();
    let list = list.map(|(i, (text, due, source))| event(format!("l{i}"), text, due, source));
    put(store, list.collect(), cx);
}
