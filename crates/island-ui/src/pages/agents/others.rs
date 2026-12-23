use gpui::prelude::*;
use gpui::{div, px, App, FontWeight, SharedString, WeakEntity};
use island_agents::AgentSession;
use island_state::agents::{self, Agents};
use island_state::Lang;

use super::meter::Meter;
use super::Panel;
use crate::look::{icon, Look};
use crate::morph::Pose;
use crate::strings as s;
use crate::widgets::{row, List, LongText, Tap};

const BAR: Pose = Pose {
    width: 40.0,
    height: 5.0,
    round: 2.0,
};

#[derive(Clone)]
pub enum Other {
    /// 第二项为项目名后面的字
    Session(Box<AgentSession>, SharedString),
    Denied(SharedString),
}

pub fn others(all: &Agents, one: &AgentSession, open: bool, lang: Lang) -> Vec<Other> {
    let mixed = all.mixed();
    let list = all.ordered().into_iter().filter(|s| s.id != one.id);
    let list = list.map(|s| {
        let note = if mixed && !all.twin(s) {
            &s.source
        } else {
            agents::focus(s, lang)
        };
        Other::Session(Box::new(s.clone()), note.to_string().into())
    });
    let denied = (!one.denied.is_empty()).then(|| {
        Other::Denied(if open {
            one.denied.join("  ").into()
        } else {
            s::agents_denied(lang, one.denied.len())
        })
    });
    list.chain(denied).collect()
}

pub fn list(hero: u64, rows: Vec<Other>, tall: f32, me: WeakEntity<Panel>) -> List<Other> {
    let key = |row: &Other| match row {
        Other::Session(s, _) => ("other", s.id),
        Other::Denied(_) => ("denied", 0),
    };
    let list = List::new(("others", hero), rows, key, move |row, _, cx| {
        let me = me.clone();
        match row {
            Other::Session(s, note) => {
                let id = s.id;
                session(s, note.clone(), cx).on_click(move |_, _, cx| {
                    let _ = me.update(cx, |this, cx| this.pick(id, cx));
                })
            }
            Other::Denied(text) => denied(text.clone(), cx).on_click(move |_, _, cx| {
                let _ = me.update(cx, Panel::toggle_denied);
            }),
        }
        .min_h(px(tall))
    });
    list.height(move |_| tall)
}

fn session(s: &AgentSession, note: SharedString, cx: &App) -> Tap {
    let (id, project) = (s.id, SharedString::from(s.project.clone()));
    row(("other", id), cx)
        .child(Meter::new(format!("bar-{id}"), s, BAR))
        .draw(move |touch| {
            div()
                .relative()
                .flex_none()
                .max_w(px(110.0))
                .font_weight(FontWeight::SEMIBOLD)
                .child(LongText::new(("project", id), project).play(touch.hovered))
        })
        .child(small(("note", id), note, cx))
}

fn denied(text: SharedString, cx: &App) -> Tap {
    let ink = Look::get(cx).palette().ink_1;
    row("denied", cx)
        .child(div().relative().child(icon("stop", 20.0, ink)))
        .child(small(("denied-text", 0), text, cx))
}

fn small(id: (&'static str, u64), text: SharedString, cx: &App) -> gpui::Div {
    div()
        .relative()
        .flex_1()
        .min_w_0()
        .text_size(px(12.0))
        .font_weight(FontWeight::MEDIUM)
        .text_color(Look::get(cx).palette().ink_2)
        .child(LongText::new(id, text))
}
