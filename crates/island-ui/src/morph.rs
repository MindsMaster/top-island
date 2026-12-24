use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::time::Instant;

use gpui::prelude::*;
use gpui::{
    div, point, px, size, AnyElement, App, AvailableSpace, Bounds, Element, ElementId,
    GlobalElementId, InspectorElementId, IntoElement, LayoutId, Pixels, Point, Size, Style, Window,
};

use crate::motion::{reduced, Feel, Spring, CLOSE, FINE, SWAP};

const RISE: f32 = 3.0;
/// 字形缓存不会清 字号须分档
const STEP: f32 = 0.4;

pub fn face(size: f32) -> f32 {
    (size / STEP).round() * STEP
}

/// 有文字的 height 填字号 width 随意
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pose {
    pub width: f32,
    pub height: f32,
    pub round: f32,
}

impl Pose {
    pub fn text(size: f32) -> Self {
        Self {
            width: size,
            height: size,
            round: 0.0,
        }
    }

    pub fn square(side: f32, round: f32) -> Self {
        Self {
            width: side,
            height: side,
            round,
        }
    }

    fn parts(self) -> [f32; 3] {
        [self.width, self.height, self.round].map(|v| v * FINE)
    }
}

/// 左边 竖直中心 宽 高 圆角
type Seen = [f32; 5];

/// 前项为测量时的层级 画时须相同
type Floats = Rc<RefCell<Vec<(Vec<ElementId>, Option<&'static str>, AnyElement)>>>;

fn place(window: &mut Window) -> Vec<ElementId> {
    window.with_global_id("place".into(), |id, _| id[..id.len() - 1].to_vec())
}

fn paint_in(ids: &[ElementId], float: &mut AnyElement, window: &mut Window, cx: &mut App) {
    match ids {
        [] => float.paint(window, cx),
        [id, rest @ ..] => window.with_id(id.clone(), |window| {
            paint_in(rest, float, window, cx);
        }),
    }
}

struct Track {
    seen: Seen,
    from: Option<(Seen, [f32; 5])>,
    /// 离终点的差
    gap: [Spring; 5],
    /// 起飞时的宽差
    wide: f32,
    owner: u64,
    frame: u64,
    kept: bool,
}

#[derive(Default)]
pub struct Morphs {
    tracks: HashMap<&'static str, Track>,
    feel: Option<Feel>,
    frame: u64,
}

#[derive(Clone)]
struct Scope {
    morphs: Rc<RefCell<Morphs>>,
    anchor: Point<Pixels>,
    layer: u64,
    live: bool,
    rise: f32,
    rising: bool,
    left: f32,
    floats: Floats,
}

thread_local! {
    static SCOPE: RefCell<Option<Scope>> = const { RefCell::new(None) };
}

#[derive(Clone, Default)]
pub struct Stagehand(Rc<RefCell<Morphs>>);

impl Stagehand {
    /// 换内容前调用
    pub fn shoot(&self, feel: Feel) {
        let mut morphs = self.0.borrow_mut();
        morphs.feel = Some(feel);
        let frame = morphs.frame;
        morphs.tracks.retain(|_, track| track.frame == frame);
        for track in morphs.tracks.values_mut() {
            track.from = Some((track.seen, track.gap.map(|s| s.speed())));
        }
    }

    pub fn moving(&self) -> bool {
        let morphs = self.0.borrow();
        // 没人接的停在半路 不再前进
        let live = morphs.tracks.values().filter(|t| t.frame == morphs.frame);
        let gaps = live.flat_map(|t| &t.gap);
        gaps.into_iter().any(|s| !s.settled())
    }
}

pub fn shared<E: IntoElement>(
    name: &'static str,
    pose: Pose,
    build: impl Fn(Pose) -> E + 'static,
) -> Shared {
    Shared {
        name,
        pose,
        stretch: false,
        build: Box::new(move |pose| build(pose).into_any_element()),
    }
}

pub struct Shared {
    name: &'static str,
    pose: Pose,
    stretch: bool,
    build: Box<dyn Fn(Pose) -> AnyElement>,
}

impl std::fmt::Debug for Shared {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("Shared").field(&self.name).finish()
    }
}

pub enum Painted {
    Here,
    /// 由外层在淡变之外画
    Floating,
    Gone(Rc<RefCell<Morphs>>, u64),
}

impl std::fmt::Debug for Painted {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Here => "Here",
            Self::Floating => "Floating",
            Self::Gone(..) => "Gone",
        })
    }
}

impl Shared {
    /// 横向先错开再变宽 免得压字
    pub fn stretch(mut self) -> Self {
        self.stretch = true;
        self
    }

    fn stopped(&self, scope: &Scope, bounds: Bounds<Pixels>) -> Option<(Point<Pixels>, Pose)> {
        let morphs = scope.morphs.borrow();
        let track = morphs.tracks.get(self.name)?;
        let flying = track.gap.iter().any(|s| !s.settled());
        if track.owner != scope.layer || !flying {
            return None;
        }
        let at = track.seen;
        let left = f32::from(bounds.left() - scope.anchor.x);
        let middle = f32::from(bounds.center().y - scope.anchor.y);
        let pose = Pose {
            width: at[2] / FINE,
            height: at[3] / FINE,
            round: (at[4] / FINE).max(0.0),
        };
        Some((point(px(at[0] - left), px(at[1] - middle)), pose))
    }

    fn track(
        &self,
        scope: &Scope,
        bounds: Bounds<Pixels>,
        now: Instant,
    ) -> Option<(Point<Pixels>, Pose)> {
        let left = f32::from(bounds.left() - scope.anchor.x);
        let middle = f32::from(bounds.center().y - scope.anchor.y);
        let [w, h, r] = self.pose.parts();
        let end = [left, middle, w, h, r];
        let mut morphs = scope.morphs.borrow_mut();
        let (feel, frame) = (morphs.feel.unwrap_or(CLOSE), morphs.frame);
        let track = morphs.tracks.entry(self.name).or_insert_with(|| Track {
            seen: end,
            from: None,
            gap: [Spring::at(0.0, now); 5],
            wide: 0.0,
            owner: scope.layer,
            frame,
            kept: false,
        });
        track.frame = frame;
        if track.owner != scope.layer {
            track.owner = scope.layer;
            track.kept = track.from.is_some();
            if let Some((seen, speed)) = track.from {
                track.wide = seen[2] - end[2];
                for i in 0..5 {
                    track.gap[i].place(seen[i] - end[i], now);
                    track.gap[i].aim(0.0, feel, now);
                    track.gap[i].push(speed[i], now);
                }
            }
        }
        track.from = None;
        for spring in &mut track.gap {
            spring.advance(now);
        }
        let mut at: Seen = std::array::from_fn(|i| end[i] + track.gap[i].value());
        if self.stretch && track.wide != 0.0 {
            let left = track.gap[2].value() / track.wide;
            let left = if track.wide < 0.0 {
                1.0 - (1.0 - left).powi(2)
            } else {
                left * left.abs()
            };
            at[2] = end[2] + track.wide * left;
        }
        track.seen = at;
        let rising = track.kept && scope.rising;
        if track.gap.iter().all(Spring::settled) && !rising {
            return None;
        }
        let pose = Pose {
            width: at[2] / FINE,
            height: at[3] / FINE,
            round: (at[4] / FINE).max(0.0),
        };
        let by = point(px(at[0] - left), px(at[1] - middle - scope.rise));
        Some((by, pose))
    }
}

impl Element for Shared {
    type RequestLayoutState = AnyElement;
    type PrepaintState = Painted;

    fn id(&self) -> Option<ElementId> {
        None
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
    ) -> (LayoutId, AnyElement) {
        let mut child = (self.build)(self.pose);
        let id = child.request_layout(window, cx);
        (id, child)
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        child: &mut AnyElement,
        window: &mut Window,
        cx: &mut App,
    ) -> Painted {
        let Some(scope) = SCOPE.with_borrow(Clone::clone) else {
            child.prepaint(window, cx);
            return Painted::Here;
        };
        let now = cx.background_executor().now();
        let at = if scope.live {
            self.track(&scope, bounds, now)
        } else {
            self.stopped(&scope, bounds)
        };
        let Some((by, pose)) = at else {
            child.prepaint(window, cx);
            return if scope.live {
                Painted::Here
            } else {
                Painted::Gone(scope.morphs, scope.layer)
            };
        };
        window.request_animation_frame();
        let moved = (self.build)(pose);
        let mut moved = div().opacity(scope.left).child(moved).into_any_element();
        let grow = pose.height / self.pose.height;
        let room = size(
            AvailableSpace::Definite(bounds.size.width * grow.max(1.0)),
            AvailableSpace::MinContent,
        );
        let actual = moved.layout_as_root(room, window, cx);
        let at = point(
            bounds.left() + by.x,
            bounds.center().y + by.y - actual.height / 2.0,
        );
        moved.prepaint_at(at, window, cx);
        let name = (!scope.live).then_some(self.name);
        scope.floats.borrow_mut().push((place(window), name, moved));
        Painted::Floating
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        child: &mut AnyElement,
        painted: &mut Painted,
        window: &mut Window,
        cx: &mut App,
    ) {
        match painted {
            Painted::Floating => {}
            // 新内容里有同名的 旧的立即让位
            Painted::Gone(morphs, layer)
                if morphs
                    .borrow()
                    .tracks
                    .get(self.name)
                    .is_some_and(|t| t.owner != *layer) => {}
            _ => child.paint(window, cx),
        }
    }
}

type OnSize = Rc<dyn Fn(Size<Pixels>, &mut App)>;

/// 自然宽与变宽后的偏移
type Slide = (f32, Spring);

/// 按自然大小排 顶边对齐 以窗口中线居中
pub struct Plate {
    stage: Stagehand,
    layer: u64,
    live: bool,
    shown: f32,
    left: f32,
    x: f32,
    child: AnyElement,
    on_size: OnSize,
}

impl std::fmt::Debug for Plate {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Plate").field("layer", &self.layer).finish()
    }
}

impl Plate {
    pub fn new(
        stage: &Stagehand,
        layer: u64,
        child: impl IntoElement,
        on_size: impl Fn(Size<Pixels>, &mut App) + 'static,
    ) -> Self {
        Self {
            stage: stage.clone(),
            layer,
            live: true,
            shown: 1.0,
            left: 1.0,
            x: 0.0,
            child: child.into_any_element(),
            on_size: Rc::new(on_size),
        }
    }

    pub fn live(mut self, live: bool) -> Self {
        self.live = live;
        self
    }

    pub fn left(mut self, left: f32) -> Self {
        self.left = left;
        self
    }

    pub fn x(mut self, x: f32) -> Self {
        self.x = x;
        self
    }

    /// 接过来的元素不随它变
    pub fn shown(mut self, shown: f32) -> Self {
        self.shown = shown;
        let child = div().opacity(shown).child(self.child);
        self.child = child.into_any_element();
        self
    }
}

impl Element for Plate {
    type RequestLayoutState = ();
    type PrepaintState = Floats;

    fn id(&self) -> Option<ElementId> {
        Some(("plate", self.layer).into())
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
            size: size(gpui::relative(1.0).into(), px(0.0).into()),
            ..Style::default()
        };
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        id: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        (): &mut (),
        window: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState {
        let free = size(AvailableSpace::MaxContent, AvailableSpace::MaxContent);
        let natural = self.child.layout_as_root(free, window, cx);
        if self.live {
            (self.on_size)(natural, cx);
            self.stage.0.borrow_mut().frame += 1;
        }
        let now = cx.background_executor().now();
        let wide = f32::from(natural.width);
        // 左边缘贴着外形的左边走
        let slide = id.map_or(0.0, |id| {
            window.with_element_state(id, |state: Option<Slide>, window| {
                let (was, mut slide) = state.unwrap_or((wide, Spring::at(0.0, now)));
                slide.advance(now);
                if was != wide {
                    let (at, speed) = (slide.value(), slide.speed());
                    slide.place(at + (wide - was) / 2.0, now);
                    slide.aim(0.0, SWAP, now);
                    slide.push(speed, now);
                }
                if !slide.settled() {
                    window.request_animation_frame();
                }
                (slide.value(), (wide, slide))
            })
        });
        // 外形的左边取整后忽左忽右
        let middle = window.viewport_size().width / 2.0 + px(self.x);
        let floats = Floats::default();
        let rise = if reduced() { 0.0 } else { RISE };
        let low = rise * (1.0 - self.shown);
        let rise = point(px(0.0), px(low));
        let scope = Scope {
            morphs: self.stage.0.clone(),
            anchor: point(middle, bounds.top()) + rise,
            layer: self.layer,
            live: self.live,
            rise: low,
            rising: self.shown < 1.0,
            left: self.left,
            floats: Rc::clone(&floats),
        };
        let outer = SCOPE.replace(Some(scope));
        let left = middle - natural.width / 2.0 + px(slide);
        self.child
            .prepaint_at(point(left, bounds.top()) + rise, window, cx);
        SCOPE.set(outer);
        floats
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        (): &mut (),
        floats: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        self.child.paint(window, cx);
        let depth = place(window).len();
        let morphs = self.stage.0.borrow();
        let taken = |name| {
            morphs
                .tracks
                .get(name)
                .is_some_and(|t| t.owner != self.layer)
        };
        let gone: Vec<_> = floats
            .borrow()
            .iter()
            .map(|f| f.1.is_some_and(taken))
            .collect();
        drop(morphs);
        for ((ids, _, float), gone) in floats.borrow_mut().iter_mut().zip(gone) {
            if gone {
                continue;
            }
            paint_in(&ids[depth..], float, window, cx);
        }
    }
}
