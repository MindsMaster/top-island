use gpui::prelude::*;
use gpui::{
    anchored, canvas, deferred, div, point, px, Anchor, App, Bounds, Context, ElementId,
    FocusHandle, KeyDownEvent, Pixels, Role, SharedString, Subscription, Window,
};

use super::button::arrow;
use super::{mix, run, Act, Scroll, Tap, FULL};
use crate::look::{icon, Look};
use crate::motion::{Spring, HOVER};

const ITEM: f32 = 32.0;
const TALL: f32 = 224.0;
const GAP: f32 = 4.0;
const MARGIN: f32 = 8.0;

#[derive(IntoElement)]
pub struct Select {
    id: ElementId,
    labels: Vec<SharedString>,
    at: usize,
    pub(super) act: Option<Act<usize>>,
}

struct State {
    open: bool,
    fade: Spring,
    at: usize,
    /// 键盘移动后才滚到选中项
    follow: bool,
    place: Bounds<Pixels>,
    button: FocusHandle,
    menu: FocusHandle,
    _watch: Subscription,
}

impl State {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let menu = cx.focus_handle();
        let watch = cx.on_blur(&menu, window, |this, window, cx| {
            // 点按钮夺走焦点时由按钮自己收
            let pressed = this.button.is_focused(window) && !window.last_input_was_keyboard();
            this.open &= pressed;
            cx.notify();
        });
        Self {
            open: false,
            fade: Spring::at(0.0, cx.background_executor().now()),
            at: 0,
            follow: false,
            place: Bounds::default(),
            button: cx.focus_handle(),
            menu,
            _watch: watch,
        }
    }

    fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.open = false;
        window.focus(&self.button, cx);
        cx.notify();
    }
}

impl Select {
    pub fn new<L: Into<SharedString>>(
        id: impl Into<ElementId>,
        labels: impl IntoIterator<Item = L>,
        at: usize,
    ) -> Self {
        Self {
            id: id.into(),
            labels: labels.into_iter().map(Into::into).collect(),
            at,
            act: None,
        }
    }
}

impl RenderOnce for Select {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let look = Look::get(cx);
        let c = look.palette();
        let now = cx.background_executor().now();
        let (count, chosen) = (self.labels.len(), self.at);
        let state = window.use_keyed_state((self.id.clone(), "menu"), cx, State::new);
        let (open, fade, at, follow, place, button, menu) = state.update(cx, |state, cx| {
            state
                .fade
                .aim(if state.open { FULL } else { 0.0 }, HOVER, now);
            run(&mut [&mut state.fade], window, cx);
            (
                state.open,
                state.fade.value() / FULL,
                state.at,
                state.follow,
                state.place,
                state.button.clone(),
                state.menu.clone(),
            )
        });
        let flip = ElementId::from((self.id.clone(), "arrow"));
        let flip = arrow(flip, open, 16.0, c.ink_1, window, cx);
        let label = self.labels.get(chosen).cloned().unwrap_or_default();
        let show = {
            let (state, menu) = (state.clone(), menu.clone());
            move |window: &mut Window, cx: &mut App| {
                state.update(cx, |state, cx| {
                    if state.open {
                        state.close(window, cx);
                        return;
                    }
                    state.open = true;
                    state.at = chosen;
                    state.follow = true;
                    window.focus(&menu, cx);
                    cx.notify();
                });
            }
        };
        let keys = show.clone();
        let live = self.act.is_some();
        let trigger = Tap::new(self.id.clone())
            .fill(
                if open { c.surface_3 } else { c.surface_2 },
                c.surface_3,
                mix(c.surface_3, c.ink_1, 0.08),
            )
            .round(10.0)
            .role(Role::ComboBox)
            .label(label.clone())
            .focus(&button)
            .disabled(!live)
            .flex()
            .items_center()
            .gap(px(4.0))
            .w_full()
            .h(px(28.0))
            .pl(px(12.0))
            .pr(px(8.0))
            .child(div().relative().flex_1().min_w_0().truncate().child(label))
            .child(flip)
            .on_click(move |_, window, cx| show(window, cx));

        let base = self.id.clone();
        let pick = {
            let (state, act) = (state.clone(), self.act.clone());
            move |i: usize, window: &mut Window, cx: &mut App| {
                state.update(cx, |state, cx| state.close(window, cx));
                if let Some(act) = act.as_ref().filter(|_| i != chosen) {
                    act(&i, window, cx);
                }
            }
        };
        let items = self.labels.into_iter().enumerate().map(|(i, label)| {
            let (hot, on) = (i == at, i == chosen);
            let (hover, pick) = (state.clone(), pick.clone());
            let rest = if hot {
                c.surface_3
            } else {
                gpui::transparent_black()
            };
            div()
                .id((base.clone(), format!("hover-{i}")))
                .relative()
                .on_mouse_move(move |_, _, cx| {
                    hover.update(cx, |state, cx| {
                        if state.at != i {
                            state.at = i;
                            state.follow = false;
                            cx.notify();
                        }
                    });
                })
                .when(hot && follow, |el| {
                    el.child(
                        canvas(
                            |bounds, window, _| window.request_autoscroll(bounds),
                            |_, _, _, _| {},
                        )
                        .absolute()
                        .inset_0(),
                    )
                })
                .child(
                    Tap::new((base.clone(), format!("{i}")))
                        .quiet()
                        .fill(rest, rest, mix(c.surface_3, c.ink_1, 0.1))
                        .round(10.0)
                        .role(Role::ListBoxOption)
                        .label(label.clone())
                        .flex()
                        .items_center()
                        .gap(px(12.0))
                        .h(px(ITEM))
                        .px(px(8.0))
                        .text_color(if hot || on { c.ink_1 } else { c.ink_2 })
                        .child(div().relative().flex_1().min_w_0().truncate().child(label))
                        .child(
                            div()
                                .relative()
                                .size(px(16.0))
                                .flex_none()
                                .when(on, |el| el.child(icon("check", 16.0, c.ink_1))),
                        )
                        .on_click(move |_, window, cx| pick(i, window, cx)),
                )
        });

        let tall = (ITEM * count as f32 + 8.0).min(TALL) + GAP + MARGIN;
        let (above, below) = (
            f32::from(place.top()),
            f32::from(window.viewport_size().height - place.bottom()),
        );
        let up = below < tall && above > below;
        let room = if up { above } else { below } - GAP - MARGIN;
        let (anchor, y, slide) = if up {
            (Anchor::BottomRight, place.top() - px(GAP), 6.0)
        } else {
            (Anchor::TopRight, place.bottom() + px(GAP), -6.0)
        };

        let (steer, outside, measure) = (state.clone(), state.clone(), state.clone());
        let enter = pick.clone();
        let panel = div()
            .id((self.id.clone(), "panel"))
            .role(Role::ListBox)
            .track_focus(&menu)
            .occlude()
            .relative()
            .top(px(slide * (1.0 - fade)))
            .min_w(place.size.width)
            .max_w(px(260.0))
            .p(px(3.0))
            .rounded(px(14.0))
            .bg(c.surface_2)
            .border_1()
            .border_color(c.line)
            .shadow(Look::get(cx).shadow())
            .opacity(fade)
            .on_mouse_down_out(move |event, _, cx| {
                outside.update(cx, |state, cx| {
                    if !state.place.contains(&event.position) {
                        state.open = false;
                        cx.notify();
                    }
                });
            })
            .on_key_down(move |event: &KeyDownEvent, window, cx| {
                let next = match event.keystroke.key.as_str() {
                    "down" => (at + 1) % count,
                    "up" => (at + count - 1) % count,
                    "home" => 0,
                    "end" => count - 1,
                    "enter" | "space" => {
                        enter(at, window, cx);
                        cx.stop_propagation();
                        return;
                    }
                    "escape" => {
                        steer.update(cx, |state, cx| state.close(window, cx));
                        cx.stop_propagation();
                        return;
                    }
                    _ => return,
                };
                steer.update(cx, |state, cx| {
                    state.at = next;
                    state.follow = true;
                    cx.notify();
                });
                cx.stop_propagation();
            })
            .child(
                Scroll::new((self.id.clone(), "items"))
                    .bar()
                    .under(c.surface_2)
                    .max_h(px(TALL.min(room) - 8.0))
                    .children(items),
            );

        div()
            .id((self.id, "select"))
            .relative()
            .flex_none()
            .min_w_0()
            .max_w(px(180.0))
            .on_key_down(move |event: &KeyDownEvent, window, cx| {
                if !open && matches!(event.keystroke.key.as_str(), "down" | "up") {
                    keys(window, cx);
                    cx.stop_propagation();
                }
            })
            .child(
                canvas(
                    move |bounds, _, cx| {
                        if measure.read(cx).place != bounds {
                            cx.defer(move |cx| {
                                measure.update(cx, |state, cx| {
                                    state.place = bounds;
                                    cx.notify();
                                });
                            });
                        }
                    },
                    |_, _, _, _| {},
                )
                .absolute()
                .inset_0(),
            )
            .child(trigger)
            .when(fade > 0.0 || open, |el| {
                el.child(deferred(
                    anchored()
                        .anchor(anchor)
                        .position(point(place.right(), y))
                        .snap_to_window_with_margin(px(MARGIN))
                        .child(panel),
                ))
            })
    }
}
