use gpui::prelude::*;
use gpui::{div, px, svg, Div, Hsla};

const DONE: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><path d="m4.75 8.3 2.2 2.2 4.3-4.7" fill="none" stroke="#000" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round"/></svg>"##;
const ASK: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><path d="M8 4.25v4.25M8 11.5h.01" fill="none" stroke="#000" stroke-width="1.75" stroke-linecap="round"/></svg>"##;

/// ask 为感叹号 否则为对勾
pub fn badge(ask: bool, side: f32, fill: Hsla, ink: Hsla) -> Div {
    div()
        .flex_none()
        .size(px(side))
        .rounded(px(side / 2.0))
        .bg(fill)
        .child(
            svg()
                .data(if ask { ASK } else { DONE })
                .size(px(side))
                .text_color(ink),
        )
}
