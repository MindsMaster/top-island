use gpui::prelude::*;
use gpui::{canvas, div, px, App, ElementId, Entity, FontWeight, SharedString};
use island_state::tasks::{Source, Task};
use jiff::civil::Date;

use super::Panel;
use crate::look::{icon, Look};
use crate::widgets::{row, IconButton, LongText, Tap, Tick};
use crate::{strings as s, Lang};

#[derive(Clone)]
pub struct Item {
    pub id: String,
    text: SharedString,
    when: SharedString,
    agent: bool,
    done: bool,
    /// 勾已变 还没提交
    ticked: bool,
    /// 刚添加 须滚到看得见
    fresh: bool,
}

impl Item {
    pub fn new(task: &Task, ticked: bool, fresh: bool, today: Date, lang: Lang) -> Self {
        let agent = task.source == Source::Ai && !task.done;
        let when = if task.done {
            String::new()
        } else {
            task.when(today, lang)
        };
        Self {
            id: task.id.clone(),
            text: task.text.clone().into(),
            when: if when.is_empty() && agent {
                s::agents_added(lang).into()
            } else {
                when.into()
            },
            agent,
            done: task.done,
            ticked,
            fresh,
        }
    }

    pub fn draw(&self, panel: &Entity<Panel>, cx: &App) -> Tap {
        let Look { lang, .. } = Look::get(cx);
        let c = Look::get(cx).palette();
        let id = |part: &'static str| ElementId::from((part.into(), self.id.clone()));
        let on = self.done != self.ticked;
        let label = if on {
            s::task_restore(lang)
        } else {
            s::task_complete(lang)
        };
        let tick = {
            let (panel, id, done) = (panel.clone(), self.id.clone(), !self.done);
            move |cx: &mut App| panel.update(cx, |p, cx| p.tick(&id, done, cx))
        };
        let press = tick.clone();
        let when = (!self.when.is_empty()).then(|| {
            div()
                .flex()
                .items_center()
                .gap(px(4.0))
                .mt(px(-2.0))
                .text_size(px(12.0))
                .line_height(px(18.0))
                .font_weight(FontWeight::MEDIUM)
                .text_color(c.ink_2)
                .when(self.agent, |el| el.child(icon("agent", 14.0, c.ink_2)))
                .child(div().min_w_0().truncate().child(self.when.clone()))
        });
        let (name, text) = (id("text"), self.text.clone());
        let ink = if on { c.ink_3 } else { c.ink_1 };
        let (cross, owner, gone) = (id("remove"), panel.clone(), self.id.clone());
        row(id("task"), cx)
            .label(format!("{} {label}", self.text))
            .child(
                Tick::new(id("tick"), label, on)
                    .quiet()
                    .on_change(move |_, _, cx| press(cx)),
            )
            .draw(move |touch| {
                div()
                    .relative()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .text_color(ink)
                            .child(LongText::new(name, text).play(touch.hovered)),
                    )
                    .children(when)
            })
            .draw(move |touch| {
                div().flex_none().when(touch.hovered, |el| {
                    let button = IconButton::new(cross, "close", s::clipboard_delete(lang))
                        .size(32.0, 16.0)
                        .on_click(move |_, _, cx| owner.update(cx, |p, cx| p.remove(&gone, cx)));
                    el.mr(px(-8.0)).child(button)
                })
            })
            .when(self.fresh, |el| {
                let show = canvas(
                    |bounds, window, _| window.request_autoscroll(bounds),
                    |_, _, _, _| {},
                );
                el.child(show.absolute().inset_0())
            })
            .on_click(move |_, _, cx| tick(cx))
    }
}
