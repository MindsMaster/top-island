use std::time::Instant;

use gpui::prelude::*;
use gpui::{
    div, px, App, Div, FontWeight, Hsla, ScrollDelta, ScrollEvent, SharedString, Task, Window,
};
use island_agents::hub::Phase;
use island_agents::AgentSession;
use island_state::agents;

use crate::look::{icon, Look};
use crate::motion::{Feel, Spring, FULL, SWAP};
use crate::widgets::{mix, LongText, LINE, REST};

const ROW: f32 = 28.0;
const SEEN: usize = 6;
const FADE: Feel = Feel {
    duration: 0.3,
    bounce: 0.0,
};

#[derive(IntoElement)]
pub struct Steps {
    session: u64,
    stages: Vec<String>,
    /// 做完时为总数
    at: usize,
    tint: Hsla,
}

struct Stage {
    key: (String, usize),
    now: Spring,
    past: Spring,
}

struct State {
    aim: Option<(usize, usize)>,
    y: Spring,
    rows: Vec<Stage>,
    rest: Option<Task<()>>,
}

impl State {
    fn follow(&mut self, stages: &[String], at: usize, now: Instant) {
        if self.aim != Some((at, stages.len())) {
            let first = self.aim.is_none();
            self.aim = Some((at, stages.len()));
            let max = most(stages.len());
            let to = if at < stages.len() {
                (at as f32 - 2.0) * ROW
            } else {
                self.y.target()
            };
            self.y.aim(to.clamp(0.0, max), SWAP, now);
            if first {
                self.y.place(self.y.target(), now);
            }
        }
        let mut old = std::mem::take(&mut self.rows);
        for i in 0..stages.len() {
            let on = |yes: bool| if yes { FULL } else { 0.0 };
            let (lit, past) = (on(i == at), on(i < at));
            let (name, same) = agents::stage_key(stages, i);
            let key = (name.to_string(), same);
            let mut row = match old.iter().position(|row| row.key == key) {
                Some(i) => old.swap_remove(i),
                None => Stage {
                    key,
                    now: Spring::at(lit, now),
                    past: Spring::at(past, now),
                },
            };
            row.now.aim(lit, FADE, now);
            row.past.aim(past, FADE, now);
            self.rows.push(row);
        }
        self.y.advance(now);
    }

    fn moving(&self) -> bool {
        let rows = self.rows.iter().flat_map(|row| [&row.now, &row.past]);
        !self.y.settled() || rows.into_iter().any(|s| !s.settled())
    }

    fn roll(&mut self, by: ScrollDelta, max: f32, window: &Window, cx: &mut gpui::Context<Self>) {
        let y = -f32::from(by.pixel_delta(px(LINE), window.viewport_size()).y);
        let now = cx.background_executor().now();
        let to = (self.y.target() + y).clamp(0.0, max);
        self.rest = None;
        if matches!(by, ScrollDelta::Lines(by) if by.y.abs() >= 1.0) {
            self.y.aim(whole(to), SWAP, now);
        } else {
            self.y.place(to, now);
            self.rest = Some(cx.spawn(async move |this, cx| {
                cx.background_executor().timer(REST).await;
                let _ = this.update(cx, |this, cx| {
                    let now = cx.background_executor().now();
                    this.y.aim(whole(this.y.value()), SWAP, now);
                    cx.notify();
                });
            }));
        }
        cx.notify();
    }
}

fn whole(y: f32) -> f32 {
    (y / ROW).round() * ROW
}

fn most(rows: usize) -> f32 {
    rows.saturating_sub(SEEN) as f32 * ROW
}

impl Steps {
    pub fn new(s: &AgentSession, tint: Hsla) -> Self {
        let at = match s.phase {
            Phase::Idle => s.stages.len(),
            _ => s.step.saturating_sub(1),
        };
        Self {
            session: s.id,
            stages: s.stages.clone(),
            at,
            tint,
        }
    }
}

impl RenderOnce for Steps {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let now = cx.background_executor().now();
        let c = Look::get(cx).palette();
        let (stages, at, tint) = (self.stages, self.at, self.tint);
        let state = window.use_keyed_state(("steps", self.session), cx, |_, _| State {
            aim: None,
            y: Spring::at(0.0, now),
            rows: Vec::new(),
            rest: None,
        });
        let (y, rows) = state.update(cx, |state, _| {
            state.follow(&stages, at, now);
            if state.moving() {
                window.request_animation_frame();
            }
            let part = |spring: &Spring| spring.value() / FULL;
            let rows: Vec<_> = state
                .rows
                .iter()
                .map(|r| (part(&r.now), part(&r.past)))
                .collect();
            (state.y.value(), rows)
        });
        let max = most(stages.len());
        let row = move |i: usize, name: SharedString, lit: f32, past: f32| {
            let ink = mix(mix(c.ink_3, c.ink_1, lit), c.ink_2, past);
            let side = 6.0 + 3.0 * lit;
            let dot = div()
                .size(px(side))
                .rounded(px(side / 2.0))
                .bg(mix(c.surface_3, tint, lit))
                .opacity(1.0 - past);
            div()
                .debug_selector(|| format!("step-{i}"))
                .flex()
                .flex_none()
                .items_center()
                .gap(px(8.0))
                .h(px(ROW))
                .text_color(ink)
                .when(i == at, |el| el.font_weight(FontWeight::SEMIBOLD))
                .child(center().child(dot).when(past > 0.0, |el| {
                    let check = center().absolute().inset_0().opacity(past);
                    el.child(check.child(icon("check", 14.0, ink)))
                }))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(LongText::new(("step", i), name)),
                )
        };
        div()
            .id(("steps-view", self.session))
            .debug_selector(|| "steps".into())
            .relative()
            .w_full()
            .h(px(stages.len().min(SEEN) as f32 * ROW))
            .overflow_hidden()
            .when(max > 0.0, |el| {
                el.on_scroll(move |event: &ScrollEvent, window, cx| {
                    state.update(cx, |state, cx| state.roll(event.delta, max, window, cx));
                    cx.stop_propagation();
                })
            })
            .child(
                div().absolute().top(px(-y)).left_0().w_full().children(
                    stages
                        .into_iter()
                        .zip(rows)
                        .enumerate()
                        .map(|(i, (name, (lit, past)))| row(i, name.into(), lit, past)),
                ),
            )
    }
}

fn center() -> Div {
    div()
        .relative()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(14.0))
}
