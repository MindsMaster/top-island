use gpui::prelude::*;
use gpui::{div, Context, Entity, Window};
use island_core::settings::LangPref;

use super::{change, label, line, switch};
use crate::strings as s;
use crate::widgets::Segmented;
use crate::Store;

const LANGS: [LangPref; 3] = [LangPref::Auto, LangPref::ZhCn, LangPref::EnUs];

pub(super) struct General(pub Entity<Store>);

impl Render for General {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let store = &self.0;
        let lang = store.read(cx).lang();
        let picked = store.read(cx).model.settings.lang;
        let at = LANGS.iter().position(|l| *l == picked).unwrap_or(0);
        let edit = store.clone();
        div()
            .child(switch(
                "auto-launch",
                s::settings_auto_launch(lang),
                store,
                cx,
                |s| &mut s.auto_launch,
            ))
            .child(switch(
                "clipboard-poll",
                s::diag_clipboard_poll(lang),
                store,
                cx,
                |s| &mut s.diagnostics.clipboard_poll,
            ))
            .child(line().child(label(s::settings_language(lang))).child(
                Segmented::new("lang", [s::settings_auto(lang), "中文", "English"], at).on_change(
                    move |at, _, cx| {
                        let picked = LANGS[*at];
                        change(&edit, cx, |s| s.lang = picked);
                    },
                ),
            ))
    }
}
