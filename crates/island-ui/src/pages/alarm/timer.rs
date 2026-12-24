use gpui::prelude::*;
use gpui::{div, px, relative, App, Context, Div, Entity, FontWeight, Window};
use island_state::alarm::{Alarms, MAX_MINUTES};
use island_state::tone::TIMER;
use island_state::Mono;

use super::{reading, remain};
use crate::look::{Look, Skin};
use crate::motion::{Spring, FULL, SWAP};
use crate::strings as s;
use crate::widgets::{mix, IconButton, InputEvent, Ruler, Tap, TextInput};
use crate::Store;

pub struct Timer {
    store: Entity<Store>,
    input: Entity<TextInput>,
    typing: bool,
    going: Spring,
    left: f32,
}

impl Timer {
    pub fn new(store: Entity<Store>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        cx.observe(&store, |_, _, cx| cx.notify()).detach();
        let input = cx.new(|cx| TextInput::new(cx).digits(3).cancels());
        cx.subscribe_in(&input, window, |this, _, event, _, cx| {
            match event {
                InputEvent::Change => return,
                InputEvent::Submit => this.start(cx),
                InputEvent::Cancel => this.typing = false,
                InputEvent::Blur => this.commit(cx),
            }
            cx.notify();
        })
        .detach();
        // 收起时收不到失焦
        cx.on_release(|this, cx| this.commit(cx)).detach();
        let running = store.read(cx).model.alarms.countdown.is_some();
        let going = if running { FULL } else { 0.0 };
        Self {
            store,
            input,
            typing: false,
            going: Spring::at(going, cx.background_executor().now()),
            left: 1.0,
        }
    }

    fn act(&self, cx: &mut App, then: impl FnOnce(&mut Alarms, Mono)) {
        self.store.update(cx, |store, cx| {
            store.act(cx, |model, now, _| then(&mut model.alarms, now.mono));
        });
    }

    fn write(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let minutes = self.store.read(cx).model.alarms.minutes;
        self.typing = true;
        self.input.update(cx, |input, cx| {
            input.set_text(minutes.to_string(), cx);
            input.edit(window, cx);
        });
        cx.notify();
    }

    fn commit(&mut self, cx: &mut App) {
        if !std::mem::take(&mut self.typing) {
            return;
        }
        let minutes = self.input.read(cx).text().parse().unwrap_or(0);
        if minutes > 0 {
            self.act(cx, |alarms, _| alarms.set_minutes(minutes));
        }
    }

    fn start(&mut self, cx: &mut Context<Self>) {
        self.commit(cx);
        self.act(cx, Alarms::start);
    }

    fn render_time(&self, cx: &mut Context<Self>) -> Div {
        let store = self.store.read(cx);
        let alarms = &store.model.alarms;
        let look = Look::get(cx);
        let c = look.palette();
        let line = div()
            .flex()
            .h(px(48.0))
            .line_height(px(48.0))
            .font_weight(FontWeight::SEMIBOLD);
        if self.typing {
            let ink = if look.light {
                c.ink_1
            } else {
                store.skin(TIMER).tint
            };
            return line.child(
                div()
                    .flex()
                    .items_end()
                    .mx(px(-8.0))
                    .my(px(-4.0))
                    .px(px(8.0))
                    .py(px(4.0))
                    .rounded(px(10.0))
                    .bg(c.surface_2)
                    .child(
                        div()
                            .debug_selector(|| "minutes".into())
                            .flex()
                            .w(px(96.0))
                            .text_size(px(48.0))
                            .text_color(ink)
                            .child(self.input.clone()),
                    )
                    .child(
                        div()
                            .text_size(px(12.0))
                            .line_height(px(18.0))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(c.ink_2)
                            .child(s::alarm_minutes(look.lang)),
                    ),
            );
        }
        let long = alarms.digits(store.now(cx).mono).len() > 7;
        let time = remain(reading(store, cx), if long { 40.0 } else { 48.0 });
        if alarms.countdown.is_some() {
            return line.items_center().child(time);
        }
        line.child(
            Tap::new("pick")
                .fill(gpui::transparent_black(), c.surface_2, c.surface_3)
                .round(10.0)
                .label(s::alarm_typing(look.lang))
                .flex()
                .items_center()
                .mx(px(-8.0))
                .my(px(-4.0))
                .px(px(8.0))
                .py(px(4.0))
                .child(div().relative().child(time))
                .child(div().absolute().inset_0().cursor_text())
                .on_click(cx.listener(|this, _, window, cx| this.write(window, cx))),
        )
    }

    fn render_track(&self, going: f32, skin: Skin, cx: &mut Context<Self>) -> Div {
        let c = Look::get(cx).palette();
        let alarms = &self.store.read(cx).model.alarms;
        let running = alarms.countdown.is_some();
        let ruler = Ruler::new("ruler", alarms.minutes, MAX_MINUTES).tint(skin.vivid);
        let ruler = ruler.when(!running, |el| {
            el.on_change(cx.listener(|this, minutes: &u32, _, cx| {
                this.act(cx, |alarms, _| alarms.set_minutes(*minutes));
            }))
        });
        let line = div()
            .debug_selector(|| "line".into())
            .absolute()
            .top(px(18.0))
            .w_full()
            .h(px(4.0))
            .rounded(px(2.0))
            .bg(c.surface_3)
            .opacity(going)
            .child(
                div()
                    .debug_selector(|| "left".into())
                    .h_full()
                    .w(relative(self.left))
                    .rounded(px(2.0))
                    .bg(skin.vivid),
            );
        div()
            .relative()
            .h(px(40.0))
            .when(going < 1.0, |el| {
                el.child(div().opacity(1.0 - going).child(ruler))
            })
            .when(going > 0.0, |el| el.child(line))
    }

    fn render_buttons(&self, going: f32, skin: Skin, cx: &mut Context<Self>) -> Div {
        let lang = Look::get(cx).lang;
        let countdown = self.store.read(cx).model.alarms.countdown;
        let (name, label) = match countdown {
            None => ("play-on", s::alarm_start(lang)),
            Some(countdown) if countdown.paused() => ("play-on", s::alarm_resume(lang)),
            Some(_) => ("pause-on", s::alarm_pause(lang)),
        };
        let main = IconButton::new("start", name, label)
            .round(cx)
            .fill(skin.vivid, mix(skin.vivid, skin.on_vivid, 0.08))
            .ink(skin.on_vivid)
            .on_click(cx.listener(|this, _, _, cx| {
                if this.store.read(cx).model.alarms.countdown.is_some() {
                    this.act(cx, Alarms::pause);
                } else {
                    this.start(cx);
                }
            }));
        let cancel = IconButton::new("stop", "close", s::alarm_cancel(lang)).round(cx);
        let cancel = cancel.when(countdown.is_some(), |el| {
            el.on_click(cx.listener(|this, _, _, cx| this.act(cx, |alarms, _| alarms.cancel())))
        });
        div()
            .flex()
            .gap(px(8.0))
            .child(main)
            .when(going > 0.0, |el| {
                el.child(div().opacity(going).child(cancel))
            })
    }
}

impl Render for Timer {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let now = cx.background_executor().now();
        let store = self.store.read(cx);
        let alarms = &store.model.alarms;
        let skin = store.skin(TIMER);
        let running = alarms.countdown.is_some();
        if running {
            self.left = 1.0 - alarms.progress(store.now(cx).mono);
        }
        self.going.aim(if running { FULL } else { 0.0 }, SWAP, now);
        if !self.going.settled() {
            window.request_animation_frame();
        }
        let going = self.going.value() / FULL;
        div()
            .flex()
            .flex_col()
            .justify_center()
            .gap(px(12.0))
            .size_full()
            .child(self.render_time(cx))
            .child(self.render_track(going, skin, cx))
            .child(self.render_buttons(going, skin, cx))
    }
}
