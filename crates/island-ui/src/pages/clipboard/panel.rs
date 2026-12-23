use std::time::Duration;

use gpui::prelude::*;
use gpui::{
    div, px, App, ClickEvent, Context, Div, ElementId, Entity, Focusable, FontWeight, SharedString,
    Task, Window,
};
use island_state::clipboard::{Clipboard, Item, Kind};
use island_state::Command;

use crate::look::{icon, Look};
use crate::motion::{Spring, FULL, HOVER};
use crate::pages::when;
use crate::strings as s;
use crate::widgets::{
    field, reveal, row, Button, Glyph, IconButton, InputEvent, List, LongText, Scroll, TextButton,
    TextInput,
};
use crate::Store;

const COPIED: Duration = Duration::from_millis(1400);
const ROW: f32 = 36.0;
const LONGEST: usize = 300;

#[derive(Clone)]
struct Clip {
    id: SharedString,
    text: SharedString,
    kind: Kind,
    time: i64,
    pinned: bool,
    openable: bool,
    copyable: bool,
}

impl Clip {
    fn new(item: &Item, pinned: bool) -> Self {
        Self {
            id: item.id.clone().into(),
            text: line(&item.text).into(),
            kind: item.kind,
            time: item.time,
            pinned,
            openable: item.openable(),
            copyable: item.copyable(),
        }
    }
}

fn line(text: &str) -> String {
    let mut line = String::new();
    let mut count = 0;
    for word in text.split_whitespace() {
        if count > 0 {
            line.push(' ');
        }
        for c in word.chars() {
            if count == LONGEST {
                line.push('…');
                return line;
            }
            line.push(c);
            count += 1;
        }
    }
    line
}

pub struct Panel {
    store: Entity<Store>,
    search: Entity<TextInput>,
    clips: Vec<Clip>,
    copied: Option<(SharedString, Task<()>)>,
    /// 刚点过的不在鼠标下换位
    held: bool,
    hovered: bool,
    typed: bool,
    empty: Spring,
    missed: Spring,
}

impl Panel {
    pub fn new(store: Entity<Store>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        cx.observe(&store, |this, _, cx| {
            this.refresh(cx);
            cx.notify();
        })
        .detach();
        let search = cx.new(|cx| {
            let mut input = TextInput::new(cx).hint(s::clipboard_search);
            input.set_text(store.read(cx).model.clipboard.search.clone(), cx);
            input
        });
        cx.subscribe(&search, |this, input, event, cx| {
            if *event == InputEvent::Change {
                this.typed = true;
                let text = input.read(cx).text().to_string();
                this.store.update(cx, |store, cx| {
                    store.act(cx, |model, _, _| model.clipboard.search = text);
                });
            }
        })
        .detach();
        let focus = search.read(cx).focus_handle(cx);
        cx.on_focus(&focus, window, |this, _, cx| {
            this.typed = true;
            cx.notify();
        })
        .detach();
        let now = cx.background_executor().now();
        let mut this = Self {
            store,
            search,
            clips: Vec::new(),
            copied: None,
            held: false,
            hovered: false,
            typed: false,
            empty: Spring::at(0.0, now),
            missed: Spring::at(0.0, now),
        };
        this.refresh(cx);
        let (empty, missed) = this.blank(cx);
        this.empty.place(empty, now);
        this.missed.place(missed, now);
        this
    }

    fn refresh(&mut self, cx: &mut Context<Self>) {
        let clipboard = &self.store.read(cx).model.clipboard;
        let listed = clipboard.listed().into_iter();
        let mut clips: Vec<_> = listed
            .map(|item| Clip::new(item, clipboard.is_pinned(&item.id)))
            .collect();
        let before = |clip: &Clip| {
            let same = |old: &Clip| old.id == clip.id && old.pinned == clip.pinned;
            self.clips.iter().position(same)
        };
        self.held &= clips.len() == self.clips.len() && clips.iter().all(|c| before(c).is_some());
        if self.held {
            clips.sort_by_key(before);
        }
        self.clips = clips;
    }

    fn release(&mut self, cx: &mut Context<Self>) {
        if self.held && !self.hovered && self.copied.is_none() {
            self.held = false;
            self.refresh(cx);
        }
        cx.notify();
    }

    fn blank(&self, cx: &Context<Self>) -> (f32, f32) {
        let empty = self.store.read(cx).model.clipboard.history.is_empty();
        let shown = |on: bool| if on { FULL } else { 0.0 };
        (shown(empty), shown(!empty && self.clips.is_empty()))
    }

    fn copy(&mut self, id: SharedString, cx: &mut Context<Self>) {
        self.held = true;
        self.store.update(cx, |store, cx| {
            store.act(cx, |model, now, out| {
                let now = now.timestamp().as_millisecond();
                model.clipboard.copy(&id, now, out);
            });
        });
        let wait = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(COPIED).await;
            let _ = this.update(cx, |this, cx| {
                this.copied = None;
                this.release(cx);
            });
        });
        self.copied = Some((id, wait));
        cx.notify();
    }

    fn open(&self, id: &str, cx: &mut Context<Self>) {
        self.store.update(cx, |store, cx| {
            store.act(cx, |model, _, out| {
                let history = &model.clipboard.history;
                out.extend(history.iter().find(|h| h.id == id).map(Item::open));
            });
        });
    }

    fn head(&mut self, look: Look, cx: &mut Context<Self>) -> Div {
        let store = self.store.read(cx);
        let recording = store.model.settings.diagnostics.clipboard_poll;
        let searching = !store.model.clipboard.search.is_empty();
        let read = IconButton::new("read", "refresh", s::clipboard_refresh(look.lang))
            .size(32.0, 16.0)
            .on_click(fetch(&self.store));
        let clear = TextButton::new("clear", s::clipboard_clear(look.lang)).on_click(cx.listener(
            |this, _, _, cx| {
                this.store.update(cx, |store, cx| {
                    store.act(cx, |model, _, out| model.clipboard.clear(out));
                });
            },
        ));
        let search = field("search", 16.0, &self.search, cx)
            .flex_1()
            .when(!recording, |el| el.child(read))
            .when(std::mem::take(&mut self.typed), |el| el.child(reveal()));
        let half = || div().flex().flex_1().min_w_0().justify_end().items_center();
        div()
            .relative()
            .flex()
            .flex_none()
            .gap(px(8.0))
            .h(px(ROW))
            .child(half().child(search))
            .child(half().when(!searching, |el| el.child(clear)))
    }

    fn list(&self, look: Look, cx: &mut Context<Self>) -> List<Clip> {
        let c = look.palette();
        let now = self.store.read(cx).now(cx);
        let copied = self.copied.as_ref().map(|(id, _)| id.clone());
        let me = cx.entity();
        List::new(
            "clips",
            self.clips.clone(),
            |clip| ElementId::from(clip.id.clone()),
            move |clip, _, cx| {
                let id = ElementId::from(SharedString::from(format!("clip-{}", clip.id)));
                let part = |name: &'static str| ElementId::from((id.clone(), name));
                let lead = if clip.pinned {
                    "pinned-on"
                } else {
                    clip.kind.icon()
                };
                let lead = Glyph::new(part("kind"), lead, 16.0, c.ink_3);
                let text = LongText::new(part("text"), clip.text.clone());
                let end = if copied.as_ref() == Some(&clip.id) {
                    End::Copied
                } else {
                    End::Time(when(clip.time, &now, look.lang), buttons(clip, look, &me))
                };
                let (me, target) = (me.clone(), clip.id.clone());
                row(id.clone(), cx)
                    .label(clip.text.clone())
                    .draw(move |touch| {
                        div()
                            .relative()
                            .flex()
                            .flex_1()
                            .min_w_0()
                            .items_center()
                            .gap(px(8.0))
                            .child(lead)
                            .child(div().flex_1().min_w_0().child(text.play(touch.hovered)))
                            .child(end.draw(touch.hovered, look))
                    })
                    .when(clip.copyable, |el| {
                        el.on_click(move |_, _, cx| {
                            me.update(cx, |this, cx| this.copy(target.clone(), cx));
                        })
                    })
            },
        )
        .columns(2)
    }
}

enum End {
    Copied,
    Time(SharedString, Vec<IconButton>),
}

impl End {
    fn draw(self, hovered: bool, look: Look) -> Div {
        let c = look.palette();
        let end = div().flex().flex_none().items_center();
        match self {
            Self::Copied => end
                .debug_selector(|| "copied".into())
                .gap(px(4.0))
                .text_size(px(12.0))
                .child(icon("check", 14.0, c.ink_1))
                .child(s::clipboard_copied(look.lang)),
            Self::Time(_, buttons) if hovered => {
                let buttons = buttons.into_iter();
                end.gap(px(-4.0)).mr(px(-8.0)).children(buttons)
            }
            Self::Time(time, _) => end
                .text_size(px(12.0))
                .font_weight(FontWeight::MEDIUM)
                .text_color(c.ink_2)
                .child(time),
        }
    }
}

fn buttons(clip: &Clip, look: Look, me: &Entity<Panel>) -> Vec<IconButton> {
    let button = |name: &str, glyph: &'static str, label: &'static str| {
        let id = SharedString::from(format!("{name}-{}", clip.id));
        IconButton::new(id, glyph, label).size(32.0, 16.0)
    };
    let (panel, id) = (me.clone(), clip.id.clone());
    let label = if clip.kind == Kind::Email {
        s::clipboard_compose(look.lang)
    } else {
        s::clipboard_open(look.lang)
    };
    let open = button("open", "open", label)
        .on_click(move |_, _, cx| panel.update(cx, |this, cx| this.open(&id, cx)));
    let edit = |then: fn(&mut Clipboard, &str, &mut Vec<Command>)| {
        let (panel, id) = (me.clone(), clip.id.clone());
        move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
            let store = panel.read(cx).store.clone();
            store.update(cx, |store, cx| {
                store.act(cx, |model, _, out| then(&mut model.clipboard, &id, out));
            });
        }
    };
    let label = if clip.pinned {
        s::clipboard_unpin(look.lang)
    } else {
        s::clipboard_pin(look.lang)
    };
    let pin =
        button("pin", "pin", label).on_click(edit(|clips, id, out| clips.toggle_pin(id, out)));
    let delete = button("delete", "close", s::clipboard_delete(look.lang))
        .on_click(edit(|clips, id, out| clips.remove(id, out)));
    let mut all = vec![pin, delete];
    if clip.openable {
        all.insert(0, open);
    }
    all
}

fn fetch(store: &Entity<Store>) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
    let store = store.clone();
    move |_, _, cx| {
        store.update(cx, |store, cx| {
            store.act(cx, |_, _, out| out.push(Command::ReadClipboard));
        });
    }
}

impl Render for Panel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let look = Look::get(cx);
        let c = look.palette();
        let now = cx.background_executor().now();
        let (empty, missed) = self.blank(cx);
        let mut moving = false;
        for (spring, target) in [(&mut self.empty, empty), (&mut self.missed, missed)] {
            spring.aim(target, HOVER, now);
            moving |= !spring.settled();
        }
        if moving {
            window.request_animation_frame();
        }
        let (bare, lost) = (self.empty.value() / FULL, self.missed.value() / FULL);
        let recording = self
            .store
            .read(cx)
            .model
            .settings
            .diagnostics
            .clipboard_poll;
        let note = |shown: f32| {
            div()
                .absolute()
                .left_0()
                .right_0()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(12.0))
                .text_color(c.ink_2)
                .opacity(shown * 2.0 - 1.0)
        };
        let list = Scroll::new("clipboard")
            .size_full()
            .opacity(1.0 - bare)
            .child(self.head(look, cx))
            .child(self.list(look, cx));
        div()
            .id("clipboard-page")
            .relative()
            .size_full()
            .on_hover(cx.listener(|this, inside, _, cx| {
                this.hovered = *inside;
                this.release(cx);
            }))
            .when(bare < 1.0, |el| el.child(list))
            .when(lost > 0.0, |el| {
                let text = s::clipboard_no_match(look.lang);
                el.child(note(lost).top(px(ROW)).h(px(ROW)).child(text))
            })
            .when(bare > 0.0, |el| {
                let button = Button::new("read-first", s::clipboard_refresh(look.lang))
                    .on_click(fetch(&self.store));
                el.child(
                    note(bare)
                        .inset_0()
                        .when(empty > 0.0, |el| el.occlude())
                        .child(s::clipboard_empty(look.lang))
                        .when(!recording && empty > 0.0, |el| el.child(button)),
                )
            })
    }
}
