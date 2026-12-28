use super::dock::badge;
use super::*;

impl Island {
    pub(super) fn render_clock(&self, cx: &App) -> Div {
        let time = time_text(&self.store.read(cx).now(cx).wall);
        cap().justify_center().min_w(px(REST)).child(shared(
            "time",
            Pose::text(14.0),
            move |pose| {
                div()
                    .debug_selector(|| "time".into())
                    .text_size(px(pose.height))
                    .child(time.clone())
            },
        ))
    }

    pub(super) fn render_status(
        &self,
        came: Instant,
        look: Look,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let c = look.palette();
        let lang = look.lang;
        let store = self.store.read(cx);
        let (now, model) = (store.now(cx).wall, &store.model);
        let ready = model.update_ready();
        if let Some(width) = self.asking {
            return cap()
                .min_w(px(width))
                .pr(px(4.0))
                .child(div().flex_1().pr(px(8.0)).child(s::quit_ask(lang)))
                .child(
                    Button::new("confirm", s::quit(lang))
                        .solid()
                        .px(px(12.0))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.store.update(cx, |_, cx| cx.emit(Command::Quit));
                        })),
                )
                .child(
                    Button::new("cancel", s::alarm_cancel(lang))
                        .px(px(12.0))
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.asking = None;
                            this.sync(window, cx);
                        })),
                );
        }
        let time = time_text(&now);
        let sky = model.weather.temp.map(|temp| {
            let night = model.weather.is_night(now.hour());
            let art = island_state::weather::art(model.weather.kind, night);
            div()
                .flex()
                .items_center()
                .gap(px(4.0))
                .font_weight(FontWeight::MEDIUM)
                .text_color(c.ink_2)
                .child(assets::sky(art, 26.0))
                .child(format!("{temp}°"))
        });
        let gear = IconButton::new("settings", "gear", s::open_settings(lang))
            .size(32.0, 18.0)
            .ink(c.ink_2);
        let power = IconButton::new("quit", "power", s::quit(lang))
            .size(32.0, 18.0)
            .ink(c.ink_2);
        // 刚出现时不接点击 仍算点胶囊
        let (gear, power) = if pages::settled(came, window, cx) {
            (
                gear.on_click(cx.listener(|this, _, window, cx| this.settings(window, cx))),
                power.on_click(cx.listener(|this, _, window, cx| {
                    this.asking = Some(this.width.target());
                    this.sync(window, cx);
                })),
            )
        } else {
            (gear, power)
        };
        cap()
            .gap(px(12.0))
            .pr(px(4.0))
            .min_w(px(QUICK))
            .children(sky)
            .child(shared("time", Pose::text(14.0), move |pose| {
                div()
                    .debug_selector(|| "time".into())
                    .text_size(px(pose.height))
                    .child(time.clone())
            }))
            .child(
                div()
                    .debug_selector(|| "date".into())
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(c.ink_2)
                    .child(date_text(&now, lang)),
            )
            .child(
                div()
                    .flex()
                    .flex_none()
                    .justify_end()
                    .ml_auto()
                    .w(px(ENDS))
                    .child(
                        div()
                            .relative()
                            .child(gear)
                            .children(ready.then(|| badge(c.danger, c.surface))),
                    )
                    .child(power),
            )
    }

    pub(super) fn render_alert(
        &self,
        came: Instant,
        look: Look,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let lang = look.lang;
        let Some(alert) = &self.alert else {
            return cap();
        };
        let live = self.alerted && pages::settled(came, window, cx);
        let act = |id: &'static str, label: &'static str| Button::new(id, label).px(px(12.0));
        let run =
            |then: fn(&mut island_state::Model, &Alert, &island_state::Now, &mut Vec<Command>)| {
                let alert = alert.clone();
                cx.listener(move |this: &mut Self, _: &ClickEvent, _, cx| {
                    this.store.update(cx, |store, cx| {
                        store.act(cx, |model, now, out| {
                            then(model, &alert, now, out);
                            model.dismiss();
                        });
                    });
                })
            };
        let (name, text, second, first) = match alert {
            Alert::Ringing => {
                let text = self.ringing.clone();
                let snooze = act("snooze", s::alarm_snooze(lang)).when(live, |el| {
                    el.on_click(run(|model, _, now, out| model.alarms.snooze(now.mono, out)))
                });
                let stop = act("stop", s::alarm_stop(lang)).when(live, |el| {
                    el.on_click(run(|model, _, _, out| model.alarms.stop(out)))
                });
                ("bell", text, Some(snooze), Some(stop))
            }
            Alert::Update(version) => {
                let later = act("later", s::update_later(lang)).when(live, |el| {
                    el.on_click(run(|model, _, _, _| model.put_off_update()))
                });
                let restart = act("restart", s::update_restart(lang)).when(live, |el| {
                    el.on_click(run(|model, _, _, out| {
                        model.put_off_update();
                        out.push(Command::InstallUpdate);
                    }))
                });
                let text = s::update_ready(lang, version).to_string();
                ("refresh", text, Some(later), Some(restart))
            }
            Alert::Offer(offer) => {
                use island_state::clipboard::Offer;
                let (name, label) = match offer {
                    Offer::Web(_) => ("link", s::clipboard_open_web(lang)),
                    Offer::Mail(_) => ("mail", s::clipboard_compose(lang)),
                };
                let open = act("open", label).when(live, |el| {
                    el.on_click(run(|_, alert, _, out| {
                        if let Alert::Offer(offer) = alert {
                            out.push(offer.open());
                        }
                    }))
                });
                (name, offer.text().to_string(), None, Some(open))
            }
            Alert::OpenFailed(target) => {
                use island_state::model::Target;
                let text = match target {
                    Target::App => s::notify_open_failed(lang),
                    Target::Link => s::open_failed_link(lang),
                    Target::File => s::open_failed_file(lang),
                    Target::Folder => s::open_failed_folder(lang),
                };
                ("warn", text.to_string(), None, None)
            }
        };
        let tail = if first.is_some() { 4.0 } else { 16.0 };
        cap()
            .pr(px(tail))
            .child(if *alert == Alert::Ringing {
                Swing.into_any_element()
            } else {
                icon(name, 16.0, look.palette().ink_1).into_any_element()
            })
            .child(cap_text().child(LongText::new("alert", text).play(self.hovered)))
            .children(second)
            .children(first.map(Button::solid))
    }

    pub(super) fn companions(&self, body: Div, owner: Option<Owner>, cx: &App) -> AnyElement {
        let store = self.store.read(cx);
        let tones = store.model.companions(owner, store.ms(cx));
        let count = tones.len();
        let dots = div()
            .flex()
            .items_center()
            .gap(px(8.0))
            .h(px(CAP))
            .pr(px(14.0))
            .children(tones.into_iter().enumerate().map(|(i, tone)| Dot {
                id: i,
                color: store.skin(tone).vivid,
            }));
        // 居中的两种 圆点不占宽度
        let over = matches!(owner, None | Some(Owner::Alarm));
        body.relative()
            .when(count > 0, |el| {
                el.child(dots.when(over, |el| el.absolute().top_0().right_0()))
            })
            .into_any_element()
    }
}

#[derive(IntoElement)]
struct Dot {
    id: usize,
    color: Hsla,
}

impl RenderOnce for Dot {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let now = cx.background_executor().now();
        let fade = window.use_keyed_state(("companion", self.id), cx, |_, _| {
            (!reduced()).then(|| Fade::new(now, 160, 200))
        });
        let t = fade.read(cx).map_or(1.0, |fade| fade.progress(now));
        if t < 1.0 {
            window.request_animation_frame();
        }
        let side = 6.0 * (0.4 + 0.6 * t);
        div()
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .size(px(6.0))
            .child(
                div()
                    .debug_selector(|| format!("companion-{}", self.id))
                    .size(px(side))
                    .rounded(px(side / 2.0))
                    .bg(self.color)
                    .opacity(t),
            )
    }
}

#[derive(IntoElement)]
struct Swing;

impl RenderOnce for Swing {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let now = cx.background_executor().now();
        let fade = window.use_keyed_state("swing", cx, |_, _| Fade::new(now, 0, 1800));
        let t = if reduced() {
            1.0
        } else {
            fade.read(cx).linear(now)
        };
        if t < 1.0 {
            window.request_animation_frame();
        }
        let turn = swing(t * 2.0 % 1.0) / 360.0;
        let c = Look::get(cx).palette();
        icon("bell", 16.0, c.ink_1)
            .with_transformation(gpui::Transformation::rotate(gpui::turns(turn)))
    }
}

fn swing(t: f32) -> f32 {
    const STOPS: [(f32, f32); 6] = [
        (0.0, 0.0),
        (0.12, 16.0),
        (0.24, -16.0),
        (0.36, 16.0),
        (0.48, -16.0),
        (0.6, 0.0),
    ];
    let pair = STOPS.windows(2).find(|pair| t < pair[1].0);
    pair.map_or(0.0, |pair| {
        let ((from, a), (to, b)) = (pair[0], pair[1]);
        let k = (t - from) / (to - from);
        a + (b - a) * k * k * (3.0 - 2.0 * k)
    })
}
