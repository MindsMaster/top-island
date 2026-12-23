use std::rc::Rc;

use gpui::prelude::*;
use gpui::{
    canvas, point, px, Font, FontWeight, Hsla, IndentAdjustment, LineFragment, SharedString,
    TextRun, TruncateFrom, Window,
};

use crate::look::ui_font;

pub const SIZE: f32 = 20.0;
const LINE: f32 = 28.0;
const WIDTH: f32 = 236.0;
const ROWS: usize = 2;
/// 字形缓存不会清 字号须分档
const STEP: f32 = 0.4;

#[derive(Debug, Clone)]
pub struct Verse(Rc<[SharedString]>);

fn run(len: usize) -> TextRun {
    TextRun {
        len,
        font: Font {
            weight: FontWeight::SEMIBOLD,
            ..ui_font()
        },
        color: Hsla::default(),
        background_color: None,
        underline: None,
        strikethrough: None,
    }
}

impl Verse {
    pub fn new(text: &str, window: &Window) -> Self {
        let text = SharedString::from(text.to_string());
        let run = run(text.len());
        let mut wrapper = window
            .text_system()
            .line_wrapper(run.font.clone(), px(SIZE));
        let (text, _) =
            wrapper.truncate_wrapped_line(text, px(WIDTH), ROWS, "…", &[run], TruncateFrom::End);
        let fragments = [LineFragment::text(&text)];
        let mut cuts = |width: f32| {
            let cuts = wrapper.wrap_line(&fragments, px(width), IndentAdjustment::NoIndent);
            cuts.map(|cut| cut.ix).take(ROWS).collect::<Vec<_>>()
        };
        let mut cut = cuts(WIDTH);
        if !cut.is_empty() {
            // 两行尽量一样长 免得只剩一个字
            let (mut low, mut high) = (WIDTH / 2.0, WIDTH);
            for _ in 0..7 {
                let width = (low + high) / 2.0;
                let next = cuts(width);
                if next.len() < ROWS {
                    (high, cut) = (width, next);
                } else {
                    low = width;
                }
            }
        }
        let (first, rest) = text.split_at(cut.first().copied().unwrap_or(text.len()));
        let rows = [first, rest].into_iter().map(str::trim);
        let rows = rows.take(cut.len() + 1);
        Self(rows.map(|row| row.to_string().into()).collect())
    }

    pub fn height(&self, size: f32) -> f32 {
        self.0.len() as f32 * LINE * size / SIZE
    }

    /// 每行中心离这句顶边多远
    pub fn rows(&self, size: f32) -> impl Iterator<Item = f32> {
        (0..self.0.len()).map(move |i| (i as f32 + 0.5) * LINE * size / SIZE)
    }

    /// shown 为各行的不透明度
    pub fn draw(&self, size: f32, color: Hsla, shown: Vec<f32>) -> impl IntoElement {
        let rows = self.0.clone();
        let scale = size / SIZE;
        canvas(
            |_, _, _| {},
            move |bounds, (), window, _| {
                let face = px((size / STEP).round() * STEP);
                for (i, (row, shown)) in rows.iter().zip(shown).enumerate() {
                    if shown <= 0.0 {
                        continue;
                    }
                    let color = color.opacity(shown);
                    let run = run(row.len());
                    let line =
                        window
                            .text_system()
                            .layout_line(row.clone(), px(SIZE), &[run], None);
                    let blank = px(LINE) - line.ascent - line.descent;
                    let base = px(i as f32 * LINE) + blank / 2.0 + line.ascent;
                    for run in &line.runs {
                        for glyph in &run.glyphs {
                            let at = point(glyph.position.x, base + glyph.position.y);
                            let at = bounds.origin + at.map(|v| v * scale);
                            let _ = if glyph.is_emoji {
                                window.paint_emoji(at, run.font_id, glyph.id, face)
                            } else {
                                window.paint_glyph(at, run.font_id, glyph.id, face, color)
                            };
                        }
                    }
                }
            },
        )
        .w(px(WIDTH * scale))
        .h(px(self.height(size)))
    }
}
