use std::rc::Rc;

use gpui::prelude::*;
use gpui::{div, px, AnyElement, App, ElementId, SharedString, Window};

use crate::motion::{Spring, FULL, HOVER};

const FAR: f32 = 10.0;

type Build = Rc<dyn Fn(ElementId, SharedString) -> AnyElement>;

#[derive(IntoElement, Clone)]
pub struct Turn {
    id: ElementId,
    text: SharedString,
    build: Build,
}

struct State {
    text: SharedString,
    /// 旧字 起始偏移 起始不透明度
    old: Option<(SharedString, f32, f32)>,
    t: Spring,
}

impl Turn {
    pub fn new<E: IntoElement>(
        id: impl Into<ElementId>,
        text: impl Into<SharedString>,
        build: impl Fn(ElementId, SharedString) -> E + 'static,
    ) -> Self {
        Self {
            id: id.into(),
            text: text.into(),
            build: Rc::new(move |id, text| build(id, text).into_any_element()),
        }
    }
}

impl RenderOnce for Turn {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let now = cx.background_executor().now();
        let state = window.use_keyed_state((self.id.clone(), "turn"), cx, |_, _| State {
            text: self.text.clone(),
            old: None,
            t: Spring::at(FULL, now),
        });
        let (old, t) = state.update(cx, |state, _| {
            state.t.advance(now);
            if state.text != self.text {
                let t = state.t.value() / FULL;
                let shift = if state.old.is_some() { 1.0 - t } else { 0.0 };
                let old = std::mem::replace(&mut state.text, self.text.clone());
                state.old = Some((old, shift, t));
                state.t.place(0.0, now);
                state.t.aim(FULL, HOVER, now);
            }
            if state.t.settled() {
                state.old = None;
            } else {
                window.request_animation_frame();
            }
            (state.old.clone(), state.t.value() / FULL)
        });
        let build = self.build;
        div()
            .id(self.id.clone())
            .relative()
            .min_w_0()
            .children(old.map(|(old, shift, shown)| {
                div()
                    .absolute()
                    .left_0()
                    .top(px(FAR * (shift * (1.0 - t) - t)))
                    .opacity(shown * (1.0 - t * 1.6).max(0.0))
                    .child(build((self.id.clone(), "old").into(), old))
            }))
            .child(
                div()
                    .relative()
                    .top(px(FAR * (1.0 - t)))
                    .opacity(t)
                    .child(build((self.id, "new").into(), self.text)),
            )
    }
}
