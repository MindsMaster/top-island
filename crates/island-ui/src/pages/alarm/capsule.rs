use gpui::prelude::*;
use gpui::{px, Context, Entity, Window};

use super::remain;
use crate::pages::cap;
use crate::Store;

/// 进度环在圆角裁剪之外 由岛来画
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
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        cap()
            .justify_center()
            .min_w(px(170.0))
            .child(remain(self.store.read(cx), 14.0, cx))
    }
}
