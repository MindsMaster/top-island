use std::borrow::Cow;

use gpui::prelude::*;
use gpui::{img, px, AssetSource, Img, Result, SharedString};

#[derive(Debug)]
pub struct Assets;

macro_rules! files {
    ($name:ident $dir:literal: $($file:literal)*) => {
        fn $name(name: &str) -> Option<&'static [u8]> {
            match name {
                $($file => Some(include_bytes!(concat!("../assets/", $dir, "/", $file, ".svg"))),)*
                _ => None,
            }
        }
    };
}

files!(icons "icons":
    "agent"
    "agent-on"
    "alarm"
    "alarm-on"
    "audio"
    "bell"
    "calendar"
    "calendar-on"
    "check"
    "clipboard"
    "clipboard-on"
    "close"
    "down"
    "file"
    "gear"
    "gear-on"
    "glad"
    "grip"
    "image"
    "info"
    "info-on"
    "json"
    "left"
    "link"
    "mail"
    "message"
    "message-on"
    "minus"
    "music"
    "music-on"
    "next-on"
    "open"
    "palette"
    "palette-on"
    "pause-on"
    "phone"
    "pin"
    "pinned-on"
    "play-on"
    "plus"
    "power"
    "prev-on"
    "refresh"
    "right"
    "search"
    "stop"
    "tasks"
    "tasks-on"
    "text"
    "tool"
    "tool-on"
    "trash"
    "video"
    "warn"
    "weather"
    "weather-on"
);

files!(weather "weather":
    "clear-day"
    "clear-night"
    "cloudy"
    "fog"
    "partly-day"
    "partly-night"
    "rain"
    "rain-heavy"
    "snow"
    "thunder"
);

impl AssetSource for Assets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        if let Some(name) = path.strip_prefix("small/") {
            let thick = |file| {
                let file = String::from_utf8_lossy(file);
                file.replace(r#"stroke-width="1.5""#, r#"stroke-width="1.75""#)
            };
            return Ok(icons(name).map(|file| Cow::Owned(thick(file).into_bytes())));
        }
        let file = match path.strip_prefix("weather/") {
            Some(name) => weather(name),
            None => icons(path),
        };
        Ok(file.map(Cow::Borrowed))
    }

    fn list(&self, _: &str) -> Result<Vec<SharedString>> {
        Ok(Vec::new())
    }
}

pub fn sky(name: &str, side: f32) -> Img {
    img(SharedString::from(format!("weather/{name}")))
        .size(px(side))
        .flex_none()
}

pub fn fonts() -> Vec<Cow<'static, [u8]>> {
    [
        include_bytes!("../assets/fonts/OpenRunde-Regular.otf").as_slice(),
        include_bytes!("../assets/fonts/OpenRunde-Medium.otf"),
        include_bytes!("../assets/fonts/OpenRunde-Semibold.otf"),
        include_bytes!("../assets/fonts/NotoSansSC-Regular.ttf"),
        include_bytes!("../assets/fonts/NotoSansSC-Medium.ttf"),
        include_bytes!("../assets/fonts/NotoSansSC-SemiBold.ttf"),
    ]
    .map(Cow::Borrowed)
    .into()
}
