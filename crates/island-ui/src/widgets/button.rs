use gpui::prelude::*;
use gpui::{
    div, px, size, turns, App, ClickEvent, Div, ElementId, FocusHandle, FontWeight, Hsla,
    SharedString, StyleRefinement, Transformation, Window,
};

use super::{mix, run, Act, Tap, FULL};
use crate::look::{icon, Look};
use crate::motion::{Spring, HOVER};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tone {
    Plain,
    Solid,
    Danger,
}

#[derive(IntoElement)]
pub struct Button {
    id: ElementId,
    label: SharedString,
    tone: Tone,
    small: bool,
    height: f32,
    corner: f32,
    style: Div,
    disabled: bool,
    focus: Option<FocusHandle>,
    pub(super) act: Option<Act<ClickEvent>>,
}

impl Button {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            tone: Tone::Plain,
            small: false,
            height: 32.0,
            corner: 10.0,
            style: div(),
            disabled: false,
            focus: None,
            act: None,
        }
    }

    pub fn solid(mut self) -> Self {
        self.tone = Tone::Solid;
        self
    }

    pub fn danger(mut self) -> Self {
        self.tone = Tone::Danger;
        self
    }

    pub fn small(mut self) -> Self {
        self.small = true;
        self.height = 28.0;
        self
    }

    pub fn corner(mut self, corner: f32) -> Self {
        self.corner = corner;
        self
    }

    pub fn focus(mut self, focus: &FocusHandle) -> Self {
        self.focus = Some(focus.clone());
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

impl Styled for Button {
    fn style(&mut self) -> &mut StyleRefinement {
        self.style.style()
    }
}

impl RenderOnce for Button {
    fn render(mut self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let look = Look::get(cx);
        let c = look.palette();
        let (rest, ink) = match (self.tone, self.small) {
            (Tone::Solid, false) => (c.ink_1, c.surface),
            (Tone::Solid, true) => (c.accent, c.on_accent),
            (tone, small) => (
                if small { c.surface_2 } else { c.surface_3 },
                if tone == Tone::Danger {
                    c.danger
                } else {
                    c.ink_1
                },
            ),
        };
        let (hot, down) = match (self.tone, self.small) {
            (Tone::Solid, _) => (mix(rest, c.surface, 0.14), mix(rest, c.surface, 0.24)),
            (_, true) => (c.surface_3, mix(c.surface_3, c.ink_1, 0.08)),
            (_, false) => (mix(rest, c.ink_1, 0.08), mix(rest, c.ink_1, 0.16)),
        };
        let faded = self.disabled && self.tone == Tone::Solid;
        let ink = match (self.disabled, faded) {
            (true, false) => c.ink_3,
            _ => ink,
        };
        let mut tap = Tap::new(self.id)
            .fill(rest, hot, down)
            .round(self.corner)
            .sink(1.5)
            .label(self.label.clone())
            .disabled(self.disabled)
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .h(px(self.height))
            .px(px(if self.small { 12.0 } else { 16.0 }))
            .text_color(ink)
            .whitespace_nowrap()
            .when(!self.small, |el| el.font_weight(FontWeight::MEDIUM))
            .when(faded, |el| el.opacity(0.4))
            .child(div().relative().min_w_0().truncate().child(self.label));
        tap.style().refine(self.style.style());
        if let Some(focus) = &self.focus {
            tap = tap.focus(focus);
        }
        tap.when_some(self.act, |el, act| {
            el.on_click(move |event, window, cx| act(event, window, cx))
        })
    }
}

pub(super) fn glyph(
    id: impl Into<ElementId>,
    name: SharedString,
    side: f32,
    color: Hsla,
    scale: f32,
    window: &mut Window,
    cx: &mut App,
) -> Div {
    let now = cx.background_executor().now();
    let state = window.use_keyed_state(id, cx, |_, _| {
        (name.clone(), None::<SharedString>, Spring::at(FULL, now))
    });
    let (old, t) = state.update(cx, |(at, old, t), cx| {
        if *at != name {
            *old = Some(std::mem::replace(at, name.clone()));
            t.place(0.0, now);
            t.aim(FULL, HOVER, now);
        }
        run(&mut [t], window, cx);
        (old.clone().filter(|_| !t.settled()), t.value() / FULL)
    });
    let draw =
        |name: SharedString, t: f32| {
            let k = scale * (0.7 + 0.3 * t);
            div().absolute().inset_0().opacity(t).child(
                icon(name, side, color).with_transformation(Transformation::scale(size(k, k))),
            )
        };
    div()
        .relative()
        .flex_none()
        .size(px(side))
        .children(old.map(|old| draw(old, 1.0 - t)))
        .child(draw(name, t))
}

#[derive(IntoElement)]
pub struct IconButton {
    id: ElementId,
    name: SharedString,
    label: SharedString,
    side: f32,
    glyph: f32,
    corner: f32,
    fill: Hsla,
    hot: Option<Hsla>,
    ink: Option<Hsla>,
    danger: bool,
    disabled: bool,
    loose: bool,
    pub(super) act: Option<Act<ClickEvent>>,
}

impl IconButton {
    pub fn new(
        id: impl Into<ElementId>,
        name: impl Into<SharedString>,
        label: impl Into<SharedString>,
    ) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            label: label.into(),
            side: 32.0,
            glyph: 20.0,
            corner: 10.0,
            fill: gpui::transparent_black(),
            hot: None,
            ink: None,
            danger: false,
            disabled: false,
            loose: false,
            act: None,
        }
    }

    /// 按钮边长 图标边长
    pub fn size(mut self, side: f32, glyph: f32) -> Self {
        self.side = side;
        self.glyph = glyph;
        self
    }

    pub fn corner(mut self, corner: f32) -> Self {
        self.corner = corner;
        self
    }

    /// 正圆 直径 36
    pub fn round(self, cx: &App) -> Self {
        let c = Look::get(cx).palette();
        self.size(36.0, 20.0)
            .corner(18.0)
            .fill(c.surface_2, c.surface_3)
    }

    pub fn fill(mut self, rest: Hsla, hot: Hsla) -> Self {
        self.fill = rest;
        self.hot = Some(hot);
        self
    }

    pub fn ink(mut self, ink: Hsla) -> Self {
        self.ink = Some(ink);
        self
    }

    pub fn danger(mut self) -> Self {
        self.danger = true;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// 按住可拖外层 拖过就不算点
    pub fn loose(mut self) -> Self {
        self.loose = true;
        self
    }
}

impl RenderOnce for IconButton {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let look = Look::get(cx);
        let c = look.palette();
        let danger = c.danger;
        let hot = self.hot.unwrap_or(c.surface_3);
        let ink = self.ink.unwrap_or(c.ink_1);
        let over = if self.danger { danger } else { ink };
        let (id, name, side) = (self.id.clone(), self.name, self.glyph);
        Tap::new(self.id)
            .fill(self.fill, hot, mix(hot, ink, 0.1))
            .round(self.corner)
            .sink(self.side * 0.04)
            .label(self.label)
            .disabled(self.disabled)
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .size(px(self.side))
            .when(self.disabled, |el| el.opacity(0.4))
            .when(self.loose, Tap::loose)
            .draw(move |touch| Glyph {
                scale: 1.0 - 0.1 * touch.down,
                ..Glyph::new((id, "glyph"), name, side, mix(ink, over, touch.hot))
            })
            .when_some(self.act, |el, act| {
                el.on_click(move |event, window, cx| act(event, window, cx))
            })
    }
}

#[derive(IntoElement)]
pub struct Glyph {
    id: ElementId,
    name: SharedString,
    side: f32,
    color: Hsla,
    scale: f32,
}

impl Glyph {
    pub fn new(
        id: impl Into<ElementId>,
        name: impl Into<SharedString>,
        side: f32,
        color: Hsla,
    ) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            side,
            color,
            scale: 1.0,
        }
    }
}

impl RenderOnce for Glyph {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        glyph(
            self.id, self.name, self.side, self.color, self.scale, window, cx,
        )
    }
}

pub(crate) fn arrow(
    id: impl Into<ElementId>,
    open: bool,
    side: f32,
    color: Hsla,
    window: &mut Window,
    cx: &mut App,
) -> gpui::Svg {
    let now = cx.background_executor().now();
    let target = if open { FULL } else { 0.0 };
    let turn = window.use_keyed_state(id, cx, |_, _| Spring::at(target, now));
    let turn = turn.update(cx, |turn, cx| {
        turn.aim(target, HOVER, now);
        run(&mut [turn], window, cx);
        turn.value() / FULL / 2.0
    });
    icon("down", side, color).with_transformation(Transformation::rotate(turns(turn)))
}

#[derive(IntoElement)]
pub struct TextButton {
    id: ElementId,
    label: SharedString,
    open: Option<bool>,
    pub(super) act: Option<Act<ClickEvent>>,
}

impl TextButton {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            open: None,
            act: None,
        }
    }

    pub fn open(mut self, open: bool) -> Self {
        self.open = Some(open);
        self
    }
}

impl RenderOnce for TextButton {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let c = Look::get(cx).palette();
        let base = if self.open == Some(true) {
            c.ink_1
        } else {
            c.ink_2
        };
        let label = self.label.clone();
        let arrow = self.open.map(|open| {
            let id = ElementId::from((self.id.clone(), "arrow"));
            arrow(id, open, 14.0, base, window, cx)
        });
        Tap::new(self.id)
            .round(8.0)
            .label(self.label)
            .flex()
            .flex_none()
            .items_center()
            .gap(px(4.0))
            .h(px(28.0))
            .px(px(12.0))
            .text_size(px(12.0))
            .draw(move |touch| {
                let ink = mix(base, c.ink_1, touch.hot);
                div()
                    .text_color(ink)
                    .opacity(1.0 - 0.3 * touch.down)
                    .child(label)
            })
            .children(arrow)
            .when_some(self.act, |el, act| {
                el.on_click(move |event, window, cx| act(event, window, cx))
            })
    }
}

#[derive(IntoElement)]
pub struct Chip {
    id: ElementId,
    label: SharedString,
    on: bool,
    pub(super) act: Option<Act<bool>>,
}

impl Chip {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>, on: bool) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            on,
            act: None,
        }
    }
}

impl RenderOnce for Chip {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let c = Look::get(cx).palette();
        let (rest, hot, ink) = if self.on {
            (c.surface_3, mix(c.surface_3, c.ink_1, 0.08), c.ink_1)
        } else {
            (gpui::transparent_black(), c.surface_2, c.ink_2)
        };
        let (label, on) = (self.label.clone(), self.on);
        Tap::new(self.id)
            .fill(rest, hot, mix(c.surface_3, c.ink_1, 0.12))
            .round(8.0)
            .sink(1.0)
            .label(self.label)
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .min_w(px(28.0))
            .h(px(28.0))
            .px(px(5.0))
            .draw(move |touch| {
                div()
                    .relative()
                    .text_color(mix(ink, c.ink_1, touch.hot))
                    .child(label)
            })
            .when_some(self.act, |el, act| {
                el.on_click(move |_, window, cx| act(&!on, window, cx))
            })
    }
}

#[derive(IntoElement)]
pub struct Tick {
    id: ElementId,
    label: SharedString,
    on: bool,
    quiet: bool,
    pub(super) act: Option<Act<bool>>,
}

impl Tick {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>, on: bool) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            on,
            quiet: false,
            act: None,
        }
    }

    /// 整行可点时 不另占 Tab 一站
    pub fn quiet(mut self) -> Self {
        self.quiet = true;
        self
    }
}

impl RenderOnce for Tick {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let c = Look::get(cx).palette();
        let now = cx.background_executor().now();
        let target = if self.on { FULL } else { 0.0 };
        let id = ElementId::from((self.id.clone(), "mark"));
        let mark = window.use_keyed_state(id, cx, |_, _| Spring::at(target, now));
        let mark = mark.update(cx, |mark, cx| {
            mark.aim(target, HOVER, now);
            run(&mut [mark], window, cx);
            mark.value() / FULL
        });
        let on = self.on;
        Tap::new(self.id)
            .round(9.0)
            .label(self.label)
            .flex_none()
            .size(px(18.0))
            .when(self.quiet, Tap::quiet)
            .draw(move |touch| {
                let k = 0.5 + 0.5 * mark;
                let border = mix(c.ink_3, c.ink_1, touch.hot);
                div()
                    .absolute()
                    .inset(px(touch.down))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(9.0))
                    .border(px(1.5))
                    .border_color(mix(border, c.surface_3, mark))
                    .bg(mix(gpui::transparent_black(), c.surface_3, mark))
                    .child(
                        icon("check", 12.0, c.ink_2.opacity(mark))
                            .with_transformation(Transformation::scale(size(k, k))),
                    )
            })
            .when_some(self.act, |el, act| {
                el.on_click(move |event, window, cx| {
                    if event.click_count() < 2 {
                        act(&!on, window, cx);
                    }
                })
            })
    }
}
