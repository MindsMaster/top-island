use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::prelude::*;
use gpui::{div, px, Context, Div, Entity, FontWeight, Hsla, Task, Window};
use island_core::MusicAction;
use island_state::music::{format_time, Music};
use island_state::{Command, Page};

use super::ease::Ease;
use super::lyrics::Lyrics;
use super::verse::{Verse, SIZE};
use super::{cover, LYRIC};
use crate::look::{Look, Palette};
use crate::morph::{shared, Pose};
use crate::motion::{Fade, Spring, EASE, FULL, SWAP};
use crate::pages::{turn, BODY};
use crate::widgets::{mix, Digits, IconButton, LongText, Slider};
use crate::{strings as s, Store};

/// 进度条约这么多个半像素
const STEPS: i64 = 190;
/// 12 号数字与冒号的宽
const DIGIT: f32 = 7.75;
const COLON: f32 = 3.5;

pub struct Panel {
    store: Entity<Store>,
    lyrics: Lyrics,
    tint: Tint,
    /// 换歌或歌词到了重新淡入
    shown: Option<Fade>,
    /// 停播后留着 离场时还要画
    song: Option<Song>,
    full: Spring,
    held: Rc<Cell<bool>>,
    tick: Option<Task<()>>,
}

struct Song {
    track: String,
    artist: String,
    sung: bool,
    at: i64,
    end: i64,
    playing: bool,
    seekable: bool,
}

impl Song {
    fn new(music: &Music, ms: i64) -> Self {
        Self {
            track: music.track.clone(),
            artist: music.artist.clone(),
            sung: !music.lyrics.is_empty(),
            at: music.position(ms),
            end: music.duration,
            playing: music.playing,
            seekable: music.seekable(),
        }
    }

    fn same(&self, other: &Self) -> bool {
        (&self.track, &self.artist, self.sung) == (&other.track, &other.artist, other.sung)
    }
}

struct Tint {
    from: Hsla,
    to: Hsla,
    t: Ease,
}

impl Tint {
    fn value(&self, now: Instant) -> Hsla {
        mix(self.from, self.to, self.t.value(now))
    }

    fn aim(&mut self, to: Hsla, now: Instant) {
        if self.to != to {
            self.from = self.value(now);
            self.to = to;
            self.t = Ease::at(0.0, 400.0, EASE, now);
            self.t.aim(1.0, now);
        }
    }
}

impl Panel {
    pub fn new(store: Entity<Store>, _: &mut Window, cx: &mut Context<Self>) -> Self {
        cx.observe(&store, |this, store, cx| {
            let music = &store.read(cx).model.music;
            // 换歌会清掉 scrub
            this.held.set(this.held.get() && music.scrubbing());
            if music.scrubbing() && !music.seekable() {
                store.update(cx, |store, cx| {
                    store.act(cx, |model, _, _| model.music.drop_scrub());
                });
            }
            cx.notify();
        })
        .detach();
        // 拖到一半被收起
        cx.on_release(|this, cx| {
            this.store.update(cx, |store, cx| {
                if store.model.music.scrubbing() {
                    store.act(cx, |model, _, _| model.music.drop_scrub());
                }
            });
        })
        .detach();
        let now = cx.background_executor().now();
        let tint = store.read(cx).page_skin(Page::Music, cx).tint;
        let loaded = store.read(cx).model.music.loaded;
        Self {
            store,
            lyrics: Lyrics::new(now),
            tint: Tint {
                from: tint,
                to: tint,
                t: Ease::at(1.0, 400.0, EASE, now),
            },
            shown: None,
            song: None,
            full: Spring::at(if loaded { FULL } else { 0.0 }, now),
            held: Rc::default(),
            tick: None,
        }
    }

    /// 面板外的光晕跟着淡
    pub fn shown(&self) -> f32 {
        turn(&self.full).0
    }

    /// 剩余秒数或进度条变了才重画
    fn wait(&mut self, ms: i64, cx: &mut Context<Self>) {
        let music = &self.store.read(cx).model.music;
        let at = music.position(ms);
        let speed = music.position(ms + 1000) - at;
        self.tick = None;
        if speed > 0 && music.has_timeline() {
            let second = (music.duration - at) % 1000 + 1;
            let step = (music.duration / STEPS).max(100);
            let wait = (second.min(step) * 1000 / speed).max(16) as u64;
            self.tick = Some(cx.spawn(async move |this, cx| {
                cx.background_executor()
                    .timer(Duration::from_millis(wait))
                    .await;
                let _ = this.update(cx, |_, cx| cx.notify());
            }));
        }
    }

    fn controls(&self, song: &Song, tint: Hsla, c: Palette, cx: &mut Context<Self>) -> Div {
        let lang = self.store.read(cx).lang();
        let (at, end) = (song.at, song.end);
        let send = |action: MusicAction| {
            let store = self.store.clone();
            move |_: &gpui::ClickEvent, _: &mut Window, cx: &mut gpui::App| {
                store.update(cx, |store, cx| {
                    store.act(cx, |_, _, out| out.push(Command::Music(action)));
                });
            }
        };
        let (icon, label) = if song.playing {
            ("pause-on", s::music_pause(lang))
        } else {
            ("play-on", s::music_play(lang))
        };
        let room = (format_time(end).len() - 1) as f32 * DIGIT + COLON;
        let toggle = self.store.clone();
        let bar = Slider::new("progress", at as f32, 0.0..=end as f32)
            .step(1000.0)
            .tint(tint)
            .held(&self.held);
        let bar = if song.seekable {
            let (drag, drop) = (self.store.clone(), self.store.clone());
            let back = self.store.clone();
            bar.on_drag(move |at, _, cx| {
                drag.update(cx, |store, cx| {
                    store.act(cx, |model, _, _| model.music.scrub(*at as i64));
                });
            })
            .on_change(move |at, _, cx| {
                drop.update(cx, |store, cx| {
                    store.act(cx, |model, now, out| {
                        let ms = now.timestamp().as_millisecond();
                        model.music.seek(*at as i64, ms, out);
                    });
                });
            })
            .on_cancel(move |(), _, cx| {
                back.update(cx, |store, cx| {
                    store.act(cx, |model, _, _| model.music.drop_scrub());
                });
            })
        } else {
            bar
        };
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(4.0))
            .ml(px(-8.0))
            .child(
                IconButton::new("prev", "prev-on", s::music_prev(lang))
                    .on_click(send(MusicAction::Prev)),
            )
            .child(
                IconButton::new("play", icon, label)
                    .size(32.0, 24.0)
                    .on_click(move |_, _, cx| {
                        toggle.update(cx, |store, cx| {
                            store.act(cx, |model, now, out| {
                                model.music.toggle(now.timestamp().as_millisecond(), out);
                            });
                        });
                    }),
            )
            .child(
                IconButton::new("next", "next-on", s::music_next(lang))
                    .on_click(send(MusicAction::Next)),
            )
            .when(end > 0, |el| {
                el.child(div().flex().flex_1().min_w_0().mx(px(8.0)).child(bar))
                    .child(
                        div()
                            .debug_selector(|| "left".into())
                            .flex()
                            .flex_none()
                            .justify_end()
                            .w(px(room))
                            .text_size(px(12.0))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(c.ink_2)
                            .child(Digits::new(format_time(end - at))),
                    )
            })
    }
}

impl Render for Panel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let now = cx.background_executor().now();
        let c = Look::get(cx).palette();
        let read = self.store.read(cx);
        let (lang, ms) = (read.lang(), read.ms(cx));
        let music = &read.model.music;
        self.full
            .aim(if music.loaded { FULL } else { 0.0 }, SWAP, now);
        if !self.full.settled() {
            window.request_animation_frame();
        }
        if music.loaded {
            self.tint.aim(read.page_skin(Page::Music, cx).tint, now);
            self.lyrics.sync(&music.lyrics, music.line(ms), now, window);
            let song = Song::new(music, ms);
            if self.song.as_ref().is_none_or(|old| !old.same(&song)) {
                self.shown = self.song.is_some().then(|| Fade::new(now, 0, 160));
            }
            self.song = Some(song);
        }
        let (full, empty) = turn(&self.full);
        let page = div().relative().w(px(BODY.0)).h(px(BODY.1));
        let page = page.when(empty > 0.0, |el| {
            el.child(
                div()
                    .absolute()
                    .inset_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_color(c.ink_2)
                    .opacity(empty)
                    .child(s::music_not_playing(lang)),
            )
        });
        if full <= 0.0 && !music.loaded {
            self.tick = None;
            self.song = None;
        }
        let Some(song) = &self.song else {
            return page;
        };
        let shown = self.shown.map_or(1.0, |fade| fade.progress(now));
        let tint = self.tint.value(now);
        let cover = cover(read.cover.as_ref(), Pose::square(184.0, 12.0), c, window);

        let words = if song.sung {
            div()
                .flex()
                .flex_col()
                .flex_1()
                .justify_between()
                .pb(px(2.7))
                .child(
                    div()
                        .debug_selector(|| "track".into())
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(
                            LongText::new("track", song.track.clone())
                                .tail(song.artist.clone(), c.ink_2),
                        ),
                )
                .child(self.lyrics.draw(tint, c, now))
        } else {
            let name = Verse::new(&song.track, window);
            div()
                .flex()
                .flex_col()
                .flex_1()
                .justify_center()
                .child(
                    div()
                        .flex()
                        .child(shared(LYRIC, Pose::text(SIZE), move |pose| {
                            div().debug_selector(|| "lyric".into()).child(name.draw(
                                pose.height,
                                c.ink_1,
                                vec![1.0; 2],
                            ))
                        })),
                )
                .child(
                    div()
                        .text_color(c.ink_2)
                        .child(LongText::new("artist", song.artist.clone())),
                )
        };

        if shown < 1.0 || self.lyrics.moving(now) || !self.tint.t.done(now) {
            window.request_animation_frame();
        }
        let controls = self.controls(song, tint, c, cx);
        let loaded = self.store.read(cx).model.music.loaded;
        self.wait(ms, cx);
        page.child(
            div()
                .flex()
                .gap(px(24.0))
                .size_full()
                .opacity(full)
                .child(cover)
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_w_0()
                        .pr(px(12.0))
                        .child(words.min_w_0().opacity(shown))
                        .child(controls),
                ),
        )
        .when(!loaded, |el| el.child(div().absolute().inset_0().occlude()))
    }
}
