use gpui::prelude::*;
use gpui::{div, px, App, Div, ElementId, Entity, FontWeight, Hsla, SharedString};
use island_state::tasks::{week_names, Cell, Month};
use jiff::civil::Date;

use super::Panel;
use crate::look::Look;
use crate::widgets::{LongText, Tap};

pub const WIDTH: f32 = 220.0;
const TALL: f32 = 184.0;
const HEAD: f32 = 20.0;
const COLUMN: f32 = 216.0 / 7.0;
const SIDE: f32 = 28.0;
const LINE: f32 = 26.0;

/// start 为周一或一号
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct View {
    pub week: bool,
    pub start: Date,
}

impl View {
    pub fn new(month: &Month, week: bool) -> Self {
        let start = if week {
            let lead = i32::from(month.selected.weekday().to_monday_zero_offset());
            month.selected.saturating_sub(jiff::Span::new().days(lead))
        } else {
            month.first
        };
        Self { week, start }
    }

    /// 只比先后 周排在月之前
    pub fn order(self) -> i32 {
        let day = i32::from(self.start.year()) * 366 + i32::from(self.start.day_of_year());
        if self.week {
            day - 4_000_000
        } else {
            day
        }
    }
}

pub fn draw(panel: &Entity<Panel>, view: View, cx: &App) -> Div {
    if view.week {
        week(panel, view, cx)
    } else {
        month(panel, view, cx)
    }
}

fn spot(panel: &Entity<Panel>, view: View, date: Date, on: bool, cx: &App) -> Tap {
    let c = Look::get(cx).palette();
    let (rest, hot) = if on {
        (c.surface_3, c.surface_3)
    } else {
        (gpui::transparent_black(), c.surface_2)
    };
    let id = ElementId::from(SharedString::from(date.to_string()));
    let to = panel.clone();
    let tap = Tap::new((id, if on { "on" } else { "off" }))
        .fill(rest, hot, c.surface_3)
        .round(8.0)
        .label(date.to_string())
        .on_click(move |_, window, cx| {
            to.update(cx, |panel, cx| {
                window.focus(&panel.spot, cx);
                panel.pick(date, cx);
            });
        });
    let panel = panel.read(cx);
    if on && view == panel.view(cx) {
        tap.focus(&panel.spot)
    } else {
        tap.quiet()
    }
}

fn month(panel: &Entity<Panel>, view: View, cx: &App) -> Div {
    let look = Look::get(cx);
    let c = look.palette();
    let (cells, selected) = {
        let panel = panel.read(cx);
        let page = Month::new(view.start);
        let tasks = &panel.store.read(cx).model.tasks.list;
        (page.cells(tasks, panel.today), panel.selected(view, cx))
    };
    let tall = (TALL - HEAD) / (cells.len() / 7) as f32;
    let names =
        week_names(look.lang).map(|name| div().flex_none().w(px(COLUMN)).text_center().child(name));
    let day = |cell: &Cell| {
        let on = cell.date == selected;
        let ink = match (cell.today, cell.other) {
            (true, _) => c.surface,
            (_, true) => c.ink_3,
            _ => c.ink_1,
        };
        let name = cell.date.to_string();
        let mut tap = spot(panel, view, cell.date, on, cx)
            .flex()
            .items_center()
            .justify_center()
            .size_full()
            .text_color(ink)
            .when(on || cell.today, |el| el.font_weight(FontWeight::SEMIBOLD))
            .child(div().relative().child(cell.date.day().to_string()));
        if cell.today {
            tap = tap.fill(c.ink_1, c.ink_1, c.ink_1);
        }
        let dot = div()
            .absolute()
            .left(px(12.0))
            .bottom(px(2.0))
            .size(px(4.0))
            .rounded(px(2.0))
            .bg(ink.opacity(0.7));
        div()
            .flex()
            .items_center()
            .justify_center()
            .flex_none()
            .w(px(COLUMN))
            .h(px(tall))
            .child(
                div()
                    .debug_selector(|| name)
                    .relative()
                    .w(px(SIDE))
                    .h(px(tall.min(SIDE)))
                    .when(on && cell.today, |el| {
                        el.child(
                            div()
                                .absolute()
                                .inset(px(-2.0))
                                .rounded(px(10.0))
                                .bg(c.surface_3),
                        )
                    })
                    .child(tap.when(cell.busy, |el| el.child(dot))),
            )
    };
    div()
        .ml(px(4.0))
        .child(sub(c.ink_2).flex().h(px(HEAD)).children(names))
        .children(
            cells
                .chunks(7)
                .map(|week| div().flex().children(week.iter().map(day))),
        )
}

fn week(panel: &Entity<Panel>, view: View, cx: &App) -> Div {
    let look = Look::get(cx);
    let c = look.palette();
    let (days, selected) = {
        let panel = panel.read(cx);
        let page = Month::new(view.start);
        let tasks = &panel.store.read(cx).model.tasks;
        let days = page.days(tasks, panel.today).map(|day| {
            let first = day.first.map(|task| SharedString::from(&task.text));
            (day.date, day.today, first, day.more)
        });
        (days, panel.selected(view, cx))
    };
    let names = week_names(look.lang);
    let lines = days
        .into_iter()
        .zip(names)
        .map(|((date, today, first, more), name)| {
            let key = date.to_string();
            let day = div()
                .flex_none()
                .w(px(24.0))
                .rounded(px(6.0))
                .text_size(px(13.0))
                .text_center()
                .font_weight(FontWeight::MEDIUM)
                .when(today, |el| {
                    el.bg(c.ink_1)
                        .text_color(c.surface)
                        .font_weight(FontWeight::SEMIBOLD)
                })
                .child(date.day().to_string());
            div().debug_selector(|| key).child(
                spot(panel, view, date, date == selected, cx)
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .w_full()
                    .h(px(LINE))
                    .px(px(12.0))
                    .text_size(px(12.0))
                    .child(sub(c.ink_2).relative().flex_none().w(px(28.0)).child(name))
                    .child(day.relative())
                    .child(
                        div()
                            .relative()
                            .flex_1()
                            .min_w_0()
                            .children(first.map(|text| LongText::new("first", text))),
                    )
                    .when(more > 0, |el| {
                        el.child(
                            sub(c.ink_2)
                                .relative()
                                .flex_none()
                                .child(format!("+{more}")),
                        )
                    }),
            )
        });
    div().w_full().children(lines)
}

pub fn sub(ink: Hsla) -> Div {
    div()
        .text_size(px(12.0))
        .line_height(px(18.0))
        .font_weight(FontWeight::MEDIUM)
        .text_color(ink)
}
