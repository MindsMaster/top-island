use gpui::prelude::*;
use gpui::{div, px, App, Div, FontWeight, SharedString};
use island_state::weather::Detail;

use super::{small, TALL};
use crate::strings as s;
use crate::widgets::LongText;
use crate::Store;

const COLUMNS: usize = 4;
const CELL: f32 = 36.0;

type Cell = (&'static str, SharedString, bool);

pub fn cells(store: &Store) -> Vec<Cell> {
    let lang = store.lang();
    let Detail {
        feels,
        humidity,
        wind,
        uv,
        visibility,
        air,
        daily,
        ..
    } = &store.model.weather.detail;
    let sun = daily.first();
    // 数据源给的文字长短不定 由它让宽
    let all = [
        (
            s::weather_feels(lang),
            feels.map(|v| format!("{v}°")),
            false,
        ),
        (
            s::weather_humidity(lang),
            humidity.map(|v| format!("{v}%")),
            false,
        ),
        (s::weather_wind(lang), Some(wind.clone()), true),
        (s::weather_uv(lang), Some(uv.clone()), true),
        (
            s::weather_sunrise(lang),
            sun.map(|d| d.sunrise.clone()),
            false,
        ),
        (
            s::weather_sunset(lang),
            sun.map(|d| d.sunset.clone()),
            false,
        ),
        (
            s::weather_visibility(lang),
            visibility.map(|v| format!("{v} km")),
            false,
        ),
        (s::weather_air(lang), Some(air.clone()), true),
    ];
    all.into_iter()
        .filter_map(|(name, value, loose)| {
            let value = value.filter(|v| !v.is_empty())?;
            Some((name, value.into(), loose))
        })
        .collect()
}

pub fn more(store: &Store, cx: &App) -> Div {
    let cells = cells(store);
    let rows = cells.len().div_ceil(COLUMNS) as f32;
    let gap = (TALL - rows * CELL) / (rows + 1.0);
    let columns = (0..COLUMNS).map(|i| {
        let column: Vec<_> = cells.iter().skip(i).step_by(COLUMNS).cloned().collect();
        let loose = column.iter().any(|(_, _, loose)| *loose);
        div()
            .flex()
            .flex_col()
            .gap(px(gap))
            .when(loose, |el| el.min_w_0())
            .when(!loose, |el| el.flex_none())
            .children(column.into_iter().map(|(name, value, _)| {
                div().h(px(CELL)).child(small(cx).child(name)).child(
                    div()
                        .line_height(px(18.0))
                        .font_weight(FontWeight::MEDIUM)
                        .child(LongText::new(name, value)),
                )
            }))
    });
    div()
        .flex()
        .justify_between()
        .gap(px(12.0))
        .h(px(TALL))
        .pt(px(gap))
        .pr(px(12.0))
        .children(columns)
}
