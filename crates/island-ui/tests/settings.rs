use gpui::{point, px, Pixels};
use island_core::settings::{AgentAccess, LangPref, Theme};
use island_core::AppSettings;
use island_state::message::{Display, IntegrationStatus as Status, Section, Update, WechatKey};
use island_state::settings::Grant;
use island_state::{Command, Event};
use island_ui::headless::SettingsStage as Stage;
use island_ui::{Lang, Look};

const DARK: Look = Look {
    lang: Lang::Zh,
    light: false,
};

fn open(section: Section) -> Stage {
    Stage::full(DARK, 1.0, section).unwrap()
}

fn settings(s: &mut Stage) -> AppSettings {
    s.data(|store, _| store.model.settings.clone())
}

fn saved(s: &mut Stage) -> AppSettings {
    let last = s.sent().into_iter().rev().find_map(|c| match c {
        Command::SaveSettings(next) => Some(*next),
        _ => None,
    });
    last.expect("没有存设置")
}

fn cities(s: &mut Stage) -> String {
    let settings = settings(s);
    let names = settings.weather.cities.iter().map(|c| c.name.as_str());
    names.collect::<Vec<_>>().join(" ")
}

fn press(s: &mut Stage, name: &'static str) {
    s.press(name);
    s.settle();
}

fn gone(s: &Stage) -> bool {
    s.cx.windows().is_empty()
}

const SECTIONS: [(Section, &str); 8] = [
    (Section::General, "nav-general"),
    (Section::Appearance, "nav-appearance"),
    (Section::Weather, "nav-weather"),
    (Section::Music, "nav-music"),
    (Section::Agents, "nav-agents"),
    (Section::Messages, "nav-messages"),
    (Section::Diagnostics, "nav-diag"),
    (Section::About, "nav-about"),
];

#[test]
fn every_section_opens_and_rests() {
    let mut s = Stage::new(DARK, 1.0, None, AppSettings::default()).unwrap();
    for (section, name) in SECTIONS {
        press(&mut s, name);
        assert_eq!(s.data(|store, _| store.model.setup.section), section);
        s.point_to(point(px(300.0), px(410.0)));
        s.settle();
        assert!(!s.wants_frame(), "{name} 静止时还在要帧");
    }
}

#[test]
fn flipping_through_sections_fast_lands_on_the_last() {
    let mut s = open(Section::General);
    for _ in 0..3 {
        for (_, name) in SECTIONS {
            s.press(name);
            s.run(16);
        }
    }
    s.settle();
    assert!(s.find("update").is_some() && s.find("auto-launch").is_none());
    assert!(!s.wants_frame());
}

#[test]
fn switches_save_what_they_show() {
    let mut s = open(Section::General);
    press(&mut s, "auto-launch");
    assert!(!saved(&mut s).auto_launch);
    press(&mut s, "clipboard-poll");
    assert!(!saved(&mut s).diagnostics.clipboard_poll);
    press(&mut s, "lang-2");
    assert_eq!(saved(&mut s).lang, LangPref::EnUs);
    press(&mut s, "nav-music");
    s.sent();
    press(&mut s, "music-poll");
    assert!(!saved(&mut s).diagnostics.music_poll);
    press(&mut s, "qqmusic");
    assert!(!saved(&mut s).music.qqmusic_bridge);
    press(&mut s, "nav-diag");
    press(&mut s, "dev-overlay");
    assert!(saved(&mut s).diagnostics.dev_overlay);
}

#[test]
fn rapid_switching_keeps_the_last_state() {
    let mut s = open(Section::General);
    let at = s.center("auto-launch");
    for _ in 0..7 {
        s.click(at);
        s.run(16);
    }
    s.settle();
    assert!(!settings(&mut s).auto_launch);
    assert!(!s.wants_frame());
}

#[test]
fn appearance_steps_stay_in_range() {
    let mut s = open(Section::Appearance);
    press(&mut s, "theme-1");
    assert_eq!(saved(&mut s).theme, Theme::Light);
    press(&mut s, "scale-plus");
    assert_eq!(saved(&mut s).island.scale, 105.0);
    let field = s.center("scale-plus") - point(px(40.0), px(0.0));
    s.click(field);
    s.keys("ctrl-a");
    s.write("999");
    s.keys("enter");
    assert_eq!(saved(&mut s).island.scale, 300.0);
    for _ in 0..6 {
        press(&mut s, "peek-plus");
    }
    assert_eq!(settings(&mut s).island.hidden_peek, 6.0);
    press(&mut s, "peek-minus");
    assert_eq!(saved(&mut s).island.hidden_peek, 5.0);
}

fn screens(count: usize) -> Event {
    Event::Displays(
        (1..=count)
            .map(|n| Display {
                id: format!(r"\\.\DISPLAY{n}"),
                label: "DELL U2723QE".into(),
                primary: n == 1,
            })
            .collect(),
    )
}

#[test]
fn display_menu_fits_inside_the_window() {
    for count in [2, 4, 12] {
        let mut s = open(Section::Appearance);
        s.give(screens(count));
        s.settle();
        press(&mut s, "display");
        let (button, menu) = (s.bounds("display"), s.bounds("display-items"));
        let clear = menu.bottom() < button.top() || menu.top() > button.bottom();
        assert!(clear, "{count} 块盖住了按钮 {menu:?}");
        assert!(
            menu.top() >= px(8.0) && menu.bottom() <= px(412.0),
            "{menu:?}"
        );
        press(&mut s, "display-1");
        assert_eq!(saved(&mut s).island.display_id, r"\\.\DISPLAY2");
        press(&mut s, "display");
        s.keys("up enter");
        assert_eq!(saved(&mut s).island.display_id, "primary");
    }
}

#[test]
fn one_display_needs_no_choice() {
    let mut s = open(Section::Appearance);
    s.give(screens(1));
    s.settle();
    assert!(s.find("display").is_none());
}

#[test]
fn typing_a_city_searches_once_after_a_pause() {
    let mut s = open(Section::Weather);
    s.press("add-city");
    for word in ["上", "海", "市"] {
        s.write(word);
        s.run(200);
    }
    assert_eq!(s.sent(), []);
    s.run(300);
    let want = Command::SearchCity("上海市".into(), Lang::Zh);
    assert_eq!(s.sent(), std::slice::from_ref(&want));
    s.keys("enter");
    assert_eq!(s.sent(), [want]);
    s.cities(
        "上海市",
        &[
            ["r1", "上海", "上海市", "中国"],
            ["r7", "上海市", "", "中国"],
        ],
    );
    s.settle();
    assert!(s.find("found-r1").is_none(), "已有的城市又列了出来");
    press(&mut s, "found-r7");
    assert_eq!(cities(&mut s), "上海 旧金山 上海市");
    assert!(s.find("found-r7").is_none());
}

#[test]
fn clearing_the_box_drops_a_late_reply() {
    let mut s = open(Section::Weather);
    s.press("add-city");
    s.write("京");
    s.settle();
    s.keys("backspace");
    s.cities("京", &[["r9", "北京", "北京市", "中国"]]);
    s.settle();
    assert!(s.find("found-r9").is_none());
}

#[test]
fn five_cities_is_the_limit() {
    let mut s = open(Section::Weather);
    for (id, name, found) in [
        ("a", "甲", "found-a"),
        ("b", "乙", "found-b"),
        ("c", "丙", "found-c"),
    ] {
        s.press("add-city");
        s.write(name);
        s.settle();
        s.cities(name, &[[id, name, "", ""]]);
        s.settle();
        press(&mut s, found);
    }
    assert_eq!(cities(&mut s), "上海 旧金山 甲 乙 丙");
    assert!(s.find("add-city").is_none());
    press(&mut s, "remove-b");
    assert_eq!(cities(&mut s), "上海 旧金山 甲 丙");
    assert!(s.find("add-city").is_some());
}

#[test]
fn cities_reorder_by_drag_and_by_keys() {
    let mut s = open(Section::Weather);
    let (from, to) = (s.center("grip-r1"), s.center("grip-r2"));
    s.hold(from);
    s.drag_to(to);
    s.run(32);
    assert_eq!(cities(&mut s), "旧金山 上海");
    s.drag_to(from + point(px(0.0), px(-300.0)));
    s.release(from);
    s.settle();
    assert_eq!(cities(&mut s), "上海 旧金山");
    s.drag_to(to);
    assert_eq!(cities(&mut s), "上海 旧金山", "松手后还在拖");
    s.keys("tab");
    for _ in 0..30 {
        s.keys("down");
        if cities(&mut s) == "旧金山 上海" {
            s.keys("up");
            assert_eq!(cities(&mut s), "上海 旧金山");
            return;
        }
        s.keys("tab");
    }
    panic!("键盘走不到拖动柄");
}

#[test]
fn city_buttons_keep_both_ends() {
    let mut s = Stage::full(DARK, 1.25, Section::Weather).unwrap();
    let ends = |s: &mut Stage, name| {
        let shot = s.shot().unwrap();
        let edge = |x: Pixels| (f32::from(x) * 1.25).round() as u32;
        let at = s.bounds(name);
        let (left, right) = (edge(at.left()), edge(at.right()));
        let column = |x: u32| -> Vec<_> {
            let rows = edge(at.top())..edge(at.bottom());
            rows.map(|y| *shot.get_pixel(x, y)).collect()
        };
        let ends = (column(left), column(right - 1));
        assert!(ends.0 != column(left - 2), "{name} 没有底");
        ends
    };
    let remove = s.center("remove-r1");
    s.point_to(remove);
    s.settle();
    let (left, right) = ends(&mut s, "remove-r1");
    assert!(left == right);

    press(&mut s, "add-city");
    s.keys("shift-tab shift-tab");
    s.settle();
    let (left, right) = ends(&mut s, "grip-r2");
    assert!(left == right);
}

#[test]
fn city_buttons_and_the_thumb_share_the_edge() {
    let mut s = open(Section::Weather);
    press(&mut s, "add-city");
    s.write("京");
    s.settle();
    let found = ["a", "b", "c", "d", "e"].map(|id| [id, "北京", "", ""]);
    s.cities("京", &found);
    s.settle();
    let full = settings(&mut s);
    let button = s.bounds("remove-r1");
    let y = button.center().y;
    let mut missed = Vec::new();
    for by in 0..32 {
        let at = point(button.left() + px(by as f32 + 0.5), y);
        s.point_to(at);
        s.settle();
        let thumb = s.find("thumb").is_some_and(|b| b.right() == px(463.0));
        s.click(at);
        s.settle();
        if !thumb || cities(&mut s) != "旧金山" {
            missed.push(by);
        }
        s.data(|store, cx| {
            store.model.settings = full.clone();
            cx.notify();
        });
        s.settle();
    }
    assert!(missed.is_empty(), "没有滚动条或删不掉的列 {missed:?}");

    let grip = s.bounds("grip-r1");
    s.wheel(point(grip.left() + px(0.5), y), 1.0);
    s.settle();
    assert_eq!(s.bounds("grip-r1").top(), grip.top() - px(24.0));
    s.wheel(point(grip.left() + px(0.5), y), -1.0);
    s.settle();

    let from = point(px(461.5), y);
    s.hold(from);
    s.drag_to(from + point(px(0.0), px(12.0)));
    s.release(from + point(px(0.0), px(12.0)));
    s.settle();
    assert!(s.bounds("grip-r1").top() < grip.top() - px(12.0));
    assert_eq!(cities(&mut s), "上海 旧金山");
}

#[test]
fn removing_every_city_leaves_no_trace() {
    let mut s = open(Section::Weather);
    let at = s.center("remove-r1");
    s.click(at);
    s.run(48);
    s.click(at);
    s.settle();
    press(&mut s, "remove-r2");
    assert_eq!(cities(&mut s), "");
    assert!(!s.wants_frame());
}

#[test]
fn players_are_polled_only_while_the_page_is_open() {
    let mut s = open(Section::Music);
    s.run(6_100);
    let polls = |s: &mut Stage| {
        let sent = s.sent();
        sent.iter().filter(|c| **c == Command::Integrations).count()
    };
    assert_eq!(polls(&mut s), 3);
    for name in ["netease", "kugou", "qqmusic"] {
        press(&mut s, name);
    }
    s.sent();
    s.run(6_000);
    assert_eq!(polls(&mut s), 0);
    press(&mut s, "netease");
    press(&mut s, "nav-general");
    s.sent();
    s.run(6_000);
    assert_eq!(polls(&mut s), 0);
}

#[test]
fn granting_waits_and_recovers_from_a_refusal() {
    let mut s = open(Section::Music);
    let locked = [Status::Connected, Status::NoPermission, Status::Connected];
    s.players(locked);
    s.settle();
    s.sent();
    let at = s.center("ask-kugou");
    s.click(at);
    s.click(at);
    let ask = Command::GrantIntegration("kugou".into());
    let asked = |s: &mut Stage| s.sent().iter().filter(|c| **c == ask).count();
    assert_eq!(asked(&mut s), 1, "等待授权时又点出一次");
    s.players(locked);
    s.give(Event::Grant("kugou".into(), Grant::Cancelled));
    s.settle();
    press(&mut s, "ask-kugou");
    assert_eq!(asked(&mut s), 1);
}

#[test]
fn copying_the_prompt_leads_to_the_list() {
    let mut s = open(Section::Agents);
    press(&mut s, "copy");
    assert_eq!(s.sent(), [Command::CopyAgentPrompt]);
    s.tools(&[("Codex", true)]);
    s.run(1_000);
    assert!(s.find("copy").is_none() && s.find("copy-more").is_none());
    s.run(3_000);
    assert!(s.find("copy-more").is_some());
    s.tools(&[("Codex", false)]);
    s.settle();
    s.sent();
    press(&mut s, "drop-Codex");
    assert_eq!(s.sent(), [Command::RemoveAgentTool("Codex".into())]);
    press(&mut s, "access-alarms-0");
    assert_eq!(saved(&mut s).agents.alarms, AgentAccess::Off);
    press(&mut s, "access-tasks-1");
    assert_eq!(saved(&mut s).agents.tasks, AgentAccess::Read);
    s.tools(&[]);
    s.settle();
    assert!(s.find("copy").is_some());
}

#[test]
fn waiting_face_blinks_without_drawing_in_between() {
    let mut s = open(Section::Agents);
    s.press("copy");
    s.away();
    s.run(3_000);
    assert!(!s.wants_frame());
    let mut drawn = 0;
    for _ in 0..225 {
        drawn += usize::from(s.wants_frame());
    }
    assert!((5..40).contains(&drawn), "一次眨眼画了 {drawn} 帧");
}

#[test]
fn notification_choices_unfold_and_scroll_to_the_end() {
    let mut s = open(Section::Messages);
    press(&mut s, "privacy");
    press(&mut s, "blur-name");
    assert!(!saved(&mut s).notifications.privacy.blur_name);
    let at = s.center("page-messages");
    s.wheel(at, 30.0);
    s.settle();
    let key = s.bounds("wechat-key");
    assert!(key.bottom() <= px(420.0 - 24.0), "{key:?}");
    s.press("body-text");
    s.write(&"字".repeat(60));
    let text = saved(&mut s).notifications.privacy.body_text;
    assert_eq!(text.chars().count(), 40);
    s.wheel(at, -30.0);
    s.settle();
    press(&mut s, "notify");
    assert!(!saved(&mut s).notifications.enabled);
    assert!(s.find("popup").is_none());
}

#[test]
fn nothing_paints_past_the_rounded_corners() {
    let corners = |s: &mut Stage| {
        let image = s.shot().unwrap();
        let (width, height) = image.dimensions();
        let outside = |x: u32, y: u32| {
            let far =
                |at: u32, end: u32| 24.0 - (at as f32 + 0.5).min(end as f32 - at as f32 - 0.5);
            far(x, width).max(0.0).hypot(far(y, height).max(0.0)) > 25.0
        };
        let pixels = image.enumerate_pixels().filter(|(x, y, _)| outside(*x, *y));
        pixels.map(|(_, _, p)| *p).collect::<Vec<_>>()
    };
    let bare = corners(&mut open(Section::General));
    assert!(bare.len() > 300);
    let mut s = open(Section::Messages);
    press(&mut s, "privacy");
    let at = s.center("page-messages");
    for lines in [1.0, 30.0] {
        s.wheel(at, lines);
        s.settle();
        assert!(s.find("thumb").is_some());
        assert!(corners(&mut s) == bare);
    }
}

#[test]
fn wechat_key_is_fetched_once_at_a_time() {
    let mut s = open(Section::Messages);
    s.press("wechat-key");
    s.give(Event::WechatKey(WechatKey::Working));
    s.settle();
    s.press("wechat-key");
    assert_eq!(s.sent(), [Command::AcquireWechatKey]);
    s.give(Event::WechatKey(WechatKey::Failed("no-account".into())));
    s.settle();
    s.press("wechat-key");
    assert_eq!(s.sent(), [Command::AcquireWechatKey]);
}

#[test]
fn clearing_everything_asks_first() {
    let mut s = open(Section::Diagnostics);
    press(&mut s, "reveal");
    assert_eq!(s.sent(), [Command::RevealData]);
    press(&mut s, "reset");
    s.keys("enter");
    s.settle();
    assert_eq!(s.sent(), [], "回车落在了清除上");
    assert!(s.find("reset-confirm").is_none());
    press(&mut s, "reset");
    s.keys("escape");
    s.settle();
    assert!(!gone(&s) && s.find("reset-confirm").is_none());
    press(&mut s, "reset");
    s.press("reset-confirm");
    s.press("reset-confirm");
    assert_eq!(s.sent(), [Command::ClearStore]);
    let before = s.bounds("reset-confirm");
    s.give(Event::Failed(Command::ClearStore, "error.io".into()));
    s.settle();
    assert_eq!(s.bounds("reset-confirm"), before);
    s.press("reset-confirm");
    assert_eq!(s.sent(), [Command::ClearStore]);
}

#[test]
fn update_button_follows_the_state() {
    let mut s = open(Section::About);
    assert!(s.find("update-dot").is_none());
    s.press("update");
    assert_eq!(s.sent(), [Command::CheckUpdate]);
    for update in [Update::Checking, Update::Downloading("0.0.5".into())] {
        s.give(Event::Update(update));
        s.settle();
        s.press("update");
        assert_eq!(s.sent(), []);
    }
    s.give(Event::Update(Update::Ready("0.0.5".into())));
    s.settle();
    assert!(s.find("update-dot").is_some());
    s.press("update");
    assert_eq!(s.sent(), [Command::InstallUpdate]);
}

#[test]
fn header_drags_the_window_but_the_button_does_not() {
    let mut s = open(Section::General);
    let window = s.cx.platform_window();
    let at = s.center("header");
    s.click(at);
    assert_eq!(window.window_move_count(), 1);
    s.press("nav-music");
    s.press("close");
    assert_eq!(window.window_move_count(), 1);
    s.run(200);
    assert!(gone(&s));
}

#[test]
fn escape_and_losing_focus_both_close() {
    let mut s = open(Section::General);
    s.keys("escape");
    s.run(200);
    assert!(gone(&s));

    let mut s = open(Section::General);
    s.cx.deactivate_window();
    s.run(200);
    assert!(gone(&s));
}

#[test]
fn losing_focus_right_after_opening_closes_a_moment_later() {
    for back in [false, true] {
        let mut s = open(Section::General);
        let store = s.store.clone();
        s.change(|view, window, cx| *view = island_ui::Settings::new(store, None, window, cx));
        s.run(48);
        s.cx.deactivate_window();
        s.run(96);
        assert!(!gone(&s));
        if back {
            s.cx.update(|window, _| window.activate_window());
        }
        s.run(800);
        assert_eq!(gone(&s), !back);
    }
}

#[test]
fn escape_after_a_click_shows_no_focus_ring() {
    let mut s = open(Section::General);
    let root = s.change(|_, window, cx| window.focused(cx));
    s.press("nav-music");
    assert!(s.change(|_, window, cx| window.focused(cx)) != root);
    s.keys("escape");
    assert!(s.change(|_, window, cx| window.focused(cx)) == root);
}

#[test]
fn coming_back_midway_keeps_the_window() {
    let mut s = open(Section::General);
    s.keys("escape");
    s.run(48);
    s.change(|settings, _, cx| settings.show(Section::Music, cx));
    s.settle();
    assert!(!gone(&s) && s.find("kugou").is_some());
}

#[test]
fn last_section_is_remembered() {
    let mut s = open(Section::Weather);
    press(&mut s, "nav-agents");
    s.press("copy");
    let store = s.store.clone();
    s.change(|settings, window, cx| *settings = island_ui::Settings::new(store, None, window, cx));
    s.settle();
    assert!(s.find("copy").is_some());
    assert!(s.data(|store, _| store.model.setup.waiting));
}

#[test]
fn app_name_is_plain_size() {
    let mut s = open(Section::About);
    assert!(s.bounds("app-name").size.height < px(20.0));
}

#[test]
fn escape_only_cancels_a_half_typed_size() {
    let mut s = open(Section::Appearance);
    let minus = s.bounds("scale-minus");
    s.click(minus.center() + point(minus.size.width, px(0.0)));
    s.write("30");
    s.keys("escape");
    s.run(300);
    assert!(!gone(&s));
    s.keys("escape");
    s.run(300);
    assert!(gone(&s));
}
