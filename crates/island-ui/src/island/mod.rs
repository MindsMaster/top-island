use std::cell::Cell;
use std::collections::VecDeque;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::prelude::*;
use gpui::{
    div, img, point, px, size, AnyElement, AnyView, App, Bounds, BoxShadow, Canvas, ClickEvent,
    Context, Div, Entity, EventEmitter, FocusHandle, FontWeight, Hsla, KeyDownEvent, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, ObjectFit, Pixels, Point, ScrollEvent, Size,
    Task as Job, Window,
};
use island_agents::hub::Phase;
use island_state::agents::Capsule;
use island_state::message::Section;
use island_state::model::{Alert, Nudge, Owner, View};
use island_state::planner::Kind;
use island_state::tone::TIMER;
use island_state::{Command, Mode, Page};

use crate::deck::{self, Wheel};
use crate::halo::HALO;
use crate::look::{date_text, hex, icon, time_text, ui_font, Look};
use crate::morph::{shared, Plate, Pose, Stagehand};
use crate::motion::{reduced, Fade, Feel, Spring, CLOSE, FULL, HOVER, OPEN, SWAP};
use crate::outline::{outline, Block, CAP_CORNER, DOCK, DROP};
use crate::pages::{self, cap, cap_text, CAP, PAGE, SETTLE, WIDEST};
use crate::rim::{rim, Sweep};
use crate::widgets::{Button, Glyph, IconButton, LongText, Tap};
use crate::{assets, strings as s, Store};

mod bar;
mod dock;
mod paint;
mod touch;
mod views;

pub const WINDOW: Size<f32> = Size {
    // 两侧留给投影与回弹
    width: WIDEST + 80.0,
    height: TOP + DROP + PAGE.1 + 42.0,
};

const TOP: f32 = 10.0;
const REST: f32 = 170.0;
const LIFT: f32 = CAP + 20.0;
/// 悬停条右端按钮区 不含右边距 4
const ENDS: f32 = 72.0;
const QUICK: f32 = REST + ENDS * 2.0;
const TAB: f32 = 40.0;
const INSET: f32 = 4.0;

const HOVER_DELAY: u64 = 100;
const PEEK_DELAY: u64 = 600;
const LEAVE_DELAY: u64 = 350;

const DRAG_SLOP: f32 = 5.0;
const DRAG_TRIGGER: f32 = 20.0;
const DRAG_UP: f32 = 32.0;
const SWIPE_TRIGGER: f32 = 40.0;
const SWIPE_FOLLOW: f32 = 0.35;

const PAGE_SHIFT: f32 = 48.0;
const KICK: (f32, f32) = (240.0, 40.0);
const EASE: Feel = Feel {
    duration: 0.2,
    bounce: 0.0,
};

/// 窗口内逻辑像素
#[derive(Debug, Clone, PartialEq)]
pub struct Hot {
    /// None 即整窗可点
    pub interactive: Option<Vec<Bounds<Pixels>>>,
    pub hover: Bounds<Pixels>,
    pub open: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Key {
    Alert,
    Page(Page),
    Status,
    Capsule(Owner),
    Clock,
}

struct Layer {
    id: u64,
    key: Key,
    /// 时钟 悬停条 提示条由岛自己画
    view: Option<AnyView>,
    x: Spring,
    shown: Fade,
    leaving: Option<Fade>,
}

impl Layer {
    fn fade(&self, now: Instant) -> f32 {
        let shown = self.shown.progress(now);
        match self.leaving {
            Some(fade) => shown * (1.0 - fade.progress(now)),
            None => shown,
        }
    }
}

struct Drag {
    start: Point<Pixels>,
    by: Point<f32>,
    moved: bool,
}

/// 依次为 收起 悬停 展开 等你 的投影
type Cast = [Spring; 4];

pub struct Island {
    store: Entity<Store>,
    stage: Stagehand,
    layers: Vec<Layer>,
    count: u64,
    mode: Mode,
    page: Page,
    /// 面板里的页 快滚时停下才换
    shown: Page,
    hovered: bool,
    tucked: bool,
    fullscreen: bool,
    peeking: bool,
    asking: Option<f32>,
    before: f32,
    quick: f32,
    returning: bool,
    alert: Option<Alert>,
    alerted: bool,
    raised: Instant,
    /// 停下后还要淡出
    ringing: String,
    nudged: Option<Nudge>,
    sweep: Option<(Sweep, Hsla)>,
    width: Spring,
    height: Spring,
    drop: Spring,
    swipe: Spring,
    cast: Cast,
    edge: Spring,
    edge_shown: Spring,
    row: Spring,
    mark: Spring,
    /// 内容换过 下次量到尺寸时用它
    feel: Option<Feel>,
    measured: Rc<Cell<(u64, Size<Pixels>)>>,
    wheel: Wheel,
    turned: Option<Instant>,
    settle: Option<Job<()>>,
    drag: Option<Drag>,
    /// 左键按着 含控件自己接走的
    pressed: bool,
    /// 开发者模式才记
    frames: VecDeque<Instant>,
    hot: Option<Hot>,
    timer: Option<Job<()>>,
    root: FocusHandle,
    tabs: [FocusHandle; 9],
}

impl std::fmt::Debug for Island {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Island")
            .field("mode", &self.mode)
            .finish_non_exhaustive()
    }
}

impl EventEmitter<Hot> for Island {}

impl Island {
    pub fn new(store: Entity<Store>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let now = cx.background_executor().now();
        cx.observe_in(&store, window, Self::refresh).detach();
        let root = cx.focus_handle();
        root.focus(window, cx);
        // 焦点元素消失后仍要收得到 Esc
        cx.on_focus_lost(window, |this, window, cx| this.root.focus(window, cx))
            .detach();
        let at = |v: f32| Spring::at(v, now);
        let mut this = Self {
            store,
            stage: Stagehand::default(),
            layers: vec![Layer {
                id: 0,
                key: Key::Clock,
                view: None,
                x: at(0.0),
                shown: Fade::new(now, 0, 1),
                leaving: None,
            }],
            count: 1,
            mode: Mode::Still,
            page: Page::Weather,
            shown: Page::Weather,
            hovered: false,
            tucked: false,
            fullscreen: false,
            peeking: false,
            asking: None,
            before: REST,
            quick: QUICK,
            returning: false,
            alert: None,
            alerted: false,
            raised: now,
            ringing: String::new(),
            nudged: None,
            sweep: None,
            width: at(REST),
            height: at(CAP),
            drop: at(0.0),
            swipe: at(0.0),
            cast: [at(FULL), at(0.0), at(0.0), at(0.0)],
            edge: at(24.0),
            edge_shown: at(0.0),
            row: at(0.0),
            mark: at(0.0),
            feel: None,
            measured: Rc::default(),
            wheel: Wheel::default(),
            turned: None,
            settle: None,
            drag: None,
            pressed: false,
            frames: VecDeque::new(),
            hot: None,
            timer: None,
            root,
            tabs: std::array::from_fn(|_| cx.focus_handle()),
        };
        this.refresh(this.store.clone(), window, cx);
        this
    }

    pub fn mode(&self) -> Mode {
        self.mode
    }

    pub fn page(&self) -> Page {
        self.page
    }

    pub fn shown(&self) -> Page {
        self.shown
    }

    pub fn hidden(&self) -> bool {
        self.away() && !self.alerted
    }

    fn away(&self) -> bool {
        (self.tucked || self.fullscreen) && !self.peeking
    }

    pub fn buried(&self, cx: &App) -> bool {
        self.fullscreen && self.hidden() && !self.store.read(cx).model.urgent()
    }

    pub fn hot(&self) -> Option<&Hot> {
        self.hot.as_ref()
    }

    pub fn moving(&self) -> bool {
        let springs = [&self.width, &self.height, &self.drop, &self.swipe];
        springs.iter().any(|s| !s.settled())
    }

    fn settled(&self, cx: &App) -> bool {
        let now = cx.background_executor().now();
        now.saturating_duration_since(self.raised) >= SETTLE
    }

    pub fn set_fullscreen(&mut self, on: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.fullscreen = on;
        if on {
            self.collapse(window, cx);
        }
        self.sync(window, cx);
    }

    pub fn reveal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.tucked = false;
        self.sync(window, cx);
    }

    pub fn set_hovered(&mut self, inside: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.hovered == inside {
            return;
        }
        self.hovered = inside;
        self.timer = None;
        self.store.update(cx, |store, cx| {
            store.act(cx, |model, now, _| {
                let now = now.timestamp().as_millisecond();
                model.notices.hover_popup(inside, now);
            });
        });
        if self.mode == Mode::Large {
            return;
        }
        if inside {
            let delay = if self.hidden() {
                PEEK_DELAY
            } else {
                HOVER_DELAY
            };
            self.later(delay, window, cx, |this, window, cx| {
                if this.drag.is_none() {
                    this.peeking = this.fullscreen;
                    this.tucked &= this.fullscreen;
                    this.mode = Mode::Quick;
                    this.sync(window, cx);
                }
            });
        } else if self.drag.is_none() {
            self.leave(window, cx);
        }
    }

    fn leave(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.mode = Mode::Still;
        if self.peeking {
            self.later(LEAVE_DELAY, window, cx, |this, window, cx| {
                this.peeking = false;
                this.sync(window, cx);
            });
        }
        self.sync(window, cx);
    }

    pub fn open(&mut self, page: Page, window: &mut Window, cx: &mut Context<Self>) {
        if self.hidden() {
            return;
        }
        self.timer = None;
        self.settle = None;
        let now = cx.background_executor().now();
        let slot = page.index() as f32 * TAB;
        if self.mode == Mode::Large {
            self.mark.aim(slot, HOVER, now);
        } else {
            self.mark.place(slot, now);
        }
        self.page = page;
        self.shown = page;
        self.mode = Mode::Large;
        self.sync(window, cx);
    }

    pub fn collapse(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.root.focus(window, cx);
        self.mode = Mode::Still;
        self.peeking = false;
        self.settle = None;
        self.timer = None;
        self.sync(window, cx);
    }

    pub fn outside(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.mode == Mode::Large {
            self.collapse(window, cx);
        }
    }

    fn later(
        &mut self,
        delay: u64,
        window: &mut Window,
        cx: &mut Context<Self>,
        then: impl FnOnce(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) {
        self.timer = Some(cx.spawn_in(window, async move |this, cx| {
            let wait = Duration::from_millis(delay);
            cx.background_executor().timer(wait).await;
            let _ = this.update_in(cx, then);
        }));
    }

    fn sync(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let view = View {
            mode: self.mode,
            hidden: self.away(),
            page: self.shown,
        };
        self.store.update(cx, |store, cx| {
            if store.model.view != view {
                store.act(cx, |model, _, _| model.view = view);
            }
        });
        self.refresh(self.store.clone(), window, cx);
    }

    fn refresh(&mut self, store: Entity<Store>, window: &mut Window, cx: &mut Context<Self>) {
        let now = cx.background_executor().now();
        let read = store.read(cx);
        let ms = read.ms(cx);
        let model = &read.model;
        let alert = model.alert().cloned();
        if let Some(ringing) = &model.alarms.ringing {
            self.ringing = ringing.text(read.lang());
        }
        if alert.is_some() && (!self.alerted || alert != self.alert) {
            self.raised = now;
        }
        if alert.is_some() != self.alerted {
            self.alerted = alert.is_some();
            if self.alerted {
                self.mode = Mode::Still;
                self.peeking &= self.hovered;
                self.alert = alert;
                return self.sync(window, cx);
            }
        }
        if alert.is_some() {
            self.alert = alert;
        }

        let owner = model.owner(ms);
        let key = if self.alerted {
            Key::Alert
        } else {
            match (self.mode, owner) {
                (Mode::Large, _) => Key::Page(self.shown),
                (Mode::Quick, Some(owner)) if model.holds(owner, ms) => Key::Capsule(owner),
                (Mode::Quick, _) => Key::Status,
                (Mode::Still, Some(owner)) => Key::Capsule(owner),
                (Mode::Still, None) => Key::Clock,
            }
        };
        let waiting = !self.alerted
            && match key {
                Key::Capsule(Owner::Agents) => model.agents.waiting().is_some(),
                Key::Page(Page::Agents) => {
                    let hero = model.agents.hero(ms);
                    hero.is_some_and(|s| s.phase == Phase::Waiting)
                }
                _ => false,
            };
        let urgent = model.urgent();
        let nudge = model.nudge(ms).filter(|_| self.mode != Mode::Large);
        let tone = model.tone(ms, read.now(cx).hour());
        let vivid = read.skin(tone).vivid;

        let hidden = self.hidden();
        if hidden {
            self.pressed = false;
            self.drop_drag(cx);
        }
        let last = self.live().key;
        let feel = match (matches!(last, Key::Page(_)), matches!(key, Key::Page(_))) {
            (false, true) => OPEN,
            (true, false) => CLOSE,
            _ if matches!(last, Key::Status) != matches!(key, Key::Status) => HOVER,
            _ => SWAP,
        };
        if key != last {
            self.change(key, feel, window, cx);
        }

        let drop = match (hidden, self.mode) {
            (true, _) => -LIFT,
            (_, Mode::Large) => DROP,
            _ => 0.0,
        };
        if self.drop.target() != drop {
            self.drop.aim(drop, feel, now);
        }
        let open = self.mode == Mode::Large;
        self.row.aim(
            if open { FULL } else { 0.0 },
            if open { SWAP } else { EASE },
            now,
        );
        let cast = match (hidden, waiting, self.mode) {
            (true, ..) => 4,
            (_, true, _) => 3,
            (.., Mode::Large) => 2,
            (.., Mode::Quick) => 1,
            _ => 0,
        };
        for (i, spring) in self.cast.iter_mut().enumerate() {
            spring.aim(if i == cast { FULL } else { 0.0 }, EASE, now);
        }
        let (edge, shown) = match (hidden, urgent, self.fullscreen) {
            (true, true, _) => (96.0, FULL),
            (true, false, full) => (56.0, if full { 0.0 } else { FULL }),
            _ => (24.0, 0.0),
        };
        self.edge.aim(edge, feel, now);
        self.edge_shown.aim(shown, EASE, now);

        if self.nudged != nudge {
            self.nudged = nudge;
            if nudge.is_some() {
                self.width.push(KICK.0, now);
                self.height.push(KICK.1, now);
            }
            if matches!(nudge, Some(Nudge::Done | Nudge::Alert)) && !reduced() {
                self.sweep = Some((Sweep::new(now), vivid));
            }
        }
        self.report(cx);
        cx.notify();
    }

    fn live(&self) -> &Layer {
        let live = self.layers.iter().rfind(|l| l.leaving.is_none());
        live.expect("总有一份内容在显示")
    }

    fn change(&mut self, key: Key, feel: Feel, window: &mut Window, cx: &mut Context<Self>) {
        let now = cx.background_executor().now();
        let last = self.live().key;
        if key == Key::Status && !(self.returning && self.moving()) {
            self.before = self.width.target().max(self.width.value().ceil());
        }
        self.returning = last == Key::Status;
        if key == Key::Status {
            self.asking = None;
            // 缩窄后鼠标仍在条内 不压按钮
            let middle = window.viewport_size().width / 2.0;
            let aside = f32::from(window.mouse_position().x - middle).abs();
            let wide = (aside + ENDS + INSET * 2.0) * 2.0;
            let most = (self.before + ENDS * 2.0).min(WIDEST);
            self.quick = wide.min(most).max(QUICK);
        }
        self.stage.shoot(feel);
        // 窗口藏着时不画 只能在这里清
        self.layers
            .retain(|l| l.leaving.is_none_or(|fade| fade.linear(now) < 1.0));
        let side = match (last, key) {
            (Key::Page(a), Key::Page(b)) if a.index() < b.index() => PAGE_SHIFT,
            (Key::Page(_), Key::Page(_)) => -PAGE_SHIFT,
            _ => 0.0,
        };
        for layer in self.layers.iter_mut().filter(|l| l.leaving.is_none()) {
            layer.x.shift(self.swipe.value());
            layer.x.aim(-side, feel, now);
            layer.leaving = Some(Fade::new(now, 0, 100));
        }
        self.swipe.place(0.0, now);
        let delay = match (last, key) {
            _ if side != 0.0 => 0,
            (_, Key::Page(_)) => 190,
            // 等接过来的同名元素先动
            (Key::Clock, Key::Status) | (Key::Status, Key::Clock) => 120,
            (Key::Page(page), Key::Capsule(owner)) if owner.page() == page => 120,
            _ => 20,
        };
        let view = match key {
            Key::Page(page) => Some(views::panel(page, &self.store, window, cx)),
            Key::Capsule(owner) => Some(views::capsule(owner, &self.store, window, cx)),
            _ => None,
        };
        let mut x = Spring::at(side, now);
        x.aim(0.0, feel, now);
        self.layers.push(Layer {
            id: self.count,
            key,
            view,
            x,
            shown: Fade::new(now, delay, 160),
            leaving: None,
        });
        self.count += 1;
        self.feel = Some(feel);
        if let Key::Page(_) = key {
            self.fit(size(px(PAGE.0), px(PAGE.1)), cx);
        }
    }

    fn fit(&mut self, natural: Size<Pixels>, cx: &mut Context<Self>) {
        let now = cx.background_executor().now();
        let feel = self.feel.take().unwrap_or(SWAP);
        let (width, height) = (natural.width.into(), natural.height.into());
        let (width, height) = (f32::ceil(width), f32::ceil(height));
        if (self.width.target(), self.height.target()) != (width, height) {
            self.width.aim(width, feel, now);
            self.height.aim(height, feel, now);
        }
        self.report(cx);
        cx.notify();
    }

    fn report(&mut self, cx: &mut Context<Self>) {
        let hot = self.regions(cx);
        if self.hot.as_ref() != Some(&hot) {
            self.hot = Some(hot.clone());
            cx.emit(hot);
        }
    }

    fn regions(&self, cx: &App) -> Hot {
        let centered = |width: f32, top: f32, bottom: f32| {
            Bounds::new(
                point(px((WINDOW.width - width) / 2.0), px(top)),
                size(px(width), px(bottom - top)),
            )
        };
        let open = self.mode == Mode::Large;
        let model = &self.store.read(cx).model;
        if self.hidden() {
            let tall = (model.settings.island.hidden_peek as f32).max(4.0);
            return Hot {
                interactive: Some(Vec::new()),
                hover: centered(self.edge.target(), 0.0, tall),
                open,
            };
        }
        let held = self.pressed || self.drag.is_some();
        let whole = held || model.alarms.ringing.is_some();
        let low = TOP + DROP + PAGE.1;
        let (parts, hover) = if open {
            let dock = centered(DOCK.0, TOP, TOP + DOCK.1);
            let panel = centered(PAGE.0, TOP + DROP, low);
            (vec![dock, panel], centered(PAGE.0, 0.0, low))
        } else {
            let width = self.width.target();
            let pill = centered(width, TOP, TOP + CAP);
            (vec![pill], centered(width, 0.0, TOP + CAP))
        };
        Hot {
            interactive: (!whole).then_some(parts),
            hover,
            open,
        }
    }

    fn settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.outside(window, cx);
        self.store.update(cx, |store, cx| {
            let ready = store.model.update_ready();
            store.open_settings(ready.then_some(Section::About), cx);
        });
    }
}
