use super::*;

const SECOND: Duration = Duration::from_secs(1);
const IDLE: Duration = Duration::from_millis(250);

impl Island {
    /// 岛只在动时出帧 停下留着旧数
    fn render_pace(&mut self, now: Instant, cx: &App) -> Option<Div> {
        let store = self.store.read(cx);
        if !store.model.settings.diagnostics.dev_overlay {
            self.frames.clear();
            return None;
        }
        let gap = |at: Instant| now.saturating_duration_since(at);
        if self.frames.back().is_some_and(|at| gap(*at) > IDLE) {
            self.frames.clear();
        }
        self.frames.push_back(now);
        while self.frames.front().is_some_and(|at| gap(*at) > SECOND) {
            self.frames.pop_front();
        }
        let steps = self.frames.iter().zip(self.frames.iter().skip(1));
        let worst = steps.map(|(a, b)| *b - *a).max().unwrap_or_default();
        let text = s::frame_pace(store.lang(), self.frames.len(), worst.as_millis());
        let c = Look::get(cx).palette();
        Some(
            div()
                .absolute()
                .top(px(8.0))
                .left(px(8.0))
                .px(px(8.0))
                .rounded(px(8.0))
                .bg(c.surface)
                .text_size(px(11.0))
                .text_color(c.ink_2)
                .child(text),
        )
    }

    fn advance(&mut self, now: Instant) -> bool {
        let mut springs = vec![
            &mut self.width,
            &mut self.height,
            &mut self.drop,
            &mut self.swipe,
            &mut self.edge,
            &mut self.edge_shown,
            &mut self.urgent,
            &mut self.row,
            &mut self.mark,
        ];
        springs.extend(&mut self.cast);
        springs.extend(self.layers.iter_mut().map(|l| &mut l.x));
        let mut active = false;
        for spring in springs {
            spring.advance(now);
            active |= !spring.settled();
        }
        self.layers
            .retain(|l| l.leaving.is_none_or(|fade| fade.linear(now) < 1.0));
        self.sweep.take_if(|(sweep, _)| sweep.over(now));
        let fading = |l: &Layer| l.leaving.is_some() || l.shown.linear(now) < 1.0;
        active || self.sweep.is_some() || self.layers.iter().any(fading)
    }

    fn render_layer(
        &self,
        layer: &Layer,
        look: Look,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        match (layer.key, &layer.view) {
            (Key::Page(_), Some(view)) => div()
                .w(px(PAGE.0))
                .h(px(PAGE.1))
                .p(px(pages::PAD))
                .text_size(px(13.0))
                .child(view.clone())
                .into_any_element(),
            (Key::Capsule(owner), Some(view)) => {
                self.companions(div().flex().child(view.clone()), Some(owner), cx)
            }
            (Key::Status, _) => self
                .render_status(layer.came, look, window, cx)
                .into_any_element(),
            (Key::Alert, _) => self
                .render_alert(layer.came, look, window, cx)
                .into_any_element(),
            _ => self.companions(self.render_clock(cx), None, cx),
        }
    }

    fn render_ring(&self, now: Instant, cx: &App) -> Option<Canvas<()>> {
        let timer = |l: &&Layer| l.key == Key::Capsule(Owner::Alarm);
        let layer = self.layers.iter().rfind(timer)?;
        let store = self.store.read(cx);
        let alarms = &store.model.alarms;
        alarms.countdown?;
        let left = 1.0 - alarms.progress(store.now(cx).mono);
        let vivid = store.skin(TIMER).vivid;
        Some(rim(left, CAP_CORNER, vivid.opacity(layer.fade(now))))
    }

    fn shadows(&self, look: Look, apart: f32) -> Vec<BoxShadow> {
        let sets = [
            look.shadow_small(),
            look.shadow_hover(),
            look.shadow(),
            look.glow(),
        ];
        let mut all = Vec::new();
        for (set, weight) in sets.into_iter().zip(&self.cast) {
            let weight = weight.value() / FULL * apart;
            all.extend(set.into_iter().map(|mut shadow| {
                shadow.color.a *= weight;
                shadow
            }));
        }
        all.retain(|shadow| shadow.color.a > 0.001);
        all
    }
}

pub(super) fn shape(block: Block, top: f32) -> Div {
    div()
        .absolute()
        .top(px(top))
        .left(px((WINDOW.width - block.width) / 2.0))
        .w(px(block.width))
        .h(px(block.height))
        .rounded_t(px(block.top))
        .rounded_b(px(block.bottom))
}

impl Render for Island {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let now = cx.background_executor().now();
        if self.advance(now) || self.stage.moving() {
            window.request_animation_frame();
        }
        let pace = self.render_pace(now, cx);
        let look = Look::get(cx);
        let c = look.palette();
        let by = self.drag.as_ref().map_or(Point::default(), |d| d.by);
        let peek = self.store.read(cx).model.settings.island.hidden_peek as f32;
        let (width, height) = (self.width.value(), self.height.value());
        let drop = self.drop.value() + by.y;
        let o = outline(width, height, drop);
        let live = self.live().id;

        let views: Vec<_> = self
            .layers
            .iter()
            .map(|layer| {
                let body = self.render_layer(layer, look, window, cx);
                let (id, on) = (layer.id, layer.id == live);
                let swipe = if on { self.swipe.value() + by.x } else { 0.0 };
                let (me, measured) = (cx.weak_entity(), self.measured.clone());
                let plate = Plate::new(&self.stage, id, body, move |natural, cx| {
                    if measured.get() == (id, natural) {
                        return;
                    }
                    measured.set((id, natural));
                    let me = me.clone();
                    cx.defer(move |cx| {
                        let _ = me.update(cx, |this, cx| {
                            if this.live().id == id {
                                this.fit(natural, cx);
                            }
                        });
                    });
                });
                let left = layer.leaving.map_or(1.0, |fade| 1.0 - fade.progress(now));
                let plate = plate.live(on).shown(layer.fade(now)).left(left);
                let plate = plate.x(layer.x.value() + swipe);
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .w_full()
                    .child(plate)
                    .h_full()
                    // 离场的不再接点击 仍算点岛
                    .when(!on, |el| {
                        el.child(
                            div()
                                .absolute()
                                .inset_0()
                                .occlude()
                                .on_mouse_move(cx.listener(Self::pointer))
                                .on_mouse_down(MouseButton::Left, cx.listener(Self::press)),
                        )
                    })
            })
            .collect();

        // GPUI 只按矩形裁剪 须避开圆角
        let inset = o.panel.top.max(o.panel.bottom) * 0.3;
        let top = TOP + drop;
        let sweep = self
            .sweep
            .as_ref()
            .map(|(sweep, color)| sweep.draw(now, CAP_CORNER, *color));
        // 贴着面板角 不随内容内缩裁剪
        let music = self
            .layers
            .iter()
            .filter(|l| l.key == Key::Page(Page::Music));
        let lit = music.map(|l| {
            let page = l.view.clone().and_then(|view| view.downcast().ok());
            let page = page.map(|page: Entity<pages::music::Panel>| page.read(cx).shown());
            l.fade(now) * page.unwrap_or(1.0)
        });
        let lit = lit.fold(0.0, f32::max);
        let cover = self.store.read(cx).cover.as_ref().filter(|_| lit > 0.0);
        let halo = cover.map(|cover| {
            let (wide, high) = HALO;
            img(cover.halo.clone())
                .absolute()
                .top_0()
                .left_0()
                .w(px((wide as f32).min(width)))
                .h(px((high as f32).min(height)))
                .object_fit(ObjectFit::Fill)
                .rounded_tl(px(o.panel.top))
                .rounded_bl(px(o.panel.bottom))
                .opacity(lit)
        });
        let pill = shape(o.panel, top)
            .id("pill")
            .debug_selector(|| "pill".into())
            .when(!o.fused, |el| el.bg(c.surface))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::press))
            .children(halo)
            .child(
                div()
                    .absolute()
                    .inset(px(inset))
                    .overflow_hidden()
                    .child(div().absolute().inset(px(-inset)).children(views)),
            )
            .children(sweep);

        // 投影单独垫底 否则压灰导航
        let whole = if o.fused { o.dock } else { None };
        let around = || match whole {
            Some(block) => shape(block, TOP),
            None => shape(o.panel, top),
        };
        let ring = self.render_ring(now, cx).map(|ring| around().child(ring));
        let cast = around().shadow(self.shadows(look, 1.0));
        let dock_cast = o.dock.filter(|_| !o.fused).map(|block| {
            let mut all = look.shadow_small();
            for shadow in &mut all {
                shadow.color.a *= o.apart;
            }
            shape(block, TOP).shadow(all)
        });
        let edge = self.edge.value();
        let color = mix(
            hex(0x808080).opacity(0.5),
            look.skin(island_state::tone::WAITING).vivid,
            self.urgent.value() / FULL,
        );
        div()
            .size_full()
            .relative()
            .track_focus(&self.root)
            .font(ui_font())
            .text_size(px(13.0))
            .text_color(c.ink_1)
            .line_height(gpui::relative(1.43))
            .on_key_down(cx.listener(Self::key))
            .on_mouse_move(cx.listener(Self::pointer))
            .capture_any_mouse_down(cx.listener(Self::hold))
            .capture_any_mouse_up(cx.listener(Self::lift))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::lift))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::release))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::release))
            // 换场时有遮挡 靠元素自身收不到
            .child(self.second_clicks())
            .when(self.edge_shown.value() > 0.0, |el| {
                el.child(
                    div()
                        .absolute()
                        .top_0()
                        .left(px((WINDOW.width - edge) / 2.0))
                        .w(px(edge))
                        .h(px(peek))
                        .rounded_b(px(2.0))
                        .bg(color)
                        .opacity(self.edge_shown.value() / FULL),
                )
            })
            .child(cast)
            .children(dock_cast)
            .children(o.dock.map(|block| self.render_dock(block, look, cx)))
            .child(pill)
            .children(ring)
            .children(pace)
    }
}
