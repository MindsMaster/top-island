use island_core::AppSettings;
use island_state::alarm::{Alarm, Alarms, MAX_MINUTES};
use island_state::{Event, Page};
use island_ui::headless::{draw, film, Desk, Stage, Step};
use island_ui::Look;
use serde_json::json;

const STATES: [Step; 27] = [
    ("平时", open),
    ("悬停时间", |s| {
        open(s);
        hover(s, "pick");
    }),
    ("输入分钟", |s| {
        open(s);
        press(s, "pick");
    }),
    ("最长", |s| {
        alarms(s, |a| a.set_minutes(MAX_MINUTES));
        open(s);
    }),
    ("倒计时中", |s| {
        count(s, 25, 1098);
        open(s);
    }),
    ("倒计时暂停", |s| {
        count(s, 25, 730);
        open(s);
        press(s, "start");
    }),
    ("倒计时满十小时", |s| {
        count(s, MAX_MINUTES, 42_495);
        open(s);
    }),
    ("倒计时快结束", |s| {
        count(s, 25, 12);
        open(s);
    }),
    ("换铃声", |s| {
        open(s);
        press(s, "sound");
    }),
    ("自定铃声", |s| {
        s.data(|store, cx| {
            let mine = island_state::message::Sound {
                path: "mine".into(),
                name: "Windows Background User Account Control.wav".into(),
            };
            store.receive(Event::SoundPicked(Some(mine)), cx);
        });
        open(s);
        press(s, "sound");
        let at = s.center("sounds");
        s.wheel(at, 9.0);
        s.settle();
    }),
    ("添加", |s| {
        open(s);
        press(s, "add");
    }),
    ("输入时间", |s| {
        open(s);
        press(s, "add");
        press(s, "hour");
        s.keys("7");
        s.settle();
    }),
    ("修改", |s| {
        open(s);
        press(s, "alarm-a1");
    }),
    ("悬停删除", |s| {
        open(s);
        press(s, "alarm-a1");
        hover(s, "delete");
    }),
    ("名称很长", |s| {
        long(s);
        open(s);
        press(s, "alarm-b0");
    }),
    ("悬停一行", |s| {
        open(s);
        hover(s, "alarm-a2");
    }),
    ("很多", |s| {
        long(s);
        open(s);
    }),
    ("很多到底", |s| {
        long(s);
        open(s);
        let at = s.center("alarms");
        s.wheel(at, 20.0);
        s.settle();
        s.away();
        s.settle();
    }),
    ("键盘选中刻度", |s| {
        open(s);
        press(s, "ruler");
        s.keys("right");
        s.settle();
    }),
    ("四个", |s| {
        list(s, 4);
        open(s);
    }),
    ("一个", |s| {
        list(s, 1);
        open(s);
    }),
    ("没有", |s| {
        list(s, 0);
        open(s);
    }),
    ("胶囊", |s| {
        alone(s);
        count(s, 25, 1098);
    }),
    ("胶囊暂停", |s| {
        alone(s);
        count(s, 25, 730);
        s.data(|store, cx| store.act(cx, |model, now, _| model.alarms.pause(now)));
        s.settle();
    }),
    ("胶囊满十小时", |s| {
        alone(s);
        count(s, MAX_MINUTES, 42_495);
    }),
    ("胶囊快结束", |s| {
        alone(s);
        count(s, 25, 60);
    }),
    ("响铃", |s| {
        alone(s);
        count(s, 1, 1);
        s.settle();
    }),
];

const MOTIONS: [Step; 10] = [
    ("展开", |s| {
        alone(s);
        count(s, 25, 1098);
        let at = s.center("pill");
        s.click(at);
    }),
    ("收回", |s| {
        alone(s);
        count(s, 25, 1098);
        open(s);
        s.keys("escape");
    }),
    ("展开一半反悔", |s| {
        alone(s);
        count(s, 25, 1098);
        let at = s.center("pill");
        s.click(at);
        s.run(96);
        s.keys("escape");
    }),
    ("开始", |s| {
        open(s);
        click(s, "start");
    }),
    ("取消", |s| {
        count(s, 25, 1098);
        open(s);
        click(s, "stop");
    }),
    ("换铃声", |s| {
        open(s);
        click(s, "sound");
    }),
    ("修改", |s| {
        open(s);
        click(s, "alarm-a1");
    }),
    ("保存", |s| {
        open(s);
        press(s, "alarm-a1");
        click(s, "save");
    }),
    ("Agent 删一个", |s| {
        open(s);
        alarms(s, |a| a.remove("a1", &mut vec![]));
    }),
    ("拨刻度", |s| {
        open(s);
        let ruler = s.bounds("ruler");
        s.click(gpui::point(
            ruler.right() - gpui::px(60.0),
            ruler.center().y,
        ));
    }),
];

fn open(s: &mut Stage) {
    s.open(Page::Alarm);
}

fn click(s: &mut Stage, name: &'static str) {
    let at = s.center(name);
    s.click(at);
}

fn press(s: &mut Stage, name: &'static str) {
    click(s, name);
    s.settle();
    s.away();
    s.settle();
}

fn hover(s: &mut Stage, name: &'static str) {
    let at = s.center(name);
    s.point_to(at);
    s.settle();
}

fn alarms(s: &mut Stage, then: impl FnOnce(&mut Alarms)) {
    s.data(|store, cx| store.act(cx, |model, _, _| then(&mut model.alarms)));
    s.run(16);
}

/// 只留闹钟 免得别的应用占着胶囊
fn alone(s: &mut Stage) {
    let look = s.data(|_, cx| *cx.global::<Look>());
    let saved = json!({ "alarms": [
        { "id": "a1", "time": "08:00", "enabled": true, "label": "起床", "days": [1, 2, 3, 4, 5] },
    ] });
    let read = move |key: &str| (key == "alarmData").then(|| saved.clone());
    let settings = AppSettings::default();
    *s = Stage::build(Desk::Wallpaper, look, 2.0, settings, read).unwrap();
}

fn count(s: &mut Stage, minutes: u32, left: i64) {
    s.data(|store, cx| {
        store.act(cx, |model, now, _| {
            let passed = i64::from(minutes) * 60 - left;
            model.alarms.set_minutes(minutes);
            let start = now.saturating_sub(jiff::SignedDuration::from_secs(passed));
            model.alarms.start(&start);
        });
    });
    s.settle();
}

fn list(s: &mut Stage, count: usize) {
    let labels = ["起床", "", "吃药", "收拾东西", "站起来走走", "睡觉"];
    let days: [&[u8]; 6] = [&[1, 2, 3, 4, 5], &[], &[1, 3, 5], &[0, 6], &[], &[2]];
    let list = (0..count).map(|i| {
        json!({
            "id": format!("b{i}"), "time": format!("{:02}:{:02}", 6 + i * 2, i * 10 % 60),
            "enabled": i % 3 != 1, "label": labels[i % 6], "days": days[i % 6],
        })
    });
    let list: Vec<Alarm> = list.map(|v| serde_json::from_value(v).unwrap()).collect();
    alarms(s, |a| a.list = list);
}

fn long(s: &mut Stage) {
    list(s, 9);
    alarms(s, |a| {
        a.list[0].label = Some("把旧版本存档迁移到新的分块格式并逐个校验损坏的条目".into());
        a.list[2].source = Some(island_state::tasks::Source::Ai);
        a.list[2].label = Some("评审新关卡，记得带手柄".into());
        a.list[4].source = Some(island_state::tasks::Source::Ai);
        a.list[4].label = None;
    });
}

fn main() -> gpui::Result<()> {
    draw("alarm", &STATES)?;
    film("alarm", &MOTIONS)
}
