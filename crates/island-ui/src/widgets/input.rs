use std::ops::Range;
use std::time::Duration;

use gpui::prelude::*;
use gpui::{
    canvas, div, fill, point, px, size, App, Bounds, ClipboardItem, ClipboardKind, Context,
    CursorStyle, Div, ElementInputHandler, Entity, EntityInputHandler, EventEmitter, FocusHandle,
    Focusable, KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels,
    Point, Role, ShapedLine, SharedString, Subscription, Task as Job, TextAlign, TextRun,
    TextStyle, TruncateFrom, UTF16Selection, UnderlineStyle, Window,
};
use unicode_segmentation::UnicodeSegmentation;

use crate::look::{icon, Lang, Look};

const BLINK: Duration = Duration::from_millis(530);
const CARET: f32 = 1.5;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InputEvent {
    Change,
    Submit,
    Cancel,
    Blur,
}

pub struct TextInput {
    text: String,
    hint: Option<fn(Lang) -> &'static str>,
    digits: bool,
    limit: usize,
    fit: bool,
    cancels: bool,
    search: bool,
    range: Range<usize>,
    backward: bool,
    marked: Option<Range<usize>>,
    selecting: bool,
    scroll: f32,
    line: Option<ShapedLine>,
    origin: Point<Pixels>,
    caret: bool,
    blink: Option<Job<()>>,
    focus: FocusHandle,
    focused: bool,
    watch: Vec<Subscription>,
}

impl EventEmitter<InputEvent> for TextInput {}

impl Focusable for TextInput {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

#[derive(PartialEq, Clone, Copy)]
enum Kind {
    Space,
    Latin,
    Wide,
    Mark,
}

fn kind(c: char) -> Kind {
    match c {
        c if c.is_whitespace() => Kind::Space,
        c if c.is_alphanumeric() && c >= '\u{2e80}' => Kind::Wide,
        c if c.is_alphanumeric() || c == '_' => Kind::Latin,
        _ => Kind::Mark,
    }
}

impl TextInput {
    pub fn new(cx: &mut Context<Self>) -> Self {
        Self {
            text: String::new(),
            hint: None,
            digits: false,
            limit: usize::MAX,
            fit: false,
            cancels: false,
            search: false,
            range: 0..0,
            backward: false,
            marked: None,
            selecting: false,
            scroll: 0.0,
            line: None,
            origin: Point::default(),
            caret: true,
            blink: None,
            focus: cx.focus_handle().tab_stop(true),
            focused: false,
            watch: Vec::new(),
        }
    }

    pub fn hint(mut self, hint: fn(Lang) -> &'static str) -> Self {
        self.hint = Some(hint);
        self
    }

    pub fn digits(mut self, limit: usize) -> Self {
        self.digits = true;
        self.limit = limit;
        self
    }

    pub fn limit(mut self, limit: usize) -> Self {
        self.limit = limit;
        self
    }

    pub fn fit(mut self) -> Self {
        self.fit = true;
        self
    }

    /// Esc 只取消输入 不往外传
    pub fn cancels(mut self) -> Self {
        self.cancels = true;
        self
    }

    /// 没拼完的字失焦即弃
    pub fn search(mut self) -> Self {
        self.search = true;
        self
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn composing(&self) -> bool {
        self.marked.is_some()
    }

    pub fn selected(&self) -> &str {
        &self.text[self.range.clone()]
    }

    /// 不发 Change
    pub fn set_text(&mut self, text: impl Into<String>, cx: &mut Context<Self>) {
        self.text = text.into();
        self.marked = None;
        self.backward = false;
        self.range = self.text.len()..self.text.len();
        cx.notify();
    }

    pub fn select_all(&mut self, cx: &mut Context<Self>) {
        self.range = 0..self.text.len();
        self.backward = false;
        cx.notify();
    }

    pub fn edit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus, cx);
        self.select_all(cx);
    }

    fn head(&self) -> usize {
        if self.backward {
            self.range.start
        } else {
            self.range.end
        }
    }

    fn moved(&mut self, window: &Window, cx: &mut Context<Self>) {
        window.notify_text_selection_changed(&self.focus);
        self.wake(window, cx);
        cx.notify();
    }

    fn go(&mut self, to: usize, extend: bool, window: &Window, cx: &mut Context<Self>) {
        let anchor = match (extend, self.backward) {
            (false, _) => to,
            (true, true) => self.range.end,
            (true, false) => self.range.start,
        };
        self.backward = to < anchor;
        self.range = to.min(anchor)..to.max(anchor);
        self.moved(window, cx);
    }

    fn before(&self, at: usize, word: bool) -> usize {
        let head = &self.text[..at];
        if !word {
            return head
                .grapheme_indices(true)
                .next_back()
                .map_or(0, |(i, _)| i);
        }
        let end = head.trim_end().len();
        self.word_at(end.saturating_sub(1)).start.min(end)
    }

    fn after(&self, at: usize, word: bool) -> usize {
        let tail = &self.text[at..];
        if !word {
            return at + tail.graphemes(true).next().map_or(0, str::len);
        }
        let end = self.word_at(at).end.max(at);
        let rest = &self.text[end..];
        end + rest.len() - rest.trim_start().len()
    }

    /// 无词典 连续汉字算一个词
    fn word_at(&self, at: usize) -> Range<usize> {
        let found = self.text.char_indices().rfind(|(i, _)| *i <= at);
        let Some((at, c)) = found else {
            return 0..0;
        };
        let want = kind(c);
        let start = self.text[..at]
            .char_indices()
            .rev()
            .take_while(|(_, c)| kind(*c) == want)
            .last()
            .map_or(at, |(i, _)| i);
        let end = self.text[at..]
            .char_indices()
            .find(|(_, c)| kind(*c) != want)
            .map_or(self.text.len(), |(i, _)| at + i);
        start..end
    }

    fn remove(&mut self, to: usize, window: &mut Window, cx: &mut Context<Self>) {
        if self.range.is_empty() {
            let at = self.head();
            self.range = to.min(at)..to.max(at);
        }
        if !self.range.is_empty() {
            self.replace(self.range.clone(), "", window, cx);
        }
    }

    fn replace(
        &mut self,
        range: Range<usize>,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let room = self.limit.saturating_sub(
            self.text[..range.start].chars().count() + self.text[range.end..].chars().count(),
        );
        let text: String = text
            .chars()
            .map(|c| {
                if matches!(c, '\n' | '\r' | '\t') {
                    ' '
                } else {
                    c
                }
            })
            .filter(|c| !c.is_control() && (!self.digits || c.is_ascii_digit()))
            .take(room)
            .collect();
        self.text.replace_range(range.clone(), &text);
        let end = range.start + text.len();
        self.range = end..end;
        self.backward = false;
        self.marked = None;
        window.notify_text_input_changed(&self.focus);
        self.wake(window, cx);
        cx.emit(InputEvent::Change);
        cx.notify();
    }

    fn copy(&self, cx: &App) -> bool {
        if self.range.is_empty() {
            return false;
        }
        let item = ClipboardItem::new_string(self.selected().to_string());
        cx.write_clipboard(ClipboardKind::Standard, item);
        true
    }

    fn key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        // 拼写时的按键归输入法
        if self.composing() {
            return;
        }
        let stroke = &event.keystroke;
        let (shift, main) = (stroke.modifiers.shift, stroke.modifiers.secondary(cx));
        if stroke.modifiers.alt {
            return;
        }
        let head = self.head();
        match (stroke.key.as_str(), main) {
            ("left", _) if !shift && !main && !self.range.is_empty() => {
                self.go(self.range.start, false, window, cx);
            }
            ("right", _) if !shift && !main && !self.range.is_empty() => {
                self.go(self.range.end, false, window, cx);
            }
            ("left", _) => self.go(self.before(head, main), shift, window, cx),
            ("right", _) => self.go(self.after(head, main), shift, window, cx),
            ("home", _) => self.go(0, shift, window, cx),
            ("end", _) => self.go(self.text.len(), shift, window, cx),
            ("backspace", _) => self.remove(self.before(head, main), window, cx),
            ("delete", _) => self.remove(self.after(head, main), window, cx),
            ("a", true) => {
                self.select_all(cx);
                self.moved(window, cx);
            }
            ("c", true) => {
                self.copy(cx);
            }
            ("x", true) => {
                if self.copy(cx) {
                    self.remove(head, window, cx);
                }
            }
            ("v", true) => {
                let item = cx.read_clipboard(ClipboardKind::Standard);
                if let Some(text) = item.and_then(|item| item.text()) {
                    self.replace(self.range.clone(), text.trim_end(), window, cx);
                }
            }
            ("enter", false) => cx.emit(InputEvent::Submit),
            ("escape", false) => {
                cx.emit(InputEvent::Cancel);
                window.blur(cx);
                if !self.cancels {
                    return;
                }
            }
            _ => return,
        }
        cx.stop_propagation();
    }

    fn index_at(&self, x: Pixels) -> usize {
        let x = x - self.origin.x;
        self.line
            .as_ref()
            .filter(|_| !self.text.is_empty())
            .map_or(0, |line| line.closest_index_for_x(x))
    }

    fn press(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let fresh = !self.focus.is_focused(window);
        window.focus(&self.focus, cx);
        cx.stop_propagation();
        if self.composing() {
            return;
        }
        self.selecting = event.click_count == 1;
        match event.click_count {
            2 => {
                let x = event.position.x - self.origin.x;
                let under = self.line.as_ref().and_then(|line| line.index_for_x(x));
                self.range = self.word_at(under.unwrap_or(self.text.len()));
                self.backward = false;
                self.moved(window, cx);
            }
            n if n > 2 => {
                self.select_all(cx);
                self.moved(window, cx);
            }
            _ => {
                let at = self.index_at(event.position.x);
                self.go(at, event.modifiers.shift && !fresh, window, cx);
            }
        }
    }

    fn wake(&mut self, window: &Window, cx: &mut Context<Self>) {
        self.caret = true;
        self.blink = self.focus.is_focused(window).then(|| {
            cx.spawn(async move |this, cx| loop {
                cx.background_executor().timer(BLINK).await;
                let on = this.update(cx, |this, cx| {
                    this.caret = !this.caret;
                    cx.notify();
                });
                if on.is_err() {
                    break;
                }
            })
        });
    }

    fn watch(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let focus = self.focus.clone();
        self.watch = vec![
            cx.on_focus(&focus, window, |this, window, cx| {
                if window.last_input_was_keyboard() {
                    this.select_all(cx);
                }
                this.wake(window, cx);
                cx.notify();
            }),
            cx.on_blur(&focus, window, |this, window, cx| {
                if let Some(range) = this.marked.clone() {
                    let spelled = if this.search {
                        String::new()
                    } else {
                        this.text[range.clone()].to_string()
                    };
                    this.replace(range, &spelled, window, cx);
                }
                this.blink = None;
                this.selecting = false;
                this.caret = false;
                cx.emit(InputEvent::Blur);
                cx.notify();
            }),
        ];
        if self.focus.is_focused(window) {
            self.wake(window, cx);
        }
    }

    fn shape(&self, style: &TextStyle, window: &Window) -> ShapedLine {
        let run = |len: usize, underline: bool| TextRun {
            len,
            font: style.font(),
            color: style.color,
            background_color: None,
            underline: underline.then_some(UnderlineStyle {
                color: Some(style.color),
                thickness: px(1.0),
                wavy: false,
            }),
            strikethrough: None,
        };
        let marked = self.marked.clone().unwrap_or(0..0);
        let runs = [
            run(marked.start, false),
            run(marked.len(), true),
            run(self.text.len() - marked.end, false),
        ];
        let runs: Vec<_> = runs.into_iter().filter(|run| run.len > 0).collect();
        let size = style.font_size.to_pixels(window.rem_size());
        let text = self.text.clone().into();
        window.text_system().shape_line(text, size, &runs, None)
    }

    fn bytes(&self, range: &Range<usize>) -> Range<usize> {
        let at = |target: usize| {
            let mut seen = 0;
            self.text
                .char_indices()
                .find(|(_, c)| {
                    let here = seen >= target;
                    seen += c.len_utf16();
                    here
                })
                .map_or(self.text.len(), |(i, _)| i)
        };
        at(range.start)..at(range.end)
    }

    fn units(&self, range: &Range<usize>) -> Range<usize> {
        let at = |i: usize| self.text[..i].encode_utf16().count();
        at(range.start)..at(range.end)
    }
}

impl EntityInputHandler for TextInput {
    fn text_for_range(
        &mut self,
        range: Range<usize>,
        actual: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        let range = self.bytes(&range);
        *actual = Some(self.units(&range));
        Some(self.text[range].to_string())
    }

    fn selected_text_range(
        &mut self,
        _: bool,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        Some(UTF16Selection {
            range: self.units(&self.range),
            reversed: self.backward,
        })
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        self.marked.as_ref().map(|range| self.units(range))
    }

    fn unmark_text(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.marked = None;
        cx.notify();
    }

    fn replace_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // 切走窗口后输入法的结果可能迟到
        if !self.composing() && !window.is_window_active() {
            return;
        }
        let range = range
            .map(|range| self.bytes(&range))
            .or(self.marked.clone())
            .unwrap_or(self.range.clone());
        self.replace(range, text, window, cx);
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        selected: Option<Range<usize>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let range = range
            .map(|range| self.bytes(&range))
            .or(self.marked.clone())
            .unwrap_or(self.range.clone());
        self.text.replace_range(range.clone(), text);
        let end = range.start + text.len();
        self.marked = (!text.is_empty()).then_some(range.start..end);
        self.backward = false;
        self.range = match selected {
            Some(selected) => {
                let base = self.units(&(range.start..range.start)).start;
                let inside = self.bytes(&(base + selected.start..base + selected.end));
                inside.start.min(end)..inside.end.min(end)
            }
            None => end..end,
        };
        window.notify_text_input_changed(&self.focus);
        self.wake(window, cx);
        cx.notify();
    }

    fn bounds_for_range(
        &mut self,
        range: Range<usize>,
        bounds: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let line = self.line.as_ref()?;
        let range = self.bytes(&range);
        let x = |i: usize| self.origin.x + line.x_for_index(i);
        Some(Bounds::from_corners(
            point(x(range.start), bounds.top()),
            point(x(range.end), bounds.bottom()),
        ))
    }

    fn character_index_for_point(
        &mut self,
        point: Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        let at = self.index_at(point.x);
        Some(self.units(&(at..at)).start)
    }
}

impl Render for TextInput {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.watch.is_empty() {
            self.watch(window, cx);
        }
        let look = Look::get(cx);
        let c = look.palette();
        let style = window.text_style();
        let focused = self.focus.is_focused(window);
        if focused && !std::mem::replace(&mut self.focused, focused) {
            // 岛平时不在前台 收不到按键
            window.activate_window();
        }
        self.focused = focused;
        let line = self.shape(&style, window);
        let (width, height) = (f32::from(line.width()), window.line_height());
        let hint = self.hint.map(|hint| hint(look.lang));
        let me = cx.entity();
        let paint = me.clone();

        let view = canvas(
            move |bounds, window, cx| {
                me.update(cx, |this, _| {
                    let view = f32::from(bounds.size.width);
                    let caret = f32::from(line.x_for_index(this.head()));
                    this.scroll = if focused {
                        this.scroll
                            .max(caret + CARET - view)
                            .min(caret)
                            .clamp(0.0, (width + CARET - view).max(0.0))
                    } else {
                        0.0
                    };
                    this.origin = point(bounds.left() - px(this.scroll), bounds.top());
                    this.line = Some(line.clone());
                    if focused || width <= view {
                        line
                    } else {
                        clipped(&this.text, &style, bounds.size.width, window)
                    }
                })
            },
            move |bounds, line, window, cx| {
                let (focus, origin, range, caret, marked) = {
                    let this = paint.read(cx);
                    (
                        this.focus.clone(),
                        this.origin,
                        this.range.clone(),
                        this.caret && this.range.is_empty() || this.composing(),
                        this.composing(),
                    )
                };
                window.handle_input(&focus, ElementInputHandler::new(bounds, paint.clone()), cx);
                listen(&paint, window);
                let tall = px(super::font_size(window) * 1.3);
                let top = bounds.top() + (bounds.size.height - tall) / 2.0;
                let x = |i: usize| origin.x + line.x_for_index(i);
                let mask = Some(gpui::ContentMask { bounds });
                window.with_content_mask(mask, |window| {
                    let ink = window.text_style().color;
                    if focused && !range.is_empty() && !marked {
                        window.paint_quad(
                            fill(
                                Bounds::from_corners(
                                    point(x(range.start), top),
                                    point(x(range.end), top + tall),
                                ),
                                ink.opacity(0.28),
                            )
                            .corner_radii(px(2.0)),
                        );
                    }
                    let _ = line.paint(origin, height, TextAlign::Left, None, window, cx);
                    if focused && caret {
                        let at = point(x(paint.read(cx).head()), top);
                        window.paint_quad(fill(Bounds::new(at, size(px(CARET), tall)), ink));
                    }
                });
            },
        )
        .h(height)
        .map(|el| {
            if self.fit {
                el.w(px(width + CARET)).mr(px(-CARET))
            } else {
                el.w_full()
            }
        });

        div()
            .id("input")
            .role(Role::TextInput)
            .aria_value(self.text.clone())
            .when_some(hint, |el, hint| el.aria_placeholder(hint))
            .relative()
            .track_focus(&self.focus)
            .cursor(CursorStyle::IBeam)
            .map(|el| {
                if self.fit {
                    el.flex_none()
                } else {
                    el.flex_1().min_w_0()
                }
            })
            .on_key_down(cx.listener(Self::key))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::press))
            .when_some(hint.filter(|_| self.text.is_empty()), |el, hint| {
                el.child(
                    div()
                        .absolute()
                        .inset_0()
                        .truncate()
                        .text_color(c.ink_3)
                        .child(hint),
                )
            })
            .child(view)
    }
}

fn clipped(text: &str, style: &TextStyle, width: Pixels, window: &Window) -> ShapedLine {
    let size = style.font_size.to_pixels(window.rem_size());
    let run = TextRun {
        len: text.len(),
        font: style.font(),
        color: style.color,
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let runs = [run];
    let system = window.text_system();
    let (text, runs) = system.line_wrapper(style.font(), size).truncate_line(
        SharedString::from(text.to_string()),
        width,
        "…",
        &runs,
        TruncateFrom::End,
    );
    system.shape_line(text, size, &runs, None)
}

fn listen(input: &Entity<TextInput>, window: &mut Window) {
    let held = input.clone();
    window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
        if phase.bubble() && held.read(cx).selecting {
            held.update(cx, |this, cx| {
                this.selecting = event.pressed_button == Some(MouseButton::Left);
                if this.selecting {
                    this.go(this.index_at(event.position.x), true, window, cx);
                }
            });
            cx.stop_propagation();
        }
    });
    let held = input.clone();
    window.on_mouse_event(move |_: &MouseUpEvent, phase, _, cx| {
        if phase.capture() && held.read(cx).selecting {
            held.update(cx, |this, _| this.selecting = false);
        }
    });
}

/// lead 为图标格的宽 与下方行首对齐
pub fn field(name: impl Into<SharedString>, lead: f32, input: &Entity<TextInput>, cx: &App) -> Div {
    let c = Look::get(cx).palette();
    let focus = input.read(cx).focus.clone();
    div()
        .flex()
        .items_center()
        .gap(px(8.0))
        .w_full()
        .min_w_0()
        .h(px(36.0))
        .px(px(12.0))
        .rounded(px(12.0))
        .cursor(CursorStyle::IBeam)
        .on_mouse_down(MouseButton::Left, move |_, window, cx| {
            window.focus(&focus, cx);
            cx.stop_propagation();
        })
        .child(
            div()
                .debug_selector(|| "lead".into())
                .flex()
                .flex_none()
                .justify_center()
                .w(px(lead))
                .child(icon(name, 16.0, c.ink_3)),
        )
        .child(input.clone())
}
