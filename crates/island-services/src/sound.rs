use std::path::Path;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::OnceLock;

use island_state::message::Sound;
use windows::core::{implement, BSTR};
use windows::Win32::Media::MediaFoundation::{
    CLSID_MFMediaEngineClassFactory, IMFMediaEngine, IMFMediaEngineClassFactory,
    IMFMediaEngineNotify, IMFMediaEngineNotify_Impl, MFCreateAttributes, MFStartup,
    MFSTARTUP_NOSOCKET, MF_MEDIA_ENGINE_AUDIOONLY, MF_MEDIA_ENGINE_CALLBACK, MF_MEDIA_ENGINE_EVENT,
    MF_MEDIA_ENGINE_EVENT_ENDED, MF_MEDIA_ENGINE_EVENT_ERROR, MF_VERSION,
};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CLSCTX_ALL, COINIT_MULTITHREADED,
};

use crate::error::{AppError, AppResult};

const MAX_SOUND_BYTES: u64 = 20 * 1024 * 1024;

const AUDIO_EXTENSIONS: [&str; 5] = ["wav", "mp3", "ogg", "m4a", "flac"];

/// %windir%\Media 下系统音
pub fn list_default_sounds() -> Vec<Sound> {
    let windir = std::env::var("WINDIR").unwrap_or_else(|_| r"C:\Windows".into());
    let media_dir = Path::new(&windir).join("Media");
    let entries = match std::fs::read_dir(&media_dir) {
        Ok(entries) => entries,
        Err(e) => {
            eprintln!("[alarm] 读取 {} 失败: {e}", media_dir.display());
            return Vec::new();
        }
    };
    let mut names: Vec<String> = entries
        .filter_map(|entry| match entry {
            Ok(e) => Some(e.file_name().to_string_lossy().into_owned()),
            Err(e) => {
                eprintln!("[alarm] 枚举 {} 条目失败: {e}", media_dir.display());
                None
            }
        })
        .filter(|name| is_alarm_wav(name))
        .collect();
    names.sort();
    names
        .into_iter()
        .map(|name| Sound {
            path: media_dir.join(&name).to_string_lossy().into_owned(),
            name: alarm_display_name(&name),
        })
        .collect()
}

pub fn pick_sound() -> AppResult<Option<Sound>> {
    let Some(path) = island_windows::dialog::pick_open_file("", "Audio", &AUDIO_EXTENSIONS)? else {
        return Ok(None);
    };
    let name = Path::new(&path)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or_default()
        .to_string();
    Ok(Some(Sound { path, name }))
}

enum Order {
    Ring(String),
    Preview(String),
    Stop,
    Over(u64),
}

static PLAYER: OnceLock<Sender<Order>> = OnceLock::new();

/// 循环到传 None 为止
pub fn ring(path: Option<String>) {
    order(path.map_or(Order::Stop, Order::Ring));
}

pub fn preview(path: String) {
    order(Order::Preview(path));
}

fn order(order: Order) {
    let player = PLAYER.get_or_init(|| {
        let (tx, rx) = channel();
        let over = tx.clone();
        std::thread::Builder::new()
            .name("sound".into())
            .spawn(move || play_orders(&rx, &over))
            .expect("spawn sound");
        tx
    });
    let _ = player.send(order);
}

fn play_orders(rx: &Receiver<Order>, over: &Sender<Order>) {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        if let Err(e) = MFStartup(MF_VERSION, MFSTARTUP_NOSOCKET) {
            eprintln!("[sound] 启动 Media Foundation 失败: {e}");
        }
    }
    let mut playing: Option<Playing> = None;
    let mut id = 0;
    while let Ok(order) = rx.recv() {
        let (path, looped) = match order {
            Order::Ring(path) => (path, true),
            Order::Preview(_) if playing.as_ref().is_some_and(|p| p.looped) => continue,
            Order::Preview(path) => (path, false),
            Order::Over(of) if of != id => continue,
            // 循环的只会因出错结束
            Order::Over(_) => {
                let failed = playing.take().filter(|p| p.looped);
                match failed.and_then(|p| stand_in(list_default_sounds(), &p.path)) {
                    Some(path) => (path, true),
                    None => continue,
                }
            }
            Order::Stop => {
                playing = None;
                continue;
            }
        };
        playing = None;
        let mut next = Some(path);
        while let Some(path) = next.take() {
            id += 1;
            let watch = Watch {
                id,
                over: over.clone(),
            };
            match Playing::start(&path, looped, watch) {
                Ok(started) => playing = Some(started),
                Err(e) => {
                    eprintln!("[sound] 播放 {path} 失败: {e}");
                    if looped {
                        next = stand_in(list_default_sounds(), &path);
                    }
                }
            }
        }
    }
}

fn stand_in(sounds: Vec<Sound>, failed: &str) -> Option<String> {
    let first = sounds.into_iter().next()?.path;
    (first != failed).then_some(first)
}

struct Playing {
    engine: IMFMediaEngine,
    path: String,
    looped: bool,
}

impl Playing {
    fn start(path: &str, looped: bool, watch: Watch) -> AppResult<Self> {
        if !is_supported_audio(path) {
            return Err(AppError::new("error.denied: 不支持的音频格式"));
        }
        let meta = std::fs::metadata(path).map_err(|e| AppError::io_at("读取铃声", &e))?;
        if meta.len() > MAX_SOUND_BYTES {
            return Err(AppError::new("error.denied: 铃声超过 20MB"));
        }
        let engine =
            engine(watch).map_err(|e| AppError::new(format!("error.io: 创建播放器: {e}")))?;
        let playing = Self {
            engine,
            path: path.into(),
            looped,
        };
        unsafe {
            playing
                .engine
                .SetLoop(looped)
                .and_then(|()| playing.engine.SetSource(&BSTR::from(path)))
                .and_then(|()| playing.engine.Play())
        }
        .map_err(|e| AppError::new(format!("error.io: {e}")))?;
        Ok(playing)
    }
}

impl Drop for Playing {
    fn drop(&mut self) {
        let _ = unsafe { self.engine.Shutdown() };
    }
}

fn engine(watch: Watch) -> windows::core::Result<IMFMediaEngine> {
    let watch: IMFMediaEngineNotify = watch.into();
    let mut attributes = None;
    unsafe {
        MFCreateAttributes(&mut attributes, 1)?;
        if let Some(attributes) = &attributes {
            attributes.SetUnknown(&MF_MEDIA_ENGINE_CALLBACK, &watch)?;
        }
        let factory: IMFMediaEngineClassFactory =
            CoCreateInstance(&CLSID_MFMediaEngineClassFactory, None, CLSCTX_ALL)?;
        factory.CreateInstance(MF_MEDIA_ENGINE_AUDIOONLY.0 as u32, attributes.as_ref())
    }
}

#[implement(IMFMediaEngineNotify)]
struct Watch {
    id: u64,
    over: Sender<Order>,
}

impl IMFMediaEngineNotify_Impl for Watch_Impl {
    fn EventNotify(&self, event: u32, code: usize, detail: u32) -> windows::core::Result<()> {
        let event = MF_MEDIA_ENGINE_EVENT(event as i32);
        if event == MF_MEDIA_ENGINE_EVENT_ERROR {
            eprintln!("[sound] 播放中断 {code} {detail:#x}");
        }
        if event == MF_MEDIA_ENGINE_EVENT_ERROR || event == MF_MEDIA_ENGINE_EVENT_ENDED {
            let _ = self.over.send(Order::Over(self.id));
        }
        Ok(())
    }
}

fn alarm_display_name(file_name: &str) -> String {
    let stem = if file_name.to_ascii_lowercase().ends_with(".wav") {
        &file_name[..file_name.len() - 4]
    } else {
        file_name
    };
    let rest = stem
        .strip_prefix("Alarm0")
        .or_else(|| stem.strip_prefix("Alarm"))
        .unwrap_or(stem);
    format!("Alarm {rest}")
}

fn is_alarm_wav(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    let Some(stem) = lower.strip_suffix(".wav") else {
        return false;
    };
    let Some(digits) = stem.strip_prefix("alarm") else {
        return false;
    };
    !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit())
}

fn is_supported_audio(path: &str) -> bool {
    Path::new(path)
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|ext| AUDIO_EXTENSIONS.iter().any(|a| a.eq_ignore_ascii_case(ext)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn broken_ringtone_gives_way_to_the_first_default_once() {
        let sounds = || {
            ["Alarm01.wav", "Alarm02.wav"].map(|path| Sound {
                path: path.into(),
                name: String::new(),
            })
        };
        let next = |failed| stand_in(sounds().into(), failed);
        assert_eq!(next("gone.mp3").as_deref(), Some("Alarm01.wav"));
        assert_eq!(next("Alarm01.wav"), None);
    }

    #[test]
    fn alarm_display_name_strips_leading_zero_from_numbered_alarms() {
        assert_eq!(alarm_display_name("Alarm01.wav"), "Alarm 1");
    }

    #[test]
    fn alarm_display_name_keeps_two_digit_numbers_intact() {
        assert_eq!(alarm_display_name("Alarm10.wav"), "Alarm 10");
    }

    #[test]
    fn is_alarm_wav_accepts_only_numbered_alarm_wav_files() {
        assert!(is_alarm_wav("Alarm01.wav"));
        assert!(is_alarm_wav("ALARM3.WAV"));
        assert!(!is_alarm_wav("Alarm.wav"));
        assert!(!is_alarm_wav("AlarmA.wav"));
        assert!(!is_alarm_wav("Alarm01.mp3"));
        assert!(!is_alarm_wav("notify.wav"));
    }

    #[test]
    fn is_supported_audio_matches_extensions_case_insensitively() {
        assert!(is_supported_audio(r"C:\a\b.wav"));
        assert!(is_supported_audio("x.MP3"));
        assert!(is_supported_audio("x.flac"));
        assert!(!is_supported_audio("x.exe"));
        assert!(!is_supported_audio("noext"));
    }
}
