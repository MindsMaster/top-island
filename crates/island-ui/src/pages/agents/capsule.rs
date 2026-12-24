use std::time::Instant;

use gpui::prelude::*;
use gpui::{div, px, AnyElement, App, Context, Entity, FontWeight, SharedString, Window};
use island_agents::hub::Phase;
use island_agents::AgentSession;
use island_state::agents::{self, Capsule as Show, Cue};
use island_state::model::Owner;
use island_state::planner::{Action, Kind};
use island_state::{tone, Mode};

use super::mark::Mark;
use super::meter::{small, Meter};
use super::turn::Turn;
use crate::look::{icon, Look};
use crate::morph::{face, shared, Pose};
use crate::motion::Fade;
use crate::pages::{cap, cap_text, SETTLE};
use crate::widgets::{Button, LongText};
use crate::{strings as s, Store};

const SIZE: f32 = 14.0;
const TEXT: f32 = 196.0;

#[derive(Clone)]
enum What {
    Linked(String),
    Edit(Cue),
    Session(AgentSession),
}

pub struct Capsule {
    store: Entity<Store>,
    what: Option<What>,
    /// 换掉的内容还在淡出
    old: Option<(What, Fade)>,
    came: Instant,
    named: Option<Fade>,
}

impl Capsule {
    pub fn new(store: Entity<Store>, _: &mut Window, cx: &mut Context<Self>) -> Self {
        cx.observe(&store, |_, _, cx| cx.notify()).detach();
        Self {
            store,
            what: None,
            old: None,
            came: cx.background_executor().now(),
            named: None,
        }
    }

    fn settled(&self, cx: &App) -> bool {
        let now = cx.background_executor().now();
        now.saturating_duration_since(self.came) >= SETTLE
    }

    fn draw(&mut self, what: &What, window: &Window, cx: &Context<Self>) -> AnyElement {
        match what {
            What::Linked(name) => self.linked(name, cx),
            What::Edit(cue) => self.edit(cue, cx),
            What::Session(one) => self.session(one, window, cx),
        }
    }

    fn linked(&self, name: &str, cx: &Context<Self>) -> AnyElement {
        let look = Look::get(cx);
        cap()
            .debug_selector(|| "linked".into())
            .child(Mark::new("linked", false, 20.0, look.skin(tone::DONE)))
            .child(cap_text().child(s::agents_linked(look.lang, name)))
            .into_any_element()
    }

    fn edit(&self, cue: &Cue, cx: &Context<Self>) -> AnyElement {
        let look = Look::get(cx);
        let (c, lang) = (look.palette(), look.lang);
        let store = self.store.read(cx);
        let quick = store.model.view.mode == Mode::Quick;
        let dots = store.model.companions(Some(Owner::Agents), store.ms(cx));
        let tail = if dots.is_empty() { 4.0 } else { 12.0 };
        let did = match cue.action {
            _ if cue.undone => s::agents_undone(lang),
            Action::Add => s::agents_did_add(lang),
            Action::Edit => s::agents_did_edit(lang),
            Action::Done => s::agents_did_done(lang),
            Action::Remove => s::agents_did_remove(lang),
        };
        let text: SharedString = match (&cue.items[..], cue.kind) {
            ([item], _) => item.clone().into(),
            (items, Kind::Task) => s::agents_todos(lang, items.len()),
            (items, Kind::Alarm) => s::agents_alarms(lang, items.len()),
        };
        let ink = if cue.undone { c.ink_2 } else { c.ink_1 };
        let line = cap()
            .debug_selector(|| "edit".into())
            .text_color(ink)
            .child(icon("agent", 16.0, ink))
            .child(
                div()
                    .text_size(px(13.0))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(c.ink_2)
                    .child(Turn::new("did", did, |_, text| div().child(text))),
            )
            .child(cap_text().child(LongText::new("edited", text).play(quick)));
        if cue.undone {
            return line.into_any_element();
        }
        let undo = Button::new("undo", s::agents_undo(lang)).px(px(12.0));
        // 刚冒出来时不接点击 仍算点胶囊
        let undo = if self.settled(cx) {
            undo.on_click(cx.listener(|this, _, _, cx| {
                this.store.update(cx, |store, cx| {
                    store.act(cx, |model, now, out| {
                        let now = now.timestamp().as_millisecond();
                        let (tasks, alarms) = (&mut model.tasks, &mut model.alarms);
                        model.agents.undo(tasks, alarms, now, out);
                    });
                });
            }))
        } else {
            undo
        };
        line.pr(px(tail)).child(undo).into_any_element()
    }

    fn session(&mut self, one: &AgentSession, window: &Window, cx: &Context<Self>) -> AnyElement {
        let now = cx.background_executor().now();
        let look = Look::get(cx);
        let c = look.palette();
        let store = self.store.read(cx);
        let model = &store.model;
        let quick = model.view.mode == Mode::Quick;
        let waits = one.phase == Phase::Waiting;
        let text: SharedString = match one.phase {
            Phase::Idle => s::agents_done(look.lang, one.name()),
            _ => agents::focus(one, look.lang).to_string().into(),
        };
        let bar = Pose {
            width: small(agents::segments(one)),
            height: 5.0,
            round: 2.0,
        };
        let meter = Meter::new("bar", one, bar);
        let extra = (quick && waits).then(|| {
            let fade = *self.named.get_or_insert_with(|| Fade::new(now, 60, 200));
            if fade.linear(now) < 1.0 {
                window.request_animation_frame();
            }
            let source = model.agents.mixed().then(|| one.source.clone());
            div()
                .debug_selector(|| "extra".into())
                .flex()
                .max_w(px(180.0))
                .gap(px(8.0))
                .opacity(fade.progress(now))
                .text_size(px(13.0))
                .font_weight(FontWeight::MEDIUM)
                .text_color(c.ink_2)
                .child(div().min_w_0().truncate().child(one.name().to_string()))
                .children(source.map(|s| div().flex_none().text_color(c.ink_3).child(s)))
        });
        if extra.is_none() {
            self.named = None;
        }
        let count = agents::amount(one).or_else(|| agents::counter(one));
        let skin = store.skin(tone::phase(one.phase));
        cap()
            .child(shared("bar", bar, move |pose| meter.clone().pose(pose)).stretch())
            .child(shared("stage", Pose::text(SIZE), move |pose| {
                let size = face(pose.height);
                let wide = TEXT * size / SIZE;
                let text = Turn::new("stage", text.clone(), move |id, text| {
                    let line = LongText::new(id, text).play(quick);
                    div().max_w(px(wide)).child(line)
                });
                div()
                    .debug_selector(|| "stage".into())
                    .text_size(px(size))
                    .child(text)
            }))
            .children(extra)
            .map(|el| match one.phase {
                Phase::Working => el.children(count.map(|count| {
                    div()
                        .debug_selector(|| "count".into())
                        .flex_none()
                        .text_size(px(13.0))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(c.ink_2)
                        .child(count)
                })),
                _ => el.child(shared("badge", Pose::square(20.0, 10.0), move |pose| {
                    Mark::new("badge", waits, pose.height, skin)
                })),
            })
            .into_any_element()
    }
}

fn cue(what: Option<&What>) -> Option<&Cue> {
    match what {
        Some(What::Edit(cue)) => Some(cue),
        _ => None,
    }
}

impl Render for Capsule {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let now = cx.background_executor().now();
        let store = self.store.read(cx);
        let (model, ms) = (&store.model, store.ms(cx));
        let show = model.agents.capsule(model.view.hidden, ms);
        // 让位后按原样淡出
        let show = show.filter(|_| model.owner(ms) == Some(Owner::Agents));
        if let Some(next) = show.map(What::from) {
            let last = self.what.replace(next);
            let kind = std::mem::discriminant::<What>;
            if cue(last.as_ref()) != cue(self.what.as_ref()) {
                self.came = now;
            }
            self.old = match last {
                Some(last) if self.what.as_ref().map(kind) != Some(kind(&last)) => {
                    Some((last, Fade::new(now, 0, 160)))
                }
                _ => self.old.take(),
            };
        }
        self.old.take_if(|(_, fade)| fade.linear(now) >= 1.0);
        if !self.settled(cx) {
            window.request_animation_frame();
        }
        let t = self.old.as_ref().map_or(1.0, |(_, f)| f.progress(now));
        if self.old.is_some() {
            window.request_animation_frame();
        }
        let what = self.what.clone();
        let body = what.map(|what| self.draw(&what, window, cx));
        let old = self.old.as_ref().map(|(what, _)| what.clone());
        let old = old.map(|what| self.draw(&what, window, cx));
        div()
            .relative()
            .child(div().opacity(t).children(body))
            .children(old.map(|old| {
                let faded = div().opacity((1.0 - 1.6 * t).max(0.0)).child(old);
                let over = div().absolute().inset_0().flex();
                over.child(faded)
                    .child(div().absolute().inset_0().occlude())
            }))
    }
}

impl From<Show<'_>> for What {
    fn from(show: Show<'_>) -> Self {
        match show {
            Show::Linked(name) => Self::Linked(name.into()),
            Show::Edit(cue) => Self::Edit(cue.clone()),
            Show::Session(one) => Self::Session(one.clone()),
        }
    }
}
