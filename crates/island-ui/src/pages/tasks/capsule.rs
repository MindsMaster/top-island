use std::time::Instant;

use gpui::prelude::*;
use gpui::{div, px, Context, Div, ElementId, Entity, FontWeight, Window};
use island_state::tasks::Task;

use super::mark_later;
use crate::look::Look;
use crate::motion::{Spring, FULL, HOVER};
use crate::pages::{cap, settled};
use crate::widgets::{LongText, Tick};
use crate::{strings as s, Store};

const ROLL: f32 = 10.0;

pub struct Capsule {
    store: Entity<Store>,
    /// 提醒撤下后留着 离场时还要画
    task: Option<Task>,
    came: Instant,
    /// 上一条和它的勾
    last: Option<(Task, bool)>,
    turn: Spring,
    ticked: bool,
    hovered: bool,
}

impl Capsule {
    pub fn new(store: Entity<Store>, _: &mut Window, cx: &mut Context<Self>) -> Self {
        cx.observe(&store, |this, _, cx| this.refresh(cx)).detach();
        let now = cx.background_executor().now();
        Self {
            task: store.read(cx).model.tasks.reminder().cloned(),
            store,
            came: now,
            last: None,
            turn: Spring::at(FULL, now),
            ticked: false,
            hovered: false,
        }
    }

    fn refresh(&mut self, cx: &mut Context<Self>) {
        let Some(next) = self.store.read(cx).model.tasks.reminder().cloned() else {
            return;
        };
        let last = self.task.replace(next.clone());
        if let Some(last) = last.filter(|last| last.id != next.id) {
            let now = cx.background_executor().now();
            self.came = now;
            self.last = Some((last, self.ticked));
            self.turn.place(0.0, now);
            self.turn.aim(FULL, HOVER, now);
            self.ticked = false;
        }
        cx.notify();
    }

    fn tick(&mut self, id: &str, cx: &mut Context<Self>) {
        if !self.ticked {
            self.ticked = true;
            mark_later(&self.store, id, true, |_| {}, cx);
            cx.notify();
        }
    }

    fn line(&self, task: &Task, on: bool, live: bool, cx: &Context<Self>) -> Div {
        let Look { lang, .. } = Look::get(cx);
        let c = Look::get(cx).palette();
        let name = |part: &'static str| ElementId::from((part.into(), task.id.clone()));
        let time = if task.all_day {
            s::calendar_all_day(lang)
        } else {
            task.clock()
        };
        let id = task.id.clone();
        cap()
            .pl(px(11.0))
            .child(
                Tick::new(name("remind"), s::task_complete(lang), on).when(live, |el| {
                    el.on_change(cx.listener(move |this, _, _, cx| this.tick(&id, cx)))
                }),
            )
            .child(div().max_w(px(196.0)).child(
                LongText::new(name("remind-text"), task.text.clone()).play(live && self.hovered),
            ))
            .child(
                div()
                    .text_size(px(13.0))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(c.ink_2)
                    .child(time.to_string()),
            )
    }
}

impl Render for Capsule {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.turn.advance(cx.background_executor().now());
        if self.turn.settled() {
            self.last = None;
        } else {
            window.request_animation_frame();
        }
        let t = self.turn.value() / FULL;
        let live = settled(self.came, window, cx);
        let last = self.last.as_ref().map(|(task, on)| {
            div().absolute().inset_0().flex().child(
                self.line(task, *on, false, cx)
                    .relative()
                    .flex_none()
                    .top(px(-ROLL * t))
                    .opacity((1.0 - t * 1.6).max(0.0)),
            )
        });
        let task = self.task.as_ref().map(|task| {
            self.line(task, self.ticked, live, cx)
                .relative()
                .top(px(ROLL * (1.0 - t)))
                .opacity(t)
        });
        div()
            .id("reminder")
            .relative()
            .on_hover(cx.listener(|this, inside, _, cx| {
                this.hovered = *inside;
                cx.notify();
            }))
            .children(last)
            .children(task)
    }
}
