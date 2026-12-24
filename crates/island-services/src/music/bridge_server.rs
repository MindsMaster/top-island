//! 与注入组件约定首帧带 token

use std::collections::VecDeque;
use std::io::ErrorKind;
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use tungstenite::handshake::server::{Callback, ErrorResponse, Request, Response};
use tungstenite::Message;

const RETRY_EVERY: Duration = if cfg!(test) {
    Duration::from_millis(400)
} else {
    Duration::from_secs(30)
};

const ACCEPT_EVERY: Duration = Duration::from_millis(200);

#[derive(Debug, Clone, Copy)]
pub struct Endpoint {
    pub name: &'static str,
    /// 须与注入组件一致
    pub port: u16,
    pub token: &'static str,
}

#[derive(Debug, Default)]
struct Shared {
    connected: AtomicBool,
    outbox: Mutex<VecDeque<String>>,
    wanted: Mutex<bool>,
    switched: Condvar,
}

impl Shared {
    fn wait_on(&self) {
        let wanted = self.wanted.lock().unwrap_or_else(|e| e.into_inner());
        let _on = self
            .switched
            .wait_while(wanted, |on| !*on)
            .unwrap_or_else(|e| e.into_inner());
    }

    /// 期间关掉返回真
    fn wait_off(&self, timeout: Duration) -> bool {
        let wanted = self.wanted.lock().unwrap_or_else(|e| e.into_inner());
        let (wanted, _) = self
            .switched
            .wait_timeout_while(wanted, timeout, |on| *on)
            .unwrap_or_else(|e| e.into_inner());
        !*wanted
    }

    fn wanted(&self) -> bool {
        *self.wanted.lock().unwrap_or_else(|e| e.into_inner())
    }
}

#[derive(Debug)]
pub struct BridgeServer {
    shared: Arc<Shared>,
}

impl BridgeServer {
    /// on_frame 返回真才通知 on_change
    pub fn start(
        endpoint: Endpoint,
        on_frame: impl Fn(&serde_json::Value) -> bool + Send + 'static,
        on_close: impl Fn() + Send + 'static,
        on_change: fn(),
    ) -> Self {
        let shared = Arc::new(Shared::default());
        let server_shared = Arc::clone(&shared);
        let name = endpoint.name;
        if let Err(e) = std::thread::Builder::new()
            .name(name.into())
            .spawn(move || serve(endpoint, &server_shared, on_frame, on_close, on_change))
        {
            eprintln!("[{name}] WS 服务端线程启动失败: {e}");
        }
        Self { shared }
    }

    pub fn set_wanted(&self, on: bool) {
        *self.shared.wanted.lock().unwrap_or_else(|e| e.into_inner()) = on;
        self.shared.switched.notify_all();
    }

    pub fn is_connected(&self) -> bool {
        self.shared.connected.load(Ordering::Acquire)
    }

    pub fn send(&self, frame: String) -> bool {
        if !self.is_connected() {
            return false;
        }
        self.shared
            .outbox
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push_back(frame);
        true
    }
}

/// WebSocket 不受 CORS 约束 任意网页都能连本机
struct RefuseWebOrigin;

impl Callback for RefuseWebOrigin {
    fn on_request(self, req: &Request, resp: Response) -> Result<Response, ErrorResponse> {
        if let Some(origin) = req.headers().get("origin") {
            let o = origin.to_str().unwrap_or("");
            if o.starts_with("http://") || o.starts_with("https://") {
                let refused = tungstenite::http::Response::builder()
                    .status(tungstenite::http::StatusCode::FORBIDDEN)
                    .body(Some("origin not allowed".to_string()))
                    .expect("build refuse response");
                return Err(refused);
            }
        }
        Ok(resp)
    }
}

/// 串行单连接 只有一个宿主进程会连
fn serve(
    endpoint: Endpoint,
    shared: &Shared,
    on_frame: impl Fn(&serde_json::Value) -> bool,
    on_close: impl Fn(),
    on_change: fn(),
) {
    let name = endpoint.name;
    let mut reported = false;
    loop {
        shared.wait_on();
        let listener = match listen(endpoint.port) {
            Ok(l) => l,
            Err(e) => {
                if !std::mem::replace(&mut reported, true) {
                    eprintln!("[{name}] 绑定 127.0.0.1:{} 失败: {e}", endpoint.port);
                }
                shared.wait_off(RETRY_EVERY);
                continue;
            }
        };
        while !shared.wait_off(ACCEPT_EVERY) {
            match listener.accept() {
                Ok((tcp, _)) => {
                    // panic 只断本连接 线程死了永久失联
                    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                        handle_conn(endpoint, shared, tcp, &on_frame, on_change)
                    }));
                    if r.is_err() {
                        eprintln!("[{name}] 连接处理 panic，已断开该连接");
                    }
                }
                Err(e) if e.kind() == ErrorKind::WouldBlock => continue,
                Err(e) => eprintln!("[{name}] 接受连接失败: {e}"),
            }
            let was_connected = shared.connected.swap(false, Ordering::AcqRel);
            shared
                .outbox
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .clear();
            if was_connected {
                on_close();
                on_change();
            }
        }
    }
}

fn listen(port: u16) -> std::io::Result<TcpListener> {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port))?;
    listener.set_nonblocking(true)?;
    Ok(listener)
}

fn handle_conn(
    endpoint: Endpoint,
    shared: &Shared,
    tcp: TcpStream,
    on_frame: &impl Fn(&serde_json::Value) -> bool,
    on_change: fn(),
) {
    let name = endpoint.name;
    // 非阻塞随监听套接字继承
    // 读超时让循环能发 outbox WouldBlock 时 tungstenite 保留半包
    if let Err(e) = tcp
        .set_nonblocking(false)
        .and_then(|()| tcp.set_read_timeout(Some(Duration::from_millis(150))))
    {
        eprintln!("[{name}] 设置读超时失败: {e}");
        return;
    }
    let mut ws = match tungstenite::accept_hdr(tcp, RefuseWebOrigin) {
        Ok(ws) => ws,
        Err(e) => {
            eprintln!("[{name}] WebSocket 握手失败: {e}");
            return;
        }
    };

    let mut authed = false;
    // 未鉴权连接不得久占唯一连接位
    let auth_deadline = Instant::now() + Duration::from_secs(5);
    while shared.wanted() {
        loop {
            let next = shared
                .outbox
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .pop_front();
            let Some(text) = next else { break };
            if ws.send(Message::text(text)).is_err() {
                return;
            }
        }

        if !authed && Instant::now() >= auth_deadline {
            return;
        }

        match ws.read() {
            Ok(Message::Text(text)) => {
                let Some(frame) = authenticate(text.as_str(), &mut authed, endpoint.token) else {
                    continue;
                };
                shared.connected.store(true, Ordering::Release);
                if on_frame(&frame) {
                    on_change();
                }
            }
            Ok(Message::Ping(payload)) => {
                let _ = ws.send(Message::Pong(payload));
            }
            Ok(Message::Close(_)) => return,
            Ok(_) => {}
            Err(tungstenite::Error::Io(e))
                if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {}
            Err(_) => return,
        }
    }
}

/// 未鉴权或非 JSON 返回 None
fn authenticate(text: &str, authed: &mut bool, token: &str) -> Option<serde_json::Value> {
    let v = serde_json::from_str::<serde_json::Value>(text).ok()?;
    if !*authed {
        if v.get("token").and_then(|t| t.as_str()) != Some(token) {
            return None;
        }
        *authed = true;
    }
    Some(v)
}

#[cfg(test)]
mod tests {
    use super::*;

    const TOKEN: &str = "test-token";

    #[test]
    fn frames_without_token_are_rejected_until_authed() {
        let mut authed = false;
        assert!(authenticate(r#"{"type":"state"}"#, &mut authed, TOKEN).is_none());
        assert!(!authed);
        assert!(authenticate(r#"{"type":"hello","token":"wrong"}"#, &mut authed, TOKEN).is_none());
        assert!(!authed);
    }

    #[test]
    fn token_authenticates_then_later_frames_pass() {
        let mut authed = false;
        let hello = format!(r#"{{"type":"hello","token":"{TOKEN}"}}"#);
        assert!(authenticate(&hello, &mut authed, TOKEN).is_some());
        assert!(authed);
        let v = authenticate(r#"{"type":"state","positionMs":5}"#, &mut authed, TOKEN).unwrap();
        assert_eq!(v["positionMs"], 5);
    }

    fn start(port: u16) -> BridgeServer {
        let endpoint = Endpoint {
            name: "test-bridge",
            port,
            token: TOKEN,
        };
        BridgeServer::start(endpoint, |_| false, || {}, || {})
    }

    fn occupied() -> (TcpListener, u16) {
        let taken = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let port = taken.local_addr().unwrap().port();
        (taken, port)
    }

    fn listening(port: u16) -> bool {
        TcpListener::bind((Ipv4Addr::LOCALHOST, port)).is_err()
    }

    #[test]
    fn taken_port_is_retried() {
        let (taken, port) = occupied();
        let server = start(port);
        server.set_wanted(true);
        std::thread::sleep(RETRY_EVERY / 2);
        drop(taken);
        std::thread::sleep(RETRY_EVERY * 3);
        assert!(listening(port));
    }

    #[test]
    fn retry_stops_while_unwanted() {
        let (taken, port) = occupied();
        let server = start(port);
        server.set_wanted(true);
        std::thread::sleep(RETRY_EVERY / 2);
        server.set_wanted(false);
        drop(taken);
        std::thread::sleep(RETRY_EVERY * 3);
        assert!(!listening(port));
        server.set_wanted(true);
        std::thread::sleep(RETRY_EVERY / 2);
        assert!(listening(port));
    }

    fn eventually(done: impl Fn() -> bool) -> bool {
        let deadline = Instant::now() + Duration::from_secs(3);
        while !done() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(20));
        }
        done()
    }

    #[test]
    fn switching_off_drops_the_connection_until_switched_on_again() {
        let (taken, port) = occupied();
        drop(taken);
        let server = start(port);
        assert!(!eventually(|| listening(port)));
        for _ in 0..2 {
            server.set_wanted(true);
            assert!(eventually(|| listening(port)));
            let (mut ws, _) = tungstenite::connect(format!("ws://127.0.0.1:{port}/")).unwrap();
            let hello = format!(r#"{{"type":"hello","token":"{TOKEN}"}}"#);
            ws.send(Message::text(hello)).unwrap();
            assert!(eventually(|| server.is_connected()));
            server.set_wanted(false);
            assert!(eventually(|| !server.is_connected() && !listening(port)));
            assert!(ws.read().is_err());
        }
    }

    #[test]
    fn malformed_json_is_dropped() {
        let mut authed = true;
        assert!(authenticate("not json", &mut authed, TOKEN).is_none());
    }
}
