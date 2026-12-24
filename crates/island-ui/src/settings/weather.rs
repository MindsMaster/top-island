use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use gpui::prelude::*;
use gpui::{
    canvas, div, px, App, Context, Entity, KeyDownEvent, Pixels, SharedString, Task, Window,
};
use island_core::WeatherCity;
use island_state::settings::{move_city, remove_city, Find, MAX_CITIES};

use super::{change, heading, line, small, switch};
use crate::look::{icon, Look};
use crate::strings as s;
use crate::widgets::{
    field, grab, row, Fold, Grab, IconButton, InputEvent, List, LongText, Tap, TextInput,
};
use crate::Store;

const TYPING: Duration = Duration::from_millis(400);
const ROW: f32 = 40.0;

pub(super) struct Weather {
    store: Entity<Store>,
    input: Entity<TextInput>,
    typing: Option<Task<()>>,
    dragged: Option<String>,
    held: Rc<Cell<bool>>,
    top: Rc<Cell<Pixels>>,
}

fn place(city: &WeatherCity) -> SharedString {
    let parts = [city.admin.as_str(), &city.country];
    let parts: Vec<_> = parts.into_iter().filter(|p| !p.is_empty()).collect();
    parts.join(" ").into()
}

fn names(city: &WeatherCity, cx: &App) -> [gpui::Div; 2] {
    let id = &city.id;
    [
        div()
            .min_w_0()
            .max_w(px(160.0))
            .flex_none()
            .child(LongText::new(format!("name-{id}"), city.name.clone())),
        small(cx)
            .flex_1()
            .min_w_0()
            .child(LongText::new(format!("place-{id}"), place(city))),
    ]
}

impl Weather {
    pub(super) fn new(store: Entity<Store>, cx: &mut Context<Self>) -> Self {
        store.update(cx, |store, _| store.model.setup.forget());
        let input = cx.new(|cx| {
            TextInput::new(cx)
                .search()
                .limit(40)
                .hint(s::weather_search)
        });
        cx.subscribe(&input, |this, _, event, cx| match event {
            InputEvent::Change => this.typed(cx),
            InputEvent::Submit => this.search(cx),
            InputEvent::Cancel | InputEvent::Blur => {}
        })
        .detach();
        Self {
            store,
            input,
            typing: None,
            dragged: None,
            held: Rc::default(),
            top: Rc::default(),
        }
    }

    fn typed(&mut self, cx: &mut Context<Self>) {
        if self.input.read(cx).text().trim().is_empty() {
            self.typing = None;
            self.store.update(cx, |store, cx| {
                store.model.setup.forget();
                cx.notify();
            });
            return;
        }
        self.typing = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(TYPING).await;
            let _ = this.update(cx, |this, cx| this.search(cx));
        }));
    }

    fn search(&mut self, cx: &mut Context<Self>) {
        self.typing = None;
        let query = self.input.read(cx).text().trim().to_string();
        if query.is_empty() {
            return;
        }
        self.store.update(cx, |store, cx| {
            store.act(cx, |model, _, out| {
                let lang = model.lang();
                model.setup.search(&query, lang, out);
            });
        });
    }

    fn add(&mut self, city: WeatherCity, cx: &mut Context<Self>) {
        self.input.update(cx, |input, cx| input.set_text("", cx));
        self.store.update(cx, |store, _| store.model.setup.forget());
        change(&self.store, cx, |s| s.weather.cities.push(city));
    }

    fn drag(&mut self, id: &str, phase: Grab, y: Pixels, cx: &mut Context<Self>) {
        match phase {
            Grab::Start => self.dragged = Some(id.into()),
            Grab::End | Grab::Cancel => self.dragged = None,
            Grab::Move => {
                let slot = f32::from(y - self.top.get()) / ROW;
                let cities = &self.store.read(cx).model.settings.weather.cities;
                let from = cities
                    .iter()
                    .position(|c| Some(&c.id) == self.dragged.as_ref());
                let to = (slot.max(0.0) as usize).min(cities.len().saturating_sub(1));
                if let Some(from) = from.filter(|from| *from != to) {
                    change(&self.store, cx, |s| move_city(&mut s.weather, from, to));
                }
            }
        }
        cx.notify();
    }

    fn cities(&self, cities: Vec<WeatherCity>, cx: &mut Context<Self>) -> impl IntoElement {
        let (me, held, top) = (cx.entity(), self.held.clone(), self.top.clone());
        let store = self.store.clone();
        let list = List::new(
            "cities",
            cities,
            |city| SharedString::from(&city.id),
            move |city, _, cx| {
                let lang = Look::get(cx).lang;
                let c = Look::get(cx).palette();
                let id = SharedString::from(&city.id);
                let (of, keyed) = (id.clone(), id.clone());
                let (me, keys, gone) = (me.clone(), store.clone(), store.clone());
                let drag = grab(held.clone(), move |phase, at, _, _, cx| {
                    me.update(cx, |me, cx| me.drag(&of, phase, at.y, cx));
                });
                line()
                    .h(px(ROW))
                    .child(
                        div()
                            .ml(px(-8.0))
                            .mr(px(-4.0))
                            .on_key_down(move |event: &KeyDownEvent, _, cx| {
                                let by = match event.keystroke.key.as_str() {
                                    "up" => -1,
                                    "down" => 1,
                                    _ => return,
                                };
                                change(&keys, cx, |s| {
                                    let at = s.weather.cities.iter().position(|c| *c.id == *keyed);
                                    if let Some((at, to)) =
                                        at.and_then(|at| Some((at, at.checked_add_signed(by)?)))
                                    {
                                        move_city(&mut s.weather, at, to);
                                    }
                                });
                                cx.stop_propagation();
                            })
                            .child(
                                Tap::new(format!("grip-{id}"))
                                    .round(8.0)
                                    .label(s::weather_city_move(lang, &city.name))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .w(px(24.0))
                                    .h(px(28.0))
                                    .child(icon("grip", 16.0, c.ink_3))
                                    .child(div().absolute().inset_0().cursor_grab().child(drag))
                                    .on_click(|_, _, _| {}),
                            ),
                    )
                    .children(names(city, cx))
                    .child(
                        div().mr(px(-8.0)).child(
                            IconButton::new(
                                format!("remove-{id}"),
                                "close",
                                s::weather_city_remove(lang, &city.name),
                            )
                            .size(32.0, 16.0)
                            .ink(c.ink_3)
                            .danger()
                            .loose()
                            .on_click(move |_, _, cx| {
                                change(&gone, cx, |s| remove_city(&mut s.weather, &id));
                            }),
                        ),
                    )
            },
        )
        .height(|_| ROW)
        .front(self.dragged.clone().map(SharedString::from));
        div()
            .relative()
            .child(
                canvas(move |bounds, _, _| top.set(bounds.top()), |_, _, _, _| {})
                    .absolute()
                    .inset_0(),
            )
            .child(list)
    }

    fn results(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let c = Look::get(cx).palette();
        let store = self.store.read(cx);
        let (lang, setup) = (store.lang(), &store.model.setup);
        let have = &store.model.settings.weather.cities;
        let found: Vec<_> = setup
            .found
            .iter()
            .filter(|city| have.iter().all(|c| c.id != city.id))
            .take(MAX_CITIES)
            .cloned()
            .collect();
        let text = match setup.find {
            Find::Failed => Some(s::weather_search_failed(lang)),
            Find::Done if found.is_empty() => Some(s::weather_search_empty(lang)),
            _ => None,
        };
        let me = cx.entity();
        div()
            .children(found.into_iter().map(|city| {
                let me = me.clone();
                row(format!("found-{}", city.id), cx)
                    .label(city.name.clone())
                    .min_h(px(ROW))
                    .pl(px(36.0))
                    .children(names(&city, cx))
                    .on_click(move |_, _, cx| me.update(cx, |me, cx| me.add(city.clone(), cx)))
            }))
            .children(text.map(|text| {
                div()
                    .px(px(36.0))
                    .py(px(10.0))
                    .text_color(c.ink_2)
                    .child(text)
            }))
    }
}

impl Render for Weather {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = Look::get(cx).palette();
        let store = self.store.read(cx);
        let lang = store.lang();
        let weather = &store.model.settings.weather;
        let cities = weather.cities.clone();
        let located = weather.auto.then(|| store.model.weather.located.clone());
        let busy = store.model.setup.find == Find::Busy;
        let room = cities.len() < MAX_CITIES;
        let input = field("plus", 16.0, &self.input, cx)
            .debug_selector(|| "add-city".into())
            .mt(px(4.0))
            .mb(px(8.0))
            .bg(c.surface_2)
            .when(busy, |el| {
                el.child(small(cx).flex_none().child(s::weather_searching(lang)))
            });
        div()
            .child(
                switch(
                    "weather-auto",
                    s::weather_auto(lang),
                    &self.store,
                    cx,
                    |s| &mut s.weather.auto,
                )
                .children(located.map(|city| small(cx).child(city))),
            )
            .child(heading(s::weather_cities(lang), cx))
            .child(self.cities(cities, cx))
            .child(Fold::new("add", room).child(input).child(self.results(cx)))
    }
}
