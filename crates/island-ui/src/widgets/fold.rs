use gpui::prelude::*;
use gpui::{div, px, AnyElement, App, ElementId, Window};

use super::{run, FULL};
use crate::motion::{Spring, HOVER};

#[derive(IntoElement)]
pub struct Fold {
    id: ElementId,
    open: bool,
    children: Vec<AnyElement>,
}

struct State {
    t: Spring,
    height: f32,
}

impl Fold {
    pub fn new(id: impl Into<ElementId>, open: bool) -> Self {
        Self {
            id: id.into(),
            open,
            children: Vec::new(),
        }
    }
}

impl ParentElement for Fold {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for Fold {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let now = cx.background_executor().now();
        let target = if self.open { FULL } else { 0.0 };
        let state = window.use_keyed_state((self.id.clone(), "fold"), cx, |_, _| State {
            t: Spring::at(target, now),
            height: 0.0,
        });
        let (t, height) = state.update(cx, |state, cx| {
            if state.height == 0.0 && !state.t.settled() {
                state.t.place(state.t.value(), now);
            }
            state.t.aim(target, HOVER, now);
            run(&mut [&mut state.t], window, cx);
            (state.t.value() / FULL, state.height)
        });
        let shown = t > 0.0 || self.open;
        let whole = t >= 1.0;
        div()
            .on_children_prepainted(move |bounds, _, cx| {
                if let Some(first) = bounds.first() {
                    state.update(cx, |state, _| state.height = first.size.height.into());
                }
            })
            .id(self.id)
            .flex()
            .flex_col()
            .flex_none()
            .w_full()
            .when(!whole, |el| el.overflow_y_hidden())
            .when(height == 0.0 && !whole, |el| el.h_0())
            .when(shown, |el| {
                el.child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_none()
                        .w_full()
                        .opacity(t)
                        // 负边距收高 全开后高度跟内容走
                        .mb(px(-(1.0 - t) * height))
                        .children(self.children),
                )
            })
    }
}
