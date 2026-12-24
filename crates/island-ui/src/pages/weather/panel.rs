use gpui::prelude::*;
use gpui::{div, px, App, Context, Div, Entity, FontWeight, Hsla, SharedString, Window};
use island_state::weather::{active_city, art, Desc, Hint, View};
use island_state::Page;

use super::places::{list, places};
use super::{grown, hours::hours, more, rain::rain, week::week, SIDE};
use crate::assets::sky;
use crate::look::Look;
use crate::motion::{Spring, SWAP};
use crate::pages::BODY;
use crate::strings as s;
use crate::widgets::{arrow, weighed_width, LongText, Swap, Tabs, Tap};
use crate::Store;

const LEFT: f32 = 148.0;
const INSET: f32 = 12.0;
/// 右边全空时左列右移到居中
const ALONE: f32 = 148.0;
/// 字距 -0.03em
const TIGHT: f32 = -1.44;

pub struct Panel {
    store: Entity<Store>,
    picking: bool,
    switched: bool,
    shift: Spring,
}

impl Panel {
    pub fn new(store: Entity<Store>, _: &mut Window, cx: &mut Context<Self>) -> Self {
        cx.observe(&store, |_, _, cx| cx.notify()).detach();
        let shift = if alone(store.read(cx)) { ALONE } else { 0.0 };
        Self {
            store,
            picking: false,
            switched: false,
            shift: Spring::at(shift, cx.background_executor().now()),
        }
    }

    fn toggle(&mut self, cx: &mut Context<Self>) {
        self.picking = !self.picking;
        self.switched = true;
        cx.notify();
    }

    fn show(&mut self, view: View, cx: &mut Context<Self>) {
        self.picking = false;
        self.switched = true;
        self.store.update(cx, |store, cx| {
            store.act(cx, |model, _, _| model.weather.view = view);
        });
        cx.notify();
    }

    pub fn pick(&mut self, id: &str, cx: &mut Context<Self>) {
        self.toggle(cx);
        self.store.update(cx, |store, cx| {
            store.fresh = true;
            store.act(cx, |model, _, out| {
                model.change(|settings| settings.weather.active = id.into(), out);
            });
        });
    }

    fn city(&self, picking: bool, window: &mut Window, cx: &mut Context<Self>) -> Tap {
        let c = Look::get(cx).palette();
        let store = self.store.read(cx);
        let weather = &store.model.weather;
        let name: SharedString = if !weather.city.is_empty() {
            weather.city.clone().into()
        } else if let Some(city) = active_city(&store.model.settings.weather) {
            city.name.clone().into()
        } else {
            s::weather_auto(store.lang()).into()
        };
        let several = places(store).len() > 1;
        let mark = several.then(|| arrow("weather-arrow", picking, 14.0, c.ink_1, window, cx));
        Tap::new("weather-city")
            .round(6.0)
            .disabled(!several)
            .label(name.clone())
            .flex()
            .items_center()
            .self_start()
            .gap(px(2.0))
            .h(px(20.0))
            .max_w_full()
            .font_weight(FontWeight::SEMIBOLD)
            .draw(move |touch| {
                div()
                    .min_w_0()
                    .opacity(1.0 - 0.3 * touch.down)
                    .child(LongText::new("weather-city-name", name))
            })
            .children(mark)
            .on_click(cx.listener(|this, _, _, cx| this.toggle(cx)))
    }

    fn now(&self, picking: bool, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let c = Look::get(cx).palette();
        let column = div()
            .relative()
            .left(px(self.shift.value()))
            .flex()
            .flex_none()
            .flex_col()
            .w(px(LEFT))
            .pl(px(INSET))
            .child(self.city(picking, window, cx));
        let store = self.store.read(cx);
        let (weather, lang) = (&store.model.weather, store.lang());
        let Some(temp) = weather.temp else {
            return column;
        };
        let night = weather.is_night(store.now(cx).wall.hour());
        let tint = store.page_skin(Page::Weather, cx).tint;
        column
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .mt(px(34.0))
                    .mb(px(8.0))
                    .child(
                        div()
                            .debug_selector(|| "weather-temp".into())
                            .flex()
                            .flex_none()
                            .text_size(px(48.0))
                            .line_height(px(48.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .children(
                                format!("{temp}°")
                                    .chars()
                                    .map(|ch| div().mr(px(TIGHT)).child(ch.to_string())),
                            ),
                    )
                    .child(sky(art(weather.kind, night), 48.0)),
            )
            .child(
                pair(
                    LongText::new("weather-desc", desc(store)),
                    weather.lo.zip(weather.hi),
                    c.ink_2,
                )
                .gap_x(px(8.0))
                // 英文的加载失败略宽于本列
                .when(weather.desc() == Desc::Failed, |el| el.mr(px(-INSET)))
                .font_weight(FontWeight::SEMIBOLD),
            )
            .children(weather.hint().map(|hint| {
                let line = div()
                    .debug_selector(|| "weather-line".into())
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(tint);
                let whole = |text| line.child(LongText::new("weather-hint-text", text));
                match hint {
                    Hint::Rain(text) => {
                        let text = SharedString::from(text.to_owned());
                        let line = whole(text.clone());
                        Tap::new("weather-hint")
                            .round(6.0)
                            .label(text)
                            .self_start()
                            .max_w_full()
                            .draw(|touch| line.opacity(1.0 - 0.3 * touch.down))
                            .on_click(cx.listener(|this, _, _, cx| this.show(View::Rain, cx)))
                            .into_any_element()
                    }
                    Hint::Warmer(by) => whole(s::weather_warmer(lang, by)).into_any_element(),
                    Hint::Cooler(by) => whole(s::weather_cooler(lang, by)).into_any_element(),
                    Hint::Tomorrow { cap, lo, hi } => {
                        let day = s::weather_tomorrow(lang);
                        let full = SharedString::from(format!("{day} {cap} {lo}° / {hi}°"));
                        let wide = weighed_width(&full, FontWeight::MEDIUM, window);
                        // 写不下就省去天气
                        let text = if wide > LEFT - INSET {
                            format!("{day} {lo}° / {hi}°").into()
                        } else {
                            full
                        };
                        whole(text).into_any_element()
                    }
                }
            }))
    }
}

fn pair(text: impl IntoElement, range: Option<(i32, i32)>, ink: Hsla) -> Div {
    div()
        .flex()
        .flex_wrap()
        .child(
            div()
                .debug_selector(|| "weather-text".into())
                .max_w_full()
                .child(text),
        )
        .children(range.map(|(lo, hi)| {
            div()
                .whitespace_nowrap()
                .font_weight(FontWeight::MEDIUM)
                .text_color(ink)
                .child(format!("{lo}° / {hi}°"))
        }))
}

fn alone(store: &Store) -> bool {
    let weather = &store.model.weather;
    let bare = weather.detail.hourly.is_empty() && weather.detail.daily.is_empty();
    weather.temp.is_some() && bare && more::cells(store).is_empty()
}

fn desc(store: &Store) -> SharedString {
    let lang = store.lang();
    match store.model.weather.desc() {
        Desc::Loading => s::weather_loading(lang).into(),
        Desc::Failed => s::weather_fetch_error(lang).into(),
        Desc::Cap(cap) => cap.to_owned().into(),
        Desc::Code(code) => s::weather_code(lang, code).into(),
    }
}

fn view(
    store: &Entity<Store>,
    view: View,
    switched: bool,
    window: &mut Window,
    cx: &mut App,
) -> Div {
    let grown = match view {
        View::Rain => grown("weather-rain-grow", switched, window, cx),
        View::Week => grown("weather-week-grow", switched, window, cx),
        _ => 1.0,
    };
    let store = store.read(cx);
    let weather = &store.model.weather;
    let temp = weather.temp.filter(|_| !weather.detail.hourly.is_empty());
    match (view, temp, weather.rain()) {
        (View::Today, Some(temp), _) => hours(store, temp, cx),
        (View::Rain, _, Some(nowcast)) => rain(store, nowcast, grown, cx),
        (View::Week, ..) => week(store, grown, cx),
        _ => more::more(store, cx),
    }
}

fn views(store: &Entity<Store>, panel: &Entity<Panel>, switched: bool, cx: &App) -> Div {
    let state = store.read(cx);
    let (weather, lang) = (&state.model.weather, state.lang());
    if weather.temp.is_none() {
        return div()
            .absolute()
            .left(px(SIDE - BODY.0))
            .w(px(BODY.0))
            .h_full()
            .flex()
            .items_center()
            .justify_center()
            .text_color(Look::get(cx).palette().ink_2)
            .child(desc(state));
    }
    let now = weather.view;
    let tabs: Vec<_> = [
        (View::Today, s::weather_today(lang)),
        (View::Rain, s::weather_rain(lang)),
        (View::Week, s::weather_week(lang)),
        (View::More, s::weather_more(lang)),
    ]
    .into_iter()
    .filter(|(view, _)| *view != View::Rain || weather.rain().is_some())
    .collect();
    let at = tabs.iter().position(|(view, _)| *view == now);
    let labels: Vec<_> = tabs.iter().map(|(_, label)| *label).collect();
    let (store, panel) = (store.clone(), panel.clone());
    div()
        .flex()
        .flex_col()
        .size_full()
        .when(!weather.detail.daily.is_empty(), |el| {
            el.child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_end()
                    .h(px(20.0))
                    .mb(px(8.0))
                    .pr(px(4.0))
                    .child(
                        Tabs::new("weather-tab", labels, at.unwrap_or_default()).on_change(
                            move |i, _, cx| {
                                panel.update(cx, |panel, cx| panel.show(tabs[*i].0, cx));
                            },
                        ),
                    ),
            )
        })
        .child(div().flex_1().min_h_0().child(Swap::new(
            "weather-view",
            now,
            now as i32,
            move |shown, window, cx| {
                view(&store, *shown, switched, window, cx).debug_selector(|| "weather-body".into())
            },
        )))
}

impl Render for Panel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let several = places(self.store.read(cx)).len() > 1;
        let picking = self.picking && several;
        let now = cx.background_executor().now();
        let alone = alone(self.store.read(cx)) && !picking;
        self.shift.aim(if alone { ALONE } else { 0.0 }, SWAP, now);
        if !self.shift.settled() {
            window.request_animation_frame();
        }
        let (store, panel, switched) = (self.store.clone(), cx.entity(), self.switched);
        let side = Swap::new(
            "weather-side",
            picking,
            i32::from(!picking),
            move |picking, _, cx| {
                if *picking {
                    list(&store, &panel, cx).into_any_element()
                } else {
                    views(&store, &panel, switched, cx).into_any_element()
                }
            },
        );
        div()
            .relative()
            .flex()
            .gap(px(24.0))
            .size_full()
            .child(self.now(picking, window, cx))
            .child(div().flex_none().w(px(SIDE)).h_full().child(side))
    }
}
