use std::time::Instant;

use gpui::prelude::*;
use gpui::{div, px, App, ElementId, SharedString, Window};

use super::{font_size, run, text_width, FULL};
use crate::motion::{Spring, HOVER};

#[derive(IntoElement)]
pub struct Roll {
    id: ElementId,
    text: SharedString,
}

struct Cell {
    text: SharedString,
    /// 旧字 起始偏移 起始不透明度
    old: Option<(SharedString, f32, f32)>,
    t: Spring,
}

struct State {
    text: SharedString,
    cells: Vec<Cell>,
    up: bool,
}

impl Roll {
    pub fn new(id: impl Into<ElementId>, text: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            text: text.into(),
        }
    }
}

fn numeric(text: &str) -> bool {
    text.contains(|c: char| c.is_ascii_digit())
        && text
            .chars()
            .all(|c| c.is_ascii_digit() || ":.,/%°+-− ".contains(c))
}

fn digits(text: &str) -> u64 {
    text.chars()
        .filter_map(|c| c.to_digit(10))
        .fold(0, |sum: u64, d| {
            sum.saturating_mul(10).saturating_add(d.into())
        })
}

fn split(text: &SharedString) -> Vec<SharedString> {
    if numeric(text) {
        text.chars().map(|c| c.to_string().into()).collect()
    } else {
        vec![text.clone()]
    }
}

impl State {
    fn new(text: SharedString, now: Instant) -> Self {
        let cells = split(&text).into_iter().map(|text| Cell {
            text,
            old: None,
            t: Spring::at(FULL, now),
        });
        Self {
            cells: cells.collect(),
            text,
            up: true,
        }
    }

    fn change(&mut self, text: &SharedString, now: Instant) {
        self.up = !(numeric(text) && numeric(&self.text)) || digits(text) > digits(&self.text);
        self.text = text.clone();
        let next = split(text);
        let mut old = std::mem::take(&mut self.cells);
        // 按个位对齐
        while old.len() > next.len() {
            old.remove(0);
        }
        while old.len() < next.len() {
            old.insert(
                0,
                Cell {
                    text: SharedString::default(),
                    old: None,
                    t: Spring::at(FULL, now),
                },
            );
        }
        for (mut cell, text) in old.into_iter().zip(next) {
            if cell.text != text {
                let t = cell.t.value() / FULL;
                let shift = if cell.old.is_some() { 1.0 - t } else { 0.0 };
                cell.old = Some((std::mem::replace(&mut cell.text, text), shift, t));
                cell.t.place(0.0, now);
                cell.t.aim(FULL, HOVER, now);
            }
            self.cells.push(cell);
        }
    }
}

impl RenderOnce for Roll {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let now = cx.background_executor().now();
        let text = self.text;
        let state = window.use_keyed_state((self.id.clone(), "roll"), cx, |_, _| {
            State::new(text.clone(), now)
        });
        let whole = !numeric(&text);
        // 字体没有等宽数字
        let wide = text_width(&"0".into(), window);
        let far = font_size(window) * 0.75;
        let cells: Vec<_> = state.update(cx, |state, cx| {
            if state.text != text {
                state.change(&text, now);
            }
            let mut springs: Vec<_> = state.cells.iter_mut().map(|cell| &mut cell.t).collect();
            run(&mut springs, window, cx);
            let sign = if state.up { 1.0 } else { -1.0 };
            let cells = state.cells.iter().map(|cell| {
                let t = cell.t.value() / FULL;
                let old = cell.old.clone().filter(|_| t < 1.0);
                (cell.text.clone(), old, t, sign * far)
            });
            cells.collect()
        });
        div()
            .id(self.id)
            .flex()
            .min_w_0()
            .whitespace_nowrap()
            .children(cells.into_iter().map(|(text, old, t, far)| {
                div()
                    .relative()
                    .map(|el| if whole { el.min_w_0() } else { el.flex_none() })
                    .when(!whole && numeric(&text), |el| el.w(px(wide)).text_center())
                    .children(old.map(|(old, shift, shown)| {
                        div()
                            .absolute()
                            .left_0()
                            .when(!whole, |el| el.w_full())
                            .top(px(far * (shift * (1.0 - t) - t)))
                            .opacity(shown * (1.0 - t * 1.6).max(0.0))
                            .child(old)
                    }))
                    .child(
                        div()
                            .relative()
                            .top(px(far * (1.0 - t)))
                            .opacity(t)
                            .when(whole, |el| el.truncate())
                            .child(text),
                    )
            }))
    }
}
