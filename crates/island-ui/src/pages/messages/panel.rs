use std::rc::Rc;

use gpui::prelude::*;
use gpui::{
    canvas, div, px, AnyElement, App, AvailableSpace, Context, Entity, FontWeight, MouseButton,
    SharedString, Window,
};

use super::avatar::Face;
use super::line;
use crate::look::{Look, Palette};
use crate::morph::{shared, Pose};
use crate::motion::{Fade, Spring, FULL, SWAP};
use crate::pages::{turn, when};
use crate::widgets::{row, Button, IconButton, List, LongText, Scroll, TextButton};
use crate::{strings as s, Store};

const ROW: f32 = 46.0;

struct Item {
    key: SharedString,
    face: Face,
    title: SharedString,
    app: SharedString,
    body: SharedString,
    arrival: i64,
}

pub struct Panel {
    store: Entity<Store>,
    items: Vec<Rc<Item>>,
    full: Spring,
    enabled: bool,
    turned: Option<Fade>,
}

impl Panel {
    pub fn new(store: Entity<Store>, _: &mut Window, cx: &mut Context<Self>) -> Self {
        cx.observe(&store, Self::take).detach();
        let now = cx.background_executor().now();
        let read = store.read(cx);
        let items = items(read);
        Self {
            full: Spring::at(if items.is_empty() { 0.0 } else { FULL }, now),
            items,
            enabled: read.model.settings.notifications.enabled,
            turned: None,
            store,
        }
    }

    fn take(&mut self, store: Entity<Store>, cx: &mut Context<Self>) {
        let now = cx.background_executor().now();
        let store = store.read(cx);
        let next = items(store);
        self.full
            .aim(if next.is_empty() { 0.0 } else { FULL }, SWAP, now);
        if !next.is_empty() {
            self.items = next;
        }
        let enabled = store.model.settings.notifications.enabled;
        if self.enabled != enabled {
            self.enabled = enabled;
            self.turned = Some(Fade::new(now, 0, 160));
        }
        cx.notify();
    }

    fn empty(&self, look: Look, shown: f32) -> AnyElement {
        let c = look.palette();
        let store = self.store.clone();
        let body = div()
            .absolute()
            .inset_0()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(12.0))
            .text_color(c.ink_2)
            .opacity(shown);
        if self.enabled {
            body.child(s::messages_empty(look.lang))
        } else {
            body.child(s::messages_off(look.lang)).child(
                Button::new("turn-on", s::messages_turn_on(look.lang)).on_click(move |_, _, cx| {
                    store.update(cx, |s, cx| {
                        s.act(cx, |model, _, out| {
                            model.change(|all| all.notifications.enabled = true, out);
                        });
                    });
                }),
            )
        }
        .into_any_element()
    }
}

fn items(store: &Store) -> Vec<Rc<Item>> {
    let items = store.model.notices.items.iter().map(|notice| {
        Rc::new(Item {
            key: notice.key.clone().into(),
            face: Face::new(notice, store, false),
            title: line(notice.title()),
            app: if notice.item.title.is_empty() {
                SharedString::default()
            } else {
                line(&notice.item.app)
            },
            body: line(&notice.item.body),
            arrival: notice.item.arrival,
        })
    });
    items.collect()
}

fn avatar(item: &Item, first: bool, c: Palette) -> AnyElement {
    let pose = Pose::square(32.0, 10.0);
    if first {
        let face = item.face.clone();
        shared("avatar", pose, move |pose| face.draw(pose, c)).into_any_element()
    } else {
        item.face.draw(pose, c).into_any_element()
    }
}

fn draw(
    item: &Rc<Item>,
    first: bool,
    when: SharedString,
    store: &Entity<Store>,
    look: Look,
    window: &Window,
    cx: &App,
) -> impl IntoElement {
    let c = look.palette();
    let id = gpui::ElementId::from(item.key.clone());
    let (open, delete) = (store.clone(), store.clone());
    let (opened, deleted) = (item.key.clone(), item.key.clone());
    let keys = window.last_input_was_keyboard();
    let item = item.clone();
    row(id.clone(), cx)
        .h(px(ROW))
        .label(item.title.clone())
        .on_click(move |_, _, cx| {
            open.update(cx, |s, cx| {
                s.act(cx, |model, _, out| {
                    let items = &model.notices.items;
                    out.extend(
                        items
                            .iter()
                            .find(|n| n.key == *opened)
                            .map(|n| n.activate()),
                    );
                });
            });
        })
        .draw(move |touch| {
            let on = if keys && touch.hovered {
                1.0
            } else {
                touch.hot
            };
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .size_full()
                .child(avatar(&item, first, c))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(
                            div()
                                .flex()
                                .items_baseline()
                                .gap(px(8.0))
                                .child(div().min_w_0().font_weight(FontWeight::SEMIBOLD).child(
                                    LongText::new((id.clone(), "title"), item.title.clone()),
                                ))
                                .when(!item.app.is_empty(), |el| {
                                    el.child(
                                        div()
                                            .flex_none()
                                            .max_w(px(120.0))
                                            .truncate()
                                            .text_size(px(12.0))
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(c.ink_2)
                                            .child(item.app.clone()),
                                    )
                                }),
                        )
                        .child(
                            div()
                                .text_color(c.ink_2)
                                .child(LongText::new((id.clone(), "body"), item.body.clone())),
                        ),
                )
                .child(
                    div()
                        .relative()
                        .flex_none()
                        .self_start()
                        .mt(px(5.0))
                        .min_w(px(24.0))
                        .text_size(px(12.0))
                        .line_height(px(18.0))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(c.ink_2)
                        .child(
                            div()
                                .text_right()
                                .opacity((1.0 - on * 2.0).max(0.0))
                                .child(when),
                        )
                        // 连着删时按偏了 不能算点到行
                        .child(
                            div()
                                .absolute()
                                .top(px(-5.0))
                                .right(px(-12.0))
                                .w(px(40.0))
                                .h(px(ROW))
                                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation()),
                        )
                        // 行滑到指针下 不动鼠标也能接着删
                        .child(
                            div().absolute().top_0().right(px(-8.0)).opacity(on).child(
                                IconButton::new(
                                    (id, "delete"),
                                    "close",
                                    s::messages_delete(look.lang),
                                )
                                .size(32.0, 16.0)
                                .on_click(move |_, _, cx| {
                                    delete.update(cx, |s, cx| {
                                        s.act(cx, |model, _, out| {
                                            model.notices.remove(&deleted, out);
                                        });
                                    });
                                }),
                            ),
                        ),
                )
        })
}

impl Render for Panel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let look = Look::get(cx);
        let moment = cx.background_executor().now();
        self.full.advance(moment);
        self.turned.take_if(|fade| fade.linear(moment) >= 1.0);
        if !self.full.settled() || self.turned.is_some() {
            window.request_animation_frame();
        }
        if self.full.value() <= 0.0 {
            self.items.clear();
        }
        let (list, empty) = turn(&self.full);
        let turned = self.turned.map_or(1.0, |fade| fade.progress(moment));

        let store = self.store.clone();
        let now = store.read(cx).now(cx);
        let first = self.items.first().map(|item| item.key.clone());
        let clear = self.store.clone();
        div()
            .relative()
            .size_full()
            .child(
                div().size_full().opacity(list).child(
                    Scroll::new("messages")
                        .size_full()
                        .child(
                            List::new(
                                "notices",
                                self.items.iter().cloned(),
                                |item| item.key.clone(),
                                move |item, _, _| {
                                    let first = first.as_ref() == Some(&item.key);
                                    let when = when(item.arrival, &now, look.lang);
                                    let (item, store) = (item.clone(), store.clone());
                                    // 只排看得见的行 多一行给键盘走
                                    canvas(
                                        move |bounds, window, cx| {
                                            let view = window.content_mask().bounds;
                                            let near = bounds.dilate(px(ROW)).intersects(&view);
                                            near.then(|| {
                                                let row = draw(
                                                    &item, first, when, &store, look, window, cx,
                                                );
                                                let mut row = row.into_any_element();
                                                let room =
                                                    bounds.size.map(AvailableSpace::Definite);
                                                row.prepaint_as_root(
                                                    bounds.origin,
                                                    room,
                                                    window,
                                                    cx,
                                                );
                                                row
                                            })
                                        },
                                        |_, row, window, cx| {
                                            if let Some(mut row) = row {
                                                row.paint(window, cx);
                                            }
                                        },
                                    )
                                    .size_full()
                                },
                            )
                            .height(|_| ROW),
                        )
                        .child(
                            div()
                                .flex()
                                .justify_center()
                                .mt(px(3.0))
                                .mb(px(-5.0))
                                .child(
                                    TextButton::new("clear", s::messages_clear(look.lang))
                                        .on_click(move |_, _, cx| {
                                            clear.update(cx, |s, cx| {
                                                s.act(cx, |model, _, out| model.notices.clear(out));
                                            });
                                        }),
                                ),
                        ),
                ),
            )
            .when(self.full.target() == 0.0, |el| {
                el.child(div().absolute().inset_0().occlude())
            })
            .when(empty > 0.0, |el| el.child(self.empty(look, empty * turned)))
    }
}
