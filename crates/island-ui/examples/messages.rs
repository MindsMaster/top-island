use island_core::NotificationItem;
use island_state::{Event, Page};
use island_ui::headless::{draw, film, Stage, Step};

const LONG: [&str; 2] = [
    "把旧版本存档迁移到新的分块格式并逐个校验损坏的条目然后重新生成索引文件再清理临时目录",
    "src/modules/notifications/providers/windows/ToastActivationService.ts",
];

const STATES: [Step; 17] = [
    ("胶囊 微信", |s| {
        come(s, 1, "微信", "林然", "球拍我带两支，你直接过来就行", "lin");
        s.settle();
    }),
    ("胶囊 悬停", |s| {
        come(
            s,
            1,
            "Outlook",
            "下周的排期",
            "评审改到周四上午，其他不变",
            "mail",
        );
        hover(s, "pill");
    }),
    ("胶囊 很长", |s| {
        come(s, 1, "微信", LONG[0], LONG[1], "lin");
        s.settle();
    }),
    ("胶囊 很长悬停", |s| {
        come(s, 1, "微信", LONG[0], LONG[1], "lin");
        hover(s, "pill");
    }),
    ("胶囊 没有图", |s| {
        come(s, 1, "Slack", "发布频道", "候选包已上传 🎉👍🏽", "");
        s.settle();
    }),
    ("胶囊 没有正文", |s| {
        come(s, 1, "Steam", "", "", "");
        s.settle();
    }),
    ("胶囊 隐藏内容", |s| {
        hide(s);
        come(s, 1, "微信", "林然", "球拍我带两支", "lin");
        s.settle();
    }),
    ("胶囊 隐藏内容没有图", |s| {
        hide(s);
        come(s, 1, "微信", "技术美术小组", "球拍我带两支", "");
        s.settle();
    }),
    ("平时", |s| s.open(Page::Messages)),
    ("停在一条上", |s| {
        s.open(Page::Messages);
        let row = s.bounds("messages").origin + gpui::point(gpui::px(90.0), gpui::px(69.0));
        s.point_to(row);
        s.run(300);
    }),
    ("很长", |s| {
        s.open(Page::Messages);
        come(s, 1, "微信", LONG[0], LONG[1], "lin");
        come(
            s,
            2,
            "Microsoft.WindowsTerminal_8wekyb3d8bbwe!App",
            LONG[1],
            LONG[0],
            "",
        );
        come(
            s,
            3,
            "Slack",
            "发布频道 🎉",
            "第一行\n第二行 👍🏽  ありがとう 안녕하세요",
            "",
        );
        s.settle();
    }),
    ("很多", |s| {
        s.open(Page::Messages);
        many(s, 40);
        s.settle();
    }),
    ("很多滚到中间", |s| {
        s.open(Page::Messages);
        many(s, 40);
        s.settle();
        let at = s.center("messages");
        s.wheel(at, 20.0);
        s.settle();
    }),
    ("很多滚到底", |s| {
        s.open(Page::Messages);
        many(s, 40);
        s.settle();
        let at = s.center("messages");
        s.wheel(at, 400.0);
        s.settle();
    }),
    ("一条", |s| {
        s.open(Page::Messages);
        s.data(|store, cx| {
            store.act(cx, |model, _, _| model.notices.items.truncate(1));
        });
        s.settle();
    }),
    ("空", |s| {
        s.open(Page::Messages);
        clear(s);
        s.settle();
    }),
    ("未开启", |s| {
        s.open(Page::Messages);
        clear(s);
        s.data(|store, cx| {
            store.act(cx, |model, _, out| {
                model.change(|all| all.notifications.enabled = false, out);
            });
        });
        s.settle();
    }),
];

const MOTIONS: [Step; 11] = [
    ("弹出", |s| {
        come(s, 1, "微信", "林然", "球拍我带两支", "lin");
    }),
    ("连来 换人", |s| {
        come(s, 1, "微信", "林然", "好", "lin");
        s.settle();
        come(
            s,
            2,
            "Outlook",
            "下周的排期",
            "评审改到周四上午，其他不变",
            "mail",
        );
    }),
    ("连来 变窄", |s| {
        come(
            s,
            1,
            "Outlook",
            "下周的排期",
            "评审改到周四上午，其他不变",
            "mail",
        );
        s.settle();
        come(s, 2, "微信", "林然", "好", "lin");
    }),
    ("连来 同一人", |s| {
        come(s, 1, "微信", "林然", "好", "lin");
        s.settle();
        come(s, 2, "微信", "林然", "球拍我带两支，你直接过来就行", "lin");
    }),
    ("连来 打断", |s| {
        come(s, 1, "微信", "林然", "好", "lin");
        s.settle();
        come(
            s,
            2,
            "Outlook",
            "下周的排期",
            "评审改到周四上午，其他不变",
            "mail",
        );
        s.run(96);
        come(s, 3, "钉钉", "美术组", "第三章的背景图换了一版", "team");
    }),
    ("悬停", |s| {
        come(s, 1, "微信", "林然", "球拍我带两支", "lin");
        s.settle();
        let at = s.center("pill");
        s.point_to(at);
        s.run(100);
    }),
    ("移开", |s| {
        come(s, 1, "微信", "林然", "球拍我带两支", "lin");
        hover(s, "pill");
        s.away();
    }),
    ("头像飞回胶囊", |s| {
        s.open(Page::Messages);
        come(s, 1, "微信", "林然", "球拍我带两支", "lin");
        s.settle();
        s.keys("escape");
    }),
    ("来新消息", |s| {
        s.open(Page::Messages);
        come(
            s,
            1,
            "Outlook",
            "下周的排期",
            "评审改到周四上午，其他不变",
            "mail",
        );
    }),
    ("删除", |s| {
        s.open(Page::Messages);
        let at = s.bounds("messages").top_right() + gpui::point(gpui::px(-20.0), gpui::px(23.0));
        s.point_to(at);
        s.run(300);
        s.click(at);
    }),
    ("清空", |s| {
        s.open(Page::Messages);
        let at = s.center("messages");
        s.wheel(at, 100.0);
        s.settle();
        let at = s.center("clear");
        s.click(at);
    }),
];

fn come(s: &mut Stage, id: i64, app: &str, title: &str, body: &str, image: &str) {
    let item = NotificationItem {
        id,
        app: app.into(),
        title: title.into(),
        body: body.into(),
        image: image.into(),
        ..NotificationItem::default()
    };
    send(s, vec![item]);
}

fn many(s: &mut Stage, count: i64) {
    let list = (0..count).map(|i| {
        let (app, title, body, image) = [
            ("微信", "林然", "晚上还打球吗？", "lin"),
            ("Outlook", "构建已完成", "1.2.1 候选包可以下载了", "mail"),
            ("钉钉", "美术组", "第三章的背景图换了一版", ""),
        ][i as usize % 3];
        NotificationItem {
            id: 200 + i,
            app: app.into(),
            title: title.into(),
            body: body.into(),
            image: image.into(),
            arrival: -i * 47 * 60_000,
            ..NotificationItem::default()
        }
    });
    let list = list.collect();
    send(s, list);
}

/// arrival 此时填的是离现在多久
fn send(s: &mut Stage, mut list: Vec<NotificationItem>) {
    s.data(|store, cx| {
        let now = store.ms(cx);
        for item in &mut list {
            item.arrival += now;
        }
        store.receive(Event::Notifications(list), cx);
    });
}

fn hide(s: &mut Stage) {
    s.data(|store, cx| {
        store.act(cx, |model, _, out| {
            model.change(|all| all.notifications.privacy.enabled = true, out);
        });
    });
}

fn clear(s: &mut Stage) {
    s.data(|store, cx| store.act(cx, |model, _, out| model.notices.clear(out)));
}

fn hover(s: &mut Stage, name: &'static str) {
    let at = s.center(name);
    s.point_to(at);
    s.settle();
}

fn main() -> gpui::Result<()> {
    draw("messages", &STATES)?;
    film("messages", &MOTIONS)
}
