use gpui::prelude::*;
use gpui::{div, px, AnyElement, App, ElementId, Role, SharedString, Window};

use super::{hint, mix, run, Act, Tap};
use crate::look::Look;
use crate::motion::{Spring, HOVER};

const TRAVEL: f32 = 16.0;

#[derive(IntoElement)]
pub struct Switch {
    id: ElementId,
    on: bool,
    label: SharedString,
    disabled: bool,
    pub(super) act: Option<Act<bool>>,
}

impl Switch {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>, on: bool) -> Self {
        Self {
            id: id.into(),
            on,
            label: label.into(),
            disabled: false,
            act: None,
        }
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

impl RenderOnce for Switch {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let look = Look::get(cx);
        let c = look.palette();
        let now = cx.background_executor().now();
        let target = if self.on { TRAVEL } else { 0.0 };
        let id = ElementId::from((self.id.clone(), "knob"));
        let knob = window.use_keyed_state(id, cx, |_, _| Spring::at(target, now));
        let x = knob.update(cx, |knob, cx| {
            knob.aim(target, HOVER, now);
            run(&mut [knob], window, cx);
            knob.value()
        });
        let on = self.on;
        Tap::new(self.id)
            .round(11.0)
            .role(Role::Switch)
            .label(self.label)
            .disabled(self.disabled)
            .flex_none()
            .w(px(38.0))
            .h(px(22.0))
            .when(self.disabled, |el| el.opacity(0.4))
            .draw(move |touch| {
                let on = x / TRAVEL;
                let (wide, more) = (16.0 + 4.0 * touch.down, 0.1 * touch.hot);
                let track = mix(mix(c.surface_3, c.ink_1, more), c.accent, on);
                div()
                    .absolute()
                    .inset_0()
                    .rounded(px(11.0))
                    .bg(track)
                    .child(
                        div()
                            .absolute()
                            .top(px(3.0))
                            .left(px(3.0 + x - 4.0 * touch.down * on))
                            .w(px(wide))
                            .h(px(16.0))
                            .rounded(px(8.0))
                            .bg(mix(mix(c.ink_3, c.ink_1, touch.hot), c.on_accent, on)),
                    )
            })
            .when_some(self.act, |el, act| {
                el.on_click(move |_, window, cx| act(&!on, window, cx))
            })
    }
}

#[derive(IntoElement)]
pub struct SwitchRow {
    id: ElementId,
    label: SharedString,
    on: bool,
    disabled: bool,
    hint: Option<SharedString>,
    children: Vec<AnyElement>,
    pub(super) act: Option<Act<bool>>,
}

/// 放在名称与开关之间
impl ParentElement for SwitchRow {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl SwitchRow {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>, on: bool) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            on,
            disabled: false,
            hint: None,
            children: Vec::new(),
            act: None,
        }
    }

    pub fn hint(mut self, text: impl Into<SharedString>) -> Self {
        self.hint = Some(text.into());
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

impl RenderOnce for SwitchRow {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let c = Look::get(cx).palette();
        let (on, act) = (self.on, self.act);
        div()
            .id((self.id.clone(), "row"))
            .flex()
            .items_center()
            .gap(px(8.0))
            .w_full()
            .min_h(px(40.0))
            .when(self.disabled, |el| el.text_color(c.ink_3))
            .when_some(self.hint, |el, text| el.tooltip(hint(text)))
            .when_some(act.clone().filter(|_| !self.disabled), |el, act| {
                el.on_click(move |_, window, cx| act(&!on, window, cx))
            })
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .child(self.label.clone()),
            )
            .children(self.children)
            .child(
                Switch::new(self.id, self.label, on)
                    .disabled(self.disabled)
                    .when_some(act, |el, act| {
                        el.on_change(move |on, window, cx| act(on, window, cx))
                    }),
            )
    }
}
