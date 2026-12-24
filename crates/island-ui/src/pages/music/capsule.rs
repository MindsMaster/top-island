use gpui::prelude::*;
use gpui::{div, px, Context, Entity, SharedString, Window};

use super::{cover, tinted, LYRIC};
use crate::look::Look;
use crate::morph::{face, shared, Pose};
use crate::pages::{cap, cap_text};
use crate::widgets::Roll;
use crate::Store;
use island_state::Page;

const SIDE: f32 = 28.0;

pub struct Capsule {
    store: Entity<Store>,
}

impl Capsule {
    pub fn new(store: Entity<Store>, _: &mut Window, cx: &mut Context<Self>) -> Self {
        cx.observe(&store, |_, _, cx| cx.notify()).detach();
        Self { store }
    }
}

impl Render for Capsule {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = Look::get(cx).palette();
        let store = self.store.read(cx);
        let music = &store.model.music;
        let lyric = music.lyric(store.ms(cx));
        let text = if lyric.is_empty() {
            &music.track
        } else {
            lyric
        };
        let text = SharedString::from(text.to_string());
        let tint = store.page_skin(Page::Music, cx).tint;
        let sung = !lyric.is_empty();
        cap()
            .pl(px(6.0))
            .child(cover(
                store.cover.as_ref(),
                Pose::square(SIDE, 8.0),
                c,
                window,
            ))
            .child(shared(LYRIC, Pose::text(14.0), move |pose| {
                let size = face(pose.height);
                let tint = if sung { tint } else { c.ink_1 };
                cap_text()
                    .debug_selector(|| "lyric".into())
                    .text_size(px(size))
                    .max_w(px(196.0 * size / 14.0))
                    .text_color(tinted(c.ink_1, tint, pose.height, 20.0))
                    .child(div().child(Roll::new("lyric", text.clone())))
            }))
    }
}
