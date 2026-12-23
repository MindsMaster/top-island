use gpui::prelude::*;
use gpui::{div, img, px, Hsla, Window};

use crate::art::Cover;
use crate::look::{icon, Palette};
use crate::morph::{shared, Pose, Shared};
use crate::widgets::mix;

mod capsule;
mod ease;
mod lyrics;
mod panel;
#[cfg(feature = "headless")]
pub mod sample;
mod verse;

pub use capsule::Capsule;
pub use panel::Panel;

const LYRIC: &str = "lyric";

/// 只在胶囊和页之间飞时混色
fn tinted(ink: Hsla, tint: Hsla, size: f32, full: f32) -> Hsla {
    mix(ink, tint, (size - 14.0) / (full - 14.0))
}

fn cover(cover: Option<&Cover>, pose: Pose, c: Palette, window: &Window) -> Shared {
    let (cover, scale) = (cover.cloned(), window.scale_factor());
    shared("cover", pose, move |pose| {
        let side = pose.width;
        let frame = div()
            .debug_selector(|| "cover".into())
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .size(px(side))
            .rounded(px(pose.round));
        match &cover {
            Some(cover) => frame.child(
                img(cover.fit(side * scale))
                    .size(px(side))
                    .rounded(px(pose.round)),
            ),
            None => {
                let mark = 12.0 + 12.0 * (side - 28.0) / 156.0;
                frame.bg(c.surface_3).child(icon("music", mark, c.ink_1))
            }
        }
    })
}
