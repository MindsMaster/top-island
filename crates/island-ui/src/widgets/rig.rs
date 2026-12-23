use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use gpui::prelude::*;
use gpui::{
    div, point, px, size, AnyWindowHandle, Bounds, Context, Div, Entity, Modifiers, MouseButton,
    MouseDownEvent, MouseUpEvent, Pixels, Point, Result, ScrollDelta, ScrollEvent, ScrollSource,
    TestAppContext, TouchPhase, VisualTestContext, Window,
};
use image::RgbaImage;

use super::tab_keys;
use crate::look::{ui_font, Look};

const FRAME: u64 = 16;

type Draw<V> = dyn Fn(&mut V, &mut Window, &mut Context<V>) -> Div;

struct Host<V> {
    model: Entity<V>,
    draw: Arc<Draw<V>>,
}

impl<V: 'static> Render for Host<V> {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = Look::get(cx).palette();
        let draw = self.draw.clone();
        let body = self.model.update(cx, |model, cx| draw(model, window, cx));
        div()
            .size_full()
            .font(ui_font())
            .text_size(px(13.0))
            .line_height(gpui::relative(1.43))
            .text_color(c.ink_1)
            .bg(c.surface)
            .child(body)
    }
}

pub struct Rig<V> {
    pub cx: VisualTestContext,
    pub model: Entity<V>,
    window: AnyWindowHandle,
}

impl<V> std::fmt::Debug for Rig<V> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Rig").finish_non_exhaustive()
    }
}

impl<V: 'static> Rig<V> {
    pub fn new(
        look: Look,
        scale: f32,
        (width, height): (f32, f32),
        model: impl FnOnce(&mut Window, &mut Context<V>) -> V,
        draw: impl Fn(&mut V, &mut Window, &mut Context<V>) -> Div + 'static,
    ) -> Result<Self> {
        let cx = TestAppContext::builder()
            .with_assets(Arc::new(crate::Assets))
            .with_text_system(gpui_platform::current_text_system())
            .with_renderer_factory(gpui_platform::current_headless_renderer)
            .build();
        cx.text_system().add_fonts(crate::fonts())?;
        cx.update(|cx| {
            cx.set_global(look);
            tab_keys(cx);
        });
        let mut made = None;
        let window = cx.open_headless_window(size(px(width), px(height)), |window, cx| {
            let model = cx.new(|cx| model(window, cx));
            made = Some(model.clone());
            cx.new(|cx| {
                cx.observe(&model, |_, _, cx| cx.notify()).detach();
                Host {
                    model,
                    draw: Arc::new(draw),
                }
            })
        })?;
        let window: AnyWindowHandle = window.into();
        let mut cx = VisualTestContext::from_window(window, &cx);
        cx.update(|window, _| window.activate_window());
        cx.simulate_scale_factor_change(scale);
        let mut rig = Self {
            cx,
            model: made.expect("window built"),
            window,
        };
        rig.run(64);
        Ok(rig)
    }

    pub fn run(&mut self, ms: u64) {
        for _ in 0..ms.div_ceil(FRAME) {
            self.cx
                .background_executor()
                .advance_clock(Duration::from_millis(FRAME));
            self.cx.run_until_parked_with_frame();
        }
    }

    pub fn settle(&mut self) {
        self.run(1200);
    }

    pub fn wants_frame(&mut self) -> bool {
        self.cx
            .background_executor()
            .advance_clock(Duration::from_millis(FRAME));
        self.cx.run_until_parked();
        self.cx.cx.run_frame()
    }

    pub fn change<R>(&mut self, then: impl FnOnce(&mut V, &mut Window, &mut Context<V>) -> R) -> R {
        let model = self.model.clone();
        self.cx.update(|window, cx| {
            model.update(cx, |model, cx| {
                cx.notify();
                then(model, window, cx)
            })
        })
    }

    pub fn bounds(&mut self, name: &'static str) -> Bounds<Pixels> {
        self.find(name).unwrap_or_else(|| panic!("没画出 {name}"))
    }

    pub fn find(&mut self, name: &'static str) -> Option<Bounds<Pixels>> {
        self.cx.debug_bounds(name)
    }

    pub fn center(&mut self, name: &'static str) -> Point<Pixels> {
        self.bounds(name).center()
    }

    pub fn point_to(&mut self, at: Point<Pixels>) {
        self.cx.simulate_mouse_move(at, None, Modifiers::default());
    }

    pub fn away(&mut self) {
        self.point_to(point(px(1.0), px(1.0)));
    }

    pub fn hold(&mut self, at: Point<Pixels>) {
        self.point_to(at);
        let none = Modifiers::default();
        self.cx.simulate_mouse_down(at, MouseButton::Left, none);
    }

    pub fn drag_to(&mut self, at: Point<Pixels>) {
        let none = Modifiers::default();
        self.cx.simulate_mouse_move(at, MouseButton::Left, none);
    }

    pub fn release(&mut self, at: Point<Pixels>) {
        let none = Modifiers::default();
        self.cx.simulate_mouse_up(at, MouseButton::Left, none);
    }

    pub fn click(&mut self, at: Point<Pixels>) {
        self.hold(at);
        self.release(at);
    }

    /// 第二下是双击 第三下是三击
    pub fn click_again(&mut self, at: Point<Pixels>, count: usize) {
        self.cx.simulate_event(MouseDownEvent {
            position: at,
            click_count: count,
            ..Default::default()
        });
        self.cx.simulate_event(MouseUpEvent {
            position: at,
            click_count: count,
            ..Default::default()
        });
    }

    /// 滚轮格数 向下为正
    pub fn wheel(&mut self, at: Point<Pixels>, lines: f32) {
        self.point_to(at);
        self.cx.simulate_event(ScrollEvent {
            position: at,
            delta: ScrollDelta::Lines(point(0.0, -lines)),
            modifiers: Modifiers::default(),
            touch_phase: TouchPhase::Moved,
            source: ScrollSource::Pointer,
        });
    }

    pub fn keys(&mut self, keys: &str) {
        self.cx.simulate_keystrokes(keys);
    }

    pub fn write(&mut self, text: &str) {
        self.cx.simulate_input(text);
    }

    pub fn shot(&mut self) -> Result<RgbaImage> {
        let image = self.cx.cx.capture_screenshot(self.window)?;
        let size = image.size();
        let (width, height) = (size.width.into(), size.height.into());
        let mut bytes = image.into_bytes();
        for pixel in bytes.as_chunks_mut::<4>().0 {
            pixel.swap(0, 2);
        }
        Ok(RgbaImage::from_raw(width, height, bytes).expect("截图尺寸不对"))
    }

    pub fn save(&mut self, path: impl AsRef<Path>) -> Result<()> {
        Ok(self.shot()?.save(path)?)
    }
}
