use std::time::{Duration, Instant};

use gpui::prelude::*;
use gpui::{div, px, App, Context, Entity, Window};

use super::mark_later;
use super::row::Item;
use crate::look::Look;
use crate::motion::{Feel, Spring, FULL};
use crate::pages::BODY;
use crate::widgets::{field, InputEvent, List, Scroll, Swap, Tabs, TextInput};
use crate::{strings as s, Store};

const HEAD: f32 = 36.0;
const REST: f32 = BODY.1 - HEAD;
const EASE: Feel = Feel {
    duration: 0.16,
    bounce: 0.0,
};
/// 新的一条落定前一直跟着滚
const SHOW: Duration = Duration::from_millis(400);

pub struct Panel {
    store: Entity<Store>,
    input: Entity<TextInput>,
    done: bool,
    ticked: Vec<(String, bool)>,
    fresh: Option<(String, Instant)>,
    field: Spring,
    empty: Spring,
}

impl Panel {
    pub fn new(store: Entity<Store>, _: &mut Window, cx: &mut Context<Self>) -> Self {
        cx.observe(&store, |_, _, cx| cx.notify()).detach();
        let now = cx.background_executor().now();
        let draft = store.read(cx).model.tasks.draft.clone();
        let input = cx.new(|cx| {
            let mut input = TextInput::new(cx).hint(s::tasks_new_placeholder);
            input.set_text(draft, cx);
            input
        });
        cx.subscribe(&input, Self::typed).detach();
        Self {
            store,
            input,
            done: false,
            ticked: Vec::new(),
            fresh: None,
            field: Spring::at(FULL, now),
            empty: Spring::at(0.0, now),
        }
    }

    fn typed(&mut self, input: Entity<TextInput>, event: &InputEvent, cx: &mut Context<Self>) {
        match event {
            InputEvent::Change => {
                let text = input.read(cx).text().to_string();
                self.store.update(cx, |s, _| s.model.tasks.draft = text);
            }
            InputEvent::Submit => self.add(cx),
            InputEvent::Cancel | InputEvent::Blur => {}
        }
    }

    fn add(&mut self, cx: &mut Context<Self>) {
        let added = self.store.update(cx, |s, cx| {
            s.act(cx, |model, now, out| {
                let text = std::mem::take(&mut model.tasks.draft);
                let count = model.tasks.list.len();
                model.tasks.add(&text, None, false, &now.wall, out);
                model.tasks.list.get(count).map(|t| t.id.clone())
            })
        });
        self.input.update(cx, |input, cx| input.set_text("", cx));
        let now = cx.background_executor().now();
        self.fresh = added.map(|id| (id, now));
    }

    pub fn tick(&mut self, id: &str, done: bool, cx: &mut Context<Self>) {
        if self.ticked.iter().any(|(x, _)| x == id) {
            return;
        }
        self.ticked.push((id.into(), done));
        cx.notify();
        let (me, gone) = (cx.weak_entity(), id.to_string());
        let clear = move |cx: &mut App| {
            let _ = me.update(cx, |this, _| this.ticked.retain(|(x, _)| *x != gone));
        };
        mark_later(&self.store, id, done, clear, cx);
    }

    pub fn remove(&mut self, id: &str, cx: &mut Context<Self>) {
        self.store.update(cx, |s, cx| {
            s.act(cx, |model, _, out| model.tasks.remove(id, out));
        });
    }

    fn pick(&mut self, done: bool, cx: &mut Context<Self>) {
        self.done = done;
        let now = cx.background_executor().now();
        self.field.aim(if done { 0.0 } else { FULL }, EASE, now);
        let none = self.store.read(cx).model.tasks.done().is_empty();
        self.empty.place(if none { FULL } else { 0.0 }, now);
        cx.notify();
    }

    fn items(&self, done: bool, cx: &Context<Self>) -> Vec<Item> {
        let store = self.store.read(cx);
        let (today, lang) = (store.now(cx).wall.date(), store.lang());
        let now = cx.background_executor().now();
        let fresh = self.fresh.as_ref();
        let fresh = fresh.filter(|(_, at)| now.saturating_duration_since(*at) < SHOW);
        let tasks = &store.model.tasks;
        let list = if done { tasks.done() } else { tasks.open() };
        list.into_iter()
            .map(|task| {
                let ticked = self.ticked.iter().find(|(id, _)| *id == task.id);
                let on = ticked.map_or(task.done, |(_, on)| *on);
                let fresh = fresh.is_some_and(|(id, _)| *id == task.id);
                Item::new(task, on, fresh, today, lang)
            })
            .collect()
    }
}

impl Render for Panel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let look = Look::get(cx);
        let c = look.palette();
        let now = cx.background_executor().now();
        let none = self.store.read(cx).model.tasks.done().is_empty();
        self.empty.aim(if none { FULL } else { 0.0 }, EASE, now);
        self.field.advance(now);
        self.empty.advance(now);
        if !self.field.settled() || !self.empty.settled() {
            window.request_animation_frame();
        }
        let (typing, empty) = (self.field.value() / FULL, self.empty.value() / FULL);
        let (me, done) = (cx.entity(), self.done);
        let head = div()
            .flex()
            .items_center()
            .h(px(HEAD))
            .child(div().flex_1().min_w_0().when(typing > 0.0, |el| {
                el.opacity(typing)
                    .relative()
                    .debug_selector(|| "tasks-new".into())
                    .child(field("plus", 18.0, &self.input, cx))
                    .when(done, |el| el.child(div().absolute().inset_0().occlude()))
            }))
            .child(
                div().flex_none().mr(px(4.0)).child(
                    Tabs::new(
                        "tasks-view",
                        [s::tasks_todo(look.lang), s::tasks_finished(look.lang)],
                        usize::from(done),
                    )
                    .on_change(cx.listener(|this, at, _, cx| this.pick(*at == 1, cx))),
                ),
            );
        let lists = [self.items(false, cx), self.items(true, cx)];
        let body = Swap::new("tasks-swap", done, i32::from(done), move |done, _, _| {
            let me = me.clone();
            let name = if *done { "tasks-done" } else { "tasks-todo" };
            let items = lists[usize::from(*done)].iter().cloned();
            let list = List::new(
                (name.into(), "rows"),
                items,
                |item| item.id.clone(),
                move |item, _, cx| item.draw(&me, cx),
            );
            div()
                .size_full()
                .child(
                    // 行数变少时离场的那条不被裁
                    Scroll::new(name)
                        .h_full()
                        .child(div().min_h(px(REST)).child(list.columns(2))),
                )
                .when(*done && empty > 0.0, |el| {
                    el.child(
                        div()
                            .absolute()
                            .inset_0()
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_color(c.ink_2)
                            .opacity(empty)
                            .child(s::tasks_none_finished(look.lang)),
                    )
                })
        });
        div()
            .flex()
            .flex_col()
            .size_full()
            .child(head)
            .child(div().h(px(REST)).child(body))
    }
}
