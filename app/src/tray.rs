use async_channel::Sender;
use island_ui::{strings as s, Lang};
use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, TrayIcon, TrayIconBuilder, TrayIconEvent};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pick {
    Settings,
    Quit,
}

type Text = fn(Lang) -> &'static str;

/// 须一直持有 丢弃即移除图标
pub struct Tray {
    _icon: TrayIcon,
    items: [(MenuItem, Text); 2],
}

impl Tray {
    pub fn build(lang: Lang, picks: Sender<Pick>) -> Result<Self, Box<dyn std::error::Error>> {
        let image = image::load_from_memory(include_bytes!("tray.png"))?.into_rgba8();
        let (width, height) = image.dimensions();
        let icon = Icon::from_rgba(image.into_raw(), width, height)?;
        let texts: [Text; 2] = [s::open_settings, s::quit];
        let items = texts.map(|text| (MenuItem::new(text(lang), true, None), text));
        let [settings, quit] = &items;
        let line = PredefinedMenuItem::separator();
        let menu = Menu::with_items(&[&settings.0, &line, &quit.0])?;
        let quit = quit.0.id().clone();
        MenuEvent::set_event_handler(Some(move |event: MenuEvent| {
            let pick = if event.id == quit {
                Pick::Quit
            } else {
                Pick::Settings
            };
            let _ = picks.try_send(pick);
        }));
        // 不设则事件在无界队列里越积越多
        TrayIconEvent::set_event_handler(Some(|_| {}));
        let icon = TrayIconBuilder::new()
            .with_menu(Box::new(menu))
            .with_tooltip("Top Island")
            .with_icon(icon)
            .build()?;
        Ok(Self { _icon: icon, items })
    }

    pub fn speak(&self, lang: Lang) {
        for (item, text) in &self.items {
            item.set_text(text(lang));
        }
    }
}
