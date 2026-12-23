use gpui::prelude::*;
use gpui::{
    div, px, App, ElementId, FocusHandle, FontWeight, KeyDownEvent, Role, SharedString, Window,
};

use super::{mix, ring, run, Act, Tap};
use crate::look::Look;
use crate::motion::{Spring, HOVER};

#[derive(IntoElement)]
pub struct Segmented {
    id: ElementId,
    labels: Vec<SharedString>,
    at: usize,
    width: f32,
    pub(super) act: Option<Act<usize>>,
}

impl Segmented {
    pub fn new<L: Into<SharedString>>(
        id: impl Into<ElementId>,
        labels: impl IntoIterator<Item = L>,
        at: usize,
    ) -> Self {
        Self {
            id: id.into(),
            labels: labels.into_iter().map(Into::into).collect(),
            at,
            width: 64.0,
            act: None,
        }
    }

    pub fn width(mut self, width: f32) -> Self {
        self.width = width;
        self
    }
}

impl RenderOnce for Segmented {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let c = Look::get(cx).palette();
        let now = cx.background_executor().now();
        let target = self.at as f32 * self.width;
        let state = window.use_keyed_state((self.id.clone(), "mark"), cx, |_, cx| {
            (Spring::at(target, now), cx.focus_handle().tab_stop(true))
        });
        let (x, focus) = state.update(cx, |(mark, focus), cx| {
            mark.aim(target, HOVER, now);
            run(&mut [mark], window, cx);
            (mark.value(), focus.clone())
        });
        let focused = focus.is_focused(window);
        let (count, at, width) = (self.labels.len(), self.at, self.width);
        let base = self.id.clone();
        let segments = self.labels.into_iter().enumerate().map(|(i, label)| {
            let near = 1.0 - ((x / width) - i as f32).abs().min(1.0);
            let (act, focus) = (self.act.clone(), focus.clone());
            Tap::new((base.clone(), format!("{i}")))
                .quiet()
                .round(10.0)
                .role(Role::RadioButton)
                .label(label.clone())
                .flex()
                .items_center()
                .justify_center()
                .w(px(width))
                .h_full()
                .px(px(6.0))
                .draw(move |touch| {
                    div()
                        .relative()
                        .min_w_0()
                        .truncate()
                        .text_color(mix(c.ink_2, c.ink_1, near.max(touch.hot)))
                        .opacity(1.0 - 0.3 * touch.down)
                        .child(label)
                })
                .on_click(move |_, window, cx| {
                    window.focus(&focus, cx);
                    if let Some(act) = act.as_ref().filter(|_| i != at) {
                        act(&i, window, cx);
                    }
                })
        });
        div()
            .id(self.id)
            .relative()
            .role(Role::RadioGroup)
            .track_focus(&focus)
            .flex()
            .flex_none()
            .h(px(28.0))
            .rounded(px(10.0))
            .bg(c.surface_2)
            .when_some(self.act.clone(), |el, act| {
                el.on_key_down(move |event: &KeyDownEvent, window, cx| {
                    let next = match event.keystroke.key.as_str() {
                        "right" | "down" => (at + 1) % count,
                        "left" | "up" => (at + count - 1) % count,
                        _ => return,
                    };
                    act(&next, window, cx);
                    cx.stop_propagation();
                })
            })
            .child(
                div()
                    .absolute()
                    .left(px(x))
                    .w(px(width))
                    .h_full()
                    .rounded(px(10.0))
                    .bg(c.surface_3),
            )
            .children(segments)
            .when(focused, |el| el.child(ring(10.0, 0.0, window, cx)))
    }
}

#[derive(IntoElement)]
pub struct Tabs {
    id: ElementId,
    labels: Vec<SharedString>,
    at: usize,
    gap: f32,
    pub(super) act: Option<Act<usize>>,
}

impl Tabs {
    pub fn new<L: Into<SharedString>>(
        id: impl Into<ElementId>,
        labels: impl IntoIterator<Item = L>,
        at: usize,
    ) -> Self {
        Self {
            id: id.into(),
            labels: labels.into_iter().map(Into::into).collect(),
            at,
            gap: 16.0,
            act: None,
        }
    }

    pub fn gap(mut self, gap: f32) -> Self {
        self.gap = gap;
        self
    }
}

fn tab(label: SharedString, on: bool) -> gpui::Div {
    div()
        .whitespace_nowrap()
        .font_weight(if on {
            FontWeight::SEMIBOLD
        } else {
            FontWeight::NORMAL
        })
        .child(label)
}

impl RenderOnce for Tabs {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let c = Look::get(cx).palette();
        let focus = window.use_keyed_state((self.id.clone(), "focus"), cx, |_, cx| {
            cx.focus_handle().tab_stop(true)
        });
        let focus: FocusHandle = focus.read(cx).clone();
        let focused = focus.is_focused(window);
        let (count, at) = (self.labels.len(), self.at);
        let base = self.id.clone();
        let tabs = self.labels.into_iter().enumerate().map(|(i, label)| {
            let on = i == at;
            let (act, focus) = (self.act.clone(), focus.clone());
            Tap::new((base.clone(), format!("{i}")))
                .quiet()
                .role(Role::Tab)
                .label(label.clone())
                .px(px(self.gap / 2.0))
                .py(px(4.0))
                // 占住粗体的宽 选中时邻居不挪
                .child(tab(label.clone(), true).opacity(0.0))
                .draw(move |touch| {
                    tab(label, on)
                        .absolute()
                        .inset_0()
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_color(mix(if on { c.ink_1 } else { c.ink_2 }, c.ink_1, touch.hot))
                        .opacity(1.0 - 0.3 * touch.down)
                })
                .on_click(move |_, window, cx| {
                    window.focus(&focus, cx);
                    if let Some(act) = act.as_ref().filter(|_| !on) {
                        act(&i, window, cx);
                    }
                })
        });
        div()
            .id(self.id)
            .relative()
            .role(Role::TabList)
            .track_focus(&focus)
            .flex()
            .flex_none()
            .when_some(self.act.clone(), |el, act| {
                el.on_key_down(move |event: &KeyDownEvent, window, cx| {
                    let next = match event.keystroke.key.as_str() {
                        "right" => (at + 1) % count,
                        "left" => (at + count - 1) % count,
                        _ => return,
                    };
                    act(&next, window, cx);
                    cx.stop_propagation();
                })
            })
            .children(tabs)
            .when(focused, |el| el.child(ring(8.0, 0.0, window, cx)))
    }
}
