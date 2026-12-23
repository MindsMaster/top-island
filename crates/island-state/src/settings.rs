use island_agents::AgentTool;
pub use island_core::settings::*;

use crate::message::{IntegrationStatus, Section, WechatKey};
use crate::{Command, Event, Lang};

pub const MAX_CITIES: usize = 5;

const RESULT_MS: i64 = 1_600;
const LINKED_MS: i64 = 2_400;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Find {
    #[default]
    Idle,
    Busy,
    Done,
    Failed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Grant {
    Asking,
    Granted,
    Cancelled,
    Failed,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Reset {
    #[default]
    Idle,
    Busy,
    Failed,
}

/// 设置窗关掉后仍要留着的状态
#[derive(Debug)]
pub struct Setup {
    pub section: Section,
    /// 提示词已复制 等新工具连上
    pub waiting: bool,
    pub find: Find,
    pub found: Vec<WeatherCity>,
    /// 重新获取期间仍为真
    pub has_key: bool,
    pub reset: Reset,
    pub install_failed: bool,
    waited: bool,
    copied: Option<(bool, i64)>,
    linked: Option<(String, i64)>,
    asked: String,
    grants: Vec<(String, Grant)>,
    /// 发出未回的状态查询
    polls: usize,
}

impl Default for Setup {
    fn default() -> Self {
        Self {
            section: Section::General,
            waiting: false,
            find: Find::Idle,
            found: Vec::new(),
            has_key: false,
            reset: Reset::Idle,
            install_failed: false,
            waited: false,
            copied: None,
            linked: None,
            asked: String::new(),
            grants: Vec::new(),
            polls: 0,
        }
    }
}

impl Setup {
    pub fn copy(&mut self, now: i64, out: &mut Vec<Command>) {
        self.waited = self.waiting;
        self.waiting = true;
        self.copied = Some((true, now + RESULT_MS));
        out.push(Command::CopyAgentPrompt);
    }

    pub fn copied(&self) -> Option<bool> {
        self.copied.map(|(ok, _)| ok)
    }

    /// 首个工具刚连上
    pub fn linked(&self) -> Option<&str> {
        self.linked.as_ref().map(|(name, _)| name.as_str())
    }

    pub fn search(&mut self, query: &str, lang: Lang, out: &mut Vec<Command>) {
        self.asked = query.into();
        self.find = Find::Busy;
        out.push(Command::SearchCity(query.into(), lang));
    }

    pub fn forget(&mut self) {
        self.asked.clear();
        self.found.clear();
        self.find = Find::Idle;
    }

    pub fn poll(&mut self, out: &mut Vec<Command>) {
        self.polls += 1;
        out.push(Command::Integrations);
    }

    pub fn grant(&self, id: &str) -> Option<Grant> {
        let mut grants = self.grants.iter();
        grants.find(|(of, _)| of == id).map(|(_, grant)| *grant)
    }

    pub fn ask_grant(&mut self, id: &str, out: &mut Vec<Command>) {
        self.put(id, Grant::Asking);
        out.push(Command::GrantIntegration(id.into()));
    }

    fn put(&mut self, id: &str, grant: Grant) {
        self.grants.retain(|(of, _)| of != id);
        self.grants.push((id.into(), grant));
    }

    pub fn clear(&mut self, out: &mut Vec<Command>) {
        self.reset = Reset::Busy;
        out.push(Command::ClearStore);
    }

    /// known 为此前的工具
    pub fn hear(&mut self, event: &Event, known: Option<&[AgentTool]>, now: i64) {
        match event {
            Event::AgentTools(tools) => {
                let Some(known) = known else {
                    return;
                };
                let new = tools.iter().find(|t| known.iter().all(|k| k.id != t.id));
                if let Some(new) = new {
                    self.waiting = false;
                    if known.is_empty() {
                        self.linked = Some((new.name.clone(), now + LINKED_MS));
                    }
                }
            }
            Event::Cities(query, list) if self.find == Find::Busy && *query == self.asked => {
                self.found.clone_from(list);
                self.find = Find::Done;
            }
            Event::Integrations(list) => {
                if self.polls > 0 {
                    self.polls -= 1;
                } else if let Some((_, grant)) =
                    self.grants.iter_mut().find(|(_, g)| *g == Grant::Asking)
                {
                    // 授权成功没有单独的回执
                    *grant = Grant::Granted;
                }
                self.grants.retain(|(id, grant)| {
                    let stuck = |i: &crate::message::Integration| {
                        i.id == id && i.status == IntegrationStatus::NoPermission
                    };
                    *grant != Grant::Granted || list.iter().any(stuck)
                });
            }
            Event::WechatKey(key) => match key {
                WechatKey::Working => {}
                key => self.has_key = *key == WechatKey::Ready,
            },
            Event::Failed(command, code) => self.fail(command, code, now),
            _ => {}
        }
    }

    fn fail(&mut self, command: &Command, code: &str, now: i64) {
        match command {
            Command::CopyAgentPrompt => {
                self.waiting = self.waited;
                self.copied = Some((false, now + RESULT_MS));
            }
            Command::SearchCity(query, _) if *query == self.asked => {
                self.found.clear();
                self.find = Find::Failed;
            }
            Command::GrantIntegration(id) => self.put(
                id,
                if code == "cancelled" {
                    Grant::Cancelled
                } else {
                    Grant::Failed
                },
            ),
            Command::ClearStore => self.reset = Reset::Failed,
            Command::InstallUpdate => self.install_failed = true,
            _ => {}
        }
    }

    pub fn next(&self) -> Option<i64> {
        let copied = self.copied.map(|(_, due)| due);
        let linked = self.linked.as_ref().map(|(_, due)| *due);
        copied.into_iter().chain(linked).min()
    }

    pub fn tick(&mut self, now: i64) {
        self.copied = self.copied.map(|(ok, at)| (ok, at.min(now + RESULT_MS)));
        if let Some((_, due)) = &mut self.linked {
            *due = (*due).min(now + LINKED_MS);
        }
        self.copied.take_if(|(_, due)| *due <= now);
        self.linked.take_if(|(_, due)| *due <= now);
    }
}

pub fn move_city(weather: &mut WeatherConfig, from: usize, to: usize) {
    if from.max(to) < weather.cities.len() {
        let city = weather.cities.remove(from);
        weather.cities.insert(to, city);
    }
}

pub fn remove_city(weather: &mut WeatherConfig, id: &str) {
    weather.cities.retain(|city| city.id != id);
    if weather.active == id {
        weather.active = "auto".into();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::message::Integration;

    fn tool(id: &str) -> AgentTool {
        AgentTool {
            id: id.into(),
            name: id.to_uppercase(),
            online: true,
        }
    }

    fn city(id: &str) -> WeatherCity {
        WeatherCity {
            id: id.into(),
            name: id.into(),
            admin: String::new(),
            country: String::new(),
            lat: 0.0,
            lon: 0.0,
        }
    }

    fn players(status: IntegrationStatus) -> Event {
        Event::Integrations(vec![Integration {
            id: "kugou",
            status,
        }])
    }

    fn failed(command: Command, code: &str) -> Event {
        Event::Failed(command, code.into())
    }

    #[test]
    fn copying_waits_until_a_new_tool_shows_up() {
        let (mut s, mut out) = (Setup::default(), vec![]);
        s.hear(&Event::AgentTools(vec![tool("old")]), None, 0);
        assert_eq!(s.linked(), None);
        s.copy(0, &mut out);
        assert_eq!(out, [Command::CopyAgentPrompt]);
        assert_eq!((s.waiting, s.copied()), (true, Some(true)));
        s.tick(RESULT_MS - 1);
        assert_eq!((s.copied(), s.next()), (Some(true), Some(RESULT_MS)));
        s.tick(RESULT_MS);
        assert_eq!((s.waiting, s.copied(), s.next()), (true, None, None));
        s.hear(&Event::AgentTools(vec![tool("codex")]), Some(&[]), 5_000);
        assert_eq!((s.waiting, s.linked()), (false, Some("CODEX")));
        s.tick(5_000 + LINKED_MS);
        assert_eq!(s.linked(), None);
    }

    #[test]
    fn second_tool_joins_without_a_greeting() {
        let mut s = Setup::default();
        s.copy(0, &mut vec![]);
        let both = Event::AgentTools(vec![tool("a"), tool("b")]);
        s.hear(&both, Some(&[tool("a")]), 0);
        assert_eq!((s.waiting, s.linked()), (false, None));
    }

    #[test]
    fn failed_copy_takes_the_waiting_back() {
        let mut s = Setup::default();
        let bad = failed(Command::CopyAgentPrompt, "error.io");
        s.copy(0, &mut vec![]);
        s.hear(&bad, None, 10);
        assert_eq!((s.waiting, s.copied()), (false, Some(false)));
        s.copy(20, &mut vec![]);
        s.copy(30, &mut vec![]);
        s.hear(&bad, None, 40);
        assert!(s.waiting);
    }

    #[test]
    fn only_the_latest_search_counts() {
        let mut s = Setup::default();
        s.search("上", Lang::Zh, &mut vec![]);
        s.search("上海", Lang::Zh, &mut vec![]);
        s.hear(&Event::Cities("上".into(), vec![city("x")]), None, 0);
        assert_eq!((s.find, s.found.len()), (Find::Busy, 0));
        s.hear(&Event::Cities("上海".into(), vec![city("a")]), None, 0);
        assert_eq!((s.find, s.found.len()), (Find::Done, 1));
        s.search("京", Lang::Zh, &mut vec![]);
        assert_eq!(s.found.len(), 1);
        s.hear(&Event::Cities("京".into(), vec![]), None, 0);
        let lost = failed(Command::SearchCity("京".into(), Lang::Zh), "error.network");
        s.hear(&lost, None, 0);
        assert_eq!((s.find, s.found.len()), (Find::Failed, 0));
        s.forget();
        s.hear(&lost, None, 0);
        assert_eq!(s.find, Find::Idle);
    }

    #[test]
    fn grant_ends_with_its_own_report_not_a_poll() {
        let mut s = Setup::default();
        s.poll(&mut vec![]);
        s.ask_grant("kugou", &mut vec![]);
        s.hear(&players(IntegrationStatus::NoPermission), None, 0);
        assert_eq!(s.grant("kugou"), Some(Grant::Asking));
        s.hear(&players(IntegrationStatus::NoPermission), None, 0);
        assert_eq!(s.grant("kugou"), Some(Grant::Granted));
        s.poll(&mut vec![]);
        s.hear(&players(IntegrationStatus::Installed), None, 0);
        assert_eq!(s.grant("kugou"), None);
    }

    #[test]
    fn refused_grant_can_be_asked_again() {
        let mut s = Setup::default();
        let ask = Command::GrantIntegration("kugou".into());
        for (code, want) in [
            ("cancelled", Grant::Cancelled),
            ("error.io: x", Grant::Failed),
        ] {
            let mut out = vec![];
            s.ask_grant("kugou", &mut out);
            assert_eq!(out, std::slice::from_ref(&ask));
            s.hear(&players(IntegrationStatus::NoPermission), None, 0);
            s.hear(&failed(ask.clone(), code), None, 0);
            assert_eq!(s.grant("kugou"), Some(want));
        }
    }

    #[test]
    fn old_key_stays_known_while_fetching_a_new_one() {
        let mut s = Setup::default();
        s.hear(&Event::WechatKey(WechatKey::Ready), None, 0);
        s.hear(&Event::WechatKey(WechatKey::Working), None, 0);
        assert!(s.has_key);
        let bad = WechatKey::Failed("no-account".into());
        s.hear(&Event::WechatKey(bad), None, 0);
        assert!(!s.has_key);
    }

    #[test]
    fn removing_the_shown_city_falls_back_to_auto() {
        let mut w = WeatherConfig {
            cities: ["a", "b", "c"].map(city).into(),
            active: "b".into(),
            ..Default::default()
        };
        let ids = |w: &WeatherConfig| w.cities.iter().map(|c| c.id.clone()).collect::<String>();
        move_city(&mut w, 0, 2);
        assert_eq!((ids(&w).as_str(), w.active.as_str()), ("bca", "b"));
        move_city(&mut w, 2, 3);
        assert_eq!(ids(&w), "bca");
        remove_city(&mut w, "c");
        assert_eq!((ids(&w).as_str(), w.active.as_str()), ("ba", "b"));
        remove_city(&mut w, "b");
        assert_eq!((ids(&w).as_str(), w.active.as_str()), ("a", "auto"));
    }

    #[test]
    fn results_leave_even_if_the_clock_is_set_back() {
        let mut s = Setup::default();
        let now = 3_600_000;
        s.copy(now, &mut vec![]);
        s.hear(&Event::AgentTools(vec![tool("codex")]), Some(&[]), now);
        s.tick(0);
        s.tick(LINKED_MS);
        assert_eq!((s.copied(), s.linked()), (None, None));
    }
}
