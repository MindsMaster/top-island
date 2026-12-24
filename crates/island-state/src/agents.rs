use std::collections::{HashMap, VecDeque};

use island_agents::hub::Phase;
use island_agents::{AgentSession, AgentTool};

use crate::alarm::Alarms;
use crate::planner::{self, Action, Edit, Kind};
use crate::tasks::Tasks;
use crate::{Command, Lang};

const FLASH: i64 = 5_000;
const DONE: i64 = 6_000;
/// 初见时本轮已开始更久 起点不明
const FRESH: i64 = 5_000;
const LINKED: i64 = 6_000;
const EDIT: i64 = 6_000;
const UNDONE: i64 = 1_200;
const STALE: i64 = 5 * 60_000;
const EDIT_KEEP: i64 = 10 * 60_000;
/// 无 hook 的来源会漏报完成
const QUIET: i64 = 30 * 60_000;
/// 超过即睡眠或改了系统时间
const GAP: i64 = 2 * 60_000;

#[derive(Debug, Clone, PartialEq)]
pub struct Cue {
    pub source: String,
    pub kind: Kind,
    pub action: Action,
    pub items: Vec<String>,
    pub undone: bool,
    /// 都被用户改过时为假
    pub restored: bool,
    /// 与 items 一一对应
    ids: Vec<String>,
    edits: Vec<Edit>,
    at: i64,
}

impl Cue {
    fn push(&mut self, edit: Edit) {
        for (id, item) in edit.ids.iter().zip(&edit.items) {
            match self.ids.iter().position(|known| known == id) {
                Some(i) => self.items[i].clone_from(item),
                None => {
                    self.ids.push(id.clone());
                    self.items.push(item.clone());
                }
            }
        }
        self.edits.push(edit);
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Capsule<'a> {
    Linked(&'a str),
    Edit(&'a Cue),
    Session(&'a AgentSession),
}

#[derive(Debug, Default)]
pub struct Agents {
    pub sessions: Vec<AgentSession>,
    pub selected: Option<u64>,
    tools: Option<Vec<AgentTool>>,
    flash: Option<(u64, i64)>,
    linked: Option<(String, i64)>,
    cues: VecDeque<Cue>,
    /// 改动提示在岛上 且未被悬停
    counting: bool,
    turn_at: Option<i64>,
    /// 当前步已跑的毫秒 起点不明为 None
    paces: HashMap<u64, Option<i64>>,
    seen: i64,
}

impl Agents {
    pub fn set_sessions(&mut self, list: Vec<AgentSession>, now: i64) {
        self.run(now);
        let paces = list.iter().filter(|s| !s.stages.is_empty());
        self.paces = paces.map(|s| (s.id, self.pace(s))).collect();
        for s in &list {
            let old = self.sessions.iter().find(|o| o.id == s.id);
            let moved =
                old.is_none_or(|o| (o.step, &o.stages, o.phase) != (s.step, &s.stages, s.phase));
            let ended = old.is_none_or(|o| o.phase != Phase::Idle || o.turn_at != s.turn_at);
            if s.phase == Phase::Idle && ended && now - s.active_at < DONE {
                self.flash = Some((s.id, now + DONE));
            } else if moved && s.phase == Phase::Working && !s.muted {
                self.flash = Some((s.id, now + FLASH));
            }
        }
        let live = |id: u64| list.iter().any(|s| s.id == id);
        self.flash = self.flash.filter(|(id, _)| live(*id));
        self.selected = self.selected.filter(|id| live(*id));
        self.sessions = list;
    }

    fn passed(&self, now: i64) -> i64 {
        let gap = now - self.seen;
        if (0..=GAP).contains(&gap) {
            gap
        } else {
            0
        }
    }

    fn run(&mut self, now: i64) {
        let passed = self.passed(now);
        self.seen = now;
        for s in self.sessions.iter().filter(|s| runs(s)) {
            if let Some(Some(spent)) = self.paces.get_mut(&s.id) {
                *spent += passed;
            }
        }
    }

    fn pace(&self, s: &AgentSession) -> Option<i64> {
        let same = |o: &&AgentSession| (o.id, o.turn_at) == (s.id, s.turn_at);
        let old = self.sessions.iter().find(same);
        let begun = s.count.as_ref().is_some_and(|c| c.done > 0);
        let joined = old.is_none() && self.seen - s.turn_at > FRESH;
        match old.filter(|o| !o.stages.is_empty()) {
            Some(old) if same_step(s, old) => self.paces.get(&s.id).copied().flatten(),
            None if joined || s.step > 1 || begun => None,
            _ => Some(0),
        }
    }

    /// 当前步已用的整分钟
    pub fn spent(&self, s: &AgentSession, now: i64) -> Option<i64> {
        let spent = self.paces.get(&s.id).copied().flatten()?;
        let more = if runs(s) { self.passed(now) } else { 0 };
        let minutes = (spent + more) / 60_000;
        (s.phase == Phase::Working && minutes > 0).then_some(minutes)
    }

    /// 首次收到的都算旧的
    pub fn set_tools(&mut self, tools: Vec<AgentTool>, now: i64) {
        let known = self.tools.replace(tools);
        let (Some(known), Some(tools)) = (known, &self.tools) else {
            return;
        };
        if let Some(new) = tools.iter().find(|t| known.iter().all(|k| k.id != t.id)) {
            self.linked = Some((new.name.clone(), now + LINKED));
        }
    }

    /// 还没收到过时为 None
    pub fn tools(&self) -> Option<&[AgentTool]> {
        self.tools.as_deref()
    }

    pub fn record(&mut self, source: &str, edits: Vec<Edit>, now: i64) {
        for edit in edits {
            let last = self.cues.back_mut().filter(|c| !c.undone);
            match last.filter(|c| c.kind == edit.kind && c.source == source) {
                Some(cue) => {
                    if cue.action != edit.action {
                        cue.action = Action::Edit;
                    }
                    cue.push(edit);
                    cue.at = now;
                }
                None => {
                    let mut cue = Cue {
                        source: source.into(),
                        kind: edit.kind,
                        action: edit.action,
                        items: Vec::new(),
                        undone: false,
                        restored: false,
                        ids: Vec::new(),
                        edits: Vec::new(),
                        at: now,
                    };
                    cue.push(edit);
                    self.cues.push_back(cue);
                }
            }
            if self.cues.len() == 1 {
                self.arm(now);
            }
        }
    }

    pub fn undo(
        &mut self,
        tasks: &mut Tasks,
        alarms: &mut Alarms,
        now: i64,
        out: &mut Vec<Command>,
    ) {
        if let Some(cue) = self.cues.front_mut().filter(|c| !c.undone) {
            cue.undone = true;
            cue.restored = planner::undo(&cue.edits, tasks, alarms, out);
            self.arm(now);
        }
    }

    pub fn set_edit_shown(&mut self, shown: bool, hovered: bool, now: i64) {
        let counting = shown && !hovered;
        if self.counting != counting {
            self.counting = counting;
            self.arm(now);
        }
    }

    fn arm(&mut self, now: i64) {
        self.turn_at = self.cues.front().and_then(|cue| {
            if cue.undone {
                Some(now + UNDONE)
            } else {
                self.counting.then_some(now + EDIT)
            }
        });
    }

    pub fn waiting(&self) -> Option<&AgentSession> {
        self.latest(|s| s.phase == Phase::Waiting)
    }

    fn latest(&self, fits: impl Fn(&AgentSession) -> bool) -> Option<&AgentSession> {
        let list = self.sessions.iter().filter(|s| fits(s));
        list.min_by_key(|s| std::cmp::Reverse(s.updated_at))
    }

    pub fn lead(&self, now: i64) -> Option<&AgentSession> {
        let flash = self.flash.map(|(id, _)| id);
        self.waiting()
            .or_else(|| self.sessions.iter().find(|s| Some(s.id) == flash))
            .or_else(|| self.latest(|s| s.phase == Phase::Working && now - s.active_at < QUIET))
    }

    pub fn capsule(&self, hidden: bool, now: i64) -> Option<Capsule<'_>> {
        if let Some(s) = self.waiting() {
            return Some(Capsule::Session(s));
        }
        let linked = self.linked.as_ref().map(|(name, _)| Capsule::Linked(name));
        linked
            .or_else(|| self.cues.front().filter(|_| !hidden).map(Capsule::Edit))
            .or_else(|| self.lead(now).map(Capsule::Session))
    }

    pub fn wants_capsule(&self, hidden: bool, music: bool, now: i64) -> bool {
        match self.capsule(hidden, now) {
            Some(Capsule::Session(s)) => {
                s.phase == Phase::Waiting || self.flash.is_some() || !music
            }
            other => other.is_some(),
        }
    }

    pub fn ordered(&self) -> Vec<&AgentSession> {
        let mut list: Vec<_> = self.sessions.iter().collect();
        list.sort_by_key(|s| (s.phase != Phase::Waiting, s.id));
        list
    }

    pub fn hero(&self, now: i64) -> Option<&AgentSession> {
        let selected = self.sessions.iter().find(|s| Some(s.id) == self.selected);
        selected
            .or_else(|| self.lead(now))
            .or_else(|| self.ordered().first().copied())
    }

    /// 同名会话用的也是同一工具
    pub fn twin(&self, s: &AgentSession) -> bool {
        let same = |o: &&AgentSession| (o.name(), &o.source) == (s.name(), &s.source);
        self.sessions.iter().filter(same).count() > 1
    }

    pub fn mixed(&self) -> bool {
        self.sessions.windows(2).any(|w| w[0].source != w[1].source)
    }

    pub fn asking(&self, s: &AgentSession, lang: Lang) -> String {
        if s.phase != Phase::Waiting {
            return s.name().into();
        }
        let who = if self.mixed() { &s.source } else { s.name() };
        match (s.ask.as_str(), lang) {
            ("question", Lang::Zh) => format!("{who} 等待回答"),
            ("question", Lang::En) => format!("{who} needs an answer"),
            ("plan", Lang::Zh) => format!("{who} 等待确认计划"),
            (_, Lang::Zh) => format!("{who} 等待授权"),
            (_, Lang::En) => format!("{who} needs approval"),
        }
    }

    pub fn next(&self, now: i64) -> Option<i64> {
        let quiet = self
            .sessions
            .iter()
            .filter(|s| s.phase == Phase::Working)
            .map(|s| s.active_at + QUIET)
            .filter(|at| *at > now);
        let flash = self.flash.map(|(_, at)| at);
        let linked = self.linked.as_ref().map(|(_, at)| *at);
        [flash, linked, self.turn_at]
            .into_iter()
            .flatten()
            .chain(self.cues.iter().map(|c| c.at + EDIT_KEEP))
            .chain(quiet)
            .min()
    }

    pub fn tick(&mut self, now: i64) {
        self.run(now);
        for s in &mut self.sessions {
            s.active_at = s.active_at.min(now);
        }
        for cue in &mut self.cues {
            cue.at = cue.at.min(now);
        }
        self.flash = self.flash.map(|(id, at)| (id, at.min(now + DONE)));
        if let Some((_, at)) = &mut self.linked {
            *at = (*at).min(now + LINKED);
        }
        self.turn_at = self.turn_at.map(|at| at.min(now + EDIT));
        self.flash.take_if(|(_, at)| *at <= now);
        self.linked.take_if(|(_, at)| *at <= now);
        if self.turn_at.is_some_and(|at| at <= now) {
            self.cues.pop_front();
            self.arm(now);
        }
        let count = self.cues.len();
        self.cues.retain(|c| now - c.at < EDIT_KEEP);
        if self.cues.len() != count {
            self.arm(now);
        }
    }
}

fn runs(s: &AgentSession) -> bool {
    s.phase == Phase::Working && !s.muted
}

fn stage(s: &AgentSession) -> Option<&String> {
    s.stages.get(s.step.checked_sub(1)?)
}

/// 改名不算换步
fn same_step(s: &AgentSession, old: &AgentSession) -> bool {
    let was = stage(old);
    stage(s) == was || (s.step == old.step && was.is_none_or(|was| !s.stages.contains(was)))
}

/// 走过的步数 含当前步的几分之几
pub fn progress(s: &AgentSession) -> f32 {
    let count = s.count.as_ref().filter(|c| c.total > 0);
    match s.phase {
        Phase::Idle => segments(s) as f32,
        _ => {
            let part = count.map_or(0.0, |c| c.done as f32 / c.total as f32);
            s.step.saturating_sub(1) as f32 + part
        }
    }
}

pub fn segments(s: &AgentSession) -> usize {
    s.stages.len().max(1)
}

pub fn focus(s: &AgentSession, lang: Lang) -> &str {
    match (s.phase, stage(s), lang) {
        (Phase::Waiting, ..) if !s.detail.is_empty() => &s.detail,
        (Phase::Waiting, Some(stage), _) => stage,
        (Phase::Waiting, None, _) if !s.tool.is_empty() => &s.tool,
        (Phase::Waiting, None, Lang::Zh) => "在 Agent 中确认",
        (Phase::Waiting, None, Lang::En) => "Review in agent",
        (Phase::Idle, _, Lang::Zh) => "已完成",
        (Phase::Idle, _, Lang::En) => "Completed",
        (Phase::Working, Some(stage), _) => stage,
        (Phase::Working, None, _) if !s.detail.is_empty() => &s.detail,
        (Phase::Working, None, Lang::Zh) => "思考中",
        (Phase::Working, None, Lang::En) => "Thinking",
    }
}

pub fn counter(s: &AgentSession) -> Option<String> {
    (s.phase != Phase::Idle && s.stages.len() > 1).then(|| format!("{}/{}", s.step, s.stages.len()))
}

pub fn amount(s: &AgentSession) -> Option<String> {
    let count = s.count.as_ref().filter(|c| c.total > 0)?;
    (s.phase != Phase::Idle).then(|| format!("{}/{}", count.done, count.total))
}

pub fn stale_minutes(s: &AgentSession, now: i64) -> Option<i64> {
    let gap = now - s.active_at;
    (s.phase == Phase::Working && gap > STALE).then_some(gap / 60_000)
}

/// 步骤名可重复
pub fn stage_key(stages: &[String], i: usize) -> (&str, usize) {
    let same = stages[..i].iter().filter(|s| **s == stages[i]).count();
    (&stages[i], same)
}

#[cfg(test)]
mod tests {
    use super::*;
    use island_agents::hub::Count;
    use island_agents::PlannerCall;
    use jiff::ZonedDateTime;
    use serde_json::json;

    fn session(id: u64, phase: Phase, step: usize, at: i64) -> AgentSession {
        AgentSession {
            id,
            source: "Codex".into(),
            project: format!("p{id}"),
            phase,
            stages: vec!["读代码".into(), "写测试".into()],
            step,
            updated_at: at,
            active_at: at,
            ..Default::default()
        }
    }

    fn tool(id: &str) -> AgentTool {
        AgentTool {
            id: id.into(),
            name: id.to_uppercase(),
            online: true,
        }
    }

    fn shown(a: &Agents, now: i64) -> Option<u64> {
        a.lead(now).map(|s| s.id)
    }

    struct Planner {
        agents: Agents,
        tasks: Tasks,
        alarms: Alarms,
        now: ZonedDateTime,
    }

    impl Planner {
        fn new() -> Self {
            Self {
                agents: Agents::default(),
                tasks: Tasks::default(),
                alarms: Alarms::load(None),
                now: "2026-12-23T16:40[Asia/Shanghai]".parse().unwrap(),
            }
        }

        fn edit(&mut self, source: &str, args: serde_json::Value, now: i64) {
            let call = PlannerCall {
                id: 1,
                source: source.into(),
                name: "edit_planner".into(),
                args,
                allow: island_agents::server::Allow {
                    tasks: true,
                    alarms: true,
                },
            };
            let edits = planner::answer(
                &call,
                &mut self.tasks,
                &mut self.alarms,
                &self.now,
                &mut vec![],
            );
            self.agents.record(source, edits, now);
        }

        fn undo(&mut self, now: i64) -> Vec<Command> {
            let mut out = vec![];
            self.agents
                .undo(&mut self.tasks, &mut self.alarms, now, &mut out);
            out
        }

        fn cue(&self) -> Option<&Cue> {
            match self.agents.capsule(false, 0) {
                Some(Capsule::Edit(cue)) => Some(cue),
                _ => None,
            }
        }
    }

    #[test]
    fn progress_shows_over_music_for_a_while() {
        let mut a = Agents::default();
        a.set_sessions(vec![session(1, Phase::Working, 1, 0)], 0);
        assert!(a.wants_capsule(false, true, 0));
        assert_eq!(a.next(0), Some(FLASH));
        a.tick(FLASH);
        assert!(!a.wants_capsule(false, true, FLASH));
        assert!(a.wants_capsule(false, false, FLASH));
        let mut same = session(1, Phase::Working, 1, 0);
        same.detail = "build".into();
        a.set_sessions(vec![same], 6_000);
        assert!(!a.wants_capsule(false, true, 6_000));
        a.set_sessions(vec![session(1, Phase::Working, 2, 7_000)], 7_000);
        assert!(a.wants_capsule(false, true, 7_000));
    }

    #[test]
    fn finishing_shows_once_and_then_gives_way() {
        let mut a = Agents::default();
        a.set_sessions(vec![session(1, Phase::Working, 2, 1)], 1);
        a.set_sessions(vec![session(1, Phase::Idle, 2, 2)], 2);
        assert_eq!((shown(&a, 2), a.next(2)), (Some(1), Some(2 + DONE)));
        a.tick(2 + DONE);
        assert_eq!((shown(&a, 9_000), a.next(9_000)), (None, None));
        assert!(!a.wants_capsule(false, false, 9_000));
        assert_eq!(a.hero(9_000).map(|s| s.id), Some(1));
        a.set_sessions(vec![session(1, Phase::Idle, 2, 2)], 9_001);
        assert_eq!(shown(&a, 9_001), None);
    }

    #[test]
    fn a_turn_reported_only_when_over_still_shows() {
        let mut a = Agents::default();
        let mut s = session(1, Phase::Idle, 1, 0);
        for turn in [0, 60_000] {
            s.turn_at = turn;
            s.active_at = turn;
            a.set_sessions(vec![s.clone()], turn);
            assert_eq!(
                (shown(&a, turn), a.next(turn)),
                (Some(1), Some(turn + DONE))
            );
            a.tick(turn + DONE);
            assert_eq!(shown(&a, turn + DONE), None);
        }
    }

    #[test]
    fn a_clock_set_back_does_not_keep_things_on_the_island() {
        let mut p = Planner::new();
        p.edit("Codex", json!({ "todos": [{ "text": "a" }] }), T0);
        let a = &mut p.agents;
        a.set_edit_shown(true, false, T0);
        a.set_tools(vec![], T0);
        a.set_tools(vec![tool("codex")], T0);
        a.set_sessions(vec![session(1, Phase::Working, 1, T0)], T0);
        let back = T0 - 8 * 3_600_000;
        a.tick(back);
        a.tick(back + LINKED);
        assert!(matches!(
            a.capsule(false, back + LINKED),
            Some(Capsule::Session(_))
        ));
        assert!(!a.wants_capsule(false, true, back + LINKED));
        assert_eq!(shown(a, back + QUIET), None);
        p.edit("Codex", json!({ "todos": [{ "text": "b" }] }), T0);
        p.agents.tick(back);
        p.agents.tick(back + EDIT_KEEP);
        assert_eq!(p.cue(), None);
    }

    #[test]
    fn waiting_comes_first_everywhere() {
        let mut a = Agents::default();
        a.set_tools(vec![], 0);
        a.set_tools(vec![tool("codex")], 0);
        a.set_sessions(
            vec![
                session(1, Phase::Working, 1, 90),
                session(2, Phase::Waiting, 1, 10),
                session(3, Phase::Waiting, 1, 20),
            ],
            100,
        );
        assert_eq!(
            (shown(&a, 100), a.waiting().map(|s| s.id)),
            (Some(3), Some(3))
        );
        assert!(matches!(a.capsule(true, 100), Some(Capsule::Session(s)) if s.id == 3));
        assert!(a.wants_capsule(false, true, 99_999));
        let ids: Vec<_> = a.ordered().iter().map(|s| s.id).collect();
        assert_eq!(ids, [2, 3, 1]);
    }

    #[test]
    fn silent_sessions_leave_the_island() {
        let mut a = Agents::default();
        a.set_sessions(
            vec![
                session(1, Phase::Working, 1, 0),
                session(2, Phase::Working, 1, 60_000),
            ],
            60_000,
        );
        a.tick(60_000 + FLASH);
        assert_eq!(shown(&a, 70_000), Some(2));
        assert_eq!(a.next(70_000), Some(QUIET));
        assert_eq!(a.next(QUIET), Some(QUIET + 60_000));
        assert_eq!(shown(&a, QUIET + 60_000), None);
        assert_eq!(a.next(QUIET + 60_000), None);
        assert_eq!(stale_minutes(&a.sessions[0], STALE), None);
        assert_eq!(stale_minutes(&a.sessions[0], STALE + 60_000), Some(6));
    }

    #[test]
    fn a_session_gone_takes_its_flash_and_selection() {
        let mut a = Agents::default();
        a.set_sessions(vec![session(1, Phase::Working, 1, 0)], 0);
        a.selected = Some(1);
        assert_eq!(a.hero(0).map(|s| s.id), Some(1));
        a.set_sessions(vec![], 10);
        assert_eq!((a.selected, a.next(10)), (None, None));
        assert!(!a.wants_capsule(false, false, 10));
    }

    #[test]
    fn only_tools_met_later_are_announced() {
        let mut a = Agents::default();
        a.set_tools(vec![tool("codex")], 0);
        assert_eq!(a.capsule(false, 0), None);
        a.set_tools(vec![tool("codex"), tool("claude")], 5);
        assert_eq!(a.capsule(true, 5), Some(Capsule::Linked("CLAUDE")));
        assert!(a.wants_capsule(true, true, 5));
        a.tick(5 + LINKED);
        assert_eq!(a.capsule(false, 5 + LINKED), None);
        a.set_tools(vec![tool("codex")], 9_000);
        a.set_tools(vec![tool("codex"), tool("claude")], 9_001);
        assert_eq!(a.capsule(false, 9_001), Some(Capsule::Linked("CLAUDE")));
    }

    #[test]
    fn edits_merge_and_undo_together() {
        let mut p = Planner::new();
        p.edit("Codex", json!({ "todos": [{ "text": "a" }] }), 0);
        let id = p.tasks.list[0].id.clone();
        p.edit(
            "Codex",
            json!({ "todos": [{ "id": id, "done": true }] }),
            10,
        );
        let cue = p.cue().unwrap();
        assert_eq!(
            (cue.action, &cue.items[..]),
            (Action::Edit, &["a".into()][..])
        );
        assert_eq!(p.undo(20), [Command::Store("tasks", json!([]))]);
        assert!(p.cue().unwrap().undone && p.cue().unwrap().restored);
        assert!(p.undo(21).is_empty());
        assert_eq!(p.agents.next(21), Some(20 + UNDONE));
        p.agents.tick(20 + UNDONE);
        assert!(p.cue().is_none());
    }

    #[test]
    fn undo_admits_when_the_user_changed_it_all() {
        for gone in [true, false] {
            let mut p = Planner::new();
            p.edit("Codex", json!({ "todos": [{ "text": "a" }] }), 0);
            if gone {
                p.tasks.list.clear();
            } else {
                p.tasks.list[0].text = "b".into();
            }
            let kept = p.tasks.list.clone();
            assert!(p.undo(20).is_empty());
            assert_eq!(p.tasks.list, kept);
            let cue = p.cue().unwrap();
            assert!(cue.undone && !cue.restored);
        }
    }

    #[test]
    fn repeated_edits_of_one_item_count_once() {
        let mut p = Planner::new();
        p.edit(
            "Codex",
            json!({ "todos": [{ "text": "a" }, { "text": "b" }] }),
            0,
        );
        let id = p.tasks.list[0].id.clone();
        for change in [
            json!({ "id": id, "text": "c" }),
            json!({ "id": id, "delete": true }),
        ] {
            p.edit("Codex", json!({ "todos": [change] }), 10);
            assert_eq!(p.cue().unwrap().items, ["c", "b"]);
        }
        assert_eq!(p.undo(20), [Command::Store("tasks", json!([]))]);
    }

    #[test]
    fn edits_take_turns_and_only_count_while_seen() {
        let mut p = Planner::new();
        p.edit(
            "Codex",
            json!({ "todos": [{ "text": "a" }], "alarms": [{ "time": "07:00" }] }),
            0,
        );
        p.edit("Claude", json!({ "alarms": [{ "time": "08:00" }] }), 0);
        assert_eq!(p.agents.capsule(true, 0), None);
        assert_eq!(p.agents.next(0), Some(EDIT_KEEP));
        p.agents.set_edit_shown(true, false, 100);
        assert_eq!(p.agents.next(100), Some(100 + EDIT));
        p.agents.set_edit_shown(true, true, 200);
        p.agents.tick(50_000);
        assert_eq!(p.cue().unwrap().kind, Kind::Task);
        p.agents.set_edit_shown(true, false, 50_000);
        p.agents.tick(50_000 + EDIT);
        assert_eq!(p.cue().unwrap().kind, Kind::Alarm);
        assert_eq!(p.agents.next(56_000), Some(56_000 + EDIT));
        p.agents.tick(56_000 + EDIT);
        assert_eq!(p.cue().unwrap().source, "Claude");
        p.agents.set_edit_shown(false, false, 63_000);
        p.agents.tick(EDIT_KEEP);
        assert!(p.cue().is_none() && p.agents.next(EDIT_KEEP).is_none());
    }

    #[test]
    fn edits_after_an_undo_start_a_new_cue() {
        let mut p = Planner::new();
        p.edit("Codex", json!({ "todos": [{ "text": "a" }] }), 0);
        p.undo(1);
        p.edit("Codex", json!({ "todos": [{ "text": "b" }] }), 2);
        p.agents.tick(1 + UNDONE);
        let cue = p.cue().unwrap();
        assert!(!cue.undone);
        assert_eq!(cue.items, ["b"]);
    }

    #[test]
    fn texts_follow_the_phase() {
        let mut s = session(1, Phase::Working, 2, 0);
        s.count = Some(Count {
            done: 3,
            total: 9,
            unit: "个文件".into(),
        });
        assert_eq!(focus(&s, Lang::Zh), "写测试");
        assert_eq!(
            (counter(&s).as_deref(), amount(&s).as_deref()),
            (Some("2/2"), Some("3/9"))
        );
        s.stages.clear();
        assert_eq!((focus(&s, Lang::En), counter(&s)), ("Thinking", None));
        s.detail = "cargo test".into();
        assert_eq!(focus(&s, Lang::Zh), "cargo test");
        s.phase = Phase::Idle;
        assert_eq!((focus(&s, Lang::Zh), amount(&s)), ("已完成", None));
    }

    #[test]
    fn waiting_without_a_reason_shows_the_step_then_the_tool() {
        let mut s = session(1, Phase::Waiting, 2, 0);
        s.tool = "WebFetch".into();
        s.detail = "清理缓存".into();
        assert_eq!(focus(&s, Lang::Zh), "清理缓存");
        s.detail.clear();
        assert_eq!(focus(&s, Lang::Zh), "写测试");
        s.stages.clear();
        assert_eq!(focus(&s, Lang::Zh), "WebFetch");
        s.tool.clear();
        assert_eq!(focus(&s, Lang::Zh), "在 Agent 中确认");
        assert_eq!(focus(&s, Lang::En), "Review in agent");
    }

    #[test]
    fn asking_names_the_tool_when_there_are_several() {
        let mut a = Agents::default();
        let mut s = session(1, Phase::Waiting, 1, 0);
        s.ask = "plan".into();
        a.set_sessions(vec![s.clone()], 0);
        assert_eq!(a.asking(&s, Lang::Zh), "p1 等待确认计划");
        let mut other = session(2, Phase::Working, 1, 0);
        other.source = "Claude Code".into();
        a.set_sessions(vec![s.clone(), other.clone()], 0);
        assert_eq!(a.asking(&s, Lang::En), "Codex needs approval");
        assert_eq!(a.asking(&other, Lang::En), "p2");
    }

    struct Run {
        agents: Agents,
        s: AgentSession,
        now: i64,
    }

    const T0: i64 = 1_800_000_000_000;

    impl Run {
        fn new() -> Self {
            let mut s = session(1, Phase::Working, 1, T0);
            s.stages.clear();
            s.turn_at = T0;
            let mut run = Self {
                agents: Agents::default(),
                s,
                now: T0,
            };
            run.send();
            run
        }

        fn send(&mut self) {
            self.agents.set_sessions(vec![self.s.clone()], self.now);
        }

        fn report(&mut self, stages: &str, step: usize, count: Option<(u32, u32)>) {
            self.s.stages = stages.chars().map(String::from).collect();
            self.s.step = step;
            self.s.count = count.map(|(done, total)| Count {
                done,
                total,
                unit: "小步".into(),
            });
            self.send();
        }

        fn phase(&mut self, phase: Phase) {
            self.s.phase = phase;
            self.send();
        }

        fn turn(&mut self) {
            self.s.turn_at = self.now;
            self.report("", 1, None);
        }

        fn wait(&mut self, minutes: i64) {
            for _ in 0..minutes {
                self.now += 60_000;
                self.agents.tick(self.now);
            }
        }

        fn sleep(&mut self, by: i64) {
            self.now += by;
            self.agents.tick(self.now);
        }

        fn spent(&self) -> Option<i64> {
            self.agents.spent(&self.agents.sessions[0], self.now)
        }

        /// 填充比例须与数字一致
        #[track_caller]
        fn filled(&self, want: f32) {
            let s = &self.agents.sessions[0];
            let part = |text: Option<String>| {
                text.map(|text| {
                    let (a, b) = text.split_once('/').unwrap();
                    (a.parse::<f32>().unwrap(), b.parse::<f32>().unwrap())
                })
            };
            let (step, all) = part(counter(s)).unwrap_or((1.0, 1.0));
            let (done, total) = part(amount(s)).unwrap_or((0.0, 1.0));
            let shown = (step - 1.0 + done / total) / all;
            let bar = progress(s) / segments(s) as f32;
            assert!((bar - shown).abs() < 1e-6, "条 {bar} 数字 {shown}");
            assert!((bar - want).abs() < 1e-3, "条 {bar} 应为 {want}");
        }
    }

    #[test]
    fn small_steps_fill_only_the_current_segment() {
        let mut r = Run::new();
        r.report("abcde", 2, None);
        r.filled(0.2);
        for done in 0..=8 {
            r.report("abcde", 2, Some((done, 8)));
            r.filled(0.2 + 0.2 * done as f32 / 8.0);
        }
        r.report("abcde", 3, None);
        r.filled(0.4);
        r.report("abcde", 3, Some((3, 6)));
        r.filled(0.5);
        r.report("abcde", 3, Some((3, 12)));
        r.filled(0.45);
    }

    #[test]
    fn longer_plans_and_redone_steps_go_back() {
        let mut r = Run::new();
        r.report("abcde", 2, Some((4, 8)));
        r.filled(0.3);
        r.report("abcdefg", 2, Some((4, 8)));
        r.filled(1.5 / 7.0);
        r.report("abxcdefg", 2, Some((4, 8)));
        r.filled(1.5 / 8.0);
        r.report("abc", 3, None);
        r.filled(2.0 / 3.0);
        r.report("abc", 1, None);
        r.filled(0.0);
        r.phase(Phase::Idle);
        let s = &r.agents.sessions[0];
        assert_eq!((progress(s), segments(s)), (3.0, 3));
    }

    #[test]
    fn step_time_counts_whole_minutes_from_the_first_report() {
        let mut r = Run::new();
        r.wait(3);
        r.report("abc", 1, Some((0, 4)));
        assert_eq!(r.spent(), None);
        r.wait(1);
        assert_eq!(r.spent(), Some(1));
        r.report("abc", 1, Some((2, 4)));
        r.wait(75);
        assert_eq!(r.spent(), Some(76));
        r.report("abc", 2, None);
        assert_eq!(r.spent(), None);
        r.wait(2);
        assert_eq!(r.spent(), Some(2));
        r.report("abc", 1, None);
        assert_eq!(r.spent(), None);
    }

    #[test]
    fn step_time_stops_while_waiting_or_only_muted() {
        let mut r = Run::new();
        r.report("abc", 1, None);
        r.wait(2);
        r.phase(Phase::Waiting);
        assert_eq!(r.spent(), None);
        r.wait(7);
        r.s.muted = true;
        r.phase(Phase::Working);
        r.wait(9);
        assert_eq!(r.spent(), Some(2));
        r.s.muted = false;
        r.send();
        r.wait(1);
        assert_eq!(r.spent(), Some(3));
    }

    #[test]
    fn the_same_step_keeps_its_time_wherever_it_moves() {
        let mut r = Run::new();
        r.report("abc", 1, None);
        r.report("abc", 2, None);
        r.wait(5);
        r.report("axbc", 3, None);
        assert_eq!(r.spent(), Some(5), "前面插了一步");
        r.report("caxb", 4, None);
        assert_eq!(r.spent(), Some(5), "换了顺序");
        r.report("caxb", 4, Some((1, 9)));
        r.report("caxb", 4, Some((1, 20)));
        assert_eq!(r.spent(), Some(5), "总数变了");
        r.report("caxB", 4, None);
        assert_eq!(r.spent(), Some(5), "改了名字");
        r.report("caxyB", 4, None);
        assert_eq!(r.spent(), None, "先做新插的一步");
    }

    #[test]
    fn unknown_starts_show_no_time_until_the_next_step() {
        for (step, count) in [(2, None), (1, Some((1, 4)))] {
            let mut r = Run::new();
            r.report("abcd", step, count);
            r.wait(4);
            assert_eq!(r.spent(), None);
            r.report("abcd", step, Some((2, 4)));
            r.wait(4);
            assert_eq!(r.spent(), None);
            r.report("abcd", step + 1, None);
            r.wait(4);
            assert_eq!(r.spent(), Some(4));
        }
    }

    #[test]
    fn a_session_restored_after_a_restart_is_not_news() {
        let mut done = session(1, Phase::Idle, 2, T0);
        done.turn_at = T0;
        let mut a = Agents::default();
        a.set_sessions(vec![done], T0 + 20_000);
        assert_eq!(shown(&a, T0 + 20_000), None);
        assert_eq!(a.next(T0 + 20_000), None);

        let mut r = Run::new();
        r.agents = Agents::default();
        r.now += 40 * 60_000;
        r.report("abc", 1, None);
        r.wait(4);
        assert_eq!(r.spent(), None);
        r.report("abc", 2, None);
        r.wait(4);
        assert_eq!(r.spent(), Some(4));
    }

    #[test]
    fn a_new_turn_starts_over() {
        let mut r = Run::new();
        r.report("abc", 1, Some((0, 4)));
        r.wait(6);
        r.phase(Phase::Idle);
        r.wait(6);
        r.s.phase = Phase::Working;
        r.turn();
        r.filled(0.0);
        r.report("abc", 1, None);
        r.filled(0.0);
        r.wait(1);
        assert_eq!(r.spent(), Some(1));
    }

    #[test]
    fn sleep_and_clock_changes_are_not_work() {
        let mut r = Run::new();
        r.report("abc", 1, None);
        r.wait(3);
        r.now += 9 * 3_600_000;
        assert_eq!(r.spent(), Some(3), "刚醒来 还没走表");
        r.agents.tick(r.now);
        r.wait(1);
        assert_eq!(r.spent(), Some(4));
        r.sleep(-5 * 3_600_000);
        assert_eq!(r.spent(), Some(4));
        r.now += 8 * 3_600_000;
        r.report("abc", 1, Some((1, 4)));
        r.wait(1);
        assert_eq!(r.spent(), Some(5));
    }

    #[test]
    fn closing_a_reminder_does_not_announce_progress() {
        let mut r = Run::new();
        r.report("abc", 1, None);
        r.phase(Phase::Waiting);
        r.wait(1);
        r.s.muted = true;
        r.phase(Phase::Working);
        assert!(r.agents.waiting().is_none());
        assert!(!r.agents.wants_capsule(false, true, r.now));
    }

    #[test]
    fn repeated_stage_names_get_their_own_key() {
        let stages = ["测试", "修复", "测试"].map(String::from);
        assert_eq!(stage_key(&stages, 0), ("测试", 0));
        assert_eq!(stage_key(&stages, 2), ("测试", 1));
    }
}
