use std::fmt;
use std::time::Instant;

use gpui::prelude::*;
use gpui::{
    div, point, px, relative, size, AnyElement, App, Bounds, Element, ElementId, GlobalElementId,
    InspectorElementId, LayoutId, Pixels, Style, Window,
};

use super::{run, FULL};
use crate::look::Look;
use crate::motion::{Feel, Spring, HOVER, SWAP};

const LEAVE: Feel = Feel {
    duration: 0.16,
    bounce: 0.0,
};
const RISE: f32 = 10.0;
/// 负值让淡入晚于原处的淡出
const UNSEEN: f32 = -0.5 * FULL;
/// 够清楚了就接点击
const SHOWN: f32 = 0.9;
const GAP: f32 = 8.0;

type Build<T> = Box<dyn Fn(&T, &mut Window, &mut App) -> AnyElement>;

/// 换一批内容时须换 id
#[derive(IntoElement)]
pub struct List<T: Clone + 'static> {
    id: ElementId,
    items: Vec<(ElementId, f32, T)>,
    columns: usize,
    front: Option<ElementId>,
    show: Option<ElementId>,
    build: Build<T>,
}

impl<T: Clone + 'static> fmt::Debug for List<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("List").finish_non_exhaustive()
    }
}

struct Row<T> {
    key: ElementId,
    item: T,
    order: usize,
    column: usize,
    height: f32,
    y: Spring,
    shown: Spring,
    /// 还没排过位 y 为进场的偏移
    fresh: bool,
    gone: bool,
    /// 越过别的条目 途中盖在上面
    lifted: bool,
}

struct State<T> {
    rows: Vec<Row<T>>,
    height: Spring,
}

impl<T: Clone + 'static> List<T> {
    pub fn new<K: Into<ElementId>, E: IntoElement>(
        id: impl Into<ElementId>,
        items: impl IntoIterator<Item = T>,
        key: impl Fn(&T) -> K,
        build: impl Fn(&T, &mut Window, &mut App) -> E + 'static,
    ) -> Self {
        Self {
            id: id.into(),
            items: items
                .into_iter()
                .map(|item| (key(&item).into(), 36.0, item))
                .collect(),
            columns: 1,
            front: None,
            show: None,
            build: Box::new(move |item, window, cx| build(item, window, cx).into_any_element()),
        }
    }

    /// 条目高 不给即 36
    pub fn height(mut self, height: impl Fn(&T) -> f32) -> Self {
        for (_, tall, item) in &mut self.items {
            *tall = height(item);
        }
        self
    }

    /// 正拖着的条目盖在最上
    pub fn front(mut self, key: Option<impl Into<ElementId>>) -> Self {
        self.front = key.map(Into::into);
        self
    }

    /// 让外层滚到这条落定后的位置
    pub fn show(mut self, key: Option<impl Into<ElementId>>) -> Self {
        self.show = key.map(Into::into);
        self
    }

    pub fn columns(mut self, columns: usize) -> Self {
        self.columns = columns;
        self
    }
}

impl<T: Clone> State<T> {
    fn arrange(
        &mut self,
        items: &[(ElementId, f32, T)],
        columns: usize,
        first: bool,
        now: Instant,
    ) {
        for row in &mut self.rows {
            row.gone = !items.iter().any(|(key, ..)| *key == row.key);
        }
        for (order, (key, _, item)) in items.iter().enumerate() {
            let column = order % columns;
            let mut from = -RISE;
            let shown = if columns > 1 { UNSEEN } else { 0.0 };
            if let Some(at) = self.rows.iter().position(|row| row.key == *key) {
                let row = &mut self.rows[at];
                if row.column == column {
                    row.item = item.clone();
                    continue;
                }
                // 横穿会叠成一团 改为淡出再淡入
                let by = if order > row.order { RISE } else { -RISE };
                from = -by;
                let mut old = self.rows.remove(at);
                old.key = (key.clone(), format!("from-{}", old.column)).into();
                old.gone = true;
                old.y.aim(old.y.target() + by, LEAVE, now);
                self.rows.retain(|row| row.key != old.key);
                self.rows.push(old);
            }
            self.rows.push(Row {
                key: key.clone(),
                item: item.clone(),
                order,
                column,
                height: 0.0,
                y: Spring::at(from, now),
                shown: Spring::at(shown, now),
                fresh: true,
                gone: false,
                lifted: false,
            });
        }
        self.lift(items, columns);
        let mut below = vec![0.0; columns];
        for (order, (key, height, _)) in items.iter().enumerate() {
            let Some(row) = self.rows.iter_mut().find(|row| row.key == *key) else {
                continue;
            };
            let y = below[row.column];
            below[row.column] += height;
            row.order = order;
            row.height = *height;
            if std::mem::take(&mut row.fresh) {
                row.y.place(y + row.y.value(), now);
            }
            if first {
                row.y.place(y, now);
                row.shown.place(FULL, now);
            }
            row.y.aim(y, SWAP, now);
        }
        for row in &mut self.rows {
            if row.gone {
                row.shown.aim(0.0, LEAVE, now);
            } else {
                row.shown.aim(FULL, HOVER, now);
            }
        }
        let height = below.into_iter().fold(0.0, f32::max);
        if first {
            self.height.place(height, now);
        }
        self.height.aim(height, SWAP, now);
    }

    fn lift(&mut self, items: &[(ElementId, f32, T)], columns: usize) {
        let mut first = vec![usize::MAX; columns];
        for (key, ..) in items.iter().rev() {
            let old = |row: &&mut Row<T>| row.key == *key && !row.fresh;
            if let Some(row) = self.rows.iter_mut().find(old) {
                let first = &mut first[row.column];
                row.lifted |= row.order > *first;
                *first = row.order.min(*first);
            }
        }
    }
}

impl<T: Clone + 'static> RenderOnce for List<T> {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let now = cx.background_executor().now();
        let mut first = false;
        let state = window.use_keyed_state((self.id.clone(), "rows"), cx, |_, _| {
            first = true;
            State {
                rows: Vec::new(),
                height: Spring::at(0.0, now),
            }
        });
        let (rows, show, height) = state.update(cx, |state, cx| {
            state.arrange(&self.items, self.columns, first, now);
            let mut springs = vec![&mut state.height];
            for row in &mut state.rows {
                springs.extend([&mut row.y, &mut row.shown]);
            }
            run(&mut springs, window, cx);
            state
                .rows
                .retain(|row| !row.gone || row.shown.value() > 0.0);
            // Tab 顺序随画的先后
            state.rows.sort_by_key(|row| row.order);
            for row in &mut state.rows {
                row.lifted &= !row.y.settled();
            }
            let rows = state.rows.iter().map(|row| Place {
                key: row.key.clone(),
                item: row.item.clone(),
                column: row.column,
                top: row.y.value(),
                height: row.height,
                shown: (row.shown.value() / FULL).max(0.0),
                moving: !row.y.settled(),
                layer: match row {
                    row if row.gone => 0,
                    row if !row.shown.settled() => 1,
                    row if self.front.as_ref() == Some(&row.key) => 4,
                    row if !row.lifted => 2,
                    _ => 3,
                },
            });
            let mut rows: Vec<_> = rows.collect();
            rows.sort_by_key(|row| row.layer);
            let show = state
                .rows
                .iter()
                .find(|row| self.show.as_ref() == Some(&row.key));
            let show = show.map(|row| (row.y.target(), row.height));
            (rows, show, state.height.value())
        });
        Rows {
            id: self.id,
            rows,
            columns: self.columns,
            show,
            height,
            build: self.build,
        }
    }
}

struct Place<T> {
    key: ElementId,
    item: T,
    column: usize,
    top: f32,
    height: f32,
    shown: f32,
    moving: bool,
    layer: u8,
}

/// 只建看得见的条目
struct Rows<T> {
    id: ElementId,
    rows: Vec<Place<T>>,
    columns: usize,
    show: Option<(f32, f32)>,
    height: f32,
    build: Build<T>,
}

impl<T: 'static> Element for Rows<T> {
    type RequestLayoutState = ();
    type PrepaintState = Vec<AnyElement>;

    fn id(&self) -> Option<ElementId> {
        Some(self.id.clone())
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        let style = Style {
            size: size(relative(1.0).into(), px(self.height).into()),
            flex_shrink: 0.0,
            ..Style::default()
        };
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        (): &mut (),
        window: &mut Window,
        cx: &mut App,
    ) -> Vec<AnyElement> {
        let seen = window.content_mask().bounds;
        let surface = Look::get(cx).palette().surface;
        let count = self.columns as f32;
        let width = (bounds.size.width - px(GAP * (count - 1.0))) / count;
        let mut made = Vec::new();
        for row in &self.rows {
            let at = bounds.origin + point((width + px(GAP)) * row.column as f32, px(row.top));
            let tall = px(row.height);
            // 上下多建一条 Tab 才走得到
            let near = at.y + tall * 2.0 > seen.top() && at.y - tall < seen.bottom();
            if !near && row.layer != 1 {
                continue;
            }
            let mut el = div()
                .id(row.key.clone())
                .size_full()
                .opacity(row.shown)
                .when(row.moving, |el| el.rounded(px(12.0)).bg(surface))
                .child((self.build)(&row.item, window, cx))
                // 进场离场途中不接点击
                .when(row.layer == 0 || row.shown < SHOWN, |el| {
                    el.child(div().absolute().inset_0().occlude())
                })
                .into_any_element();
            el.prepaint_as_root(at, size(width, tall).map(Into::into), window, cx);
            made.push(el);
        }
        if let Some((top, tall)) = self.show {
            let at = bounds.origin + point(px(0.0), px(top));
            window.request_autoscroll(Bounds::new(at, size(bounds.size.width, px(tall))));
        }
        made
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        (): &mut (),
        rows: &mut Vec<AnyElement>,
        window: &mut Window,
        cx: &mut App,
    ) {
        for row in rows {
            row.paint(window, cx);
        }
    }
}
