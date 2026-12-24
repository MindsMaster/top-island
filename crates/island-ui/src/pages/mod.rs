use std::time::{Duration, Instant};

use gpui::prelude::*;
use gpui::{div, px, App, Div, FontWeight, SharedString, Window};
use island_state::notices::{ago, Ago};
use island_state::Lang;
use jiff::ZonedDateTime;

use crate::motion::{Spring, FULL};
use crate::strings as s;

pub mod agents;
pub mod alarm;
pub mod calendar;
pub mod clipboard;
pub mod messages;
pub mod music;
pub mod tasks;
pub mod weather;

pub const PAGE: (f32, f32) = (480.0, 208.0);
pub const PAD: f32 = 12.0;
pub const BODY: (f32, f32) = (PAGE.0 - PAD * 2.0, PAGE.1 - PAD * 2.0);
pub const CAP: f32 = 40.0;
/// 内容出现这么久才接点击
const SETTLE: Duration = Duration::from_millis(200);

pub fn settled(came: Instant, window: &Window, cx: &App) -> bool {
    let now = cx.background_executor().now();
    let done = now.saturating_duration_since(came) >= SETTLE;
    if !done {
        window.request_animation_frame();
    }
    done
}

/// 依次为内容与空白页的不透明度
pub fn turn(full: &Spring) -> (f32, f32) {
    let full = full.value() / FULL;
    ((full * 2.0 - 1.0).max(0.0), (1.0 - full * 2.0).max(0.0))
}

pub const WIDEST: f32 = 800.0;

pub fn cap() -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(8.0))
        .h(px(CAP))
        .px(px(16.0))
        .text_size(px(14.0))
        .font_weight(FontWeight::SEMIBOLD)
        .whitespace_nowrap()
}

pub fn cap_text() -> Div {
    div().max_w(px(196.0)).truncate()
}

pub fn when(at: i64, now: &ZonedDateTime, lang: Lang) -> SharedString {
    match ago(at, now) {
        Ago::Now => s::time_just_now(lang).into(),
        Ago::Minutes(n) => s::time_minutes_ago(lang, n),
        Ago::Hours(n) => s::time_hours_ago(lang, n),
        Ago::Date {
            month,
            day,
            hour,
            minute,
        } => format!("{month}/{day} {hour:02}:{minute:02}").into(),
    }
}
