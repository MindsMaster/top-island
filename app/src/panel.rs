use std::cell::Cell;
use std::rc::Rc;

use gpui::prelude::*;
use gpui::{
    px, size, App, AsyncApp, Bounds, Entity, Point, WindowBackgroundAppearance, WindowBounds,
    WindowHandle, WindowKind, WindowOptions,
};
use island_core::IslandLayout;
use island_state::message::Section;
use island_ui::{Settings, Store, SETTINGS};
use island_windows::overlay;

use crate::shell::{display, handle};

/// 离屏幕顶边
const TOP: f32 = 64.0;

/// 设置窗 同时只开一扇
#[derive(Clone, Default)]
pub struct Panel(Rc<Cell<Option<WindowHandle<Settings>>>>);

impl Panel {
    /// 须在 GPUI 借用之外 否则缩放消息重入
    pub fn follow(&self, layout: &IslandLayout, moved: bool, cx: &mut AsyncApp) {
        let Some(hwnd) = self.0.get().and_then(|window| hwnd(window, cx)) else {
            return;
        };
        let done = if moved {
            place(hwnd, layout)
        } else {
            overlay::fit_panel(hwnd, frame(layout))
        };
        if let Err(e) = done {
            eprintln!("[settings] 摆放失败: {e}");
        }
    }

    pub fn open(&self, store: &Entity<Store>, section: Option<Section>, cx: &mut App) {
        let (this, store) = (self.clone(), store.clone());
        cx.spawn(async move |cx: &mut AsyncApp| {
            if let Some(window) = this.0.get() {
                let shown = window.update(cx, |settings, window, cx| {
                    let last = store.read(cx).model.setup.section;
                    settings.show(section.unwrap_or(last), cx);
                    window.activate_window();
                });
                if shown.is_ok() {
                    return;
                }
            }
            match open(&store, section, cx).await {
                Ok(window) => {
                    this.0.set(Some(window));
                    let layout = store.read_with(cx, |s, _| s.model.settings.island.clone());
                    this.follow(&layout, true, cx);
                    let _ = window.update(cx, |_, window, _| window.activate_window());
                }
                Err(e) => eprintln!("[settings] 开窗失败: {e:?}"),
            }
        })
        .detach();
    }
}

async fn open(
    store: &Entity<Store>,
    section: Option<Section>,
    cx: &mut AsyncApp,
) -> gpui::Result<WindowHandle<Settings>> {
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::new(
            Point::default(),
            size(px(SETTINGS.0), px(SETTINGS.1)),
        ))),
        titlebar: None,
        show: false,
        kind: WindowKind::PopUp,
        // 不可移动时标题栏拖不动
        is_movable: true,
        is_resizable: false,
        is_minimizable: false,
        window_background: WindowBackgroundAppearance::Transparent,
        ..Default::default()
    };
    let store = store.clone();
    cx.open_window(options, move |window, cx| {
        cx.new(|cx| Settings::new(store, section, window, cx))
    })
    .await
}

fn hwnd(window: WindowHandle<Settings>, cx: &mut AsyncApp) -> Option<isize> {
    window.update(cx, |_, window, _| handle(window)).ok()?
}

fn frame(layout: &IslandLayout) -> overlay::Panel {
    overlay::Panel {
        size: SETTINGS,
        scale: layout.scale,
    }
}

fn place(hwnd: isize, layout: &IslandLayout) -> windows::core::Result<()> {
    match display(layout) {
        Some(display) => overlay::place_panel(hwnd, &display, frame(layout), TOP),
        None => Ok(()),
    }
}
