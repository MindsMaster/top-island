use gpui::prelude::*;
use gpui::{
    div, px, Context, DismissEvent, Entity, EventEmitter, Focusable, FontWeight, MouseButton,
    Window,
};
use island_state::alarm::{Alarm, Alarms};
use island_state::Command;
use jiff::civil::Time;
use jiff::ZonedDateTime;

use crate::look::Look;
use crate::strings as s;
use crate::widgets::{Button, Chip, IconButton, InputEvent, TextInput, TimeInput};
use crate::Store;

pub struct Editor {
    store: Entity<Store>,
    id: Option<String>,
    time: Time,
    days: Vec<u8>,
    name: Entity<TextInput>,
}

impl EventEmitter<DismissEvent> for Editor {}

impl Editor {
    pub fn new(store: Entity<Store>, alarm: Option<&Alarm>, cx: &mut Context<Self>) -> Self {
        let label = alarm.map_or("", Alarm::label).to_string();
        let name = cx.new(|cx| {
            let mut input = TextInput::new(cx).hint(s::alarm_label_placeholder);
            input.set_text(label, cx);
            input
        });
        cx.subscribe(&name, |this, _, event, cx| {
            if *event == InputEvent::Submit {
                this.save(cx);
            }
        })
        .detach();
        let time = alarm.and_then(|a| Time::strptime("%H:%M", &a.time).ok());
        Self {
            store,
            id: alarm.map(|a| a.id.clone()),
            time: time.unwrap_or(Time::constant(8, 0, 0, 0)),
            days: alarm.map_or(Vec::new(), |a| a.days().to_vec()),
            name,
        }
    }

    fn finish(
        &self,
        cx: &mut Context<Self>,
        then: impl FnOnce(&mut Alarms, &ZonedDateTime, &mut Vec<Command>),
    ) {
        self.store.update(cx, |store, cx| {
            store.act(cx, |model, now, out| {
                then(&mut model.alarms, &now.wall, out)
            });
        });
        cx.emit(DismissEvent);
    }

    fn save(&self, cx: &mut Context<Self>) {
        let label = self.name.read(cx).text().to_string();
        let (id, days) = (self.id.as_deref(), self.days.clone());
        self.finish(cx, |alarms, now, out| {
            alarms.put(id, self.time, &label, days, now, out);
        });
    }

    fn toggle(&mut self, day: u8, cx: &mut Context<Self>) {
        if self.days.contains(&day) {
            self.days.retain(|d| *d != day);
        } else {
            self.days.push(day);
        }
        cx.notify();
    }
}

impl Render for Editor {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let lang = Look::get(cx).lang;
        let (hour, minute) = (self.time.hour() as u32, self.time.minute() as u32);
        let time = TimeInput::new("time", hour, minute)
            .on_change(cx.listener(|this, (hour, minute): &(u32, u32), _, cx| {
                this.time = Time::constant(*hour as i8, *minute as i8, 0, 0);
                cx.notify();
            }))
            .on_enter(cx.listener(|this, (), _, cx| this.save(cx)));
        let days = s::weekdays(lang).into_iter().zip(0..).map(|(name, day)| {
            Chip::new(("day", day as usize), name, self.days.contains(&day))
                .on_change(cx.listener(move |this, _, _, cx| this.toggle(day, cx)))
        });
        let focus = self.name.focus_handle(cx);
        let name = div()
            .debug_selector(|| "name".into())
            .flex()
            .items_center()
            .h(px(36.0))
            .px(px(12.0))
            .cursor_text()
            .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                window.focus(&focus, cx);
                cx.stop_propagation();
            })
            .child(self.name.clone());
        let trash = self.id.clone().map(|id| {
            IconButton::new("delete", "trash", s::clipboard_delete(lang))
                .size(32.0, 16.0)
                .danger()
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.finish(cx, |alarms, _, out| alarms.remove(&id, out));
                }))
        });
        let foot = div()
            .flex()
            .items_center()
            .gap(px(8.0))
            .h(px(32.0))
            .children(trash)
            .child(div().flex_1())
            .child(
                Button::new("cancel", s::alarm_cancel(lang))
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(DismissEvent))),
            )
            .child(
                Button::new("save", s::alarm_save(lang))
                    .solid()
                    .on_click(cx.listener(|this, _, _, cx| this.save(cx))),
            );
        div()
            .flex()
            .items_center()
            .gap(px(24.0))
            .size_full()
            .child(
                div()
                    .flex_none()
                    .text_size(px(48.0))
                    .line_height(px(48.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(time),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .gap(px(12.0))
                    .child(div().flex().justify_between().children(days))
                    .child(name)
                    .child(foot),
            )
    }
}
