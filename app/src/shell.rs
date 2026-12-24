use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use async_channel::{unbounded, Receiver};
use gpui::prelude::*;
use gpui::{
    point, px, size, AnyWindowHandle, App, AsyncApp, Bounds, Entity, MouseMoveEvent, Pixels,
    PlatformInput, Point, QuitMode, Window, WindowAppearance, WindowBackgroundAppearance,
    WindowBounds, WindowHandle, WindowKind, WindowOptions,
};
use island_core::IslandLayout;
use island_services::dispatch::{self, Leave};
use island_services::{clipboard, event, persist, settings, watchdog};
use island_state::{Command, Lang};
use island_ui::{
    fonts, set_reduced, set_wheel_lines, tab_keys, Assets, Clock, Hot, Island, Store, WINDOW,
};
use island_windows::overlay::{self, Display};
use island_windows::{fullscreen, input, InputHandlers, Rect};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use windows::Win32::Globalization::GetUserDefaultLocaleName;

use crate::logfile;
use crate::panel::Panel;
use crate::single::Single;
use crate::tray::{Pick, Tray};

/// 全屏隐藏后收起整窗 不再参与合成
const BURY_DELAY: Duration = Duration::from_millis(500);

/// 与待机的岛同大
const RESTING: (f32, f32) = (170.0, 50.0);

fn system_lang() -> Lang {
    let mut name = [0u16; 85];
    let len = unsafe { GetUserDefaultLocaleName(&mut name) }.max(1) as usize;
    if String::from_utf16_lossy(&name[..len - 1]).starts_with("zh") {
        Lang::Zh
    } else {
        Lang::En
    }
}

fn is_light(appearance: WindowAppearance) -> bool {
    matches!(
        appearance,
        WindowAppearance::Light | WindowAppearance::VibrantLight
    )
}

/// 所选的屏 缩放已乘上设置里的大小
pub fn display(layout: &IslandLayout) -> Option<Display> {
    let mut all = overlay::displays();
    let named = all.iter().position(|d| d.name == layout.display_id);
    let at = named.or_else(|| all.iter().position(|d| d.primary))?;
    let mut display = all.swap_remove(at);
    display.dpi = (display.dpi as f64 * layout.scale / 100.0).round() as u32;
    Some(display)
}

pub fn handle(window: &Window) -> Option<isize> {
    match HasWindowHandle::window_handle(window).map(|h| h.as_raw()) {
        Ok(RawWindowHandle::Win32(handle)) => Some(handle.hwnd.get()),
        _ => None,
    }
}

fn follow_system(cx: &mut App) {
    let still = !overlay::animated();
    set_reduced(still);
    cx.set_reduce_motion(still);
    set_wheel_lines(overlay::wheel_lines() as f32);
}

pub fn run() {
    let Some(single) = Single::claim() else {
        return;
    };
    logfile::init();
    let leaving = Rc::new(Cell::new(Leave::Quit));
    let left = leaving.clone();
    gpui_platform::application()
        .with_assets(Assets)
        .with_quit_mode(QuitMode::Explicit)
        .run({
            let (second_tx, second_rx) = unbounded();
            single.on_second(move || {
                let _ = second_tx.send_blocking(());
            });
            move |cx| {
                // 注销时 GPUI 直接退出进程
                cx.on_app_quit(|_| {
                    dispatch::flush();
                    async {}
                })
                .detach();
                tab_keys(cx);
                cx.spawn(async move |cx: &mut AsyncApp| {
                    if let Err(e) = open(second_rx, left, cx).await {
                        eprintln!("[app] 启动失败: {e:?}");
                        cx.update(|cx| cx.quit());
                    }
                })
                .detach();
            }
        });
    if leaving.get() == Leave::Restart {
        single.restart();
    }
}

async fn open(
    second: Receiver<()>,
    leaving: Rc<Cell<Leave>>,
    cx: &mut AsyncApp,
) -> gpui::Result<()> {
    let (event_tx, event_rx) = unbounded();
    event::listen(move |event| {
        let _ = event_tx.send_blocking(event);
    });
    let saved = settings::load();
    let started = saved.clone();
    let (leave_tx, leave_rx) = unbounded();
    let panel = Panel::default();
    let opener = panel.clone();
    let store = cx.update(|cx| -> gpui::Result<Entity<Store>> {
        cx.text_system().add_fonts(fonts())?;
        follow_system(cx);
        let light = is_light(cx.window_appearance());
        let lang = system_lang();
        let store = cx.new(|cx| Store::new(saved, persist::get, lang, light, Clock::System, cx));
        // 启动命令在本次更新结束时发出
        cx.subscribe(&store, move |store, command: &Command, cx| match command {
            Command::OpenSettings(section) => opener.open(&store, *section, cx),
            Command::Quit => {
                let _ = leave_tx.try_send(Leave::Quit);
            }
            command => {
                let leave = leave_tx.clone();
                dispatch::run(command.clone(), move |how| {
                    let _ = leave.send_blocking(how);
                });
            }
        })
        .detach();
        Ok(store)
    })?;

    let sleeper = store.clone();
    cx.update(|cx| {
        cx.on_system_wake(move |cx| sleeper.update(cx, Store::wake))
            .detach();
    });

    let (layout_tx, layout_rx) = unbounded::<()>();
    let (island, hwnd) = open_island(&store, layout_tx.clone(), cx).await?;

    let shape = |store: &Store| {
        let layout = &store.model.settings.island;
        (layout.display_id.clone(), layout.scale, store.lang())
    };
    let (pick_tx, pick_rx) = unbounded();
    let tray = Tray::build(store.read_with(cx, |s, _| s.lang()), pick_tx)
        .map_err(|e| eprintln!("[tray] 托盘图标失败: {e}"))
        .ok();
    let mut last = store.read_with(cx, |s, _| shape(s));
    let layout = layout_tx.clone();
    cx.update(|cx| {
        cx.observe(&store, move |store, cx| {
            let now = shape(store.read(cx));
            if let Some(tray) = tray.as_ref().filter(|_| now.2 != last.2) {
                tray.speak(now.2);
            }
            if now != last {
                last = now;
                let _ = layout.try_send(());
            }
        })
        .detach();
    });

    let (hover_tx, hover_rx) = unbounded();
    let (outside_tx, outside_rx) = unbounded();
    let (full_tx, full_rx) = unbounded();
    input::start_input(InputHandlers {
        interactive_rect: overlay::to_screen(
            hwnd,
            (WINDOW.width - RESTING.0) / 2.0,
            0.0,
            RESTING.0,
            RESTING.1,
        )
        .ok(),
        on_hover: Some(Box::new(move |change| {
            let _ = hover_tx.send_blocking(change);
        })),
        on_outside: Some(Box::new(move || {
            let _ = outside_tx.send_blocking(());
        })),
        on_clipboard: Some(Box::new(clipboard::changed)),
    });
    fullscreen::start_watch(hwnd, move |on| {
        let _ = full_tx.send_blocking(on);
    });

    let mut inside = false;
    listen(hover_rx, cx, move |change, cx| {
        overlay::set_click_through(hwnd, !change.interactive);
        let _ = island.update(cx, |i, window, cx| i.set_hovered(change.hover, window, cx));
        // 穿透时窗口收不到鼠标移动
        let at = match change.interactive {
            false => overlay::pointer(hwnd).map(|(x, _)| (x, -1.0)),
            true if !inside => overlay::pointer(hwnd),
            true => None,
        };
        inside = change.interactive;
        if let Some((x, y)) = at {
            let moved = PlatformInput::MouseMove(MouseMoveEvent {
                position: point(px(x), px(y)),
                ..Default::default()
            });
            let any: AnyWindowHandle = island.into();
            let _ = any.update(cx, |_, window, cx| window.dispatch_event(moved, cx));
        }
    });
    listen(outside_rx, cx, move |(), cx| {
        let _ = island.update(cx, Island::outside);
    });
    listen(full_rx, cx, move |on, cx| {
        let _ = island.update(cx, |i, window, cx| i.set_fullscreen(on, window, cx));
        if let Ok(island) = cx.update(|cx| island.entity(cx)) {
            cx.update(|cx| follow(hwnd, island, cx));
        }
    });
    listen(second, cx, move |(), cx| {
        let _ = island.update(cx, Island::reveal);
    });
    let (me, opener) = (store.clone(), panel.clone());
    listen(pick_rx, cx, move |pick, cx| match pick {
        Pick::Settings => cx.update(|cx| opener.open(&me, None, cx)),
        Pick::Quit => me.update(cx, |_, cx| cx.emit(Command::Quit)),
    });
    let me = store.clone();
    listen(event_rx, cx, move |event, cx| {
        me.update(cx, |store, cx| store.receive(event, cx));
    });
    listen(leave_rx, cx, move |how, cx| {
        leaving.set(how);
        cx.update(|cx| cx.quit());
    });

    let _ = layout_tx.try_send(());
    let again = layout_rx.clone();
    let mut on = started.island.display_id.clone();
    listen(layout_rx, cx, move |(), cx| {
        // 换屏时系统会连发几条
        while again.try_recv().is_ok() {}
        cx.update(follow_system);
        let layout = store.read_with(cx, |s, _| s.model.settings.island.clone());
        let moved = on != layout.display_id;
        on.clone_from(&layout.display_id);
        let Some(display) = display(&layout) else {
            return;
        };
        if let Err(e) = overlay::place(hwnd, &display, (WINDOW.width, WINDOW.height)) {
            eprintln!("[app] 摆放失败: {e}");
        }
        panel.follow(&layout, moved, cx);
        let hot = island.read_with(cx, |i, _| i.hot().cloned());
        if let Ok(Some(hot)) = hot {
            report(hwnd, &hot);
        }
    });

    let (ping_tx, ping_rx) = unbounded::<Box<dyn FnOnce() + Send>>();
    watchdog::start(move |ping| {
        let _ = ping_tx.send_blocking(ping);
    });
    listen(ping_rx, cx, |ping, _| ping());
    island_services::start(&started);
    Ok(())
}

fn listen<T: 'static>(
    events: Receiver<T>,
    cx: &AsyncApp,
    mut act: impl FnMut(T, &mut AsyncApp) + 'static,
) {
    cx.spawn(async move |cx: &mut AsyncApp| {
        while let Ok(event) = events.recv().await {
            act(event, cx);
        }
    })
    .detach();
}

async fn open_island(
    store: &Entity<Store>,
    layout: async_channel::Sender<()>,
    cx: &mut AsyncApp,
) -> gpui::Result<(WindowHandle<Island>, isize)> {
    let place = store.read_with(cx, |s, _| display(&s.model.settings.island));
    let origin = place.map_or(Point::default(), |d| {
        let scale = d.dpi as f32 / 96.0;
        let middle = (d.area.left + d.area.right) as f32 / 2.0 / scale;
        point(
            px(middle - WINDOW.width / 2.0),
            px(d.area.top as f32 / scale),
        )
    });
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::new(
            origin,
            size(px(WINDOW.width), px(WINDOW.height)),
        ))),
        titlebar: None,
        focus: false,
        kind: WindowKind::PopUp,
        is_movable: false,
        is_resizable: false,
        is_minimizable: false,
        window_background: WindowBackgroundAppearance::Transparent,
        // 岛从不在前台 默认会限到 30 帧
        inactive_frame_interval: None,
        ..Default::default()
    };
    let store = store.clone();
    let opening = cx.open_window(options, move |window, cx| {
        let looks = store.clone();
        window
            .observe_window_appearance(move |window, cx| {
                let light = is_light(window.appearance());
                looks.update(cx, |store, cx| store.set_light(light, cx));
            })
            .detach();
        cx.new(|cx| Island::new(store, window, cx))
    });
    let island = opening.await?;
    let hwnd = island
        .update(cx, |_, window, _| handle(window))?
        .ok_or_else(|| std::io::Error::other("没有窗口句柄"))?;
    let done = overlay::attach(hwnd, move || {
        let _ = layout.try_send(());
    });
    if let Err(e) = done {
        eprintln!("[app] 改窗口样式失败: {e}");
    }
    cx.update(|cx| -> gpui::Result<()> {
        let entity = island.entity(cx)?;
        cx.subscribe(&entity, move |island, hot: &Hot, cx| {
            report(hwnd, hot);
            if !hot.open {
                // 焦点变化会当场发来窗口消息
                cx.spawn(async move |_: &mut AsyncApp| overlay::give_back_focus(hwnd))
                    .detach();
            }
            follow(hwnd, island, cx);
        })
        .detach();
        Ok(())
    })?;
    Ok((island, hwnd))
}

fn report(hwnd: isize, hot: &Hot) {
    let screen = |r: &Bounds<Pixels>| {
        overlay::to_screen(
            hwnd,
            r.origin.x.into(),
            r.origin.y.into(),
            r.size.width.into(),
            r.size.height.into(),
        )
        .ok()
    };
    let parts = hot.interactive.as_ref();
    let parts: Option<Vec<Rect>> = parts.map(|all| all.iter().filter_map(screen).collect());
    input::set_hover_rect(parts, screen(&hot.hover));
    input::watch_outside(hot.open);
}

fn follow(hwnd: isize, island: Entity<Island>, cx: &mut App) {
    let buried = island.read(cx).buried(cx);
    cx.spawn(async move |cx: &mut AsyncApp| {
        if buried {
            cx.background_executor().timer(BURY_DELAY).await;
        }
        if island.read_with(cx, |i, cx| i.buried(cx)) == buried {
            overlay::set_shown(hwnd, !buried);
        }
    })
    .detach();
}
