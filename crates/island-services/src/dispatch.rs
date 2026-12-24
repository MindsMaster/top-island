use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Sender};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use island_state::message::{Command, Event, WechatKey};

use crate::error::{AppError, AppResult};
use crate::event::emit;
use crate::music::GrantResult;
use crate::{
    agents, clipboard, music, notify, persist, settings, sound, system, update, weather, wechat,
};

type Job = Box<dyn FnOnce() + Send>;

/// 单线程时按序执行 各条互不等待
struct Lane {
    name: &'static str,
    threads: usize,
    queue: OnceLock<Sender<Job>>,
}

impl Lane {
    const fn new(name: &'static str, threads: usize) -> Self {
        Self {
            name,
            threads,
            queue: OnceLock::new(),
        }
    }

    fn post(&self, job: impl FnOnce() + Send + 'static) {
        let queue = self.queue.get_or_init(|| {
            let (tx, rx) = channel::<Job>();
            let rx = Arc::new(Mutex::new(rx));
            for _ in 0..self.threads {
                let rx = Arc::clone(&rx);
                std::thread::Builder::new()
                    .name(self.name.into())
                    .spawn(move || loop {
                        let next = rx.lock().unwrap_or_else(|e| e.into_inner()).recv();
                        let Ok(job) = next else {
                            return;
                        };
                        let _ = catch_unwind(AssertUnwindSafe(job));
                    })
                    .expect("spawn lane");
            }
            tx
        });
        let _ = queue.send(Box::new(job));
    }

    fn attempt(&self, command: Command, work: impl FnOnce() -> AppResult<()> + Send + 'static) {
        self.post(move || {
            if let Err(e) = work() {
                fail(command, &e);
            }
        });
    }
}

static DISK: Lane = Lane::new("disk", 1);
static CLIPBOARD: Lane = Lane::new("clipboard", 1);
static PLAYER: Lane = Lane::new("player", 1);
static OPEN: Lane = Lane::new("open", 1);
static AGENTS: Lane = Lane::new("agents", 1);
static LOCAL: Lane = Lane::new("local", 1);
static IMAGE: Lane = Lane::new("image", 3);
static WEATHER: Lane = Lane::new("weather", 1);
static CITY: Lane = Lane::new("city", 1);
static UPDATE: Lane = Lane::new("update", 1);
static PICK: Lane = Lane::new("pick", 1);
static GRANT: Lane = Lane::new("grant", 1);
static WECHAT: Lane = Lane::new("wechat-key", 1);

static PICKING: AtomicBool = AtomicBool::new(false);

const FLUSH_TIMEOUT: Duration = Duration::from_secs(3);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Leave {
    Quit,
    Restart,
}

fn fail(command: Command, e: &AppError) {
    eprintln!("[dispatch] {e}");
    emit(Event::Failed(command, e.to_string()));
}

fn note(what: &str, result: AppResult<()>) {
    if let Err(e) = result {
        eprintln!("[dispatch] {what}失败: {e}");
    }
}

/// 装更新或清空数据成功后才调 leave
pub fn run(command: Command, leave: impl FnOnce(Leave) + Send + 'static) {
    match command {
        Command::SaveSettings(next) => {
            DISK.post(move || note("保存设置", settings::save(&next)));
        }
        Command::Store(key, value) => DISK.post(move || note("存盘", persist::set(key, value))),
        Command::ClearStore => DISK.attempt(command, || {
            let released = notify::release_banners();
            if let Err(e) = persist::clear(wechat::forget_key) {
                let settings = settings::load();
                notify::suppress_again(&released);
                notify::sync(&settings);
                wechat::sync(&settings);
                return Err(e);
            }
            leave(Leave::Restart);
            Ok(())
        }),
        Command::Music(action) => PLAYER.post(move || music::control(action)),
        Command::Volume(level) => PLAYER.post(move || music::set_volume(level)),
        Command::Seek(position) => PLAYER.post(move || music::seek(position)),
        Command::Lyrics(id) => LOCAL.post(move || {
            let lyrics = music::lyrics(&id);
            emit(Event::Lyrics(id, lyrics));
        }),
        Command::Artwork(key) => IMAGE.post(move || {
            let image = music::artwork(&key);
            emit(Event::Image(key, image));
        }),
        Command::NotifyImage(key) => IMAGE.post(move || {
            let image = notify::notify_image(&key);
            emit(Event::Image(key, image));
        }),
        Command::Integrations => {
            LOCAL.post(|| emit(Event::Integrations(music::integrations())));
        }
        Command::GrantIntegration(ref id) => {
            let id = id.clone();
            GRANT.attempt(command, move || {
                let result = music::grant_integration(&id);
                emit(Event::Integrations(music::integrations()));
                match result {
                    GrantResult::Granted => Ok(()),
                    GrantResult::Cancelled => Err("cancelled".into()),
                    GrantResult::Failed => Err("error.io: 授权失败".into()),
                }
            });
        }
        Command::Activate {
            ref aumid,
            ref launch,
            ref kind,
        } => {
            let (aumid, launch, kind) = (aumid.clone(), launch.clone(), kind.clone());
            OPEN.attempt(command, move || system::activate(&aumid, &launch, &kind));
        }
        Command::OpenUrl(ref url) => {
            let url = url.clone();
            OPEN.attempt(command, move || system::open_external(&url));
        }
        Command::RevealData => OPEN.attempt(command, system::reveal_data_dir),
        Command::InstallUpdate => OPEN.attempt(command, || {
            update::install()?;
            leave(Leave::Quit);
            Ok(())
        }),
        Command::Copy(ref text) => {
            let text = text.clone();
            CLIPBOARD.attempt(command, move || clipboard::write(&text));
        }
        Command::Uncopy(ref text) => {
            let text = text.clone();
            CLIPBOARD.attempt(command, move || clipboard::forget(&text));
        }
        Command::CopyAgentPrompt => CLIPBOARD.attempt(command, agents::copy_prompt),
        Command::ReadClipboard => CLIPBOARD.post(clipboard::read),
        Command::Weather(city, lang) => WEATHER.post(move || {
            emit(Event::Weather(weather::report(city.as_deref(), lang)));
        }),
        Command::SearchCity(ref query, lang) => {
            let query = query.clone();
            CITY.attempt(command, move || {
                let found = weather::search_city(&query, lang);
                let (cities, result) = match found {
                    Ok(cities) => (cities, Ok(())),
                    Err(e) => (Vec::new(), Err(e)),
                };
                emit(Event::Cities(query, cities));
                result
            });
        }
        Command::Displays => LOCAL.post(|| emit(Event::Displays(system::displays()))),
        Command::Sounds => LOCAL.post(|| emit(Event::Sounds(sound::list_default_sounds()))),
        Command::PickSound => {
            // 对话框开着时连点不排队
            if !PICKING.swap(true, Ordering::Relaxed) {
                PICK.attempt(command, || {
                    let picked = sound::pick_sound();
                    PICKING.store(false, Ordering::Relaxed);
                    emit(Event::SoundPicked(picked?));
                    Ok(())
                });
            }
        }
        Command::Ring(path) => sound::ring(path),
        Command::Preview(path) => sound::preview(path),
        Command::SettleAgent(id) => AGENTS.post(move || {
            if let Some(server) = agents::server() {
                server.settle(id);
            }
        }),
        Command::RemoveAgentTool(id) => AGENTS.post(move || {
            if let Some(server) = agents::server() {
                server.remove_tool(&id);
            }
        }),
        Command::AnswerPlanner { id, text, error } => AGENTS.post(move || {
            if let Some(server) = agents::server() {
                server.planner_reply(id, &text, error);
            }
        }),
        Command::AcquireWechatKey => WECHAT.post(|| {
            emit(Event::WechatKey(WechatKey::Working));
            let key = match wechat::acquire_key() {
                Ok(()) => WechatKey::Ready,
                Err(e) => WechatKey::Failed(e.to_string()),
            };
            emit(Event::WechatKey(key));
        }),
        Command::CheckUpdate => UPDATE.post(|| update::check(true)),
        // 归 app
        Command::OpenSettings(_) | Command::Quit => {}
    }
}

/// 退出前调用 等排队的存盘写完
pub fn flush() {
    let (tx, rx) = channel();
    DISK.post(move || {
        note("存盘", persist::retry());
        let _ = tx.send(());
    });
    let _ = rx.recv_timeout(FLUSH_TIMEOUT);
}

pub(crate) fn apply(settings: island_core::AppSettings) {
    DISK.post(move || {
        note("应用设置", settings::apply(&settings));
        emit(Event::WechatKey(if wechat::has_key() {
            WechatKey::Ready
        } else {
            WechatKey::Missing
        }));
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs::{create_dir, create_dir_all, read, remove_dir, remove_dir_all, OpenOptions};
    use std::os::windows::fs::OpenOptionsExt;
    use std::path::Path;
    use std::process::Command as Process;

    use island_windows::banner::{get_banner, set_banner};
    use windows::Win32::System::Registry::{RegOverridePredefKey, HKEY, HKEY_CURRENT_USER};
    use winreg::RegKey;

    const FILE_SHARE_READ: u32 = 1;
    const APPS: [&str; 2] = ["top-island-keep-a", "top-island-keep-b"];

    /// 数据目录须在进程启动前换掉
    #[test]
    fn failed_clear_keeps_the_key_and_the_services() {
        const CHILD: &str = "TOP_ISLAND_TEST_DATA";
        if let Ok(data) = std::env::var(CHILD) {
            assert_eq!(std::env::var("APPDATA").unwrap(), data);
            let _hive = redirect_registry(Path::new(&data));
            return check_failed_clear();
        }
        let data = std::env::temp_dir().join(format!("top-island-keep-{}", std::process::id()));
        create_dir_all(&data).unwrap();
        let status = Process::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "dispatch::tests::failed_clear_keeps_the_key_and_the_services",
            ])
            .envs([CHILD, "APPDATA", "TMP", "TEMP"].map(|name| (name, &data)))
            .status()
            .unwrap();
        remove_dir_all(&data).unwrap();
        assert!(status.success());
    }

    /// 横幅开关写进临时文件 不碰真实注册表
    fn redirect_registry(data: &Path) -> RegKey {
        let hive = RegKey::load_app_key(data.join("hkcu.dat"), false).unwrap();
        let marker = format!("top-island-{}", std::process::id());
        hive.create_subkey(&marker).unwrap();
        unsafe { RegOverridePredefKey(HKEY_CURRENT_USER, Some(HKEY(hive.raw_handle() as _))) }
            .ok()
            .unwrap();
        RegKey::predef(winreg::enums::HKEY_CURRENT_USER)
            .open_subkey(&marker)
            .unwrap();
        hive
    }

    fn check_failed_clear() {
        let (tx, left) = channel();
        let clear = || {
            let tx = tx.clone();
            run(Command::ClearStore, move |how| tx.send(how).unwrap());
            flush();
        };
        let mut settings = island_core::AppSettings::default();
        settings.notifications.enabled = true;
        settings.notifications.suppress_banner = true;
        settings.notifications.wechat = true;
        let saved = serde_json::to_value(&settings).unwrap();
        persist::set("settings", saved.clone()).unwrap();
        let priors = serde_json::json!({ APPS[0]: -1, APPS[1]: 1 });
        persist::set("notifySuppressedApps", priors.clone()).unwrap();
        for app in APPS {
            set_banner(app, Some(0)).unwrap();
        }
        let key = wechat::tests::plant_key();
        notify::tests::pretend_watching();
        notify::sync(&settings);
        wechat::sync(&settings);
        let kept = |step: &str| {
            assert!(left.try_recv().is_err(), "{step}");
            assert!(key.exists(), "{step}");
            assert!(wechat::tests::running(), "{step}");
            assert!(notify::tests::suppressing(), "{step}");
            assert_eq!(APPS.map(|a| get_banner(a).unwrap()), [Some(0); 2], "{step}");
            assert_eq!(
                persist::get("notifySuppressedApps").as_ref(),
                Some(&priors),
                "{step}"
            );
        };
        kept("start");

        let store = key.with_file_name("store.json");
        let blocked = key.with_file_name("store.json.tmp");
        create_dir(&blocked).unwrap();
        clear();
        kept("store");
        remove_dir(&blocked).unwrap();

        let locked = OpenOptions::new()
            .read(true)
            .share_mode(FILE_SHARE_READ)
            .open(&key)
            .unwrap();
        clear();
        kept("key");
        drop(locked);
        persist::set("later", 1.into()).unwrap();
        let on_disk: serde_json::Value = serde_json::from_slice(&read(&store).unwrap()).unwrap();
        assert_eq!(
            on_disk,
            serde_json::json!({ "settings": saved, "notifySuppressedApps": priors, "later": 1 })
        );

        clear();
        assert_eq!(left.try_recv(), Ok(Leave::Restart));
        assert!(!key.exists() && !wechat::tests::running() && !notify::tests::suppressing());
        assert_eq!(APPS.map(|a| get_banner(a).unwrap()), [None, Some(1)]);
        assert_eq!(read(&store).unwrap(), b"{}");
    }
}
