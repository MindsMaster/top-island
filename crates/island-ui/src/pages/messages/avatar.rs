use std::sync::Arc;

use gpui::prelude::*;
use gpui::{div, img, px, BoxShadow, Div, FontWeight, ImageSource, Pixels, RenderImage};
use island_state::notices::Notice;

use crate::look::Palette;
use crate::morph::{face, Pose};
use crate::Store;

#[derive(Clone)]
pub enum Face {
    Image(Arc<RenderImage>),
    /// 图还没到 只画底
    Blank,
    Letter(char),
    Hidden,
}

impl Face {
    pub fn new(notice: &Notice, store: &Store, blur: bool) -> Self {
        match store.avatar(notice) {
            Some(avatar) if blur => Self::Image(avatar.blurred.clone()),
            Some(avatar) => Self::Image(avatar.image.clone()),
            None if store.model.notices.pending(notice) => Self::Blank,
            None if blur => Self::Hidden,
            None => Self::Letter(notice.letter()),
        }
    }

    pub fn same(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Image(a), Self::Image(b)) => Arc::ptr_eq(a, b),
            (Self::Letter(a), Self::Letter(b)) => a == b,
            (Self::Blank, Self::Blank) | (Self::Hidden, Self::Hidden) => true,
            _ => false,
        }
    }

    pub fn draw(&self, pose: Pose, c: Palette) -> Div {
        let tile = div()
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .size(px(pose.height))
            .rounded(px(pose.round))
            .bg(c.surface_3);
        match self {
            Self::Image(image) => tile.child(
                img(ImageSource::Render(image.clone()))
                    .size_full()
                    .rounded(px(pose.round)),
            ),
            Self::Blank => tile,
            Self::Letter(letter) => tile
                // 对边长分档 两端字号才不变
                .text_size(px(5.0 + face(pose.height) / 4.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(c.ink_1)
                .child(
                    div()
                        .debug_selector(|| "letter".into())
                        .child(letter.to_string()),
                ),
            Self::Hidden => tile.child(smudge(px(10.0), c).w(px(10.0))),
        }
    }
}

pub fn smudge(height: Pixels, c: Palette) -> Div {
    div()
        .h(height)
        .rounded(height / 2.0)
        .shadow(vec![BoxShadow {
            color: c.ink_1.opacity(0.55),
            offset: gpui::Point::default(),
            blur_radius: px(4.0),
            spread_radius: px(0.0),
            inset: false,
        }])
}
