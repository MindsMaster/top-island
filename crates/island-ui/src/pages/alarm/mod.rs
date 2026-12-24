use gpui::prelude::*;
use gpui::{div, px, relative, App, Hsla, SharedString};
use island_state::tone::TIMER;

use crate::look::Look;
use crate::morph::{face, shared, Pose, Shared};
use crate::widgets::Digits;
use crate::Store;

mod capsule;
mod editor;
mod panel;
#[cfg(feature = "headless")]
pub mod sample;
mod timer;

pub use capsule::Capsule;
pub use panel::Panel;

fn reading(store: &Store, cx: &App) -> (SharedString, Hsla) {
    let look = Look::get(cx);
    let c = look.palette();
    let alarms = &store.model.alarms;
    let ink = match alarms.countdown {
        Some(countdown) if countdown.paused() => c.ink_2,
        _ if look.light => c.ink_1,
        _ => store.skin(TIMER).tint,
    };
    (alarms.digits(store.now(cx).mono).into(), ink)
}

fn remain((text, ink): (SharedString, Hsla), size: f32) -> Shared {
    shared("remain", Pose::text(size), move |pose| {
        let size = face(pose.height);
        let digits = Digits::new(text.clone());
        div()
            .debug_selector(|| "remain".into())
            .text_size(px(size))
            .line_height(relative(1.0))
            .text_color(ink)
            .child(if size > 14.0 { digits.huge() } else { digits })
    })
}
