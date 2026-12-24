use std::time::{Duration, Instant};

use serde_json::{json, Value};

const REPORT_TOOL: &str = "mcp__plugin_top-island_agents__report_progress";
const REMIND_AFTER: Duration = Duration::from_secs(300);
const REMINDER: &str = "The user's progress display has had no update for a while. \
Together with your next tool call, call report_progress with step, done and total. \
If nothing can be counted, split the rest of this stage into small steps \
(unit '小步' or 'steps') and count those. stages stays the same.";
const REMINDER_NO_STAGES: &str = "The user's progress display is still empty. \
Together with your next tool call, call report_progress with title, stages and step.";
const NEED_STAGES: &str = "Not shown: no stages yet. Send stages together with step.";
pub const FINISH_HINT: &str = "When all the work is done, make one last call with finished: true.";
const TOO_LONG: &str =
    "ok. Names over 12 Chinese characters or 24 letters are cut off on the display.";
/// 汉字占 2 与提示里的上限一致
const NAME_WIDTH: usize = 24;
const MAX_STAGES: usize = 20;
const MAX_CHARS: usize = 200;

#[derive(Debug, Default)]
pub struct Outcome {
    pub frame: Option<Value>,
    pub reply: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Turn {
    Working,
    /// 同批的工具可能还在跑
    Finished,
    Ended,
}

#[derive(Debug)]
pub struct Session {
    turn: Turn,
    /// 上报 开工 答复里最近的
    quiet_since: Instant,
    reminded: bool,
    stages: Vec<String>,
    step: usize,
    title: String,
    /// 用户起的名字优先
    named: String,
    /// 子代理即将发起的上报
    subagent_calls: Vec<String>,
    /// 主会话为空串
    asking: Option<String>,
    /// 配了 hook 却没收到过
    silent_hooks: bool,
    warned_long: bool,
}

impl Session {
    pub fn new(hooks: bool, now: Instant) -> Self {
        Self {
            turn: Turn::Working,
            quiet_since: now,
            reminded: false,
            stages: Vec::new(),
            step: 1,
            title: String::new(),
            named: String::new(),
            subagent_calls: Vec::new(),
            asking: None,
            silent_hooks: hooks,
            warned_long: false,
        }
    }

    pub fn on_report(&mut self, args: &Value, call: Option<&str>, now: Instant) -> Outcome {
        let ok = || Outcome {
            reply: "ok".into(),
            ..Default::default()
        };
        if let Some(i) = call.and_then(|c| self.subagent_calls.iter().position(|s| s == c)) {
            self.subagent_calls.remove(i);
            return ok();
        }
        let parsed = args["stages"].as_str().map(serde_json::from_str::<Value>);
        let list = parsed.and_then(Result::ok);
        let list = list.as_ref().unwrap_or(&args["stages"]).as_array();
        if let Some(list) = list.filter(|l| !l.is_empty()) {
            self.stages = list
                .iter()
                .filter_map(Value::as_str)
                .take(MAX_STAGES)
                .map(clip)
                .collect();
        }
        if let Some(title) = args["title"].as_str() {
            self.title = clip(title);
        }
        if self.stages.is_empty() {
            return Outcome {
                reply: NEED_STAGES.into(),
                ..Default::default()
            };
        }
        let step = int(&args["step"]).map_or(self.step, |n| n as usize);
        self.step = step.clamp(1, self.stages.len());
        self.quiet_since = now;
        self.reminded = false;
        let finished = flag(&args["finished"]);
        self.turn = if finished {
            Turn::Finished
        } else {
            Turn::Working
        };
        let mut frame = json!({
            "t": "report",
            "title": self.name(),
            "stages": self.stages,
            "step": self.step,
            "finished": finished,
        });
        if let Some((done, total)) = count(args) {
            frame["done"] = done.into();
            frame["total"] = total.into();
            frame["unit"] = clip(args["unit"].as_str().unwrap_or_default()).into();
        }
        Outcome {
            frame: Some(frame),
            reply: if std::mem::take(&mut self.silent_hooks) {
                FINISH_HINT.into()
            } else if !self.warned_long && self.stages.iter().any(|s| width(s) > NAME_WIDTH) {
                self.warned_long = true;
                TOO_LONG.into()
            } else {
                "ok".into()
            },
        }
    }

    /// 缺省字段替换后是空串
    pub fn on_hook(&mut self, args: &Value, now: Instant) -> Outcome {
        let field = |k: &str| args[k].as_str().unwrap_or_default();
        let event = field("event");
        let agent = field("agent");
        let tool = field("tool");
        let main = agent.is_empty();
        let other_asking = self.asking.as_deref().is_some_and(|a| a != agent);
        self.silent_hooks = false;
        let mut out = Outcome::default();
        let base = |t: &str| json!({ "t": t, "cwd": field("cwd") });

        match event {
            "UserPromptSubmit" => {
                if self.turn != Turn::Working {
                    self.stages.clear();
                    self.step = 1;
                }
                self.turn = Turn::Working;
                self.quiet_since = now;
                self.reminded = false;
                self.asking = None;
                self.named = clip(field("title"));
                let mut turn = base("turn");
                turn["title"] = self.name().into();
                out.frame = Some(turn);
            }
            "PreToolUse" if tool == REPORT_TOOL => {
                if !main {
                    self.subagent_calls.push(field("id").to_string());
                }
                out.reply = json!({ "hookSpecificOutput": {
                    "hookEventName": "PreToolUse",
                    "permissionDecision": "allow",
                }})
                .to_string();
            }
            "PreToolUse" if ask_kind(tool) != "permission" => {
                out.frame = Some(self.wait(args));
            }
            "PermissionRequest" => out.frame = Some(self.wait(args)),
            // 沙箱的网络请求只有这一种信号
            "Notification" if self.asking.is_none() => out.frame = Some(self.wait(args)),
            "PermissionDenied" => {
                out.frame = Some(json!({ "t": "denied", "tool": tool, "detail": detail(args) }));
            }
            "PreToolUse" if main && !other_asking => {
                self.answered(now);
                if self.turn != Turn::Finished {
                    self.turn = Turn::Working;
                    out.frame = Some(json!({
                        "t": "tool",
                        "tool": tool,
                        "detail": detail(args),
                        "cwd": field("cwd"),
                    }));
                }
            }
            "PostToolBatch" | "PostToolUse" if main && !other_asking => {
                self.answered(now);
                if self.turn == Turn::Working {
                    out.frame = Some(base("thinking"));
                }
                if !self.reminded && now - self.quiet_since >= REMIND_AFTER {
                    self.reminded = true;
                    out.reply = json!({ "hookSpecificOutput": {
                        "hookEventName": event,
                        "additionalContext": if self.stages.is_empty() {
                            REMINDER_NO_STAGES
                        } else {
                            REMINDER
                        },
                    }})
                    .to_string();
                }
            }
            // 子代理的授权有了结果
            "PreToolUse" | "PostToolBatch" | "PostToolUse" | "SubagentStop"
                if self.asking.as_deref() == Some(agent) =>
            {
                self.answered(now);
                out.frame = Some(base("resume"));
            }
            // 后台子代理做完会再叫醒
            "Stop" if main && has_background_agent(field("background")) => {
                if self.turn != Turn::Working {
                    self.turn = Turn::Ended;
                } else if self.asking.is_none() {
                    out.frame = Some(base("thinking"));
                }
            }
            "Stop" if main => {
                self.asking = None;
                self.turn = Turn::Ended;
                out.frame = Some(base("stop"));
            }
            "StopFailure" | "Interrupt" if main => {
                self.asking = None;
                self.turn = Turn::Ended;
                out.frame = Some(base("abort"));
            }
            _ => {}
        }
        out
    }

    fn name(&self) -> &str {
        if self.named.is_empty() {
            &self.title
        } else {
            &self.named
        }
    }

    fn answered(&mut self, now: Instant) {
        if self.asking.take().is_some() {
            self.quiet_since = now;
        }
    }

    fn wait(&mut self, args: &Value) -> Value {
        self.turn = Turn::Working;
        self.asking = Some(args["agent"].as_str().unwrap_or_default().to_string());
        let tool = args["tool"].as_str().unwrap_or_default();
        json!({ "t": "waiting", "ask": ask_kind(tool), "tool": tool, "detail": detail(args) })
    }
}

fn width(s: &str) -> usize {
    s.chars().map(|c| if c.is_ascii() { 1 } else { 2 }).sum()
}

fn has_background_agent(tasks: &str) -> bool {
    serde_json::from_str::<Value>(tasks).is_ok_and(|v| {
        v.as_array().is_some_and(|list| {
            list.iter().any(|t| {
                matches!(
                    t["type"].as_str(),
                    Some("subagent" | "workflow" | "teammate")
                )
            })
        })
    })
}

fn ask_kind(tool: &str) -> &'static str {
    match tool {
        "AskUserQuestion" => "question",
        "ExitPlanMode" => "plan",
        _ => "permission",
    }
}

fn detail(args: &Value) -> String {
    let field = |k: &str| args[k].as_str().unwrap_or_default();
    // 计划是整篇 Markdown
    let mut plan = field("plan")
        .lines()
        .map(|l| l.trim_start_matches(['#', ' ']).trim());
    if let Some(title) = plan.find(|l| !l.is_empty()) {
        return clip(title);
    }
    for key in ["question", "detail", "message"] {
        if !field(key).is_empty() {
            return clip(field(key));
        }
    }
    // Codex 缺字段的占位符会报错
    for key in ["description", "command"] {
        if let Some(text) = args["input"][key].as_str().filter(|t| !t.is_empty()) {
            return clip(text);
        }
    }
    clip(field("path").rsplit(['/', '\\']).next().unwrap_or_default())
}

fn count(args: &Value) -> Option<(u64, u64)> {
    let (done, total) = (int(&args["done"])?, int(&args["total"])?);
    (total > 0 && done <= total).then_some((done, total))
}

/// 有的模型把整数写成字符串
fn int(v: &Value) -> Option<u64> {
    v.as_u64().or_else(|| v.as_str()?.trim().parse().ok())
}

fn flag(v: &Value) -> bool {
    v == true || v == "true"
}

fn clip(s: &str) -> String {
    let line = s.split_whitespace().collect::<Vec<_>>().join(" ");
    line.chars().take(MAX_CHARS).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(start: Instant, secs: u64) -> Instant {
        start + Duration::from_secs(secs)
    }

    fn frame(out: Outcome) -> Value {
        out.frame.expect("frame")
    }

    #[test]
    fn stages_are_remembered_between_reports() {
        let t = Instant::now();
        let mut s = Session::new(true, t);
        s.on_report(&json!({ "stages": ["a", "b", "c"], "step": 1 }), None, t);
        let f = frame(s.on_report(&json!({ "step": 2 }), None, t));
        assert_eq!(f["stages"], json!(["a", "b", "c"]));
        assert_eq!(f["step"], 2);
    }

    #[test]
    fn title_is_kept_until_changed_and_the_users_own_name_wins() {
        let t = Instant::now();
        let mut s = Session::new(true, t);
        let first = json!({ "title": "迁移到 GPUI", "stages": ["a"], "step": 1 });
        assert_eq!(frame(s.on_report(&first, None, t))["title"], "迁移到 GPUI");
        let next = json!({ "step": 1 });
        assert_eq!(frame(s.on_report(&next, None, t))["title"], "迁移到 GPUI");
        let turn = |title: &str| json!({ "event": "UserPromptSubmit", "title": title });
        assert_eq!(frame(s.on_hook(&turn("发布"), t))["title"], "发布");
        let other = json!({ "title": "修歌词", "step": 1 });
        assert_eq!(frame(s.on_report(&other, None, t))["title"], "发布");
        assert_eq!(frame(s.on_hook(&turn(""), t))["title"], "修歌词");
    }

    #[test]
    fn untrusted_hooks_fall_back_to_the_finish_hint_once() {
        let t = Instant::now();
        let report = json!({ "stages": ["a"], "step": 1 });
        let mut quiet = Session::new(true, t);
        assert_eq!(quiet.on_report(&report, None, t).reply, FINISH_HINT);
        assert_eq!(quiet.on_report(&report, None, t).reply, "ok");
        let mut live = Session::new(true, t);
        live.on_hook(&json!({ "event": "UserPromptSubmit" }), t);
        assert_eq!(live.on_report(&report, None, t).reply, "ok");
    }

    #[test]
    fn step_without_stages_asks_for_them() {
        let t = Instant::now();
        let out = Session::new(true, t).on_report(&json!({ "step": 2 }), None, t);
        assert!(out.frame.is_none());
        assert_eq!(out.reply, NEED_STAGES);
    }

    #[test]
    fn plan_can_shrink_and_step_stays_inside() {
        let t = Instant::now();
        let mut s = Session::new(true, t);
        s.on_report(&json!({ "stages": ["a", "b", "c"], "step": 3 }), None, t);
        let f = frame(s.on_report(&json!({ "stages": ["a", "b"], "step": 9 }), None, t));
        assert_eq!(f["step"], 2);
    }

    #[test]
    fn count_needs_both_numbers_and_lasts_one_report() {
        let t = Instant::now();
        let mut s = Session::new(true, t);
        let full =
            json!({ "stages": ["a"], "step": 1, "done": "12", "total": 30, "unit": "files" });
        let f = frame(s.on_report(&full, None, t));
        assert_eq!(
            (&f["done"], &f["total"], &f["unit"]),
            (&json!(12), &json!(30), &json!("files"))
        );
        for bad in [
            json!({ "done": 3 }),
            json!({ "done": 9, "total": 4 }),
            json!({}),
        ] {
            assert!(frame(s.on_report(&bad, None, t))["total"].is_null());
        }
    }

    #[test]
    fn subagent_report_is_allowed_but_not_shown() {
        let t = Instant::now();
        let mut s = Session::new(true, t);
        let hook = json!({
            "event": "PreToolUse", "agent": "a1", "id": "toolu_1",
            "tool": "mcp__plugin_top-island_agents__report_progress",
        });
        assert!(s.on_hook(&hook, t).reply.contains("allow"));
        let args = json!({ "stages": ["x"], "step": 1 });
        assert!(s.on_report(&args, Some("toolu_1"), t).frame.is_none());
        assert!(s.on_report(&args, Some("toolu_2"), t).frame.is_some());
    }

    #[test]
    fn reminds_only_the_main_agent_and_once_until_the_next_report() {
        let t = Instant::now();
        let mut s = Session::new(true, t);
        let report = json!({ "stages": ["a"], "step": 1 });
        s.on_report(&report, None, t);
        let main = json!({ "event": "PostToolBatch", "agent": "" });
        let sub = json!({ "event": "PostToolBatch", "agent": "a1" });
        assert!(s.on_hook(&main, at(t, 299)).reply.is_empty());
        assert!(s.on_hook(&sub, at(t, 400)).reply.is_empty());
        let reply = s.on_hook(&main, at(t, 400)).reply;
        assert!(reply.contains("PostToolBatch") && reply.contains("done and total"));
        assert!(s.on_hook(&main, at(t, 900)).reply.is_empty());
        s.on_report(&report, None, at(t, 1000));
        assert!(s.on_hook(&main, at(t, 1200)).reply.is_empty());
        assert!(!s.on_hook(&main, at(t, 1300)).reply.is_empty());
        let turn = json!({ "event": "UserPromptSubmit" });
        s.on_hook(&turn, at(t, 1400));
        assert!(!s.on_hook(&main, at(t, 1700)).reply.is_empty());
    }

    #[test]
    fn stages_of_a_finished_turn_do_not_carry_over() {
        let t = Instant::now();
        let report = json!({ "stages": ["a", "b"], "step": 2, "finished": true });
        let turn = json!({ "event": "UserPromptSubmit" });
        let batch = json!({ "event": "PostToolBatch", "agent": "" });
        let mut reported = Session::new(true, t);
        reported.on_report(&report, None, t);
        let mut stopped = Session::new(true, t);
        stopped.on_report(&json!({ "stages": ["a", "b"], "step": 2 }), None, t);
        stopped.on_hook(&json!({ "event": "Stop", "agent": "" }), t);
        for mut s in [reported, stopped] {
            s.on_hook(&turn, t);
            let reply = s.on_hook(&batch, at(t, 300)).reply;
            assert!(reply.contains(REMINDER_NO_STAGES));
            let out = s.on_report(&json!({ "step": 2 }), None, at(t, 301));
            assert_eq!(out.reply, NEED_STAGES);
            let f = frame(s.on_report(&json!({ "stages": ["c", "d"] }), None, t));
            assert_eq!(f["step"], 1);
        }
    }

    #[test]
    fn follow_up_or_waking_up_keeps_stages() {
        let t = Instant::now();
        let stop = |b: &str| json!({ "event": "Stop", "agent": "", "background": b });
        for event in [
            json!({ "event": "UserPromptSubmit" }),
            stop(r#"[{"type":"subagent"}]"#),
            stop(r#"[{"type":"shell"}]"#),
        ] {
            let mut s = Session::new(true, t);
            s.on_report(&json!({ "stages": ["a", "b"], "step": 1 }), None, t);
            s.on_hook(&event, t);
            let tool = json!({ "event": "PreToolUse", "agent": "", "tool": "Bash" });
            assert_eq!(frame(s.on_hook(&tool, t))["t"], "tool");
            let f = frame(s.on_report(&json!({ "step": 2 }), None, t));
            assert_eq!(f["stages"], json!(["a", "b"]));
        }
    }

    #[test]
    fn hooks_after_the_last_report_do_not_reopen_the_turn() {
        let t = Instant::now();
        let hook = |event: &str| json!({ "event": event, "agent": "", "tool": "Bash" });
        let last = json!({ "stages": ["a"], "step": 1, "finished": true });
        let mut s = Session::new(true, t);
        s.on_report(&last, None, t);
        for event in ["PostToolBatch", "PreToolUse", "PostToolBatch"] {
            assert!(s.on_hook(&hook(event), t).frame.is_none(), "{event}");
        }
        assert_eq!(
            frame(s.on_hook(&hook("PermissionRequest"), t))["t"],
            "waiting"
        );
        assert_eq!(frame(s.on_hook(&hook("PostToolBatch"), t))["t"], "thinking");
        for background in ["[]", r#"[{"type":"subagent"}]"#] {
            s.on_report(&last, None, t);
            let mut stop = hook("Stop");
            stop["background"] = background.into();
            s.on_hook(&stop, t);
            assert!(s.on_hook(&hook("PostToolBatch"), t).frame.is_none());
            assert_eq!(frame(s.on_hook(&hook("PreToolUse"), t))["t"], "tool");
        }
    }

    #[test]
    fn reminder_asks_for_stages_when_there_are_none() {
        let t = Instant::now();
        let mut s = Session::new(true, t);
        let batch = json!({ "event": "PostToolBatch", "agent": "" });
        let reply = s.on_hook(&batch, at(t, 300)).reply;
        assert!(reply.contains(REMINDER_NO_STAGES));
    }

    #[test]
    fn time_spent_waiting_for_the_user_does_not_bring_a_reminder() {
        let t = Instant::now();
        let mut s = Session::new(true, t);
        let ask = json!({ "event": "PermissionRequest", "agent": "", "tool": "Bash" });
        s.on_hook(&ask, at(t, 10));
        let batch = json!({ "event": "PostToolBatch", "agent": "" });
        assert!(s.on_hook(&batch, at(t, 900)).reply.is_empty());
        assert!(!s.on_hook(&batch, at(t, 1200)).reply.is_empty());
    }

    #[test]
    fn stages_and_finished_sent_as_text_are_understood() {
        let t = Instant::now();
        let args = json!({ "stages": r#"["a", "b"]"#, "step": 2, "finished": "true" });
        let f = frame(Session::new(true, t).on_report(&args, None, t));
        assert_eq!(f["stages"], json!(["a", "b"]));
        assert_eq!(f["finished"], true);
    }

    #[test]
    fn questions_and_plans_wait_without_a_permission_request() {
        let t = Instant::now();
        let mut s = Session::new(true, t);
        let ask = |tool: &str| json!({ "event": "PreToolUse", "agent": "", "tool": tool, "question": "哪个库" });
        let f = frame(s.on_hook(&ask("AskUserQuestion"), t));
        assert_eq!(
            (&f["ask"], &f["detail"]),
            (&json!("question"), &json!("哪个库"))
        );
        assert_eq!(frame(s.on_hook(&ask("ExitPlanMode"), t))["ask"], "plan");
        assert_eq!(frame(s.on_hook(&ask("Bash"), t))["t"], "tool");
    }

    #[test]
    fn codex_approval_text_falls_back_to_the_command() {
        let t = Instant::now();
        let mut s = Session::new(true, t);
        let ask =
            |input: Value| json!({ "event": "PermissionRequest", "tool": "Bash", "input": input });
        let why = ask(json!({ "command": "rm x", "description": "清理" }));
        assert_eq!(frame(s.on_hook(&why, t))["detail"], "清理");
        let bare = ask(json!({ "command": "rm x\n  rm y", "description": null }));
        assert_eq!(frame(s.on_hook(&bare, t))["detail"], "rm x rm y");
    }

    #[test]
    fn denied_calls_are_recorded_without_waiting() {
        let t = Instant::now();
        let mut s = Session::new(true, t);
        let f = frame(s.on_hook(
            &json!({ "event": "PermissionDenied", "tool": "Bash", "detail": "rm" }),
            t,
        ));
        assert_eq!(f["t"], "denied");
        assert!(s.asking.is_none());
    }

    #[test]
    fn stop_with_a_background_subagent_is_not_the_end() {
        let t = Instant::now();
        let mut s = Session::new(true, t);
        let stop = |b: &str| json!({ "event": "Stop", "agent": "", "background": b });
        assert_eq!(frame(s.on_hook(&stop("[]"), t))["t"], "stop");
        assert_eq!(
            frame(s.on_hook(&stop(r#"[{"type":"shell"}]"#), t))["t"],
            "stop"
        );
        let busy = stop(r#"[{"type":"shell"},{"type":"subagent"}]"#);
        s.on_hook(&json!({ "event": "UserPromptSubmit" }), t);
        assert_eq!(frame(s.on_hook(&busy, t))["t"], "thinking");
        s.on_hook(
            &json!({ "event": "PermissionRequest", "agent": "a1", "tool": "Bash" }),
            t,
        );
        assert!(s.on_hook(&busy, t).frame.is_none());
        assert!(s.asking.is_some());
    }

    #[test]
    fn only_a_normal_stop_counts_as_done() {
        let t = Instant::now();
        let mut s = Session::new(true, t);
        let tool = |event: &str| json!({ "event": event, "agent": "", "tool": "Bash" });
        for event in ["Interrupt", "StopFailure"] {
            s.on_hook(&tool("PermissionRequest"), t);
            assert_eq!(frame(s.on_hook(&tool(event), t))["t"], "abort", "{event}");
            assert!(s.asking.is_none());
        }
        s.on_hook(&tool("PermissionRequest"), t);
        s.on_hook(&tool("PermissionDenied"), t);
        s.on_hook(&tool("PostToolBatch"), t);
        assert_eq!(frame(s.on_hook(&tool("Stop"), t))["t"], "stop");
        let mut sub = tool("StopFailure");
        sub["agent"] = "a1".into();
        assert!(s.on_hook(&sub, t).frame.is_none());
    }

    #[test]
    fn main_agent_keeps_going_while_a_subagent_waits() {
        let t = Instant::now();
        let mut s = Session::new(true, t);
        s.on_hook(
            &json!({ "event": "PermissionRequest", "agent": "a1", "tool": "Bash" }),
            t,
        );
        for event in ["PreToolUse", "PostToolBatch"] {
            let main = json!({ "event": event, "agent": "", "tool": "Read" });
            assert!(s.on_hook(&main, t).frame.is_none());
        }
    }

    #[test]
    fn same_named_tool_of_another_server_is_not_allowed() {
        let t = Instant::now();
        let other =
            json!({ "event": "PreToolUse", "agent": "", "tool": "mcp__x__report_progress" });
        assert_eq!(Session::new(true, t).on_hook(&other, t).reply, "");
    }

    #[test]
    fn subagent_permission_is_cleared_by_that_subagent() {
        let t = Instant::now();
        let mut s = Session::new(true, t);
        s.on_hook(
            &json!({ "event": "PermissionRequest", "agent": "a1", "tool": "Bash" }),
            t,
        );
        let batch = |agent: &str| json!({ "event": "PostToolBatch", "agent": agent });
        assert!(s.on_hook(&batch("a2"), t).frame.is_none());
        assert_eq!(frame(s.on_hook(&batch("a1"), t))["t"], "resume");
    }

    #[test]
    fn a_plan_shows_its_first_line() {
        let hooks = include_str!("../../setup/claude-code/hooks/hooks.json");
        let hooks: Value = serde_json::from_str(hooks).unwrap();
        for (event, group) in [("PreToolUse", 1), ("PermissionRequest", 0)] {
            let sent = json!({
                "hook_event_name": event,
                "tool_name": "ExitPlanMode",
                "tool_input": { "plan": "\n## 重构登录\n\n1. 拆分接口", "planFilePath": "a.md" },
            });
            let mut args = hooks["hooks"][event][group]["hooks"][0]["input"].clone();
            for value in args.as_object_mut().unwrap().values_mut() {
                let path = value.as_str().unwrap();
                let path = path.trim_start_matches("${").trim_end_matches('}');
                let found = sent.pointer(&format!("/{}", path.replace('.', "/")));
                *value = found.cloned().unwrap_or_else(|| "".into());
            }
            let t = Instant::now();
            let f = frame(Session::new(true, t).on_hook(&args, t));
            assert_eq!(
                (&f["ask"], &f["detail"]),
                (&json!("plan"), &json!("重构登录"))
            );
        }
    }
}
