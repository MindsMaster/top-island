use gpui::prelude::*;
use gpui::{px, Context, Entity, Hsla, SharedString, Window};
use island_state::model::Owner;

use super::{reading, remain};
use crate::pages::cap;
use crate::Store;

/// 进度环在圆角裁剪之外 由岛来画
pub struct Capsule {
    store: Entity<Store>,
    shown: (SharedString, Hsla),
}

impl Capsule {
    pub fn new(store: Entity<Store>, _: &mut Window, cx: &mut Context<Self>) -> Self {
        cx.observe(&store, |_, _, cx| cx.notify()).detach();
        let shown = reading(store.read(cx), cx);
        Self { store, shown }
    }
}

impl Render for Capsule {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let store = self.store.read(cx);
        // 让位后按原样淡出
        if store.model.owner(store.ms(cx)) == Some(Owner::Alarm) {
            self.shown = reading(store, cx);
        }
        cap()
            .justify_center()
            .min_w(px(170.0))
            .child(remain(self.shown.clone(), 14.0))
    }
}
