use gpui::prelude::*;
use gpui::{div, px, App, Div};
use island_state::weather::Nowcast;
use island_state::Page;

use super::small;
use crate::look::Look;
use crate::strings as s;
use crate::Store;

const HIGH: f32 = 120.0;

pub fn rain(store: &Store, nowcast: &Nowcast, grown: f32, cx: &App) -> Div {
    let c = Look::get(cx).palette();
    let tint = store.page_skin(Page::Weather, cx).tint;
    let lang = store.lang();
    let values = &nowcast.values;
    let max = values.iter().copied().fold(0.0, f64::max);
    let bars = values.iter().map(|v| {
        let high = ((v / max) as f32 * HIGH).max(4.0) * grown;
        div()
            .flex_1()
            .h(px(high))
            .rounded(px(3.0))
            .bg(if *v > 0.0 { tint } else { c.surface_3 })
    });
    let hours = (values.len() as f64 * nowcast.step_min / 60.0).round() as u32;
    let ticks = (0..=hours).map(|n| match n {
        0 => small(cx).child(s::weather_now(lang)),
        _ => small(cx).child(s::weather_hours(lang, n)),
    });
    div()
        .pr(px(12.0))
        .child(
            div()
                .flex()
                .items_end()
                .gap(px(3.0))
                .h(px(HIGH))
                .mt(px(4.0))
                .mb(px(6.0))
                .children(bars),
        )
        .child(div().flex().justify_between().children(ticks))
}
