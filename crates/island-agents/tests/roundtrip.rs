use std::io::{BufRead, BufReader, Write};
use std::net::{Ipv4Addr, Shutdown, TcpListener, TcpStream};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::atomic::{AtomicU16, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use island_agents::hub::Phase;
use island_agents::server::now_ms;
use island_agents::{setup, AgentSession, AgentTool, Host, PlannerCall, Server, TOKEN};
use island_core::{AgentAccess, AgentsConfig};
use serde_json::{json, Value};

const EXE: &str = env!("CARGO_BIN_EXE_top-island-agent");
const WAIT: Duration = Duration::from_secs(10);

#[derive(Debug)]
enum Seen {
    Sessions(Vec<AgentSession>),
    Tools(Vec<AgentTool>),
    Planner(PlannerCall),
}

struct Probe(Sender<Seen>);

impl Host for Probe {
    fn sessions(&self, list: &[AgentSession]) {
        let _ = self.0.send(Seen::Sessions(list.to_vec()));
    }
    fn tools(&self, list: &[AgentTool]) {
        let _ = self.0.send(Seen::Tools(list.to_vec()));
    }
    fn planner(&self, call: &PlannerCall) {
        let _ = self.0.send(Seen::Planner(call.clone()));
    }
}

fn island(access: AgentsConfig) -> (Server, Receiver<Seen>, u16) {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let port = listener.local_addr().unwrap().port();
    let (tx, rx) = channel();
    (
        Server::start(listener, access, Vec::new(), Probe(tx)),
        rx,
        port,
    )
}

struct Relay {
    port: u16,
    island: Arc<AtomicU16>,
    streams: Arc<Mutex<Vec<TcpStream>>>,
}

impl Relay {
    fn start(island: u16) -> Self {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let relay = Self {
            port: listener.local_addr().unwrap().port(),
            island: Arc::new(island.into()),
            streams: Arc::default(),
        };
        let (island, streams) = (relay.island.clone(), relay.streams.clone());
        std::thread::spawn(move || {
            for agent in listener.incoming().flatten() {
                let port = island.load(Ordering::SeqCst);
                let island = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).unwrap();
                for (from, to) in [(&agent, &island), (&island, &agent)] {
                    let (mut from, mut to) = (from.try_clone().unwrap(), to.try_clone().unwrap());
                    std::thread::spawn(move || {
                        let _ = std::io::copy(&mut from, &mut to);
                        let _ = to.shutdown(Shutdown::Both);
                    });
                }
                streams.lock().unwrap().extend([agent, island]);
            }
        });
        relay
    }

    fn cut(&self, island: u16) {
        self.island.store(island, Ordering::SeqCst);
        for stream in self.streams.lock().unwrap().drain(..) {
            let _ = stream.shutdown(Shutdown::Both);
        }
    }
}

fn run_hook(port: u16, event: &str) {
    let hook = Command::new(EXE)
        .args(["hook", event])
        .env("TOP_ISLAND_PORT", port.to_string())
        .output()
        .unwrap();
    assert_eq!(String::from_utf8_lossy(&hook.stdout).trim(), "{}");
}

fn session(rx: &Receiver<Seen>, fits: impl Fn(&AgentSession) -> bool) -> AgentSession {
    until(rx, |seen| match seen {
        Seen::Sessions(list) => list.into_iter().find(&fits),
        _ => None,
    })
}

fn until<T>(rx: &Receiver<Seen>, mut pick: impl FnMut(Seen) -> Option<T>) -> T {
    loop {
        if let Some(found) = pick(rx.recv_timeout(WAIT).expect("island saw nothing")) {
            return found;
        }
    }
}

struct Agent {
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
}

impl Agent {
    fn start(exe: &str, port: u16, args: &[&str]) -> Self {
        let mut child = Command::new(exe)
            .args(args)
            .env("TOP_ISLAND_PORT", port.to_string())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut agent = Self {
            stdin: child.stdin.take().unwrap(),
            stdout: BufReader::new(child.stdout.take().unwrap()),
            child,
        };
        agent.ask(
            "initialize",
            json!({ "clientInfo": { "name": "codex", "title": "Codex" } }),
        );
        agent
    }

    fn send(&mut self, method: &str, params: Value) {
        writeln!(
            self.stdin,
            "{}",
            json!({ "jsonrpc": "2.0", "id": 1, "method": method, "params": params })
        )
        .unwrap();
    }

    fn read(&mut self) -> Value {
        let mut line = String::new();
        self.stdout.read_line(&mut line).unwrap();
        serde_json::from_str(&line).unwrap()
    }

    fn ask(&mut self, method: &str, params: Value) -> Value {
        self.send(method, params);
        self.read()["result"].take()
    }

    fn call(&mut self, name: &str, args: Value) -> Value {
        self.ask("tools/call", json!({ "name": name, "arguments": args }))
    }

    fn tools(&mut self) -> Vec<String> {
        self.ask("tools/list", json!({}))["tools"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t["name"].as_str().unwrap().to_string())
            .collect()
    }
}

impl Drop for Agent {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[test]
fn report_reaches_the_island_and_leaving_ends_the_session() {
    let (server, rx, port) = island(AgentsConfig::default());
    let mut agent = Agent::start(EXE, port, &["mcp"]);
    let report = json!({ "stages": ["读代码", "改接口"], "step": 2, "done": 3, "total": 8 });
    assert_eq!(
        agent.call("report_progress", report)["content"][0]["text"],
        "ok"
    );
    let s = until(&rx, |seen| match seen {
        Seen::Sessions(list) => list.into_iter().next(),
        _ => None,
    });
    assert_eq!((s.source.as_str(), s.step), ("Codex", 2));
    assert_eq!(s.count.unwrap().total, 8);
    drop(agent);
    until(&rx, |seen| match seen {
        Seen::Tools(list) if !list[0].online => Some(()),
        _ => None,
    });
    assert!(server.sessions().is_empty());
}

#[test]
fn island_started_later_knows_when_the_report_was_made() {
    let spare = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let port = spare.local_addr().unwrap().port();
    drop(spare);
    let mut agent = Agent::start(EXE, port, &["mcp"]);
    agent.call("report_progress", json!({ "stages": ["a"], "step": 1 }));
    // Windows 对空端口会自行重连
    std::thread::sleep(Duration::from_millis(1500));
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port)).unwrap();
    let (tx, rx) = channel();
    let started = now_ms();
    let _server = Server::start(listener, AgentsConfig::default(), Vec::new(), Probe(tx));
    let next = || {
        until(&rx, |seen| match seen {
            Seen::Sessions(mut list) => list.pop(),
            _ => None,
        })
    };
    assert!(next().updated_at < started);
    agent.call("report_progress", json!({ "done": 1, "total": 3 }));
    assert!(next().updated_at >= started);
}

#[test]
fn command_hook_updates_the_session_of_its_host() {
    let (_server, rx, port) = island(AgentsConfig::default());
    let mut agent = Agent::start(EXE, port, &["mcp"]);
    agent.call("report_progress", json!({ "stages": ["a"], "step": 1 }));
    until(&rx, |seen| {
        matches!(seen, Seen::Sessions(list) if !list.is_empty()).then_some(())
    });
    run_hook(port, "waiting");
    let s = until(&rx, |seen| match seen {
        Seen::Sessions(mut list) => list.pop(),
        _ => None,
    });
    assert_eq!(s.phase, Phase::Waiting);
    assert_eq!(s.ask, "permission");
}

#[test]
fn restarted_island_gets_the_whole_session_back() {
    let report = json!({ "title": "迁移", "stages": ["a", "b"], "step": 2, "done": 1, "total": 3 });
    let ask = json!({ "event": "PermissionRequest", "tool": "Bash", "detail": "清理" });
    let hook = |event: &str| json!({ "event": event, "agent": "" });
    type Act<'a> = Box<dyn Fn(&mut Agent, u16) + Send + 'a>;
    let mcp = |name: &'static str, args: Value| -> Act {
        Box::new(move |a, _| {
            a.call(name, args.clone());
        })
    };
    let cases: [(Vec<Act>, Phase); 4] = [
        (
            vec![mcp("report_progress", report.clone()), mcp("hook", ask)],
            Phase::Waiting,
        ),
        (
            vec![
                mcp("report_progress", report.clone()),
                Box::new(|_, port| run_hook(port, "waiting")),
            ],
            Phase::Waiting,
        ),
        (vec![mcp("hook", hook("UserPromptSubmit"))], Phase::Working),
        (
            vec![mcp("report_progress", report), mcp("hook", hook("Stop"))],
            Phase::Idle,
        ),
    ];
    std::thread::scope(|scope| {
        for (acts, phase) in cases {
            scope.spawn(move || {
                let (server, rx, port) = island(AgentsConfig::default());
                let relay = Relay::start(port);
                let mut agent = Agent::start(EXE, relay.port, &["mcp", "--hooks"]);
                for act in &acts {
                    act(&mut agent, port);
                }
                session(&rx, |s| s.phase == phase);
                // 等接入程序收到回传
                std::thread::sleep(Duration::from_millis(300));
                let mut before = server.sessions();
                let (_next, rx, port) = island(AgentsConfig::default());
                relay.cut(port);
                let after = session(&rx, |_| true);
                before[0].id = after.id;
                assert_eq!(after, before[0]);
            });
        }
    });
}

#[test]
fn dropped_connection_changes_nothing_on_the_island() {
    let (server, rx, port) = island(AgentsConfig::default());
    let relay = Relay::start(port);
    let mut agent = Agent::start(EXE, relay.port, &["mcp", "--hooks"]);
    agent.call("report_progress", json!({ "stages": ["a"], "step": 1 }));
    let ask = json!({ "event": "PermissionRequest", "tool": "Bash" });
    agent.call("hook", ask);
    let waiting = session(&rx, |s| s.phase == Phase::Waiting);
    server.settle(waiting.id);
    let muted = session(&rx, |s| s.muted);
    // 刚连上就断的要等下一次重试
    std::thread::sleep(Duration::from_secs(5));
    relay.cut(port);
    let seen = |rx: &Receiver<Seen>| {
        until(rx, |seen| match seen {
            Seen::Sessions(list) => Some(list),
            _ => None,
        })
    };
    let same = std::slice::from_ref(&muted);
    assert_eq!(seen(&rx), same);
    std::thread::sleep(Duration::from_secs(3));
    assert_eq!(server.sessions(), same);
    drop(agent);
    assert!(seen(&rx).is_empty());
}

#[test]
fn older_agents_are_still_shown_and_leave_at_once() {
    let (_server, rx, port) = island(AgentsConfig::default());
    let mut agent = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).unwrap();
    let hello = json!({ "token": TOKEN, "id": "codex", "source": "Codex", "cwd": "/a/b" });
    let report = json!({
        "t": "report", "title": "", "stages": ["a", "b"], "step": 2,
        "finished": false, "late": true, "done": 1, "total": 3, "unit": "",
    });
    writeln!(agent, "{hello}\n{report}").unwrap();
    let s = session(&rx, |_| true);
    assert_eq!((s.name(), s.step, s.phase), ("b", 2, Phase::Working));
    assert_eq!(s.count.unwrap().total, 3);
    drop(agent);
    until(&rx, |seen| {
        matches!(seen, Seen::Sessions(list) if list.is_empty()).then_some(())
    });
}

#[test]
fn interrupted_turn_leaves_the_island_without_finishing() {
    let (server, rx, port) = island(AgentsConfig::default());
    let mut agent = Agent::start(EXE, port, &["mcp", "--hooks"]);
    agent.call("report_progress", json!({ "stages": ["a"], "step": 1 }));
    agent.call("hook", json!({ "event": "Interrupt" }));
    let phases = |seen| match seen {
        Seen::Sessions(list) => Some(list.first().map(|s| s.phase)),
        _ => None,
    };
    assert_eq!(until(&rx, phases), Some(Phase::Working));
    assert_eq!(until(&rx, phases), None);
    assert!(server.sessions().is_empty());
    agent.call("hook", json!({ "event": "UserPromptSubmit" }));
    assert_eq!(until(&rx, phases), Some(Phase::Working));
    agent.call("hook", json!({ "event": "Stop" }));
    assert_eq!(until(&rx, phases), Some(Phase::Idle));
}

#[test]
fn test_message_names_the_project_it_ran_in() {
    let (_server, rx, port) = island(AgentsConfig::default());
    let dir = std::env::temp_dir().join(format!("我的项目 {}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut test = Command::new(EXE)
        .arg("test")
        .current_dir(&dir)
        .env("TOP_ISLAND_PORT", port.to_string())
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    let s = until(&rx, |seen| match seen {
        Seen::Sessions(mut list) => list.pop(),
        _ => None,
    });
    assert_eq!(s.project, dir.file_name().unwrap().to_string_lossy());
    assert!(test.wait().unwrap().success());
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn test_message_fails_when_another_program_holds_the_port() {
    for answer in ["", "220 ready\n"] {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        std::thread::spawn(move || {
            let (mut conn, _) = listener.accept().unwrap();
            conn.write_all(answer.as_bytes()).unwrap();
            let _ = std::io::copy(&mut conn, &mut std::io::sink());
        });
        let test = Command::new(EXE)
            .arg("test")
            .env("TOP_ISLAND_PORT", port.to_string())
            .output()
            .unwrap();
        assert!(!test.status.success(), "{answer:?}");
    }
}

#[test]
fn planner_tools_follow_access_and_calls_are_answered() {
    let (server, rx, port) = island(AgentsConfig::default());
    let mut agent = Agent::start(EXE, port, &["mcp"]);
    assert_eq!(agent.tools(), ["report_progress"]);
    let refused = agent.call("read_planner", json!({}));
    assert_eq!(refused["isError"], true);

    server.set_access(AgentsConfig {
        tasks: AgentAccess::Write,
        alarms: AgentAccess::Off,
    });
    assert_eq!(agent.read()["method"], "notifications/tools/list_changed");
    assert_eq!(
        agent.tools(),
        ["report_progress", "read_planner", "edit_planner"]
    );

    let args = json!({ "todos": [{ "text": "交电费" }] });
    agent.send(
        "tools/call",
        json!({ "name": "edit_planner", "arguments": args }),
    );
    let call = until(&rx, |seen| match seen {
        Seen::Planner(call) => Some(call),
        _ => None,
    });
    assert_eq!((call.source.as_str(), &call.args), ("Codex", &args));
    server.planner_reply(call.id, "1 added.", false);
    let reply = agent.read();
    assert_eq!(reply["result"]["content"][0]["text"], "1 added.");
    assert_eq!(reply["result"]["isError"], false);
}

#[test]
fn installs_over_a_running_exe() {
    let (_server, rx, port) = island(AgentsConfig::default());
    let dir = std::env::temp_dir().join(format!("top island 测试 {}", std::process::id()));
    setup::install(&dir, &std::fs::read(EXE).unwrap()).unwrap();
    let exe = dir.join("top-island-agent.exe");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    let agent = Agent::start(&exe.to_string_lossy(), port, &["mcp"]);
    until(&rx, |seen| matches!(seen, Seen::Tools(_)).then_some(()));
    setup::install(&dir, b"next version").unwrap();
    assert_eq!(std::fs::read(&exe).unwrap(), b"next version");
    drop(agent);
    std::fs::remove_dir_all(&dir).unwrap();
}
