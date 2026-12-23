use gpui::Context;
use island_state::clipboard::{Item, Kind, Source};

use crate::Store;

pub fn fill(store: &mut Store, cx: &mut Context<Store>) {
    let now = store.ms(cx);
    let clip = |id: &str, text: &str, ago: i64| Item {
        id: id.into(),
        text: text.into(),
        time: now - ago * 60_000,
        source: Some(Source::Manual),
        kind: Kind::of(text),
    };
    let history = vec![
        clip("c1", "https://vuejs.org/guide/extras/animation.html", 2),
        clip("c2", "cubic-bezier(0.175, 0.885, 0.32, 1.275)", 9),
        clip(
            "c3",
            "周三下午四点评审关卡，会议室在三楼靠窗那间，记得带上手柄和测试机。",
            26,
        ),
        clip("c4", "hello@example.com", 48),
        clip("c5", r"C:\Users\me\Pictures\封面终稿.png", 95),
        clip("c6", r#"{"step":2,"stages":["读代码","改接口"]}"#, 190),
    ];
    store.act(cx, |model, _, _| {
        model.clipboard.history = history;
        model.clipboard.pinned = vec!["c2".into()];
    });
}
