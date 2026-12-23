use gpui::prelude::*;
use gpui::{canvas, div, point, px, App, Canvas, ElementId, Hsla, PathBuilder, Window};

use crate::look::Skin;
use crate::motion::{reduced, Fade};
use crate::widgets::badge;

/// 16 网格 与 badge.rs 里对勾的路径一致
const TICK: [(f32, f32); 3] = [(4.75, 8.3), (6.95, 10.5), (11.25, 5.8)];
const STROKE: f32 = 1.75;

#[derive(IntoElement)]
pub struct Mark {
    id: ElementId,
    ask: bool,
    side: f32,
    skin: Skin,
}

impl Mark {
    pub fn new(id: impl Into<ElementId>, ask: bool, side: f32, skin: Skin) -> Self {
        Self {
            id: id.into(),
            ask,
            side,
            skin,
        }
    }
}

impl RenderOnce for Mark {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let now = cx.background_executor().now();
        let (ask, side, skin) = (self.ask, self.side, self.skin);
        let state = window.use_keyed_state((self.id, "draw"), cx, |_, _| {
            (ask, Fade::new(now, 100, 400))
        });
        let t = state.update(cx, |(was, fade), _| {
            if *was != ask {
                (*was, *fade) = (ask, Fade::new(now, 100, 400));
            }
            fade.progress(now)
        });
        if ask || t >= 1.0 || reduced() {
            return badge(ask, side, skin.vivid, skin.on_vivid);
        }
        window.request_animation_frame();
        div()
            .flex_none()
            .size(px(side))
            .rounded(px(side / 2.0))
            .bg(skin.vivid)
            .child(tick(t, skin.on_vivid).size(px(side)))
    }
}

fn tick(t: f32, color: Hsla) -> Canvas<()> {
    canvas(
        |_, _, _| {},
        move |bounds, (), window, _| {
            let k = f32::from(bounds.size.width) / 16.0;
            let long = |a: (f32, f32), b: (f32, f32)| (b.0 - a.0).hypot(b.1 - a.1);
            let mut left = t * (long(TICK[0], TICK[1]) + long(TICK[1], TICK[2]));
            let mut spots = vec![TICK[0]];
            for pair in TICK.windows(2) {
                let part = (left / long(pair[0], pair[1])).clamp(0.0, 1.0);
                left -= long(pair[0], pair[1]);
                if part > 0.0 {
                    let ((x, y), (to_x, to_y)) = (pair[0], pair[1]);
                    spots.push((x + (to_x - x) * part, y + (to_y - y) * part));
                }
            }
            if spots.len() < 2 {
                return;
            }
            let at = |(x, y): (f32, f32)| bounds.origin + point(px(x * k), px(y * k));
            let width = px(STROKE * k);
            let mut path = PathBuilder::stroke(width);
            path.move_to(at(spots[0]));
            for spot in &spots[1..] {
                path.line_to(at(*spot));
            }
            if let Ok(path) = path.build() {
                window.paint_path(path, color);
            }
            for spot in spots {
                let dot = gpui::Bounds::centered_at(at(spot), gpui::size(width, width));
                window.paint_quad(gpui::fill(dot, color).corner_radii(width / 2.0));
            }
        },
    )
}
