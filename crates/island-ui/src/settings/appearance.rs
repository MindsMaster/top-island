use gpui::prelude::*;
use gpui::{div, Context, Entity, SharedString, Window};
use island_core::settings::Theme;
use island_state::message::Display;
use island_state::Command;

use super::{change, label, line, send};
use crate::strings as s;
use crate::widgets::{Segmented, Select, Stepper};
use crate::Store;

const THEMES: [Theme; 3] = [Theme::Auto, Theme::Light, Theme::Dark];
const PRIMARY: &str = "primary";

pub(super) struct Appearance {
    store: Entity<Store>,
}

impl Appearance {
    pub(super) fn new(store: Entity<Store>, cx: &mut Context<Self>) -> Self {
        send(&store, cx, Command::Displays);
        Self { store }
    }

    fn display(&self, cx: &Context<Self>) -> impl IntoElement {
        let model = &self.store.read(cx).model;
        let all = &model.displays;
        let picked = &model.settings.island.display_id;
        let primary = all.iter().position(|d| d.primary).unwrap_or(0);
        let at = all.iter().position(|d| d.id == *picked).unwrap_or(primary);
        // 主显示器不记设备名 重插会变
        let ids: Vec<String> = all
            .iter()
            .map(|d| if d.primary { PRIMARY } else { &d.id }.to_string())
            .collect();
        let store = self.store.clone();
        line()
            .child(label(s::settings_display_monitor(model.lang())))
            .child(
                Select::new("display", all.iter().map(|d| name(d, all)), at).on_change(
                    move |at, _, cx| {
                        let id = ids[*at].clone();
                        change(&store, cx, |s| s.island.display_id = id);
                    },
                ),
            )
    }
}

fn name(display: &Display, all: &[Display]) -> SharedString {
    if all.iter().filter(|d| d.label == display.label).count() > 1 {
        let id = display.id.trim_start_matches(r"\\.\");
        // 放后面会被截掉
        format!("{id} {}", display.label).into()
    } else {
        display.label.clone().into()
    }
}

impl Render for Appearance {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let store = &self.store;
        let model = &store.read(cx).model;
        let lang = model.lang();
        let theme = model.settings.theme;
        let island = &model.settings.island;
        let at = THEMES.iter().position(|t| *t == theme).unwrap_or(0);
        let themes = [
            s::settings_auto(lang),
            s::settings_theme_light(lang),
            s::settings_theme_dark(lang),
        ];
        let (pick, scale, peek) = (store.clone(), store.clone(), store.clone());
        div()
            .child(line().child(label(s::settings_theme(lang))).child(
                Segmented::new("theme", themes, at).on_change(move |at, _, cx| {
                    let theme = THEMES[*at];
                    change(&pick, cx, |s| s.theme = theme);
                }),
            ))
            .child(
                line().child(label(s::settings_island_scale(lang))).child(
                    Stepper::new("scale", island.scale as i32, 45..=300)
                        .step(5)
                        .unit("%")
                        .on_change(move |to, _, cx| {
                            let to = f64::from(*to);
                            change(&scale, cx, |s| s.island.scale = to);
                        }),
                ),
            )
            .child(
                line().child(label(s::settings_hidden_peek(lang))).child(
                    Stepper::new("peek", island.hidden_peek as i32, 2..=6)
                        .unit(" px")
                        .on_change(move |to, _, cx| {
                            let to = f64::from(*to);
                            change(&peek, cx, |s| s.island.hidden_peek = to);
                        }),
                ),
            )
            .when(model.displays.len() > 1, |el| el.child(self.display(cx)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn displays_alike_differ_from_the_first_letters() {
        let of = |n: u8, label: &str| Display {
            id: format!(r"\\.\DISPLAY{n}"),
            label: label.into(),
            primary: n == 1,
        };
        let all = [of(1, "DELL"), of(2, "DELL"), of(3, "LG")];
        let names = all.each_ref().map(|display| name(display, &all));
        assert_eq!(names, ["DISPLAY1 DELL", "DISPLAY2 DELL", "LG"]);
    }
}
