//! The slide being edited.
//!
//! The slide is drawn by `adk-render` into an image, at the size it is
//! shown, so the text breaks exactly where the PDF and the show break it.
//! Over the image this view draws what is not part of the slide: the
//! selection, its handles, the caret and the selected text. Typing changes
//! the model directly and the slide is drawn again, so what is typed is shown
//! in the slide's own font, size and colour as it is typed.
//!
//! ```text
//!   canvas div (focus, keys, mouse)
//!   +- canvas() element        records where the view is on screen
//!   +- img                     the slide, from pictures::slide
//!   +- selection boxes, handles, rotation handle
//!   +- caret and text selection, while typing
//!   +- marquee, while dragging out a selection
//! ```

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;

use adk_core::shape::{Shape, Xfrm};
use adk_render::Placed;
use adk_render::layout::{Laid, Line};
use alterion_shell::theme::ActiveTheme;
use gpui::{
    Bounds, Context, CursorStyle, Entity, Focusable, KeyDownEvent, Subscription, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels,
    RenderImage, ScrollEvent, Window, canvas, div, img, prelude::*, px,
};

use alterion_shell::controls::{TextInput, TextInputEvent};

use crate::state::{AppState, ContextMenu, Edit};
use crate::workspace::Shared;

/// EMU per pixel at 100%: 96 pixels to the inch.
pub const EMU_PER_PX: f64 = 9525.0;

/// The space kept around the slide when it is fitted to the window.
const MARGIN: f32 = 28.0;

/// How near a handle the pointer has to be to take it, in pixels.
const HANDLE_REACH: f32 = 7.0;

#[derive(Debug, Clone, PartialEq)]
enum Drag {
    None,
    /// Moving the selection; `begun` once the first step was recorded.
    Move { start: (f64, f64), originals: Vec<(u32, Xfrm)>, begun: bool },
    /// Dragging a handle: which side in x and y (-1, 0, 1).
    Resize { id: u32, handle: (i8, i8), start: (f64, f64), original: Xfrm, begun: bool },
    Rotate { id: u32, original: Xfrm, begun: bool },
    /// A box dragged out over empty slide, in EMU.
    Marquee { start: (f64, f64), now: (f64, f64) },
    /// Selecting text by dragging.
    Text,
}

/// The slide as last drawn.
struct Rendered {
    key: (u64, usize, u32, u64, Option<u32>),
    image: Arc<RenderImage>,
    placed: Vec<Placed>,
}

/// Where the slide sits in the view this frame.
#[derive(Debug, Clone, Copy, Default)]
struct Frame {
    /// The view's top left on the window.
    view: (f32, f32),
    /// The slide's top left in the view.
    origin: (f32, f32),
    /// Pixels per EMU.
    scale: f64,
}

impl Frame {
    /// A window position as a point on the slide, in EMU.
    fn to_slide(self, x: f32, y: f32) -> (f64, f64) {
        (
            f64::from(x - self.view.0 - self.origin.0) / self.scale,
            f64::from(y - self.view.1 - self.origin.1) / self.scale,
        )
    }

    /// A point on the slide as a position in the view.
    fn to_view(self, x: f64, y: f64) -> (f32, f32) {
        (self.origin.0 + (x * self.scale) as f32, self.origin.1 + (y * self.scale) as f32)
    }
}

pub struct Canvas {
    shared: Shared,
    /// The text an input method is composing, as character positions in the
    /// body being typed in.
    marked: Option<(usize, usize)>,
    bounds: Rc<Cell<Bounds<Pixels>>>,
    rendered: Option<Rendered>,
    retired: Vec<Arc<RenderImage>>,
    drag: Drag,
    scroll: (f32, f32),
    frame: Frame,
    /// Smart guides showing while a move lines up: (vertical, at), EMU.
    smart: Vec<(bool, f64)>,
    /// A table cell being typed in: its editor, and which cell.
    cell: Option<CellEditor>,
}

struct CellEditor {
    input: Entity<TextInput>,
    shape: u32,
    row: usize,
    col: usize,
    _events: Subscription,
}

impl Canvas {
    pub fn new(shared: &Shared, _window: &mut Window, cx: &mut Context<Self>) -> Self {
        cx.observe(&shared.state, |_, _, cx| cx.notify()).detach();
        Self {
            shared: shared.clone(),
            bounds: Rc::new(Cell::new(Bounds::default())),
            rendered: None,
            marked: None,
            retired: Vec::new(),
            drag: Drag::None,
            scroll: (0.0, 0.0),
            frame: Frame::default(),
            smart: Vec::new(),
            cell: None,
        }
    }

    fn state(&self) -> &gpui::Entity<AppState> {
        &self.shared.state
    }

    /// The shapes as drawn, topmost last.
    /// The first shape on the slide and the window position of its middle.
    #[cfg(test)]
    pub(crate) fn middle_of_first_shape(&self) -> Option<(u32, gpui::Point<Pixels>)> {
        let p = self.placed().first()?;
        let (x, y) = (p.xfrm.off.x.0 as f64 + p.xfrm.ext.cx.0 as f64 / 2.0, p.xfrm.off.y.0 as f64 + p.xfrm.ext.cy.0 as f64 / 2.0);
        let (l, t) = self.frame.to_view(x, y);
        Some((p.id, gpui::point(px(l + self.frame.view.0), px(t + self.frame.view.1))))
    }

    fn placed(&self) -> &[Placed] {
        self.rendered.as_ref().map_or(&[], |r| r.placed.as_slice())
    }

    fn placed_box(&self, id: u32) -> Option<Xfrm> {
        self.placed().iter().find(|p| p.id == id).map(|p| p.xfrm)
    }

    /// The topmost shape under a point on the slide.
    fn shape_at(&self, x: f64, y: f64) -> Option<u32> {
        let slop = 4.0 / self.frame.scale;
        self.placed()
            .iter()
            .rev()
            .find(|p| {
                let (l, t) = (p.xfrm.off.x.0 as f64, p.xfrm.off.y.0 as f64);
                let (w, h) = (p.xfrm.ext.cx.0 as f64, p.xfrm.ext.cy.0 as f64);
                x >= l - slop && x <= l + w + slop && y >= t - slop && y <= t + h + slop
            })
            .map(|p| p.id)
    }

    /// The handle of the one selected shape under a window position.
    fn handle_at(&self, s: &AppState, x: f32, y: f32) -> Option<HandleHit> {
        if s.selected.len() != 1 || s.editing.is_some() {
            return None;
        }
        let id = s.selected[0];
        let b = self.placed_box(id)?;
        let (l, t) = self.frame.to_view(b.off.x.0 as f64, b.off.y.0 as f64);
        let (r, bt) = self.frame.to_view((b.off.x.0 + b.ext.cx.0) as f64, (b.off.y.0 + b.ext.cy.0) as f64);
        let (x, y) = (x - self.frame.view.0, y - self.frame.view.1);
        let near = |hx: f32, hy: f32| (x - hx).abs() <= HANDLE_REACH && (y - hy).abs() <= HANDLE_REACH;
        if near((l + r) / 2.0, t - ROTATE_OFFSET) {
            return Some(HandleHit::Rotate(id, b));
        }
        for (hx, hy) in HANDLES {
            let px_ = match hx {
                -1 => l,
                0 => (l + r) / 2.0,
                _ => r,
            };
            let py_ = match hy {
                -1 => t,
                0 => (t + bt) / 2.0,
                _ => bt,
            };
            if near(px_, py_) {
                return Some(HandleHit::Resize(id, (hx, hy), b));
            }
        }
        None
    }

    // ---- the mouse -------------------------------------------------------------

    /// Type in a table cell: an editor over the cell, Tab and Shift+Tab
    /// moving between cells, Escape putting the text back.
    fn open_cell(&mut self, shape: u32, row: usize, col: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some((text, _)) = self.state().read(cx).table_cell(shape, row, col) else { return };
        let input = cx.new(|cx| {
            let mut t = TextInput::multi_line("", cx);
            t.set_text(text, cx);
            t.select_everything(cx);
            t
        });
        let events = cx.subscribe_in(&input, window, |this, _, event: &TextInputEvent, window, cx| match event {
            TextInputEvent::Tab { back } => {
                let Some(c) = this.cell.as_ref() else { return };
                let (shape, row, col) = (c.shape, c.row, c.col);
                let Some((rows, cols)) = this.state().read(cx).table_size(shape) else { return };
                let at = row * cols + col;
                let next = if *back { at.checked_sub(1) } else { Some(at + 1).filter(|n| *n < rows * cols) };
                this.close_cell(true, cx);
                if let Some(n) = next {
                    this.open_cell(shape, n / cols, n % cols, window, cx);
                } else {
                    window.focus(&this.shared.canvas_focus, cx);
                }
            }
            TextInputEvent::Cancel => {
                this.close_cell(false, cx);
                window.focus(&this.shared.canvas_focus, cx);
            }
            _ => {}
        });
        self.state().update(cx, |s, _| s.table_focus = Some((shape, row, col)));
        let focus = input.read(cx).focus_handle(cx);
        window.focus(&focus, cx);
        self.cell = Some(CellEditor { input, shape, row, col, _events: events });
        cx.notify();
    }

    /// Close the cell editor, keeping what was typed when `keep`.
    fn close_cell(&mut self, keep: bool, cx: &mut Context<Self>) {
        let Some(c) = self.cell.take() else { return };
        if keep {
            let text = c.input.read(cx).text().to_string();
            self.state().edit(cx, |s| s.set_cell_text(c.shape, c.row, c.col, &text));
        }
        cx.notify();
    }

    fn mouse_down(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        self.close_cell(true, cx);
        window.focus(&self.shared.canvas_focus, cx);
        let (wx, wy) = (f32::from(event.position.x), f32::from(event.position.y));
        let (x, y) = self.frame.to_slide(wx, wy);
        let shift = event.modifiers.shift;
        let add = shift || event.modifiers.control || event.modifiers.platform;
        let state = self.state().clone();

        // Typing: a click in the shape moves the caret.
        let editing = state.read(cx).editing.clone();
        if let Some(e) = &editing
            && self.shape_at(x, y) == Some(e.shape)
        {
            if let Some(at) = self.text_hit(e.shape, x, y, cx) {
                state.edit(cx, |s| {
                    match event.click_count {
                        2 => {
                            if let Some(body) = s.current().and_then(|sl| sl.shape(e.shape)).and_then(Shape::text) {
                                let (a, b) = adk_core::typing::word_at(body, at);
                                s.move_caret(a, false);
                                s.move_caret(b, true);
                            }
                        }
                        n if n >= 3 => {
                            if let Some(body) = s.current().and_then(|sl| sl.shape(e.shape)).and_then(Shape::text) {
                                let (p, _) = adk_core::typing::locate(body, at);
                                let len = body.paragraphs.get(p).map(|p| p.text().chars().count()).unwrap_or(0);
                                let a = adk_core::typing::position(body, p, 0);
                                s.move_caret(a, false);
                                s.move_caret(a + len, true);
                            }
                        }
                        _ => s.move_caret(at, shift),
                    }
                    if let Some(e) = s.editing.as_mut() {
                        e.goal_x = None;
                    }
                });
            }
            self.drag = Drag::Text;
            cx.notify();
            return;
        }

        if let Some(hit) = self.handle_at(state.read(cx), wx, wy) {
            self.drag = match hit {
                HandleHit::Resize(id, handle, original) => Drag::Resize { id, handle, start: (x, y), original, begun: false },
                HandleHit::Rotate(id, original) => Drag::Rotate { id, original, begun: false },
            };
            return;
        }

        match self.shape_at(x, y) {
            Some(id) => {
                let (already, has_text, empty_placeholder) = {
                    let s = state.read(cx);
                    let shape = s.current().and_then(|sl| sl.shape(id));
                    (
                        s.selected == vec![id],
                        shape.is_some_and(|sh| matches!(sh, Shape::Sp(_))),
                        shape.is_some_and(|sh| {
                            matches!(sh, Shape::Sp(_)) && sh.placeholder().is_some() && sh.text().is_none_or(adk_core::text::TextBody::is_blank)
                        }),
                    )
                };
                // A double click in a table types in the cell clicked.
                if !add && event.click_count >= 2 {
                    let cell = state.read(cx).table_cell_at(id, x, y);
                    if let Some((row, col)) = cell {
                        state.edit(cx, |s| s.select(id, false));
                        self.open_cell(id, row, col, window, cx);
                        return;
                    }
                }
                // A second click on a selected shape, or a double click,
                // starts typing where it landed; a double click also takes
                // the word under it. An empty placeholder ("Click to add
                // title") takes the caret on the first click, as PowerPoint's do.
                if has_text && !add && (event.click_count >= 2 || empty_placeholder || (already && self.in_text(id, x, y, cx))) {
                    let at = self.text_hit(id, x, y, cx);
                    let word = event.click_count == 2;
                    state.edit(cx, |s| {
                        s.start_typing(id, at);
                        if word
                            && let Some(at) = at
                            && let Some(body) = s.current().and_then(|sl| sl.shape(id)).and_then(Shape::text)
                        {
                            let (a, b) = adk_core::typing::word_at(body, at);
                            if a < b {
                                s.move_caret(a, false);
                                s.move_caret(b, true);
                            }
                        }
                    });
                    self.drag = Drag::Text;
                    cx.notify();
                    return;
                }
                let selected_now = state.edit(cx, |s| {
                    if add {
                        s.select(id, true);
                    } else if !s.selected.contains(&id) {
                        s.select(id, false);
                    } else {
                        s.commit_typing();
                    }
                    s.selected.clone()
                });
                let originals = {
                    let s = state.read(cx);
                    selected_now
                        .iter()
                        .filter_map(|id| s.current()?.shape(*id).filter(|sh| sh.placeholder().is_none() || sh.xfrm().is_some()).map(|_| *id))
                        .filter_map(|id| self.placed_box(id).map(|b| (id, b)))
                        .collect()
                };
                self.drag = Drag::Move { start: (x, y), originals, begun: false };
            }
            None => {
                state.edit(cx, |s| {
                    if !add {
                        s.deselect();
                    }
                    s.context_menu = None;
                });
                self.drag = Drag::Marquee { start: (x, y), now: (x, y) };
            }
        }
        cx.notify();
    }

    fn right_down(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.shared.canvas_focus, cx);
        let (wx, wy) = (f32::from(event.position.x), f32::from(event.position.y));
        let (x, y) = self.frame.to_slide(wx, wy);
        let hit = self.shape_at(x, y);
        // A right click in the text being typed puts the caret there, so the
        // menu can offer spellings for the word under it.
        let typing_in = self.state().read(cx).editing.as_ref().map(|e| e.shape).filter(|id| hit == Some(*id));
        if let Some(id) = typing_in
            && let Some(at) = self.text_hit(id, x, y, cx)
        {
            self.state().edit(cx, |s| {
                if !s.editing.as_ref().is_some_and(|e| e.has_selection() && e.range().0 <= at && at <= e.range().1) {
                    s.move_caret(at, false);
                }
            });
        }
        self.state().edit(cx, |s| {
            match hit {
                Some(id) if s.editing.as_ref().is_some_and(|e| e.shape == id) => {}
                Some(id) if !s.selected.contains(&id) => s.select(id, false),
                Some(_) => {}
                None => s.deselect(),
            }
            s.table_focus = hit.and_then(|id| s.table_cell_at(id, x, y).map(|(r, c)| (id, r, c)));
            s.context_menu = Some(ContextMenu::Canvas { x: f64::from(wx), y: f64::from(wy) });
        });
    }

    fn mouse_move(&mut self, event: &MouseMoveEvent, _window: &mut Window, cx: &mut Context<Self>) {
        if event.pressed_button != Some(MouseButton::Left) {
            return;
        }
        let (x, y) = self.frame.to_slide(f32::from(event.position.x), f32::from(event.position.y));
        let shift = event.modifiers.shift;
        let state = self.state().clone();
        let grid = |v: f64| v.round() as i64;
        match &mut self.drag {
            Drag::None => {}
            Drag::Move { start, originals, begun } => {
                let (dx, dy) = (x - start.0, y - start.1);
                if !*begun {
                    if (dx.abs() + dy.abs()) * self.frame.scale < 3.0 {
                        return;
                    }
                    state.edit(cx, |s| s.begin("Move"));
                    *begun = true;
                }
                // Shift keeps the move straight across or down.
                let (dx, dy) = if shift { if dx.abs() > dy.abs() { (dx, 0.0) } else { (0.0, dy) } } else { (dx, dy) };
                let originals = originals.clone();
                let (dx, dy, lines) = {
                    let s = state.read(cx);
                    let moving: Vec<u32> = originals.iter().map(|(id, _)| *id).collect();
                    let boxes = |x: &Xfrm| (x.off.x.0 as f64, x.off.y.0 as f64, x.ext.cx.0 as f64, x.ext.cy.0 as f64);
                    let x0 = originals.iter().map(|(_, o)| o.off.x.0).min().unwrap_or(0) as f64;
                    let y0 = originals.iter().map(|(_, o)| o.off.y.0).min().unwrap_or(0) as f64;
                    let x1 = originals.iter().map(|(_, o)| o.off.x.0 + o.ext.cx.0).max().unwrap_or(0) as f64;
                    let y1 = originals.iter().map(|(_, o)| o.off.y.0 + o.ext.cy.0).max().unwrap_or(0) as f64;
                    let others: Vec<(f64, f64, f64, f64)> =
                        self.rendered.as_ref().map(|r| r.placed.iter().filter(|p| !moving.contains(&p.id)).map(|p| boxes(&p.xfrm)).collect()).unwrap_or_default();
                    let slide = (s.pres.slide_size.cx.0 as f64, s.pres.slide_size.cy.0 as f64);
                    let tolerance = 6.0 / self.frame.scale;
                    snap_move((x0 + dx, y0 + dy, x1 - x0, y1 - y0), &others, slide, tolerance, s.prefs.snap_to_grid.then_some(GRID))
                        .map_or((dx, dy, Vec::new()), |(ax, ay, lines)| (dx + ax, dy + ay, lines))
                };
                self.smart = lines;
                state.edit(cx, |s| {
                    for (id, o) in &originals {
                        let mut n = *o;
                        n.off.x.0 = o.off.x.0 + grid(dx);
                        n.off.y.0 = o.off.y.0 + grid(dy);
                        s.set_xfrm_live(*id, n);
                    }
                });
            }
            Drag::Resize { id, handle, start, original, begun } => {
                if !*begun {
                    state.edit(cx, |s| s.begin("Size"));
                    *begun = true;
                }
                let keep = shift || is_picture(state.read(cx), *id);
                let n = resized(original, *handle, x - start.0, y - start.1, keep && handle.0 != 0 && handle.1 != 0);
                let id = *id;
                state.edit(cx, |s| s.set_xfrm_live(id, n));
            }
            Drag::Rotate { id, original, begun } => {
                if !*begun {
                    state.edit(cx, |s| s.begin("Rotate"));
                    *begun = true;
                }
                let cx_ = original.off.x.0 as f64 + original.ext.cx.0 as f64 / 2.0;
                let cy_ = original.off.y.0 as f64 + original.ext.cy.0 as f64 / 2.0;
                let mut degrees = (y - cy_).atan2(x - cx_).to_degrees() + 90.0;
                if shift {
                    degrees = (degrees / 15.0).round() * 15.0;
                }
                let mut n = *original;
                n.rot.0 = ((degrees * 60_000.0).round() as i32).rem_euclid(21_600_000);
                let id = *id;
                state.edit(cx, |s| s.set_xfrm_live(id, n));
            }
            Drag::Marquee { now, .. } => {
                *now = (x, y);
                cx.notify();
            }
            Drag::Text => {
                let Some(id) = state.read(cx).editing.as_ref().map(|e| e.shape) else { return };
                if let Some(at) = self.text_hit(id, x, y, cx) {
                    state.edit(cx, |s| s.move_caret(at, true));
                }
            }
        }
    }

    fn mouse_up(&mut self, _event: &MouseUpEvent, _window: &mut Window, cx: &mut Context<Self>) {
        if !self.smart.is_empty() {
            self.smart.clear();
            cx.notify();
        }
        if matches!(self.drag, Drag::Move { .. } | Drag::Resize { .. } | Drag::Rotate { .. } | Drag::Text) {
            self.drag = Drag::None;
        }
        if self.state().read(cx).painter.is_some() && self.state().read(cx).editing.as_ref().is_some_and(|e| e.has_selection()) {
            self.state().edit(cx, |s| s.paint_text_selection());
        }
        if let Drag::Marquee { start, now } = std::mem::replace(&mut self.drag, Drag::None) {
            let (l, r) = (start.0.min(now.0), start.0.max(now.0));
            let (t, b) = (start.1.min(now.1), start.1.max(now.1));
            if (r - l) * self.frame.scale > 3.0 {
                let inside: Vec<u32> = self
                    .placed()
                    .iter()
                    .filter(|p| {
                        let (x, y) = (p.xfrm.off.x.0 as f64, p.xfrm.off.y.0 as f64);
                        x >= l && y >= t && x + p.xfrm.ext.cx.0 as f64 <= r && y + p.xfrm.ext.cy.0 as f64 <= b
                    })
                    .map(|p| p.id)
                    .collect();
                self.state().edit(cx, |s| {
                    for id in inside {
                        if !s.selected.contains(&id) {
                            s.selected.push(id);
                        }
                    }
                });
            }
            cx.notify();
        }
    }

    fn scroll_wheel(&mut self, event: &ScrollEvent, _window: &mut Window, cx: &mut Context<Self>) {
        let delta = event.delta.pixel_delta(px(20.0));
        if event.modifiers.control || event.modifiers.platform {
            let up = f32::from(delta.y) > 0.0;
            self.state().edit(cx, |s| if up { s.zoom_in() } else { s.zoom_out() });
            return;
        }
        let zoomed = self.state().read(cx).zoom.is_some();
        if !zoomed {
            // Fitted, the wheel turns the slides, as PowerPoint's does.
            let dy = f32::from(delta.y);
            if dy.abs() > 0.5 {
                self.state().edit(cx, |s| s.step_slide(if dy < 0.0 { 1 } else { -1 }));
            }
            return;
        }
        self.scroll.0 -= f32::from(delta.x);
        self.scroll.1 -= f32::from(delta.y);
        cx.notify();
    }

    // ---- text geometry ------------------------------------------------------------

    /// The text of a shape as laid out, and where it starts on the slide.
    fn laid(&self, id: u32, cx: &gpui::App) -> Option<(Laid, f64, f64)> {
        let s = self.state().read(cx);
        adk_render::svg::shape_text(&s.pres, s.slide, id)
    }

    fn in_text(&self, id: u32, x: f64, y: f64, cx: &gpui::App) -> bool {
        // An empty shape's text is wherever it will go: anywhere in it.
        if self.state().read(cx).current().and_then(|sl| sl.shape(id)).is_some_and(|sh| sh.text().is_none_or(adk_core::text::TextBody::is_blank)) {
            return true;
        }
        let Some((laid, x0, y0)) = self.laid(id, cx) else { return false };
        let top = y0 + laid.offset;
        y >= top && y <= top + laid.height.max(1.0) && x >= x0
    }

    /// The text position nearest a point on the slide.
    fn text_hit(&self, id: u32, x: f64, y: f64, cx: &gpui::App) -> Option<usize> {
        let (laid, x0, y0) = self.laid(id, cx)?;
        let (p, off) = hit(&laid, x - x0, y - y0);
        let s = self.state().read(cx);
        let body = s.current()?.shape(id)?.text()?;
        Some(adk_core::typing::position(body, p, off))
    }

    // ---- the keyboard ---------------------------------------------------------------

    fn key_down(&mut self, event: &KeyDownEvent, _window: &mut Window, cx: &mut Context<Self>) {
        if self.cell.is_some() {
            return;
        }
        let keys = &event.keystroke;
        let m = keys.modifiers;
        let command = m.control || m.platform;
        let state = self.state().clone();
        let editing = state.read(cx).editing.clone();
        let handled = match editing {
            Some(e) => self.typing_key(&e, keys.key.as_str(), keys.key_char.as_deref(), m.shift, command, m.alt, cx),
            None => self.object_key(keys.key.as_str(), keys.key_char.as_deref(), m.shift, command, m.alt, cx),
        };
        if handled {
            cx.stop_propagation();
            cx.notify();
        }
    }

    /// A key while typing. True when it was used.
    #[allow(clippy::too_many_arguments)]
    fn typing_key(
        &mut self,
        e: &crate::state::TextEdit,
        key: &str,
        typed: Option<&str>,
        shift: bool,
        command: bool,
        alt: bool,
        cx: &mut Context<Self>,
    ) -> bool {
        let state = self.state().clone();
        let body_len = |cx: &gpui::App| {
            let s = state.read(cx);
            s.current().and_then(|sl| sl.shape(e.shape)).and_then(Shape::text).map(adk_core::typing::len).unwrap_or(0)
        };
        match key {
            "escape" => {
                state.edit(cx, |s| {
                    let id = e.shape;
                    s.commit_typing();
                    if s.current().is_some_and(|sl| sl.shape(id).is_some()) {
                        s.selected = vec![id];
                    }
                });
                true
            }
            "enter" if !command && !alt => {
                state.edit(cx, |s| s.type_text(if shift { "\u{b}" } else { "\n" }));
                true
            }
            "backspace" => {
                state.edit(cx, |s| s.delete_text(false, command));
                true
            }
            "delete" => {
                state.edit(cx, |s| s.delete_text(true, command));
                true
            }
            "tab" if !command => {
                // Tab and Shift+Tab move a paragraph a level in or out.
                state.edit(cx, |s| s.step_level(if shift { -1 } else { 1 }));
                true
            }
            "left" | "right" => {
                let forward = key == "right";
                state.edit(cx, |s| {
                    let Some(e) = s.editing.clone() else { return };
                    let body = s.current().and_then(|sl| sl.shape(e.shape)).and_then(Shape::text).cloned().unwrap_or_default();
                    let to = if e.has_selection() && !shift {
                        if forward { e.range().1 } else { e.range().0 }
                    } else if command {
                        if forward { adk_core::typing::word_right(&body, e.caret) } else { adk_core::typing::word_left(&body, e.caret) }
                    } else if forward {
                        e.caret + 1
                    } else {
                        e.caret.saturating_sub(1)
                    };
                    s.move_caret(to, shift);
                    if let Some(e) = s.editing.as_mut() {
                        e.goal_x = None;
                    }
                });
                true
            }
            "home" | "end" => {
                let end = key == "end";
                let to = if command {
                    Some(if end { body_len(cx) } else { 0 })
                } else {
                    self.line_edge(e, end, cx)
                };
                if let Some(to) = to {
                    state.edit(cx, |s| s.move_caret(to, shift));
                }
                true
            }
            "up" | "down" => {
                if let Some((to, goal)) = self.vertical(e, key == "down", cx) {
                    state.edit(cx, |s| {
                        s.move_caret(to, shift);
                        if let Some(e) = s.editing.as_mut() {
                            e.goal_x = Some(goal);
                        }
                    });
                }
                true
            }
            _ => {
                if command || alt {
                    return false;
                }
                match typed {
                    Some(text) if !text.is_empty() && !text.chars().any(char::is_control) => {
                        let text = text.to_string();
                        state.edit(cx, |s| s.type_text(&text));
                        true
                    }
                    _ => false,
                }
            }
        }
    }

    /// A key with shapes selected and nothing being typed.
    fn object_key(&mut self, key: &str, typed: Option<&str>, shift: bool, command: bool, alt: bool, cx: &mut Context<Self>) -> bool {
        let state = self.state().clone();
        let selected = state.read(cx).selected.clone();
        // A step is a tenth of an inch, or a pixel's worth with Ctrl.
        let step = if command { (EMU_PER_PX / self.frame.scale.max(1e-9) * self.frame.scale).max(9525.0) as i64 } else { 91_440 };
        match key {
            "escape" => {
                if selected.is_empty() {
                    return false;
                }
                state.edit(cx, |s| s.deselect());
                true
            }
            "left" | "right" | "up" | "down" if !selected.is_empty() && !alt => {
                let (dx, dy) = match key {
                    "left" => (-step, 0),
                    "right" => (step, 0),
                    "up" => (0, -step),
                    _ => (0, step),
                };
                state.edit(cx, |s| s.nudge(dx, dy));
                true
            }
            "up" | "left" if selected.is_empty() => {
                state.edit(cx, |s| s.step_slide(-1));
                true
            }
            "down" | "right" if selected.is_empty() => {
                state.edit(cx, |s| s.step_slide(1));
                true
            }
            "home" if selected.is_empty() => {
                state.edit(cx, |s| s.go_to_slide(0));
                true
            }
            "end" if selected.is_empty() => {
                state.edit(cx, |s| {
                    let last = s.pres.slides.len() - 1;
                    s.go_to_slide(last)
                });
                true
            }
            "tab" => {
                // Tab walks through the slide's shapes.
                let ids: Vec<u32> = self.placed().iter().map(|p| p.id).collect();
                if ids.is_empty() {
                    return true;
                }
                let at = selected.first().and_then(|id| ids.iter().position(|i| i == id));
                let next = match at {
                    Some(i) if shift => ids[(i + ids.len() - 1) % ids.len()],
                    Some(i) => ids[(i + 1) % ids.len()],
                    None => ids[0],
                };
                state.edit(cx, |s| s.select(next, false));
                true
            }
            "enter" | "f2" if selected.len() == 1 => {
                let id = selected[0];
                state.edit(cx, |s| s.start_typing(id, None));
                true
            }
            "backspace" if !selected.is_empty() => {
                state.edit(cx, |s| s.delete_selected());
                true
            }
            _ => {
                if command || alt || selected.len() != 1 {
                    return false;
                }
                // Typing with a shape selected replaces its text.
                match typed {
                    Some(text) if !text.is_empty() && !text.chars().any(char::is_control) => {
                        let id = selected[0];
                        let text = text.to_string();
                        state.edit(cx, |s| {
                            s.start_typing(id, None);
                            if s.editing.is_some() {
                                s.select_all();
                                s.type_text(&text);
                            }
                        });
                        true
                    }
                    _ => false,
                }
            }
        }
    }

    /// The start or end of the caret's line.
    fn line_edge(&self, e: &crate::state::TextEdit, end: bool, cx: &gpui::App) -> Option<usize> {
        let (laid, _, _) = self.laid(e.shape, cx)?;
        let s = self.state().read(cx);
        let body = s.current()?.shape(e.shape)?.text()?;
        let (p, off) = adk_core::typing::locate(body, e.caret);
        let (_, _, _, li) = caret_at(&laid, p, off)?;
        let (a, b) = line_range(&laid.lines[li]).unwrap_or((off, off));
        Some(adk_core::typing::position(body, p, if end { b } else { a }))
    }

    /// The position a line up or down, keeping to the column the caret
    /// started in.
    fn vertical(&self, e: &crate::state::TextEdit, down: bool, cx: &gpui::App) -> Option<(usize, f64)> {
        let (laid, _, _) = self.laid(e.shape, cx)?;
        let s = self.state().read(cx);
        let body = s.current()?.shape(e.shape)?.text()?;
        let (p, off) = adk_core::typing::locate(body, e.caret);
        let (x, _, _, li) = caret_at(&laid, p, off)?;
        let goal = e.goal_x.unwrap_or(x);
        let target = if down { li + 1 } else { li.checked_sub(1)? };
        let Some(line) = laid.lines.get(target) else {
            // Past the last line is the end; above the first, the start.
            return Some((if down { adk_core::typing::len(body) } else { 0 }, goal));
        };
        let y = line.top + laid.offset + line.height / 2.0;
        let (p, off) = hit(&laid, goal, y);
        Some((adk_core::typing::position(body, p, off), goal))
    }
}

/// A handle under the pointer.
enum HandleHit {
    Resize(u32, (i8, i8), Xfrm),
    Rotate(u32, Xfrm),
}

/// The eight sizing handles, as (x, y) sides.
const HANDLES: [(i8, i8); 8] = [(-1, -1), (0, -1), (1, -1), (1, 0), (1, 1), (0, 1), (-1, 1), (-1, 0)];

/// How far above the top the rotation handle sits, in pixels.
const ROTATE_OFFSET: f32 = 22.0;

fn is_picture(s: &AppState, id: u32) -> bool {
    s.current().and_then(|sl| sl.shape(id)).is_some_and(|sh| matches!(sh, Shape::Pic(_)))
}

/// A box after its `handle` was dragged by `dx`, `dy` EMU. `keep` holds the
/// proportions, as a corner of a picture does.
pub fn resized(o: &Xfrm, handle: (i8, i8), dx: f64, dy: f64, keep: bool) -> Xfrm {
    let (mut l, mut t) = (o.off.x.0 as f64, o.off.y.0 as f64);
    let (mut r, mut b) = (l + o.ext.cx.0 as f64, t + o.ext.cy.0 as f64);
    match handle.0 {
        -1 => l += dx,
        1 => r += dx,
        _ => {}
    }
    match handle.1 {
        -1 => t += dy,
        1 => b += dy,
        _ => {}
    }
    if keep && o.ext.cx.0 > 0 && o.ext.cy.0 > 0 {
        let ratio = o.ext.cy.0 as f64 / o.ext.cx.0 as f64;
        let w = (r - l).abs();
        let h = w * ratio;
        if handle.1 == -1 {
            t = b - h;
        } else {
            b = t + h;
        }
    }
    let min = 9525.0;
    let (l2, r2) = (l.min(r), l.max(r).max(l.min(r) + min));
    let (t2, b2) = (t.min(b), t.max(b).max(t.min(b) + min));
    let mut n = *o;
    n.off.x.0 = l2.round() as i64;
    n.off.y.0 = t2.round() as i64;
    n.ext.cx.0 = (r2 - l2).round() as i64;
    n.ext.cy.0 = (b2 - t2).round() as i64;
    n
}

// ---- text geometry, on the renderer's layout --------------------------------------

/// The characters a line holds, as offsets in its paragraph.
pub fn line_range(line: &Line) -> Option<(usize, usize)> {
    let pieces: Vec<_> = line.pieces.iter().filter(|p| p.range.0 != usize::MAX).collect();
    let a = pieces.iter().map(|p| p.range.0).min()?;
    let b = pieces.iter().map(|p| p.range.1).max()?;
    Some((a, b))
}

/// Where in a line an offset falls, across from the text's left edge.
pub fn x_in_line(line: &Line, offset: usize) -> f64 {
    let pieces: Vec<_> = line.pieces.iter().filter(|p| p.range.0 != usize::MAX).collect();
    for p in &pieces {
        if offset >= p.range.0 && offset <= p.range.1 {
            let before: String = p.text.chars().take(offset - p.range.0).collect();
            return p.x + adk_render::fonts::metrics(&p.family, p.bold, p.italic).width(&before, p.size);
        }
    }
    match (pieces.first(), pieces.last()) {
        (Some(first), _) if offset < first.range.0 => first.x,
        (_, Some(last)) => last.x + last.width,
        _ => line.pieces.last().map_or(0.0, |p| p.x + p.width),
    }
}

/// The caret for paragraph `p`, offset `off`: (x, top, height, line index).
/// At the join of two wrapped lines the caret goes to the start of the
/// second, as it does in PowerPoint.
pub fn caret_at(laid: &Laid, p: usize, off: usize) -> Option<(f64, f64, f64, usize)> {
    let lines: Vec<usize> = laid.lines.iter().enumerate().filter(|(_, l)| l.paragraph == p).map(|(i, _)| i).collect();
    let last = *lines.last()?;
    for &i in &lines {
        let line = &laid.lines[i];
        let range = line_range(line);
        let fits = match range {
            Some((_, b)) => off < b || i == last,
            None => true,
        };
        // A line that ends at a forced break holds its end too.
        let next_starts_later = laid.lines.get(i + 1).filter(|n| n.paragraph == p).and_then(line_range).is_some_and(|(a, _)| a > off);
        if fits || next_starts_later {
            return Some((x_in_line(line, off), line.top + laid.offset, line.height, i));
        }
    }
    let line = &laid.lines[last];
    Some((x_in_line(line, off), line.top + laid.offset, line.height, last))
}

/// The paragraph and offset nearest a point, relative to the text's top left.
pub fn hit(laid: &Laid, x: f64, y: f64) -> (usize, usize) {
    if laid.lines.is_empty() {
        return (0, 0);
    }
    let index = laid
        .lines
        .iter()
        .position(|l| y < l.top + laid.offset + l.height)
        .unwrap_or(laid.lines.len() - 1);
    let line = &laid.lines[index];
    let Some((a, b)) = line_range(line) else {
        // An empty line: its paragraph's start, or after the break before.
        let prev_end = laid.lines[..index].iter().rev().take_while(|l| l.paragraph == line.paragraph).find_map(line_range).map_or(0, |r| r.1 + 1);
        return (line.paragraph, prev_end);
    };
    let mut best = (a, f64::MAX);
    for off in a..=b {
        let d = (x_in_line(line, off) - x).abs();
        if d < best.1 {
            best = (off, d);
        }
    }
    (line.paragraph, best.0)
}

impl Render for Canvas {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        for image in self.retired.drain(..) {
            let _ = window.drop_image(image);
        }
        let c = *cx.colours();
        let (c_paper, c_accent) = (c.paper, c.accent);
        let bounds = self.bounds.get();
        let (aw, ah) = (f32::from(bounds.size.width).max(200.0), f32::from(bounds.size.height).max(150.0));

        let (key, sw_emu, sh_emu, zoom, selected, editing) = {
            let s = self.state().read(cx);
            (
                (s.generation, s.slide, 0u32, crate::pictures::design_key(&s.pres), s.blank_typing()),
                s.pres.slide_size.cx.0.max(1) as f64,
                s.pres.slide_size.cy.0.max(1) as f64,
                s.zoom,
                s.selected.clone(),
                s.editing.clone(),
            )
        };
        let fit = ((f64::from(aw - 2.0 * MARGIN)) / sw_emu).min(f64::from(ah - 2.0 * MARGIN) / sh_emu).max(1e-6);
        let fitted_zoom = (fit * EMU_PER_PX * 100.0).round().clamp(1.0, 1000.0) as u16;
        if self.state().read(cx).fitted_zoom != fitted_zoom {
            let state = self.state().clone();
            cx.defer(move |cx| state.update(cx, |s, _| s.fitted_zoom = fitted_zoom));
        }
        let scale = zoom.map_or(fit, |z| f64::from(z) / 100.0 / EMU_PER_PX);
        let (pw, ph) = ((sw_emu * scale) as f32, (sh_emu * scale) as f32);
        // Centred while it fits, scrolled when it does not.
        let max_scroll = ((pw + 2.0 * MARGIN - aw).max(0.0), (ph + 2.0 * MARGIN - ah).max(0.0));
        if zoom.is_none() {
            self.scroll = (0.0, 0.0);
        }
        self.scroll = (self.scroll.0.clamp(0.0, max_scroll.0), self.scroll.1.clamp(0.0, max_scroll.1));
        let ox = if pw + 2.0 * MARGIN <= aw { (aw - pw) / 2.0 } else { MARGIN - self.scroll.0 };
        let oy = if ph + 2.0 * MARGIN <= ah { (ah - ph) / 2.0 } else { MARGIN - self.scroll.1 };
        self.frame = Frame { view: (f32::from(bounds.origin.x), f32::from(bounds.origin.y)), origin: (ox, oy), scale };

        // The slide, drawn again only when it or its size changed.
        let device = (f64::from(pw) * f64::from(window.scale_factor())).round() as u32;
        let key = (key.0, key.1, device, key.3, key.4);
        if self.rendered.as_ref().is_none_or(|r| r.key != key) && device > 0 {
            let drawn = {
                let s = self.state().read(cx);
                crate::pictures::slide_typing(&s.pres, s.slide, f64::from(device), s.blank_typing())
            };
            if let Some((image, placed)) = drawn
                && let Some(old) = self.rendered.replace(Rendered { key, image, placed })
            {
                self.retired.push(old.image);
            }
        }

        let cell = self.bounds.clone();
        let mut root = div()
            .id("canvas")
            .key_context("Canvas")
            .track_focus(&self.shared.canvas_focus)
            .relative()
            .flex_1()
            .min_h_0()
            .min_w_0()
            .size_full()
            .overflow_hidden()
            .bg(c.surface_3)
            .cursor(match self.drag {
                Drag::Move { .. } => CursorStyle::ClosedHand,
                Drag::Text => CursorStyle::IBeam,
                _ => CursorStyle::Arrow,
            })
            .on_key_down(cx.listener(Self::key_down))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::mouse_down))
            .on_mouse_down(MouseButton::Right, cx.listener(Self::right_down))
            .on_mouse_move(cx.listener(Self::mouse_move))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::mouse_up))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::mouse_up))
            .on_scroll(cx.listener(Self::scroll_wheel))
            .child(canvas(move |b, _, _| cell.set(b), |_, _, _, _| {}).absolute().size_full());
        // While typing in a shape, the platform's input method talks to this
        // view: composition shows in the text, and its window sits by it.
        if self.state().read(cx).editing.is_some() {
            let focus = self.shared.canvas_focus.clone();
            let me = cx.entity();
            root = root.child(
                canvas(|_, _, _| {}, move |bounds, _, window, cx| {
                    window.handle_input(&focus, gpui::ElementInputHandler::new(bounds, me.clone()), cx);
                })
                .absolute()
                .size_full(),
            );
        }

        if let Some(r) = &self.rendered {
            root = root.child(
                div()
                    .absolute()
                    .left(px(ox))
                    .top(px(oy))
                    .w(px(pw))
                    .h(px(ph))
                    .shadow_md()
                    .child(img(r.image.clone()).w(px(pw)).h(px(ph))),
            );
        }

        let frame = self.frame;
        let (show_grid, show_guides, show_ruler) = {
            let s = self.state().read(cx);
            (s.prefs.show_grid, s.prefs.show_guides, s.prefs.show_ruler)
        };
        if show_grid {
            // Lines every grid step, thinned out so they stay at least 8 px apart.
            let mut step = GRID;
            while step * scale < 8.0 {
                step *= 2.0;
            }
            let mut x = step;
            while x < sw_emu {
                let (l, _) = frame.to_view(x, 0.0);
                root = root.child(div().absolute().left(px(l)).top(px(oy)).w(px(1.0)).h(px(ph)).bg(c.ink_faint).opacity(0.5));
                x += step;
            }
            let mut y = step;
            while y < sh_emu {
                let (_, t) = frame.to_view(0.0, y);
                root = root.child(div().absolute().left(px(ox)).top(px(t)).w(px(pw)).h(px(1.0)).bg(c.ink_faint).opacity(0.5));
                y += step;
            }
        }
        if show_guides {
            let (l, t) = frame.to_view(sw_emu / 2.0, sh_emu / 2.0);
            root = root
                .child(div().absolute().left(px(l)).top(px(oy)).w(px(1.0)).h(px(ph)).border_l_1().border_dashed().border_color(c.ink_soft))
                .child(div().absolute().left(px(ox)).top(px(t)).w(px(pw)).h(px(1.0)).border_t_1().border_dashed().border_color(c.ink_soft));
        }
        for (vertical, at) in &self.smart {
            if *vertical {
                let (l, _) = frame.to_view(*at, 0.0);
                root = root.child(div().absolute().left(px(l)).top(px(oy)).w(px(1.0)).h(px(ph)).bg(c.accent));
            } else {
                let (_, t) = frame.to_view(0.0, *at);
                root = root.child(div().absolute().left(px(ox)).top(px(t)).w(px(pw)).h(px(1.0)).bg(c.accent));
            }
        }
        if show_ruler {
            // Inches from the slide's centre, as PowerPoint's ruler counts.
            let bar = 18.0;
            root = root
                .child(div().absolute().left_0().top_0().w_full().h(px(bar)).bg(c.surface_2).border_b_1().border_color(c.line))
                .child(div().absolute().left_0().top_0().h_full().w(px(bar)).bg(c.surface_2).border_r_1().border_color(c.line));
            let half_inch = 457_200.0;
            let mut i = -((sw_emu / 2.0 / half_inch).floor() as i64);
            while (i as f64) * half_inch <= sw_emu / 2.0 {
                let (l, _) = frame.to_view(sw_emu / 2.0 + i as f64 * half_inch, 0.0);
                let whole = i % 2 == 0;
                root = root.child(div().absolute().left(px(l)).top(px(if whole { 6.0 } else { 11.0 })).w(px(1.0)).h(px(if whole { 12.0 } else { 7.0 })).bg(c.ink_soft));
                if whole && i != 0 {
                    root = root.child(div().absolute().left(px(l + 2.0)).top(px(1.0)).text_size(px(9.0)).text_color(c.ink_soft).child((i.abs() / 2).to_string()));
                }
                i += 1;
            }
            let mut j = -((sh_emu / 2.0 / half_inch).floor() as i64);
            while (j as f64) * half_inch <= sh_emu / 2.0 {
                let (_, t) = frame.to_view(0.0, sh_emu / 2.0 + j as f64 * half_inch);
                let whole = j % 2 == 0;
                root = root.child(div().absolute().top(px(t)).left(px(if whole { 6.0 } else { 11.0 })).h(px(1.0)).w(px(if whole { 12.0 } else { 7.0 })).bg(c.ink_soft));
                if whole && j != 0 {
                    root = root.child(div().absolute().top(px(t + 1.0)).left(px(1.0)).text_size(px(9.0)).text_color(c.ink_soft).child((j.abs() / 2).to_string()));
                }
                j += 1;
            }
        }

        // The selection.
        let rect = |x: f64, y: f64, w: f64, h: f64| {
            let (l, t) = frame.to_view(x, y);
            (l, t, (w * frame.scale) as f32, (h * frame.scale) as f32)
        };
        for id in &selected {
            let Some(b) = self.placed_box(*id) else { continue };
            let (l, t, w, h) = rect(b.off.x.0 as f64, b.off.y.0 as f64, b.ext.cx.0 as f64, b.ext.cy.0 as f64);
            let typing_here = editing.as_ref().is_some_and(|e| e.shape == *id);
            root = root.child(
                div()
                    .absolute()
                    .left(px(l - 1.0))
                    .top(px(t - 1.0))
                    .w(px(w + 2.0))
                    .h(px(h + 2.0))
                    .border_1()
                    .when(typing_here, |d| d.border_dashed())
                    .border_color(c.accent),
            );
            if selected.len() == 1 && !typing_here {
                for (hx, hy) in HANDLES {
                    let x = match hx {
                        -1 => l,
                        0 => l + w / 2.0,
                        _ => l + w,
                    };
                    let y = match hy {
                        -1 => t,
                        0 => t + h / 2.0,
                        _ => t + h,
                    };
                    root = root.child(
                        div()
                            .absolute()
                            .left(px(x - 4.0))
                            .top(px(y - 4.0))
                            .size(px(8.0))
                            .bg(c.paper)
                            .border_1()
                            .border_color(c.accent)
                            .rounded(px(if hx != 0 && hy != 0 { 4.0 } else { 1.0 })),
                    );
                }
                root = root
                    .child(div().absolute().left(px(l + w / 2.0)).top(px(t - ROTATE_OFFSET)).w(px(1.0)).h(px(ROTATE_OFFSET)).bg(c.accent))
                    .child(
                        div()
                            .absolute()
                            .left(px(l + w / 2.0 - 5.0))
                            .top(px(t - ROTATE_OFFSET - 5.0))
                            .size(px(10.0))
                            .rounded(px(5.0))
                            .bg(c.paper)
                            .border_1()
                            .border_color(c.accent),
                    );
            }
        }

        // The caret and the selected text.
        if let Some(e) = &editing {
            let s = self.state().read(cx);
            if let (Some((laid, x0, y0)), Some(body)) =
                (adk_render::svg::shape_text(&s.pres, s.slide, e.shape), s.current().and_then(|sl| sl.shape(e.shape)).and_then(Shape::text))
            {
                if e.has_selection() {
                    let (a, b) = e.range();
                    for line in &laid.lines {
                        let Some((la, lb)) = line_range(line) else { continue };
                        let start = adk_core::typing::position(body, line.paragraph, la);
                        let end = adk_core::typing::position(body, line.paragraph, lb);
                        let (sa, sb) = (a.max(start), b.min(end));
                        if sa >= sb && !(a <= start && b > end) {
                            continue;
                        }
                        let xa = x_in_line(line, sa.saturating_sub(start) + la);
                        let xb = if b > end { x_in_line(line, lb) + line.height * 0.25 } else { x_in_line(line, sb - start + la) };
                        let (l, t, w, h) = rect(x0 + xa, y0 + line.top + laid.offset, xb - xa, line.height);
                        root = root.child(div().absolute().left(px(l)).top(px(t)).w(px(w.max(1.0))).h(px(h)).bg(c.selection).opacity(0.55));
                    }
                }
                let (p, off) = adk_core::typing::locate(body, e.caret);
                if let Some((x, top, h, _)) = caret_at(&laid, p, off) {
                    let (l, t, _, hh) = rect(x0 + x, y0 + top, 0.0, h);
                    root = root.child(div().absolute().left(px(l)).top(px(t)).w(px(1.5)).h(px(hh.max(8.0))).bg(c.ink));
                }
            }
        }

        // Misspelled words: a red line under each, in every text on the slide.
        {
            let s = self.state().read(cx);
            let ids: Vec<u32> = self.placed().iter().map(|p| p.id).collect();
            for id in ids {
                let words = s.misspellings(id);
                if words.is_empty() {
                    continue;
                }
                let (Some((laid, x0, y0)), Some(body)) =
                    (adk_render::svg::shape_text(&s.pres, s.slide, id), s.current().and_then(|sl| sl.shape(id)).and_then(Shape::text))
                else {
                    continue;
                };
                for (a, b, _) in words {
                    for line in &laid.lines {
                        let Some((la, lb)) = line_range(line) else { continue };
                        let start = adk_core::typing::position(body, line.paragraph, la);
                        let end = adk_core::typing::position(body, line.paragraph, lb);
                        let (sa, sb) = (a.max(start), b.min(end));
                        if sa >= sb {
                            continue;
                        }
                        let xa = x_in_line(line, sa - start + la);
                        let xb = x_in_line(line, sb - start + la);
                        let (l, t, w, h) = rect(x0 + xa, y0 + line.top + laid.offset, xb - xa, line.height);
                        root = root.child(
                            div().absolute().left(px(l)).top(px(t + h - 2.0)).w(px(w.max(2.0))).h(px(2.0)).border_b_2().border_dashed().border_color(gpui::red()),
                        );
                    }
                }
            }
        }

        // Comment markers, while the comments pane shows.
        let (show_comments, comments) = {
            let s = self.state().read(cx);
            (s.show_comments, if s.show_comments { s.comments() } else { Vec::new() })
        };
        if show_comments {
            for (i, cm) in comments.iter().enumerate() {
                let (l, t) = frame.to_view(cm.x as f64, cm.y as f64);
                let state = self.state().clone();
                root = root.child(
                    div()
                        .id(("comment-marker", i))
                        .absolute()
                        .left(px(l))
                        .top(px(t))
                        .px(px(4.0))
                        .py(px(1.0))
                        .rounded(px(3.0))
                        .bg(c.accent)
                        .text_color(c.on_accent)
                        .text_size(px(10.0))
                        .child(if cm.initials.is_empty() { (i + 1).to_string() } else { cm.initials.clone() })
                        .tooltip(alterion_shell::controls::Tooltip::text(format!("{}: {}", cm.author, cm.text)))
                        .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                            cx.stop_propagation();
                            state.edit(cx, |s| s.dialog = Some(crate::state::Dialog::Comment(Some(i))));
                        }),
                );
            }
        }

        // The order animated shapes play in, beside each, on the Animations tab.
        let (animations_tab, effects) = {
            let s = self.state().read(cx);
            (s.tab == crate::state::RibbonTab::Animations, s.animations())
        };
        if animations_tab && !effects.is_empty() {
            let (times, _) = adk_core::timing::schedule(&effects);
            let mut shown: Vec<(u32, Vec<usize>)> = Vec::new();
            for (e, t) in effects.iter().zip(&times) {
                match shown.iter_mut().find(|(id, _)| *id == e.shape) {
                    Some((_, clicks)) => {
                        if !clicks.contains(&t.click) {
                            clicks.push(t.click)
                        }
                    }
                    None => shown.push((e.shape, vec![t.click])),
                }
            }
            for (id, clicks) in shown {
                let Some(b) = self.placed_box(id) else { continue };
                let (l, t) = frame.to_view(b.off.x.0 as f64, b.off.y.0 as f64);
                let label = clicks.iter().map(|c| c.to_string()).collect::<Vec<_>>().join(",");
                root = root.child(
                    div().absolute().left(px(l - 18.0)).top(px(t)).px(px(3.0)).bg(c.surface_4).border_1().border_color(c.line).text_size(px(10.0)).child(label),
                );
            }
        }

        if let Some(c) = &self.cell
            && let Some((_, b)) = self.state().read(cx).table_cell(c.shape, c.row, c.col)
        {
            let (l, t) = frame.to_view(b.off.x.0 as f64, b.off.y.0 as f64);
            let (w, h) = ((b.ext.cx.0 as f64 * frame.scale) as f32, (b.ext.cy.0 as f64 * frame.scale) as f32);
            root = root.child(
                div()
                    .absolute()
                    .left(px(l))
                    .top(px(t))
                    .w(px(w.max(60.0)))
                    .min_h(px(h.max(24.0)))
                    .bg(c_paper)
                    .border_2()
                    .border_color(c_accent)
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_key_down(|_, _, cx| cx.stop_propagation())
                    .child(c.input.clone()),
            );
        }
        if let Drag::Marquee { start, now } = self.drag {
            let (l, t, w, h) = rect(start.0.min(now.0), start.1.min(now.1), (start.0 - now.0).abs(), (start.1 - now.1).abs());
            root = root.child(div().absolute().left(px(l)).top(px(t)).w(px(w)).h(px(h)).border_1().border_color(c.accent).bg(c.accent_dim).opacity(0.6));
        }
        root
    }
}

/// The grid objects snap to: one twelfth of an inch, PowerPoint's default.
const GRID: f64 = 76_200.0;

/// Where a move snaps to: the x and y it lands on, and the guide lines to
/// show (vertical or not, at what position).
type Snapped = (f64, f64, Vec<(bool, f64)>);

/// Snap a box being moved (x, y, w, h, EMU) to the edges and centres of the
/// other shapes and the slide (smart guides), else to the grid. Gives the
/// adjustment in x and y and the guide lines to show (vertical, at).
fn snap_move(b: (f64, f64, f64, f64), others: &[(f64, f64, f64, f64)], slide: (f64, f64), tolerance: f64, grid: Option<f64>) -> Option<Snapped> {
    let mut xs: Vec<f64> = vec![0.0, slide.0 / 2.0, slide.0];
    let mut ys: Vec<f64> = vec![0.0, slide.1 / 2.0, slide.1];
    for o in others {
        xs.extend([o.0, o.0 + o.2 / 2.0, o.0 + o.2]);
        ys.extend([o.1, o.1 + o.3 / 2.0, o.1 + o.3]);
    }
    let best = |mine: [f64; 3], targets: &[f64]| {
        let mut found: Option<(f64, f64)> = None;
        for m in mine {
            for t in targets {
                let d = t - m;
                if d.abs() <= tolerance && found.is_none_or(|(fd, _)| d.abs() < fd.abs()) {
                    found = Some((d, *t));
                }
            }
        }
        found
    };
    let fx = best([b.0, b.0 + b.2 / 2.0, b.0 + b.2], &xs);
    let fy = best([b.1, b.1 + b.3 / 2.0, b.1 + b.3], &ys);
    let to_grid = |v: f64| grid.map_or(0.0, |g| (v / g).round() * g - v);
    let mut lines = Vec::new();
    let ax = match fx {
        Some((d, at)) => {
            lines.push((true, at));
            d
        }
        None => to_grid(b.0),
    };
    let ay = match fy {
        Some((d, at)) => {
            lines.push((false, at));
            d
        }
        None => to_grid(b.1),
    };
    Some((ax, ay, lines))
}

// ---------------------------------------------------------------- input method

impl Canvas {
    /// The text being typed in, flattened as the caret counts it.
    fn typing_text(&self, cx: &gpui::App) -> Option<String> {
        let s = self.state().read(cx);
        let e = s.editing.as_ref()?;
        Some(s.current()?.shape(e.shape)?.text()?.plain_text())
    }

    /// Select characters `a` to `b` of the text being typed in.
    fn select_chars(&self, a: usize, b: usize, cx: &mut Context<Self>) {
        self.state().edit(cx, |s| {
            s.move_caret(a, false);
            s.move_caret(b, true);
        });
    }
}

fn utf16_to_char(text: &str, utf16: usize) -> usize {
    let mut units = 0;
    for (i, c) in text.chars().enumerate() {
        if units >= utf16 {
            return i;
        }
        units += c.len_utf16();
    }
    text.chars().count()
}

fn char_to_utf16(text: &str, at: usize) -> usize {
    text.chars().take(at).map(char::len_utf16).sum()
}

impl gpui::EntityInputHandler for Canvas {
    fn text_for_range(&mut self, range: std::ops::Range<usize>, actual: &mut Option<std::ops::Range<usize>>, _: &mut Window, cx: &mut Context<Self>) -> Option<String> {
        let text = self.typing_text(cx)?;
        let (a, b) = (utf16_to_char(&text, range.start), utf16_to_char(&text, range.end));
        actual.replace(char_to_utf16(&text, a)..char_to_utf16(&text, b));
        Some(text.chars().skip(a).take(b.saturating_sub(a)).collect())
    }

    fn selected_text_range(&mut self, _: bool, _: &mut Window, cx: &mut Context<Self>) -> Option<gpui::UTF16Selection> {
        let text = self.typing_text(cx)?;
        let e = self.state().read(cx).editing.clone()?;
        let (a, b) = e.range();
        Some(gpui::UTF16Selection { range: char_to_utf16(&text, a)..char_to_utf16(&text, b), reversed: e.caret < e.anchor })
    }

    fn set_selected_text_range(&mut self, range: std::ops::Range<usize>, _: &mut Window, cx: &mut Context<Self>) {
        let Some(text) = self.typing_text(cx) else { return };
        self.select_chars(utf16_to_char(&text, range.start), utf16_to_char(&text, range.end), cx);
    }

    fn text_length_utf16(&mut self, _: &mut Window, cx: &mut Context<Self>) -> Option<usize> {
        Some(self.typing_text(cx)?.encode_utf16().count())
    }

    fn marked_text_range(&self, _: &mut Window, cx: &mut Context<Self>) -> Option<std::ops::Range<usize>> {
        let text = self.typing_text(cx)?;
        self.marked.map(|(a, b)| char_to_utf16(&text, a)..char_to_utf16(&text, b))
    }

    fn unmark_text(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.marked = None;
        cx.notify();
    }

    fn replace_text_in_range(&mut self, range: Option<std::ops::Range<usize>>, new_text: &str, _: &mut Window, cx: &mut Context<Self>) {
        let Some(text) = self.typing_text(cx) else { return };
        if let Some((a, b)) = self.marked.take().or_else(|| range.map(|r| (utf16_to_char(&text, r.start), utf16_to_char(&text, r.end)))) {
            self.select_chars(a, b, cx);
        }
        if new_text.chars().any(|c| c.is_control() && c != '\n') {
            return;
        }
        let new_text = new_text.to_string();
        self.state().edit(cx, |s| s.type_text(&new_text));
        cx.notify();
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range: Option<std::ops::Range<usize>>,
        new_text: &str,
        selected: Option<std::ops::Range<usize>>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(text) = self.typing_text(cx) else { return };
        let span = self.marked.or_else(|| range.map(|r| (utf16_to_char(&text, r.start), utf16_to_char(&text, r.end))));
        if let Some((a, b)) = span {
            self.select_chars(a, b, cx);
        }
        let start = self.state().read(cx).editing.as_ref().map_or(0, |e| e.range().0);
        let new_text = new_text.to_string();
        self.state().edit(cx, |s| s.type_text(&new_text));
        let len = new_text.chars().count();
        self.marked = (len > 0).then_some((start, start + len));
        if let Some(sel) = selected {
            let (a, b) = (utf16_to_char(&new_text, sel.start).min(len), utf16_to_char(&new_text, sel.end).min(len));
            self.select_chars(start + a, start + b, cx);
        }
        cx.notify();
    }

    fn bounds_for_range(&mut self, _: std::ops::Range<usize>, bounds: Bounds<Pixels>, _: &mut Window, cx: &mut Context<Self>) -> Option<Bounds<Pixels>> {
        // The candidate window goes by the shape being typed in.
        let id = self.state().read(cx).editing.as_ref()?.shape;
        let b = self.placed_box(id)?;
        let (l, t) = self.frame.to_view(b.off.x.0 as f64, (b.off.y.0 + b.ext.cy.0) as f64);
        Some(Bounds::new(gpui::point(bounds.origin.x + px(l), bounds.origin.y + px(t)), gpui::size(px(2.0), px(18.0))))
    }

    fn character_index_for_point(&mut self, _: gpui::Point<Pixels>, _: &mut Window, _: &mut Context<Self>) -> Option<usize> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_move_snaps_to_a_neighbour_then_to_the_grid() {
        let other = [(1_000_000.0, 1_000_000.0, 500_000.0, 500_000.0)];
        let (ax, _, lines) = snap_move((1_020_000.0, 3_000_000.0, 200_000.0, 200_000.0), &other, (12_192_000.0, 6_858_000.0), 30_000.0, Some(GRID)).unwrap();
        assert_eq!(ax, -20_000.0);
        assert_eq!(lines, vec![(true, 1_000_000.0)]);
        let (ax, ay, lines) = snap_move((2_000_000.0, 3_000_000.0, 100_000.0, 100_000.0), &[], (12_192_000.0, 6_858_000.0), 1.0, Some(GRID)).unwrap();
        assert!(lines.is_empty());
        assert_eq!(((2_000_000.0 + ax) / GRID).fract(), 0.0);
        assert_eq!(((3_000_000.0 + ay) / GRID).fract(), 0.0);
    }

    #[test]
    fn a_corner_drag_grows_the_box_and_keeps_proportion_when_asked() {
        let o = Xfrm::new(100_000, 100_000, 200_000, 100_000);
        let n = resized(&o, (1, 1), 100_000.0, 0.0, true);
        assert_eq!((n.ext.cx.0, n.ext.cy.0), (300_000, 150_000));
        let n = resized(&o, (-1, 0), 50_000.0, 0.0, false);
        assert_eq!((n.off.x.0, n.ext.cx.0), (150_000, 150_000));
    }

    #[test]
    fn dragging_past_the_far_edge_flips_rather_than_inverting() {
        let o = Xfrm::new(0, 0, 100_000, 100_000);
        let n = resized(&o, (1, 0), -150_000.0, 0.0, false);
        assert!(n.ext.cx.0 > 0);
        assert_eq!(n.off.x.0, -50_000);
    }

    #[test]
    fn the_caret_and_a_click_agree_on_laid_text() {
        let pres = adk_core::templates::blank(&adk_core::theme::BUILT_IN[0]);
        let mut pres = pres;
        let id = pres.slides[0].tree[0].id().unwrap();
        pres.slide_mut(0).unwrap().tree[0].text_or_new().unwrap().set_plain_text("Hello world");
        let (laid, _, _) = adk_render::svg::shape_text(&pres, 0, id).unwrap();
        let (x, top, h, _) = caret_at(&laid, 0, 5).unwrap();
        assert_eq!(hit(&laid, x, top + h / 2.0), (0, 5));
        assert!(x_in_line(&laid.lines[0], 0) < x);
    }

    /// The editor in a window with no screen, its deck's first slide showing.
    #[cfg(not(target_family = "wasm"))]
    fn open_canvas(cx: &mut gpui::TestAppContext) -> (gpui::Entity<Canvas>, &mut gpui::VisualTestContext) {
        cx.update(|cx| cx.set_global(alterion_shell::theme::Theme::new(alterion_shell::theme::Palette::Light)));
        let (canvas, cx) = cx.add_window_view(|window, cx| {
            crate::named();
            let state = cx.new(|_| {
                let mut s = AppState::new();
                s.backstage = None;
                s.greetings.clear();
                s
            });
            let shared = Shared { state, canvas_focus: cx.focus_handle(), notes: cx.new(|cx| TextInput::multi_line("", cx)) };
            Canvas::new(&shared, window, cx)
        });
        // The first frame measures the view; the second draws the slide in it.
        cx.run_until_parked();
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
        (canvas, cx)
    }

    /// The window position of the middle of shape `index` on the slide.
    #[cfg(not(target_family = "wasm"))]
    fn middle_of(canvas: &gpui::Entity<Canvas>, index: usize, cx: &mut gpui::VisualTestContext) -> (u32, gpui::Point<Pixels>) {
        canvas.read_with(cx, |c, _| {
            let p = &c.placed()[index];
            let (x, y) = (p.xfrm.off.x.0 as f64 + p.xfrm.ext.cx.0 as f64 / 2.0, p.xfrm.off.y.0 as f64 + p.xfrm.ext.cy.0 as f64 / 2.0);
            let (l, t) = c.frame.to_view(x, y);
            (p.id, gpui::point(px(l + c.frame.view.0), px(t + c.frame.view.1)))
        })
    }

    #[cfg(not(target_family = "wasm"))]
    fn click(cx: &mut gpui::VisualTestContext, at: gpui::Point<Pixels>, count: usize) {
        cx.simulate_event(gpui::MouseDownEvent { button: MouseButton::Left, position: at, modifiers: Default::default(), click_count: count, first_mouse: false });
        cx.simulate_event(gpui::MouseUpEvent { button: MouseButton::Left, position: at, modifiers: Default::default(), click_count: count });
        cx.run_until_parked();
    }

    #[cfg(not(target_family = "wasm"))]
    fn typed_in(canvas: &gpui::Entity<Canvas>, id: u32, cx: &mut gpui::VisualTestContext) -> String {
        canvas.read_with(cx, |c, cx| {
            let s = c.state().read(cx);
            s.current().and_then(|sl| sl.shape(id)).and_then(Shape::text).map(|b| b.plain_text()).unwrap_or_default()
        })
    }

    #[cfg(not(target_family = "wasm"))]
    #[gpui::test]
    fn a_double_click_in_a_text_box_starts_typing_and_keys_land_in_it(cx: &mut gpui::TestAppContext) {
        let (canvas, cx) = open_canvas(cx);
        assert!(!canvas.read_with(cx, |c, _| c.placed().is_empty()), "the slide was never drawn");
        let (id, at) = middle_of(&canvas, 0, cx);
        click(cx, at, 1);
        click(cx, at, 2);
        let editing = canvas.read_with(cx, |c, cx| c.state().read(cx).editing.as_ref().map(|e| e.shape));
        assert_eq!(editing, Some(id), "a double click did not start typing");
        cx.simulate_keystrokes("H i");
        assert_eq!(typed_in(&canvas, id, cx), "Hi");
    }

    #[cfg(not(target_family = "wasm"))]
    #[gpui::test]
    fn a_second_click_on_a_selected_text_box_starts_typing(cx: &mut gpui::TestAppContext) {
        let (canvas, cx) = open_canvas(cx);
        let (id, at) = middle_of(&canvas, 0, cx);
        click(cx, at, 1);
        // Slower than a double click: two single clicks.
        click(cx, at, 1);
        let editing = canvas.read_with(cx, |c, cx| c.state().read(cx).editing.as_ref().map(|e| e.shape));
        assert_eq!(editing, Some(id));
    }

    #[cfg(not(target_family = "wasm"))]
    #[gpui::test]
    fn typing_with_a_text_box_selected_types_in_it(cx: &mut gpui::TestAppContext) {
        let (canvas, cx) = open_canvas(cx);
        let (id, at) = middle_of(&canvas, 0, cx);
        click(cx, at, 1);
        cx.simulate_keystrokes("o k");
        assert_eq!(typed_in(&canvas, id, cx), "ok");
    }

    #[cfg(not(target_family = "wasm"))]
    #[gpui::test]
    fn an_input_method_types_into_an_empty_text_box(cx: &mut gpui::TestAppContext) {
        // With an input method running (fcitx5, IBus), letters reach the
        // view as committed text through the input handler, not as keys.
        let (canvas, cx) = open_canvas(cx);
        let (id, at) = middle_of(&canvas, 0, cx);
        click(cx, at, 1);
        click(cx, at, 2);
        canvas.update_in(cx, |c, window, cx| gpui::EntityInputHandler::replace_text_in_range(c, None, "Hi", window, cx));
        assert_eq!(typed_in(&canvas, id, cx), "Hi");
    }

    #[test]
    fn an_empty_placeholder_still_has_a_caret() {
        let pres = adk_core::templates::blank(&adk_core::theme::BUILT_IN[0]);
        let id = pres.slides[0].tree[0].id().unwrap();
        let (laid, _, _) = adk_render::svg::shape_text(&pres, 0, id).unwrap();
        assert!(caret_at(&laid, 0, 0).is_some(), "no caret: {} lines, height {}", laid.lines.len(), laid.height);
    }

    /// The slide with "Hello world" typed in its first shape.
    #[cfg(not(target_family = "wasm"))]
    fn with_words(canvas: &gpui::Entity<Canvas>, cx: &mut gpui::VisualTestContext) {
        canvas.update(cx, |c, cx| {
            c.state().edit(cx, |s| {
                if let Some(t) = s.pres.slide_mut(0).and_then(|sl| sl.tree[0].text_or_new()) {
                    t.set_plain_text("Hello world");
                }
                s.generation += 1;
            });
        });
        cx.run_until_parked();
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
    }

    #[cfg(not(target_family = "wasm"))]
    #[gpui::test]
    fn with_words_a_click_selects_a_second_click_types_a_double_click_takes_a_word(cx: &mut gpui::TestAppContext) {
        let (canvas, cx) = open_canvas(cx);
        with_words(&canvas, cx);
        let (id, at) = middle_of(&canvas, 0, cx);
        // The words sit in the middle of the title: aim at the first one.
        let at = canvas.read_with(cx, |c, cx| {
            let (laid, x0, y0) = c.laid(id, cx).unwrap();
            let (x, top, h, _) = caret_at(&laid, 0, 2).unwrap();
            let (l, t) = c.frame.to_view(x0 + x, y0 + top + h / 2.0);
            let _ = at;
            gpui::point(px(l + c.frame.view.0), px(t + c.frame.view.1))
        });
        click(cx, at, 1);
        let read = |cx: &mut gpui::VisualTestContext| canvas.read_with(cx, |c, cx| c.state().read(cx).editing.clone());
        assert!(read(cx).is_none(), "one click on a shape with text selects it");
        click(cx, at, 1);
        assert_eq!(read(cx).map(|e| e.shape), Some(id), "a second click types");
        canvas.update(cx, |c, cx| c.state().edit(cx, |s| s.commit_typing()));
        canvas.update(cx, |c, cx| c.state().edit(cx, |s| s.deselect()));
        click(cx, at, 1);
        click(cx, at, 2);
        let e = read(cx).expect("a double click types");
        assert_eq!(e.range(), (0, 5), "a double click takes the word");
    }
}
