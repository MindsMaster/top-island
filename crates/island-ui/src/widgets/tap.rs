use std::time::Instant;

use gpui::prelude::*;
use gpui::{
    div, px, AnyElement, App, ClickEvent, Div, ElementId, FocusHandle, Hsla, MouseButton, Role,
    SharedString, StyleRefinement, Window,
};

use super::{mix, ring, run, Act, FULL, PRESS};
use crate::look::Look;
use crate::motion::{Spring, HOVER};

/// hot 与 down 为 0 到 1
#[derive(Debug, Clone, Copy)]
pub struct Touch {
    pub hovered: bool,
    pub hot: f32,
    pub down: f32,
}

/// 与 island.rs 的 DRAG_SLOP 一致
const SLOP: f64 = 5.0;

type Draw = Box<dyn FnOnce(Touch) -> AnyElement>;

enum Part {
    Fixed(AnyElement),
    Draw(Draw),
}

#[derive(IntoElement)]
pub struct Tap {
    id: ElementId,
    body: Div,
    parts: Vec<Part>,
    fill: [Hsla; 3],
    radius: f32,
    sink: f32,
    disabled: bool,
    quiet: bool,
    skip: bool,
    loose: bool,
    focus: Option<FocusHandle>,
    role: Role,
    label: Option<SharedString>,
    pub(super) act: Option<Act<ClickEvent>>,
}

struct State {
    hovered: bool,
    hot: Spring,
    down: Spring,
    focus: FocusHandle,
}

impl State {
    fn new(now: Instant, cx: &App) -> Self {
        Self {
            hovered: false,
            hot: Spring::at(0.0, now),
            down: Spring::at(0.0, now),
            focus: cx.focus_handle(),
        }
    }
}

impl Tap {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            body: div(),
            parts: Vec::new(),
            fill: [gpui::transparent_black(); 3],
            radius: 0.0,
            sink: 0.0,
            disabled: false,
            quiet: false,
            skip: false,
            loose: false,
            focus: None,
            role: Role::Button,
            label: None,
            act: None,
        }
    }

    /// 依次为静止 悬停 按下
    pub fn fill(mut self, rest: Hsla, hot: Hsla, down: Hsla) -> Self {
        self.fill = [rest, hot, down];
        self
    }

    pub fn round(mut self, radius: f32) -> Self {
        self.radius = radius;
        self
    }

    pub fn sink(mut self, by: f32) -> Self {
        self.sink = by;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// 不进 Tab 顺序 不夺焦点
    pub fn quiet(mut self) -> Self {
        self.quiet = true;
        self
    }

    /// 不进 Tab 顺序 仍可夺焦点
    pub fn skip(mut self) -> Self {
        self.skip = true;
        self
    }

    /// 按住可拖外层 拖过就不算点
    pub fn loose(mut self) -> Self {
        self.loose = true;
        self
    }

    pub fn focus(mut self, focus: &FocusHandle) -> Self {
        self.focus = Some(focus.clone());
        self
    }

    pub fn role(mut self, role: Role) -> Self {
        self.role = role;
        self
    }

    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }

    pub fn draw<E: IntoElement>(mut self, draw: impl FnOnce(Touch) -> E + 'static) -> Self {
        self.parts
            .push(Part::Draw(Box::new(|touch| draw(touch).into_any_element())));
        self
    }
}

impl Styled for Tap {
    fn style(&mut self) -> &mut StyleRefinement {
        self.body.style()
    }
}

impl ParentElement for Tap {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.parts.extend(elements.into_iter().map(Part::Fixed));
    }
}

impl RenderOnce for Tap {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let now = cx.background_executor().now();
        let state = window.use_keyed_state(self.id.clone(), cx, |_, cx| State::new(now, cx));
        let live = !self.disabled && self.act.is_some();
        let (touch, focus) = state.update(cx, |state, cx| {
            if let Some(focus) = self.focus {
                state.focus = focus;
            }
            if !live {
                state.hovered = false;
                state.hot.aim(0.0, HOVER, now);
                state.down.aim(0.0, PRESS, now);
            }
            run(&mut [&mut state.hot, &mut state.down], window, cx);
            let within =
                window.last_input_was_keyboard() && state.focus.contains_focused(window, cx);
            let touch = Touch {
                hovered: state.hovered || within,
                hot: state.hot.value() / FULL,
                down: state.down.value() / FULL,
            };
            let stop = live && !self.quiet && !self.skip;
            (touch, state.focus.clone().tab_stop(stop))
        });

        let [rest, hot, down] = self.fill;
        let fill = mix(mix(rest, hot, touch.hot), down, touch.down);
        let sink = self.sink * touch.down;
        let selector = self.id.to_string();
        let focused = focus.is_focused(window);
        self.body
            .id(self.id)
            .debug_selector(|| selector)
            .relative()
            .role(self.role)
            .aria_disabled(self.disabled)
            .when_some(self.label, |el, label| el.aria_label(label))
            .when(fill.a > 0.0, |el| {
                el.child(
                    div()
                        .absolute()
                        .inset(px(sink))
                        .rounded(px(self.radius - sink))
                        .bg(fill),
                )
            })
            .children(self.parts.into_iter().map(|part| match part {
                Part::Fixed(element) => element,
                Part::Draw(draw) => draw(touch),
            }))
            .when(focused, |el| el.child(ring(self.radius, 0.0, window, cx)))
            .when_some(self.act.filter(|_| live), |el, act| {
                let press = |state: &gpui::Entity<State>, on: bool| {
                    let state = state.clone();
                    move |cx: &mut App| {
                        state.update(cx, |state, cx| {
                            let target = if on { FULL } else { 0.0 };
                            if state.down.target() != target {
                                let now = cx.background_executor().now();
                                state.down.aim(target, PRESS, now);
                                cx.notify();
                            }
                        });
                    }
                };
                let (begin, end, out) = (
                    press(&state, true),
                    press(&state, false),
                    press(&state, false),
                );
                let (quiet, loose) = (self.quiet, self.loose);
                el.cursor_pointer()
                    .when(!quiet, |el| el.track_focus(&focus))
                    // GPUI 的 hover 鼠标未动时不清
                    .on_hover(move |inside, _, cx| {
                        state.update(cx, |state, cx| {
                            let now = cx.background_executor().now();
                            state.hovered = *inside;
                            state.hot.aim(if *inside { FULL } else { 0.0 }, HOVER, now);
                            cx.notify();
                        });
                    })
                    .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                        begin(cx);
                        if !quiet {
                            window.focus(&focus, cx);
                        }
                        if !loose {
                            cx.stop_propagation();
                        }
                    })
                    .on_mouse_up(MouseButton::Left, move |_, _, cx| end(cx))
                    .on_mouse_up_out(MouseButton::Left, move |_, _, cx| out(cx))
                    .on_click(move |event, window, cx| {
                        let dragged = match event {
                            ClickEvent::Mouse(at) => {
                                (at.up.position - at.down.position).magnitude() > SLOP
                            }
                            _ => false,
                        };
                        if !(loose && dragged) {
                            act(event, window, cx);
                        }
                    })
            })
    }
}

pub fn row(id: impl Into<ElementId>, cx: &App) -> Tap {
    let c = Look::get(cx).palette();
    Tap::new(id)
        .fill(gpui::transparent_black(), c.surface_2, c.surface_3)
        .round(12.0)
        .loose()
        .role(Role::ListItem)
        .flex()
        .items_center()
        .gap(px(8.0))
        .w_full()
        .min_w_0()
        .min_h(px(36.0))
        .px(px(12.0))
}
