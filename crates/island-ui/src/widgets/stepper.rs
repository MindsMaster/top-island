use std::ops::RangeInclusive;

use gpui::prelude::*;
use gpui::{
    div, px, App, Context, ElementId, Entity, Focusable, KeyDownEvent, MouseButton, SharedString,
    Subscription, Window,
};

use super::{mix, Act, InputEvent, Tap, TextInput};
use crate::look::{icon, Look};

#[derive(IntoElement)]
pub struct Stepper {
    id: ElementId,
    value: i32,
    range: RangeInclusive<i32>,
    step: i32,
    unit: SharedString,
    pub(super) act: Option<Act<i32>>,
}

struct State {
    input: Entity<TextInput>,
    value: i32,
    range: RangeInclusive<i32>,
    act: Option<Act<i32>>,
    _watch: Subscription,
}

impl State {
    fn new(
        value: i32,
        range: RangeInclusive<i32>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let digits = range.end().to_string().len();
        let input = cx.new(|cx| {
            let mut input = TextInput::new(cx).digits(digits).fit().cancels();
            input.set_text(value.to_string(), cx);
            input
        });
        let watch = cx.subscribe_in(&input, window, |this, _, event, window, cx| match event {
            InputEvent::Submit => window.blur(cx),
            InputEvent::Cancel => this.show(this.value, cx),
            InputEvent::Blur => {
                let next = this.typed(cx);
                this.show(next, cx);
                if let Some(act) = this.act.clone().filter(|_| next != this.value) {
                    this.value = next;
                    act(&next, window, cx);
                }
            }
            InputEvent::Change => {}
        });
        Self {
            input,
            value,
            range,
            act: None,
            _watch: watch,
        }
    }

    fn typed(&self, cx: &App) -> i32 {
        let typed = self.input.read(cx).text().parse().unwrap_or(self.value);
        typed.clamp(*self.range.start(), *self.range.end())
    }

    fn show(&self, value: i32, cx: &mut Context<Self>) {
        self.input
            .update(cx, |input, cx| input.set_text(value.to_string(), cx));
    }
}

impl Stepper {
    pub fn new(id: impl Into<ElementId>, value: i32, range: RangeInclusive<i32>) -> Self {
        Self {
            id: id.into(),
            value,
            range,
            step: 1,
            unit: SharedString::default(),
            act: None,
        }
    }

    pub fn step(mut self, step: i32) -> Self {
        self.step = step;
        self
    }

    pub fn unit(mut self, unit: impl Into<SharedString>) -> Self {
        self.unit = unit.into();
        self
    }
}

impl RenderOnce for Stepper {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let c = Look::get(cx).palette();
        let (value, step) = (self.value, self.step);
        let (low, high) = (*self.range.start(), *self.range.end());
        let state = window.use_keyed_state((self.id.clone(), "input"), cx, |window, cx| {
            State::new(value, low..=high, window, cx)
        });
        let input = state.update(cx, |state, cx| {
            state.act = self.act.clone();
            state.range = low..=high;
            if state.value != value {
                state.value = value;
                state.show(value, cx);
            }
            state.input.clone()
        });
        let act = self.act;
        let base = self.id.clone();
        let button = |name: &'static str, next: i32| {
            let off = next == value;
            let act = act.clone();
            Tap::new((base.clone(), name))
                .fill(
                    gpui::transparent_black(),
                    c.surface_3,
                    mix(c.surface_3, c.ink_1, 0.12),
                )
                .round(10.0)
                .sink(1.0)
                .label(name)
                .disabled(off)
                .flex()
                .items_center()
                .justify_center()
                .w(px(32.0))
                .h_full()
                .child(icon(
                    name,
                    16.0,
                    if off { c.ink_3.opacity(0.5) } else { c.ink_1 },
                ))
                .when_some(act, |el, act| {
                    el.on_click(move |_, window, cx| act(&next, window, cx))
                })
        };
        let focus = input.focus_handle(cx);
        let keys = act.clone();
        div()
            .id(self.id.clone())
            .flex()
            .flex_none()
            .items_center()
            .h(px(28.0))
            .rounded(px(10.0))
            .bg(c.surface_2)
            .on_key_down(move |event: &KeyDownEvent, window, cx| {
                let by = match event.keystroke.key.as_str() {
                    "up" => step,
                    "down" => -step,
                    _ => return,
                };
                let next = state.update(cx, |state, cx| {
                    let next = (state.typed(cx) + by).clamp(low, high);
                    state.show(next, cx);
                    next
                });
                if let Some(act) = &keys {
                    act(&next, window, cx);
                }
                cx.stop_propagation();
            })
            .child(button("minus", (value - step).max(low)))
            .child(
                div()
                    .id((self.id, "value"))
                    .flex()
                    .items_center()
                    .justify_center()
                    .w(px(52.0))
                    .h_full()
                    .cursor_text()
                    .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                        window.focus(&focus, cx);
                        cx.stop_propagation();
                    })
                    .child(input)
                    .child(self.unit),
            )
            .child(button("plus", (value + step).min(high)))
    }
}
