use gpui::{point, px, Pixels, Point};
use island_core::settings::NotificationsPrivacy;
use island_core::NotificationItem;
use island_state::{Command, Event, Mode, Page};
use island_ui::headless::Stage;
use island_ui::{Lang, Look};

const DARK: Look = Look {
    lang: Lang::Zh,
    light: false,
};

fn full() -> Stage {
    Stage::full(DARK, 1.0).unwrap()
}

fn page() -> Stage {
    let mut s = full();
    s.open(Page::Messages);
    s.sent();
    s
}

fn item(id: i64, title: &str, body: &str) -> NotificationItem {
    NotificationItem {
        id,
        aumid: "app".into(),
        app: "微信".into(),
        title: title.into(),
        body: body.into(),
        launch: format!("open-{id}"),
        ..NotificationItem::default()
    }
}

fn come(s: &mut Stage, mut list: Vec<NotificationItem>) {
    s.data(|store, cx| {
        for item in &mut list {
            item.arrival = store.ms(cx) + item.id;
        }
        store.receive(Event::Notifications(list), cx);
    });
}

fn many(s: &mut Stage, count: i64) {
    let list = (1000..1000 + count).map(|i| item(i, &format!("第 {i} 条"), "正文"));
    come(s, list.collect());
    s.settle();
}

fn titles(s: &mut Stage) -> Vec<String> {
    s.data(|store, _| {
        let items = store.model.notices.items.iter();
        items.map(|n| n.title().to_string()).collect()
    })
}

fn popped(s: &mut Stage) -> bool {
    s.data(|store, _| store.model.notices.popup.is_some())
}

fn opened(s: &mut Stage) -> Vec<String> {
    let sent = s.sent().into_iter().filter_map(|c| match c {
        Command::Activate { launch, .. } => Some(launch),
        _ => None,
    });
    sent.collect()
}

/// 第几行的行尾
fn tail(s: &mut Stage, row: f32) -> Point<Pixels> {
    s.bounds("messages").top_right() + point(px(-20.0), px(23.0 + 46.0 * row))
}

#[test]
fn row_opens_its_app() {
    let mut s = page();
    let at = s.bounds("messages").origin + point(px(200.0), px(69.0));
    s.click(at);
    s.settle();
    assert_eq!(opened(&mut s), ["open-102"]);
    assert_eq!(titles(&mut s).len(), 4);
}

#[test]
fn delete_removes_only_that_row() {
    let mut s = page();
    let at = tail(&mut s, 1.0);
    s.click(at);
    s.settle();
    assert_eq!(titles(&mut s), ["林然", "美术组", "林然"]);
    let sent = s.sent();
    assert!(
        matches!(&sent[..], [Command::Store("notificationHistory", list)]
        if list.as_array().is_some_and(|l| l.len() == 3))
    );
    assert!(!s.wants_frame());
}

#[test]
fn repeated_delete_never_opens_an_app() {
    let mut s = page();
    many(&mut s, 20);
    s.sent();
    let at = tail(&mut s, 0.0);
    for wait in [0, 32, 64, 96, 160, 240, 400, 0, 16, 600] {
        s.click(at);
        s.run(wait);
    }
    s.settle();
    assert_eq!(opened(&mut s), [""; 0]);
    let left = titles(&mut s).len();
    assert!((14..=20).contains(&left), "{left}");
}

#[test]
fn clear_empties_the_list_and_new_ones_still_show() {
    let mut s = page();
    let at = s.center("messages");
    s.wheel(at, 100.0);
    s.settle();
    let clear = s.center("clear");
    s.click(clear);
    s.run(48);
    s.click(clear);
    s.settle();
    assert!(titles(&mut s).is_empty());
    assert!(!s.wants_frame());

    come(&mut s, vec![item(1, "林然", "在吗")]);
    s.settle();
    let row = s.bounds("messages").origin + point(px(200.0), px(23.0));
    s.click(row);
    s.settle();
    assert_eq!(opened(&mut s), ["open-1"]);
}

#[test]
fn wheel_reaches_the_end() {
    let mut s = page();
    many(&mut s, 100);
    assert_eq!(titles(&mut s).len(), 100);
    let view = s.bounds("messages");
    assert!(s.bounds("clear").top() > view.bottom());
    for _ in 0..80 {
        s.wheel(view.center(), 3.0);
        s.run(16);
    }
    s.settle();
    let clear = s.bounds("clear");
    assert!(clear.top() > view.top() && clear.center().y < view.bottom());
    assert_eq!(s.island(|i| i.page()), Page::Messages);
    assert!(!s.wants_frame());
}

#[test]
fn odd_content_keeps_the_row_height() {
    let mut s = page();
    let long = "👩‍👩‍👧‍👦很长很长".repeat(400);
    come(
        &mut s,
        vec![
            item(1, "", ""),
            item(2, &long, &long),
            item(3, "一行\n两行", "\n\n一\r\n二\t三\u{200b}"),
            NotificationItem {
                id: 4,
                app: long.clone(),
                ..NotificationItem::default()
            },
        ],
    );
    s.settle();
    let view = s.bounds("messages");
    for row in 0..4 {
        let at = tail(&mut s, row as f32);
        assert!(view.contains(&at));
        s.point_to(at);
        s.run(900);
    }
    s.away();
    s.settle();
    assert!(!s.wants_frame());
}

#[test]
fn turning_on_from_the_page() {
    let mut s = Stage::new(DARK, 1.0).unwrap();
    s.open(Page::Messages);
    s.sent();
    let at = s.center("turn-on");
    s.click(at);
    s.settle();
    let on = |c: &Command| matches!(c, Command::SaveSettings(all) if all.notifications.enabled);
    assert!(s.sent().iter().any(on));
    assert!(s.find("turn-on").is_none());
    assert!(!s.wants_frame());
}

#[test]
fn popup_stays_five_seconds_and_waits_under_the_pointer() {
    let mut s = full();
    come(&mut s, vec![item(1, "林然", "在吗")]);
    s.run(4800);
    assert!(popped(&mut s));
    let at = s.center("pill");
    s.point_to(at);
    s.run(8000);
    assert!(popped(&mut s));
    s.away();
    s.run(1800);
    assert!(popped(&mut s));
    s.run(400);
    assert!(!popped(&mut s));
    s.settle();
    assert!(!s.wants_frame());
}

#[test]
fn popup_click_opens_the_app_without_opening_the_island() {
    let mut s = full();
    come(&mut s, vec![item(1, "林然", "在吗")]);
    s.settle();
    s.sent();
    let at = s.center("pill");
    s.click(at);
    s.click(at);
    assert_eq!(opened(&mut s), ["open-1"]);
    assert!(!popped(&mut s));
}

#[test]
fn close_button_stays_outside_the_popup() {
    for (title, body) in [
        ("林然", "好"),
        ("很长".repeat(30).as_str(), "长".repeat(90).as_str()),
    ] {
        let mut s = full();
        come(&mut s, vec![item(1, title, body)]);
        s.settle();
        s.sent();
        let rest = s.bounds("pill");
        s.point_to(rest.center());
        s.settle();
        let wide = s.bounds("pill");
        assert_eq!(wide.size.width, rest.size.width + px(72.0));
        let close = s.bounds("close");
        assert!(close.left() >= rest.right() && close.right() < wide.right());
        s.click(close.center());
        s.settle();
        assert!(!popped(&mut s));
        assert_eq!(opened(&mut s), [""; 0]);
        assert_eq!(s.island(|i| i.mode()), Mode::Quick);
    }
}

#[test]
fn popups_in_a_row_never_jump() {
    let mut s = full();
    come(&mut s, vec![item(1, "林然", "好")]);
    s.settle();
    let mut last = s.bounds("words").left() - s.bounds("pill").left();
    assert_eq!(last, px(42.0));
    for (id, body) in [
        (2, "球拍我带两支，你直接过来就行"),
        (3, "嗯"),
        (4, "九点见，别迟到"),
    ] {
        come(&mut s, vec![item(id, "林然", body)]);
        for _ in 0..5 {
            s.run(16);
            let at = s.bounds("words").left() - s.bounds("pill").left();
            assert!((at - last).abs() < px(6.0), "{id} {last:?} {at:?}");
            last = at;
        }
    }
    s.settle();
    assert!(popped(&mut s));
    assert!(!s.wants_frame());
}

#[test]
fn a_burst_ends_on_the_newest() {
    let mut s = full();
    for id in 1..60 {
        come(
            &mut s,
            vec![item(id, "林然", &"长".repeat(id as usize % 30))],
        );
        s.run(if id % 3 == 0 { 0 } else { 16 });
    }
    s.settle();
    let key = s.data(|store, _| store.model.notices.popup.as_ref().map(|n| n.item.id));
    assert_eq!(key, Some(59));
    assert!(!s.wants_frame());
}

#[test]
fn hidden_content_keeps_its_size() {
    let mut s = full();
    let widths = ["短", "很长很长很长很长很长很长"].map(|body| {
        s.data(|store, cx| {
            store.act(cx, |model, _, out| {
                model.change(
                    |all| {
                        all.notifications.privacy = NotificationsPrivacy {
                            enabled: true,
                            ..NotificationsPrivacy::default()
                        }
                    },
                    out,
                );
            });
        });
        come(&mut s, vec![item(body.len() as i64, "林然", body)]);
        s.settle();
        s.bounds("pill").size.width
    });
    assert_eq!(widths[0], widths[1]);
}

#[test]
fn clear_button_keeps_its_whole_ring() {
    let mut s = page();
    s.keys("shift-tab");
    s.settle();
    let shot = s.shot().unwrap();
    let at = s.bounds("clear");
    let edge = |x: Pixels| f32::from(x).round() as u32;
    let row = |y: u32| -> Vec<_> {
        let columns = edge(at.left())..edge(at.right());
        columns.map(|x| *shot.get_pixel(x, y)).collect()
    };
    let top = row(edge(at.top()));
    assert!(top != row(edge(at.top()) + 4));
    assert!(top == row(edge(at.bottom()) - 1));
}

#[test]
fn tab_walks_past_the_visible_rows() {
    let mut s = page();
    many(&mut s, 12);
    s.sent();
    let view = s.bounds("messages");
    let row = view.origin + point(px(200.0), px(23.0));
    s.click(row);
    s.away();
    s.settle();
    let newest = opened(&mut s);
    assert_eq!(newest, ["open-1011"]);
    // 每行两站 行和删除
    for _ in 0..14 {
        s.keys("tab");
        s.settle();
    }
    s.keys("enter");
    s.settle();
    assert_eq!(opened(&mut s), ["open-1004"]);
}

#[test]
fn close_never_opens_the_app_while_a_new_message_widens_it() {
    let mut s = full();
    come(&mut s, vec![item(1, "林然", "好")]);
    s.settle();
    let at = s.center("pill");
    s.point_to(at);
    s.settle();
    s.sent();
    come(&mut s, vec![item(2, "林然", "好的")]);
    s.run(32);
    assert!(s.island(|i| i.moving()));
    let close = s.center("close");
    s.click(close);
    assert!(!popped(&mut s));
    assert_eq!(opened(&mut s), [""; 0]);
}
