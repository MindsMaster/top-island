use std::time::{Duration, Instant};

use gpui::prelude::*;
use gpui::{
    div, linear_color_stop, linear_gradient, px, App, Background, Div, Hsla, SharedString, Window,
};
use island_agents::hub::Phase;
use island_agents::AgentSession;
use island_state::{agents, tone};

use crate::look::Look;
use crate::morph::Pose;
use crate::motion::{curve, reduced, Curve, Feel, Spring, FINE, FULL, SWAP};
use crate::widgets::mix;

const FADE: Feel = Feel {
    duration: 0.3,
    bounce: 0.0,
};
const FLOW: Duration = Duration::from_millis(1800);
const SWING: Curve = (0.42, 0.0, 0.58, 1.0);

/// 数不清时当前段上的流光
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Flow {
    Loop,
    /// 每次有更新走一遍
    Once,
    Off,
}

#[derive(IntoElement, Clone)]
pub struct Meter {
    name: SharedString,
    phase: Phase,
    segments: usize,
    progress: f32,
    step: usize,
    counted: bool,
    updated: i64,
    flow: Flow,
    rest: Pose,
    pose: Pose,
}

struct State {
    width: Spring,
    segments: Spring,
    progress: Spring,
    gap: Spring,
    done: Spring,
    halt: Spring,
    whole: Spring,
    lit: Vec<Spring>,
    flow: Option<(i64, Instant)>,
}

impl State {
    fn new(m: &Meter, now: Instant) -> Self {
        let mut state = Self {
            width: Spring::at(m.rest.width * FINE, now),
            segments: Spring::at(m.segments as f32 * FULL, now),
            progress: Spring::at(m.progress * FULL, now),
            gap: Spring::at(m.gap() * FULL, now),
            done: Spring::at(0.0, now),
            halt: Spring::at(0.0, now),
            whole: Spring::at(0.0, now),
            lit: Vec::new(),
            flow: None,
        };
        let [done, halt, whole] = m.tints();
        state.done.place(done, now);
        state.halt.place(halt, now);
        state.whole.place(whole, now);
        state
    }

    fn aim(&mut self, m: &Meter, now: Instant) {
        self.width.aim(m.rest.width * FINE, SWAP, now);
        self.segments.aim(m.segments as f32 * FULL, SWAP, now);
        self.progress.aim(m.progress * FULL, SWAP, now);
        self.gap.aim(m.gap() * FULL, SWAP, now);
        let [done, halt, whole] = m.tints();
        self.done.aim(done, FADE, now);
        self.halt.aim(halt, FADE, now);
        self.whole.aim(whole, FADE, now);
        while self.lit.len() < m.segments {
            let on = m.lit(self.lit.len());
            self.lit.push(Spring::at(on, now));
        }
        for (i, lit) in self.lit.iter_mut().enumerate() {
            lit.aim(m.lit(i), FADE, now);
        }
        let flows = m.phase == Phase::Working && !m.counted && m.flow != Flow::Off && !reduced();
        let key = if m.flow == Flow::Once { m.updated } else { 0 };
        let last = self.flow.filter(|(last, _)| *last == key);
        self.flow = flows.then(|| last.unwrap_or((key, now)));
    }

    fn moving(&self) -> bool {
        let springs = [
            &self.width,
            &self.segments,
            &self.progress,
            &self.gap,
            &self.done,
            &self.halt,
            &self.whole,
        ];
        springs.into_iter().chain(&self.lit).any(|s| !s.settled())
    }

    fn flow(&self, flow: Flow, now: Instant) -> Option<f32> {
        let past = now.saturating_duration_since(self.flow?.1);
        let t = past.as_secs_f32() / FLOW.as_secs_f32();
        let t = if flow == Flow::Loop { t.fract() } else { t };
        (t < 1.0).then(|| curve(t, SWING))
    }
}

pub fn small(segments: usize) -> f32 {
    let (gap, unit) = if segments > 8 {
        (1, (60 / segments).max(2))
    } else {
        (2, (44 / segments).max(5))
    };
    (segments * unit + (segments - 1) * gap) as f32
}

impl Meter {
    pub fn new(name: impl Into<SharedString>, s: &AgentSession, rest: Pose) -> Self {
        Self {
            name: name.into(),
            phase: s.phase,
            segments: agents::segments(s),
            progress: agents::progress(s),
            step: s.step.saturating_sub(1),
            counted: agents::amount(s).is_some(),
            updated: s.updated_at,
            flow: Flow::Once,
            rest,
            pose: rest,
        }
    }

    pub fn flow(mut self, flow: Flow) -> Self {
        self.flow = flow;
        self
    }

    pub fn pose(mut self, pose: Pose) -> Self {
        self.pose = pose;
        self
    }

    fn gap(&self) -> f32 {
        if self.segments > 8 {
            1.0
        } else {
            2.0
        }
    }

    fn lit(&self, i: usize) -> f32 {
        if i == self.step && self.phase != Phase::Idle {
            FULL
        } else {
            0.0
        }
    }

    /// 全绿 当前段变橙 当前段整段涂满
    fn tints(&self) -> [f32; 3] {
        let waits = self.phase == Phase::Waiting;
        [self.phase == Phase::Idle, waits, waits && !self.counted].map(
            |on| {
                if on {
                    FULL
                } else {
                    0.0
                }
            },
        )
    }

    fn draw(&self, state: &State, now: Instant, look: Look) -> Div {
        let c = look.palette();
        let work = look.skin(tone::WORKING).tint;
        let wait = look.skin(tone::WAITING).vivid;
        let green = look.skin(tone::DONE).tint;
        let part = |spring: &Spring| spring.value() / FULL;
        let (done, halt, whole) = (part(&state.done), part(&state.halt), part(&state.whole));

        let width = self.pose.width * state.width.value() / (self.rest.width * FINE);
        let (tall, round) = (self.pose.height, self.pose.round);
        let base = div()
            .debug_selector(|| self.name.to_string())
            .relative()
            .flex_none()
            .w(px(width))
            .h(px(tall));
        let full = state.progress.value() >= state.segments.value();
        if done >= 1.0 && (full || state.progress.settled()) {
            return base.rounded(px(round)).bg(green);
        }

        // 高 5 的缝比高 6 的窄 1
        let gap = (part(&state.gap) + (tall - 5.0).clamp(0.0, 1.0)) * (1.0 - done);
        // 不到半像素的缝取整后忽有忽无
        let gap = if gap < 0.5 { 0.0 } else { gap };
        let segments = part(&state.segments).max(1.0);
        let unit = (width - gap * (segments - 1.0)) / segments;
        let count = (segments - 0.001).ceil() as usize;
        let inner = round * (1.0 - done);
        let flow = state.flow(self.flow, now);

        base.children((0..count).map(|i| {
            let grown = (segments - i as f32).min(1.0);
            let left = match i {
                0 => 0.0,
                _ => unit * i as f32 + gap * (i as f32 - 1.0 + grown),
            };
            // 后一段会盖住 免得露缝
            let lap = if gap == 0.0 && i + 1 < count {
                1.0
            } else {
                0.0
            };
            let wide = unit * grown + lap;
            let shape = |color: Background| {
                div()
                    .absolute()
                    .top_0()
                    .w(px(wide))
                    .h_full()
                    .rounded_l(px(if i == 0 { round } else { inner }))
                    .rounded_r(px(if i + 1 == count { round } else { inner }))
                    .bg(color)
            };
            // 圆角靠整段的形状 长短靠裁剪
            let slice = |from: f32, to: f32, color: Background| {
                div()
                    .absolute()
                    .top_0()
                    .left(px(from))
                    .w(px(to - from))
                    .h_full()
                    .overflow_hidden()
                    .child(shape(color).left(px(-from)))
            };
            let lit = state.lit.get(i).map_or(0.0, part);
            let ink = mix(mix(work, wait, halt * lit), green, done);
            let under = mix(c.surface_3, mix(c.surface, ink, 0.32), lit);
            let under = mix(under, ink, whole * lit);
            let fill = ((part(&state.progress) - i as f32) / grown).clamp(0.0, 1.0) * wide;
            let light = flow.filter(|_| i == self.step);
            let name = self.name.clone();
            div()
                .debug_selector(|| format!("{}-{i}", self.name))
                .absolute()
                .top_0()
                .left(px(left))
                .w(px(wide))
                .h_full()
                .when(fill < wide, |el| el.child(shape(under.into()).left_0()))
                .when(fill > 0.0, |el| {
                    el.child(
                        slice(0.0, fill, ink.into())
                            .debug_selector(move || format!("{name}-fill-{i}")),
                    )
                })
                .children(light.into_iter().flat_map(|t| {
                    let from = (1.5 * t - 0.5) * wide;
                    let half = wide / 4.0;
                    let clear = ink.opacity(0.0);
                    [(from, clear, ink), (from + half, ink, clear)]
                        .into_iter()
                        .filter_map(|(from, a, b)| {
                            let (l, r) = (from.max(0.0), (from + half).min(wide));
                            (r > l).then(|| slice(l, r, glow(from / wide, half / wide, a, b)))
                        })
                        .collect::<Vec<_>>()
                }))
        }))
    }
}

fn glow(from: f32, length: f32, a: Hsla, b: Hsla) -> Background {
    linear_gradient(
        90.0,
        linear_color_stop(a, from),
        linear_color_stop(b, from + length),
    )
}

impl RenderOnce for Meter {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let now = cx.background_executor().now();
        let look = Look::get(cx);
        let state = window.use_keyed_state(self.name.clone(), cx, |_, _| State::new(&self, now));
        state.update(cx, |state, _| {
            state.aim(&self, now);
            if state.moving() || state.flow(self.flow, now).is_some() {
                window.request_animation_frame();
            }
            self.draw(state, now, look)
        })
    }
}
