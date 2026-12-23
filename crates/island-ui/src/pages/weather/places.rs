use gpui::prelude::*;
use gpui::{div, App, Entity, SharedString};
use island_state::message::Section;
use island_state::weather::active_city;

use super::{small, Panel};
use crate::look::{icon, Look};
use crate::strings as s;
use crate::widgets::{row, LongText, Scroll};
use crate::Store;

const AUTO: &str = "auto";

pub struct Place {
    id: String,
    name: SharedString,
    sub: SharedString,
}

pub fn places(store: &Store) -> Vec<Place> {
    let config = &store.model.settings.weather;
    let auto = config.auto.then(|| Place {
        id: AUTO.into(),
        name: s::weather_auto(store.lang()).into(),
        sub: store.model.weather.located.clone().into(),
    });
    let cities = config.cities.iter().map(|c| Place {
        id: c.id.clone(),
        name: c.name.clone().into(),
        sub: if c.admin == c.name {
            c.country.clone().into()
        } else {
            c.admin.clone().into()
        },
    });
    auto.into_iter().chain(cities).collect()
}

pub fn list(store: &Entity<Store>, panel: &Entity<Panel>, cx: &App) -> Scroll {
    let ink = Look::get(cx).palette().ink_1;
    let state = store.read(cx);
    let current = active_city(&state.model.settings.weather).map_or(AUTO, |c| &c.id);
    let rows = places(state).into_iter().enumerate().map(|(i, place)| {
        let on = place.id == current;
        let panel = panel.clone();
        row(("weather-place", i), cx)
            .label(place.name.clone())
            .child(LongText::new(("weather-place-name", i), place.name))
            .child(small(cx).flex_1().min_w_0().truncate().child(place.sub))
            .children(on.then(|| icon("check", 16.0, ink)))
            .on_click(move |_, _, cx| {
                panel.update(cx, |panel, cx| panel.pick(&place.id, cx));
            })
    });
    let rows: Vec<_> = rows.collect();
    let label = s::weather_manage_cities(state.lang());
    let store = store.clone();
    Scroll::new("weather-places")
        .size_full()
        .children(rows)
        .child(
            row("weather-manage", cx)
                .label(label)
                .child(div().child(label))
                .on_click(move |_, _, cx| {
                    store.update(cx, |store, cx| {
                        store.open_settings(Some(Section::Weather), cx);
                    });
                }),
        )
}
