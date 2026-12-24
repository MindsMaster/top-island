use std::time::Instant;

use gpui::{point, px, Bounds, Pixels};
use island_state::clipboard::{Item, Kind};
use island_state::message::Clip;
use island_state::{Command, Event, Mode, Page};
use island_ui::headless::Stage;
use island_ui::{Lang, Look};

const DARK: Look = Look {
    lang: Lang::Zh,
    light: false,
};

const IDS: [&str; 6] = [
    "clip-c1", "clip-c2", "clip-c3", "clip-c4", "clip-c5", "clip-c6",
];

fn stage() -> Stage {
    let mut s = Stage::full(DARK, 1.0).unwrap();
    s.open(Page::Clipboard);
    s.sent();
    s
}

fn fill(s: &mut Stage, texts: Vec<String>) {
    s.data(|store, cx| {
        let now = store.ms(cx);
        store.act(cx, |model, _, _| {
            let texts = texts.into_iter().enumerate();
            model.clipboard.pinned.clear();
            model.clipboard.history = texts
                .map(|(i, text)| Item {
                    id: i.to_string(),
                    kind: Kind::of(&text),
                    text,
                    time: now,
                    source: None,
                })
                .collect();
        });
    });
    s.settle();
}

fn press(s: &mut Stage, name: &'static str) {
    let at = s.center(name);
    s.click(at);
}

/// 悬停后按钮才出来
fn tap(s: &mut Stage, row: &'static str, name: &'static str) {
    let at = s.center(row);
    s.point_to(at);
    s.run(32);
    press(s, name);
}

fn focus_search(s: &mut Stage) {
    let at = s.bounds("clipboard").origin + point(px(80.0), px(18.0));
    s.click(at);
}

fn spots(s: &mut Stage) -> [Option<Bounds<Pixels>>; 6] {
    IDS.map(|id| s.find(id))
}

fn history(s: &mut Stage) -> Vec<String> {
    s.data(|store, _| {
        let listed = store.model.clipboard.listed();
        listed.into_iter().map(|h| h.id.clone()).collect()
    })
}

fn escapes(s: &mut Stage) {
    s.keys("escape");
    assert_eq!(s.island(|i| i.mode()), Mode::Still);
}

#[test]
fn clicking_copies_the_whole_text_and_stays_put() {
    let mut s = stage();
    let before = spots(&mut s);
    press(&mut s, "clip-c5");
    assert!(s
        .sent()
        .contains(&Command::Copy(r"C:\Users\me\Pictures\封面终稿.png".into())));
    s.run(1300);
    assert!(s.bounds("clip-c5").intersects(&s.bounds("copied")));
    assert_eq!(spots(&mut s), before);
    s.run(200);
    assert!(s.find("copied").is_none());
    s.settle();
    assert_eq!(spots(&mut s), before);

    s.away();
    s.settle();
    let after = spots(&mut s);
    assert_eq!(after[4], before[0]);
    assert_eq!(history(&mut s), ["c2", "c5", "c1", "c3", "c4", "c6"]);
    assert!(!s.wants_frame());
}

#[test]
fn clicking_two_in_a_row_copies_those_two() {
    let mut s = stage();
    press(&mut s, "clip-c6");
    s.run(100);
    press(&mut s, "clip-c4");
    let texts: Vec<_> = s
        .sent()
        .into_iter()
        .filter_map(|c| match c {
            Command::Copy(text) => Some(text),
            _ => None,
        })
        .collect();
    assert_eq!(texts.len(), 2);
    assert_eq!(texts[1], "hello@example.com");
    s.run(1350);
    assert!(s.bounds("clip-c4").intersects(&s.bounds("copied")));
    s.run(100);
    assert!(s.find("copied").is_none());
}

#[test]
fn links_mail_and_paths_open_without_copying() {
    let mut s = stage();
    for (row, open, url) in [
        (
            "clip-c1",
            "open-c1",
            "https://vuejs.org/guide/extras/animation.html",
        ),
        ("clip-c4", "open-c4", "mailto:hello@example.com"),
        (
            "clip-c5",
            "open-c5",
            r"file:///C:\Users\me\Pictures\封面终稿.png",
        ),
    ] {
        tap(&mut s, row, open);
        assert_eq!(s.sent(), [Command::OpenUrl(url.into())]);
    }
    let at = s.center("clip-c3");
    s.point_to(at);
    s.run(32);
    assert!(s.find("delete-c3").is_some() && s.find("open-c3").is_none());
}

#[test]
fn pins_go_first_and_come_back() {
    let mut s = stage();
    tap(&mut s, "clip-c6", "pin-c6");
    s.settle();
    assert_eq!(history(&mut s), ["c6", "c2", "c1", "c3", "c4", "c5"]);
    let first = s.bounds("clip-c2").top();
    assert_eq!(s.bounds("clip-c6").top(), first);
    tap(&mut s, "clip-c6", "pin-c6");
    s.settle();
    assert_eq!(history(&mut s), ["c2", "c1", "c3", "c4", "c5", "c6"]);
    assert!(!s.sent().iter().any(|c| matches!(c, Command::Copy(_))));
}

#[test]
fn newest_copies_come_first_across_then_down() {
    let mut s = stage();
    let mut spots = Vec::new();
    for text in ["甲", "乙", "丙"] {
        s.data(|store, cx| store.receive(Event::Clipboard(Clip::Text(text.into())), cx));
        s.settle();
    }
    for id in history(&mut s) {
        let name = Box::leak(format!("clip-{id}").into_boxed_str());
        let at = s.bounds(name);
        spots.push((at.top(), at.left()));
    }
    assert!(spots.is_sorted(), "{spots:?}");
}

#[test]
fn deleting_quickly_under_a_still_mouse_takes_one_each() {
    let mut s = stage();
    let at = s.center("clip-c1");
    s.point_to(at);
    s.run(32);
    let cross = s.center("delete-c1");
    for left in (3..6).rev() {
        s.click(cross);
        s.click(cross);
        s.settle();
        assert_eq!(history(&mut s).len(), left);
    }
    assert!(!s.sent().iter().any(|c| matches!(c, Command::Copy(_))));
}

#[test]
fn deleting_takes_one_off_the_clipboard_and_clearing_empties_it() {
    let mut s = stage();
    fill(&mut s, vec!["一条".into()]);
    tap(&mut s, "clip-0", "delete-0");
    assert!(s.sent().contains(&Command::Uncopy("一条".into())));
    s.settle();
    assert!(s.find("clip-0").is_none() && s.find("clear").is_none());
    assert!(!s.wants_frame());

    let mut s = stage();
    press(&mut s, "clear");
    assert!(s.sent().contains(&Command::Copy(String::new())));
    s.settle();
    assert_eq!(spots(&mut s), [None; 6]);
    s.data(|store, cx| store.receive(Event::Clipboard(Clip::Text("又一条".into())), cx));
    s.settle();
    assert!(s.find("clear").is_some());
}

#[test]
fn typing_filters_and_enter_does_nothing_else() {
    let mut s = stage();
    focus_search(&mut s);
    s.write("EXAMPLE");
    s.settle();
    assert_eq!(
        spots(&mut s).map(|spot| spot.is_some()),
        [false, false, false, true, false, false]
    );
    assert!(s.find("clear").is_none());
    s.sent();
    s.keys("enter");
    assert_eq!(s.sent(), []);
    s.write("没有的");
    s.settle();
    assert_eq!(spots(&mut s), [None; 6]);
    for _ in 0..10 {
        s.keys("backspace");
    }
    s.settle();
    assert_eq!(history(&mut s).len(), 6);
    assert!(s.find("clear").is_some());
}

#[test]
fn search_is_kept_after_closing() {
    let mut s = stage();
    focus_search(&mut s);
    s.write("评审");
    s.keys("escape escape");
    s.settle();
    s.open(Page::Clipboard);
    assert_eq!(history(&mut s), ["c3"]);
    assert!(s.find("clip-c3").is_some() && s.find("clip-c1").is_none());
    focus_search(&mut s);
    s.keys("backspace backspace");
    s.settle();
    assert_eq!(history(&mut s).len(), 6);
}

#[test]
fn searching_from_far_below_comes_back_up() {
    let mut s = stage();
    fill(&mut s, (0..100).map(|i| format!("第 {i} 条")).collect());
    focus_search(&mut s);
    let at = s.center("clipboard");
    s.wheel(at, 60.0);
    s.settle();
    assert!(s.find("clip-0").is_none());
    s.write("第");
    s.settle();
    assert_eq!(history(&mut s).len(), 100);
    let top = s.bounds("clipboard").top();
    assert_eq!(s.bounds("clip-0").top(), top + px(36.0));
}

#[test]
fn escape_works_whatever_was_clicked_last() {
    let mut s = stage();
    press(&mut s, "clip-c3");
    s.settle();
    escapes(&mut s);

    let mut s = stage();
    tap(&mut s, "clip-c1", "delete-c1");
    s.settle();
    escapes(&mut s);

    let mut s = stage();
    press(&mut s, "clear");
    s.settle();
    escapes(&mut s);

    let mut s = stage();
    fill(&mut s, (0..100).map(|i| format!("第 {i} 条")).collect());
    press(&mut s, "clip-0");
    let at = s.center("clipboard");
    s.wheel(at, 60.0);
    s.settle();
    assert!(s.find("clip-0").is_none());
    escapes(&mut s);
}

#[test]
fn reading_by_hand_when_recording_is_off() {
    let mut s = stage();
    assert!(s.find("read").is_none());
    s.data(|store, cx| {
        store.act(cx, |model, _, out| {
            model.change(|to| to.diagnostics.clipboard_poll = false, out);
        });
    });
    s.settle();
    s.sent();
    press(&mut s, "read");
    assert_eq!(s.sent(), [Command::ReadClipboard]);
    fill(&mut s, Vec::new());
    assert!(s.find("read").is_none());
    press(&mut s, "read-first");
    assert_eq!(s.sent(), [Command::ReadClipboard]);
}

#[test]
fn a_hundred_scroll_to_the_end_and_few_are_built() {
    let mut s = stage();
    fill(&mut s, (0..100).map(|i| format!("第 {i} 条")).collect());
    let names: Vec<&str> = (0..100).map(|i| &*format!("clip-{i}").leak()).collect();
    let built = |s: &mut Stage| names.iter().filter(|name| s.find(name).is_some()).count();
    assert!(built(&mut s) <= 14);
    let at = s.center("clipboard");
    for _ in 0..30 {
        s.wheel(at, 9.0);
        s.run(16);
    }
    s.settle();
    assert!(built(&mut s) <= 14);
    assert_eq!(s.bounds("clip-99").bottom(), s.bounds("clipboard").bottom());
    assert!(!s.wants_frame());

    press(&mut s, "clip-99");
    s.run(64);
    assert!(s.find("copied").is_some());
}

#[test]
fn huge_and_odd_texts_take_one_line() {
    let mut s = stage();
    let page = s.bounds("clipboard");
    let huge = "很长的一段\n\t文字 ".repeat(400_000);
    fill(
        &mut s,
        vec![
            huge.clone(),
            "\n\n  \n".into(),
            "第一行\r\n第二行".into(),
            "👨‍👩‍👧‍👦".repeat(200),
            "a".repeat(5000),
            "\u{202e}反向\u{0}".into(),
        ],
    );
    for i in 0..6 {
        let row = s.bounds(format!("clip-{i}").leak());
        assert_eq!(row.size.height, px(36.0));
        assert!(row.right() <= page.right());
    }
    let start = Instant::now();
    s.run(480);
    assert!(start.elapsed().as_secs() < 5);
    press(&mut s, "clip-0");
    assert!(s.sent().contains(&Command::Copy(huge)));
}

#[test]
fn times_move_on_while_open() {
    let mut s = stage();
    fill(&mut s, vec!["刚来的".into()]);
    s.away();
    s.settle();
    let first = s.shot().unwrap();
    s.run(121_000);
    assert!(first != s.shot().unwrap());
    assert!(!s.wants_frame());
}

#[test]
fn every_state_rests() {
    let mut s = stage();
    assert!(!s.wants_frame());
    for row in ["clip-c2", "clip-c4"] {
        let at = s.center(row);
        s.point_to(at);
        s.run(5000);
        assert!(!s.wants_frame(), "{row}");
    }
    fill(&mut s, Vec::new());
    assert!(!s.wants_frame());
}
