use std::cell::Cell;
use std::ops::RangeInclusive;
use std::rc::Rc;

use gpui::prelude::*;
use gpui::{div, px, relative, App, ElementId, FocusHandle, Hsla, KeyDownEvent, Role, Window};

use super::{grab, mix, ring, run, Act, Grab, FULL};
use crate::look::Look;
use crate::motion::{Spring, HOVER};

#[derive(IntoElement)]
pub struct Slider {
    id: ElementId,
    value: f32,
    range: RangeInclusive<f32>,
    step: f32,
    tint: Option<Hsla>,
    held: Option<Rc<Cell<bool>>>,
    pub(super) drag: Option<Act<f32>>,
    pub(super) act: Option<Act<f32>>,
    pub(super) cancel: Option<Act<()>>,
}

struct State {
    held: Rc<Cell<bool>>,
    at: f32,
    hovered: bool,
    thick: Spring,
    focus: FocusHandle,
}

impl Slider {
    /// 没有 on_change 即只读
    pub fn new(id: impl Into<ElementId>, value: f32, range: RangeInclusive<f32>) -> Self {
        Self {
            id: id.into(),
            value,
            step: (range.end() - range.start()) / 100.0,
            range,
            tint: None,
            held: None,
            drag: None,
            act: None,
            cancel: None,
        }
    }

    pub fn step(mut self, step: f32) -> Self {
        self.step = step;
        self
    }

    pub fn tint(mut self, tint: Hsla) -> Self {
        self.tint = Some(tint);
        self
    }

    /// 外面置否即作废这次拖动
    pub fn held(mut self, held: &Rc<Cell<bool>>) -> Self {
        self.held = Some(held.clone());
        self
    }
}

impl RenderOnce for Slider {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let c = Look::get(cx).palette();
        let now = cx.background_executor().now();
        let state = window.use_keyed_state((self.id.clone(), "drag"), cx, |_, cx| State {
            held: self.held.unwrap_or_default(),
            at: self.value,
            hovered: false,
            thick: Spring::at(0.0, now),
            focus: cx.focus_handle(),
        });
        let live = self.act.is_some();
        let (at, thick, focus, held) = state.update(cx, |state, cx| {
            state.held.set(live && state.held.get());
            if !state.held.get() {
                state.at = self.value;
            }
            let thick = live && (state.hovered || state.held.get());
            state.thick.aim(if thick { FULL } else { 0.0 }, HOVER, now);
            run(&mut [&mut state.thick], window, cx);
            let focus = state.focus.clone().tab_stop(live);
            (
                state.at,
                state.thick.value() / FULL,
                focus,
                state.held.clone(),
            )
        });
        let (start, end) = (*self.range.start(), *self.range.end());
        let part = if end > start {
            ((at - start) / (end - start)).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let height = 4.0 + 4.0 * thick;
        let tint = self.tint.unwrap_or(c.ink_1);
        let focused = focus.is_focused(window);
        let selector = self.id.to_string();
        div()
            .id(self.id)
            .debug_selector(|| selector)
            .role(Role::Slider)
            .aria_numeric_value(at.into())
            .aria_min_numeric_value(start.into())
            .aria_max_numeric_value(end.into())
            .relative()
            .flex()
            .flex_1()
            .items_center()
            .min_w_0()
            .h(px(24.0))
            .child(
                div()
                    .relative()
                    .w_full()
                    .h(px(height))
                    .rounded(px(height / 2.0))
                    .bg(mix(c.surface_3, c.ink_1, 0.06 * thick))
                    .child(
                        div()
                            .h_full()
                            .w(relative(part))
                            .min_w(px(if part > 0.0 { height } else { 0.0 }))
                            .rounded(px(height / 2.0))
                            .bg(tint),
                    ),
            )
            .when(focused, |el| el.child(ring(12.0, 4.0, window, cx)))
            .when_some(self.act, |el, act| {
                let (step, drag, keys) = (self.step, self.drag, act.clone());
                let cancel = self.cancel;
                let (hover, value) = (state.clone(), self.value);
                el.cursor_pointer()
                    .track_focus(&focus)
                    .on_hover(move |inside, _, cx| {
                        hover.update(cx, |state, cx| {
                            state.hovered = *inside;
                            cx.notify();
                        });
                    })
                    .on_key_down(move |event: &KeyDownEvent, window, cx| {
                        let next = match event.keystroke.key.as_str() {
                            "right" | "up" => value + step,
                            "left" | "down" => value - step,
                            "home" => start,
                            "end" => end,
                            _ => return,
                        };
                        keys(&next.clamp(start, end), window, cx);
                        cx.stop_propagation();
                    })
                    .child(grab(held, move |phase, at, bounds, window, cx| {
                        if phase == Grab::Cancel {
                            state.update(cx, |_, cx| cx.notify());
                            if let Some(cancel) = &cancel {
                                cancel(&(), window, cx);
                            }
                            return;
                        }
                        let part = ((at.x - bounds.left()) / bounds.size.width).clamp(0.0, 1.0);
                        let next = start + (end - start) * part;
                        state.update(cx, |state, cx| {
                            state.at = next;
                            cx.notify();
                        });
                        match phase {
                            Grab::End => act(&next, window, cx),
                            _ => {
                                if phase == Grab::Start {
                                    window.focus(&focus, cx);
                                }
                                if let Some(drag) = &drag {
                                    drag(&next, window, cx);
                                }
                            }
                        }
                    }))
            })
    }
}
