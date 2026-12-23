use gpui::prelude::*;
use gpui::{div, px, AnyView, App, Context, SharedString, Window};

use crate::look::{ui_font, Look};

struct Hint(SharedString);

impl Render for Hint {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let look = Look::get(cx);
        let c = look.palette();
        let card = div()
            .debug_selector(|| "hint".into())
            .max_w(px(240.0))
            .px(px(12.0))
            .py(px(8.0))
            .rounded(px(10.0))
            .bg(c.surface_2)
            .border_1()
            .border_color(c.line)
            .shadow(look.shadow())
            .font(ui_font())
            .text_size(px(12.0))
            .line_height(gpui::relative(1.5))
            .text_color(c.ink_2)
            .child(self.0.clone());
        // 翻到上面也要让开所指的那行
        div().py(px(14.0)).child(card)
    }
}

/// 给 tooltip 用
pub fn hint(text: impl Into<SharedString>) -> impl Fn(&mut Window, &mut App) -> AnyView {
    let text = text.into();
    move |_, cx| cx.new(|_| Hint(text.clone())).into()
}
