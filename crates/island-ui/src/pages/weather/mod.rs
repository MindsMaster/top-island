mod hours;
mod more;
mod panel;
mod places;
mod rain;
#[cfg(feature = "headless")]
pub mod sample;
mod week;

pub use panel::Panel;

use gpui::prelude::*;
use gpui::{div, px, App, Div, FontWeight, Hsla, SharedString, Window};

use crate::look::Look;
use crate::motion::{curve, reduced, Fade};

const SIDE: f32 = 284.0;
const TALL: f32 = 148.0;
const POP_MIN: i32 = 20;

fn small(cx: &App) -> Div {
    div()
        .text_size(px(12.0))
        .line_height(px(18.0))
        .font_weight(FontWeight::MEDIUM)
        .text_color(Look::get(cx).palette().ink_2)
        .whitespace_nowrap()
}

fn chance(pop: i32, tint: Hsla) -> Div {
    let text = (pop >= POP_MIN).then(|| SharedString::from(format!("{pop}%")));
    div()
        .h(px(14.0))
        .text_size(px(11.0))
        .line_height(px(14.0))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(tint)
        .children(text)
}

fn grown(name: &'static str, switched: bool, window: &mut Window, cx: &mut App) -> f32 {
    let now = cx.background_executor().now();
    let fade = window.use_keyed_state(name, cx, |_, _| {
        (switched && !reduced()).then(|| Fade::new(now, 60, 420))
    });
    let t = fade.read(cx).map_or(1.0, |fade| fade.linear(now));
    if t < 1.0 {
        window.request_animation_frame();
    }
    curve(t, (0.2, 0.0, 0.0, 1.0))
}
