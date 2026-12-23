use std::time::Instant;

use gpui::prelude::*;
use gpui::{div, px, Div, Hsla, Window};
use island_core::LyricLine;

use super::ease::Ease;
use super::verse::{Verse, SIZE};
use super::{tinted, LYRIC};
use crate::look::Palette;
use crate::morph::{shared, Pose};
use crate::motion::{Curve, EASE};
use crate::widgets::mix;

const HEIGHT: f32 = 128.0;
const SMALL: f32 = 0.72;
/// 行中心离边这么近即看不见
const EDGE: f32 = 24.0;
const FADE: f32 = 8.0;
const SCROLL: f32 = 500.0;
const GLIDE: Curve = (0.3, 0.0, 0.1, 1.0);

struct Line {
    text: String,
    verse: Verse,
    middle: f32,
}

struct Lit {
    index: usize,
    grow: Ease,
    glow: Ease,
}

pub struct Lyrics {
    lines: Vec<Line>,
    on: Option<usize>,
    middle: Ease,
    lit: Vec<Lit>,
}

impl Lit {
    fn new(index: usize, value: f32, now: Instant) -> Self {
        Self {
            index,
            grow: Ease::at(value, SCROLL, GLIDE, now),
            glow: Ease::at(value, 300.0, EASE, now),
        }
    }

    fn aim(&mut self, to: f32, now: Instant) {
        self.grow.aim(to, now);
        self.glow.aim(to, now);
    }

    fn done(&self, now: Instant) -> bool {
        self.grow.done(now) && self.glow.done(now)
    }
}

impl Lyrics {
    pub fn new(now: Instant) -> Self {
        Self {
            lines: Vec::new(),
            on: None,
            middle: Ease::at(0.0, SCROLL, GLIDE, now),
            lit: Vec::new(),
        }
    }

    pub fn sync(&mut self, texts: &[LyricLine], on: Option<usize>, now: Instant, window: &Window) {
        let same = self.lines.len() == texts.len()
            && self.lines.iter().zip(texts).all(|(a, b)| a.text == b.text);
        if !same {
            let mut top = 0.0;
            self.lines.clear();
            self.lines.extend(texts.iter().map(|line| {
                let verse = Verse::new(&line.text, window);
                let height = verse.height(SIZE);
                top += height;
                Line {
                    text: line.text.clone(),
                    verse,
                    middle: top - height / 2.0,
                }
            }));
            self.on = on;
            self.middle = Ease::at(self.center(), SCROLL, GLIDE, now);
            self.lit = on.map(|i| Lit::new(i, 1.0, now)).into_iter().collect();
        } else if self.on != on {
            self.on = on;
            self.middle.aim(self.center(), now);
            for lit in &mut self.lit {
                lit.aim(0.0, now);
            }
            if let Some(i) = on {
                let at = self.lit.iter().position(|lit| lit.index == i);
                let at = at.unwrap_or_else(|| {
                    self.lit.push(Lit::new(i, 0.0, now));
                    self.lit.len() - 1
                });
                self.lit[at].aim(1.0, now);
            }
        }
        self.lit
            .retain(|lit| Some(lit.index) == on || !lit.done(now));
    }

    fn center(&self) -> f32 {
        let line = self.lines.get(self.on.unwrap_or(0));
        line.map_or(0.0, |line| line.middle)
    }

    pub fn moving(&self, now: Instant) -> bool {
        !self.middle.done(now) || self.lit.iter().any(|lit| !lit.done(now))
    }

    pub fn draw(&self, tint: Hsla, c: Palette, now: Instant) -> Div {
        let middle = self.middle.value(now);
        let lines = self.lines.iter().enumerate().filter_map(|(i, line)| {
            let lit = self.lit.iter().find(|lit| lit.index == i);
            let (grow, glow) =
                lit.map_or((0.0, 0.0), |lit| (lit.grow.value(now), lit.glow.value(now)));
            let size = SIZE * (SMALL + (1.0 - SMALL) * grow);
            let height = line.verse.height(size);
            let top = HEIGHT / 2.0 + line.middle - middle - height / 2.0;
            if top + height < EDGE || top > HEIGHT - EDGE {
                return None;
            }
            let shown: Vec<_> = line
                .verse
                .rows(size)
                .map(|row| {
                    let y = top + row;
                    ((y.min(HEIGHT - y) - EDGE) / FADE).clamp(0.0, 1.0)
                })
                .collect();
            let (verse, color) = (line.verse.clone(), mix(c.ink_3, tint, glow));
            let place = div().absolute().left_0().top(px(top));
            Some(if self.on == Some(i) {
                place.child(shared(LYRIC, Pose::text(size), move |pose| {
                    let color = tinted(c.ink_1, color, pose.height, size);
                    div().debug_selector(|| "lyric".into()).child(verse.draw(
                        pose.height,
                        color,
                        shown.clone(),
                    ))
                }))
            } else {
                place.child(verse.draw(size, color, shown))
            })
        });
        div()
            .debug_selector(|| "lyrics".into())
            .relative()
            .flex_none()
            .h(px(HEIGHT))
            .children(lines)
    }
}
