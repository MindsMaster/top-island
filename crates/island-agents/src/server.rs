use std::collections::BTreeMap;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use island_core::{AgentAccess, AgentsConfig};
use serde_json::{json, Value};

use crate::hub::{AgentSession, AgentTool, Client, Hub};
use crate::TOKEN;

const MAX_LINE: u64 = 256 * 1024;
const HELLO_TIMEOUT: Duration = Duration::from_secs(5);
const WRITE_TIMEOUT: Duration = Duration::from_secs(1);
const REJOIN_WAIT: Duration = Duration::from_secs(2);
const ACCEPT_RETRY: Duration = Duration::from_secs(1);

trait Conn: Read + Write + Send + Sized + 'static {
    fn set_timeouts(&mut self, read: Option<Duration>, write: Duration) -> io::Result<()>;
    fn try_clone(&self) -> io::Result<Self>;
}

#[cfg(windows)]
impl Conn for island_pipe::Pipe {
    fn set_timeouts(&mut self, read: Option<Duration>, write: Duration) -> io::Result<()> {
        self.set_read_timeout(read);
        self.set_write_timeout(Some(write));
        Ok(())
    }

    fn try_clone(&self) -> io::Result<Self> {
        self.try_clone()
    }
}

impl Conn for TcpStream {
    fn set_timeouts(&mut self, read: Option<Duration>, write: Duration) -> io::Result<()> {
        self.set_read_timeout(read)?;
        self.set_write_timeout(Some(write))
    }

    fn try_clone(&self) -> io::Result<Self> {
        self.try_clone()
    }
}

pub trait Host: Send + Sync + 'static {
    fn sessions(&self, list: &[AgentSession]);
    fn tools(&self, list: &[AgentTool]);
    fn planner(&self, call: &PlannerCall);
}

#[derive(Debug, Clone)]
pub struct PlannerCall {
    pub id: u64,
    pub source: String,
    pub name: String,
    pub args: Value,
    pub allow: Allow,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Allow {
    pub tasks: bool,
    pub alarms: bool,
}

struct Inner {
    hub: Hub,
    access: AgentsConfig,
    streams: BTreeMap<u64, Box<dyn Write + Send>>,
    /// 值为连接与对方的编号
    calls: BTreeMap<u64, (u64, Value)>,
    next_call: u64,
    next_conn: u64,
}

struct Shared {
    inner: Mutex<Inner>,
    host: Box<dyn Host>,
}

pub struct Server {
    shared: Arc<Shared>,
}

impl std::fmt::Debug for Server {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Server").finish_non_exhaustive()
    }
}

impl Server {
    pub fn new(access: AgentsConfig, known: Vec<AgentTool>, host: impl Host) -> Self {
        let shared = Arc::new(Shared {
            inner: Mutex::new(Inner {
                hub: Hub::new(known),
                access,
                streams: BTreeMap::new(),
                calls: BTreeMap::new(),
                next_call: 0,
                next_conn: 0,
            }),
            host: Box::new(host),
        });
        Self { shared }
    }

    #[cfg(windows)]
    pub fn listen(&self, mut listener: island_pipe::Listener) {
        self.accept(move || listener.accept(None));
    }

    pub fn listen_tcp(&self, listener: TcpListener) {
        self.accept(move || listener.accept().map(|(stream, _)| stream));
    }

    fn accept<C: Conn>(&self, mut next: impl FnMut() -> io::Result<C> + Send + 'static) {
        let shared = Arc::clone(&self.shared);
        std::thread::spawn(move || loop {
            match next() {
                Ok(stream) => {
                    let shared = Arc::clone(&shared);
                    std::thread::spawn(move || shared.serve(stream));
                }
                Err(e) => {
                    eprintln!("[agents] 接受连接失败: {e}");
                    std::thread::sleep(ACCEPT_RETRY);
                }
            }
        });
    }

    pub fn sessions(&self) -> Vec<AgentSession> {
        self.shared.lock().hub.sessions()
    }

    pub fn tools(&self) -> Vec<AgentTool> {
        self.shared.lock().hub.tools()
    }

    pub fn settle(&self, id: u64) {
        let mut inner = self.shared.lock();
        let frame = inner.hub.settle(id);
        inner.echo(id, &frame, now_ms());
        self.shared.host.sessions(&inner.hub.sessions());
    }

    pub fn remove_tool(&self, id: &str) {
        let mut inner = self.shared.lock();
        inner.hub.forget(id);
        self.shared.host.tools(&inner.hub.tools());
    }

    pub fn set_access(&self, access: AgentsConfig) {
        let mut inner = self.shared.lock();
        if inner.access == access {
            return;
        }
        inner.access = access;
        let frame = access_frame(access);
        for stream in inner.streams.values_mut() {
            let _ = writeln!(stream, "{frame}");
        }
    }

    pub fn planner_reply(&self, id: u64, text: &str, error: bool) {
        self.shared.lock().reply(id, text, error);
    }
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn serve(&self, mut stream: impl Conn) {
        let _ = stream.set_timeouts(Some(HELLO_TIMEOUT), WRITE_TIMEOUT);
        let mut reader = BufReader::new(stream);
        // 网页也能连本机
        let Some(hello) = read_frame(&mut reader).filter(|v| v["token"] == TOKEN) else {
            return;
        };
        let client: Client = serde_json::from_value(hello).unwrap_or_default();
        // 命令 hook 不报来源
        if client.source.is_empty() {
            if let Some(frame) = read_frame(&mut reader) {
                let mut inner = self.lock();
                let now = now_ms();
                if let Some(id) = inner.hub.hook(&client.hosts, &frame, now) {
                    inner.echo(id, &frame, now);
                }
                self.host.sessions(&inner.hub.sessions());
            }
            return;
        }
        let Ok(mut stream) = reader.get_ref().try_clone() else {
            return;
        };
        let _ = reader.get_mut().set_timeouts(None, WRITE_TIMEOUT);
        let rejoins = !client.key.is_empty();
        let (id, conn) = {
            let mut inner = self.lock();
            let _ = writeln!(stream, "{}", access_frame(inner.access));
            inner.next_conn += 1;
            let conn = inner.next_conn;
            let id = inner.hub.join(conn, client);
            inner.streams.insert(id, Box::new(stream));
            self.host.tools(&inner.hub.tools());
            (id, conn)
        };
        while let Some(frame) = read_frame(&mut reader) {
            let mut inner = self.lock();
            if !inner.hub.holds(id, conn) {
                return;
            }
            if frame["t"] == "call" {
                self.call(&mut inner, id, frame);
            } else {
                let now = frame["at"].as_i64().unwrap_or_else(now_ms);
                inner.hub.frame(id, &frame, now);
                self.host.sessions(&inner.hub.sessions());
            }
        }
        if rejoins {
            std::thread::sleep(REJOIN_WAIT);
        }
        let mut inner = self.lock();
        if !inner.hub.holds(id, conn) {
            return;
        }
        inner.streams.remove(&id);
        inner.calls.retain(|_, (from, _)| *from != id);
        inner.hub.leave(id);
        self.host.sessions(&inner.hub.sessions());
        self.host.tools(&inner.hub.tools());
    }

    fn call(&self, inner: &mut Inner, conn: u64, mut frame: Value) {
        // 对方一次只等一个 旧的已超时
        inner.calls.retain(|_, (from, _)| *from != conn);
        inner.next_call += 1;
        let id = inner.next_call;
        inner.calls.insert(id, (conn, frame["id"].take()));
        let name = frame["name"].as_str().unwrap_or_default().to_string();
        let args = frame["args"].take();
        match check(inner.access, &name, &args) {
            Ok(allow) => self.host.planner(&PlannerCall {
                id,
                source: inner.hub.source(conn).to_string(),
                name,
                args,
                allow,
            }),
            Err(text) => inner.reply(id, &text, true),
        }
    }
}

impl Inner {
    /// 接入程序不知道岛自己做的改动
    fn echo(&mut self, id: u64, frame: &Value, now: i64) {
        if let Some(stream) = self.streams.get_mut(&id) {
            let frame = json!({ "t": "echo", "frame": frame, "at": now });
            let _ = writeln!(stream, "{frame}");
        }
    }

    fn reply(&mut self, id: u64, text: &str, error: bool) {
        let Some((conn, call)) = self.calls.remove(&id) else {
            return;
        };
        if let Some(stream) = self.streams.get_mut(&conn) {
            let frame = json!({ "t": "result", "id": call, "text": text, "error": error });
            let _ = writeln!(stream, "{frame}");
        }
    }
}

/// Err 直接回给模型
fn check(access: AgentsConfig, name: &str, args: &Value) -> Result<Allow, String> {
    const WHERE: &str = "The user can change this in Top Island: Settings > Agents.";
    let allow = Allow {
        tasks: access.tasks > AgentAccess::Off,
        alarms: access.alarms > AgentAccess::Off,
    };
    match name {
        "read_planner" if !allow.tasks && !allow.alarms => Err(format!(
            "Not allowed: access to to-dos and alarms is off. {WHERE}"
        )),
        "read_planner" => Ok(allow),
        "edit_planner" => {
            for (key, what, level) in [
                ("todos", "to-dos and calendar", access.tasks),
                ("alarms", "alarms", access.alarms),
            ] {
                if !args[key].is_null() && level < AgentAccess::Write {
                    let state = if level == AgentAccess::Read {
                        "read-only"
                    } else {
                        "off"
                    };
                    return Err(format!(
                        "Not allowed: access to {what} is {state}. Nothing was changed. {WHERE}"
                    ));
                }
            }
            Ok(allow)
        }
        _ => Err("Unknown tool.".into()),
    }
}

fn access_frame(access: AgentsConfig) -> Value {
    json!({ "t": "access", "tasks": access.tasks, "alarms": access.alarms })
}

fn read_frame(reader: &mut BufReader<impl Read>) -> Option<Value> {
    let mut line = String::new();
    reader.by_ref().take(MAX_LINE).read_line(&mut line).ok()?;
    serde_json::from_str(&line).ok()
}

pub fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn access_is_checked_per_kind() {
        let off = AgentsConfig::default();
        assert!(check(off, "read_planner", &json!({})).is_err());
        let mixed = AgentsConfig {
            tasks: AgentAccess::Write,
            alarms: AgentAccess::Read,
        };
        assert!(check(mixed, "read_planner", &json!({})).unwrap().alarms);
        assert!(check(mixed, "edit_planner", &json!({ "todos": [{}] })).is_ok());
        let both = json!({ "todos": [{}], "alarms": [{}] });
        assert!(check(mixed, "edit_planner", &both)
            .unwrap_err()
            .contains("alarms is read-only"));
        assert!(check(mixed, "other", &json!({})).is_err());
    }
}
