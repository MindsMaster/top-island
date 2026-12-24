use std::time::{Duration, Instant};

use gpui::prelude::*;
use gpui::{
    canvas, div, px, App, Context, Div, ElementId, FontWeight, Hsla, SharedString, Task as Job,
    Window,
};

use super::{text_width, weighed_width};
use crate::motion::reduced;

const WAIT: Duration = Duration::from_millis(400);
/// 像素每秒
const SPEED: f32 = 60.0;
const BACK: f32 = 360.0;
const TAIL: f32 = 8.0;

#[derive(IntoElement)]
pub struct LongText {
    id: ElementId,
    text: SharedString,
    tail: Option<(SharedString, Hsla)>,
    play: Option<bool>,
}

type Words = (SharedString, Option<SharedString>);

struct State {
    words: Words,
    hovered: bool,
    view: f32,
    from: f32,
    to: f32,
    start: Instant,
    wait: Option<Job<()>>,
}

impl State {
    fn length(&self) -> f32 {
        let speed = if self.to > self.from { SPEED } else { BACK };
        (self.to - self.from).abs() / speed
    }

    fn progress(&self, now: Instant) -> f32 {
        let past = now.saturating_duration_since(self.start).as_secs_f32();
        if self.length() > 0.0 && !reduced() {
            (past / self.length()).min(1.0)
        } else {
            1.0
        }
    }

    fn at(&self, now: Instant) -> f32 {
        let t = self.progress(now);
        self.from + (self.to - self.from) * t * t * (3.0 - 2.0 * t)
    }

    fn aim(&mut self, to: f32, now: Instant) {
        self.from = self.at(now);
        self.to = to;
        self.start = now;
    }

    fn restart(&mut self, words: Words, width: f32, cx: &mut Context<Self>) {
        self.words = words;
        (self.from, self.to) = (0.0, 0.0);
        let inside = std::mem::take(&mut self.hovered);
        self.hover(inside, width, cx);
    }

    fn hover(&mut self, inside: bool, width: f32, cx: &mut Context<Self>) {
        if self.hovered == inside {
            return;
        }
        self.hovered = inside;
        self.wait = None;
        let now = cx.background_executor().now();
        if inside {
            self.wait = Some(cx.spawn(async move |this, cx| {
                cx.background_executor().timer(WAIT).await;
                let _ = this.update(cx, |this, cx| {
                    let over = width - this.view;
                    if over >= 2.0 {
                        this.aim(over, cx.background_executor().now());
                        cx.notify();
                    }
                });
            }));
        } else {
            self.aim(0.0, now);
        }
        cx.notify();
    }
}

/// 单行排版遇换行会崩
fn flat(text: impl Into<SharedString>) -> SharedString {
    text.into().replace(['\n', '\r'], " ").into()
}

impl LongText {
    pub fn new(id: impl Into<ElementId>, text: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            text: flat(text),
            tail: None,
            play: None,
        }
    }

    pub fn tail(mut self, text: impl Into<SharedString>, color: Hsla) -> Self {
        self.tail = Some((flat(text), color));
        self
    }

    /// 由外层决定悬停 如整行
    pub fn play(mut self, play: bool) -> Self {
        self.play = Some(play);
        self
    }
}

impl RenderOnce for LongText {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let now = cx.background_executor().now();
        let words = (self.text.clone(), self.tail.as_ref().map(|t| t.0.clone()));
        let state = window.use_keyed_state((self.id.clone(), "at"), cx, |_, _| State {
            words: words.clone(),
            hovered: false,
            view: 0.0,
            from: 0.0,
            to: 0.0,
            start: now,
            wait: None,
        });
        let rest = self.tail.as_ref().map_or(0.0, |(tail, _)| {
            TAIL + weighed_width(tail, FontWeight::NORMAL, window)
        });
        let width = text_width(&self.text, window) + rest;
        let at = state.update(cx, |state, cx| {
            if state.words != words {
                state.restart(words, width, cx);
            }
            if let Some(play) = self.play {
                state.hover(play, width, cx);
            }
            if state.progress(now) < 1.0 {
                window.request_animation_frame();
            }
            state.at(now)
        });
        let measure = state.clone();
        let line = |cut: bool| -> Div {
            let text = div().whitespace_nowrap().child(self.text.clone());
            let text = text.when(cut, |el| el.truncate());
            let Some((tail, color)) = self.tail.clone() else {
                return text;
            };
            let tail = div()
                .flex_none()
                .ml(px(TAIL))
                .font_weight(FontWeight::NORMAL)
                .text_color(color)
                .child(tail)
                .when(cut, |el| el.flex_1().min_w_0().truncate());
            div()
                .flex()
                .whitespace_nowrap()
                .child(text.flex_none().when(cut, |el| el.max_w_full()))
                .child(tail)
        };
        div()
            .id(self.id)
            .relative()
            .min_w_0()
            .overflow_hidden()
            .child(line(true).when(at > 0.0, |el| el.opacity(0.0)))
            .when(at > 0.0, |el| {
                el.child(line(false).absolute().top_0().left(px(-at)))
            })
            .child(
                canvas(
                    move |bounds, _, cx| {
                        measure.update(cx, |state, _| state.view = bounds.size.width.into());
                    },
                    |_, _, _, _| {},
                )
                .absolute()
                .inset_0(),
            )
            .when(self.play.is_none(), |el| {
                el.on_hover(move |inside, _, cx| {
                    state.update(cx, |state, cx| state.hover(*inside, width, cx));
                })
            })
    }
}
