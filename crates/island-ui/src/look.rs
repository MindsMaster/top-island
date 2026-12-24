use gpui::{
    font, point, px, svg, App, BoxShadow, Font, FontFallbacks, Global, Hsla, SharedString, Styled,
    Svg,
};
use island_state::tone::{self, Tone};
pub use island_state::Lang;
use jiff::ZonedDateTime;

use crate::strings;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Look {
    pub lang: Lang,
    pub light: bool,
}

impl Global for Look {}

#[derive(Debug, Clone, Copy)]
pub struct Palette {
    pub surface: Hsla,
    pub surface_2: Hsla,
    pub surface_3: Hsla,
    pub ink_1: Hsla,
    pub ink_2: Hsla,
    pub ink_3: Hsla,
    pub line: Hsla,
    pub accent: Hsla,
    pub on_accent: Hsla,
    pub danger: Hsla,
    pub warn: Hsla,
    pub success: Hsla,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Skin {
    pub tint: Hsla,
    pub vivid: Hsla,
    pub on_vivid: Hsla,
}

pub fn hex(value: u32) -> Hsla {
    gpui::rgb(value).into()
}

fn cast(y: f32, blur: f32, alpha: f32) -> BoxShadow {
    BoxShadow {
        color: gpui::black().opacity(alpha),
        offset: point(px(0.0), px(y)),
        // GPUI 按标准差算 为 CSS 模糊的一半
        blur_radius: px(blur / 2.0),
        spread_radius: px(0.0),
        inset: false,
    }
}

impl Look {
    pub fn get(cx: &App) -> Self {
        *cx.global::<Self>()
    }

    pub fn palette(self) -> Palette {
        if self.light {
            Palette {
                surface: hex(0xffffff),
                surface_2: hex(0xf0f0f0),
                surface_3: hex(0xe2e2e2),
                ink_1: hex(0x161616),
                ink_2: hex(0x545454),
                ink_3: hex(0x6b6b6b),
                line: gpui::black().opacity(0.1),
                accent: hex(0x0063ad),
                on_accent: hex(0xffffff),
                danger: hex(0xc0312b),
                warn: hex(0x9b5700),
                success: hex(0x1b7540),
            }
        } else {
            Palette {
                surface: hex(0x000000),
                surface_2: hex(0x1c1c1c),
                surface_3: hex(0x2c2c2c),
                ink_1: hex(0xffffff),
                ink_2: hex(0xababab),
                ink_3: hex(0x868686),
                line: gpui::white().opacity(0.14),
                accent: hex(0x6cb6ff),
                on_accent: hex(0x00182c),
                danger: hex(0xff6d64),
                warn: hex(0xffb35c),
                success: hex(0x5fd38a),
            }
        }
    }

    pub fn skin(self, tone: Tone) -> Skin {
        let skin = tone::skin(tone, self.light);
        Skin {
            tint: hex(skin.tint),
            vivid: hex(skin.vivid),
            on_vivid: hex(skin.on_vivid),
        }
    }

    pub fn shadow_small(self) -> Vec<BoxShadow> {
        let mut all = vec![cast(0.0, 24.0, 0.12)];
        all.extend(self.light.then(|| cast(1.0, 4.0, 0.1)));
        all
    }

    pub fn shadow_hover(self) -> Vec<BoxShadow> {
        if self.light {
            vec![cast(0.0, 32.0, 0.18), cast(1.0, 4.0, 0.1)]
        } else {
            vec![cast(0.0, 32.0, 0.25)]
        }
    }

    pub fn shadow(self) -> Vec<BoxShadow> {
        if self.light {
            vec![cast(8.0, 32.0, 0.16), cast(1.0, 4.0, 0.08)]
        } else {
            vec![cast(8.0, 32.0, 0.28)]
        }
    }

    pub fn glow(self) -> Vec<BoxShadow> {
        let color = self.skin(tone::WAITING).vivid.opacity(0.55);
        vec![BoxShadow {
            color,
            ..cast(0.0, 20.0, 0.0)
        }]
    }
}

pub fn time_text(now: &ZonedDateTime) -> SharedString {
    format!("{}:{:02}", now.hour(), now.minute()).into()
}

pub fn date_text(now: &ZonedDateTime, lang: Lang) -> SharedString {
    let week = strings::weekdays(lang)[now.weekday().to_sunday_zero_offset() as usize];
    match lang {
        Lang::Zh => format!("{}月{}日 周{week}", now.month(), now.day()),
        Lang::En => format!("{week} {} {}", now.strftime("%b"), now.day()),
    }
    .into()
}

/// 只收常用字 其余靠系统字体
const CHINESE: &str = "Noto Sans SC";

pub fn ui_font() -> Font {
    Font {
        fallbacks: Some(FontFallbacks::from_fonts(vec![
            CHINESE.into(),
            "Microsoft YaHei UI".into(),
        ])),
        ..font("Open Runde")
    }
}

pub fn icon(name: impl Into<SharedString>, size: f32, color: Hsla) -> Svg {
    let name = name.into();
    let path = if size < 18.0 {
        format!("small/{name}").into()
    } else {
        name
    };
    svg()
        .path(path)
        .size(px(size))
        .flex_none()
        .text_color(color)
}
