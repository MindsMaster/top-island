use gpui::prelude::*;
use gpui::{div, px, Context, Entity, FocusHandle, KeyDownEvent, Window};
use island_state::settings::Reset;
use island_state::Command;

use super::{heading, label, line, send, switch};
use crate::look::Look;
use crate::strings as s;
use crate::widgets::{Button, Fold};
use crate::Store;

pub(super) struct Diagnostics {
    store: Entity<Store>,
    armed: bool,
    cancel: FocusHandle,
}

impl Diagnostics {
    pub(super) fn new(store: Entity<Store>, cx: &mut Context<Self>) -> Self {
        Self {
            store,
            armed: false,
            cancel: cx.focus_handle(),
        }
    }

    fn arm(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.armed = true;
        self.store
            .update(cx, |store, _| store.model.setup.reset = Reset::Idle);
        window.focus(&self.cancel, cx);
        cx.notify();
    }

    fn confirm(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let c = Look::get(cx).palette();
        let store = self.store.read(cx);
        let (lang, reset) = (store.lang(), store.model.setup.reset);
        let busy = reset == Reset::Busy;
        let failed = reset == Reset::Failed;
        let clear = self.store.clone();
        div()
            .w_full()
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                if event.keystroke.key == "escape" {
                    this.armed = false;
                    cx.stop_propagation();
                    cx.notify();
                }
            }))
            .child(
                div()
                    .relative()
                    .mt(px(4.0))
                    .mb(px(8.0))
                    .text_color(c.ink_2)
                    // 出错的字短 高度仍照说明留
                    .child(
                        div()
                            .when(failed, |el| el.opacity(0.0))
                            .child(s::settings_reset_hint(lang)),
                    )
                    .when(failed, |el| {
                        let text = s::settings_reset_error(lang);
                        el.child(div().absolute().top_0().left_0().child(text))
                    }),
            )
            .child(
                line()
                    .justify_end()
                    .child(
                        Button::new("reset-cancel", s::settings_reset_cancel(lang))
                            .small()
                            .focus(&self.cancel)
                            .disabled(busy)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.armed = false;
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new("reset-confirm", s::settings_reset_confirm(lang))
                            .small()
                            .danger()
                            .disabled(busy)
                            .on_click(move |_, _, cx| {
                                clear.update(cx, |store, cx| {
                                    store.act(cx, |model, _, out| model.setup.clear(out));
                                });
                            }),
                    ),
            )
    }
}

impl Render for Diagnostics {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let lang = self.store.read(cx).lang();
        let store = self.store.clone();
        div()
            .child(
                line().child(label(s::diag_log_label(lang))).child(
                    Button::new("reveal", s::diag_log_reveal(lang))
                        .small()
                        .on_click(move |_, _, cx| send(&store, cx, Command::RevealData)),
                ),
            )
            .child(switch(
                "dev-overlay",
                s::diag_dev_overlay(lang),
                &self.store,
                cx,
                |s| &mut s.diagnostics.dev_overlay,
            ))
            .child(heading(s::settings_data_title(lang), cx))
            .child(
                line()
                    .child(label(s::settings_reset_label(lang)))
                    .when(!self.armed, |el| {
                        el.child(
                            Button::new("reset", s::settings_reset_btn(lang))
                                .small()
                                .danger()
                                .on_click(cx.listener(|this, _, window, cx| this.arm(window, cx))),
                        )
                    }),
            )
            .child(Fold::new("reset-ask", self.armed).child(self.confirm(cx)))
    }
}
