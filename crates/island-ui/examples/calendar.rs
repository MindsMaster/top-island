use island_state::Page;
use island_ui::headless::{calendar_sample as sample, draw, film, Stage, Step};
use island_ui::Store;

type Fill = fn(&mut Store, &mut gpui::Context<Store>);

const STATES: [Step; 20] = [
    ("月", |s| open(s, sample::few)),
    ("周", |s| {
        open(s, sample::few);
        press(s, "calendar-view-0");
    }),
    ("周很多", |s| {
        open(s, sample::week);
        press(s, "calendar-view-0");
    }),
    ("周跨月", |s| {
        open(s, sample::month);
        press(s, "calendar-view-0");
        press(s, "calendar-next");
    }),
    ("周跨年下一周", |s| {
        open(s, sample::month);
        press(s, "calendar-view-0");
        press(s, "calendar-next");
        press(s, "calendar-next");
    }),
    ("月很多", |s| open(s, sample::month)),
    ("滚到底", |s| {
        open(s, sample::month);
        let at = s.center("calendar-list");
        s.wheel(at, 20.0);
        s.settle();
    }),
    ("选中别的天", |s| {
        open(s, sample::few);
        press(s, "2026-12-26");
    }),
    ("没有日程", |s| open(s, sample::fill)),
    ("悬停日期", |s| {
        open(s, sample::few);
        point(s, "2026-12-17");
    }),
    ("悬停日程", |s| {
        open(s, sample::few);
        point(s, "t1");
    }),
    ("键盘", |s| {
        open(s, sample::few);
        press(s, "2026-12-23");
        s.keys("right up");
        s.settle();
    }),
    ("已完成", |s| {
        open(s, sample::few);
        press(s, "t0");
        s.away();
        s.settle();
    }),
    ("输入", |s| {
        open(s, sample::few);
        write(s, "和发行商通话");
    }),
    ("输入很长", |s| {
        open(s, sample::few);
        write(s, "把旧版本存档迁移到新的分块格式并逐个校验");
    }),
    ("输入时间", |s| {
        open(s, sample::few);
        write(s, "和发行商通话");
        press(s, "hour");
    }),
    ("输入全天", |s| {
        open(s, sample::few);
        write(s, "交房租");
        press(s, "calendar-all-day");
    }),
    ("二月", |s| {
        open(s, sample::few);
        press(s, "calendar-next");
        press(s, "calendar-next");
    }),
    ("六周", |s| {
        open(s, sample::few);
        for _ in 0..4 {
            press(s, "calendar-prev");
        }
    }),
    ("很长", |s| {
        open(s, sample::long);
        press(s, "calendar-view-0");
    }),
];

const MOTIONS: [Step; 7] = [
    ("下月", |s| {
        open(s, sample::month);
        tap(s, "calendar-next");
    }),
    ("连翻反悔", |s| {
        open(s, sample::month);
        tap(s, "calendar-next");
        s.run(64);
        tap(s, "calendar-prev");
    }),
    ("月到周", |s| {
        open(s, sample::week);
        tap(s, "calendar-view-0");
    }),
    ("上周", |s| {
        open(s, sample::week);
        press(s, "calendar-view-0");
        tap(s, "calendar-prev");
    }),
    ("换天", |s| {
        open(s, sample::week);
        tap(s, "2026-12-24");
    }),
    ("添加", |s| {
        open(s, sample::few);
        write(s, "和发行商通话");
        s.keys("enter");
    }),
    ("删除", |s| {
        open(s, sample::few);
        point(s, "t0");
        tap(s, "t0-delete");
    }),
];

fn open(s: &mut Stage, fill: Fill) {
    s.data(fill);
    s.open(Page::Calendar);
}

fn tap(s: &mut Stage, name: &'static str) {
    let at = s.center(name);
    s.click(at);
}

fn press(s: &mut Stage, name: &'static str) {
    tap(s, name);
    s.settle();
}

fn point(s: &mut Stage, name: &'static str) {
    let at = s.center(name);
    s.point_to(at);
    s.settle();
}

fn write(s: &mut Stage, text: &str) {
    press(s, "calendar-add");
    s.write(text);
    s.settle();
}

fn main() -> gpui::Result<()> {
    draw("calendar", &STATES)?;
    film("calendar", &MOTIONS)
}
