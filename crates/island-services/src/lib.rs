#[macro_use(eprintln)]
extern crate island_windows;

use island_core::AppSettings;

pub mod agents;
mod autolaunch;
pub mod clipboard;
mod clock;
pub mod dispatch;
pub mod error;
pub mod event;
pub mod media;
pub mod music;
mod net;
pub mod notify;
mod paths;
pub mod persist;
pub mod settings;
pub mod sound;
pub mod system;
pub mod update;
pub mod watchdog;
pub mod weather;
pub mod wechat;

pub use error::{AppError, AppResult};
pub use event::Event;

/// 须先 event::listen
pub fn start(settings: &AppSettings) {
    dispatch::apply(settings.clone());
    update::start();
}

/// build/installer.nsi 以 --uninstall 调用
pub fn uninstall() {
    notify::release_banners();
    music::revert();
}
