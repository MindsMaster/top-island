use std::cell::RefCell;
use std::ops::{Deref, DerefMut};
use std::path::PathBuf;
use std::rc::Rc;

use gpui::prelude::*;
use gpui::{
    div, linear_color_stop, linear_gradient, point, px, rgb, Bounds, Context, Entity, Pixels,
    Point, Result, Window,
};
use island_core::AppSettings;
use jiff::ZonedDateTime;
use serde_json::Value;

pub use crate::pages::agents::sample as agents_sample;
pub use crate::pages::calendar::sample as calendar_sample;
use crate::pages::{agents, alarm, calendar, clipboard, messages, music, tasks, weather};
pub use crate::settings::stage::SettingsStage;
use crate::widgets::rig::Rig;
use crate::{Clock, Hot, Island, Lang, Look, Store, WINDOW};
use island_state::{Command, Page};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Desk {
    Wallpaper,
    Plain(u32),
}

#[allow(missing_debug_implementations)]
pub struct Stage {
    rig: Rig<Island>,
    pub store: Entity<Store>,
    sent: Rc<RefCell<Vec<Command>>>,
}

impl Deref for Stage {
    type Target = Rig<Island>;

    fn deref(&self) -> &Rig<Island> {
        &self.rig
    }
}

impl DerefMut for Stage {
    fn deref_mut(&mut self) -> &mut Rig<Island> {
        &mut self.rig
    }
}

pub fn moment() -> ZonedDateTime {
    "2026-12-23T21:47:00+08:00[Asia/Shanghai]"
        .parse()
        .expect("写死的时间")
}

impl Stage {
    pub fn new(look: Look, scale: f32) -> Result<Self> {
        Self::build(Desk::Wallpaper, look, scale, AppSettings::default(), |_| {
            None
        })
    }

    pub fn build(
        desk: Desk,
        look: Look,
        scale: f32,
        settings: AppSettings,
        saved: impl Fn(&str) -> Option<Value> + 'static,
    ) -> Result<Self> {
        let sent = Rc::<RefCell<Vec<_>>>::default();
        let log = sent.clone();
        let mut store = None;
        let mut rig = Rig::new(
            look,
            scale,
            (WINDOW.width, WINDOW.height),
            |window, cx| {
                let clock = Clock::Fixed(moment(), cx.background_executor().now());
                let made =
                    cx.new(|cx| Store::new(settings, saved, look.lang, look.light, clock, cx));
                cx.subscribe(&made, move |_, _, command: &Command, _| {
                    log.borrow_mut().push(command.clone());
                })
                .detach();
                store = Some(made.clone());
                Island::new(made, window, cx)
            },
            move |_, _, cx| {
                let back = div().size_full();
                match desk {
                    Desk::Wallpaper => back.bg(linear_gradient(
                        120.0,
                        linear_color_stop(rgb(0x7f9bb8), 0.0),
                        linear_color_stop(rgb(0xc9b39a), 1.0),
                    )),
                    Desk::Plain(color) => back.bg(rgb(color)),
                }
                .child(cx.entity())
            },
        )?;
        rig.away();
        rig.settle();
        Ok(Self {
            rig,
            store: store.expect("window built"),
            sent,
        })
    }

    pub fn full(look: Look, scale: f32) -> Result<Self> {
        let mut stage = Self::new(look, scale)?;
        stage.data(|store, cx| {
            weather::sample::fill(store, cx);
            music::sample::fill(store, cx);
            agents::sample::fill(store, cx);
            tasks::sample::fill(store, cx);
            calendar::sample::fill(store, cx);
            alarm::sample::fill(store, cx);
            clipboard::sample::fill(store, cx);
            messages::sample::fill(store, cx);
        });
        stage.settle();
        Ok(stage)
    }

    pub fn data<R>(&mut self, then: impl FnOnce(&mut Store, &mut Context<Store>) -> R) -> R {
        let store = self.store.clone();
        self.rig.cx.update(|_, cx| store.update(cx, then))
    }

    pub fn island<R>(&mut self, read: impl FnOnce(&Island) -> R) -> R {
        let island = self.rig.model.clone();
        self.rig.cx.update(|_, cx| read(island.read(cx)))
    }

    pub fn hot(&mut self) -> Hot {
        self.island(|i| i.hot().expect("没报过热区").clone())
    }

    pub fn open(&mut self, page: Page) {
        self.change(|i, window: &mut Window, cx| i.open(page, window, cx));
        self.settle();
        self.away();
        self.settle();
    }

    pub fn sent(&mut self) -> Vec<Command> {
        std::mem::take(&mut self.sent.borrow_mut())
    }

    pub fn pill(&mut self) -> Bounds<Pixels> {
        self.bounds("pill")
    }

    pub fn drag(&mut self, from: Point<Pixels>, dx: f32, dy: f32) {
        self.hold(from);
        let to = point(from.x + px(dx), from.y + px(dy));
        self.drag_to(to);
        self.release(to);
    }
}

pub type Step = (&'static str, fn(&mut Stage));

/// 参数依次为输出目录和名字过滤
pub fn draw(app: &str, steps: &[Step]) -> Result<()> {
    let mut args = std::env::args().skip(1);
    let out = PathBuf::from(args.next().unwrap_or("target/shots".into()));
    let only = args.next().unwrap_or_default();
    std::fs::create_dir_all(&out)?;
    for (look, lang, light) in [
        ("深色", Lang::Zh, false),
        ("浅色", Lang::Zh, true),
        ("英文", Lang::En, false),
    ] {
        for (state, step) in steps {
            let name = format!("{app}-{state}-{look}");
            if name.contains(&only) {
                let mut stage = Stage::full(Look { lang, light }, 2.0)?;
                step(&mut stage);
                stage.save(out.join(format!("{name}.png")))?;
            }
        }
    }
    Ok(())
}

pub fn film(app: &str, steps: &[Step]) -> Result<()> {
    let mut args = std::env::args().skip(1);
    let out = PathBuf::from(args.next().unwrap_or("target/shots".into()));
    let only = args.next().unwrap_or_default();
    std::fs::create_dir_all(&out)?;
    for (state, step) in steps {
        let name = format!("{app}-动画-{state}");
        if name.contains(&only) {
            let look = Look {
                lang: Lang::Zh,
                light: false,
            };
            let mut stage = Stage::full(look, 2.0)?;
            step(&mut stage);
            for frame in 0..10 {
                stage.save(out.join(format!("{name}-{:03}ms.png", frame * 48)))?;
                stage.run(48);
            }
        }
    }
    Ok(())
}
