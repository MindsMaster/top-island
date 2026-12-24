use std::time::Instant;

use gpui::prelude::*;
use gpui::{div, px, App, Context, Div, Entity, FontWeight, SharedString, TextRun, Window};
use island_agents::hub::Phase;
use island_agents::AgentSession;
use island_state::{agents, tone, Command};

use super::mark::Mark;
use super::meter::{Flow, Meter};
use super::others::{list, others, Other};
use super::steps::Steps;
use super::turn::Turn;
use super::words::wrap;
use crate::look::{ui_font, Look, Skin};
use crate::morph::{face, shared, Pose};
use crate::motion::{Spring, FULL, SWAP};
use crate::pages::{turn, BODY};
use crate::widgets::{Button, LongText, Scroll};
use crate::{strings as s, Store};

const GAP: f32 = 24.0;
const PAD: f32 = 12.0;
/// 首行 标题下 进度条连下距 末行
const REST: f32 = 18.6 + 12.6 + 14.0 + 18.0;
const ROW: f32 = 28.0;
/// 清单的宽 有别的行时让给左边
const STEPS: (f32, f32) = (206.0, 170.0);

struct Springs {
    wide: Spring,
    title: Spring,
    rest: Spring,
}

pub struct Panel {
    store: Entity<Store>,
    hero: u64,
    denied: bool,
    springs: Option<Springs>,
    /// 任务清空后留着 离场时还要画
    last: Option<(AgentSession, Hero, Vec<Other>)>,
    full: Spring,
}

#[derive(Clone, Copy)]
struct Title {
    size: f32,
    line: f32,
    most: usize,
    wide: f32,
}

#[derive(Clone)]
struct Hero {
    who: String,
    source: Option<String>,
    text: SharedString,
    count: Option<String>,
    amount: Option<(String, String)>,
    under: SharedString,
    settle: Option<&'static str>,
    spent: Option<SharedString>,
    flow: Flow,
}

impl Panel {
    pub fn new(store: Entity<Store>, _: &mut Window, cx: &mut Context<Self>) -> Self {
        cx.observe(&store, |_, _, cx| cx.notify()).detach();
        let some = !store.read(cx).model.agents.sessions.is_empty();
        let now = cx.background_executor().now();
        Self {
            store,
            hero: 0,
            denied: false,
            springs: None,
            last: None,
            full: Spring::at(if some { FULL } else { 0.0 }, now),
        }
    }

    fn hero(&self, one: &AgentSession, cx: &App) -> Hero {
        let store = self.store.read(cx);
        let (lang, now) = (store.lang(), store.now(cx));
        let all = &store.model.agents;
        let mixed = all.mixed();
        let waits = one.phase == Phase::Waiting;
        let stale = agents::stale_minutes(one, now.ms());
        let under = match (one.phase, stale) {
            (Phase::Idle, _) => String::new(),
            (Phase::Waiting, _) if mixed => one.name().into(),
            (Phase::Waiting, _) => String::new(),
            (_, Some(n)) => s::agents_stale(lang, n).to_string(),
            _ if one.stages.is_empty() => String::new(),
            _ => one.detail.clone(),
        };
        let unit = one.count.as_ref().map(|c| c.unit.clone());
        Hero {
            who: all.asking(one, lang),
            source: (mixed && !waits).then(|| one.source.clone()),
            text: agents::focus(one, lang).to_string().into(),
            count: agents::counter(one),
            amount: agents::amount(one).zip(unit),
            under: under.into(),
            settle: match (one.phase, stale) {
                (Phase::Waiting, _) => Some(s::agents_dismiss(lang)),
                (Phase::Working, None) => None,
                _ => Some(s::agents_clear(lang)),
            },
            spent: all.spent(one, now.awake).map(|minutes| {
                let time = if minutes < 60 {
                    s::agents_minutes(lang, minutes)
                } else {
                    s::agents_hours(lang, (minutes / 30) as f32 / 2.0)
                };
                s::agents_spent(lang, time)
            }),
            flow: if stale.is_some() {
                Flow::Off
            } else {
                Flow::Loop
            },
        }
    }

    fn settle(&self, now: Instant, wide: f32, title: f32, rest: f32) -> Springs {
        let mut springs = match &self.springs {
            Some(s) => Springs { ..*s },
            None => Springs {
                wide: Spring::at(wide, now),
                title: Spring::at(title, now),
                rest: Spring::at(rest, now),
            },
        };
        springs.wide.aim(wide, SWAP, now);
        springs.title.aim(title, SWAP, now);
        springs.rest.aim(rest, SWAP, now);
        springs
    }

    pub fn pick(&mut self, id: u64, cx: &mut Context<Self>) {
        self.store.update(cx, |store, cx| {
            store.act(cx, |model, _, _| model.agents.selected = Some(id));
        });
    }

    pub fn toggle_denied(&mut self, cx: &mut Context<Self>) {
        self.denied = !self.denied;
        cx.notify();
    }

    fn head(&self, one: &AgentSession, hero: &Hero, skin: Skin, cx: &App) -> Div {
        let c = Look::get(cx).palette();
        let waits = one.phase == Phase::Waiting;
        let end = match (one.phase, &hero.count) {
            (Phase::Working, Some(count)) => Some(
                small()
                    .debug_selector(|| "counter".into())
                    .text_color(c.ink_2)
                    .whitespace_nowrap()
                    .child(Turn::new("counter", count, |_, text| div().child(text)))
                    .into_any_element(),
            ),
            (Phase::Working, None) => None,
            _ => Some(
                shared("badge", Pose::square(16.0, 8.0), move |pose| {
                    Mark::new("badge", waits, pose.height, skin)
                })
                .into_any_element(),
            ),
        };
        let source = hero.source.clone().map(|source| {
            div()
                .flex_none()
                .pl(px(8.0))
                .text_color(c.ink_3)
                .child(source)
        });
        div()
            .flex()
            .items_center()
            .gap(px(8.0))
            .h(px(18.6))
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_w_0()
                    .text_color(if waits { skin.tint } else { c.ink_2 })
                    .child(LongText::new("who", hero.who.clone()))
                    .children(source),
            )
            .children(end)
    }

    fn foot(&self, id: u64, hero: &Hero, cx: &mut Context<Self>) -> Div {
        let c = Look::get(cx).palette();
        let amount = hero.amount.clone().filter(|_| hero.settle.is_none());
        let line = small()
            .flex()
            .items_center()
            .gap(px(8.0))
            .h(px(18.0))
            .text_color(c.ink_2);
        let line = match amount {
            Some((amount, unit)) => line.child(
                div()
                    .debug_selector(|| "amount".into())
                    .flex()
                    .flex_1()
                    .min_w_0()
                    .gap(px(4.0))
                    .child(div().flex_none().child(amount))
                    .child(div().max_w(px(72.0)).child(LongText::new("unit", unit))),
            ),
            None => {
                let under = LongText::new("under", hero.under.clone());
                line.child(div().flex_1().min_w_0().child(under))
            }
        };
        match (hero.settle, &hero.spent) {
            (Some(label), _) => line.child(
                Button::new("settle", label)
                    .corner(7.0)
                    .h(px(22.0))
                    .px(px(10.0))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.store.update(cx, |store, cx| {
                            store.act(cx, |_, _, out| out.push(Command::SettleAgent(id)));
                        });
                    })),
            ),
            (None, Some(spent)) => line.child(
                div()
                    .debug_selector(|| "spent".into())
                    .flex_none()
                    .child(spent.clone()),
            ),
            (None, None) => line,
        }
    }
}

fn small() -> Div {
    div()
        .flex_none()
        .text_size(px(12.0))
        .line_height(gpui::relative(1.5))
        .font_weight(FontWeight::MEDIUM)
}

impl Title {
    fn fit(text: &str, wide: f32, alone: bool, window: &Window) -> (Self, SharedString) {
        let large = Self {
            size: 20.0,
            line: 28.0,
            most: 2,
            wide,
        };
        let lines = wrap(text, large.most, |line| large.holds(line, window));
        if lines.split('\n').all(|line| large.holds(line, window)) {
            return (large, lines);
        }
        let small = Self {
            size: 16.0,
            line: 22.4,
            most: if alone { 3 } else { 2 },
            wide,
        };
        let lines = wrap(text, small.most, |line| small.holds(line, window));
        (small, lines)
    }

    fn holds(self, line: &str, window: &Window) -> bool {
        let mut font = ui_font();
        font.weight = FontWeight::SEMIBOLD;
        let run = TextRun {
            len: line.len(),
            font,
            color: gpui::black(),
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let (line, size) = (SharedString::from(line.to_owned()), px(self.size));
        let line = window.text_system().shape_line(line, size, &[run], None);
        line.width() <= px(self.wide)
    }

    /// 整块按字号一起缩放 换行处不变
    fn draw(self, text: SharedString, pose: Pose) -> Turn {
        let k = face(pose.height) / self.size;
        Turn::new("stage", text, move |_, text| {
            let last = self.most - 1;
            let lines = text.split('\n').map(|line| line.to_owned()).enumerate();
            div()
                .debug_selector(|| "stage".into())
                // 缩放后取整 会差一点
                .w(px(self.wide * k + 1.0))
                .text_size(px(self.size * k))
                .line_height(px(self.line * k))
                .font_weight(FontWeight::SEMIBOLD)
                .whitespace_nowrap()
                .children(lines.map(|(i, line)| div().when(i == last, Div::truncate).child(line)))
        })
    }
}

impl Render for Panel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let now = cx.background_executor().now();
        let look = Look::get(cx);
        let c = look.palette();
        let store = self.store.read(cx);
        let (lang, ms) = (store.lang(), store.ms(cx));
        let all = &store.model.agents;
        let one = all.hero(ms).cloned();
        let some = one.is_some();
        self.full.aim(if some { FULL } else { 0.0 }, SWAP, now);
        if !self.full.settled() {
            window.request_animation_frame();
        }
        if let Some(one) = one {
            if self.hero != one.id {
                self.hero = one.id;
                self.denied = false;
            }
            let rows = others(all, &one, self.denied, lang);
            self.last = Some((one.clone(), self.hero(&one, cx), rows));
        } else if self.full.value() <= 0.0 {
            self.springs = None;
            self.last = None;
        }
        let (full, empty) = turn(&self.full);
        let page = div().relative().size_full().when(empty > 0.0, |el| {
            el.child(
                div()
                    .absolute()
                    .inset_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_color(c.ink_2)
                    .opacity(empty)
                    .child(s::agents_empty(lang)),
            )
        });
        let Some((one, hero, rows)) = self.last.clone() else {
            return page;
        };
        let count = rows.len();
        let steps = one.stages.len() > 1;
        let side = if count > 0 { STEPS.1 } else { STEPS.0 };
        let wide = if steps { BODY.0 - GAP - side } else { BODY.0 };
        let (title, text) = Title::fit(&hero.text, wide - PAD * 2.0, count == 0, window);
        let title_h = title.line * text.split('\n').count() as f32;
        let (tall, rest) = match count {
            0 => (ROW, 0.0),
            1 => (36.0, 36.0),
            _ => {
                let room = BODY.1 - REST - title_h - 4.0;
                let seen = (room / ROW).floor().clamp(1.0, count as f32);
                (ROW, seen * ROW)
            }
        };
        let gap = if count > 1 { 4.0 } else { 0.0 };

        let mut springs = self.settle(now, wide, title_h, rest + gap);
        let mut moving = false;
        for spring in [&mut springs.wide, &mut springs.title, &mut springs.rest] {
            spring.advance(now);
            moving |= !spring.settled();
        }
        if moving {
            window.request_animation_frame();
        }
        let (left, title_now, below) = (
            springs.wide.value(),
            springs.title.value(),
            springs.rest.value(),
        );
        self.springs = Some(springs);

        let skin = look.skin(tone::phase(one.phase));
        let bar = Pose {
            width: wide - PAD * 2.0,
            height: 6.0,
            round: 3.0,
        };
        let meter = Meter::new("bar", &one, bar).flow(hero.flow);
        let words = shared("stage", Pose::text(title.size), move |pose| {
            title.draw(text.clone(), pose)
        });
        let main = div()
            .debug_selector(|| "hero".into())
            .flex()
            .flex_col()
            .px(px(PAD))
            .child(self.head(&one, &hero, skin, cx))
            .child(div().h(px(title_now)).child(words))
            .child(
                div()
                    .flex()
                    .mt(px(12.6))
                    .mb(px(8.0))
                    .child(shared("bar", bar, move |pose| meter.clone().pose(pose)).stretch()),
            )
            .child(self.foot(one.id, &hero, cx));
        let list = (count > 0).then(|| {
            let list = list(one.id, rows, tall, cx.weak_entity());
            let view = Scroll::new(("agents-list", one.id)).row(ROW).h(px(rest));
            div()
                .pt(px(gap))
                .h(px(below))
                .overflow_hidden()
                .child(view.child(list))
        });
        let body = div()
            .flex()
            .items_center()
            .gap(px(GAP))
            .size_full()
            .opacity(full)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_none()
                    .w(px(left))
                    .child(main)
                    .children(list),
            )
            .children(steps.then(|| {
                div()
                    .flex_none()
                    .w(px(side))
                    .pr(px(PAD))
                    .child(Steps::new(&one, skin.tint))
            }));
        page.child(body)
            .when(!some, |el| el.child(div().absolute().inset_0().occlude()))
    }
}
