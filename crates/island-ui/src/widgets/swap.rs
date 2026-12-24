use std::fmt;
use std::time::Instant;

use gpui::prelude::*;
use gpui::{div, px, AnyElement, App, ElementId, Window};

use super::{run, FULL};
use crate::motion::{reduced, Fade, Feel, Spring, SWAP};

const SHIFT: f32 = 28.0;
const OUT: Feel = Feel {
    duration: 0.16,
    bounce: 0.0,
};
/// 负值让淡入晚于淡出
const UNSEEN: f32 = -0.5 * FULL;

type Build<K> = Box<dyn Fn(&K, &mut Window, &mut App) -> AnyElement>;

#[derive(IntoElement)]
pub struct Swap<K: Clone + PartialEq + 'static> {
    id: ElementId,
    key: K,
    at: i32,
    build: Build<K>,
}

impl<K: Clone + PartialEq + 'static> fmt::Debug for Swap<K> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Swap").finish_non_exhaustive()
    }
}

struct Pane<K> {
    key: K,
    x: Spring,
    shown: Spring,
    /// 减少动态时的起点与淡变
    fade: Option<(f32, Fade)>,
}

impl<K> Pane<K> {
    fn new(key: K, x: f32, shown: f32, now: Instant) -> Self {
        Self {
            key,
            x: Spring::at(x, now),
            shown: Spring::at(shown, now),
            fade: None,
        }
    }

    fn shown(&self, now: Instant) -> f32 {
        let to = self.shown.target();
        self.fade.map_or(self.shown.value(), |(from, fade)| {
            from + (to - from) * fade.progress(now)
        })
    }

    fn aim(&mut self, x: f32, shown: f32, feel: Feel, now: Instant) {
        let from = self.shown(now).max(0.0);
        self.fade = reduced().then(|| (from, Fade::new(now, 0, 100)));
        self.x.aim(x, feel, now);
        self.shown.aim(shown, feel, now);
    }
}

struct State<K> {
    panes: Vec<Pane<K>>,
    at: i32,
}

impl<K: Clone + PartialEq + 'static> Swap<K> {
    /// at 只用来定方向 旧内容也由 build 画
    pub fn new<E: IntoElement>(
        id: impl Into<ElementId>,
        key: K,
        at: i32,
        build: impl Fn(&K, &mut Window, &mut App) -> E + 'static,
    ) -> Self {
        Self {
            id: id.into(),
            key,
            at,
            build: Box::new(move |key, window, cx| build(key, window, cx).into_any_element()),
        }
    }
}

impl<K: Clone + PartialEq + 'static> RenderOnce for Swap<K> {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let now = cx.background_executor().now();
        let state = window.use_keyed_state((self.id.clone(), "panes"), cx, |_, _| State {
            panes: vec![Pane::new(self.key.clone(), 0.0, FULL, now)],
            at: self.at,
        });
        let panes: Vec<_> = state.update(cx, |state, cx| {
            let last = state.panes.last().is_some_and(|pane| pane.key == self.key);
            if !last {
                let side = if self.at > state.at { SHIFT } else { -SHIFT };
                let side = if reduced() { 0.0 } else { side };
                for pane in &mut state.panes {
                    pane.aim(-side, 0.0, OUT, now);
                }
                let back = state.panes.iter().position(|pane| pane.key == self.key);
                let mut pane = match back {
                    Some(i) => state.panes.remove(i),
                    None => Pane::new(self.key.clone(), side, UNSEEN, now),
                };
                pane.aim(0.0, FULL, SWAP, now);
                state.panes.push(pane);
            }
            state.at = self.at;
            let mut springs = Vec::new();
            for pane in &mut state.panes {
                springs.extend([&mut pane.x, &mut pane.shown]);
            }
            run(&mut springs, window, cx);
            let mut fades = state.panes.iter().filter_map(|pane| pane.fade);
            if fades.any(|(_, fade)| fade.linear(now) < 1.0) {
                window.request_animation_frame();
            }
            state
                .panes
                .retain(|pane| pane.shown.target() > 0.0 || pane.shown(now) > 0.0);
            let panes = state.panes.iter();
            panes
                .map(|pane| (pane.key.clone(), pane.x.value(), pane.shown(now) / FULL))
                .collect()
        });
        let last = panes.len() - 1;
        let views = panes.into_iter().enumerate().map(|(i, (key, x, shown))| {
            div()
                .absolute()
                .top_0()
                .left(px(x))
                .size_full()
                .opacity(shown.clamp(0.0, 1.0))
                .child((self.build)(&key, window, cx))
                // 离场的不再接点击
                .when(i < last, |el| {
                    el.child(div().absolute().inset_0().occlude())
                })
        });
        let views: Vec<_> = views.collect();
        div().id(self.id).relative().size_full().children(views)
    }
}
