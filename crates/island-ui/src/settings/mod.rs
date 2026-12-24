use std::time::{Duration, Instant};

use gpui::prelude::*;
use gpui::{
    div, px, AnyView, App, Context, Div, Entity, FocusHandle, KeyDownEvent, MouseButton, Role,
    SharedString, Task, Window,
};
use island_core::AppSettings;
use island_state::message::Section;
use island_state::{Command, Lang};

use crate::look::{ui_font, Look};
use crate::motion::{reduced, Fade, Feel, Spring, FULL, HOVER};
use crate::strings as s;
use crate::widgets::{mix, Glyph, IconButton, Scroll, SwitchRow, Tap};
use crate::Store;

mod about;
mod agents;
mod appearance;
mod diagnostics;
mod face;
mod general;
mod messages;
mod music;
#[cfg(feature = "headless")]
pub(crate) mod stage;
mod weather;

pub const SIZE: (f32, f32) = (480.0, 420.0);

const RADIUS: f32 = 24.0;
const PAD: f32 = 12.0;
const NAV: f32 = 124.0;
const ITEM: f32 = 36.0;
/// 滚动条与开关的间隙
const THUMB: f32 = 3.0;
const LEAVE: Feel = Feel {
    duration: 0.12,
    bounce: 0.0,
};
/// 刚得焦点时的抖动不算失焦
const GRACE: Duration = Duration::from_millis(500);

type Title = fn(Lang) -> &'static str;

/// 次序与 Section 一致
const SECTIONS: [(Section, &str, &str, Title); 8] = [
    (Section::General, "general", "gear", s::settings_general),
    (
        Section::Appearance,
        "appearance",
        "palette",
        s::settings_appearance,
    ),
    (Section::Weather, "weather", "weather", s::settings_weather),
    (Section::Music, "music", "music", s::settings_music),
    (Section::Agents, "agents", "agent", s::nav_agents),
    (
        Section::Messages,
        "messages",
        "message",
        s::settings_messages,
    ),
    (Section::Diagnostics, "diag", "tool", s::settings_diag),
    (Section::About, "about", "info", s::settings_about),
];

pub struct Settings {
    store: Entity<Store>,
    section: Section,
    page: AnyView,
    root: FocusHandle,
    turned: Instant,
    shown: Spring,
    grown: Spring,
    focused: Instant,
    /// 抖动期里失焦 到期没回来才关
    watch: Option<Task<()>>,
    leaving: Option<Task<()>>,
}

impl std::fmt::Debug for Settings {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Settings").finish_non_exhaustive()
    }
}

impl Settings {
    /// section 为空时回到上次那页
    pub fn new(
        store: Entity<Store>,
        section: Option<Section>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.observe(&store, |_, _, cx| cx.notify()).detach();
        cx.observe_window_activation(window, |this, window, cx| {
            let now = cx.background_executor().now();
            if window.is_window_active() {
                this.focused = now;
                this.watch = None;
                this.reveal(cx);
                return;
            }
            let rest = GRACE.saturating_sub(now.saturating_duration_since(this.focused));
            if rest.is_zero() {
                this.close(window, cx);
                return;
            }
            this.watch = Some(cx.spawn_in(window, async move |this, cx| {
                cx.background_executor().timer(rest).await;
                let _ = this.update_in(cx, Self::close);
            }));
        })
        .detach();
        let root = cx.focus_handle();
        root.focus(window, cx);
        // 焦点元素消失后仍要收得到 Esc
        cx.on_focus_lost(window, |this, window, cx| this.root.focus(window, cx))
            .detach();
        let section = section.unwrap_or(store.read(cx).model.setup.section);
        let now = cx.background_executor().now();
        let mut spring = Spring::at(0.0, now);
        spring.aim(FULL, HOVER, now);
        let mut this = Self {
            page: page(section, &store, cx),
            store,
            section,
            root,
            turned: now,
            shown: spring,
            grown: spring,
            focused: now,
            watch: None,
            leaving: None,
        };
        this.keep(cx);
        this
    }

    pub fn show(&mut self, section: Section, cx: &mut Context<Self>) {
        self.reveal(cx);
        if self.section != section {
            self.section = section;
            self.page = page(section, &self.store, cx);
            self.turned = cx.background_executor().now();
            self.keep(cx);
        }
        cx.notify();
    }

    fn entry(&self) -> (Section, &'static str, &'static str, Title) {
        SECTIONS[self.section as usize]
    }

    fn keep(&mut self, cx: &mut Context<Self>) {
        let section = self.section;
        self.store
            .update(cx, |store, _| store.model.setup.section = section);
    }

    fn reveal(&mut self, cx: &mut Context<Self>) {
        self.leaving = None;
        self.shown.aim(FULL, HOVER, cx.background_executor().now());
        cx.notify();
    }

    fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.leaving.is_some() {
            return;
        }
        self.root.focus(window, cx);
        self.shown.aim(0.0, LEAVE, cx.background_executor().now());
        self.leaving = Some(cx.spawn_in(window, async move |this, cx| {
            let wait = Duration::from_secs_f32(LEAVE.duration);
            cx.background_executor().timer(wait).await;
            let _ = this.update_in(cx, |_, window, _| window.remove_window());
        }));
        cx.notify();
    }

    fn nav(&self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let c = Look::get(cx).palette();
        let now = cx.background_executor().now();
        let store = self.store.read(cx);
        let (lang, ready) = (store.lang(), store.model.update_ready());
        let target = self.section as usize as f32 * ITEM;
        let mark = window.use_keyed_state("mark", cx, |_, _| Spring::at(target, now));
        let y = mark.update(cx, |mark, _| {
            mark.aim(target, HOVER, now);
            if !mark.settled() {
                window.request_animation_frame();
            }
            mark.value()
        });
        div()
            .absolute()
            .left(px(PAD))
            .top(px(PAD))
            .w(px(NAV))
            .flex()
            .flex_col()
            .child(
                div()
                    .absolute()
                    .top(px(y))
                    .w_full()
                    .h(px(ITEM))
                    .rounded(px(12.0))
                    .bg(c.surface_3),
            )
            .children(SECTIONS.map(|(section, id, glyph, title)| {
                let on = section == self.section;
                let clear = gpui::transparent_black();
                let hot = if on { clear } else { c.surface_2 };
                let name = SharedString::from(if on {
                    format!("{glyph}-on")
                } else {
                    glyph.into()
                });
                Tap::new(format!("nav-{id}"))
                    .fill(clear, hot, hot)
                    .round(12.0)
                    .role(Role::Tab)
                    .label(title(lang))
                    .flex()
                    .items_center()
                    .h(px(ITEM))
                    .pl(px(8.0))
                    .pr(px(12.0))
                    .draw(move |touch| {
                        let near = if on { 1.0 } else { touch.hot };
                        let ink = mix(c.ink_2, c.ink_1, near);
                        div()
                            .flex()
                            .flex_1()
                            .min_w_0()
                            .items_center()
                            .gap(px(8.0))
                            .text_color(ink)
                            .child(Glyph::new("glyph", name, 20.0, ink))
                            .child(div().flex_1().whitespace_nowrap().child(title(lang)))
                    })
                    .when(section == Section::About && ready, |el| {
                        el.child(
                            div()
                                .debug_selector(|| "update-dot".into())
                                .size(px(6.0))
                                .flex_none()
                                .rounded(px(3.0))
                                .bg(c.danger),
                        )
                    })
                    .on_click(cx.listener(move |this, _, _, cx| this.show(section, cx)))
            }))
    }

    fn header(&self, cx: &mut Context<Self>) -> Div {
        let lang = self.store.read(cx).lang();
        let (.., title) = self.entry();
        div()
            .debug_selector(|| "header".into())
            .absolute()
            .top_0()
            .left(px(PAD + NAV + PAD))
            .right_0()
            .h(px(PAD + 36.0))
            .pt(px(PAD))
            .pl(px(PAD))
            .pr(px(PAD))
            .flex()
            .items_center()
            .justify_between()
            .on_mouse_down(MouseButton::Left, |_, window, _| window.start_window_move())
            .child(big().child(title(lang)))
            .child(
                IconButton::new("close", "close", s::settings_close(lang))
                    .on_click(cx.listener(|this, _, window, cx| this.close(window, cx))),
            )
    }
}

fn page(section: Section, store: &Entity<Store>, cx: &mut App) -> AnyView {
    let store = store.clone();
    match section {
        Section::General => cx.new(|_| general::General(store)).into(),
        Section::Appearance => cx.new(|cx| appearance::Appearance::new(store, cx)).into(),
        Section::Weather => cx.new(|cx| weather::Weather::new(store, cx)).into(),
        Section::Music => cx.new(|cx| music::Music::new(store, cx)).into(),
        Section::Agents => cx.new(|cx| agents::Agents::new(store, cx)).into(),
        Section::Messages => cx.new(|cx| messages::Messages::new(store, cx)).into(),
        Section::Diagnostics => cx.new(|cx| diagnostics::Diagnostics::new(store, cx)).into(),
        Section::About => cx.new(|_| about::About(store)).into(),
    }
}

impl Render for Settings {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let look = Look::get(cx);
        let c = look.palette();
        let now = cx.background_executor().now();
        self.shown.advance(now);
        self.grown.advance(now);
        let turn = Fade::new(self.turned, 0, 160);
        let turn = if reduced() { 1.0 } else { turn.progress(now) };
        if !self.shown.settled() || !self.grown.settled() || turn < 1.0 {
            window.request_animation_frame();
        }
        let scale = 0.96 + 0.04 * self.grown.value() / FULL;
        let (width, height) = (SIZE.0 * scale, SIZE.1 * scale);
        let left = (SIZE.0 - width) / 2.0;
        let edge = div()
            .absolute()
            .inset_0()
            .rounded(px(RADIUS))
            .border_1()
            .border_color(c.line);
        let id = self.entry().1;
        let scroll = Scroll::new(format!("page-{id}"))
            .bar()
            .spill(PAD, PAD - THUMB)
            .size_full()
            .child(
                div()
                    .relative()
                    .top(px(3.0 * (1.0 - turn)))
                    .opacity(turn)
                    .w_full()
                    .pr(px(THUMB))
                    .pb(px(24.0))
                    .child(self.page.clone()),
            );
        let body = div()
            .absolute()
            .top_0()
            .left(px(-left))
            .w(px(SIZE.0))
            .h(px(SIZE.1))
            .child(self.nav(window, cx))
            .child(self.header(cx))
            .child(
                div()
                    .absolute()
                    .top(px(PAD + 36.0 + 8.0))
                    .bottom_0()
                    .left(px(PAD + NAV + PAD + PAD))
                    .right(px(PAD + PAD - THUMB))
                    .child(scroll),
            );
        div()
            .size_full()
            .relative()
            .track_focus(&self.root)
            .font(ui_font())
            .text_size(px(13.0))
            .text_color(c.ink_1)
            .line_height(gpui::relative(1.43))
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                if event.keystroke.key == "escape" {
                    this.close(window, cx);
                    cx.stop_propagation();
                }
            }))
            .child(
                div()
                    .debug_selector(|| "frame".into())
                    .absolute()
                    .top_0()
                    .left(px(left))
                    .w(px(width))
                    .h(px(height))
                    .rounded(px(RADIUS))
                    .overflow_hidden()
                    .opacity(self.shown.value() / FULL)
                    .bg(c.surface)
                    .child(body)
                    .child(edge)
                    .when(self.leaving.is_some(), |el| {
                        el.child(div().absolute().inset_0().occlude())
                    }),
            )
    }
}

fn change(store: &Entity<Store>, cx: &mut App, edit: impl FnOnce(&mut AppSettings)) {
    store.update(cx, |store, cx| {
        store.act(cx, |model, _, out| model.change(edit, out));
    });
}

fn send(store: &Entity<Store>, cx: &mut App, command: Command) {
    store.update(cx, |store, cx| {
        store.act(cx, |_, _, out| out.push(command));
    });
}

fn big() -> Div {
    div()
        .text_size(px(20.0))
        .line_height(gpui::relative(1.4))
        .font_weight(gpui::FontWeight::SEMIBOLD)
}

fn small(cx: &App) -> Div {
    div()
        .text_size(px(12.0))
        .line_height(gpui::relative(1.5))
        .font_weight(gpui::FontWeight::MEDIUM)
        .text_color(Look::get(cx).palette().ink_2)
}

fn heading(text: &'static str, cx: &App) -> Div {
    small(cx).mt(px(16.0)).child(text)
}

fn line() -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(8.0))
        .w_full()
        .min_h(px(40.0))
}

fn label(text: impl Into<SharedString>) -> Div {
    div().flex_1().min_w_0().child(text.into())
}

fn switch(
    id: &'static str,
    label: impl Into<SharedString>,
    store: &Entity<Store>,
    cx: &App,
    field: fn(&mut AppSettings) -> &mut bool,
) -> SwitchRow {
    let mut settings = store.read(cx).model.settings.clone();
    let store = store.clone();
    SwitchRow::new(id, label, *field(&mut settings)).on_change(move |on, _, cx| {
        let on = *on;
        change(&store, cx, |settings| *field(settings) = on);
    })
}
