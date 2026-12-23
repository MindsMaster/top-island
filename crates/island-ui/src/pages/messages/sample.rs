use std::io::Cursor;
use std::sync::Arc;

use gpui::{App, Context};
use image::{ImageFormat, RgbaImage};
use island_core::NotificationItem;
use island_state::{Command, Event};

use crate::Store;

const PERSON: &str = r##"<circle cx="40" cy="36" r="15" fill="#fbe9da"/><path d="M12 80c2-18 14-25 28-25s26 7 28 25Z" fill="#4a3b35"/><path d="M24 34c0-12 7-18 16-18s16 6 16 18c-5-7-10-9-16-9s-11 2-16 9Z" fill="#4a3b35"/>"##;
const LETTER: &str = r##"<rect x="17" y="24" width="46" height="33" rx="5" fill="#fff"/><path d="m19 28 21 16 21-16" fill="none" stroke="#1f6d5c" stroke-width="4"/>"##;
const GROUP: &str = r##"<circle cx="30" cy="34" r="11" fill="#fff"/><circle cx="52" cy="38" r="9" fill="#bcd0ff"/><path d="M12 64c1-12 9-17 18-17s17 5 18 17Z" fill="#fff"/><path d="M52 64c0-6-1-9-3-13 9-3 18 2 19 13Z" fill="#bcd0ff"/>"##;

fn picture(name: &str, cx: &App) -> Option<Arc<[u8]>> {
    let (back, shape) = match name {
        "lin" => ("#f2d2b6", PERSON),
        "mail" => ("#1f6d5c", LETTER),
        "team" => ("#3f6fd8", GROUP),
        _ => return None,
    };
    let svg = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="80" height="80" viewBox="0 0 80 80"><rect width="80" height="80" fill="{back}"/>{shape}</svg>"#
    );
    let made = cx.svg_renderer().render_single_frame(svg.as_bytes(), 1.2);
    let made = made.expect("样例头像画不出");
    let size = made.size(0);
    let mut bytes = made.as_bytes(0)?.to_vec();
    for pixel in bytes.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
    }
    let image = RgbaImage::from_raw(size.width.into(), size.height.into(), bytes)?;
    let mut png = Cursor::new(Vec::new());
    image.write_to(&mut png, ImageFormat::Png).ok()?;
    Some(png.into_inner().into())
}

/// 接收开着 向后端要图时当场给
pub fn fill(store: &mut Store, cx: &mut Context<Store>) {
    cx.subscribe(&cx.entity(), |store, _, command: &Command, cx| {
        if let Command::NotifyImage(name) = command {
            let image = picture(name, cx);
            store.receive(Event::Image(name.clone(), image), cx);
        }
    })
    .detach();
    let batch = [
        (
            (101, 6),
            "微信",
            "林然",
            "晚上还打球吗？我把场地订到九点了",
            "lin",
        ),
        (
            (102, 34),
            "Outlook",
            "构建已完成",
            "1.2.1 候选包可以下载了",
            "mail",
        ),
        (
            (103, 72),
            "钉钉",
            "美术组",
            "第三章的背景图换了一版，路径没变",
            "team",
        ),
        ((104, 220), "微信", "林然", "[图片]", "lin"),
    ]
    .map(
        |((id, minutes), app, title, body, image)| NotificationItem {
            id,
            app: app.into(),
            title: title.into(),
            body: body.into(),
            image: image.into(),
            launch: format!("open-{id}"),
            arrival: store.ms(cx) - minutes * 60_000,
            ..NotificationItem::default()
        },
    );
    store.act(cx, |model, now, out| {
        model.change(|all| all.notifications.enabled = true, out);
        let now = now.timestamp().as_millisecond();
        model.notices.take(batch.into(), false, now, out);
    });
}
