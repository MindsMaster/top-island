use std::sync::{Mutex, MutexGuard};
use std::time::Duration;

use island_state::message::Clip;
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::HGLOBAL;
use windows::Win32::System::DataExchange::{
    CloseClipboard, GetClipboardData, IsClipboardFormatAvailable, OpenClipboard,
    RegisterClipboardFormatW,
};
use windows::Win32::System::Memory::{GlobalLock, GlobalSize, GlobalUnlock};

use crate::error::{AppError, AppResult};
use crate::event::{self, Event};
use crate::settings;

const MAX_TEXT_BYTES: usize = 1024 * 1024;

/// 自己最近一次写入
static OWN: Mutex<u32> = Mutex::new(0);

fn lock_own() -> MutexGuard<'static, u32> {
    OWN.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn write(text: &str) -> AppResult<()> {
    // 变更通知可能先于返回
    let mut own = lock_own();
    island_windows::clipboard::write_text(text).map_err(AppError::from)?;
    *own = island_windows::clipboard::sequence();
    Ok(())
}

pub fn changed() {
    if settings::load().diagnostics.clipboard_poll {
        read();
    }
}

pub fn read() {
    if let Some(clip) = current() {
        event::emit(Event::Clipboard(clip));
    }
}

fn current() -> Option<Clip> {
    let own = lock_own();
    if *own == island_windows::clipboard::sequence() || is_secret() {
        return None;
    }
    match island_windows::clipboard::read_file_paths() {
        Ok(paths) if !paths.is_empty() => return Some(Clip::Files(paths)),
        Ok(_) => {}
        Err(e) => eprintln!("[clipboard] {e}"),
    }
    match island_windows::clipboard::read_text() {
        Ok(Some(text)) if !text.is_empty() => return text_clip(text),
        Ok(_) => {}
        Err(e) => eprintln!("[clipboard] {e}"),
    }
    island_windows::clipboard::has_image().then_some(Clip::Image)
}

fn text_clip(text: String) -> Option<Clip> {
    (text.len() <= MAX_TEXT_BYTES).then_some(Clip::Text(text))
}

/// 密码管理器写密码时附带的标记
fn is_secret() -> bool {
    let present = |name: PCWSTR| {
        let format = unsafe { RegisterClipboardFormatW(name) };
        unsafe { IsClipboardFormatAvailable(format) }
            .is_ok()
            .then_some(format)
    };
    present(w!("ExcludeClipboardContentFromMonitorProcessing")).is_some()
        || present(w!("Clipboard Viewer Ignore")).is_some()
        || present(w!("CanIncludeInClipboardHistory")).is_some_and(|f| read_dword(f) != Some(1))
}

fn read_dword(format: u32) -> Option<u32> {
    unsafe {
        if !(0..5).any(|_| {
            OpenClipboard(None).is_ok() || {
                std::thread::sleep(Duration::from_millis(10));
                false
            }
        }) {
            return None;
        }
        let value = GetClipboardData(format).ok().and_then(|handle| {
            let memory = HGLOBAL(handle.0);
            let ptr = GlobalLock(memory).cast::<u32>();
            let value = (!ptr.is_null() && GlobalSize(memory) >= 4).then(|| ptr.read_unaligned());
            let _ = GlobalUnlock(memory);
            value
        });
        let _ = CloseClipboard();
        value
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_over_the_limit_is_left_out() {
        let limit = "a".repeat(MAX_TEXT_BYTES);
        assert!(text_clip(limit.clone()).is_some());
        assert!(text_clip(limit + "a").is_none());
    }
}
