use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::prelude::*;
use gpui::{
    canvas, div, linear_color_stop, linear_gradient, point, px, AnyElement, App, Div, ElementId,
    Hsla, ScrollDelta, ScrollEvent, ScrollHandle, StyleRefinement, Task, Window,
};

use super::{grab, run, Grab, FULL};
use crate::look::Look;
use crate::motion::{Feel, Spring, HOVER};

const GLIDE: Feel = Feel {
    duration: 0.2,
    bounce: 0.0,
};
/// 滚一行的像素
pub const LINE: f32 = 24.0;
const THUMB: f32 = 24.0;
/// 触摸板停这么久才对齐整行
pub const REST: Duration = Duration::from_millis(120);

/// 高度由外面给
#[derive(IntoElement)]
pub struct Scroll {
    id: ElementId,
    body: Div,
    children: Vec<AnyElement>,
    under: Option<Hsla>,
    row: Option<f32>,
    bar: bool,
    inset: (f32, f32),
}

struct State {
    handle: ScrollHandle,
    at: Spring,
    /// 内容里还没滚到的一段
    want: Option<(f32, f32)>,
    hovered: bool,
    held: Rc<Cell<bool>>,
    grip: f32,
    thumb: Spring,
    rest: Option<Task<()>>,
}

impl State {
    fn max(&self) -> f32 {
        self.handle.max_offset().y.into()
    }

    fn follow(&mut self, now: Instant) {
        let Some(want) = self.want else {
            return;
        };
        let max = self.max();
        let to = reach(
            self.at.value(),
            self.handle.bounds().size.height.into(),
            want,
        );
        self.at.aim(to.clamp(0.0, max), GLIDE, now);
        // 分数缩放下取整后总差一点
        if to < max + 1.0 {
            self.want = None;
        }
    }
}

impl Scroll {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            body: div(),
            children: Vec::new(),
            under: None,
            row: None,
            bar: false,
            inset: (0.0, 0.0),
        }
    }

    pub fn row(mut self, height: f32) -> Self {
        self.row = Some(height);
        self
    }

    pub fn bar(mut self) -> Self {
        self.bar = true;
        self
    }

    /// 左右留白 内容可外扩到这里
    pub fn inset(mut self, left: f32, right: f32) -> Self {
        self.inset = (left, right);
        self
    }

    /// 两端渐隐用的底色
    pub fn under(mut self, color: Hsla) -> Self {
        self.under = Some(color);
        self
    }
}

impl Styled for Scroll {
    fn style(&mut self) -> &mut StyleRefinement {
        self.body.style()
    }
}

impl ParentElement for Scroll {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for Scroll {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let c = Look::get(cx).palette();
        let now = cx.background_executor().now();
        let state = window.use_keyed_state((self.id.clone(), "at"), cx, |_, _| State {
            handle: ScrollHandle::new(),
            at: Spring::at(0.0, now),
            want: None,
            hovered: false,
            held: Rc::default(),
            grip: 0.0,
            thumb: Spring::at(0.0, now),
            rest: None,
        });
        let (handle, at, max, shown, held) = state.update(cx, |state, cx| {
            let max = state.max();
            let shown = self.bar && max > 0.0 && (state.hovered || state.held.get());
            state.thumb.aim(if shown { FULL } else { 0.0 }, HOVER, now);
            state.follow(now);
            run(&mut [&mut state.at, &mut state.thumb], window, cx);
            if state.at.value() > max {
                state.at.place(max, now);
            } else if state.at.target() > max {
                state.at.aim(max, GLIDE, now);
            }
            let at = state.at.value();
            state.handle.set_offset(point(px(0.0), px(-at)));
            let shown = state.thumb.value() / FULL;
            (state.handle.clone(), at, max, shown, state.held.clone())
        });
        let view = f32::from(handle.bounds().size.height);
        let tall = (view * view / (view + max)).max(THUMB);
        let room = view - tall;
        let top = if max > 0.0 { at / max * room } else { 0.0 };

        let (left, right) = self.inset;
        let under = self.under.unwrap_or(c.surface);
        let veil = |angle: f32, height: f32, near: f32| {
            div()
                .absolute()
                .left_0()
                .right_0()
                .h(px(height))
                .opacity((near / 24.0).clamp(0.0, 1.0))
                .bg(linear_gradient(
                    angle,
                    linear_color_stop(under, 0.0),
                    linear_color_stop(under.opacity(0.0), 1.0),
                ))
        };
        let (hover, wheel, follow, drag) =
            (state.clone(), state.clone(), state.clone(), state.clone());
        let selector = self.id.to_string();
        let row = self.row;
        let whole = move |y: f32| row.map_or(y, |row| (y / row).round() * row);
        let mut body = self
            .body
            .id(self.id.clone())
            .debug_selector(|| selector)
            .relative()
            .flex()
            .flex_col()
            .min_h_0();
        body = body
            .on_hover(move |inside, _, cx| {
                hover.update(cx, |state, cx| {
                    state.hovered = *inside;
                    cx.notify();
                });
            })
            .on_scroll(move |event: &ScrollEvent, window, cx| {
                let y = -f32::from(event.delta.pixel_delta(px(LINE), window.viewport_size()).y);
                wheel.update(cx, |state, cx| {
                    let max = state.max();
                    if max <= 0.0 {
                        return;
                    }
                    let now = cx.background_executor().now();
                    let to = (state.at.target() + y).clamp(0.0, max);
                    let notch = match event.delta {
                        ScrollDelta::Pixels(_) => false,
                        ScrollDelta::Lines(by) => row.is_none() || by.y.abs() >= 1.0,
                        ScrollDelta::Pages(_) => true,
                    };
                    state.rest = None;
                    state.want = None;
                    if notch {
                        state.at.aim(whole(to).clamp(0.0, max), GLIDE, now);
                    } else {
                        state.at.place(to, now);
                        state.rest = row.map(|_| {
                            cx.spawn(async move |this, cx| {
                                cx.background_executor().timer(REST).await;
                                let _ = this.update(cx, |state, cx| {
                                    let now = cx.background_executor().now();
                                    state.at.aim(whole(state.at.value()), GLIDE, now);
                                    cx.notify();
                                });
                            })
                        });
                    }
                    cx.stop_propagation();
                    cx.notify();
                });
            });
        let mut grip = (shown > 0.0).then(|| {
            grab(held.clone(), move |phase, at, _, _, cx| {
                drag.update(cx, |state, cx| {
                    let now = cx.background_executor().now();
                    let y = f32::from(at.y - state.handle.bounds().top());
                    match phase {
                        Grab::Start => {
                            state.grip = y - top;
                            state.want = None;
                        }
                        Grab::End | Grab::Cancel => {
                            state.at.aim(whole(state.at.value()), GLIDE, now);
                        }
                        Grab::Move => {
                            let to = (y - state.grip) / room * state.max();
                            state.at.place(to.clamp(0.0, state.max()), now);
                        }
                    }
                    cx.notify();
                });
            })
        });
        let strip = || {
            div()
                .absolute()
                .top(px(top))
                .right(px(right - 4.0))
                .w(px(8.0))
                .h(px(tall))
        };
        let view_of = handle.clone();
        // 垫在下面 外扩的按钮先接点击
        body.children(
            grip.take_if(|_| right > 0.0)
                .map(|grip| strip().child(grip)),
        )
        .child(
            div()
                .on_children_prepainted(move |_, window, cx| {
                    let size = (view_of.max_offset().y, view_of.bounds().size.height);
                    if size != (px(max), px(view)) {
                        let follow = follow.entity_id();
                        cx.defer(move |cx| cx.notify(follow));
                    }
                    if let Some(want) = window.take_autoscroll() {
                        let view = view_of.bounds();
                        let from = at + f32::from(want.top() - view.top());
                        let want = (from, from + f32::from(want.size.height));
                        let by = reach(at, view.size.height.into(), want) - at;
                        if by.abs() >= 1.0 || follow.read(cx).want.is_some() {
                            let follow = follow.clone();
                            cx.defer(move |cx| {
                                follow.update(cx, |state, cx| {
                                    state.want = Some(want);
                                    state.follow(cx.background_executor().now());
                                    cx.notify();
                                });
                            });
                        }
                    }
                })
                .id((self.id.clone(), "view"))
                .flex()
                .flex_col()
                .w_full()
                .pl(px(left))
                .pr(px(right))
                .flex_grow_1()
                .min_h_0()
                .overflow_y_hidden()
                .track_scroll(&handle)
                // 区外的焦点也会留下请求 须先清掉
                .child(
                    canvas(
                        |_, window, _| {
                            window.take_autoscroll();
                        },
                        |_, _, _, _| {},
                    )
                    .absolute(),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_none()
                        .w_full()
                        .children(self.children),
                ),
        )
        .child(veil(180.0, 20.0, at).top_0())
        // 有留白时会盖到设置窗的圆角外
        .child(veil(0.0, 20.0, max - at).bottom_0().rounded_b(px(left)))
        .when(shown > 0.0, |el| {
            el.child(
                strip()
                    .debug_selector(|| "thumb".into())
                    .opacity(shown)
                    .child(
                        div()
                            .absolute()
                            .top_0()
                            .right_0()
                            .w(px(3.0))
                            .h_full()
                            .rounded(px(1.5))
                            .bg(c.ink_1.opacity(if held.get() { 0.5 } else { 0.25 })),
                    )
                    .children(grip),
            )
        })
    }
}

fn reach(at: f32, view: f32, (top, bottom): (f32, f32)) -> f32 {
    at.max(bottom - view).min(top)
}
