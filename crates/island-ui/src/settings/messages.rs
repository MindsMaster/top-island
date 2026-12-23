use gpui::prelude::*;
use gpui::{div, px, Context, Entity, Focusable, Window};
use island_state::message::WechatKey;
use island_state::Command;

use super::{change, heading, label, line, send, switch};
use crate::look::Look;
use crate::strings as s;
use crate::widgets::{hint, Button, Fold, InputEvent, TextInput};
use crate::Store;

const BODY_LIMIT: usize = 40;

pub(super) struct Messages {
    store: Entity<Store>,
    input: Entity<TextInput>,
}

impl Messages {
    pub(super) fn new(store: Entity<Store>, cx: &mut Context<Self>) -> Self {
        let text = store
            .read(cx)
            .model
            .settings
            .notifications
            .privacy
            .body_text
            .clone();
        let input = cx.new(|cx| {
            let mut input = TextInput::new(cx)
                .limit(BODY_LIMIT)
                .hint(s::notify_private_body);
            input.set_text(text, cx);
            input
        });
        cx.subscribe(&input, |this, input, event, cx| {
            if *event == InputEvent::Change {
                let text = input.read(cx).text().to_string();
                change(&this.store, cx, |s| {
                    s.notifications.privacy.body_text = text;
                });
            }
        })
        .detach();
        Self { store, input }
    }

    fn privacy(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let c = Look::get(cx).palette();
        let store = &self.store;
        let lang = store.read(cx).lang();
        let replace = store
            .read(cx)
            .model
            .settings
            .notifications
            .privacy
            .replace_body;
        let focus = self.input.focus_handle(cx);
        div()
            .w_full()
            .text_color(c.ink_2)
            .child(switch(
                "blur-avatar",
                s::notify_privacy_avatar(lang),
                store,
                cx,
                |s| &mut s.notifications.privacy.blur_avatar,
            ))
            .child(switch(
                "blur-name",
                s::notify_privacy_name(lang),
                store,
                cx,
                |s| &mut s.notifications.privacy.blur_name,
            ))
            .child(switch(
                "replace-body",
                s::notify_privacy_body(lang),
                store,
                cx,
                |s| &mut s.notifications.privacy.replace_body,
            ))
            .child(
                Fold::new("body", replace).child(
                    div()
                        .debug_selector(|| "body-text".into())
                        .flex()
                        .items_center()
                        .w_full()
                        .h(px(36.0))
                        .mt(px(4.0))
                        .mb(px(8.0))
                        .px(px(12.0))
                        .rounded(px(12.0))
                        .bg(c.surface_2)
                        .text_color(c.ink_1)
                        .cursor_text()
                        .on_mouse_down(gpui::MouseButton::Left, move |_, window, cx| {
                            window.focus(&focus, cx);
                            cx.stop_propagation();
                        })
                        .child(self.input.clone()),
                ),
            )
    }

    fn wechat(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let model = &self.store.read(cx).model;
        let lang = model.lang();
        let text = match &model.wechat {
            WechatKey::Missing => s::wechat_key_none(lang),
            WechatKey::Working => s::wechat_acquiring(lang),
            WechatKey::Ready => s::wechat_key_ok(lang),
            WechatKey::Failed(code) if code == "no-account" => s::wechat_no_account(lang),
            WechatKey::Failed(_) => s::wechat_key_fail(lang),
        };
        let word = if model.setup.has_key {
            s::wechat_reacquire(lang)
        } else {
            s::wechat_acquire(lang)
        };
        let busy = model.wechat == WechatKey::Working;
        let store = self.store.clone();
        line().child(label(text)).child(
            div()
                .id("wechat-hint")
                .flex_none()
                .tooltip(hint(s::wechat_hint(lang)))
                .child(
                    Button::new("wechat-key", word)
                        .small()
                        .disabled(busy)
                        .on_click(move |_, _, cx| send(&store, cx, Command::AcquireWechatKey)),
                ),
        )
    }
}

impl Render for Messages {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let store = &self.store;
        let model = &store.read(cx).model;
        let lang = model.lang();
        let config = &model.settings.notifications;
        let (on, popup, private, wechat) = (
            config.enabled,
            config.popup,
            config.privacy.enabled,
            config.wechat,
        );
        let banner = switch(
            "suppress-banner",
            s::notify_suppress(lang),
            store,
            cx,
            |s| &mut s.notifications.suppress_banner,
        )
        .hint(s::notify_suppress_hint(lang));
        let hide = switch("privacy", s::notify_privacy(lang), store, cx, |s| {
            &mut s.notifications.privacy.enabled
        })
        .hint(s::notify_privacy_hint(lang));
        div()
            .child(switch("notify", s::notify_enable(lang), store, cx, |s| {
                &mut s.notifications.enabled
            }))
            .child(
                Fold::new("notify-more", on)
                    .child(banner)
                    .child(switch("popup", s::notify_popup(lang), store, cx, |s| {
                        &mut s.notifications.popup
                    }))
                    .child(
                        Fold::new("popup-more", popup)
                            .child(hide)
                            .child(Fold::new("privacy-more", private).child(self.privacy(cx))),
                    )
                    .child(heading(s::wechat_title(lang), cx))
                    .child(switch("wechat", s::wechat_enable(lang), store, cx, |s| {
                        &mut s.notifications.wechat
                    }))
                    .child(Fold::new("wechat-more", wechat).child(self.wechat(cx))),
            )
    }
}
