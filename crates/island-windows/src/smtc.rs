use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use windows::core::{Ref, RuntimeType, BOOL};
use windows::Foundation::TypedEventHandler;
use windows::Media::Control::{
    CurrentSessionChangedEventArgs, GlobalSystemMediaTransportControlsSession as Session,
    GlobalSystemMediaTransportControlsSessionManager as SessionManager,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus as PlaybackStatus,
    MediaPropertiesChangedEventArgs, PlaybackInfoChangedEventArgs, SessionsChangedEventArgs,
    TimelinePropertiesChangedEventArgs,
};
use windows::Storage::Streams::DataReader;
use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM, WPARAM};
use windows::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP,
    VIRTUAL_KEY, VK_MEDIA_NEXT_TRACK, VK_MEDIA_PLAY_PAUSE, VK_MEDIA_PREV_TRACK,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetWindowTextLengthW, GetWindowThreadProcessId, SendMessageTimeoutW,
    SMTO_ABORTIFHUNG, WM_APPCOMMAND,
};
use windows_future::{AsyncStatus, IAsyncOperation};

use crate::coreaudio::com_init_mta;
use crate::error::{Result, WinError};

#[derive(Debug, Clone, Default)]
pub struct SmtcSessionInfo {
    pub title: String,
    pub artist: String,
    /// SourceAppUserModelId win32 为 exe 名 UWP 为包族名
    pub app: String,
    pub playing: bool,
    pub position_ms: i64,
    pub duration_ms: i64,
    pub seek_supported: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaAction {
    Play,
    Pause,
    Next,
    Prev,
}

/// 个别会话异步永不完成 须超时兜底
const ASYNC_TIMEOUT: Duration = Duration::from_secs(3);

/// E_ABORT
fn timeout_err() -> windows::core::Error {
    windows::core::Error::from(windows::core::HRESULT(0x8000_4004u32 as i32))
}

fn block_on<T: RuntimeType>(op: &IAsyncOperation<T>) -> windows::core::Result<T> {
    let deadline = Instant::now() + ASYNC_TIMEOUT;
    while op.Status()? == AsyncStatus::Started {
        if Instant::now() >= deadline {
            return Err(timeout_err());
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    op.GetResults()
}

/// LoadAsync 返回专属类型 走不了 block_on
fn block_on_load(
    op: &windows::Storage::Streams::DataReaderLoadOperation,
) -> windows::core::Result<u32> {
    let deadline = Instant::now() + ASYNC_TIMEOUT;
    while op.Status()? == AsyncStatus::Started {
        if Instant::now() >= deadline {
            return Err(timeout_err());
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    op.GetResults()
}

/// 自己放的铃声也会成为会话
fn is_self_session(app_id: &str) -> bool {
    if app_id.is_empty() {
        return false;
    }
    let id = app_id.to_lowercase();
    id.contains("topisland")
        || id.contains("top-island")
        || id.contains("island-app")
        || id.contains("electron.exe")
}

fn now_1601_100ns() -> i64 {
    let unix_100ns = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| (d.as_nanos() / 100) as i64)
        .unwrap_or(0);
    unix_100ns + 116_444_736_000_000_000
}

/// 非线程安全 调用方加锁
#[derive(Debug, Default)]
pub struct SmtcClient {
    manager: Option<SessionManager>,
    manager_time: Option<Instant>,
    trouble: Option<String>,
}

impl SmtcClient {
    pub const fn new() -> Self {
        Self {
            manager: None,
            manager_time: None,
            trouble: None,
        }
    }

    /// 新建后时间线延迟填充 故常驻
    fn manager(&mut self) -> Result<&SessionManager> {
        let stale = self
            .manager_time
            .is_none_or(|t| t.elapsed() > Duration::from_secs(30));
        if self.manager.is_none() || stale {
            com_init_mta();
            let mgr = block_on(
                &SessionManager::RequestAsync().map_err(|e| WinError::api("SMTC 管理器", e))?,
            )
            .map_err(|e| WinError::api("SMTC 管理器", e))?;
            self.manager = Some(mgr);
            self.manager_time = Some(Instant::now());
        }
        Ok(self.manager.as_ref().expect("manager 刚写入"))
    }

    /// 同一来源多会话时播放中的在前
    fn all(&mut self) -> Result<Vec<(String, Session)>> {
        let sessions = self
            .manager()?
            .GetSessions()
            .map_err(|e| WinError::api("SMTC 会话列表", e))?;
        let mut out: Vec<(String, Session, bool)> = Vec::new();
        for s in (0..sessions.Size().unwrap_or(0)).filter_map(|i| sessions.GetAt(i).ok()) {
            let app = s
                .SourceAppUserModelId()
                .map(|a| a.to_string_lossy())
                .unwrap_or_default();
            if app.is_empty() || is_self_session(&app) {
                continue;
            }
            let playing = s
                .GetPlaybackInfo()
                .and_then(|i| i.PlaybackStatus())
                .is_ok_and(|st| st == PlaybackStatus::Playing);
            match out.iter_mut().find(|(a, _, _)| *a == app) {
                Some(slot) if playing && !slot.2 => *slot = (app, s, playing),
                Some(_) => {}
                None => out.push((app, s, playing)),
            }
        }
        Ok(out.into_iter().map(|(a, s, _)| (a, s)).collect())
    }

    fn find(&mut self, app: &str) -> Option<Session> {
        self.all()
            .unwrap_or_default()
            .into_iter()
            .find_map(|(a, s)| (a == app).then_some(s))
    }

    /// 每个来源应用一条
    pub fn sessions(&mut self) -> Vec<SmtcSessionInfo> {
        let mut trouble = None;
        let all = self.all().unwrap_or_else(|e| {
            trouble = Some(e.to_string());
            Vec::new()
        });
        let read = |(app, s)| info_of(app, &s).map_err(|e| trouble = Some(e.to_string()));
        let list = all.into_iter().map(read).filter_map(|r| r.ok()).collect();
        // 每两秒轮询 只记变化
        if self.trouble != trouble {
            if let Some(e) = &trouble {
                eprintln!("[smtc] 读取媒体会话失败: {e}");
            }
            self.trouble = trouble;
        }
        list
    }

    pub fn thumbnail(&mut self, app: &str) -> Option<Vec<u8>> {
        let session = self.find(app)?;
        match thumbnail_of(&session) {
            Ok(t) => t,
            Err(e) => {
                eprintln!("[smtc] 读取封面失败: {e}");
                None
            }
        }
    }

    /// 位置参数单位 100ns
    pub fn seek(&mut self, app: &str, position_ms: i64) -> Result<()> {
        let Some(session) = self.find(app) else {
            return Err(WinError::api("SMTC seek", "没有媒体会话"));
        };
        block_on(
            &session
                .TryChangePlaybackPositionAsync(position_ms.max(0) * 10_000)
                .map_err(|e| WinError::api("SMTC seek", e))?,
        )
        .map_err(|e| WinError::api("SMTC seek", e))?;
        Ok(())
    }

    /// 逐级回退 会话接口 定向 APPCOMMAND 全局媒体键
    /// 网易云 TryPauseAsync 会假成功 上层按播放态纠偏
    pub fn control(&mut self, app: &str, action: MediaAction) {
        let mut ok = false;
        if let Some(session) = self.find(app) {
            let op = match action {
                MediaAction::Play => session.TryPlayAsync(),
                MediaAction::Pause => session.TryPauseAsync(),
                MediaAction::Next => session.TrySkipNextAsync(),
                MediaAction::Prev => session.TrySkipPreviousAsync(),
            };
            match op.and_then(|op| block_on(&op)) {
                Ok(v) => ok = v,
                Err(e) => eprintln!("[smtc] 会话级控制 {action:?} 失败，走兜底链路: {e}"),
            }
        }
        if ok {
            return;
        }
        // APPCOMMAND_MEDIA_PLAY PAUSE NEXTTRACK PREVIOUSTRACK
        let cmd = match action {
            MediaAction::Play => 46,
            MediaAction::Pause => 47,
            MediaAction::Next => 11,
            MediaAction::Prev => 12,
        };
        if send_app_command(app, cmd) {
            return;
        }
        let vk = match action {
            MediaAction::Play | MediaAction::Pause => VK_MEDIA_PLAY_PAUSE,
            MediaAction::Next => VK_MEDIA_NEXT_TRACK,
            MediaAction::Prev => VK_MEDIA_PREV_TRACK,
        };
        press_media_key(vk);
    }
}

fn info_of(app: String, session: &Session) -> Result<SmtcSessionInfo> {
    let props = block_on(
        &session
            .TryGetMediaPropertiesAsync()
            .map_err(|e| WinError::api("SMTC 曲目信息", e))?,
    )
    .map_err(|e| WinError::api("SMTC 曲目信息", e))?;
    let playback = session
        .GetPlaybackInfo()
        .map_err(|e| WinError::api("SMTC 播放状态", e))?;
    let playing = playback
        .PlaybackStatus()
        .map_err(|e| WinError::api("SMTC 播放状态", e))?
        == PlaybackStatus::Playing;

    let mut position_ms = 0i64;
    let mut duration_ms = 0i64;
    match session.GetTimelineProperties() {
        Ok(timeline) => {
            let end_ms = timeline.EndTime().map(|t| t.Duration / 10_000).unwrap_or(0);
            if end_ms > 0 {
                position_ms = timeline
                    .Position()
                    .map(|t| t.Duration / 10_000)
                    .unwrap_or(0);
                duration_ms = end_ms;
                if playing {
                    let updated = timeline.LastUpdatedTime().map_or(0, |t| t.UniversalTime);
                    position_ms = advance(position_ms, duration_ms, updated, now_1601_100ns());
                }
            }
        }
        Err(e) => eprintln!("[smtc] 读取时间轴失败（按无时间轴处理）: {e}"),
    }

    let seek_supported = match playback.Controls() {
        Ok(c) => c.IsPlaybackPositionEnabled().unwrap_or(false),
        Err(e) => {
            eprintln!("[smtc] 读取控制能力失败（按不支持 seek 处理）: {e}");
            false
        }
    };

    Ok(SmtcSessionInfo {
        title: props
            .Title()
            .map(|s| s.to_string_lossy())
            .unwrap_or_default(),
        artist: props
            .Artist()
            .map(|s| s.to_string_lossy())
            .unwrap_or_default(),
        app,
        playing,
        position_ms,
        duration_ms,
        seek_supported,
    })
}

/// LastUpdatedTime 未设置时为 0
fn advance(position_ms: i64, duration_ms: i64, updated_100ns: i64, now_100ns: i64) -> i64 {
    if updated_100ns <= 0 {
        return position_ms;
    }
    let elapsed_ms = (now_100ns - updated_100ns).max(0) / 10_000;
    (position_ms + elapsed_ms).min(duration_ms)
}

fn thumbnail_of(session: &Session) -> Result<Option<Vec<u8>>> {
    let props = block_on(
        &session
            .TryGetMediaPropertiesAsync()
            .map_err(|e| WinError::api("SMTC 曲目信息", e))?,
    )
    .map_err(|e| WinError::api("SMTC 曲目信息", e))?;
    let Ok(thumb_ref) = props.Thumbnail() else {
        return Ok(None);
    };
    let stream = block_on(
        &thumb_ref
            .OpenReadAsync()
            .map_err(|e| WinError::api("SMTC 封面流", e))?,
    )
    .map_err(|e| WinError::api("SMTC 封面流", e))?;

    let reader =
        DataReader::CreateDataReader(&stream).map_err(|e| WinError::api("SMTC 封面流", e))?;
    let mut out = Vec::new();
    loop {
        let loaded = block_on_load(
            &reader
                .LoadAsync(64 * 1024)
                .map_err(|e| WinError::api("SMTC 封面读取", e))?,
        )
        .map_err(|e| WinError::api("SMTC 封面读取", e))?;
        if loaded == 0 {
            break;
        }
        let mut chunk = vec![0u8; loaded as usize];
        reader
            .ReadBytes(&mut chunk)
            .map_err(|e| WinError::api("SMTC 封面读取", e))?;
        out.extend_from_slice(&chunk);
        if out.len() > 16 * 1024 * 1024 {
            return Err(WinError::api("SMTC 封面读取", "封面超过 16MB，放弃"));
        }
    }
    if out.is_empty() {
        return Ok(None);
    }
    Ok(Some(out))
}

fn press_media_key(vk: VIRTUAL_KEY) {
    let key = |flags| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                wScan: 0,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    };
    let inputs = [
        key(KEYEVENTF_EXTENDEDKEY),
        key(KEYEVENTF_EXTENDEDKEY | KEYEVENTF_KEYUP),
    ];
    let sent = unsafe { SendInput(&inputs, std::mem::size_of::<INPUT>() as i32) };
    if sent as usize != inputs.len() {
        eprintln!("[smtc] 全局媒体键发送不完整（{sent}/{}）", inputs.len());
    }
}

/// APPCOMMAND 在 lParam 高 16 位
fn send_app_command_hwnd(hwnd: HWND, cmd: i32) -> bool {
    let mut result = 0usize;
    let delivered = unsafe {
        SendMessageTimeoutW(
            hwnd,
            WM_APPCOMMAND,
            WPARAM(hwnd.0 as usize),
            LPARAM(((cmd as i64) << 16) as isize),
            SMTO_ABORTIFHUNG,
            2000,
            Some(&mut result),
        )
    };
    delivered.0 != 0
}

struct AppCommandSearch {
    target_exe: String,
    cmd: i32,
    delivered: bool,
}

unsafe extern "system" fn enum_app_window_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
    unsafe {
        let ctx = &mut *(lparam.0 as *mut AppCommandSearch);
        if ctx.delivered || GetWindowTextLengthW(hwnd) <= 0 {
            return BOOL::from(!ctx.delivered);
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid != 0 && process_exe_matches(pid, &ctx.target_exe) {
            ctx.delivered = send_app_command_hwnd(hwnd, ctx.cmd);
        }
        BOOL::from(!ctx.delivered)
    }
}

/// target 不带 .exe
fn process_exe_matches(pid: u32, target: &str) -> bool {
    let matches = (|| -> Option<bool> {
        let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }.ok()?;
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let path = unsafe {
            QueryFullProcessImageNameW(
                handle,
                PROCESS_NAME_WIN32,
                windows::core::PWSTR(buf.as_mut_ptr()),
                &mut len,
            )
        }
        .ok();
        unsafe {
            let _ = CloseHandle(handle);
        }
        path?;
        let full = String::from_utf16_lossy(&buf[..len as usize]);
        let name = full.rsplit(['\\', '/']).next()?.to_lowercase();
        Some(name == format!("{target}.exe"))
    })();
    matches.unwrap_or(false)
}

fn send_app_command(app_id: &str, cmd: i32) -> bool {
    if !app_id.to_ascii_lowercase().ends_with(".exe") {
        return false;
    }
    let mut ctx = AppCommandSearch {
        target_exe: app_id[..app_id.len() - 4].to_lowercase(),
        cmd,
        delivered: false,
    };
    unsafe {
        let _ = EnumWindows(
            Some(enum_app_window_proc),
            LPARAM(&mut ctx as *mut AppCommandSearch as isize),
        );
    }
    ctx.delivered
}

struct Watcher {
    manager: SessionManager,
    created: Instant,
    mgr_tokens: Option<(i64, i64)>,
    session_hooks: Vec<(Session, [i64; 3])>,
    tx: Sender<()>,
}

impl Watcher {
    fn new(tx: Sender<()>) -> Result<Self> {
        com_init_mta();
        let manager =
            block_on(&SessionManager::RequestAsync().map_err(|e| WinError::api("SMTC 管理器", e))?)
                .map_err(|e| WinError::api("SMTC 管理器", e))?;
        let mut w = Self {
            manager,
            created: Instant::now(),
            mgr_tokens: None,
            session_hooks: Vec::new(),
            tx,
        };
        w.resubscribe()?;
        Ok(w)
    }

    /// 会话增删后须重挂
    fn resubscribe(&mut self) -> Result<()> {
        if let Some((t1, t2)) = self.mgr_tokens.take() {
            if self.manager.RemoveSessionsChanged(t1).is_err()
                || self.manager.RemoveCurrentSessionChanged(t2).is_err()
            {
                eprintln!("[smtc] 管理器旧事件摘除失败（句柄可能已失效）");
            }
        }
        let mut unhook_failed = false;
        for (s, tokens) in self.session_hooks.drain(..) {
            if s.RemoveMediaPropertiesChanged(tokens[0]).is_err()
                || s.RemovePlaybackInfoChanged(tokens[1]).is_err()
                || s.RemoveTimelinePropertiesChanged(tokens[2]).is_err()
            {
                unhook_failed = true;
            }
        }
        if unhook_failed {
            eprintln!("[smtc] 部分会话旧事件摘除失败（会话可能已销毁）");
        }

        let tx = self.tx.clone();
        let on_sessions = TypedEventHandler::new(
            move |_: Ref<SessionManager>, _: Ref<SessionsChangedEventArgs>| {
                let _ = tx.send(());
                Ok(())
            },
        );
        let tx = self.tx.clone();
        let on_current = TypedEventHandler::new(
            move |_: Ref<SessionManager>, _: Ref<CurrentSessionChangedEventArgs>| {
                let _ = tx.send(());
                Ok(())
            },
        );
        let t1 = self
            .manager
            .SessionsChanged(&on_sessions)
            .map_err(|e| WinError::api("SMTC 事件订阅", e))?;
        let t2 = self
            .manager
            .CurrentSessionChanged(&on_current)
            .map_err(|e| WinError::api("SMTC 事件订阅", e))?;
        self.mgr_tokens = Some((t1, t2));

        let sessions = self
            .manager
            .GetSessions()
            .map_err(|e| WinError::api("SMTC 会话列表", e))?;
        for i in 0..sessions
            .Size()
            .map_err(|e| WinError::api("SMTC 会话列表", e))?
        {
            let s = sessions
                .GetAt(i)
                .map_err(|e| WinError::api("SMTC 会话列表", e))?;
            let hook = || -> Result<[i64; 3]> {
                let tx = self.tx.clone();
                let on_media = TypedEventHandler::new(
                    move |_: Ref<Session>, _: Ref<MediaPropertiesChangedEventArgs>| {
                        let _ = tx.send(());
                        Ok(())
                    },
                );
                let tx = self.tx.clone();
                let on_playback = TypedEventHandler::new(
                    move |_: Ref<Session>, _: Ref<PlaybackInfoChangedEventArgs>| {
                        let _ = tx.send(());
                        Ok(())
                    },
                );
                let tx = self.tx.clone();
                let on_timeline = TypedEventHandler::new(
                    move |_: Ref<Session>, _: Ref<TimelinePropertiesChangedEventArgs>| {
                        let _ = tx.send(());
                        Ok(())
                    },
                );
                Ok([
                    s.MediaPropertiesChanged(&on_media)
                        .map_err(|e| WinError::api("SMTC 事件订阅", e))?,
                    s.PlaybackInfoChanged(&on_playback)
                        .map_err(|e| WinError::api("SMTC 事件订阅", e))?,
                    s.TimelinePropertiesChanged(&on_timeline)
                        .map_err(|e| WinError::api("SMTC 事件订阅", e))?,
                ])
            };
            match hook() {
                Ok(tokens) => self.session_hooks.push((s, tokens)),
                Err(e) => eprintln!("[smtc] 单个会话事件订阅失败（跳过该会话）: {e}"),
            }
        }
        Ok(())
    }
}

pub fn start_watch(on_change: impl Fn() + Send + 'static) {
    use std::sync::Once;
    static START: Once = Once::new();
    START.call_once(|| {
        if let Err(e) = std::thread::Builder::new()
            .name("smtc-watch".into())
            .spawn(move || watch_loop(on_change))
        {
            eprintln!("[smtc] 监听线程启动失败，SMTC 事件推送不可用: {e}");
        }
    });
}

fn watch_loop(on_change: impl Fn()) {
    let (tx, rx) = channel::<()>();
    // 服务未就绪时创建会失败 重试
    let mut told = false;
    let mut watcher = loop {
        match Watcher::new(tx.clone()) {
            Ok(w) => break w,
            Err(e) => {
                if !std::mem::replace(&mut told, true) {
                    eprintln!("[smtc] 会话管理器创建失败，每 2s 重试: {e}");
                }
                std::thread::sleep(Duration::from_secs(2));
            }
        }
    };
    let _ = tx.send(());
    loop {
        if rx.recv().is_err() {
            return;
        }
        loop {
            match rx.recv_timeout(Duration::from_millis(150)) {
                Ok(()) => {}
                Err(RecvTimeoutError::Timeout) => break,
                Err(RecvTimeoutError::Disconnected) => return,
            }
        }
        if watcher.created.elapsed() > Duration::from_secs(30) {
            match Watcher::new(tx.clone()) {
                Ok(w) => watcher = w,
                Err(e) => eprintln!("[smtc] 重建会话管理器失败: {e}"),
            }
        } else if let Err(e) = watcher.resubscribe() {
            eprintln!("[smtc] 重挂会话事件失败: {e}");
        }
        on_change();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: i64 = 134_000_000_000_000_000;

    fn played(seconds: i64) -> i64 {
        advance(10_000, 240_000, NOW - seconds * 10_000_000, NOW)
    }

    #[test]
    fn position_keeps_advancing_until_the_track_ends() {
        assert_eq!(played(5), 15_000);
        assert_eq!(played(90), 100_000);
        assert_eq!(played(600), 240_000);
    }

    #[test]
    fn position_stays_without_a_usable_timestamp() {
        assert_eq!(advance(10_000, 240_000, 0, NOW), 10_000);
        assert_eq!(played(-5), 10_000);
    }
}
