use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use island_agents::hub::{Client, Hub};
use island_agents::server::now_ms;
use island_agents::TOKEN;
use island_core::AgentsConfig;
use island_pipe::Pipe;
use serde_json::{json, Value};

use crate::procs;

const RETRY: Duration = Duration::from_secs(5);
const CONNECT_WAIT: Duration = Duration::from_secs(1);
/// 工具会等命令 hook 跑完
const HOOK_CONNECT_WAIT: Duration = Duration::from_millis(200);
const ACCESS_WAIT: Duration = Duration::from_millis(500);
const CALL_WAIT: Duration = Duration::from_secs(5);

enum Msg {
    Client { id: String, source: String },
    Frame(Value),
    Echo(Value),
    Lost(u64),
}

#[derive(Debug, Default)]
struct Shared {
    access: Mutex<Option<AgentsConfig>>,
    known: Condvar,
    calls: Mutex<HashMap<u64, Sender<Value>>>,
    online: AtomicBool,
}

#[derive(Debug)]
pub struct Link {
    tx: Sender<Msg>,
    shared: Arc<Shared>,
    next_call: u64,
}

impl Link {
    pub fn start(on_access: fn()) -> Self {
        let (tx, rx) = channel::<Msg>();
        let shared = Arc::new(Shared::default());
        let link = Self {
            tx: tx.clone(),
            shared: Arc::clone(&shared),
            next_call: 0,
        };
        std::thread::spawn(move || {
            let mut hello = json!({
                "token": TOKEN,
                "source": "",
                "cwd": cwd(),
                "host": procs::host(),
                "key": format!("{}-{}", std::process::id(), now_ms()),
            });
            let mut conn: Option<Pipe> = None;
            let mut round = 0;
            let mut tried = Instant::now();
            let mut mine = Hub::default();
            loop {
                let msg = match rx.recv_timeout(RETRY) {
                    Ok(msg) => Some(msg),
                    Err(RecvTimeoutError::Timeout) => None,
                    Err(RecvTimeoutError::Disconnected) => break,
                };
                let mut first = false;
                let frame = match msg {
                    Some(Msg::Client { id, source }) => {
                        first = hello["source"] == "";
                        let client = Client {
                            source: source.clone(),
                            cwd: cwd(),
                            ..Default::default()
                        };
                        mine.join(0, client);
                        hello["id"] = id.into();
                        hello["source"] = source.into();
                        None
                    }
                    Some(Msg::Lost(n)) => {
                        if n == round {
                            conn = None;
                            shared.online.store(false, Ordering::Release);
                        }
                        None
                    }
                    Some(Msg::Echo(e)) => {
                        mine.frame(0, &e["frame"], e["at"].as_i64().unwrap_or_default());
                        None
                    }
                    Some(Msg::Frame(f)) => Some(f),
                    None => None,
                };
                let urgent = first || frame.as_ref().is_some_and(|f| f["t"] == "call");
                if conn.is_none() && hello["source"] != "" && (urgent || tried.elapsed() >= RETRY) {
                    conn = connect(&hello, CONNECT_WAIT);
                    tried = Instant::now();
                    match conn.as_ref().and_then(|c| c.try_clone().ok()) {
                        Some(c) => {
                            round += 1;
                            shared.online.store(true, Ordering::Release);
                            listen(c, round, tx.clone(), Arc::clone(&shared), on_access);
                        }
                        None => shared.settle_access(),
                    }
                    // 断线时中断的 岛上还留着
                    let gone = || (round > 1).then(|| json!({ "t": "abort" }));
                    let state = mine.snapshot(0).or_else(gone);
                    if let (Some(c), Some(state)) = (&mut conn, state) {
                        let _ = writeln!(c, "{state}");
                    }
                }
                let Some(mut frame) = frame else { continue };
                if frame["t"] != "call" {
                    let now = now_ms();
                    frame["at"] = now.into();
                    mine.frame(0, &frame, now);
                }
                let sent = conn
                    .as_mut()
                    .is_some_and(|c| writeln!(c, "{frame}").is_ok());
                if !sent {
                    if let Some(c) = conn.take() {
                        c.shutdown();
                    }
                    shared.online.store(false, Ordering::Release);
                    lock(&shared.calls).remove(&frame["id"].as_u64().unwrap_or_default());
                }
            }
        });
        link
    }

    pub fn set_client(&self, id: String, source: String) {
        let _ = self.tx.send(Msg::Client { id, source });
    }

    pub fn send(&self, frame: Value) {
        let _ = self.tx.send(Msg::Frame(frame));
    }

    pub fn online(&self) -> bool {
        self.shared.online.load(Ordering::Acquire)
    }

    /// 岛没开时按关闭算
    pub fn access(&self) -> AgentsConfig {
        let guard = lock(&self.shared.access);
        let (mut guard, _) = self
            .shared
            .known
            .wait_timeout_while(guard, ACCESS_WAIT, |a| a.is_none())
            .unwrap_or_else(|e| e.into_inner());
        *guard.get_or_insert_default()
    }

    pub fn call(&mut self, name: &str, args: &Value) -> Option<Value> {
        self.next_call += 1;
        let (tx, rx) = channel();
        lock(&self.shared.calls).insert(self.next_call, tx);
        self.send(json!({ "t": "call", "id": self.next_call, "name": name, "args": args }));
        let reply = rx.recv_timeout(CALL_WAIT).ok();
        lock(&self.shared.calls).remove(&self.next_call);
        reply
    }
}

impl Shared {
    fn settle_access(&self) {
        lock(&self.access).get_or_insert_default();
        self.known.notify_all();
    }
}

fn listen(conn: Pipe, round: u64, tx: Sender<Msg>, shared: Arc<Shared>, on_access: fn()) {
    std::thread::spawn(move || {
        for line in BufReader::new(conn).lines() {
            let Ok(line) = line else { break };
            let Ok(frame) = serde_json::from_str::<Value>(&line) else {
                continue;
            };
            match frame["t"].as_str() {
                Some("access") => {
                    let next = serde_json::from_value(frame).unwrap_or_default();
                    let before = lock(&shared.access).replace(next);
                    shared.known.notify_all();
                    if before.is_some_and(|b| b != next) {
                        on_access();
                    }
                }
                Some("result") => {
                    let id = frame["id"].as_u64().unwrap_or_default();
                    if let Some(tx) = lock(&shared.calls).remove(&id) {
                        let _ = tx.send(frame);
                    }
                }
                Some("echo") => {
                    let _ = tx.send(Msg::Echo(frame));
                }
                _ => {}
            }
        }
        lock(&shared.calls).clear();
        let _ = tx.send(Msg::Lost(round));
    });
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn cwd() -> String {
    let dir = std::env::current_dir().unwrap_or_default();
    dir.to_string_lossy().into_owned()
}

pub fn send_test() -> bool {
    let hello = json!({ "token": TOKEN, "source": "Test", "cwd": cwd() });
    let Some(mut c) = connect(&hello, CONNECT_WAIT) else {
        return false;
    };
    let frame = json!({
        "t": "report",
        "stages": ["Top Island"],
        "step": 1,
        "finished": true,
    });
    let mut line = String::new();
    c.set_read_timeout(Some(CALL_WAIT));
    let _ = writeln!(c, "{frame}");
    let _ = BufReader::new(&mut c).read_line(&mut line);
    let reply: Value = serde_json::from_str(&line).unwrap_or_default();
    if reply["t"] != "access" {
        return false;
    }
    std::thread::sleep(Duration::from_secs(3));
    true
}

pub fn send_hook(event: &str) {
    let hello = json!({ "token": TOKEN, "hosts": procs::ancestors() });
    if let Some(mut c) = connect(&hello, HOOK_CONNECT_WAIT) {
        let _ = writeln!(c, "{}", json!({ "t": event }));
    }
}

fn connect(hello: &Value, wait: Duration) -> Option<Pipe> {
    let service = std::env::var("TOP_ISLAND_PIPE");
    let mut c = Pipe::connect(service.as_deref().unwrap_or(island_pipe::AGENTS), wait).ok()?;
    c.set_write_timeout(Some(Duration::from_secs(1)));
    writeln!(c, "{hello}").ok()?;
    Some(c)
}
