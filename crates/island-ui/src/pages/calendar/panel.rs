use gpui::prelude::*;
use gpui::{
    canvas, div, px, App, Context, Div, Entity, FocusHandle, Focusable, FontWeight, KeyDownEvent,
    SharedString, Window,
};
use island_state::tasks::Month;
use jiff::civil::Date;
use jiff::ToSpan;

use super::grid::{self, sub, View, WIDTH};
use super::row;
use crate::look::{icon, Lang, Look};
use crate::pages::tasks::mark_later;
use crate::widgets::{field, InputEvent, List, Scroll, Swap, Tabs, Tap, TextInput, TimeInput};
use crate::{strings as s, Store};

const NINE: (u32, u32) = (9, 0);

pub struct Panel {
    pub(super) store: Entity<Store>,
    pub(super) today: Date,
    pub(super) spot: FocusHandle,
    month: Month,
    /// 翻走的那页停在哪天
    left: Date,
    /// 换了天 列表回到顶上
    fresh: bool,
    ticked: Vec<(SharedString, bool)>,
    input: Entity<TextInput>,
    time: (u32, u32),
    all_day: bool,
}

impl Panel {
    pub fn new(store: Entity<Store>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        cx.observe(&store, |this, _, cx| this.refresh(cx)).detach();
        let input = cx.new(|cx| TextInput::new(cx).hint(s::calendar_new_placeholder));
        cx.subscribe_in(&input, window, |this, _, event, window, cx| match event {
            InputEvent::Submit => this.submit(window, cx),
            InputEvent::Change => cx.notify(),
            _ => {}
        })
        .detach();
        let today = store.read(cx).now(cx).wall.date();
        Self {
            store,
            today,
            spot: cx.focus_handle(),
            month: Month::new(today),
            left: today,
            fresh: false,
            ticked: Vec::new(),
            input,
            time: NINE,
            all_day: false,
        }
    }

    pub(super) fn view(&self, cx: &gpui::App) -> View {
        View::new(&self.month, self.store.read(cx).model.tasks.week)
    }

    pub(super) fn selected(&self, view: View, cx: &gpui::App) -> Date {
        if view == self.view(cx) {
            self.month.selected
        } else {
            self.left
        }
    }

    pub(super) fn pick(&mut self, date: Date, cx: &mut Context<Self>) {
        self.turn(|month| month.pick(date), cx);
    }

    pub(super) fn tick(&mut self, id: SharedString, done: bool, cx: &mut Context<Self>) {
        if self.ticked.iter().any(|(x, _)| *x == id) {
            return;
        }
        self.ticked.push((id.clone(), done));
        cx.notify();
        let (me, gone) = (cx.weak_entity(), id.clone());
        let clear = move |cx: &mut App| {
            let _ = me.update(cx, |this, _| this.ticked.retain(|(x, _)| *x != gone));
        };
        mark_later(&self.store, &id, done, clear, cx);
    }

    pub(super) fn remove(&mut self, id: &str, cx: &mut Context<Self>) {
        self.store.update(cx, |store, cx| {
            store.act(cx, |model, _, out| model.tasks.remove(id, out));
        });
    }

    fn refresh(&mut self, cx: &mut Context<Self>) {
        let today = self.store.read(cx).now(cx).wall.date();
        let was = std::mem::replace(&mut self.today, today);
        // 正在写的日程不改日期
        let idle = self.input.read(cx).text().is_empty();
        if was != today && self.month.selected == was && idle {
            self.pick(today, cx);
        }
        cx.notify();
    }

    fn turn(&mut self, then: impl FnOnce(&mut Month), cx: &mut Context<Self>) {
        let (view, was) = (self.view(cx), self.month.selected);
        then(&mut self.month);
        if self.view(cx) != view {
            self.left = was;
        }
        self.fresh |= self.month.selected != was;
        cx.notify();
    }

    fn shift(&mut self, by: i32, cx: &mut Context<Self>) {
        let (today, week) = (self.today, self.view(cx).week);
        self.turn(|month| month.shift(by, week, today), cx);
    }

    fn key(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let (along, across) = if self.view(cx).week { (7, 1) } else { (1, 7) };
        let by = match event.keystroke.key.as_str() {
            "left" => -along,
            "right" => along,
            "up" => -across,
            "down" => across,
            _ => return,
        };
        self.pick(self.month.selected.saturating_add(by.days()), cx);
        cx.stop_propagation();
    }

    fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.input.read(cx).text().to_string();
        if text.trim().is_empty() {
            return;
        }
        let time = std::mem::replace(&mut self.time, NINE);
        let (hour, minute) = if self.all_day { (0, 0) } else { time };
        let due = self.month.selected.at(hour as i8, minute as i8, 0, 0);
        let all_day = std::mem::take(&mut self.all_day);
        self.store.update(cx, |store, cx| {
            store.act(cx, |model, now, out| {
                model.tasks.add(&text, Some(due), all_day, &now.wall, out);
            });
        });
        self.input.update(cx, |input, cx| input.set_text("", cx));
        window.focus(&self.input.focus_handle(cx), cx);
    }

    fn head(&self, view: View, look: Look, cx: &mut Context<Self>) -> Div {
        let (lang, c) = (look.lang, look.palette());
        let (month, year) = self.month.label(self.today, lang);
        let year = year.map(|year| match lang {
            Lang::Zh => year.to_string(),
            Lang::En => format!("’{:02}", year % 100),
        });
        let arrow = |id: &'static str, name: &'static str, label: &'static str, by: i32| {
            Tap::new(id)
                .fill(gpui::transparent_black(), c.surface_3, c.surface_3)
                .round(10.0)
                .sink(1.0)
                .label(label)
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .w(px(24.0))
                .h(px(32.0))
                .child(icon(name, 16.0, c.ink_1))
                .on_click(cx.listener(move |this, _, _, cx| this.shift(by, cx)))
        };
        div()
            .flex()
            .flex_none()
            .items_center()
            .h(px(32.0))
            .mb(px(8.0))
            .pl(px(12.0))
            .pr(px(2.0))
            .child(
                div()
                    .flex()
                    .flex_1()
                    .items_baseline()
                    .gap(px(4.0))
                    .text_size(px(20.0))
                    .line_height(px(28.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(month)
                    .children(year.map(|year| sub(c.ink_2).child(year))),
            )
            .child(
                div().flex_none().text_size(px(12.0)).child(
                    Tabs::new(
                        "calendar-view",
                        [s::calendar_week(lang), s::calendar_month(lang)],
                        usize::from(!view.week),
                    )
                    .gap(8.0)
                    .on_change(cx.listener(|this, at, _, cx| {
                        this.left = this.month.selected;
                        this.store.update(cx, |store, cx| {
                            store.act(cx, |model, _, out| model.tasks.set_week(*at == 0, out));
                        });
                    })),
                ),
            )
            .child(arrow("calendar-prev", "left", s::calendar_prev(lang), -1))
            .child(arrow("calendar-next", "right", s::calendar_next(lang), 1))
    }

    fn list(&mut self, cx: &mut Context<Self>) -> Scroll {
        let panel = cx.entity();
        let tasks = self.store.read(cx).model.tasks.on(self.month.selected);
        let items: Vec<_> = tasks
            .into_iter()
            .map(|task| {
                let ticked = self.ticked.iter().find(|(id, _)| *id == task.id);
                (task.clone(), ticked.map_or(task.done, |(_, on)| *on))
            })
            .collect();
        let top = canvas(
            |bounds, window, _| window.request_autoscroll(bounds),
            |_, _, _, _| {},
        );
        Scroll::new("calendar-list")
            .max_h(px(108.0))
            .when(std::mem::take(&mut self.fresh), |el| {
                el.child(top.absolute().top_0().left_0().size(px(1.0)))
            })
            .child(List::new(
                "calendar-rows",
                items,
                |(task, _)| SharedString::from(&task.id),
                move |(task, done), _, cx| row::draw(&panel, task, *done, cx),
            ))
    }

    fn add(&self, look: Look, cx: &mut Context<Self>) -> Div {
        let (lang, c) = (look.lang, look.palette());
        let (hour, minute) = self.time;
        let all_day = self.all_day;
        let typing = !self.input.read(cx).text().trim().is_empty();
        let time = || {
            TimeInput::new("calendar-time", hour, minute)
                .on_change(cx.listener(|this, time, _, cx| {
                    this.time = *time;
                    cx.notify();
                }))
                .on_enter(cx.listener(|this, (), window, cx| this.submit(window, cx)))
        };
        let toggle = || {
            Tap::new("calendar-all-day")
                .round(8.0)
                .label(s::calendar_all_day(lang))
                .flex()
                .flex_none()
                .items_center()
                .h(px(28.0))
                .px(px(6.0))
                .mx(px(-6.0))
                .text_size(px(12.0))
                .draw(move |touch| {
                    let ink = if all_day || touch.hovered {
                        c.ink_1
                    } else {
                        c.ink_2
                    };
                    div().text_color(ink).child(s::calendar_all_day(lang))
                })
                .on_click(cx.listener(|this, _, window, cx| {
                    this.all_day = !this.all_day;
                    window.focus(&this.input.focus_handle(cx), cx);
                    cx.notify();
                }))
        };
        field("plus", 18.0, &self.input, cx)
            .debug_selector(|| "calendar-add".into())
            .flex_none()
            .when(typing && !all_day, |el| {
                el.child(div().flex_none().text_color(c.ink_3).child(time()))
            })
            .when(typing, |el| el.child(toggle()))
    }
}

impl Render for Panel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let look = Look::get(cx);
        let view = self.view(cx);
        let panel = cx.entity();
        div()
            .flex()
            .gap(px(24.0))
            .size_full()
            .child(
                div()
                    .flex_none()
                    .w(px(WIDTH))
                    .h_full()
                    .on_key_down(cx.listener(Self::key))
                    .child(Swap::new(
                        "calendar-page",
                        view,
                        view.order(),
                        move |view, _, cx| grid::draw(&panel, *view, cx),
                    )),
            )
            .child(
                div()
                    .flex()
                    .flex_1()
                    .flex_col()
                    .min_w_0()
                    .h_full()
                    .child(self.head(view, look, cx))
                    .child(self.list(cx))
                    .child(self.add(look, cx)),
            )
    }
}
