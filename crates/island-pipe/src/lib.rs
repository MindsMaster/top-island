//! 仅限当前用户的命名管道 用法仿 TcpStream
#![cfg(windows)]

use std::io::{self, ErrorKind, Read, Write};
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::sync::Arc;
use std::time::{Duration, Instant};

use windows::core::{HSTRING, PWSTR};
use windows::Win32::Foundation::{
    LocalFree, ERROR_BROKEN_PIPE, ERROR_IO_PENDING, ERROR_NO_DATA, ERROR_OPERATION_ABORTED,
    ERROR_PIPE_BUSY, ERROR_PIPE_CONNECTED, GENERIC_READ, GENERIC_WRITE, HANDLE, HLOCAL,
    WAIT_OBJECT_0, WIN32_ERROR,
};
use windows::Win32::Security::Authorization::{
    ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
};
use windows::Win32::Security::{
    GetTokenInformation, TokenUser, PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES, TOKEN_QUERY,
    TOKEN_USER,
};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, ReadFile, WriteFile, FILE_FLAG_FIRST_PIPE_INSTANCE, FILE_FLAG_OVERLAPPED,
    FILE_SHARE_NONE, OPEN_EXISTING, PIPE_ACCESS_DUPLEX, SECURITY_IDENTIFICATION,
    SECURITY_SQOS_PRESENT,
};
use windows::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, WaitNamedPipeW, PIPE_READMODE_BYTE,
    PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE, PIPE_UNLIMITED_INSTANCES, PIPE_WAIT,
};
use windows::Win32::System::Threading::{
    CreateEventW, GetCurrentProcess, OpenProcessToken, SetEvent, WaitForMultipleObjects, INFINITE,
};
use windows::Win32::System::IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED};

pub const AGENTS: &str = "agents";
pub const KUGOU: &str = "kugou";
pub const NETEASE: &str = "netease";

const BUFFER: u32 = 64 * 1024;

#[derive(Debug)]
struct Shared {
    handle: OwnedHandle,
    closed: OwnedHandle,
}

#[derive(Debug)]
pub struct Pipe {
    shared: Arc<Shared>,
    done: OwnedHandle,
    read_timeout: Option<Duration>,
    write_timeout: Option<Duration>,
}

impl Pipe {
    pub fn connect(service: &str, wait: Duration) -> io::Result<Self> {
        let path = path(service, &user()?);
        let deadline = Instant::now() + wait;
        loop {
            let opened = unsafe {
                CreateFileW(
                    &path,
                    (GENERIC_READ | GENERIC_WRITE).0,
                    FILE_SHARE_NONE,
                    None,
                    OPEN_EXISTING,
                    FILE_FLAG_OVERLAPPED | SECURITY_SQOS_PRESENT | SECURITY_IDENTIFICATION,
                    None,
                )
            };
            let e = match opened {
                Ok(handle) => return Self::new(own(handle)),
                Err(e) => os(&e),
            };
            let left = deadline.saturating_duration_since(Instant::now());
            if !is(&e, ERROR_PIPE_BUSY) || left.is_zero() {
                return Err(e);
            }
            // 0 表示系统默认时长
            let _ = unsafe { WaitNamedPipeW(&path, millis(left).max(1)) };
        }
    }

    fn new(handle: OwnedHandle) -> io::Result<Self> {
        Ok(Self {
            shared: Arc::new(Shared {
                handle,
                closed: event()?,
            }),
            done: event()?,
            read_timeout: None,
            write_timeout: None,
        })
    }

    pub fn try_clone(&self) -> io::Result<Self> {
        Ok(Self {
            shared: Arc::clone(&self.shared),
            done: event()?,
            ..*self
        })
    }

    /// 只管本副本
    pub fn set_read_timeout(&mut self, timeout: Option<Duration>) {
        self.read_timeout = timeout;
    }

    /// 只管本副本
    pub fn set_write_timeout(&mut self, timeout: Option<Duration>) {
        self.write_timeout = timeout;
    }

    /// 对方要等副本全部释放才知道
    pub fn shutdown(&self) {
        let _ = unsafe { SetEvent(raw(&self.shared.closed)) };
    }

    fn run(
        &self,
        timeout: Option<Duration>,
        start: impl FnOnce(HANDLE, *mut OVERLAPPED) -> windows::core::Result<()>,
    ) -> io::Result<usize> {
        let handle = raw(&self.shared.handle);
        let mut op = OVERLAPPED {
            hEvent: raw(&self.done),
            ..Default::default()
        };
        if let Err(e) = start(handle, &mut op) {
            let e = os(&e);
            if !is(&e, ERROR_IO_PENDING) {
                return Err(e);
            }
        }
        let events = [raw(&self.done), raw(&self.shared.closed)];
        let woken =
            unsafe { WaitForMultipleObjects(&events, false, timeout.map_or(INFINITE, millis)) };
        if woken != WAIT_OBJECT_0 {
            let _ = unsafe { CancelIoEx(handle, Some(&op)) };
        }
        let mut n = 0;
        // 内核放手前 op 与缓冲区不可释放
        match unsafe { GetOverlappedResult(handle, &op, &mut n, true) } {
            Ok(()) => Ok(n as usize),
            Err(e) => {
                let e = os(&e);
                Err(if !is(&e, ERROR_OPERATION_ABORTED) {
                    e
                } else if woken.0 == WAIT_OBJECT_0.0 + 1 {
                    ErrorKind::ConnectionAborted.into()
                } else {
                    ErrorKind::TimedOut.into()
                })
            }
        }
    }
}

impl Read for Pipe {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let read = self.run(self.read_timeout, |handle, op| unsafe {
            ReadFile(handle, Some(buf), None, Some(op))
        });
        match read {
            Err(e) if is(&e, ERROR_BROKEN_PIPE) => Ok(0),
            read => read,
        }
    }
}

impl Write for Pipe {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.run(self.write_timeout, |handle, op| unsafe {
            WriteFile(handle, Some(buf), None, Some(op))
        })
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[derive(Debug)]
pub struct Listener {
    user: String,
    path: HSTRING,
    next: Option<Pipe>,
}

impl Listener {
    pub fn bind(service: &str) -> io::Result<Self> {
        let user = user()?;
        let path = path(service, &user);
        let next = Some(create(&path, &user, true)?);
        Ok(Self { user, path, next })
    }

    pub fn accept(&mut self, timeout: Option<Duration>) -> io::Result<Pipe> {
        let pipe = match self.next.take() {
            Some(pipe) => pipe,
            None => create(&self.path, &self.user, false)?,
        };
        let connected = pipe.run(timeout, |handle, op| unsafe {
            ConnectNamedPipe(handle, Some(op))
        });
        match connected {
            Ok(_) => {}
            // 对方先到 或写完已走
            Err(e) if is(&e, ERROR_PIPE_CONNECTED) || is(&e, ERROR_NO_DATA) => {}
            Err(e) => {
                if e.kind() == ErrorKind::TimedOut {
                    self.next = Some(pipe);
                }
                return Err(e);
            }
        }
        self.next = create(&self.path, &self.user, false).ok();
        Ok(pipe)
    }
}

fn create(path: &HSTRING, user: &str, first: bool) -> io::Result<Pipe> {
    let mut open = PIPE_ACCESS_DUPLEX | FILE_FLAG_OVERLAPPED;
    if first {
        open |= FILE_FLAG_FIRST_PIPE_INSTANCE;
    }
    let mut descriptor = PSECURITY_DESCRIPTOR::default();
    let handle = unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            &HSTRING::from(format!("D:P(A;;GA;;;{user})")),
            SDDL_REVISION_1,
            &mut descriptor,
            None,
        )
        .map_err(|e| os(&e))?;
        let security = SECURITY_ATTRIBUTES {
            nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: descriptor.0,
            bInheritHandle: false.into(),
        };
        let handle = CreateNamedPipeW(
            path,
            open,
            PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
            PIPE_UNLIMITED_INSTANCES,
            BUFFER,
            BUFFER,
            0,
            Some(&security),
        );
        let failed = handle.is_invalid().then(io::Error::last_os_error);
        LocalFree(Some(HLOCAL(descriptor.0)));
        match failed {
            Some(e) => return Err(e),
            None => own(handle),
        }
    };
    Pipe::new(handle)
}

fn path(service: &str, user: &str) -> HSTRING {
    format!(r"\\.\pipe\top-island-{service}-{user}").into()
}

/// 当前用户的 SID
fn user() -> io::Result<String> {
    // 容得下 TOKEN_USER 与最长的 SID
    let mut buf = [0u64; 16];
    unsafe {
        let mut token = HANDLE::default();
        OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token).map_err(|e| os(&e))?;
        let token = own(token);
        GetTokenInformation(
            raw(&token),
            TokenUser,
            Some(buf.as_mut_ptr().cast()),
            size_of_val(&buf) as u32,
            &mut 0,
        )
        .map_err(|e| os(&e))?;
        let user = &*buf.as_ptr().cast::<TOKEN_USER>();
        let mut text = PWSTR::null();
        ConvertSidToStringSidW(user.User.Sid, &mut text).map_err(|e| os(&e))?;
        let sid = text.to_string();
        LocalFree(Some(HLOCAL(text.0.cast())));
        sid.map_err(io::Error::other)
    }
}

fn event() -> io::Result<OwnedHandle> {
    let event = unsafe { CreateEventW(None, true, false, None) };
    event.map(own).map_err(|e| os(&e))
}

fn own(handle: HANDLE) -> OwnedHandle {
    unsafe { OwnedHandle::from_raw_handle(handle.0) }
}

fn raw(handle: &OwnedHandle) -> HANDLE {
    HANDLE(handle.as_raw_handle())
}

fn millis(d: Duration) -> u32 {
    d.as_millis().min(u128::from(INFINITE - 1)) as u32
}

/// HRESULT 低 16 位才是系统错误码
fn os(e: &windows::core::Error) -> io::Error {
    io::Error::from_raw_os_error(e.code().0 & 0xFFFF)
}

fn is(e: &io::Error, code: WIN32_ERROR) -> bool {
    e.raw_os_error() == Some(code.0 as i32)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader};
    use std::thread;

    const WAIT: Duration = Duration::from_secs(5);
    const SOON: Duration = Duration::from_millis(100);

    fn service(name: &str) -> String {
        format!("test-{name}-{}", std::process::id())
    }

    fn pair(name: &str) -> (Listener, Pipe, Pipe) {
        let name = service(name);
        let mut listener = Listener::bind(&name).unwrap();
        let client = Pipe::connect(&name, WAIT).unwrap();
        let server = listener.accept(Some(WAIT)).unwrap();
        (listener, server, client)
    }

    #[test]
    fn a_blocked_read_does_not_hold_up_writes() {
        let (_listener, server, mut client) = pair("duplex");
        let mut reading = client.try_clone().unwrap();
        let reader = thread::spawn(move || {
            let mut buf = [0; 16];
            let n = reading.read(&mut buf).unwrap();
            buf[..n].to_vec()
        });
        thread::sleep(SOON);
        client.write_all(b"ping\n").unwrap();
        let mut server = BufReader::new(server);
        let mut line = String::new();
        server.read_line(&mut line).unwrap();
        assert_eq!(line, "ping\n");
        server.get_mut().write_all(b"pong").unwrap();
        assert_eq!(reader.join().unwrap(), b"pong");
    }

    #[test]
    fn a_name_is_held_once_and_free_after_everyone_left() {
        let (listener, server, client) = pair("name");
        let name = service("name");
        assert!(Listener::bind(&name).is_err());
        drop((listener, server, client));
        Listener::bind(&name).unwrap();
        assert!(Pipe::connect(&name, SOON).is_err());
    }

    #[test]
    fn many_clients_at_once_all_get_through() {
        let name = service("many");
        let mut listener = Listener::bind(&name).unwrap();
        let clients: Vec<_> = (0..20u8)
            .map(|i| {
                let name = name.clone();
                thread::spawn(move || {
                    let mut pipe = Pipe::connect(&name, WAIT).unwrap();
                    pipe.write_all(&[i]).unwrap();
                })
            })
            .collect();
        let mut seen: Vec<u8> = (0..20)
            .map(|_| {
                let mut all = Vec::new();
                let mut pipe = listener.accept(Some(WAIT)).unwrap();
                pipe.read_to_end(&mut all).unwrap();
                all[0]
            })
            .collect();
        clients.into_iter().for_each(|c| c.join().unwrap());
        seen.sort_unstable();
        assert_eq!(seen, (0..20).collect::<Vec<u8>>());
    }

    #[test]
    fn what_was_sent_before_leaving_is_still_read() {
        let name = service("leave");
        let mut listener = Listener::bind(&name).unwrap();
        let mut client = Pipe::connect(&name, WAIT).unwrap();
        client.write_all(b"bye").unwrap();
        drop(client);
        let mut all = Vec::new();
        let mut server = listener.accept(Some(WAIT)).unwrap();
        server.read_to_end(&mut all).unwrap();
        assert_eq!(all, b"bye");
        assert!(server.write(b"x").is_err());
    }

    #[test]
    fn waiting_stops_at_the_timeout_and_nothing_is_lost() {
        let name = service("timeout");
        let mut listener = Listener::bind(&name).unwrap();
        let e = listener.accept(Some(SOON)).unwrap_err();
        assert_eq!(e.kind(), ErrorKind::TimedOut);
        let mut client = Pipe::connect(&name, WAIT).unwrap();
        let mut server = listener.accept(Some(WAIT)).unwrap();
        server.set_read_timeout(Some(SOON));
        let mut buf = [0; 8];
        let e = server.read(&mut buf).unwrap_err();
        assert_eq!(e.kind(), ErrorKind::TimedOut);
        client.write_all(b"late").unwrap();
        assert_eq!(server.read(&mut buf).unwrap(), 4);
    }

    #[test]
    fn a_reader_that_never_reads_cannot_block_a_write_forever() {
        let (_listener, mut server, _client) = pair("full");
        server.set_write_timeout(Some(SOON));
        let e = server.write_all(&vec![0; BUFFER as usize * 4]).unwrap_err();
        assert_eq!(e.kind(), ErrorKind::TimedOut);
    }

    #[test]
    fn shutdown_wakes_the_reading_copy() {
        let (_listener, server, mut client) = pair("shutdown");
        let mut reading = server.try_clone().unwrap();
        let reader = thread::spawn(move || reading.read(&mut [0; 8]).unwrap_err().kind());
        thread::sleep(SOON);
        server.shutdown();
        assert_eq!(reader.join().unwrap(), ErrorKind::ConnectionAborted);
        drop(server);
        assert_eq!(client.read(&mut [0; 8]).unwrap(), 0);
    }
}
