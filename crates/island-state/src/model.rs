use island_agents::hub::Phase;
use island_core::settings::LangPref;
use island_core::AppSettings;
use serde_json::Value;

use crate::agents::{Agents, Capsule};
use crate::alarm::{self, Alarms};
use crate::clipboard::{self, Clipboard, Offer, OFFER_MS};
use crate::message::{Display, Integration, Sound, Update, WechatKey};
use crate::music::Music;
use crate::notices::{self, Notices};
use crate::settings::Setup;
use crate::tasks::{self, Tasks};
use crate::time::Stay;
use crate::tone::{self, Tone};
use crate::weather::Weather;
use crate::{planner, Command, Event, Lang, Mono, Now};

const FAILED_MS: i64 = 3_000;
const ALERT_LINGER_MS: i64 = 2_000;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Mode {
    #[default]
    Still,
    Quick,
    Large,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum Page {
    #[default]
    Weather,
    Music,
    Agents,
    Tasks,
    Calendar,
    Alarm,
    Clipboard,
    Messages,
}

impl Page {
    pub const ALL: [Self; 8] = [
        Self::Weather,
        Self::Music,
        Self::Agents,
        Self::Tasks,
        Self::Calendar,
        Self::Alarm,
        Self::Clipboard,
        Self::Messages,
    ];

    pub fn index(self) -> usize {
        self as usize
    }
}

/// 岛此刻的样子 由界面写入
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct View {
    pub mode: Mode,
    pub hidden: bool,
    pub hovered: bool,
    pub page: Page,
}

/// 占着胶囊的应用
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Owner {
    Tasks,
    Messages,
    Agents,
    Music,
    Alarm,
}

impl Owner {
    pub fn page(self) -> Page {
        match self {
            Self::Tasks => Page::Tasks,
            Self::Messages => Page::Messages,
            Self::Agents => Page::Agents,
            Self::Music => Page::Music,
            Self::Alarm => Page::Alarm,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    App,
    Link,
    File,
    Folder,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Alert {
    Ringing,
    Update(String),
    Offer(Offer),
    OpenFailed(Target),
}

impl Alert {
    fn stays(&self) -> i64 {
        match self {
            Self::Ringing | Self::Update(_) => i64::MAX,
            Self::Offer(_) => OFFER_MS,
            Self::OpenFailed(_) => FAILED_MS,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Nudge {
    Waiting,
    Done,
    Alert,
}

#[derive(Debug)]
pub struct Model {
    pub settings: AppSettings,
    pub tasks: Tasks,
    pub alarms: Alarms,
    pub agents: Agents,
    pub notices: Notices,
    pub music: Music,
    pub clipboard: Clipboard,
    pub weather: Weather,
    pub integrations: Vec<Integration>,
    pub displays: Vec<Display>,
    pub wechat: WechatKey,
    pub update: Update,
    pub setup: Setup,
    pub view: View,
    system: Lang,
    alert: Option<(Alert, Stay)>,
    /// 留到用户关掉
    prompt: Option<Alert>,
    rang: bool,
}

impl Model {
    pub fn load(
        settings: AppSettings,
        saved: impl Fn(&str) -> Option<Value>,
        system: Lang,
        now: Mono,
        out: &mut Vec<Command>,
    ) -> Self {
        let lang = pick(&settings, system);
        let get = |key: &str| saved(key);
        out.push(Command::Sounds);
        if settings.diagnostics.clipboard_poll {
            out.push(Command::ReadClipboard);
        }
        Self {
            tasks: Tasks::load(get(tasks::KEY).as_ref(), get(tasks::VIEW_KEY).as_ref()),
            alarms: Alarms::load(get(alarm::KEY).as_ref()),
            agents: Agents::default(),
            notices: Notices::load(get(notices::KEY).as_ref()),
            music: Music::default(),
            clipboard: Clipboard::load(
                get(clipboard::KEY).as_ref(),
                get(clipboard::PINNED_KEY).as_ref(),
            ),
            weather: Weather::new(&settings.weather, lang, now, out),
            integrations: Vec::new(),
            displays: Vec::new(),
            wechat: WechatKey::Missing,
            update: Update::Idle,
            setup: Setup::default(),
            view: View::default(),
            system,
            alert: None,
            prompt: None,
            rang: false,
            settings,
        }
    }

    pub fn lang(&self) -> Lang {
        pick(&self.settings, self.system)
    }

    pub fn change(&mut self, edit: impl FnOnce(&mut AppSettings), out: &mut Vec<Command>) {
        let mut next = self.settings.clone();
        edit(&mut next);
        if next != self.settings {
            out.push(Command::SaveSettings(Box::new(next.clone())));
            self.adopt(next, out);
        }
    }

    fn adopt(&mut self, settings: AppSettings, out: &mut Vec<Command>) {
        if !settings.diagnostics.music_poll {
            self.music = Music::default();
        }
        self.settings = settings;
        let lang = self.lang();
        self.weather.configure(&self.settings.weather, lang, out);
    }

    pub fn receive(&mut self, event: Event, now: &Now, out: &mut Vec<Command>) {
        self.setup.hear(&event, self.agents.tools(), now.mono);
        match event {
            Event::Music(_) if !self.settings.diagnostics.music_poll => {}
            Event::Music(state) => self.music.take(state, now, out),
            Event::Lyrics(id, data) => self.music.set_lyrics(&id, data),
            Event::Image(key, bytes) => {
                self.music.set_cover(&key, bytes.clone(), now.mono);
                self.notices.set_image(&key, bytes, out);
            }
            Event::Integrations(list) => self.integrations = list,
            Event::Notifications(batch) => {
                let popup = self.settings.notifications.popup;
                self.notices.take(batch, popup, now.mono, out);
            }
            Event::Clipboard(clip) => {
                let lang = self.lang();
                if let Some(offer) = self.clipboard.take(clip, lang, now.ms(), out) {
                    self.warn(Alert::Offer(offer), now.mono);
                }
            }
            Event::AgentSessions(list) => self.agents.set_sessions(list, now),
            Event::AgentTools(tools) => self.agents.set_tools(tools, now.mono),
            Event::Planner(call) => {
                let edits =
                    planner::answer(&call, &mut self.tasks, &mut self.alarms, &now.wall, out);
                self.agents.record(&call.source, edits, now.mono);
            }
            Event::Weather(reply) => self.weather.take(reply, now, out),
            Event::Displays(list) => self.displays = list,
            Event::Sounds(list) => self.alarms.set_system(list),
            Event::SoundPicked(sound) => self.pick_sound(sound, out),
            Event::WechatKey(key) => self.wechat = key,
            Event::Update(update) => {
                if self.update != update {
                    self.prompt = match &update {
                        Update::Ready(version) => Some(Alert::Update(version.clone())),
                        _ => None,
                    };
                    if self.prompt.is_some() {
                        self.dismiss();
                    }
                    self.update = update;
                }
            }
            Event::Failed(command, _) => {
                let target = match command {
                    Command::Activate { .. } => Some(Target::App),
                    Command::OpenUrl(url) if url.starts_with("file://") => Some(Target::File),
                    Command::OpenUrl(_) => Some(Target::Link),
                    Command::RevealData => Some(Target::Folder),
                    _ => None,
                };
                if let Some(target) = target {
                    self.warn(Alert::OpenFailed(target), now.mono);
                }
            }
            Event::Cities(..) | Event::Grant(..) => {}
        }
        self.settle(now, out);
    }

    fn pick_sound(&mut self, sound: Option<Sound>, out: &mut Vec<Command>) {
        if let Some(sound) = sound {
            self.alarms.set_sound(sound, out);
        }
    }

    pub fn update_ready(&self) -> bool {
        matches!(self.update, Update::Ready(_))
    }

    /// 响铃时来的普通提示直接丢掉
    fn warn(&mut self, alert: Alert, now: Mono) {
        if self.alarms.ringing.is_none() {
            let mut stay = Stay::default();
            stay.start(alert.stays(), ALERT_LINGER_MS, now);
            self.alert = Some((alert, stay));
        }
    }

    pub fn dismiss(&mut self) {
        self.alert = None;
    }

    pub fn put_off_update(&mut self) {
        self.prompt = None;
    }

    pub fn alert(&self) -> Option<&Alert> {
        if self.alarms.ringing.is_some() {
            return Some(&Alert::Ringing);
        }
        let open = self.view.mode != Mode::Large && !self.view.hidden;
        let clear = self.notices.popup.is_none() && !self.urgent();
        let prompt = self.prompt.as_ref().filter(|_| clear);
        let alert = self.alert.as_ref().map(|(alert, _)| alert);
        alert.or(prompt).filter(|_| open)
    }

    pub fn owner(&self, now: i64) -> Option<Owner> {
        if self.view.mode == Mode::Large || self.alert().is_some() {
            return None;
        }
        let playing = self.music.showing();
        if self.tasks.reminder().is_some() {
            Some(Owner::Tasks)
        } else if self.notices.popup.is_some() {
            Some(Owner::Messages)
        } else if self.agents.wants_capsule(self.view.hidden, playing, now) {
            Some(Owner::Agents)
        } else if playing {
            Some(Owner::Music)
        } else if self.alarms.countdown.is_some() {
            Some(Owner::Alarm)
        } else {
            None
        }
    }

    /// 悬停时不让位给悬停条
    pub fn holds(&self, owner: Owner, now: i64) -> bool {
        match owner {
            Owner::Tasks | Owner::Messages => true,
            Owner::Agents => match self.agents.capsule(self.view.hidden, now) {
                Some(Capsule::Edit(_)) => true,
                Some(Capsule::Session(s)) => s.phase == Phase::Waiting,
                _ => false,
            },
            Owner::Music | Owner::Alarm => false,
        }
    }

    pub fn urgent(&self) -> bool {
        self.tasks.reminder().is_some() || self.agents.waiting().is_some()
    }

    pub fn nudge(&self, now: i64) -> Option<Nudge> {
        if self.alert().is_some() {
            return Some(Nudge::Alert);
        }
        if self.owner(now) != Some(Owner::Agents) {
            return None;
        }
        match self.agents.capsule(self.view.hidden, now)? {
            Capsule::Linked(_) => Some(Nudge::Done),
            Capsule::Edit(_) => None,
            Capsule::Session(s) => match s.phase {
                Phase::Waiting => Some(Nudge::Waiting),
                Phase::Idle => Some(Nudge::Done),
                Phase::Working => None,
            },
        }
    }

    pub fn running(&self, page: Page, now: i64) -> Option<Tone> {
        match page {
            Page::Music => self.music.showing().then(|| self.music_tone()),
            Page::Agents => self.agents.lead(now).map(|s| tone::phase(s.phase)),
            Page::Alarm => self.alarms.countdown.is_some().then_some(tone::TIMER),
            _ => None,
        }
    }

    pub fn companions(&self, owner: Option<Owner>, now: i64) -> Vec<Tone> {
        if matches!(owner, Some(Owner::Tasks | Owner::Messages)) {
            return Vec::new();
        }
        [Owner::Music, Owner::Agents, Owner::Alarm]
            .into_iter()
            .filter(|o| Some(*o) != owner)
            .filter_map(|o| self.running(o.page(), now))
            .take(2)
            .collect()
    }

    fn music_tone(&self) -> Tone {
        self.music.tone.unwrap_or(tone::NEUTRAL)
    }

    pub fn page_tone(&self, page: Page, now: i64, hour: i8) -> Tone {
        match page {
            Page::Weather => tone::sky(self.weather.kind, self.weather.is_night(hour)),
            Page::Music => self.music_tone(),
            Page::Agents => {
                let hero = self.agents.hero(now);
                hero.map_or(tone::WORKING, |s| tone::phase(s.phase))
            }
            Page::Alarm => tone::TIMER,
            _ => tone::NEUTRAL,
        }
    }

    pub fn tone(&self, now: i64, hour: i8) -> Tone {
        if self.alert().is_some() {
            return tone::WAITING;
        }
        if self.view.mode == Mode::Large {
            return self.page_tone(self.view.page, now, hour);
        }
        match self.owner(now) {
            Some(Owner::Agents) => match self.agents.capsule(self.view.hidden, now) {
                Some(Capsule::Linked(_)) => tone::DONE,
                Some(Capsule::Session(s)) => tone::phase(s.phase),
                _ => tone::NEUTRAL,
            },
            Some(owner) => self.page_tone(owner.page(), now, hour),
            None => tone::NEUTRAL,
        }
    }

    /// 距下次须醒来的毫秒
    pub fn wait(&self, now: &Now) -> i64 {
        let ms = now.ms();
        let minute = 60_000 - ms.rem_euclid(60_000);
        let running = self.alarms.countdown.filter(|c| !c.paused());
        let second = running.map(|_| (self.alarms.left(now.mono) - 1).rem_euclid(1000) + 1);
        let wall = [
            self.tasks.next(&now.wall),
            self.alarms.next(&now.wall),
            self.agents.next(ms),
            self.music.next(ms),
        ];
        let mono = [
            self.alarms.due(),
            self.agents.due(),
            self.notices.next(),
            self.music.due(),
            self.setup.next(),
            self.alert.as_ref().and_then(|(_, stay)| stay.due()),
            Some(self.weather.next()),
        ];
        let wall = wall.into_iter().flatten().map(|at| at - ms);
        let mono = mono.into_iter().flatten().map(|at| at - now.mono);
        wall.chain(mono).chain(second).fold(minute, i64::min).max(1)
    }

    pub fn tick(&mut self, now: &Now, out: &mut Vec<Command>) {
        self.tasks.tick(&now.wall, out);
        self.alarms.tick(now, out);
        self.agents.tick(now);
        self.notices.tick(now.mono);
        self.music.tick(now, out);
        self.weather.tick(now.mono, out);
        self.setup.tick(now.mono);
        self.alert.take_if(|(_, stay)| stay.over(now.mono));
        self.settle(now, out);
    }

    /// 改动后须调用
    pub fn settle(&mut self, now: &Now, out: &mut Vec<Command>) {
        let ringing = self.alarms.ringing.is_some();
        if ringing != self.rang {
            self.rang = ringing;
            self.music.ring(ringing, now, out);
        }
        if ringing {
            self.dismiss();
        }
        let reading = self.view.mode == Mode::Large && self.view.page == Page::Messages;
        self.notices.view(reading, out);
        if self.view.mode != Mode::Large {
            self.agents.selected = None;
        }

        // 隐藏期间照常计时
        let hidden = self.view.hidden;
        let hovered = self.view.hovered && !hidden;
        let shown = hidden || self.alert().is_some();
        if let Some((_, stay)) = &mut self.alert {
            stay.show(shown, hovered, now.mono);
        }
        let ms = now.ms();
        let owner = self.owner(ms);
        let popup = hidden || owner == Some(Owner::Messages);
        self.notices.show_popup(popup, hovered, now.mono);
        let edit = !hidden
            && owner == Some(Owner::Agents)
            && matches!(self.agents.capsule(false, ms), Some(Capsule::Edit(_)));
        self.agents.show_edit(edit, hovered, now.mono);
    }
}

fn pick(settings: &AppSettings, system: Lang) -> Lang {
    match settings.lang {
        LangPref::Auto => system,
        LangPref::ZhCn => Lang::Zh,
        LangPref::EnUs => Lang::En,
    }
}

#[cfg(test)]
mod tests {
    use island_agents::{AgentSession, AgentTool};
    use island_core::{MusicState, NotificationItem};
    use serde_json::json;

    use super::*;
    use crate::message::Clip;
    use crate::time::at;

    fn start() -> Now {
        later(0)
    }

    fn ms(now: &Now) -> i64 {
        now.ms()
    }

    fn later(by: i64) -> Now {
        // 2026-12-23T09:00Z
        at(1_798_016_400_000 + by)
    }

    fn model(saved: Value) -> Model {
        let get = |key: &str| saved.get(key).cloned();
        let settings = AppSettings::default();
        Model::load(settings, get, Lang::Zh, start().mono, &mut vec![])
    }

    fn empty() -> Model {
        model(json!({}))
    }

    fn give(m: &mut Model, event: Event, now: &Now) -> Vec<Command> {
        let mut out = vec![];
        m.receive(event, now, &mut out);
        out
    }

    fn show(m: &mut Model, mode: Mode, hidden: bool, now: &Now) {
        m.view = View {
            mode,
            hidden,
            ..m.view
        };
        m.settle(now, &mut vec![]);
    }

    fn song() -> Event {
        Event::Music(MusicState {
            track: Some("晴天".into()),
            is_playing: true,
            ..Default::default()
        })
    }

    fn notice() -> Event {
        Event::Notifications(vec![NotificationItem {
            id: 1,
            arrival: 1,
            app: "微信".into(),
            ..Default::default()
        }])
    }

    fn session(phase: Phase) -> Event {
        Event::AgentSessions(vec![AgentSession {
            id: 1,
            project: "top-island".into(),
            phase,
            active_at: ms(&start()),
            ..Default::default()
        }])
    }

    fn link(m: &mut Model, now: &Now) {
        give(m, Event::AgentTools(vec![]), now);
        let tool = AgentTool {
            id: "claude".into(),
            name: "Claude Code".into(),
            online: true,
        };
        give(m, Event::AgentTools(vec![tool]), now);
    }

    #[test]
    fn capsule_goes_to_the_most_pressing() {
        let now = start();
        let mut m = model(json!({ "tasks": [
            { "id": "a", "text": "a", "due_time": "2026-12-23T09:00:00" }
        ] }));
        let owner = |m: &Model| m.owner(ms(&now));
        assert_eq!(owner(&m), None);
        m.alarms.start(now.mono);
        assert_eq!(owner(&m), Some(Owner::Alarm));
        give(&mut m, song(), &now);
        assert_eq!(owner(&m), Some(Owner::Music));
        give(&mut m, session(Phase::Waiting), &now);
        assert_eq!(owner(&m), Some(Owner::Agents));
        give(&mut m, notice(), &now);
        assert_eq!(owner(&m), Some(Owner::Messages));
        m.tick(&now, &mut vec![]);
        assert_eq!(owner(&m), Some(Owner::Tasks));
        assert!(m.urgent() && m.companions(owner(&m), ms(&now)).is_empty());
        show(&mut m, Mode::Large, false, &now);
        assert_eq!(owner(&m), None);
    }

    #[test]
    fn hover_keeps_only_what_needs_the_user() {
        let now = start();
        let mut m = empty();
        assert!(!m.holds(Owner::Music, 0) && m.holds(Owner::Messages, 0));
        give(&mut m, session(Phase::Working), &now);
        assert!(!m.holds(Owner::Agents, ms(&now)));
        give(&mut m, session(Phase::Waiting), &now);
        assert!(m.holds(Owner::Agents, ms(&now)));
    }

    #[test]
    fn a_new_tool_shows_for_six_seconds() {
        let mut m = empty();
        link(&mut m, &start());
        assert_eq!(m.owner(ms(&start())), Some(Owner::Agents));
        assert_eq!(m.nudge(ms(&start())), Some(Nudge::Done));
        assert_eq!(m.tone(ms(&start()), 9), tone::DONE);
        m.tick(&later(2_400), &mut vec![]);
        assert_eq!(m.wait(&later(2_400)), 3_600);
        m.tick(&later(5_999), &mut vec![]);
        assert!(m.owner(ms(&later(5_999))).is_some());
        m.tick(&later(6_000), &mut vec![]);
        assert_eq!(m.owner(ms(&later(6_000))), None);
    }

    #[test]
    fn alert_time_counts_only_while_visible() {
        let mut m = empty();
        show(&mut m, Mode::Large, false, &start());
        let link = Event::Clipboard(Clip::Text("https://example.com".into()));
        give(&mut m, link, &start());
        assert_eq!(m.alert(), None);
        show(&mut m, Mode::Still, false, &later(60_000));
        assert!(matches!(m.alert(), Some(Alert::Offer(_))));
        m.tick(&later(65_999), &mut vec![]);
        assert!(m.alert().is_some());
        m.tick(&later(66_000), &mut vec![]);
        assert_eq!(m.alert(), None);
    }

    #[test]
    fn hiding_does_not_stop_the_clock() {
        let link = || Event::Clipboard(Clip::Text("https://example.com".into()));
        for (event, span) in [(link(), 6_000), (notice(), 5_000)] {
            for back in [span - 1_000, span] {
                let mut m = empty();
                give(&mut m, event.clone(), &start());
                show(&mut m, Mode::Still, true, &later(1_000));
                m.view.hovered = true;
                m.settle(&later(2_000), &mut vec![]);
                m.tick(&later(back), &mut vec![]);
                m.view.hovered = false;
                show(&mut m, Mode::Still, false, &later(back));
                let left = m.alert().is_some() || m.notices.popup.is_some();
                assert_eq!(left, back < span);
                m.tick(&later(span), &mut vec![]);
                assert!(m.alert().is_none() && m.notices.popup.is_none());
            }
        }
    }

    #[test]
    fn an_update_stays_until_put_off() {
        let ready = || Event::Update(Update::Ready("0.1.0".into()));
        let update = Alert::Update("0.1.0".into());
        let mut m = empty();
        show(&mut m, Mode::Still, true, &start());
        give(&mut m, ready(), &start());
        m.tick(&later(3_600_000), &mut vec![]);
        show(&mut m, Mode::Still, false, &later(3_600_000));
        assert_eq!(m.alert(), Some(&update));

        let link = Event::Clipboard(Clip::Text("https://example.com".into()));
        give(&mut m, link, &later(3_600_000));
        assert!(matches!(m.alert(), Some(Alert::Offer(_))));
        m.tick(&later(3_606_000), &mut vec![]);
        assert_eq!(m.alert(), Some(&update));

        give(&mut m, notice(), &later(3_606_000));
        assert_eq!(m.alert(), None);
        assert_eq!(m.owner(ms(&later(3_606_000))), Some(Owner::Messages));
        m.tick(&later(3_611_000), &mut vec![]);
        assert_eq!(m.alert(), Some(&update));

        m.put_off_update();
        give(&mut m, ready(), &later(3_612_000));
        assert_eq!(m.alert(), None);
        assert!(m.update_ready());
    }

    #[test]
    fn an_alert_waits_under_the_pointer() {
        let mut m = empty();
        let link = Event::Clipboard(Clip::Text("https://example.com".into()));
        give(&mut m, link, &start());
        m.view.hovered = true;
        m.settle(&later(1_000), &mut vec![]);
        m.tick(&later(60_000), &mut vec![]);
        assert!(m.alert().is_some());
        m.view.hovered = false;
        m.settle(&later(60_000), &mut vec![]);
        assert_eq!(m.wait(&later(60_000)), ALERT_LINGER_MS);
        m.tick(&later(62_000), &mut vec![]);
        assert_eq!(m.alert(), None);
    }

    #[test]
    fn changing_the_clock_moves_no_deadline() {
        for clock in [-3_600_000, 3_600_000] {
            let mut m = empty();
            let link = Event::Clipboard(Clip::Text("https://example.com".into()));
            give(&mut m, link, &start());
            m.alarms.start(start().mono);
            let moved = |by: i64| Now {
                wall: later(clock + by).wall,
                ..later(by)
            };
            m.tick(&moved(5_999), &mut vec![]);
            assert!(matches!(m.alert(), Some(Alert::Offer(_))));
            assert_eq!(m.wait(&moved(5_999)), 1);
            m.tick(&moved(6_000), &mut vec![]);
            assert_eq!(m.alert(), None);
            m.tick(&moved(599_999), &mut vec![]);
            assert_eq!(m.alert(), None);
            m.tick(&moved(600_000), &mut vec![]);
            assert_eq!(m.alert(), Some(&Alert::Ringing));
        }
    }

    #[test]
    fn playback_leaves_and_returns_with_its_setting() {
        let mut m = empty();
        give(&mut m, song(), &start());
        let turn = |m: &mut Model, on| {
            m.change(|s| s.diagnostics.music_poll = on, &mut vec![]);
            m.tick(&later(1), &mut vec![]);
            m.owner(ms(&later(1)))
        };
        assert_eq!(turn(&mut m, false), None);
        give(&mut m, song(), &start());
        assert_eq!(m.owner(ms(&start())), None);
        assert_eq!(turn(&mut m, true), None);
        give(&mut m, song(), &later(2));
        assert_eq!(m.owner(ms(&later(2))), Some(Owner::Music));
    }

    #[test]
    fn ringing_covers_everything_and_drops_other_alerts() {
        let mut m = empty();
        give(&mut m, song(), &start());
        m.alarms.set_minutes(1);
        m.alarms.start(start().mono);
        show(&mut m, Mode::Large, false, &start());
        let mut out = vec![];
        m.tick(&later(60_000), &mut out);
        assert_eq!(m.alert(), Some(&Alert::Ringing));
        assert!(!m.music.playing);
        let failed = Command::Activate {
            aumid: String::new(),
            launch: String::new(),
            kind: String::new(),
        };
        give(&mut m, Event::Failed(failed, String::new()), &later(61_000));
        m.alarms.stop(&mut out);
        m.view.mode = Mode::Still;
        m.settle(&later(62_000), &mut out);
        assert_eq!(m.alert(), None);
        assert!(m.music.playing);
    }

    #[test]
    fn anything_that_fails_to_open_is_told() {
        let url = |url: &str| Command::OpenUrl(url.into());
        for (command, target) in [
            (url("https://a.b"), Target::Link),
            (url("mailto:me@a.b"), Target::Link),
            (url("file:///C:/a.txt"), Target::File),
            (Command::RevealData, Target::Folder),
        ] {
            let mut m = empty();
            give(&mut m, Event::Failed(command, String::new()), &start());
            assert_eq!(m.alert(), Some(&Alert::OpenFailed(target)));
        }
    }

    #[test]
    fn opening_messages_clears_the_popup() {
        let mut m = empty();
        give(&mut m, notice(), &start());
        assert!(m.notices.unseen && m.notices.popup.is_some());
        m.view.page = Page::Messages;
        show(&mut m, Mode::Large, false, &start());
        assert!(!m.notices.unseen && m.notices.popup.is_none());
    }

    #[test]
    fn a_notice_read_on_the_page_does_not_pop_up_later() {
        let mut m = empty();
        m.view.page = Page::Messages;
        show(&mut m, Mode::Large, false, &start());
        give(&mut m, notice(), &start());
        show(&mut m, Mode::Still, false, &later(1_000));
        assert_eq!(m.notices.items.len(), 1);
        assert!(!m.notices.unseen && m.notices.popup.is_none());
    }

    #[test]
    fn a_running_timer_wakes_on_each_second_shown() {
        let mut m = empty();
        m.alarms.start(start().mono);
        let next = 250 + m.wait(&later(250));
        let before = m.alarms.digits(later(next - 1).mono);
        let after = m.alarms.digits(later(next).mono);
        assert_ne!(before, after);
        m.alarms.pause(later(300).mono);
        assert_eq!(m.wait(&later(300)), 59_700);
    }

    #[test]
    fn switching_a_setting_saves_once() {
        let mut m = empty();
        let mut out = vec![];
        m.change(|s| s.lang = LangPref::EnUs, &mut out);
        m.change(|s| s.lang = LangPref::EnUs, &mut out);
        assert!(matches!(&out[..], [Command::SaveSettings(_)]));
        assert_eq!(m.lang(), Lang::En);
    }
}
