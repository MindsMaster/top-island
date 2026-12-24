use gpui::prelude::*;
use gpui::{div, px, App, ElementId, Entity, SharedString};
use island_state::tasks::{Source, Task};

use super::grid::sub;
use super::Panel;
use crate::look::{icon, Look};
use crate::strings as s;
use crate::widgets::{row, IconButton, LongText, Tap, Tick};

pub fn draw(panel: &Entity<Panel>, task: &Task, cx: &App) -> Tap {
    let done = task.done;
    let look = Look::get(cx);
    let (lang, c) = (look.lang, look.palette());
    let id = SharedString::from(&task.id);
    let key = ElementId::from(id.clone());
    let when: SharedString = if task.all_day {
        s::calendar_all_day(lang).into()
    } else {
        task.clock().to_string().into()
    };
    let label = if done {
        s::task_restore(lang)
    } else {
        s::task_complete(lang)
    };
    let tick = {
        let (panel, id, to) = (panel.clone(), id.clone(), !done);
        move |cx: &mut App| panel.update(cx, |panel, cx| panel.tick(&id, to, cx))
    };
    let (press, panel) = (tick.clone(), panel.clone());
    let by = task.source == Source::Ai && !done;
    row(key.clone(), cx)
        .label(&task.text)
        .on_click(move |event, _, cx| {
            if event.click_count() < 2 {
                press(cx);
            }
        })
        .child(Tick::new((key.clone(), "tick"), label, done).on_change(move |_, _, cx| tick(cx)))
        .child(
            div()
                .relative()
                .flex_1()
                .min_w_0()
                .child(
                    div()
                        .when(done, |el| el.text_color(c.ink_3))
                        .child(LongText::new((key.clone(), "text"), &task.text)),
                )
                .child(
                    sub(c.ink_2)
                        .flex()
                        .items_center()
                        .gap(px(4.0))
                        .mt(px(-2.0))
                        .when(by, |el| el.child(icon("agent", 14.0, c.ink_2)))
                        .child(when),
                ),
        )
        .draw(move |touch| {
            div().flex_none().when(touch.hovered, |el| {
                el.mr(px(-8.0)).child(
                    IconButton::new((key, "delete"), "close", s::clipboard_delete(lang))
                        .size(32.0, 16.0)
                        .on_click(move |_, _, cx| {
                            panel.update(cx, |panel, cx| panel.remove(&id, cx));
                        }),
                )
            })
        })
}
