use gpui::prelude::*;
use gpui::{div, px, App, SharedString, Window};

use super::text_width;

/// 字体没有等宽数字
#[derive(Debug, IntoElement)]
pub struct Digits {
    text: SharedString,
    tight: f32,
}

impl Digits {
    pub fn new(text: impl Into<SharedString>) -> Self {
        Self {
            text: text.into(),
            tight: 1.0,
        }
    }

    /// 48 与 40 号字用
    pub fn huge(mut self) -> Self {
        self.tight = 0.95;
        self
    }
}

impl RenderOnce for Digits {
    fn render(self, window: &mut Window, _: &mut App) -> impl IntoElement {
        let wide = text_width(&"0".into(), window) * self.tight;
        let cells = self.text.chars().enumerate().map(|(i, c)| {
            let cell = div().flex_none().child(SharedString::from(c.to_string()));
            // 首位占格会显得没对齐
            if i > 0 && c.is_ascii_digit() {
                cell.flex().justify_center().w(px(wide))
            } else {
                cell
            }
        });
        let cells: Vec<_> = cells.collect();
        div().flex().whitespace_nowrap().children(cells)
    }
}
