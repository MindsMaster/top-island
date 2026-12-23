use gpui::prelude::*;
use gpui::{
    canvas, div, px, AnyElement, App, Context, DismissEvent, Div, Entity, FocusHandle, FontWeight,
    MouseDownEvent, SharedString, Window,
};
use island_state::alarm::{Alarm, Alarms};
use island_state::message::Sound;
use island_state::tasks::Source;
use island_state::{Command, Lang};

use super::editor::Editor;
use super::timer::Timer;
use crate::look::{icon, Look};
use crate::motion::{Spring, SWAP};
use crate::pages::BODY;
use crate::strings as s;
use crate::widgets::{row, List, LongText, Scroll, Swap, Switch, TextButton};
use crate::Store;

const ROW: f32 = 36.0;

pub struct Panel {
    store: Entity<Store>,
    timer: Entity<Timer>,
    /// 离场时还要画 关掉后也留着
    editor: Entity<Editor>,
    editing: bool,
    choosing: bool,
    tall: Spring,
    /// 换过内容 双击的第二下不算
    fresh: bool,
    focus: FocusHandle,
}

impl Panel {
    pub fn new(store: Entity<Store>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        cx.observe(&store, |_, _, cx| cx.notify()).detach();
        let mut this = Self {
            timer: cx.new(|cx| Timer::new(store.clone(), window, cx)),
            editor: cx.new(|cx| Editor::new(store.clone(), None, cx)),
            store,
            editing: false,
            choosing: false,
            tall: Spring::at(0.0, cx.background_executor().now()),
            fresh: false,
            focus: cx.focus_handle(),
        };
        let now = cx.background_executor().now();
        this.tall.place(this.height(cx), now);
        this
    }

    fn height(&self, cx: &App) -> f32 {
        let alarms = &self.store.read(cx).model.alarms;
        let rows = if self.choosing {
            alarms.sounds().len() + 1
        } else {
            alarms.list.len()
        };
        (rows as f32 * ROW).min(BODY.1 - ROW)
    }

    fn act(&self, cx: &mut App, then: impl FnOnce(&mut Alarms, &mut Vec<Command>)) {
        self.store.update(cx, |store, cx| {
            store.act(cx, |model, _, out| then(&mut model.alarms, out));
        });
    }

    fn edit(&mut self, alarm: Option<&Alarm>, window: &mut Window, cx: &mut Context<Self>) {
        self.editor = cx.new(|cx| Editor::new(self.store.clone(), alarm, cx));
        cx.subscribe_in(
            &self.editor,
            window,
            |this, _, _: &DismissEvent, window, cx| {
                this.show(false, false, window, cx);
            },
        )
        .detach();
        self.show(true, false, window, cx);
    }

    fn show(&mut self, editing: bool, choosing: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.editing = editing;
        self.choosing = choosing;
        self.fresh = true;
        window.focus(&self.focus, cx);
        cx.notify();
    }

    fn render_alarms(&self, cx: &mut Context<Self>) -> Scroll {
        let list = self.store.read(cx).model.alarms.list.clone();
        let me = cx.entity();
        Scroll::new("alarms").child(List::new(
            "rows",
            list,
            |alarm| SharedString::from(alarm.id.clone()),
            move |alarm, _, cx| alarm_row(alarm, &me, cx),
        ))
    }

    fn render_sounds(&self, cx: &mut Context<Self>) -> Scroll {
        let alarms = &self.store.read(cx).model.alarms;
        let lang = Look::get(cx).lang;
        let ink = Look::get(cx).palette().ink_1;
        let rows: Vec<_> = alarms
            .sounds()
            .into_iter()
            .cloned()
            .enumerate()
            .map(|(i, sound): (usize, Sound)| {
                let on = alarms.sound.as_ref() == Some(&sound);
                row(("sound", i), cx)
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(LongText::new("name", sound.name.clone())),
                    )
                    .when(on, |el| el.child(icon("check", 16.0, ink)))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.act(cx, |alarms, out| {
                            alarms.set_sound(sound.clone(), out);
                            alarms.preview(out);
                        });
                    }))
            })
            .collect();
        Scroll::new("sounds").children(rows).child(
            row("custom", cx)
                .child(div().relative().child(s::alarm_sound_custom(lang)))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.act(cx, |_, out| out.push(Command::PickSound));
                })),
        )
    }

    fn render_home(&self, cx: &mut Context<Self>) -> Div {
        let look = Look::get(cx);
        let c = look.palette();
        let me = cx.entity();
        let list = Swap::new(
            "side",
            self.choosing,
            self.choosing.into(),
            move |choosing, _, cx| {
                me.update(cx, |this, cx| {
                    let list = if *choosing {
                        this.render_sounds(cx)
                    } else {
                        this.render_alarms(cx)
                    };
                    list.size_full()
                })
            },
        );
        let choosing = self.choosing;
        let foot = div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(8.0))
            .h(px(ROW))
            .child(
                row("add", cx)
                    .text_color(c.ink_2)
                    .child(icon("plus", 16.0, c.ink_2))
                    .child(div().relative().child(s::alarm_add(look.lang)))
                    .on_click(cx.listener(|this, _, window, cx| this.edit(None, window, cx))),
            )
            .child(
                TextButton::new("sound", s::alarm_sound(look.lang))
                    .open(choosing)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.show(false, !choosing, window, cx);
                    })),
            );
        div()
            .flex()
            .gap(px(24.0))
            .size_full()
            .child(
                div()
                    .flex_none()
                    .w(px(204.0))
                    .h_full()
                    .pl(px(12.0))
                    .child(self.timer.clone()),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .child(div().flex_none().h(px(self.tall.value())).child(list))
                    .child(foot),
            )
    }
}

fn alarm_row(alarm: &Alarm, panel: &Entity<Panel>, cx: &App) -> impl IntoElement {
    let look = Look::get(cx);
    let c = look.palette();
    let (open, flip) = (panel.clone(), panel.clone());
    let (item, id) = (alarm.clone(), alarm.id.clone());
    row(SharedString::from(format!("alarm-{id}")), cx)
        .child(
            div()
                .relative()
                .flex_none()
                .text_size(px(20.0))
                .line_height(px(28.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(if alarm.enabled { c.ink_1 } else { c.ink_3 })
                .child(alarm.time.clone()),
        )
        .when(alarm.source == Some(Source::Ai), |el| {
            el.child(icon("agent", 14.0, c.ink_3))
        })
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_size(px(12.0))
                .line_height(px(18.0))
                .font_weight(FontWeight::MEDIUM)
                .text_color(c.ink_2)
                .child(LongText::new("about", about(alarm, look.lang))),
        )
        .child(
            Switch::new(
                SharedString::from(format!("switch-{id}")),
                alarm.time.clone(),
                alarm.enabled,
            )
            .on_change(move |_, _, cx| {
                flip.update(cx, |this, cx| {
                    this.act(cx, |alarms, out| alarms.toggle(&id, out));
                });
            }),
        )
        .on_click(move |_, window, cx| {
            open.update(cx, |this, cx| this.edit(Some(&item), window, cx));
        })
}

fn about(alarm: &Alarm, lang: Lang) -> String {
    let days = repeat(alarm.days(), lang);
    let label = match alarm.label() {
        "" if alarm.source == Some(Source::Ai) => s::agents_added(lang),
        label => label,
    };
    if label.is_empty() {
        days
    } else {
        format!("{label} · {days}")
    }
}

fn repeat(days: &[u8], lang: Lang) -> String {
    let mut days = days.to_vec();
    days.sort_unstable();
    days.dedup();
    match days[..] {
        [] | [0, 1, 2, 3, 4, 5, 6] => s::alarm_everyday(lang).into(),
        [1, 2, 3, 4, 5] => s::alarm_workdays(lang).into(),
        [0, 6] => s::alarm_weekend(lang).into(),
        _ => {
            let names = s::weekdays(lang);
            let names = days.iter().filter_map(|day| names.get(usize::from(*day)));
            names.copied().collect::<Vec<_>>().join(" ")
        }
    }
}

impl Render for Panel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let height = self.height(cx);
        let now = cx.background_executor().now();
        self.tall.aim(height, SWAP, now);
        if !self.tall.settled() {
            window.request_animation_frame();
        }
        let (me, guard) = (cx.entity(), cx.entity());
        div()
            .size_full()
            .track_focus(&self.focus)
            // 换场时有遮挡 靠元素自身收不到
            .child(canvas(
                |_, _, _| {},
                move |_, (), window, _| {
                    window.on_mouse_event(move |event: &MouseDownEvent, phase, _, cx| {
                        if !phase.capture() {
                            return;
                        }
                        if event.click_count == 1 {
                            guard.update(cx, |this, _| this.fresh = false);
                        } else if guard.read(cx).fresh {
                            cx.stop_propagation();
                        }
                    });
                },
            ))
            .child(Swap::new(
                "body",
                self.editing,
                self.editing.into(),
                move |editing, _, cx| -> AnyElement {
                    me.update(cx, |this, cx| {
                        if *editing {
                            this.editor.clone().into_any_element()
                        } else {
                            this.render_home(cx).into_any_element()
                        }
                    })
                },
            ))
    }
}
