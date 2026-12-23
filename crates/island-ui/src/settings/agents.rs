use gpui::prelude::*;
use gpui::{div, px, Context, Entity, FontWeight, SharedString, Window};
use island_agents::AgentTool;
use island_core::settings::{AgentAccess, AgentsConfig};
use island_state::Command;

use super::face::{Face, Mood};
use super::{change, heading, label, line, send, small, Title, FULL};
use crate::look::Look;
use crate::motion::{Feel, Spring, HOVER};
use crate::strings as s;
use crate::widgets::{Button, Fold, List, LongText, Segmented};
use crate::Store;

const FADE: Feel = Feel {
    duration: 0.16,
    bounce: 0.0,
};
const RISE: f32 = 6.0;

const LEVELS: [AgentAccess; 3] = [AgentAccess::Off, AgentAccess::Read, AgentAccess::Write];

type Field = fn(&mut AgentsConfig) -> &mut AgentAccess;

const KINDS: [(&str, Title, Field); 2] = [
    ("access-tasks", s::access_tasks, |a| &mut a.tasks),
    ("access-alarms", s::access_alarms, |a| &mut a.alarms),
];

pub(super) struct Agents {
    store: Entity<Store>,
    /// 画着列表还是引导
    listed: bool,
    shown: Spring,
    y: Spring,
}

impl Agents {
    pub(super) fn new(store: Entity<Store>, cx: &mut Context<Self>) -> Self {
        let now = cx.background_executor().now();
        Self {
            listed: ready(&store, cx),
            store,
            shown: Spring::at(FULL, now),
            y: Spring::at(0.0, now),
        }
    }

    fn button(&self, id: &'static str, text: Title, cx: &Context<Self>) -> Button {
        let store = self.store.read(cx);
        let text = match store.model.setup.copied() {
            Some(true) => s::agents_copied,
            Some(false) => s::agents_copy_failed,
            None => text,
        };
        let copy = self.store.clone();
        Button::new(id, text(store.lang()))
            .small()
            .on_click(move |_, _, cx| {
                copy.update(cx, |store, cx| {
                    store.act(cx, |model, now, out| {
                        model.setup.copy(now.timestamp().as_millisecond(), out);
                    });
                });
            })
    }

    fn guide(&self, cx: &Context<Self>) -> gpui::Div {
        let model = &self.store.read(cx).model;
        let (lang, setup) = (model.lang(), &model.setup);
        let first = model.agents.tools().and_then(|tools| tools.first());
        // 淡出途中仍写刚连上的名字
        let linked = setup.linked().or(first.map(|tool| tool.name.as_str()));
        let mood = match (linked, setup.waiting) {
            (Some(_), _) => Mood::Glad,
            (None, true) => Mood::Waiting,
            (None, false) => Mood::Calm,
        };
        let text = match linked {
            Some(name) => s::agents_linked(lang, name),
            None if setup.waiting => s::agents_waiting(lang).into(),
            None => s::agents_paste(lang).into(),
        };
        let button = if setup.waiting {
            self.button("copy", s::agents_recopy, cx)
        } else {
            self.button("copy", s::agents_copy, cx).solid()
        };
        div()
            .flex()
            .flex_col()
            .items_center()
            .gap(px(16.0))
            .pt(px(64.0))
            .child(Face::new(mood))
            .child(
                div()
                    .debug_selector(|| "guide".into())
                    .max_w_full()
                    .text_size(px(16.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(LongText::new("guide-text", text)),
            )
            .child(div().h(px(36.0)).when(linked.is_none(), |el| {
                el.child(button.min_w(px(112.0)).h(px(36.0)))
            }))
    }

    fn list(&self, cx: &mut Context<Self>) -> gpui::Div {
        let c = Look::get(cx).palette();
        let model = &self.store.read(cx).model;
        let lang = model.lang();
        let tools = model.agents.tools().unwrap_or_default().to_vec();
        let waiting = model.setup.waiting;
        let access = model.settings.agents;
        let shared = access.tasks != AgentAccess::Off || access.alarms != AgentAccess::Off;
        let store = self.store.clone();
        let more = if waiting {
            s::agents_waiting(lang)
        } else {
            s::agents_more(lang)
        };
        div()
            .child(
                List::new(
                    "tools",
                    tools,
                    |tool| SharedString::from(&tool.id),
                    move |tool: &AgentTool, _, cx| {
                        let (store, id) = (store.clone(), tool.id.clone());
                        let state = if tool.online {
                            s::agents_online(lang)
                        } else {
                            s::agents_offline(lang)
                        };
                        line()
                            .child(
                                div()
                                    .min_w_0()
                                    .child(LongText::new(format!("tool-{id}"), tool.name.clone())),
                            )
                            .child(small(cx).flex_1().flex_shrink_0().child(state))
                            .when(!tool.online, |el| {
                                el.child(
                                    Button::new(format!("drop-{id}"), s::agents_remove(lang))
                                        .small()
                                        .on_click(move |_, _, cx| {
                                            send(&store, cx, Command::RemoveAgentTool(id.clone()));
                                        }),
                                )
                            })
                    },
                )
                .height(|_| 40.0),
            )
            .child(line().child(label(more)).child(self.button(
                "copy-more",
                s::agents_copy_prompt,
                cx,
            )))
            .child(heading(s::access_title(lang), cx))
            .children(KINDS.map(|(id, name, field)| {
                let level = *field(&mut access.clone());
                let at = LEVELS.iter().position(|l| *l == level).unwrap_or(0);
                let store = self.store.clone();
                let levels = [
                    s::access_off(lang),
                    s::access_read(lang),
                    s::access_write(lang),
                ];
                line()
                    .child(label(name(lang)))
                    .child(Segmented::new(id, levels, at).on_change(move |at, _, cx| {
                        let level = LEVELS[*at];
                        change(&store, cx, |s| *field(&mut s.agents) = level);
                    }))
            }))
            .child(
                Fold::new("access-hint", shared).child(
                    div()
                        .pt(px(4.0))
                        .pb(px(8.0))
                        .text_color(c.ink_2)
                        .child(s::access_hint(lang)),
                ),
            )
    }
}

fn ready(store: &Entity<Store>, cx: &gpui::App) -> bool {
    let model = &store.read(cx).model;
    let any = model.agents.tools().is_some_and(|tools| !tools.is_empty());
    any && model.setup.linked().is_none()
}

impl Render for Agents {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let now = cx.background_executor().now();
        let ready = ready(&self.store, cx);
        self.y.advance(now);
        self.shown
            .aim(if self.listed == ready { FULL } else { 0.0 }, FADE, now);
        // 旧的淡完才换新的
        if self.listed != ready && self.shown.value() == 0.0 {
            self.listed = ready;
            self.shown.aim(FULL, FADE, now);
            self.y.place(RISE, now);
            self.y.aim(0.0, HOVER, now);
        }
        if !self.shown.settled() || !self.y.settled() {
            window.request_animation_frame();
        }
        let view = if self.listed {
            self.list(cx)
        } else {
            self.guide(cx)
        };
        view.relative()
            .top(px(self.y.value()))
            .opacity(self.shown.value() / FULL)
    }
}
