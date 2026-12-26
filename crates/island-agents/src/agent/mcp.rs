use std::io::{BufRead, Write};
use std::time::Instant;

use island_core::AgentsConfig;
use serde_json::{json, Value};

use crate::link::Link;
use crate::planner;
use crate::session::{Session, FINISH_HINT};

const NOT_RUNNING: &str = "Top Island is not running or did not answer. \
If this was an edit, read the planner again before retrying.";
const OFFLINE: &str = "Not shown yet: Top Island is not running. \
Carry on with the work and report as usual; the latest report appears once it starts.";
const PROTOCOL: &str = "2025-06-18";
const INSTRUCTIONS: &str = include_str!("instructions.txt");

pub fn serve(hooks: bool) {
    let mut link = Link::start(announce_tools);
    let mut session = Session::new(hooks, Instant::now());
    let stdin = std::io::stdin();
    for line in stdin.lock().lines() {
        let Ok(line) = line else { break };
        let Ok(req) = serde_json::from_str::<Value>(&line) else {
            continue;
        };
        if let Some((id, source)) = client(&req) {
            link.set_client(id, source);
        }
        // 通知没有 id
        let Some(id) = req.get("id").cloned() else {
            continue;
        };
        let reply = match handle(&req, hooks, &mut session, &mut link) {
            Ok(result) => json!({ "jsonrpc": "2.0", "id": id, "result": result }),
            Err(message) => json!({
                "jsonrpc": "2.0",
                "id": id,
                "error": { "code": -32601, "message": message },
            }),
        };
        if !write_line(&reply) {
            break;
        }
    }
}

fn write_line(v: &Value) -> bool {
    let mut out = std::io::stdout().lock();
    out.write_all(format!("{v}\n").as_bytes())
        .and_then(|()| out.flush())
        .is_ok()
}

fn announce_tools() {
    write_line(&json!({ "jsonrpc": "2.0", "method": "notifications/tools/list_changed" }));
}

/// 2026-07-28 起的协议不握手
fn client(req: &Value) -> Option<(String, String)> {
    let params = &req["params"];
    let info = match &params["clientInfo"] {
        Value::Null => &params["_meta"]["io.modelcontextprotocol/clientInfo"],
        info => info,
    };
    let name = info["name"].as_str().filter(|s| !s.is_empty())?;
    let title = info["title"].as_str().filter(|s| !s.is_empty());
    Some((name.to_string(), title.unwrap_or(name).to_string()))
}

fn handle(
    req: &Value,
    hooks: bool,
    session: &mut Session,
    link: &mut Link,
) -> Result<Value, &'static str> {
    let params = &req["params"];
    match req["method"].as_str().unwrap_or_default() {
        "initialize" => {
            let mut instructions = INSTRUCTIONS.trim().to_string();
            if !hooks {
                instructions = format!("{instructions} {FINISH_HINT}");
            }
            let access = link.access();
            if planner::any(access) {
                instructions = format!("{instructions}\n{}", planner::hint(access));
            }
            Ok(json!({
                "protocolVersion": params["protocolVersion"].as_str().unwrap_or(PROTOCOL),
                "capabilities": { "tools": { "listChanged": true } },
                "serverInfo": { "name": "top-island", "version": env!("CARGO_PKG_VERSION") },
                "instructions": instructions,
            }))
        }
        "ping" => Ok(json!({})),
        "tools/list" => Ok(json!({ "tools": tools(hooks, link.access()) })),
        "tools/call" => {
            let args = &params["arguments"];
            let outcome = match params["name"].as_str() {
                Some("report_progress") => {
                    // Claude Code 专有
                    let call = params["_meta"]["claudecode/toolUseId"].as_str();
                    let mut outcome = session.on_report(args, call, Instant::now());
                    if outcome.frame.is_some() && !link.online() {
                        outcome.reply = match outcome.reply.as_str() {
                            "ok" => OFFLINE.into(),
                            more => format!("{OFFLINE} {more}"),
                        };
                    }
                    outcome
                }
                Some(name @ ("read_planner" | "edit_planner")) => {
                    let reply = link.call(name, args);
                    let error = reply.as_ref().is_none_or(|r| r["error"] == true);
                    let text = reply.as_ref().and_then(|r| r["text"].as_str());
                    return Ok(json!({
                        "content": [{ "type": "text", "text": text.unwrap_or(NOT_RUNNING) }],
                        "isError": error,
                    }));
                }
                Some("hook") if hooks => session.on_hook(args, Instant::now()),
                _ => return Err("unknown tool"),
            };
            if let Some(frame) = outcome.frame {
                link.send(frame);
            }
            Ok(json!({ "content": [{ "type": "text", "text": outcome.reply }] }))
        }
        _ => Err("unsupported method"),
    }
}

fn tools(hooks: bool, access: AgentsConfig) -> Value {
    let report = json!({
        "name": "report_progress",
        "description": "Show the user where this work stands, on a small desktop display.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "title": { "type": "string", "description": "What this session is about, in the user's language, at most 12 Chinese characters or 24 letters. Good: '迁移到 GPUI', 'Payment retries'. Bad: the folder name, or the stage you are on. Send on the first call and when the work turns to something else." },
                "stages": {
                    "type": "array",
                    "items": { "type": "string" },
                    "description": "Every stage in order, finished ones too, usually 3 to 6, in the user's language. Name each with a verb and an object, at most 12 Chinese characters or 24 letters, no explanation. Good: '修复登录报错', 'Fix login error'. Bad: '先看看登录为什么会报错，再把它修好'. Send on the first call and when the plan changes."
                },
                "step": { "type": "integer", "minimum": 1, "description": "Stage you are on now" },
                "done": { "type": "integer", "minimum": 0, "description": "Items or small steps finished in this stage so far. Only real counts; otherwise leave out done, total and unit" },
                "total": { "type": "integer", "minimum": 1, "description": "Items in this stage" },
                "unit": { "type": "string", "description": "One short noun, e.g. files. For small steps: '小步' or 'steps'" },
                "finished": { "type": "boolean", "description": "All the work is done" }
            },
            "required": ["step"]
        },
        "annotations": { "readOnlyHint": true, "idempotentHint": true, "openWorldHint": false },
        "_meta": { "anthropic/alwaysLoad": true }
    });
    let mut list = vec![report];
    list.extend(planner::tools(access));
    if hooks {
        list.push(json!({
            "name": "hook",
            "description": "Internal. Called by hooks, never by the model.",
            "inputSchema": { "type": "object" },
            "annotations": { "readOnlyHint": true },
            "_meta": { "ui": { "visibility": ["app"] } }
        }));
    }
    list.into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn client_comes_from_handshake_or_request_meta() {
        let old = json!({ "params": { "clientInfo": { "name": "codex", "title": "Codex" } } });
        let new = json!({ "params": { "_meta": {
            "io.modelcontextprotocol/clientInfo": { "name": "gemini-cli" }
        } } });
        assert_eq!(client(&old), Some(("codex".into(), "Codex".into())));
        assert_eq!(
            client(&new),
            Some(("gemini-cli".into(), "gemini-cli".into()))
        );
        assert_eq!(client(&json!({ "method": "ping" })), None);
    }

    #[test]
    fn hook_tool_exists_only_with_hooks_and_is_hidden_from_the_model() {
        assert_eq!(
            tools(false, AgentsConfig::default())
                .as_array()
                .unwrap()
                .len(),
            1
        );
        assert_eq!(
            tools(true, AgentsConfig::default())[1]["_meta"]["ui"]["visibility"],
            json!(["app"])
        );
    }
}
