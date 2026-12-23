use gpui::Context;
use island_state::tasks::Tasks;
use serde_json::json;

use crate::Store;

pub fn fill(store: &mut Store, cx: &mut Context<Store>) {
    let tasks = json!([
        { "id": "t1", "text": "回复发行商的邮件", "due_time": "2026-12-23T14:30:00", "notified": true },
        { "id": "t2", "text": "把手柄震动调弱一点" },
        { "id": "t3", "text": "评审新关卡白盒", "due_time": "2026-12-23T16:00:00", "notified": true },
        { "id": "t4", "text": "交这个月的发票", "due_time": "2026-12-24T00:00:00", "all_day": true },
        { "id": "t5", "text": "试玩第三章", "due_time": "2026-12-26T10:00:00", "source": "ai" },
        { "id": "t6", "text": "更新商店页截图", "done": true },
        { "id": "t7", "text": "修存档覆盖的问题", "due_time": "2026-12-22T11:00:00", "done": true },
    ]);
    let list = Tasks::load(Some(&tasks), None).list;
    store.act(cx, |model, _, out| model.tasks.replace(list, out));
}
