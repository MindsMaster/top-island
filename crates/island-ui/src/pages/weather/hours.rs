use gpui::prelude::*;
use gpui::{
    canvas, div, fill, point, px, size, App, Bounds, Div, FontWeight, LineCap, PathBuilder,
    PathStyle, SharedString, StrokeOptions, TextAlign, TextRun, Window,
};
use island_state::weather::{art, Weather};

use super::{chance, small, POP_MIN, SIDE};
use crate::assets::sky;
use crate::look::Look;
use crate::strings as s;
use crate::Store;

const HIGH: f32 = 80.0;

struct Column {
    label: SharedString,
    temp: i32,
    art: &'static str,
    pop: i32,
}

fn columns(weather: &Weather, temp: i32, store: &Store, cx: &App) -> Vec<Column> {
    let lang = store.lang();
    let night = weather.is_night(store.now(cx).wall.hour());
    let now = Column {
        label: s::weather_now(lang).into(),
        temp,
        art: art(weather.kind, night),
        pop: 0,
    };
    let hours = weather.detail.hourly.iter().skip(2).step_by(3).take(6);
    let later = hours.map(|h| Column {
        label: s::weather_hour(lang, h.hour),
        temp: h.temp,
        art: art(h.kind, h.night),
        pop: h.pop,
    });
    std::iter::once(now).chain(later).collect()
}

fn points(temps: &[i32]) -> Vec<(f32, f32)> {
    let (lo, hi) = temps
        .iter()
        .fold((i32::MAX, i32::MIN), |(lo, hi), t| (lo.min(*t), hi.max(*t)));
    let step = SIDE / temps.len() as f32;
    let place = |(i, temp): (usize, &i32)| {
        let up = if hi == lo {
            0.5
        } else {
            (temp - lo) as f32 / (hi - lo) as f32
        };
        (step * (i as f32 + 0.5), HIGH - 8.0 - up * (HIGH - 34.0))
    };
    temps.iter().enumerate().map(place).collect()
}

fn chart(temps: Vec<i32>, cx: &App) -> Div {
    let c = Look::get(cx).palette();
    let draw = canvas(
        |_, _, _| {},
        move |bounds, (), window: &mut Window, cx| {
            let at = |(x, y): (f32, f32)| bounds.origin + point(px(x), px(y));
            let points = points(&temps);
            let mut path = PathBuilder::default().with_style(PathStyle::Stroke(StrokeOptions {
                line_width: 2.0,
                line_cap: LineCap::Round,
                ..Default::default()
            }));
            path.move_to(at(points[0]));
            for i in 1..points.len() {
                let (from, to) = (points[i - 1], points[i]);
                let before = points[i.saturating_sub(2)];
                let after = points[(i + 1).min(points.len() - 1)];
                path.cubic_bezier_to(
                    at(to),
                    at((
                        from.0 + (to.0 - before.0) / 6.0,
                        from.1 + (to.1 - before.1) / 6.0,
                    )),
                    at((
                        to.0 - (after.0 - from.0) / 6.0,
                        to.1 - (after.1 - from.1) / 6.0,
                    )),
                );
            }
            if let Ok(path) = path.build() {
                window.paint_path(path, c.ink_3);
            }
            let dot = Bounds::centered_at(at(points[0]), size(px(6.0), px(6.0)));
            window.paint_quad(fill(dot, c.ink_1).corner_radii(px(3.0)));

            let style = window.text_style();
            let font_size = style.font_size.to_pixels(window.rem_size());
            for (temp, (x, y)) in temps.iter().zip(points) {
                let text = SharedString::from(format!("{temp}°"));
                let run = TextRun {
                    len: text.len(),
                    font: style.font(),
                    color: c.ink_1,
                    background_color: None,
                    underline: None,
                    strikethrough: None,
                };
                let line = window
                    .text_system()
                    .shape_line(text, font_size, &[run], None);
                let left = x - f32::from(line.width()) / 2.0;
                let top = y - 8.0 - f32::from(line.ascent);
                let _ = line.paint(
                    at((left, top)),
                    line.ascent + line.descent,
                    TextAlign::Left,
                    None,
                    window,
                    cx,
                );
            }
        },
    );
    div()
        .w(px(SIDE))
        .h(px(HIGH))
        .font_weight(FontWeight::MEDIUM)
        .child(draw.size_full())
}

fn line<E: IntoElement>(cells: impl Iterator<Item = E>) -> Div {
    div()
        .flex()
        .w(px(SIDE))
        .children(cells.map(|cell| div().flex().flex_1().min_w_0().justify_center().child(cell)))
}

pub fn hours(store: &Store, temp: i32, cx: &App) -> Div {
    let tint = store.page_skin(island_state::Page::Weather, cx).tint;
    let all = columns(&store.model.weather, temp, store, cx);
    let wet = all.iter().any(|c| c.pop >= POP_MIN);
    let gap = if wet { 4.0 } else { 11.0 };
    div()
        .flex()
        .flex_col()
        .child(line(all.iter().map(|c| sky(c.art, 28.0))))
        .when(wet, |el| {
            el.child(line(all.iter().map(|c| chance(c.pop, tint))))
        })
        .child(chart(all.iter().map(|c| c.temp).collect(), cx).my(px(gap)))
        .child(line(all.iter().map(|c| small(cx).child(c.label.clone()))))
}
