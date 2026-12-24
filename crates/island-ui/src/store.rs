use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::{App, Context, EventEmitter, Task};
use island_core::settings::Theme;
use island_core::AppSettings;
use island_state::message::Section;
use island_state::notices::Notice;
use island_state::tone::Tone;
use island_state::{Command, Event, Lang, Model, Mono, Now, Page};
use jiff::ZonedDateTime;
use serde_json::Value;

use crate::art::{self, Avatar, Cover};
use crate::look::{Look, Skin};

/// 长过音乐页变空的淡出
const PARTING: Duration = Duration::from_millis(600);

/// 测试里假定已开机的时长
const UPTIME: Duration = Duration::from_secs(86_400);

/// 测试里时间跟着虚拟时钟走
#[derive(Debug, Clone)]
pub enum Clock {
    /// 开机至今 前者含睡眠 后者不含
    System(fn() -> (Duration, Duration)),
    Fixed(ZonedDateTime, Instant),
}

impl Clock {
    fn now(&self, cx: &App) -> Now {
        let (wall, (total, awake)) = match self {
            Self::System(uptime) => (ZonedDateTime::now(), uptime()),
            Self::Fixed(start, at) => {
                let passed = cx
                    .background_executor()
                    .now()
                    .saturating_duration_since(*at);
                let gone = jiff::SignedDuration::try_from(passed).unwrap_or_default();
                let uptime = UPTIME + passed;
                (start.saturating_add(gone), (uptime, uptime))
            }
        };
        Now {
            wall,
            mono: Mono(total.as_millis() as i64),
            awake,
        }
    }
}

/// 改动一律走 act
pub struct Store {
    pub model: Model,
    pub cover: Option<Cover>,
    /// 停播后封面留到淡完
    parting: Option<Task<()>>,
    /// 内容换过 双击的第二下不算
    pub fresh: bool,
    clock: Clock,
    /// 系统是否浅色
    light: bool,
    avatars: HashMap<String, Option<Avatar>>,
    timer: Option<Task<()>>,
    look: Look,
}

impl std::fmt::Debug for Store {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Store").finish_non_exhaustive()
    }
}

impl EventEmitter<Command> for Store {}

impl Store {
    pub fn new(
        settings: AppSettings,
        saved: impl Fn(&str) -> Option<Value>,
        system: Lang,
        light: bool,
        clock: Clock,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut out = Vec::new();
        let now = clock.now(cx).mono;
        let model = Model::load(settings, saved, system, now, &mut out);
        let look = pick(&model, light);
        cx.set_global(look);
        let mut this = Self {
            model,
            cover: None,
            parting: None,
            fresh: false,
            clock,
            light,
            avatars: HashMap::new(),
            timer: None,
            look,
        };
        let me = cx.weak_entity();
        // 等订阅的人就位
        cx.defer(move |cx| {
            let _ = me.update(cx, |_, cx| {
                for command in out {
                    cx.emit(command);
                }
            });
        });
        this.schedule(cx);
        this
    }

    pub fn now(&self, cx: &App) -> Now {
        self.clock.now(cx)
    }

    pub fn ms(&self, cx: &App) -> i64 {
        self.now(cx).ms()
    }

    pub fn lang(&self) -> Lang {
        self.model.lang()
    }

    pub fn act<R>(
        &mut self,
        cx: &mut Context<Self>,
        then: impl FnOnce(&mut Model, &Now, &mut Vec<Command>) -> R,
    ) -> R {
        let now = self.now(cx);
        let mut out = Vec::new();
        let result = then(&mut self.model, &now, &mut out);
        self.model.settle(&now, &mut out);
        self.after(out, cx);
        result
    }

    /// 睡眠唤醒后 定时器会迟到
    pub fn wake(&mut self, cx: &mut Context<Self>) {
        self.act(cx, Model::tick);
    }

    pub fn receive(&mut self, event: Event, cx: &mut Context<Self>) {
        if let Event::Image(key, bytes) = &event {
            self.paint(key.clone(), bytes.clone(), cx);
        }
        self.act(cx, |model, now, out| model.receive(event, now, out));
    }

    pub fn open_settings(&self, section: Option<Section>, cx: &mut Context<Self>) {
        cx.emit(Command::OpenSettings(section));
    }

    pub fn set_light(&mut self, light: bool, cx: &mut Context<Self>) {
        self.light = light;
        self.restyle(cx);
        cx.notify();
    }

    pub fn avatar(&self, notice: &Notice) -> Option<&Avatar> {
        [&notice.item.image, &notice.item.icon]
            .into_iter()
            .find_map(|key| self.avatars.get(key)?.as_ref())
    }

    pub fn page_skin(&self, page: Page, cx: &App) -> Skin {
        let now = self.now(cx);
        self.look
            .skin(self.model.page_tone(page, now.ms(), now.wall.hour()))
    }

    pub fn skin(&self, tone: Tone) -> Skin {
        self.look.skin(tone)
    }

    fn paint(&mut self, key: String, bytes: Option<Arc<[u8]>>, cx: &mut Context<Self>) {
        let Some(bytes) = bytes else {
            return;
        };
        let song = self.model.music.is_cover(&key);
        cx.spawn(async move |this, cx| {
            let made = cx
                .background_executor()
                .spawn(async move {
                    if song {
                        (art::cover(&bytes), None)
                    } else {
                        (None, art::avatar(&bytes))
                    }
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                let (cover, avatar) = made;
                if song {
                    if this.model.music.is_cover(&key) {
                        this.model.music.tone = cover.as_ref().map(|c| c.tone);
                        this.put_cover(cover, cx);
                    }
                } else if avatar.is_some() {
                    this.avatars.insert(key, avatar);
                } else {
                    // 解不开的图换下一张
                    this.receive(Event::Image(key, None), cx);
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn put_cover(&mut self, cover: Option<Cover>, cx: &mut Context<Self>) {
        // 显存里的图不会自己释放
        let old = std::mem::replace(&mut self.cover, cover);
        for image in old.into_iter().flat_map(Cover::images) {
            cx.drop_image(image, None);
        }
    }

    fn restyle(&mut self, cx: &mut Context<Self>) {
        let look = pick(&self.model, self.light);
        if self.look != look {
            self.look = look;
            cx.set_global(look);
            cx.refresh_windows();
        }
    }

    fn after(&mut self, out: Vec<Command>, cx: &mut Context<Self>) {
        for command in out {
            cx.emit(command);
        }
        let music = &self.model.music;
        if music.loaded {
            self.parting = None;
        }
        if music.cover.is_none() && self.cover.is_some() {
            if music.loaded {
                self.put_cover(None, cx);
            } else if self.parting.is_none() {
                self.parting = Some(cx.spawn(async move |this, cx| {
                    cx.background_executor().timer(PARTING).await;
                    let _ = this.update(cx, |this, cx| {
                        this.put_cover(None, cx);
                        cx.notify();
                    });
                }));
            }
        }
        let model = &self.model;
        let old = self.avatars.extract_if(|key, _| !model.notices.uses(key));
        for avatar in old.filter_map(|(_, avatar)| avatar) {
            cx.drop_image(avatar.image, None);
            cx.drop_image(avatar.blurred, None);
        }
        self.restyle(cx);
        self.schedule(cx);
        cx.notify();
    }

    fn schedule(&mut self, cx: &mut Context<Self>) {
        let wait = self.model.wait(&self.now(cx));
        self.timer = Some(cx.spawn(async move |this, cx| {
            let wait = Duration::from_millis(wait as u64);
            cx.background_executor().timer(wait).await;
            let _ = this.update(cx, Self::wake);
        }));
    }
}

fn pick(model: &Model, system: bool) -> Look {
    Look {
        lang: model.lang(),
        light: match model.settings.theme {
            Theme::Auto => system,
            Theme::Light => true,
            Theme::Dark => false,
        },
    }
}
