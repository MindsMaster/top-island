use std::time::{Duration, Instant};

use gpui::prelude::*;
use gpui::{div, px, svg, App, Task, Window};

use crate::look::Look;
use crate::motion::{curve, reduced, Curve, Fade, EASE};
use crate::widgets::mix;

const SOFT: Curve = (0.2, 0.0, 0.0, 1.0);

const LOOK_MS: f32 = 900.0;
const HOP_MS: f32 = 500.0;
const BLINK_WAIT: f32 = 1400.0;
const BLINK_EVERY: f32 = 3600.0;
const BLINK_MS: f32 = BLINK_EVERY * 0.06;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Mood {
    Calm,
    Waiting,
    Glad,
}

#[derive(IntoElement)]
pub(super) struct Face(Mood);

struct State {
    mood: Mood,
    since: Instant,
    wake: Option<Task<()>>,
}

impl Face {
    pub(super) fn new(mood: Mood) -> Self {
        Self(mood)
    }
}

/// 段落间各自缓动 首尾为零
fn sway(t: f32, keys: &[(f32, f32)], ease: Curve) -> f32 {
    let (mut from, mut start) = (0.0, 0.0);
    for (end, to) in keys.iter().copied().chain([(1.0, 0.0)]) {
        if t < end {
            return from + (to - from) * curve((t - start) / (end - start), ease);
        }
        (from, start) = (to, end);
    }
    0.0
}

impl RenderOnce for Face {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let c = Look::get(cx).palette();
        let now = cx.background_executor().now();
        let mood = self.0;
        let state = window.use_keyed_state("face", cx, |_, _| State {
            mood,
            since: now,
            wake: None,
        });
        let (past, fill) = state.update(cx, |state, cx| {
            if state.mood != mood {
                *state = State {
                    mood,
                    since: now,
                    wake: None,
                };
            }
            if reduced() {
                return (f32::MAX, 1.0);
            }
            let past = now.saturating_duration_since(state.since).as_secs_f32() * 1000.0;
            let blink = (past - BLINK_WAIT).rem_euclid(BLINK_EVERY);
            let moving = match mood {
                Mood::Calm => false,
                Mood::Waiting => past < LOOK_MS || past > BLINK_WAIT && blink < BLINK_MS,
                Mood::Glad => past < HOP_MS,
            };
            if moving {
                state.wake = None;
                window.request_animation_frame();
            } else if mood == Mood::Waiting && state.wake.is_none() {
                let wait = if past < BLINK_WAIT {
                    BLINK_WAIT - past
                } else {
                    BLINK_EVERY - blink
                };
                // 两次眨眼之间不要帧
                state.wake = Some(cx.spawn(async move |this, cx| {
                    let wait = Duration::from_millis(wait as u64 + 1);
                    cx.background_executor().timer(wait).await;
                    let _ = this.update(cx, |state: &mut State, cx| {
                        state.wake = None;
                        cx.notify();
                    });
                }));
            }
            (past, Fade::new(state.since, 0, 300).progress(now))
        });
        let glad = mood == Mood::Glad;
        let hop = if glad {
            sway((past / HOP_MS).min(1.0), &[(0.4, -8.0)], SOFT)
        } else {
            0.0
        };
        let (mut x, mut open) = (0.0, 1.0);
        if mood == Mood::Waiting {
            x = sway((past / LOOK_MS).min(1.0), &[(0.3, -7.0), (0.7, 7.0)], EASE);
            if past > BLINK_WAIT && past < f32::MAX {
                let t = (past - BLINK_WAIT).rem_euclid(BLINK_EVERY) / BLINK_MS;
                open += sway(t.min(1.0), &[(0.5, -0.9)], EASE);
            }
        }
        let edge = if glad {
            mix(c.ink_1, c.success, fill)
        } else {
            c.ink_1
        };
        let tall = 12.5 * open;
        let eye = |left: f32| {
            div()
                .absolute()
                .left(px(left + x))
                .top(px(24.0 - tall / 2.0))
                .w(px(4.5))
                .h(px(tall))
                .rounded(px(2.25_f32.min(tall / 2.0)))
                .bg(c.ink_1)
        };
        div()
            .relative()
            .flex_none()
            .w(px(64.0))
            .h(px(48.0))
            .top(px(hop))
            .child(
                div()
                    .absolute()
                    .left(px(0.5))
                    .top(px(0.5))
                    .w(px(63.0))
                    .h(px(47.0))
                    .rounded(px(23.5))
                    // 填满后描边会叠出一圈
                    .when(!glad || fill < 1.0, |el| {
                        el.border(px(3.0)).border_color(edge)
                    })
                    .when(glad, |el| el.bg(c.success.opacity(fill))),
            )
            .map(|el| {
                if glad {
                    el.child(
                        svg()
                            .path("glad")
                            .absolute()
                            .inset_0()
                            .size_full()
                            .text_color(mix(c.ink_1, c.surface, fill)),
                    )
                } else {
                    el.child(eye(21.75)).child(eye(37.75))
                }
            })
    }
}
