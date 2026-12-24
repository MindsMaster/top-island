use std::path::PathBuf;

use island_state::message::{Display, IntegrationStatus as Status, Section, Update, WechatKey};
use island_state::settings::Grant;
use island_state::{Command, Event};
use island_ui::headless::SettingsStage as Stage;
use island_ui::{Lang, Look, Settings};

type Step = (&'static str, Section, fn(&mut Stage));

const STATES: [Step; 38] = [
    ("通用", Section::General, |_| {}),
    ("外观", Section::Appearance, |_| {}),
    ("外观 打开选项", Section::Appearance, |s| {
        s.press("display")
    }),
    ("外观 只有一块屏", Section::Appearance, |s| {
        s.give(Event::Displays(vec![]))
    }),
    ("外观 两块同名屏", Section::Appearance, |s| {
        let same = |n: u8| Display {
            id: format!(r"\\.\DISPLAY{n}"),
            label: "DELL U2723QE".into(),
            primary: n == 1,
        };
        s.give(Event::Displays(vec![same(1), same(2)]));
        s.press("display");
    }),
    ("天气", Section::Weather, |_| {}),
    ("天气 搜索中", Section::Weather, |s| search(s, "京")),
    ("天气 搜到", Section::Weather, |s| {
        search(s, "京");
        s.cities("京", &[["r9", "北京", "北京市", "中国"]]);
    }),
    ("天气 没找到", Section::Weather, |s| {
        search(s, "月球");
        s.cities("月球", &[]);
    }),
    ("天气 搜索失败", Section::Weather, |s| {
        search(s, "京");
        fail(
            s,
            Command::SearchCity("京".into(), Lang::Zh),
            "error.network",
        );
        fail(
            s,
            Command::SearchCity("京".into(), Lang::En),
            "error.network",
        );
    }),
    ("天气 满五个且名字很长", Section::Weather, |s| {
        s.data(|store, cx| {
            store.act(cx, |model, _, out| {
                model.change(
                    |s| {
                        for (i, name) in ["兰韦尔普尔古因吉尔戈格里惠尔恩德罗布尔", "东京", "巴黎"]
                            .into_iter()
                            .enumerate()
                        {
                            let mut city = s.weather.cities[1].clone();
                            city.id = format!("x{i}");
                            city.name = name.into();
                            city.admin = "威尔士 格温内思郡 安格尔西岛".into();
                            s.weather.cities.push(city);
                        }
                    },
                    out,
                )
            });
        });
    }),
    ("音乐", Section::Music, |_| {}),
    ("音乐 需要授权", Section::Music, stuck),
    ("音乐 等待授权", Section::Music, |s| {
        stuck(s);
        s.settle();
        s.press("ask-kugou");
    }),
    ("音乐 已授权", Section::Music, |s| {
        stuck(s);
        s.settle();
        s.press("ask-kugou");
        s.give(Event::Grant("kugou".into(), Grant::Granted));
    }),
    ("音乐 取消授权", Section::Music, |s| {
        stuck(s);
        s.settle();
        s.press("ask-kugou");
        s.give(Event::Grant("kugou".into(), Grant::Cancelled));
    }),
    ("音乐 组件出错", Section::Music, |s| {
        s.players([Status::Failed, Status::Conflict, Status::Unsupported]);
    }),
    ("Agents 还没连接", Section::Agents, |_| {}),
    ("Agents 等待连接", Section::Agents, |s| {
        s.press("copy");
        s.run(2000);
    }),
    ("Agents 复制失败", Section::Agents, |s| {
        s.press("copy");
        fail(s, Command::CopyAgentPrompt, "error.io");
        s.run(300);
        s.away();
    }),
    ("Agents 刚连接上", Section::Agents, |s| {
        s.press("copy");
        s.tools(&[("Codex", true)]);
    }),
    ("Agents 已连接", Section::Agents, both),
    ("Agents 有一个没在运行", Section::Agents, |s| {
        both(s);
        s.tools(&[("Codex", false), ("Claude Code", true)]);
    }),
    ("Agents 再添加一个", Section::Agents, |s| {
        both(s);
        s.press("copy-more");
        s.away();
    }),
    ("通知", Section::Messages, |_| {}),
    ("通知 隐藏内容", Section::Messages, |s| {
        s.press("privacy");
        s.settle();
        let at = s.center("page-messages");
        s.wheel(at, 20.0);
    }),
    ("通知 开关说明", Section::Messages, |s| {
        let at = s.center("suppress-banner");
        s.point_to(at);
    }),
    ("通知 微信说明", Section::Messages, |s| {
        let at = s.center("wechat-key");
        s.point_to(at);
    }),
    ("通知 关闭", Section::Messages, |s| s.press("notify")),
    ("微信 正在获取", Section::Messages, |s| {
        s.give(Event::WechatKey(WechatKey::Working));
    }),
    ("微信 获取失败", Section::Messages, |s| {
        s.give(Event::WechatKey(WechatKey::Failed("recover-failed".into())));
    }),
    ("微信 没登录", Section::Messages, |s| {
        s.give(Event::WechatKey(WechatKey::Failed("no-account".into())));
    }),
    ("高级", Section::Diagnostics, |_| {}),
    ("高级 清除前确认", Section::Diagnostics, |s| {
        s.press("reset")
    }),
    ("高级 清除失败", Section::Diagnostics, |s| {
        s.press("reset");
        s.settle();
        s.press("reset-confirm");
        fail(s, Command::ClearStore, "error.io");
        s.away();
    }),
    ("关于", Section::About, |s| {
        s.give(Event::Update(Update::Latest))
    }),
    ("关于 检查中", Section::About, |s| {
        s.give(Event::Update(Update::Checking))
    }),
    ("关于 新版本已下载", Section::About, |s| {
        s.give(Event::Update(Update::Ready("0.0.5".into())));
    }),
];

const MOTIONS: [Step; 10] = [
    ("开窗", Section::General, |s| {
        let store = s.store.clone();
        s.change(|view, window, cx| *view = Settings::new(store, None, window, cx));
    }),
    ("换页", Section::General, |s| s.press("nav-agents")),
    ("折叠", Section::Messages, |s| s.press("notify")),
    ("展开", Section::Messages, |s| s.press("privacy")),
    ("下拉", Section::Appearance, |s| s.press("display")),
    ("复制提示词", Section::Agents, |s| s.press("copy")),
    ("连接上", Section::Agents, |s| {
        s.press("copy");
        s.run(1700);
        s.tools(&[("Codex", true)]);
    }),
    ("进列表", Section::Agents, |s| {
        s.tools(&[("Codex", true)]);
        s.run(2300);
    }),
    ("加城市", Section::Weather, |s| {
        search(s, "京");
        s.cities("京", &[["r9", "北京", "北京市", "中国"]]);
        s.settle();
        s.press("found-r9");
    }),
    ("关窗", Section::General, |s| {
        s.keys("escape");
        s.run(16);
    }),
];

fn search(s: &mut Stage, text: &str) {
    s.press("add-city");
    s.write(text);
    s.settle();
}

fn fail(s: &mut Stage, command: Command, code: &str) {
    s.give(Event::Failed(command, code.into()));
}

fn stuck(s: &mut Stage) {
    // 头几次算作界面自己查的
    for _ in 0..3 {
        s.players([Status::Connected, Status::NoPermission, Status::Connected]);
    }
}

fn both(s: &mut Stage) {
    s.tools(&[("Codex", true)]);
    s.run(3000);
    s.tools(&[("Codex", true), ("Claude Code", true)]);
    s.settle();
}

fn main() -> gpui::Result<()> {
    let mut args = std::env::args().skip(1);
    let out = PathBuf::from(args.next().unwrap_or("target/shots".into()));
    let only = args.next().unwrap_or_default();
    std::fs::create_dir_all(&out)?;
    for (name, lang, light) in [
        ("深色", Lang::Zh, false),
        ("浅色", Lang::Zh, true),
        ("英文", Lang::En, false),
    ] {
        for (state, section, step) in STATES {
            let name = format!("settings-{state}-{name}");
            if name.contains(&only) {
                let mut stage = Stage::full(Look { lang, light }, 2.0, section)?;
                step(&mut stage);
                stage.run(700);
                stage.save(out.join(format!("{name}.png")))?;
            }
        }
    }
    for (state, section, step) in MOTIONS {
        let name = format!("settings-动画-{state}");
        if name.contains(&only) {
            let look = Look {
                lang: Lang::Zh,
                light: false,
            };
            let mut stage = Stage::full(look, 2.0, section)?;
            step(&mut stage);
            for frame in 0..10 {
                if stage.cx.windows().is_empty() {
                    break;
                }
                stage.save(out.join(format!("{name}-{:03}ms.png", frame * 32)))?;
                stage.run(32);
            }
        }
    }
    Ok(())
}
