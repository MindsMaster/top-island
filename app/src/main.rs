#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(windows)]
#[macro_use(eprintln)]
extern crate island_windows;

#[cfg(windows)]
mod logfile;
#[cfg(windows)]
mod panel;
#[cfg(windows)]
mod shell;
#[cfg(windows)]
mod single;
#[cfg(windows)]
mod tray;

#[cfg(windows)]
fn main() {
    // build/installer.nsi 卸载前调用
    if std::env::args().any(|arg| arg == "--uninstall") {
        island_services::uninstall();
        return;
    }
    shell::run();
}

#[cfg(not(windows))]
fn main() {}
