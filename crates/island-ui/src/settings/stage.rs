use std::cell::RefCell;
use std::ops::{Deref, DerefMut};
use std::rc::Rc;

use gpui::prelude::*;
use gpui::{div, linear_color_stop, linear_gradient, px, rgb, Context, Entity, Result};
use island_agents::AgentTool;
use island_core::{AppSettings, WeatherCity};
use island_state::message::{
    Display, Integration, IntegrationStatus, Section, WeatherData, WeatherReply, WechatKey,
};
use island_state::{Command, Event};

use super::{Settings, SIZE};
use crate::headless::moment;
use crate::widgets::rig::Rig;
use crate::{Clock, Look, Store};

#[allow(missing_debug_implementations)]
pub struct SettingsStage {
    rig: Rig<Settings>,
    pub store: Entity<Store>,
    sent: Rc<RefCell<Vec<Command>>>,
}

impl Deref for SettingsStage {
    type Target = Rig<Settings>;

    fn deref(&self) -> &Rig<Settings> {
        &self.rig
    }
}

impl DerefMut for SettingsStage {
    fn deref_mut(&mut self) -> &mut Rig<Settings> {
        &mut self.rig
    }
}

fn city(id: &str, name: &str, admin: &str, country: &str) -> WeatherCity {
    WeatherCity {
        id: id.into(),
        name: name.into(),
        admin: admin.into(),
        country: country.into(),
        lat: 0.0,
        lon: 0.0,
    }
}

impl SettingsStage {
    pub fn new(
        look: Look,
        scale: f32,
        section: Option<Section>,
        settings: AppSettings,
    ) -> Result<Self> {
        let sent = Rc::<RefCell<Vec<_>>>::default();
        let log = sent.clone();
        let mut store = None;
        let mut rig = Rig::new(
            look,
            scale,
            SIZE,
            |window, cx| {
                let clock = Clock::Fixed(moment(), cx.background_executor().now());
                let made =
                    cx.new(|cx| Store::new(settings, |_| None, look.lang, look.light, clock, cx));
                cx.subscribe(&made, move |_, _, command: &Command, _| {
                    log.borrow_mut().push(command.clone());
                })
                .detach();
                store = Some(made.clone());
                Settings::new(made, section, window, cx)
            },
            |_, _, cx| {
                div()
                    .size_full()
                    .bg(linear_gradient(
                        120.0,
                        linear_color_stop(rgb(0x7f9bb8), 0.0),
                        linear_color_stop(rgb(0xc9b39a), 1.0),
                    ))
                    .child(cx.entity())
            },
        )?;
        rig.point_to(gpui::point(px(-9.0), px(-9.0)));
        rig.settle();
        Ok(Self {
            rig,
            store: store.expect("window built"),
            sent,
        })
    }

    pub fn full(look: Look, scale: f32, section: Section) -> Result<Self> {
        let mut settings = AppSettings::default();
        settings.notifications.enabled = true;
        settings.notifications.wechat = true;
        settings.agents.tasks = island_core::settings::AgentAccess::Write;
        settings.agents.alarms = island_core::settings::AgentAccess::Read;
        settings.weather.cities = vec![
            city("r1", "上海", "上海市", "中国"),
            city("r2", "旧金山", "加利福尼亚州", "美国"),
        ];
        let mut stage = Self::new(look, scale, Some(section), settings)?;
        let screen = |n: u8, label: &str| Display {
            id: format!(r"\\.\DISPLAY{n}"),
            label: label.into(),
            primary: n == 1,
        };
        stage.give(Event::Displays(vec![
            screen(1, "DELL U2723QE"),
            screen(2, "LG 27GP850"),
        ]));
        stage.give(Event::Weather(WeatherReply {
            located: "北京".into(),
            city: "北京".into(),
            data: WeatherData::Failed,
        }));
        stage.players([
            IntegrationStatus::Connected,
            IntegrationStatus::NeedsRestart,
            IntegrationStatus::NotDetected,
        ]);
        stage.tools(&[]);
        stage.give(Event::WechatKey(WechatKey::Ready));
        stage.settle();
        stage.sent();
        Ok(stage)
    }

    pub fn data<R>(&mut self, then: impl FnOnce(&mut Store, &mut Context<Store>) -> R) -> R {
        let store = self.store.clone();
        self.rig.cx.update(|_, cx| store.update(cx, then))
    }

    pub fn give(&mut self, event: Event) {
        self.data(|store, cx| store.receive(event, cx));
    }

    pub fn players(&mut self, [netease, kugou, qqmusic]: [IntegrationStatus; 3]) {
        let of = |id, status| Integration { id, status };
        self.give(Event::Integrations(vec![
            of("netease", netease),
            of("kugou", kugou),
            of("qqmusic", qqmusic),
        ]));
    }

    /// 名字与是否在运行
    pub fn tools(&mut self, tools: &[(&str, bool)]) {
        let tools = tools.iter().map(|(name, online)| AgentTool {
            id: (*name).into(),
            name: (*name).into(),
            online: *online,
        });
        self.give(Event::AgentTools(tools.collect()));
    }

    pub fn cities(&mut self, query: &str, cities: &[[&str; 4]]) {
        let cities = cities
            .iter()
            .map(|[id, name, admin, country]| city(id, name, admin, country));
        self.give(Event::Cities(query.into(), cities.collect()));
    }

    pub fn press(&mut self, name: &'static str) {
        let at = self.center(name);
        self.click(at);
    }

    pub fn sent(&mut self) -> Vec<Command> {
        std::mem::take(&mut self.sent.borrow_mut())
    }
}
