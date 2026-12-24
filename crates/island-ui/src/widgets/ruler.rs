use gpui::prelude::*;
use gpui::{
    div, px, App, ElementId, FocusHandle, FontWeight, Hsla, KeyDownEvent, Role, ScrollEvent, Window,
};

use super::{grab, mix, ring, run, Act, Grab};
use crate::deck::Step;
use crate::look::Look;
use crate::motion::{Spring, HOVER};

/// 前十分钟每分钟一格
const STOPS: [u32; 24] = [
    1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 15, 20, 25, 30, 35, 40, 45, 50, 55, 60, 75, 90, 105, 120,
];
const LABELS: [u32; 6] = [1, 5, 10, 30, 60, 120];
const SHORT: f32 = 12.0;
const TALL: f32 = 18.0;

#[derive(IntoElement)]
pub struct Ruler {
    id: ElementId,
    value: u32,
    max: u32,
    tint: Option<Hsla>,
    pub(super) act: Option<Act<u32>>,
}

struct State {
    held: std::rc::Rc<std::cell::Cell<bool>>,
    ticks: [Spring; STOPS.len()],
    focus: FocusHandle,
    wheel: Step,
}

impl Ruler {
    pub fn new(id: impl Into<ElementId>, value: u32, max: u32) -> Self {
        Self {
            id: id.into(),
            value,
            max,
            tint: None,
            act: None,
        }
    }

    pub fn tint(mut self, tint: Hsla) -> Self {
        self.tint = Some(tint);
        self
    }
}

impl RenderOnce for Ruler {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let c = Look::get(cx).palette();
        let now = cx.background_executor().now();
        let at = STOPS
            .iter()
            .position(|stop| *stop >= self.value)
            .unwrap_or(STOPS.len() - 1);
        let tall = |i: usize| if i == at { TALL } else { SHORT };
        let state = window.use_keyed_state((self.id.clone(), "ticks"), cx, |_, cx| State {
            held: Default::default(),
            ticks: std::array::from_fn(|i| Spring::at(tall(i), now)),
            focus: cx.focus_handle().tab_stop(true),
            wheel: Step::default(),
        });
        let (ticks, focus, held) = state.update(cx, |state, cx| {
            for (i, tick) in state.ticks.iter_mut().enumerate() {
                tick.aim(tall(i), HOVER, now);
            }
            run(&mut state.ticks.iter_mut().collect::<Vec<_>>(), window, cx);
            let heights = state.ticks.map(|t| t.value());
            (heights, state.focus.clone(), state.held.clone())
        });
        let tint = self.tint.unwrap_or(c.ink_1);
        let focused = focus.is_focused(window);
        let selector = self.id.to_string();
        let marks = STOPS.iter().enumerate().map(|(i, stop)| {
            let on = i <= at;
            div()
                .relative()
                .flex()
                .flex_1()
                .justify_center()
                .child(
                    div()
                        .absolute()
                        .top(px(4.0))
                        .w(px(2.0))
                        .h(px(ticks[i]))
                        .rounded(px(1.0))
                        .bg(if on {
                            tint
                        } else {
                            mix(c.surface_3, c.ink_1, 0.1)
                        }),
                )
                .when(LABELS.contains(stop), |el| {
                    // 数字比格子宽 须两侧外扩才居中
                    el.child(
                        div()
                            .absolute()
                            .bottom_0()
                            .left(px(-12.0))
                            .right(px(-12.0))
                            .flex()
                            .justify_center()
                            .text_size(px(12.0))
                            .line_height(px(14.0))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(c.ink_2)
                            .child(stop.to_string()),
                    )
                })
        });
        div()
            .id(self.id)
            .debug_selector(|| selector)
            .role(Role::Slider)
            .aria_numeric_value(self.value.into())
            .aria_min_numeric_value(1.0)
            .aria_max_numeric_value(self.max.into())
            .relative()
            .flex()
            .w_full()
            .h(px(40.0))
            .children(marks)
            .when(focused, |el| el.child(ring(14.0, 10.0, window, cx)))
            .when_some(self.act, |el, act| {
                let (value, max) = (self.value, self.max);
                let step = move |by: i32| value.saturating_add_signed(by).clamp(1, max);
                let (keys, wheel) = (act.clone(), act.clone());
                el.cursor_col_resize()
                    .track_focus(&focus)
                    .on_key_down(move |event: &KeyDownEvent, window, cx| {
                        let by = match event.keystroke.key.as_str() {
                            "right" | "up" => 1,
                            "left" | "down" => -1,
                            _ => return,
                        };
                        keys(&step(by), window, cx);
                        cx.stop_propagation();
                    })
                    .on_scroll(move |event: &ScrollEvent, window, cx| {
                        let by = state.update(cx, |state, _| state.wheel.turn(event.delta));
                        if by != 0 {
                            wheel(&step(by), window, cx);
                        }
                        cx.stop_propagation();
                    })
                    .child(grab(held, move |phase, at, bounds, window, cx| {
                        if phase == Grab::Cancel {
                            return;
                        }
                        if phase == Grab::Start {
                            window.focus(&focus, cx);
                        }
                        let part = (at.x - bounds.left()) / bounds.size.width;
                        let i = (part * STOPS.len() as f32).max(0.0) as usize;
                        let next = STOPS[i.min(STOPS.len() - 1)];
                        if next != value {
                            act(&next, window, cx);
                        }
                    }))
            })
    }
}
