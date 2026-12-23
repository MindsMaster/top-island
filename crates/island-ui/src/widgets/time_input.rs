use gpui::prelude::*;
use gpui::{div, px, App, ElementId, FocusHandle, KeyDownEvent, MouseButton, ScrollEvent, Window};

use super::{text_width, Act};
use crate::deck::Step;
use crate::look::Look;

const SIZES: [u32; 2] = [24, 60];

#[derive(IntoElement)]
pub struct TimeInput {
    id: ElementId,
    time: (u32, u32),
    pub(super) act: Option<Act<(u32, u32)>>,
    pub(super) enter: Option<Act<()>>,
}

struct State {
    focus: [FocusHandle; 2],
    focused: bool,
    /// 哪一段 已输入的首位
    typed: Option<(usize, u32)>,
    wheel: Step,
}

impl TimeInput {
    pub fn new(id: impl Into<ElementId>, hour: u32, minute: u32) -> Self {
        Self {
            id: id.into(),
            time: (hour, minute),
            act: None,
            enter: None,
        }
    }
}

impl RenderOnce for TimeInput {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let c = Look::get(cx).palette();
        let state = window.use_keyed_state((self.id.clone(), "typed"), cx, |_, cx| State {
            focus: [0, 1].map(|_| cx.focus_handle().tab_stop(true)),
            focused: false,
            typed: None,
            wheel: Step::default(),
        });
        let focus = state.read(cx).focus.clone();
        let focused = focus.iter().any(|f| f.is_focused(window));
        let was = state.update(cx, |state, _| {
            state.typed = state.typed.filter(|_| focused);
            std::mem::replace(&mut state.focused, focused)
        });
        if focused && !was {
            // 与 input.rs 同理
            window.activate_window();
        }
        let width = text_width(&"0".into(), window) * 2.5;
        let base = self.id.clone();
        let part = |i: usize| {
            let at = [self.time.0, self.time.1][i];
            let size = SIZES[i];
            let on = focus[i].is_focused(window);
            let time = self.time;
            let act = self.act.clone();
            let set = move |value: u32, window: &mut Window, cx: &mut App| {
                let next = if i == 0 {
                    (value, time.1)
                } else {
                    (time.0, value)
                };
                if let Some(act) = &act {
                    act(&next, window, cx);
                }
            };
            let (wheel, enter, state) = (set.clone(), self.enter.clone(), state.clone());
            let handles = focus.clone();
            let (own, clear, rolled) = (focus[i].clone(), state.clone(), state.clone());
            div()
                .id((base.clone(), ["hour", "minute"][i]))
                .debug_selector(|| ["hour", "minute"][i].into())
                .track_focus(&focus[i])
                .flex()
                .items_center()
                .justify_center()
                .w(px(width))
                .rounded(px(8.0))
                .cursor_row_resize()
                .when(on, |el| el.bg(c.surface_3))
                .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                    clear.update(cx, |state, _| state.typed = None);
                    window.focus(&own, cx);
                    cx.stop_propagation();
                })
                .on_scroll(move |event: &ScrollEvent, window, cx| {
                    let by = rolled.update(cx, |state, _| state.wheel.turn(event.delta));
                    if by != 0 {
                        let next = (at as i32 + by).rem_euclid(size as i32);
                        wheel(next as u32, window, cx);
                    }
                    cx.stop_propagation();
                })
                .on_key_down(move |event: &KeyDownEvent, window, cx| {
                    let key = event.keystroke.key.as_str();
                    let first = state.update(cx, |state, _| state.typed.take());
                    match (key, key.parse::<u32>()) {
                        ("enter", _) => {
                            if let Some(enter) = &enter {
                                enter(&(), window, cx);
                            }
                        }
                        ("up", _) => set((at + 1) % size, window, cx),
                        ("down", _) => set((at + size - 1) % size, window, cx),
                        ("left", _) => window.focus(&handles[0], cx),
                        ("right", _) => window.focus(&handles[1], cx),
                        (_, Ok(digit)) if digit < 10 => {
                            let first = first.filter(|(part, _)| *part == i).map(|(_, d)| d);
                            let value = (first.unwrap_or(0) * 10 + digit).min(size - 1);
                            set(value, window, cx);
                            // 首位已排除第二位可能 直接跳段
                            if first.is_some() || value > (size - 1) / 10 {
                                window.focus(&handles[1], cx);
                            } else {
                                state.update(cx, |state, _| state.typed = Some((i, digit)));
                            }
                        }
                        _ => return,
                    }
                    cx.stop_propagation();
                })
                .child(format!("{at:02}"))
        };
        let [hour, minute] = [part(0), part(1)];
        div()
            .id(self.id)
            .flex()
            .flex_none()
            .items_center()
            .child(hour)
            .child(div().text_color(c.ink_3).child(":"))
            .child(minute)
    }
}
