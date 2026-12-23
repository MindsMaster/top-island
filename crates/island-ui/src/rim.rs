use std::f32::consts::TAU;

use gpui::prelude::*;
use gpui::{canvas, point, px, Canvas, Hsla, PathBuilder, Pixels, Point};

use crate::motion::{curve, Curve, Fade};

const WIDTH: f32 = 2.0;

/// 从中心按角度取边上的点 0 为正上方
fn edge(width: f32, height: f32, radius: f32, angle: f32) -> (f32, f32) {
    let (w, h) = (width / 2.0 - WIDTH / 2.0, height / 2.0 - WIDTH / 2.0);
    let r = (radius - WIDTH / 2.0).clamp(0.0, w.min(h));
    let (sin, cos) = angle.sin_cos();
    let (dx, dy) = (sin.abs(), cos.abs());
    let far = (w / dx.max(1e-6)).min(h / dy.max(1e-6));
    let (mut x, mut y) = (dx * far, dy * far);
    let (cx, cy) = (w - r, h - r);
    if x > cx && y > cy {
        let b = dx * cx + dy * cy;
        let t = b + (b * b - cx * cx - cy * cy + r * r).max(0.0).sqrt();
        (x, y) = (dx * t, dy * t);
    }
    (x * sin.signum(), -y * cos.signum())
}

fn draw(radius: f32, parts: impl Fn(f32, f32) -> Vec<(f32, f32, Hsla)> + 'static) -> Canvas<()> {
    canvas(
        |_, _, _| {},
        move |bounds, (), window, _| {
            let (width, height) = (bounds.size.width.into(), bounds.size.height.into());
            let middle = bounds.center();
            let at = |angle: f32| -> Point<Pixels> {
                let (x, y) = edge(width, height, radius, angle);
                middle + point(px(x), px(y))
            };
            for (from, to, color) in parts(width, height) {
                let steps = ((to - from) / TAU * 720.0).ceil().max(1.0) as usize;
                let mut path = PathBuilder::stroke(px(WIDTH));
                path.move_to(at(from));
                for i in 1..=steps {
                    path.line_to(at(from + (to - from) * i as f32 / steps as f32));
                }
                if let Ok(path) = path.build() {
                    window.paint_path(path, color);
                }
            }
        },
    )
    .absolute()
    .inset_0()
}

pub fn rim(left: f32, radius: f32, color: Hsla) -> Canvas<()> {
    draw(radius, move |_, _| {
        if left <= 0.0 {
            return Vec::new();
        }
        vec![(0.0, TAU * left.min(1.0), color)]
    })
}

const SPIN: Curve = (0.3, 0.0, 0.2, 1.0);
const PIECES: usize = 96;

#[derive(Debug, Clone, Copy)]
pub struct Sweep(Fade);

impl Sweep {
    pub fn new(now: std::time::Instant) -> Self {
        Self(Fade::new(now, 0, 1500))
    }

    pub fn over(&self, now: std::time::Instant) -> bool {
        self.0.linear(now) >= 1.0
    }

    pub fn draw(&self, now: std::time::Instant, radius: f32, color: Hsla) -> Canvas<()> {
        let t = curve(self.0.linear(now), SPIN);
        let turn = TAU * 1.25 * t;
        let shown = (t / 0.15).min((1.0 - t) / 0.3).clamp(0.0, 1.0);
        draw(radius, move |_, _| {
            let step = 1.0 / PIECES as f32;
            let pieces = (0..PIECES).filter_map(|i| {
                let at = (i as f32 + 0.5) * step;
                // 与 CSS 锥形渐变的三个停点一致
                let alpha = if at < 0.92 {
                    (at - 0.55) / 0.37
                } else {
                    (1.0 - at) / 0.08
                };
                let from = turn + TAU * i as f32 * step;
                (alpha > 0.0).then(|| (from, from + TAU * step, color.opacity(alpha * shown)))
            });
            pieces.collect()
        })
    }
}
