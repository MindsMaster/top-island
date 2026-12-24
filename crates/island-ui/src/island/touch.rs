use super::*;

impl Island {
    pub(super) fn second_clicks(&self) -> Canvas<()> {
        let store = self.store.clone();
        canvas(
            |_, _, _| {},
            move |_, (), window, _| {
                window.on_mouse_event(move |event: &MouseDownEvent, phase, _, cx| {
                    if !phase.capture() {
                        return;
                    }
                    if event.click_count == 1 {
                        store.update(cx, |store, _| store.fresh = false);
                    } else if store.read(cx).fresh {
                        cx.stop_propagation();
                    }
                });
            },
        )
    }

    pub(super) fn hold(&mut self, event: &MouseDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        self.pressed |= event.button == MouseButton::Left;
        self.report(cx);
    }

    pub(super) fn lift(&mut self, event: &MouseUpEvent, _: &mut Window, cx: &mut Context<Self>) {
        self.pressed &= event.button != MouseButton::Left;
        self.report(cx);
    }

    pub(super) fn press(&mut self, event: &MouseDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        self.drag = Some(Drag {
            start: event.position,
            by: Point::default(),
            moved: false,
        });
        self.report(cx);
    }

    pub(super) fn pointer(
        &mut self,
        event: &MouseMoveEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let held = self.pressed || self.drag.is_some();
        if held && event.pressed_button != Some(MouseButton::Left) {
            self.pressed = false;
            self.drop_drag(cx);
            self.report(cx);
        }
        if let Some(drag) = &mut self.drag {
            let by = event.position - drag.start;
            let (dx, dy) = (f32::from(by.x), f32::from(by.y));
            drag.moved |= dx.hypot(dy) > DRAG_SLOP;
            drag.by = if self.mode == Mode::Large {
                point(dx * SWIPE_FOLLOW, 0.0)
            } else {
                point(0.0, dy.clamp(-DRAG_UP, 0.0))
            };
            cx.notify();
        } else if let Some(hot) = &self.hot {
            let inside = hot.hover.contains(&event.position);
            self.set_hovered(inside, window, cx);
        }
    }

    pub(super) fn drop_drag(&mut self, cx: &mut Context<Self>) -> Option<Drag> {
        let drag = self.drag.take()?;
        let now = cx.background_executor().now();
        self.swipe.place(self.swipe.value() + drag.by.x, now);
        self.swipe.aim(0.0, SWAP, now);
        let drop = self.drop.target();
        self.drop.place(self.drop.value() + drag.by.y, now);
        self.drop.aim(drop, HOVER, now);
        self.report(cx);
        cx.notify();
        Some(drag)
    }

    pub(super) fn release(
        &mut self,
        event: &MouseUpEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(drag) = self.drop_drag(cx) else {
            return;
        };
        let by = event.position - drag.start;
        let (dx, dy) = (f32::from(by.x), f32::from(by.y));
        if !drag.moved && dx.hypot(dy) <= DRAG_SLOP {
            if self.mode != Mode::Large && event.click_count < 2 {
                self.click(window, cx);
            }
        } else if self.mode == Mode::Large {
            if dx.abs() >= SWIPE_TRIGGER && dx.abs() > dy.abs() {
                let to = self.page.index() as i32 - dx.signum() as i32;
                if let Some(page) = usize::try_from(to).ok().and_then(|i| Page::ALL.get(i)) {
                    self.open(*page, window, cx);
                }
            }
        } else if -dy >= DRAG_TRIGGER && -dy > dx.abs() {
            self.tucked |= !self.fullscreen;
            self.collapse(window, cx);
        }
        if !self.hovered && self.mode != Mode::Large && !self.away() {
            self.leave(window, cx);
        }
    }

    pub(super) fn click(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let store = self.store.read(cx);
        let ms = store.ms(cx);
        let owner = store.model.owner(ms);
        let page = match self.live().key {
            Key::Alert => {
                if matches!(self.alert, Some(Alert::OpenFailed(_))) {
                    let store = self.store.clone();
                    store.update(cx, |s, cx| s.act(cx, |model, _, _| model.dismiss()));
                }
                return;
            }
            Key::Capsule(Owner::Messages) => {
                let store = self.store.clone();
                store.update(cx, |s, cx| {
                    s.act(cx, |model, _, out| model.notices.open_popup(out));
                });
                return;
            }
            Key::Capsule(Owner::Agents) => match store.model.agents.capsule(false, ms) {
                Some(Capsule::Edit(cue)) if cue.kind == Kind::Alarm => Page::Alarm,
                Some(Capsule::Edit(_)) => Page::Tasks,
                _ => Page::Agents,
            },
            _ => owner.map_or(Page::Weather, Owner::page),
        };
        self.open(page, window, cx);
    }

    pub(super) fn key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if event.keystroke.key == "escape" {
            self.collapse(window, cx);
        }
    }
}
