use std::io::{BufRead, BufReader, Write};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::OnceLock;
use std::thread;
use std::time::Duration;

use island_pipe::Pipe;

use crate::page;

const CONNECT_WAIT: Duration = Duration::from_secs(1);
const WRITE_TIMEOUT: Duration = Duration::from_secs(1);
const RETRY_EVERY: Duration = Duration::from_secs(3);
/// 页面收到后重报一次状态
const OPEN: &str = r#"{"type":"open"}"#;

enum Msg {
    Send(String),
    Closed,
}

pub fn send(text: String) {
    static TX: OnceLock<Sender<Msg>> = OnceLock::new();
    let tx = TX.get_or_init(|| {
        let (tx, rx) = channel();
        let closed = tx.clone();
        thread::spawn(move || run(&rx, &closed));
        tx
    });
    let _ = tx.send(Msg::Send(text));
}

fn run(rx: &Receiver<Msg>, closed: &Sender<Msg>) {
    loop {
        if let Ok(pipe) = Pipe::connect(island_pipe::NETEASE, CONNECT_WAIT) {
            session(pipe, rx, closed.clone());
        }
        thread::sleep(RETRY_EVERY);
        while rx.try_recv().is_ok() {}
    }
}

fn session(mut pipe: Pipe, rx: &Receiver<Msg>, closed: Sender<Msg>) {
    let Ok(reading) = pipe.try_clone() else {
        return;
    };
    let reader = thread::spawn(move || {
        for line in BufReader::new(reading).lines().map_while(Result::ok) {
            page::deliver(&line);
        }
        let _ = closed.send(Msg::Closed);
    });
    page::deliver(OPEN);
    pipe.set_write_timeout(Some(WRITE_TIMEOUT));
    for msg in rx {
        let Msg::Send(text) = msg else { break };
        if pipe.write_all(format!("{text}\n").as_bytes()).is_err() {
            break;
        }
    }
    pipe.shutdown();
    let _ = reader.join();
}
