use std::net::{Ipv4Addr, TcpListener};
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

use island_agents::{setup, AgentSession, AgentTool, Host, PlannerCall, Server, PORT};
use island_core::AppSettings;

use crate::error::{AppError, AppResult};
use crate::event::{self, Event};
use crate::{paths, persist};

const TOOLS_KEY: &str = "agentTools";
const EXE: &[u8] = include_bytes!(env!("AGENT_EXE"));

/// 端口被占时为空 下次保存设置再试
static SERVER: OnceLock<Server> = OnceLock::new();
static INSTALLING: Mutex<()> = Mutex::new(());

pub fn server() -> Option<&'static Server> {
    SERVER.get()
}

pub fn sync(settings: &AppSettings) {
    if let Some(server) = server() {
        server.set_access(settings.agents);
    } else if let Some(server) = start(settings) {
        event::emit(Event::AgentTools(server.tools()));
        let _ = SERVER.set(server);
    }
}

fn start(settings: &AppSettings) -> Option<Server> {
    let listener = match TcpListener::bind((Ipv4Addr::LOCALHOST, PORT)) {
        Ok(l) => l,
        Err(e) => {
            eprintln!("[agents] 绑定 127.0.0.1:{PORT} 失败: {e}");
            return None;
        }
    };
    // 复制过提示词的才更新
    if dir().is_ok_and(|d| d.exists()) {
        std::thread::spawn(|| {
            if let Err(e) = install() {
                eprintln!("[agents] 更新接入程序失败: {e}");
            }
        });
    }
    let known = persist::get(TOOLS_KEY)
        .and_then(|v| serde_json::from_value(v).ok())
        .unwrap_or_default();
    Some(Server::start(listener, settings.agents, known, Relay))
}

struct Relay;

impl Host for Relay {
    fn sessions(&self, list: &[AgentSession]) {
        event::emit(Event::AgentSessions(list.to_vec()));
    }

    fn tools(&self, list: &[AgentTool]) {
        if let Err(e) = persist::set(TOOLS_KEY, serde_json::json!(list)) {
            eprintln!("[agents] 记录已连接工具失败: {e}");
        }
        event::emit(Event::AgentTools(list.to_vec()));
    }

    fn planner(&self, call: &PlannerCall) {
        event::emit(Event::Planner(call.clone()));
    }
}

fn dir() -> AppResult<PathBuf> {
    Ok(paths::data_dir()?.join("agents"))
}

fn install() -> AppResult<PathBuf> {
    if EXE.is_empty() {
        return Err("error.io: 未嵌入 top-island-agent".into());
    }
    let _guard = INSTALLING.lock();
    let dir = dir()?;
    setup::install(&dir, EXE).map_err(|e| AppError::io_at("写入接入程序", &e))?;
    Ok(dir)
}

pub fn copy_prompt() -> AppResult<()> {
    if server().is_none() {
        return Err(format!("error.io: 端口 {PORT} 被占用").into());
    }
    let dir = install()?;
    crate::clipboard::write(&setup::prompt(&dir))
}
