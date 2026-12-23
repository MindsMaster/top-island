use std::sync::{Arc, LazyLock};

use gpui::prelude::*;
use gpui::{div, img, px, Context, Entity, FontWeight, Image, ImageFormat, SharedString, Window};
use island_state::message::Update;
use island_state::Command;

use super::{label, line, send, small};
use crate::strings as s;
use crate::widgets::Button;
use crate::Store;

static ICON: LazyLock<Arc<Image>> = LazyLock::new(|| {
    let bytes = include_bytes!("../../assets/app-icon.png");
    Arc::new(Image::from_bytes(ImageFormat::PNG, bytes.to_vec()))
});

pub(super) struct About(pub Entity<Store>);

impl Render for About {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let model = &self.0.read(cx).model;
        let lang = model.lang();
        let ready = model.update_ready();
        let busy = matches!(model.update, Update::Checking | Update::Downloading(_));
        let text: SharedString = match &model.update {
            // 开发版的后端不查更新
            Update::Idle if cfg!(debug_assertions) => s::settings_update_dev(lang).into(),
            Update::Idle => s::settings_update_title(lang).into(),
            Update::Checking => s::settings_update_checking(lang).into(),
            Update::Latest => s::settings_update_latest(lang).into(),
            Update::Downloading(version) => s::settings_update_available(lang, version),
            Update::Ready(_) if model.setup.install_failed => {
                s::settings_install_error(lang).into()
            }
            Update::Ready(version) => s::settings_update_downloaded(lang, version),
            Update::Failed(_) => s::settings_update_error(lang).into(),
        };
        let store = self.0.clone();
        let button = if ready {
            Button::new("update", s::update_restart(lang))
                .small()
                .solid()
        } else {
            Button::new("update", s::settings_check_update(lang)).small()
        };
        div()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.0))
                    .pt(px(4.0))
                    .pb(px(16.0))
                    .child(img(ICON.clone()).size(px(48.0)).flex_none())
                    .child(
                        div()
                            .child(
                                div()
                                    .debug_selector(|| "app-name".into())
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child("Top Island"),
                            )
                            .child(small(cx).child(env!("CARGO_PKG_VERSION"))),
                    ),
            )
            .child(
                line()
                    .child(label(text))
                    .child(button.disabled(busy).on_click(move |_, _, cx| {
                        let command = if ready {
                            Command::InstallUpdate
                        } else {
                            Command::CheckUpdate
                        };
                        send(&store, cx, command);
                    })),
            )
    }
}
