use island_state::message::{Clip, Update};
use island_state::{Event, Page};
use island_ui::headless::{draw, film, Stage, Step};

const STATES: [Step; 7] = [
    ("收起", |_| {}),
    ("悬停", hover),
    ("确认退出", |s| {
        hover(s);
        press(s, "quit");
        s.settle();
    }),
    ("有新版本", |s| {
        send(s, Event::Update(Update::Ready("0.1.0".into())));
    }),
    ("复制网址", |s| {
        send(
            s,
            Event::Clipboard(Clip::Text(
                "https://github.com/vuejs/core/releases/tag/v3.6".into(),
            )),
        );
    }),
    ("展开", |s| s.open(Page::Calendar)),
    ("隐藏", |s| {
        let at = s.center("pill");
        s.drag(at, 0.0, -30.0);
        s.settle();
    }),
];

const MOTIONS: [Step; 6] = [
    ("悬停", |s| {
        let at = s.center("pill");
        s.point_to(at);
        s.run(100);
    }),
    ("展开", |s| press(s, "pill")),
    ("收回", |s| {
        s.open(Page::Weather);
        s.keys("escape");
    }),
    ("展开一半反悔", |s| {
        press(s, "pill");
        s.run(96);
        s.keys("escape");
    }),
    ("换页", |s| {
        s.open(Page::Tasks);
        press(s, "dock-clipboard");
    }),
    ("问退出", |s| {
        hover(s);
        press(s, "quit");
    }),
];

fn press(s: &mut Stage, name: &'static str) {
    let at = s.center(name);
    s.click(at);
}

fn hover(s: &mut Stage) {
    let at = s.center("pill");
    s.point_to(at);
    s.settle();
}

fn send(s: &mut Stage, event: Event) {
    s.data(|store, cx| store.receive(event, cx));
    s.settle();
}

fn main() -> gpui::Result<()> {
    draw("island", &STATES)?;
    film("island", &MOTIONS)
}
