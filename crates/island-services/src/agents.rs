use std::net::{Ipv4Addr, TcpListener};
use std::path::PathBuf;
use std::sync::{Mutex, Once, OnceLock};
use std::time::Duration;

use island_agents::{setup, AgentSession, AgentTool, Host, PlannerCall, Server, PORT};
use island_core::{AgentAccess, AgentsConfig, AppSettings};

use crate::error::{AppError, AppResult};
use crate::event::{self, Event};
use crate::{paths, persist};

const TOOLS_KEY: &str = "agentTools";
const EXE: &[u8] = include_bytes!(env!("AGENT_EXE"));

const RETRY_EVERY: Duration = if cfg!(test) {
    Duration::from_millis(400)
} else {
    Duration::from_secs(30)
};

/// 端口被占时为空
static SERVER: OnceLock<Server> = OnceLock::new();
static ACCESS: Mutex<AgentsConfig> = Mutex::new(AgentsConfig {
    tasks: AgentAccess::Off,
    alarms: AgentAccess::Off,
});
static INSTALLING: Mutex<()> = Mutex::new(());

pub fn server() -> Option<&'static Server> {
    SERVER.get()
}

pub fn sync(settings: &AppSettings) {
    static START: Once = Once::new();
    {
        let mut access = ACCESS.lock().unwrap_or_else(|e| e.into_inner());
        *access = settings.agents;
        if let Some(server) = server() {
            server.set_access(*access);
        }
    }
    START.call_once(|| listen(PORT, start));
}

fn listen(port: u16, ready: impl FnOnce(TcpListener) + Send + 'static) {
    let bind = move || TcpListener::bind((Ipv4Addr::LOCALHOST, port));
    match bind() {
        Ok(listener) => return ready(listener),
        Err(e) => eprintln!("[agents] 绑定 127.0.0.1:{port} 失败: {e}"),
    }
    let retry = move || loop {
        std::thread::sleep(RETRY_EVERY);
        if let Ok(listener) = bind() {
            return ready(listener);
        }
    };
    if let Err(e) = std::thread::Builder::new()
        .name("agents-retry".into())
        .spawn(retry)
    {
        eprintln!("[agents] 重试线程启动失败: {e}");
    }
}

fn start(listener: TcpListener) {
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
    let access = ACCESS.lock().unwrap_or_else(|e| e.into_inner());
    let server = Server::start(listener, *access, known, Relay);
    event::emit(Event::AgentTools(server.tools()));
    let _ = SERVER.set(server);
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::channel;

    #[test]
    fn taken_port_is_retried_until_free() {
        let taken = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let port = taken.local_addr().unwrap().port();
        let (tx, rx) = channel();
        listen(port, move |listener| tx.send(listener).unwrap());
        assert!(rx.recv_timeout(RETRY_EVERY * 3).is_err());
        drop(taken);
        let listener = rx.recv_timeout(RETRY_EVERY * 5).unwrap();
        assert_eq!(listener.local_addr().unwrap().port(), port);
    }
}
