use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

const MAX_DENIED: usize = 20;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Phase {
    #[default]
    Idle,
    Working,
    Waiting,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AgentSession {
    pub id: u64,
    pub source: String,
    pub project: String,
    /// 用户或 Agent 起的名字 可空
    pub title: String,
    pub phase: Phase,
    pub tool: String,
    pub detail: String,
    pub ask: String,
    /// 提醒已关 实际仍在等
    pub muted: bool,
    pub stages: Vec<String>,
    pub step: usize,
    pub count: Option<Count>,
    pub denied: Vec<String>,
    /// 只随上报更新
    pub updated_at: i64,
    pub active_at: i64,
    pub turn_at: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Count {
    pub done: u32,
    pub total: u32,
    pub unit: String,
}

impl AgentSession {
    pub fn name(&self) -> &str {
        if self.title.is_empty() {
            &self.project
        } else {
            &self.title
        }
    }

    fn apply(&mut self, frame: &Value, now: i64) {
        let field = |k: &str| frame[k].as_str().unwrap_or_default().to_string();
        if let Some(name) = last_segment(&field("cwd")) {
            self.project = name;
        }
        if let Some(title) = frame["title"].as_str() {
            self.title = title.into();
        }
        self.active_at = now;
        match frame["t"].as_str().unwrap_or_default() {
            // 干活途中补充需求不清进度
            "turn" if self.phase == Phase::Idle => self.begin(now),
            "report" => {
                if self.phase == Phase::Idle {
                    self.begin(now);
                }
                self.stages = serde_json::from_value(frame["stages"].clone()).unwrap_or_default();
                self.step = frame["step"].as_u64().unwrap_or(1) as usize;
                self.count = serde_json::from_value(frame.clone()).ok();
                self.updated_at = now;
                // 同批的工具可能还在跑
                if frame["finished"] == true {
                    self.settle(Phase::Idle);
                } else if self.phase == Phase::Waiting || self.muted {
                    self.settle(Phase::Working);
                }
            }
            "tool" => {
                self.settle(Phase::Working);
                self.tool = field("tool");
                self.detail = field("detail");
            }
            // 旧版接入程序收工后还会来一次
            "thinking" if self.phase != Phase::Idle => self.settle(Phase::Working),
            "waiting" => {
                if self.phase == Phase::Idle {
                    self.begin(now);
                }
                self.settle(Phase::Waiting);
                self.ask = match field("ask") {
                    // 命令 hook 不带原因
                    ask if ask.is_empty() => "permission".into(),
                    ask => ask,
                };
                self.tool = field("tool");
                self.detail = field("detail");
            }
            "turn" | "resume" if self.phase == Phase::Waiting || self.muted => {
                self.settle(Phase::Working);
            }
            "denied" => {
                let what = field("detail");
                self.denied
                    .push(if what.is_empty() { field("tool") } else { what });
                if self.denied.len() > MAX_DENIED {
                    self.denied.remove(0);
                }
            }
            "stop" => self.settle(Phase::Idle),
            _ => {}
        }
    }

    fn begin(&mut self, now: i64) {
        self.settle(Phase::Working);
        self.stages.clear();
        self.step = 1;
        self.count = None;
        self.denied.clear();
        self.turn_at = now;
        self.updated_at = now;
    }

    fn settle(&mut self, phase: Phase) {
        self.phase = phase;
        self.muted = false;
        self.ask.clear();
        self.tool.clear();
        self.detail.clear();
    }
}

fn last_segment(path: &str) -> Option<String> {
    path.rsplit(['/', '\\'])
        .find(|s| !s.is_empty())
        .map(String::from)
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AgentTool {
    pub id: String,
    pub name: String,
    pub online: bool,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct Client {
    /// 空串不进工具列表
    pub id: String,
    pub source: String,
    pub cwd: String,
    pub host: Option<u32>,
    /// 只有命令 hook 会带 由近到远
    pub hosts: Vec<u32>,
    /// 重连后不变 旧版不带
    pub key: String,
    #[serde(skip)]
    pub conn: u64,
}

#[derive(Debug, Default)]
pub struct Hub {
    clients: BTreeMap<u64, Client>,
    sessions: BTreeMap<u64, AgentSession>,
    known: Vec<AgentTool>,
}

impl Hub {
    pub fn new(known: Vec<AgentTool>) -> Self {
        Self {
            known,
            ..Default::default()
        }
    }

    pub fn sessions(&self) -> Vec<AgentSession> {
        self.sessions.values().cloned().collect()
    }

    pub fn tools(&self) -> Vec<AgentTool> {
        self.known
            .iter()
            .map(|t| AgentTool {
                online: self.online(&t.id),
                ..t.clone()
            })
            .collect()
    }

    fn online(&self, tool: &str) -> bool {
        self.clients.values().any(|c| c.id == tool)
    }

    /// 返回会话号 重连的沿用原来的
    pub fn join(&mut self, conn: u64, client: Client) -> u64 {
        if !client.id.is_empty() {
            self.known.retain(|t| t.id != client.id);
            self.known.push(AgentTool {
                id: client.id.clone(),
                name: client.source.clone(),
                online: true,
            });
        }
        let same = |c: &Client| !c.key.is_empty() && c.key == client.key;
        let known = self.clients.iter().find(|(_, c)| same(c));
        let id = known.map_or(conn, |(id, _)| *id);
        self.clients.insert(id, Client { conn, ..client });
        id
    }

    pub fn holds(&self, id: u64, conn: u64) -> bool {
        self.clients.get(&id).is_some_and(|c| c.conn == conn)
    }

    pub fn leave(&mut self, conn: u64) {
        self.clients.remove(&conn);
        self.sessions.remove(&conn);
    }

    pub fn source(&self, conn: u64) -> &str {
        self.clients.get(&conn).map_or("", |c| &c.source)
    }

    pub fn frame(&mut self, conn: u64, frame: &Value, now: i64) {
        match frame["t"].as_str() {
            Some("abort") => {
                self.sessions.remove(&conn);
                return;
            }
            Some("mute") => {
                let s = self.sessions.get_mut(&conn);
                if let Some(s) = s.filter(|s| s.phase == Phase::Waiting) {
                    s.settle(Phase::Working);
                    s.muted = true;
                }
                return;
            }
            _ => {}
        }
        if frame["snapshot"] == true {
            if let Ok(s) = AgentSession::deserialize(frame) {
                self.sessions.insert(conn, AgentSession { id: conn, ..s });
            }
            return;
        }
        // 清掉的会话等下一次上报再出现
        if matches!(frame["t"].as_str(), Some("turn" | "report" | "waiting")) {
            if let Some(client) = self.clients.get(&conn) {
                self.sessions.entry(conn).or_insert_with(|| AgentSession {
                    id: conn,
                    source: client.source.clone(),
                    project: last_segment(&client.cwd).unwrap_or_default(),
                    ..Default::default()
                });
            }
        }
        if let Some(s) = self.sessions.get_mut(&conn) {
            s.apply(frame, now);
        }
    }

    pub fn snapshot(&self, id: u64) -> Option<Value> {
        let s = self.sessions.get(&id)?;
        let mut frame = json!(s);
        frame["snapshot"] = true.into();
        // 旧版岛按此显示
        frame["t"] = match s.phase {
            Phase::Working => "report",
            Phase::Waiting => "waiting",
            Phase::Idle => "idle",
        }
        .into();
        Some(frame)
    }

    pub fn hook(&mut self, hosts: &[u32], frame: &Value, now: i64) -> Option<u64> {
        let id = self.owner(hosts)?;
        self.frame(id, frame, now);
        Some(id)
    }

    /// 返回等效的帧
    pub fn settle(&mut self, id: u64) -> Value {
        let s = self.sessions.get(&id);
        let waiting = s.is_some_and(|s| s.phase == Phase::Waiting);
        let frame = json!({ "t": if waiting { "mute" } else { "abort" } });
        self.frame(id, &frame, 0);
        frame
    }

    pub fn forget(&mut self, tool: &str) {
        if !self.online(tool) {
            self.known.retain(|t| t.id != tool);
        }
    }

    /// 同一工具开了多个会话则不认
    fn owner(&self, hosts: &[u32]) -> Option<u64> {
        let same = |host: &u32| {
            let same = self.clients.iter().filter(|(_, c)| c.host == Some(*host));
            same.map(|(id, _)| *id).collect::<Vec<_>>()
        };
        match hosts.iter().map(same).find(|ids| !ids.is_empty())?[..] {
            [id] => Some(id),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn hub() -> Hub {
        let mut hub = Hub::default();
        hub.join(
            1,
            Client {
                id: "codex".into(),
                source: "Codex".into(),
                cwd: r"C:\code\top-island".into(),
                host: Some(100),
                ..Default::default()
            },
        );
        hub
    }

    fn report(stages: &[&str], step: usize) -> Value {
        json!({ "t": "report", "stages": stages, "step": step, "finished": false })
    }

    #[test]
    fn title_replaces_the_folder_name_and_survives_other_frames() {
        let mut hub = hub();
        let mut r = report(&["a"], 1);
        r["cwd"] = "/home/me/top-island".into();
        hub.frame(1, &r, 1);
        assert_eq!(hub.sessions()[0].name(), "top-island");
        r["title"] = "迁移到 GPUI".into();
        hub.frame(1, &r, 2);
        hub.frame(1, &json!({ "t": "thinking" }), 3);
        assert_eq!(hub.sessions()[0].name(), "迁移到 GPUI");
    }

    #[test]
    fn follow_up_mid_turn_keeps_progress_but_new_turn_clears_it() {
        let mut hub = hub();
        let turn = json!({ "t": "turn" });
        hub.frame(1, &turn, 1);
        hub.frame(1, &report(&["a", "b"], 2), 2);
        hub.frame(1, &turn, 3);
        assert_eq!(hub.sessions()[0].stages.len(), 2);
        hub.frame(1, &json!({ "t": "stop" }), 4);
        assert_eq!(hub.sessions()[0].phase, Phase::Idle);
        assert_eq!(hub.sessions()[0].stages.len(), 2);
        hub.frame(1, &turn, 5);
        assert!(hub.sessions()[0].stages.is_empty());
    }

    #[test]
    fn reports_alone_start_and_end_a_turn() {
        let mut hub = hub();
        hub.frame(1, &report(&["a", "b"], 1), 1);
        assert_eq!(hub.sessions()[0].phase, Phase::Working);
        assert_eq!(hub.sessions()[0].project, "top-island");
        let mut last = report(&["a", "b"], 2);
        last["finished"] = true.into();
        hub.frame(1, &last, 9);
        let s = &hub.sessions()[0];
        assert_eq!((s.phase, s.turn_at), (Phase::Idle, 1));
    }

    #[test]
    fn report_keeps_the_tool_running_beside_it() {
        let mut hub = hub();
        hub.frame(1, &json!({ "t": "turn" }), 1);
        hub.frame(
            1,
            &json!({ "t": "tool", "tool": "Bash", "detail": "build" }),
            1,
        );
        hub.frame(1, &report(&["a"], 1), 2);
        let s = &hub.sessions()[0];
        assert_eq!((s.tool.as_str(), s.detail.as_str()), ("Bash", "build"));
    }

    #[test]
    fn activity_does_not_count_as_progress() {
        let mut hub = hub();
        hub.frame(1, &report(&["a"], 1), 1);
        hub.frame(1, &json!({ "t": "thinking" }), 5);
        let s = &hub.sessions()[0];
        assert_eq!((s.updated_at, s.active_at), (1, 5));
    }

    #[test]
    fn count_is_gone_with_the_next_report() {
        let mut hub = hub();
        let mut r = report(&["a", "b"], 1);
        r["done"] = 12.into();
        r["total"] = 30.into();
        r["unit"] = "files".into();
        hub.frame(1, &r, 1);
        let count = Count {
            done: 12,
            total: 30,
            unit: "files".into(),
        };
        assert_eq!(hub.sessions()[0].count, Some(count));
        hub.frame(1, &report(&["a", "b"], 2), 2);
        assert_eq!(hub.sessions()[0].count, None);
    }

    #[test]
    fn hook_after_the_last_report_does_not_reopen_the_turn() {
        let mut hub = hub();
        let mut last = report(&["a"], 1);
        last["finished"] = true.into();
        hub.frame(1, &last, 1);
        hub.frame(1, &json!({ "t": "thinking" }), 2);
        assert_eq!(hub.sessions()[0].phase, Phase::Idle);
    }

    #[test]
    fn new_message_ends_the_wait_but_keeps_progress() {
        let mut hub = hub();
        hub.frame(1, &report(&["a", "b"], 2), 1);
        hub.frame(1, &json!({ "t": "waiting" }), 2);
        hub.frame(1, &json!({ "t": "turn" }), 3);
        let s = &hub.sessions()[0];
        assert_eq!((s.phase, s.ask.as_str()), (Phase::Working, ""));
        assert_eq!((s.stages.len(), s.step), (2, 2));
    }

    #[test]
    fn cleared_session_returns_only_on_a_report() {
        let mut hub = hub();
        hub.frame(1, &report(&["a"], 1), 1);
        hub.settle(1);
        hub.frame(1, &json!({ "t": "thinking" }), 2);
        assert!(hub.sessions().is_empty());
        hub.frame(1, &report(&["a"], 1), 3);
        assert_eq!(hub.sessions().len(), 1);
    }

    #[test]
    fn aborted_turn_is_gone_until_the_next_one() {
        let mut hub = hub();
        hub.frame(1, &report(&["a", "b"], 2), 1);
        hub.frame(1, &json!({ "t": "abort" }), 2);
        assert!(hub.sessions().is_empty());
        hub.frame(1, &json!({ "t": "thinking" }), 3);
        assert!(hub.sessions().is_empty());
        hub.frame(1, &json!({ "t": "turn" }), 4);
        let s = &hub.sessions()[0];
        assert_eq!((s.phase, s.stages.len()), (Phase::Working, 0));
    }

    #[test]
    fn settling_a_waiting_session_only_mutes_it() {
        let ask = json!({ "t": "waiting", "ask": "permission" });
        for next in ["tool", "resume", "thinking", "report"] {
            let mut hub = hub();
            hub.frame(1, &ask, 1);
            hub.settle(1);
            let s = &hub.sessions()[0];
            assert_eq!(
                (s.phase, s.ask.as_str(), s.muted),
                (Phase::Working, "", true)
            );
            hub.frame(1, &json!({ "t": next }), 2);
            assert!(!hub.sessions()[0].muted, "{next}");
        }
    }

    #[test]
    fn older_islands_can_still_read_a_snapshot() {
        let mut hub = hub();
        hub.frame(1, &report(&["a", "b"], 2), 1);
        let f = hub.snapshot(1).unwrap();
        assert_eq!((&f["t"], &f["step"]), (&json!("report"), &json!(2)));
        assert_eq!(f["stages"], json!(["a", "b"]));
        hub.frame(1, &json!({ "t": "waiting", "ask": "plan" }), 2);
        let f = hub.snapshot(1).unwrap();
        assert_eq!((&f["t"], &f["ask"]), (&json!("waiting"), &json!("plan")));
        hub.frame(1, &json!({ "t": "stop" }), 3);
        assert_eq!(hub.snapshot(1).unwrap()["t"], "idle");
    }

    #[test]
    fn a_client_that_comes_back_takes_over_its_session() {
        let mut hub = Hub::default();
        let client = |key: &str| Client {
            key: key.into(),
            ..Default::default()
        };
        assert_eq!(hub.join(1, client("a")), 1);
        assert_eq!(hub.join(2, client("a")), 1);
        assert!(hub.holds(1, 2) && !hub.holds(1, 1));
        assert_eq!(hub.join(3, client("")), 3);
        assert_eq!(hub.join(4, client("")), 4);
    }

    #[test]
    fn words_never_change_the_phase() {
        let mut hub = hub();
        hub.frame(1, &report(&["等待授权", "已完成", "failed"], 2), 1);
        let tool = json!({ "t": "tool", "tool": "Bash", "detail": "waiting for approval, done" });
        hub.frame(1, &tool, 2);
        assert_eq!(hub.sessions()[0].phase, Phase::Working);
    }

    #[test]
    fn tools_stay_listed_after_leaving_and_only_offline_ones_can_go() {
        let mut hub = hub();
        hub.join(2, Client::default());
        assert_eq!(hub.tools().len(), 1);
        hub.forget("codex");
        assert!(hub.tools()[0].online);
        hub.leave(1);
        assert!(!hub.tools()[0].online);
        hub.forget("codex");
        assert!(hub.tools().is_empty());
    }

    #[test]
    fn command_hook_finds_the_session_under_the_same_host() {
        let mut hub = hub();
        hub.join(
            2,
            Client {
                host: Some(200),
                ..Default::default()
            },
        );
        assert_eq!(hub.owner(&[300, 200, 7, 1]), Some(2));
        // 只有终端是共同祖先
        assert_eq!(hub.owner(&[400, 7, 1]), None);
        hub.join(
            3,
            Client {
                host: Some(200),
                ..Default::default()
            },
        );
        assert_eq!(hub.owner(&[300, 200, 100, 1]), None);
    }
}
