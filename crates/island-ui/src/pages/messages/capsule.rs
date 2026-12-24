use gpui::prelude::*;
use gpui::{div, px, Context, Div, Entity, Font, FontWeight, SharedString, TextRun, Window};
use island_state::notices::{Mask, Notice};
use island_state::Mode;

use super::avatar::{smudge, Face};
use super::line;
use crate::look::{ui_font, Look, Palette};
use crate::morph::{shared, Pose};
use crate::motion::{Spring, FULL, HOVER};
use crate::pages::cap;
use crate::widgets::{IconButton, LongText};
use crate::{strings as s, Store};

const AVATAR: f32 = 28.0;
const LEFT: f32 = 6.0;
const RIGHT: f32 = 16.0;
const GAP: f32 = 8.0;
const NAME: f32 = 112.0;
const WORDS: f32 = 302.0;
const ENDS: f32 = 72.0;
const RISE: f32 = 10.0;

#[derive(Clone)]
struct Words {
    key: SharedString,
    face: Face,
    name: SharedString,
    body: SharedString,
    masked: bool,
}

struct Old {
    words: Words,
    y: f32,
    shown: f32,
}

pub struct Capsule {
    store: Entity<Store>,
    words: Option<Words>,
    old: Option<Old>,
    quick: bool,
    width: f32,
    t: Spring,
    close: Spring,
}

impl Capsule {
    pub fn new(store: Entity<Store>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        cx.observe_in(&store, window, Self::take).detach();
        let now = cx.background_executor().now();
        let mut this = Self {
            store: store.clone(),
            words: None,
            old: None,
            quick: false,
            width: 0.0,
            t: Spring::at(FULL, now),
            close: Spring::at(0.0, now),
        };
        this.take(store, window, cx);
        this
    }

    fn take(&mut self, store: Entity<Store>, window: &mut Window, cx: &mut Context<Self>) {
        let store = store.read(cx);
        // 收走后照旧淡出
        let Some(notice) = &store.model.notices.popup else {
            return;
        };
        let now = cx.background_executor().now();
        let next = words(notice, store);
        let quick = store.model.view.mode == Mode::Quick;
        self.width = width(&next, window);
        self.quick = quick;
        self.close.aim(if quick { FULL } else { 0.0 }, HOVER, now);
        let words = self.words.replace(next.clone());
        if let Some(words) = words.filter(|words| words.key != next.key) {
            let (y, shown) = arrive(self.t.value() / FULL);
            self.old = Some(Old { words, y, shown });
            self.t.place(0.0, now);
            self.t.aim(FULL, HOVER, now);
        }
        cx.notify();
    }
}

fn arrive(t: f32) -> (f32, f32) {
    (RISE * (1.0 - t), ((t - 0.3) / 0.7).max(0.0))
}

fn words(notice: &Notice, store: &Store) -> Words {
    let mask = Mask::new(notice, &store.model.settings.notifications.privacy);
    Words {
        key: notice.key.clone().into(),
        face: Face::new(notice, store, mask.blur_avatar),
        name: line(notice.title()),
        body: mask
            .body
            .map_or_else(|| s::notify_private_body(store.lang()).into(), line),
        masked: mask.blur_name,
    }
}

fn width(words: &Words, window: &Window) -> f32 {
    let measure = |text: &SharedString, weight: FontWeight| {
        let run = TextRun {
            len: text.len(),
            font: Font {
                weight,
                ..ui_font()
            },
            color: gpui::black(),
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let system = window.text_system();
        let line = system.shape_line(text.clone(), px(14.0), &[run], None);
        f32::from(line.width())
    };
    let name = measure(&words.name, FontWeight::SEMIBOLD).min(NAME);
    let body = match &words.body {
        body if body.is_empty() => 0.0,
        body => GAP + measure(body, FontWeight::NORMAL),
    };
    let left = LEFT + AVATAR + GAP + RIGHT;
    left + (name + body).min(WORDS)
}

impl Words {
    fn name(&self, c: Palette) -> Div {
        let name = div().truncate().child(self.name.clone());
        let slot = div().relative().flex_none().max_w(px(NAME));
        if self.masked {
            slot.child(name.opacity(0.0)).child(
                smudge(px(8.0), c)
                    .absolute()
                    .top(px(6.0))
                    .left(px(3.0))
                    .right(px(3.0)),
            )
        } else {
            slot.child(name)
        }
    }

    fn draw(&self, name: (f32, f32), body: (f32, f32), read: bool, c: Palette) -> Div {
        let text = self.body.clone();
        div()
            .flex()
            .items_center()
            .gap(px(GAP))
            .max_w(px(WORDS))
            .child(self.name(c).top(px(name.0)).opacity(name.1))
            .when(!text.is_empty(), |el| {
                let id = gpui::ElementId::from(self.key.clone());
                el.child(
                    div()
                        .relative()
                        .top(px(body.0))
                        .opacity(body.1)
                        .min_w_0()
                        .font_weight(FontWeight::NORMAL)
                        .text_color(c.ink_2)
                        .child(LongText::new((id, "body"), text).play(read)),
                )
            })
    }
}

impl Render for Capsule {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let look = Look::get(cx);
        let c = look.palette();
        let now = cx.background_executor().now();
        let mut moving = false;
        for spring in [&mut self.t, &mut self.close] {
            spring.advance(now);
            moving |= !spring.settled();
        }
        if moving {
            window.request_animation_frame();
        }
        let Some(words) = &self.words else {
            return cap();
        };
        let t = self.t.value() / FULL;
        self.old.take_if(|_| t >= 1.0);
        let old = self.old.as_ref();

        let named =
            old.is_none_or(|o| o.words.name == words.name && o.words.masked == words.masked);
        let faced = old.is_none_or(|o| o.words.face.same(&words.face));
        let come = arrive(t);
        let rest = (0.0, 1.0);
        let face = words.face.clone();
        let close = self.close.value() / FULL;
        let live = self.quick && self.store.read(cx).still;

        cap()
            .relative()
            .pl(px(LEFT))
            .pr(px(RIGHT + if self.quick { ENDS } else { 0.0 }))
            .child(
                div()
                    .relative()
                    .flex_none()
                    .children(old.filter(|_| !faced).map(|old| {
                        let pose = Pose::square(AVATAR, 8.0);
                        old.words.face.draw(pose, c).absolute().top_0().left_0()
                    }))
                    .child(div().opacity(if faced { 1.0 } else { t }).child(shared(
                        "avatar",
                        Pose::square(AVATAR, 8.0),
                        move |pose| face.draw(pose, c),
                    ))),
            )
            .child(
                div()
                    .debug_selector(|| "words".into())
                    .relative()
                    .child(words.draw(if named { rest } else { come }, come, self.quick, c))
                    .children(old.map(|old| {
                        let shown = old.shown * (1.0 - t * 2.0).max(0.0);
                        let gone = (old.y - (old.y + RISE) * t, shown);
                        let name = if named { (0.0, 0.0) } else { gone };
                        old.words
                            .draw(name, gone, false, c)
                            .absolute()
                            .top_0()
                            .left_0()
                    })),
            )
            .when(close > 0.0, |el| {
                let button = IconButton::new("close", "small/close", s::settings_close(look.lang))
                    .size(32.0, 18.0);
                let store = self.store.clone();
                el.child(
                    div()
                        .absolute()
                        .top(px(4.0))
                        .left(px(self.width + ENDS - 36.0))
                        .opacity(close)
                        .child(if live {
                            button.on_click(move |_, _, cx| {
                                store.update(cx, |s, cx| {
                                    s.act(cx, |model, _, _| model.notices.close_popup());
                                });
                            })
                        } else {
                            button
                        }),
                )
            })
    }
}
