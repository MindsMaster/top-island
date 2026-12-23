use gpui::{point, px};
use island_state::clipboard::{Item, Kind};
use island_state::message::Clip;
use island_state::{Event, Page};
use island_ui::headless::{draw, film, Stage, Step};

const MIXED: [&str; 12] = [
    "https://vuejs.org/guide/extras/animation.html",
    "周三下午四点评审关卡",
    "hello@example.com",
    r"C:\Users\me\Videos\试玩.mp4",
    r#"{"step":2}"#,
    "400-800-1234",
    "D:/录音/第三章旁白.flac",
    "封面终稿.png",
    "发行合同.pdf",
    "/home/me/build.log",
    "Reticulating splines",
    "[图片]",
];

fn many(s: &mut Stage, count: usize) {
    s.data(|store, cx| {
        let now = store.ms(cx);
        store.act(cx, |model, _, _| {
            model.clipboard.pinned.clear();
            model.clipboard.history = (0..count)
                .map(|i| Item {
                    id: format!("k{i}"),
                    text: MIXED[i % MIXED.len()].into(),
                    kind: Kind::of(MIXED[i % MIXED.len()]),
                    time: now - i as i64 * 23 * 60_000,
                    source: None,
                })
                .collect();
        });
    });
    s.settle();
}

fn recording_off(s: &mut Stage) {
    s.data(|store, cx| {
        store.act(cx, |model, _, out| {
            model.change(|to| to.diagnostics.clipboard_poll = false, out);
        });
    });
}

fn open(s: &mut Stage) {
    s.open(Page::Clipboard);
}

fn hover(s: &mut Stage, name: &'static str) {
    let at = s.center(name);
    s.point_to(at);
    s.settle();
}

fn press(s: &mut Stage, name: &'static str) {
    let at = s.center(name);
    s.click(at);
}

fn search(s: &mut Stage, text: &str) {
    let page = s.bounds("clipboard").origin;
    s.click(page + point(px(80.0), px(18.0)));
    s.write(text);
}

fn wheel(s: &mut Stage, lines: f32) {
    let at = s.center("clipboard");
    s.wheel(at, lines);
}

const STATES: [Step; 16] = [
    ("平时", open),
    ("悬停链接", |s| {
        open(s);
        hover(s, "clip-c1");
    }),
    ("悬停固定的", |s| {
        open(s);
        hover(s, "clip-c2");
    }),
    ("悬停删除", |s| {
        open(s);
        hover(s, "clip-c4");
        hover(s, "delete-c4");
    }),
    ("按住", |s| {
        open(s);
        let at = s.center("clip-c3");
        s.hold(at);
        s.run(160);
    }),
    ("已复制", |s| {
        open(s);
        press(s, "clip-c3");
        s.run(320);
    }),
    ("搜索", |s| {
        open(s);
        search(s, "评审");
        s.run(480);
    }),
    ("搜不到", |s| {
        open(s);
        search(s, "发票");
        s.run(480);
    }),
    ("很多条", |s| {
        many(s, 24);
        open(s);
    }),
    ("很多条滚到中间", |s| {
        many(s, 100);
        open(s);
        wheel(s, 9.0);
        s.settle();
    }),
    ("很多条滚到底", |s| {
        many(s, 100);
        open(s);
        for _ in 0..40 {
            wheel(s, 9.0);
        }
        s.settle();
    }),
    ("空", |s| {
        many(s, 0);
        open(s);
    }),
    ("只有一条", |s| {
        many(s, 1);
        open(s);
    }),
    ("不记录", |s| {
        recording_off(s);
        open(s);
    }),
    ("不记录又没有记录", |s| {
        recording_off(s);
        many(s, 0);
        open(s);
    }),
    ("键盘选中", |s| {
        open(s);
        search(s, "");
        s.away();
        s.keys("tab tab");
        s.settle();
    }),
];

const MOTIONS: [Step; 7] = [
    ("连删两条", |s| {
        open(s);
        hover(s, "clip-c1");
        press(s, "delete-c1");
        s.settle();
        press(s, "delete-c3");
    }),
    ("新来一条", |s| {
        open(s);
        s.data(|store, cx| {
            store.receive(Event::Clipboard(Clip::Text("新复制的文字".into())), cx);
        });
    }),
    ("删除", |s| {
        open(s);
        hover(s, "clip-c1");
        press(s, "delete-c1");
    }),
    ("固定", |s| {
        open(s);
        hover(s, "clip-c6");
        press(s, "pin-c6");
    }),
    ("清空", |s| {
        open(s);
        press(s, "clear");
    }),
    ("搜索", |s| {
        open(s);
        search(s, "评审");
    }),
    ("快速滚动", |s| {
        many(s, 100);
        open(s);
        for _ in 0..4 {
            wheel(s, 9.0);
        }
    }),
];

fn main() -> gpui::Result<()> {
    draw("clipboard", &STATES)?;
    film("clipboard", &MOTIONS)
}
