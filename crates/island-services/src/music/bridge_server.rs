//! 管道上每行一条 JSON

use std::io::{BufRead, BufReader, ErrorKind, Write};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

use island_pipe::{Listener, Pipe};

const RETRY_EVERY: Duration = if cfg!(test) {
    Duration::from_millis(400)
} else {
    Duration::from_secs(30)
};

const ACCEPT_EVERY: Duration = Duration::from_millis(200);
const WRITE_TIMEOUT: Duration = Duration::from_secs(1);

#[derive(Debug, Default)]
struct State {
    wanted: bool,
    conn: Option<Pipe>,
}

#[derive(Debug, Default)]
struct Shared {
    state: Mutex<State>,
    switched: Condvar,
}

impl Shared {
    fn state(&self) -> std::sync::MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn wait_on(&self) {
        let _on = self
            .switched
            .wait_while(self.state(), |s| !s.wanted)
            .unwrap_or_else(|e| e.into_inner());
    }

    fn wait_off(&self, timeout: Duration) {
        let _off = self
            .switched
            .wait_timeout_while(self.state(), timeout, |s| s.wanted)
            .unwrap_or_else(|e| e.into_inner());
    }

    /// 期间关掉返回假
    fn connect(&self, pipe: &Pipe) -> bool {
        let Ok(mut conn) = pipe.try_clone() else {
            return false;
        };
        conn.set_write_timeout(Some(WRITE_TIMEOUT));
        let mut state = self.state();
        if state.wanted {
            state.conn = Some(conn);
        }
        state.wanted
    }
}

#[derive(Debug)]
pub struct BridgeServer {
    shared: Arc<Shared>,
}

impl BridgeServer {
    /// on_frame 返回真才通知 on_change
    pub fn start(
        service: &str,
        on_frame: impl Fn(&serde_json::Value) -> bool + Send + 'static,
        on_close: impl Fn() + Send + 'static,
        on_change: fn(),
    ) -> Self {
        let shared = Arc::new(Shared::default());
        let server_shared = Arc::clone(&shared);
        let name = format!("{service}-bridge");
        let service = service.to_string();
        if let Err(e) = std::thread::Builder::new()
            .name(name.clone())
            .spawn(move || serve(&service, &server_shared, on_frame, on_close, on_change))
        {
            eprintln!("[{name}] 服务端线程启动失败: {e}");
        }
        Self { shared }
    }

    pub fn set_wanted(&self, on: bool) {
        let mut state = self.shared.state();
        state.wanted = on;
        if let Some(conn) = state.conn.as_ref().filter(|_| !on) {
            conn.shutdown();
        }
        self.shared.switched.notify_all();
    }

    pub fn is_connected(&self) -> bool {
        self.shared.state().conn.is_some()
    }

    pub fn send(&self, frame: &serde_json::Value) -> bool {
        let mut state = self.shared.state();
        let Some(conn) = &mut state.conn else {
            return false;
        };
        conn.write_all(format!("{frame}\n").as_bytes()).is_ok()
    }
}

/// 串行单连接 只有一个宿主进程会连
fn serve(
    service: &str,
    shared: &Shared,
    on_frame: impl Fn(&serde_json::Value) -> bool,
    on_close: impl Fn(),
    on_change: fn(),
) {
    let mut reported = false;
    loop {
        shared.wait_on();
        let mut listener = match Listener::bind(service) {
            Ok(l) => l,
            Err(e) => {
                if !std::mem::replace(&mut reported, true) {
                    eprintln!("[{service}-bridge] 监听管道失败: {e}");
                }
                shared.wait_off(RETRY_EVERY);
                continue;
            }
        };
        while shared.state().wanted {
            let pipe = match listener.accept(Some(ACCEPT_EVERY)) {
                Ok(pipe) => pipe,
                Err(e) if e.kind() == ErrorKind::TimedOut => continue,
                Err(e) => {
                    eprintln!("[{service}-bridge] 接受连接失败: {e}");
                    shared.wait_off(ACCEPT_EVERY);
                    continue;
                }
            };
            if !shared.connect(&pipe) {
                continue;
            }
            // panic 只断本连接 线程死了永久失联
            let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                read_frames(pipe, &on_frame, on_change);
            }));
            if r.is_err() {
                eprintln!("[{service}-bridge] 连接处理 panic，已断开该连接");
            }
            shared.state().conn = None;
            on_close();
            on_change();
        }
    }
}

fn read_frames(pipe: Pipe, on_frame: &impl Fn(&serde_json::Value) -> bool, on_change: fn()) {
    for line in BufReader::new(pipe).split(b'\n') {
        let Ok(line) = line else { return };
        if serde_json::from_slice(&line).is_ok_and(|frame| on_frame(&frame)) {
            on_change();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};
    use std::sync::mpsc::{channel, Receiver};
    use std::time::Instant;

    const WAIT: Duration = Duration::from_secs(3);

    fn start(name: &str) -> (String, BridgeServer, Receiver<Value>) {
        let service = format!("test-{name}-{}", std::process::id());
        let (tx, rx) = channel();
        let on_frame = move |frame: &Value| tx.send(frame.clone()).is_ok();
        let server = BridgeServer::start(&service, on_frame, || {}, || {});
        (service, server, rx)
    }

    fn listening(service: &str) -> bool {
        Listener::bind(service).is_err()
    }

    fn eventually(done: impl Fn() -> bool) -> bool {
        let deadline = Instant::now() + WAIT;
        while !done() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(20));
        }
        done()
    }

    #[test]
    fn taken_pipe_is_retried() {
        let (service, server, _rx) = start("retry");
        let taken = Listener::bind(&service).unwrap();
        server.set_wanted(true);
        std::thread::sleep(RETRY_EVERY / 2);
        drop(taken);
        std::thread::sleep(RETRY_EVERY * 3);
        assert!(listening(&service));
    }

    #[test]
    fn retry_stops_while_unwanted() {
        let (service, server, _rx) = start("unwanted");
        let taken = Listener::bind(&service).unwrap();
        server.set_wanted(true);
        std::thread::sleep(RETRY_EVERY / 2);
        server.set_wanted(false);
        drop(taken);
        std::thread::sleep(RETRY_EVERY * 3);
        assert!(!listening(&service));
        server.set_wanted(true);
        std::thread::sleep(RETRY_EVERY / 2);
        assert!(listening(&service));
    }

    #[test]
    fn switching_off_drops_the_connection_until_switched_on_again() {
        let (service, server, _rx) = start("switch");
        for _ in 0..2 {
            assert!(!listening(&service));
            server.set_wanted(true);
            assert!(eventually(|| listening(&service)));
            let pipe = Pipe::connect(&service, WAIT).unwrap();
            assert!(eventually(|| server.is_connected()));
            server.set_wanted(false);
            let left = BufReader::new(pipe).lines().next();
            assert!(left.is_none_or(|line| line.is_err()));
            assert!(eventually(|| !server.is_connected() && !listening(&service)));
        }
    }

    #[test]
    fn frames_go_both_ways_and_malformed_ones_are_dropped() {
        let (service, server, rx) = start("frames");
        assert!(!server.send(&json!({})));
        server.set_wanted(true);
        assert!(eventually(|| listening(&service)));
        let mut pipe = Pipe::connect(&service, WAIT).unwrap();
        pipe.write_all("not json\n{\"title\":\"洗牌\"}\n".as_bytes())
            .unwrap();
        assert_eq!(rx.recv_timeout(WAIT).unwrap()["title"], "洗牌");
        let seek = json!({ "type": "control", "action": "seek" });
        assert!(server.send(&seek));
        let line = BufReader::new(pipe).lines().next().unwrap().unwrap();
        assert_eq!(serde_json::from_str::<Value>(&line).unwrap(), seek);
        assert!(eventually(|| !server.is_connected()));
    }
}
