use gpui::prelude::*;
use gpui::{
    div, linear_color_stop, linear_gradient, px, App, ColorSpace, Div, FontWeight, Hsla,
    SharedString,
};
use island_state::weather::art;
use island_state::{tone, Page};

use super::{chance, small, POP_MIN, TALL};
use crate::assets::sky;
use crate::look::{hex, Look};
use crate::strings as s;
use crate::Store;

const HUES: [(f32, f32); 5] = [
    (-10.0, 262.0),
    (5.0, 225.0),
    (18.0, 150.0),
    (26.0, 88.0),
    (34.0, 48.0),
];

fn warmth(temp: i32, light: bool) -> Hsla {
    let temp = (temp as f32).clamp(HUES[0].0, HUES[4].0);
    let i = HUES[1..4].iter().filter(|(at, _)| *at < temp).count();
    let ((t0, h0), (t1, h1)) = (HUES[i], HUES[i + 1]);
    let hue = (h0 + (h1 - h0) * (temp - t0) / (t1 - t0)).round();
    hex(tone::rgb(
        if light { 0.65 } else { 0.8 },
        0.12,
        f64::from(hue),
    ))
}

/// 依次为条上方留白与条长
fn span(room: f32, above: i32, tall: i32, below: i32) -> (f32, f32) {
    let all = (above + tall + below) as f32;
    let bar = room * tall as f32 / all.max(1.0);
    if bar >= 4.0 {
        return (room * above as f32 / all, bar);
    }
    let top = match above + below {
        0 => 0.5,
        rest => above as f32 / rest as f32,
    };
    ((room - 4.0) * top, 4.0)
}

pub fn week(store: &Store, grown: f32, cx: &App) -> Div {
    let look = Look::get(cx);
    let tint = store.page_skin(Page::Weather, cx).tint;
    let lang = store.lang();
    let days = &store.model.weather.detail.daily;
    let lo = days.iter().map(|d| d.lo).min().unwrap_or_default();
    let hi = days.iter().map(|d| d.hi).max().unwrap_or_default();
    let wet = days.iter().any(|d| d.pop >= POP_MIN);
    let room = TALL - 16.0 - 28.0 - 32.0 - if wet { 14.0 } else { 0.0 };
    let columns = days.iter().enumerate().map(|(i, d)| {
        let name: SharedString = if i == 0 {
            s::weather_today(lang).into()
        } else {
            let day = s::weekdays(lang)[d.weekday.to_sunday_zero_offset() as usize];
            s::weather_weekday(lang, day)
        };
        let (above, bar) = span(room, hi - d.hi, d.hi - d.lo, d.lo - lo);
        div()
            .flex()
            .flex_1()
            .flex_col()
            .items_center()
            .min_w_0()
            .child(small(cx).line_height(px(16.0)).child(name))
            .child(sky(art(d.kind, false), 28.0))
            .when(wet, |el| el.child(chance(d.pop, tint)))
            .child(
                div()
                    .mt(px(above))
                    .ml(px(4.0))
                    .line_height(px(16.0))
                    .font_weight(FontWeight::MEDIUM)
                    .child(format!("{}°", d.hi)),
            )
            .child(
                div().flex().flex_none().items_end().h(px(bar)).child(
                    div()
                        .w(px(6.0))
                        .h(px(bar * grown))
                        .rounded(px(3.0))
                        .bg(linear_gradient(
                            180.0,
                            linear_color_stop(warmth(d.hi, look.light), 0.0),
                            linear_color_stop(warmth(d.lo, look.light), 1.0),
                        )
                        .color_space(ColorSpace::Oklab)),
                ),
            )
            .child(
                small(cx)
                    .ml(px(4.0))
                    .line_height(px(16.0))
                    .child(format!("{}°", d.lo)),
            )
    });
    div().flex().h(px(TALL)).children(columns)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn warmth_follows_the_stops() {
        for (temp, dark, light) in [
            (5, 0x58cef8, 0x139ec6),
            (18, 0x83d494, 0x53a367),
            (26, 0xdeb95c, 0xae8a26),
            (34, 0xfda578, 0xca774a),
        ] {
            assert_eq!(warmth(temp, false), hex(dark), "{temp}");
            assert_eq!(warmth(temp, true), hex(light), "{temp}");
        }
        assert_eq!(warmth(-40, false), warmth(-10, false));
        assert_eq!(warmth(50, false), warmth(34, false));
    }

    #[test]
    fn bars_share_the_room() {
        assert_eq!(span(60.0, 2, 3, 1), (20.0, 30.0));
        assert_eq!(span(60.0, 0, 0, 0), (28.0, 4.0));
        assert_eq!(span(60.0, 7, 0, 7), (28.0, 4.0));
        let (above, bar) = span(60.0, 60, 1, 0);
        assert_eq!((above, bar), (56.0, 4.0));
    }
}
