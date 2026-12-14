pub mod error;
mod infra;
mod ipc;
mod services;

use tauri::webview::PageLoadEvent;
use tauri::Manager;

use island_core::AppSettings;

pub fn run() {
    let started = std::time::Instant::now();
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            if let Some(win) = app.get_webview_window("island") {
                let _ = win.set_focus();
            }
        }))
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .on_page_load(move |webview, payload| {
            if webview.label() != "island" {
                return;
            }
            match payload.event() {
                PageLoadEvent::Started => island_windows::input::resend_on_next_rect(),
                PageLoadEvent::Finished => {
                    eprintln!("[startup] 首屏 {}ms", started.elapsed().as_millis());
                }
            }
        })
        .setup(move |app| {
            eprintln!("[startup] 窗口就绪 {}ms", started.elapsed().as_millis());
            infra::persist::init()?;

            let settings = infra::persist::get("settings")
                .map(AppSettings::from_value)
                .unwrap_or_default();
            // 须先于热区初始化摆好窗位
            services::apply_settings(app.handle(), &settings)?;
            eprintln!("[startup] 设置已应用 {}ms", started.elapsed().as_millis());

            infra::watchdog::start(app.handle().clone());
            infra::input::start(app.handle())?;
            infra::tray::build(app.handle())?;
            services::update::start(app.handle());
            Ok(())
        })
        .register_asynchronous_uri_scheme_protocol(ipc::media::SCHEME, ipc::media::handle)
        .invoke_handler(crate::ipc_handlers!())
        .run(tauri::generate_context!())
        .expect("top island run");
}
