use super::paint::shape;
use super::*;

const GEAR: usize = Page::ALL.len();

fn page_icon(page: Page) -> &'static str {
    match page {
        Page::Weather => "weather",
        Page::Music => "music",
        Page::Agents => "agent",
        Page::Tasks => "tasks",
        Page::Calendar => "calendar",
        Page::Alarm => "alarm",
        Page::Clipboard => "clipboard",
        Page::Messages => "message",
    }
}

fn page_title(page: Page, look: Look) -> &'static str {
    match page {
        Page::Weather => s::nav_weather(look.lang),
        Page::Music => s::nav_music(look.lang),
        Page::Agents => s::nav_agents(look.lang),
        Page::Tasks => s::nav_tasks(look.lang),
        Page::Calendar => s::nav_calendar(look.lang),
        Page::Alarm => s::nav_alarm(look.lang),
        Page::Clipboard => s::nav_clipboard(look.lang),
        Page::Messages => s::nav_messages(look.lang),
    }
}

pub(super) fn badge(fill: Hsla, ring: Hsla) -> Div {
    div()
        .absolute()
        .top(px(2.0))
        .right(px(5.0))
        .size(px(11.0))
        .rounded(px(5.5))
        .border_2()
        .border_color(ring)
        .bg(fill)
}

impl Island {
    pub(super) fn turn(&mut self, by: i32, window: &mut Window, cx: &mut Context<Self>) {
        let last = Page::ALL.len() as i32 - 1;
        let to = (self.page.index() as i32 + by).clamp(0, last);
        let page = Page::ALL[to as usize];
        if page == self.page {
            return;
        }
        let now = cx.background_executor().now();
        let rolling = self
            .turned
            .is_some_and(|at| now.saturating_duration_since(at) < deck::SETTLE);
        self.turned = Some(now);
        self.page = page;
        self.mark.aim(page.index() as f32 * TAB, HOVER, now);
        if !rolling {
            self.shown = page;
            self.settle = None;
            self.sync(window, cx);
            return;
        }
        self.settle = Some(cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(deck::SETTLE).await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.shown = this.page;
                this.sync(window, cx);
            });
        }));
        cx.notify();
    }

    pub(super) fn scroll(
        &mut self,
        event: &ScrollEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.mode != Mode::Large {
            return;
        }
        let by = deck::notches(event.delta);
        let now = cx.background_executor().now();
        let notches = if by.x.abs() > by.y.abs() {
            -by.x
        } else {
            -by.y
        };
        let by = self.wheel.turn(notches, now);
        if by != 0 {
            self.turn(by, window, cx);
        }
    }

    pub(super) fn dock_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let by = match event.keystroke.key.as_str() {
            "right" => 1,
            "left" => Page::ALL.len() - 1,
            _ => return,
        };
        let page = Page::ALL[(self.page.index() + by) % Page::ALL.len()];
        self.open(page, window, cx);
        self.tabs[page.index()].focus(window, cx);
        cx.stop_propagation();
    }

    pub(super) fn render_dock(
        &self,
        block: Block,
        look: Look,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let c = look.palette();
        let store = self.store.read(cx);
        let (ms, ready) = (store.ms(cx), store.model.update_ready());
        let live = self.mode == Mode::Large;
        let tab = |i: usize, id: &'static str, title: &'static str, on: bool| {
            Tap::new(("tab", i))
                .label(title)
                .round(10.0)
                .focus(&self.tabs[i])
                .when(!on && i != GEAR, Tap::skip)
                .when(!on, |el| {
                    el.fill(gpui::transparent_black(), c.surface_2, c.surface_3)
                })
                .flex()
                .items_center()
                .justify_center()
                .w(px(TAB))
                .h(px(32.0))
                .draw(move |touch| {
                    let ink = if on || touch.hovered {
                        c.ink_1
                    } else {
                        c.ink_2
                    };
                    let name = if on { format!("{id}-on") } else { id.into() };
                    Glyph::new(("tab-icon", i), name, 20.0, ink)
                })
        };
        let tabs = Page::ALL.map(|page| {
            let (i, on) = (page.index(), page == self.page);
            let dot = store.model.running(page, ms).map(|tone| {
                div()
                    .absolute()
                    .left(px(18.0))
                    .bottom(px(1.0))
                    .size(px(4.0))
                    .rounded(px(2.0))
                    .bg(store.skin(tone).vivid)
            });
            let unseen = page == Page::Messages && store.model.notices.unseen;
            let ring = if on { c.surface_3 } else { c.surface };
            div()
                .debug_selector(|| format!("dock-{}", page_icon(page)))
                .child(
                    tab(i, page_icon(page), page_title(page, look), on)
                        .children(dot)
                        .children(unseen.then(|| badge(c.danger, ring)))
                        .when(live, |el| {
                            el.on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                                // 点开胶囊的连击不能落到导航上
                                if event.click_count() < 2 {
                                    this.open(page, window, cx);
                                }
                            }))
                        }),
                )
        });
        let gear = tab(GEAR, "gear", s::open_settings(look.lang), false)
            .children(ready.then(|| badge(c.danger, c.surface)))
            .when(live, |el| {
                el.on_click(cx.listener(|this, event: &ClickEvent, window, cx| {
                    if event.click_count() < 2 {
                        this.settings(window, cx);
                    }
                }))
            });
        let row = div()
            .absolute()
            .top(px(4.0))
            .left(px((block.width - TAB * 9.0) / 2.0 - INSET))
            .flex()
            .opacity(self.row.value() / FULL)
            .on_key_down(cx.listener(Self::dock_key))
            .child(
                div()
                    .absolute()
                    .left(px(self.mark.value()))
                    .w(px(TAB))
                    .h(px(32.0))
                    .rounded(px(10.0))
                    .bg(c.surface_3),
            )
            .children(tabs)
            .child(gear);
        shape(block, TOP)
            .id("dock")
            .debug_selector(|| "dock".into())
            .bg(c.surface)
            .on_scroll(cx.listener(Self::scroll))
            // 裁到圆角以内 免得方块露出来
            .child(
                div()
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .left(px(INSET))
                    .right(px(INSET))
                    .overflow_hidden()
                    .child(row),
            )
            .into_any_element()
    }
}
