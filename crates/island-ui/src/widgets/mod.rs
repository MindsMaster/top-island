use std::cell::Cell;
use std::fmt;
use std::rc::Rc;

use gpui::prelude::*;
use gpui::{
    canvas, div, px, App, Bounds, Canvas, ClickEvent, Div, Font, FontWeight, HitboxBehavior, Hsla,
    MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point, Rgba, SharedString,
    TextRun, Window,
};

use crate::look::Look;
use crate::motion::{Feel, Spring, FULL};

mod badge;
mod button;
mod digits;
mod fold;
mod hint;
mod input;
mod list;
mod long_text;
#[cfg(feature = "headless")]
pub mod rig;
mod roll;
mod ruler;
mod scroll;
mod segmented;
mod select;
mod slider;
mod stepper;
mod swap;
mod switch;
mod tap;
mod time_input;

pub use badge::badge;
pub(crate) use button::arrow;
pub use button::{Button, Chip, Glyph, IconButton, TextButton, Tick};
pub use digits::Digits;
pub use fold::Fold;
pub use hint::hint;
pub use input::{field, InputEvent, TextInput};
pub use list::List;
pub use long_text::LongText;
pub use roll::Roll;
pub use ruler::Ruler;
pub use scroll::Scroll;
pub(crate) use scroll::{LINE, REST};
pub use segmented::{Segmented, Tabs};
pub use select::Select;
pub use slider::Slider;
pub use stepper::Stepper;
pub use swap::Swap;
pub use switch::{Switch, SwitchRow};
pub use tap::{row, Tap, Touch};
pub use time_input::TimeInput;

type Act<T> = Rc<dyn Fn(&T, &mut Window, &mut App)>;

const PRESS: Feel = Feel {
    duration: 0.12,
    bounce: 0.0,
};

macro_rules! opaque {
    ($($name:ident $(<$arg:ident>)?),* $(,)?) => {
        $(impl $(<$arg>)? fmt::Debug for $name $(<$arg>)? {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.debug_struct(stringify!($name)).finish_non_exhaustive()
            }
        })*
    };
}

opaque!(
    Button, Chip, Fold, Glyph, IconButton, LongText, Roll, Ruler, Scroll, Segmented, Select,
    Slider, Stepper, Switch, SwitchRow, Tabs, Tap, TextButton, TextInput, Tick, TimeInput,
);

macro_rules! acts {
    ($($name:ident.$set:ident($field:ident: $arg:ty);)*) => {
        $(impl $name {
            pub fn $set(mut self, act: impl Fn(&$arg, &mut Window, &mut App) + 'static) -> Self {
                self.$field = Some(Rc::new(act));
                self
            }
        })*
    };
}

acts! {
    Tap.on_click(act: ClickEvent);
    Button.on_click(act: ClickEvent);
    IconButton.on_click(act: ClickEvent);
    TextButton.on_click(act: ClickEvent);
    Chip.on_change(act: bool);
    Tick.on_change(act: bool);
    Switch.on_change(act: bool);
    SwitchRow.on_change(act: bool);
    Segmented.on_change(act: usize);
    Tabs.on_change(act: usize);
    Select.on_change(act: usize);
    Stepper.on_change(act: i32);
    Slider.on_drag(drag: f32);
    Slider.on_change(act: f32);
    Slider.on_cancel(cancel: ());
    Ruler.on_change(act: u32);
    TimeInput.on_change(act: (u32, u32));
    TimeInput.on_enter(enter: ());
}

/// 启动时调一次
pub fn tab_keys(cx: &mut App) {
    cx.intercept_keystrokes(|event, window, cx| {
        let stroke = &event.keystroke;
        if stroke.key != "tab" || stroke.modifiers.control || stroke.modifiers.alt {
            return;
        }
        if stroke.modifiers.shift {
            window.focus_prev(cx);
        } else {
            window.focus_next(cx);
        }
        cx.stop_propagation();
    })
    .detach();
}

pub(crate) fn mix(from: Hsla, to: Hsla, t: f32) -> Hsla {
    let (from, to, t) = (Rgba::from(from), Rgba::from(to), t.clamp(0.0, 1.0));
    let a = from.a + (to.a - from.a) * t;
    if a <= 0.0 {
        return gpui::transparent_black();
    }
    let part = |x: f32, y: f32| (x * from.a * (1.0 - t) + y * to.a * t) / a;
    Rgba {
        r: part(from.r, to.r),
        g: part(from.g, to.g),
        b: part(from.b, to.b),
        a,
    }
    .into()
}

/// out 为外扩的像素
fn ring(radius: f32, out: f32, window: &mut Window, cx: &mut App) -> Div {
    let c = Look::get(cx).palette();
    let edge = div().absolute().inset(px(-out)).rounded(px(radius));
    if !window.last_input_was_keyboard() {
        return edge;
    }
    let focus = window.focused(cx);
    let last = window.use_keyed_state("ring", cx, |_, _| None);
    let fresh = last.update(cx, |last, _| {
        std::mem::replace(last, focus.clone()) != focus
    });
    edge.when(fresh, |el| el.child(reveal()))
        .child(
            div()
                .absolute()
                .inset_0()
                .rounded(px(radius))
                .border_2()
                .border_color(c.ink_1),
        )
        // 底色与圈同色时靠它分开
        .child(
            div()
                .absolute()
                .inset(px(2.0))
                .rounded(px(radius - 2.0))
                .border_1()
                .border_color(c.surface),
        )
}

/// 画出的那一帧让外层滚到这里
pub(crate) fn reveal() -> impl IntoElement {
    canvas(
        |bounds, window, _| window.request_autoscroll(bounds),
        |_, _, _, _| {},
    )
    .absolute()
    .inset_0()
}

fn text_width(text: &SharedString, window: &Window) -> f32 {
    weighed_width(text, window.text_style().font_weight, window)
}

pub(crate) fn weighed_width(text: &SharedString, weight: FontWeight, window: &Window) -> f32 {
    let style = window.text_style();
    let run = TextRun {
        len: text.len(),
        font: Font {
            weight,
            ..style.font()
        },
        color: style.color,
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let size = style.font_size.to_pixels(window.rem_size());
    let line = window
        .text_system()
        .shape_line(text.clone(), size, &[run], None);
    line.width().into()
}

fn font_size(window: &Window) -> f32 {
    window
        .text_style()
        .font_size
        .to_pixels(window.rem_size())
        .into()
}

fn run(springs: &mut [&mut Spring], window: &Window, cx: &App) {
    let now = cx.background_executor().now();
    let mut moving = false;
    for spring in springs {
        spring.advance(now);
        moving |= !spring.settled();
    }
    if moving {
        window.request_animation_frame();
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Grab {
    Start,
    Move,
    End,
    /// 没松手就断了 如窗口藏起
    Cancel,
}

pub(crate) fn grab(
    held: Rc<Cell<bool>>,
    then: impl Fn(Grab, Point<Pixels>, Bounds<Pixels>, &mut Window, &mut App) + 'static,
) -> Canvas<gpui::Hitbox> {
    let then = Rc::new(then);
    canvas(
        |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
        move |bounds, hitbox, window, _| {
            window.on_mouse_event({
                let (held, then) = (held.clone(), then.clone());
                move |event: &MouseDownEvent, phase, window, cx| {
                    if phase.bubble()
                        && event.button == MouseButton::Left
                        && hitbox.is_hovered(window)
                    {
                        held.set(true);
                        then(Grab::Start, event.position, bounds, window, cx);
                        cx.stop_propagation();
                    }
                }
            });
            window.on_mouse_event({
                let (held, then) = (held.clone(), then.clone());
                move |event: &MouseMoveEvent, phase, window, cx| {
                    if !phase.bubble() || !held.get() {
                        return;
                    }
                    let grab = if event.pressed_button == Some(MouseButton::Left) {
                        Grab::Move
                    } else {
                        held.set(false);
                        Grab::Cancel
                    };
                    then(grab, event.position, bounds, window, cx);
                    cx.stop_propagation();
                }
            });
            window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
                if phase.capture() && event.button == MouseButton::Left && held.replace(false) {
                    then(Grab::End, event.position, bounds, window, cx);
                }
            });
        },
    )
    .absolute()
    .inset_0()
}
