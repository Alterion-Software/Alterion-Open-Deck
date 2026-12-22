//! The slide show: the slides full screen, one at a time, with their
//! transitions and timings, and Presenter View beside it.
//!
//! Keys follow PowerPoint: Space, Enter, Right, Down, Page Down and N go
//! on; Backspace, Left, Up, Page Up and P go back; Home and End go to the
//! ends; a number then Enter goes to that slide; B or full stop blacks the
//! screen and W or comma whitens it; G shows every slide; plus zooms in and
//! minus zooms out; S pauses; Escape ends the show. Ctrl+P is the pen,
//! Ctrl+I the highlighter, Ctrl+L the laser pointer, Ctrl+E the eraser,
//! Ctrl+A the arrow again, E erases the ink, Ctrl+M hides it and Ctrl+T
//! gives the taskbar back. A click goes on; a right click opens the menu.
//!
//! The audience's window has PowerPoint's toolbar in its bottom left corner,
//! there while the mouse moves: back, on, the pens, every slide, zoom and
//! more. Presenter View has the slide with the same tools and a navigator
//! under it, the timer and clock over it, and the next slide and the notes
//! beside it, the divider between them dragged to share the width.
//!
//! A show with Presenter View has two windows, each a `SlideShow`: the
//! editor's own window and one opened for the audience, full screen on
//! another display when there is one and on the same display when there is
//! not. Which one is the presenter's is a role, so Swap Displays trades the
//! roles rather than moving windows. The browser has the one window.
//!
//! A slide with animations is drawn in layers that keep the slide's order:
//! everything under the first animated shape as one picture, then each
//! animated shape alone (moved and faded as its effects say), with the still
//! shapes between them as pictures of their own.
//!
//! Morph pairs shapes across the two slides (by a `!!` name, then the same
//! name, then the same text) and moves each pair from its old box to its new
//! one, cross-fading the two pictures, so fill and rotation change by a fade;
//! everything unpaired fades.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use alterion_shell::controls::Tooltip;
use alterion_shell::floating::{MenuItem, menu};
use alterion_shell::icons::icon;
use alterion_shell::theme::{ActiveTheme, Colours, metrics, text};
use gpui::{
    AnyElement, Bounds, Context, FocusHandle, Hsla, KeyDownEvent, MouseButton, Pixels, Point, RenderImage, ScrollEvent, SharedString, Window, canvas,
    div, img, point, prelude::*, px,
};

use crate::state::{AppState, Edit, Pointer, Show, ShowMode, Stroke};
use crate::workspace::Shared;

/// A box in shares of the slide: x, y, width, height.
type Share = (f32, f32, f32, f32);

/// One layer over the slide's base picture: the animated shape it is (none
/// for a run of still shapes), its picture, and its box.
type Layer = (Option<u32>, Arc<RenderImage>, Share);

/// Morph in progress: the slide before and after without their paired
/// shapes, and each pair's two pictures and boxes.
struct Morph {
    from: usize,
    to: usize,
    before: Arc<RenderImage>,
    after: Arc<RenderImage>,
    pairs: Vec<(Arc<RenderImage>, Share, Arc<RenderImage>, Share)>,
}

/// What a window of the show is showing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Role {
    /// The slide, full screen, as the audience sees it.
    Audience,
    /// Presenter View.
    Presenter,
    /// Reading View: the slide in the editor's window.
    Reading,
}

/// The show's menus.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ShowMenu {
    /// A right click on the slide.
    Context,
    /// The pens, the laser and the eraser.
    Pen,
    /// Screen colour, Presenter View, the taskbar, ending the show.
    More,
    /// Presenter View's Display Settings.
    Display,
}

pub struct SlideShow {
    shared: Shared,
    focus: FocusHandle,
    /// The slide shown, its picture, and the width it was drawn at.
    current: Option<(usize, u64, u32, Arc<RenderImage>)>,
    /// The slide it came from, for the transition.
    previous: Option<Arc<RenderImage>>,
    retired: Vec<Arc<RenderImage>>,
    /// Digits typed, for number then Enter.
    typed: String,
    ticking: bool,
    /// The animated shapes of the slide shown, each drawn alone: id, picture,
    /// and its box in shares of the slide.
    layers: Vec<Layer>,
    morph: Option<Morph>,
    /// The next slide, for the presenter: its index, the deck's generation
    /// and the width it was drawn at.
    next: Option<(usize, u64, u32, Arc<RenderImage>)>,
    /// The stage's bounds in the window, as last laid out.
    stage_bounds: Rc<Cell<Bounds<Pixels>>>,
    /// Presenter View's space for the slide, as last laid out.
    area: Rc<Cell<Bounds<Pixels>>>,
    /// Presenter View's column for the next slide and the notes.
    side: Rc<Cell<Bounds<Pixels>>>,
    /// The slide's box on the stage, zoom included: x, y, width, height.
    slide_box: (f32, f32, f32, f32),
    drawing: bool,
    /// The second window: the audience's while Presenter View is on.
    extra: bool,
    /// The menu open in this window, and where.
    menu: Option<(ShowMenu, Point<Pixels>)>,
    /// When the mouse last moved, for the audience's toolbar.
    moved_at: Option<web_time::Instant>,
    /// Presenter View: the slide's column as a share of the width.
    split: f32,
    dragging_split: bool,
    /// Presenter View: the notes' text size, points.
    notes_size: f32,
    /// See All Slides.
    tiles: crate::pictures::Thumbnails,
    /// Wheel travel not yet turned into a slide.
    wheel: f32,
}

/// How long a transition runs when the slide does not say.
const DEFAULT_TRANSITION: Duration = Duration::from_millis(700);
/// How long the audience's toolbar stays after the mouse stops.
const TOOLBAR_FOR: Duration = Duration::from_millis(3000);
/// How long it takes to fade.
const TOOLBAR_FADE: Duration = Duration::from_millis(400);
/// Zoom into the slide: how much bigger.
const ZOOM: f32 = 2.0;
/// The eraser's reach, as a share of the slide.
const ERASER_REACH: f32 = 0.02;
/// Wheel travel for one slide, pixels.
const WHEEL_STEP: f32 = 60.0;

impl SlideShow {
    pub fn new(shared: &Shared, _window: &mut Window, cx: &mut Context<Self>) -> Self {
        cx.observe(&shared.state, |_, _, cx| cx.notify()).detach();
        Self {
            shared: shared.clone(),
            focus: cx.focus_handle(),
            current: None,
            previous: None,
            retired: Vec::new(),
            typed: String::new(),
            ticking: false,
            layers: Vec::new(),
            morph: None,
            next: None,
            stage_bounds: Rc::new(Cell::new(Bounds::default())),
            area: Rc::new(Cell::new(Bounds::default())),
            side: Rc::new(Cell::new(Bounds::default())),
            slide_box: (0.0, 0.0, 1.0, 1.0),
            drawing: false,
            extra: false,
            menu: None,
            moved_at: None,
            split: 0.64,
            dragging_split: false,
            notes_size: 18.0,
            tiles: crate::pictures::Thumbnails::default(),
            wheel: 0.0,
        }
    }

    fn state(&self) -> &gpui::Entity<AppState> {
        &self.shared.state
    }

    /// What this window shows of `show`.
    fn role(&self, show: &Show) -> Role {
        match show.mode {
            ShowMode::Reading => Role::Reading,
            ShowMode::Full => Role::Audience,
            // The editor's window is the presenter's until the two swap.
            ShowMode::Presenter if self.extra != show.swapped => Role::Audience,
            ShowMode::Presenter => Role::Presenter,
        }
    }

    fn key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let keys = &event.keystroke;
        let key = keys.key.as_str();
        let state = self.state().clone();
        let Some(show) = state.read(cx).show.clone() else { return };
        if keys.modifiers.control || keys.modifiers.platform {
            match key {
                "p" => state.edit(cx, |s| s.with_show(|show| show.set_pointer(Pointer::Pen))),
                "i" => state.edit(cx, |s| s.with_show(|show| show.set_pointer(Pointer::Highlighter))),
                "l" => state.edit(cx, |s| s.with_show(|show| show.set_pointer(Pointer::Laser))),
                "e" => state.edit(cx, |s| s.with_show(|show| show.set_pointer(Pointer::Eraser))),
                "a" => state.edit(cx, |s| s.with_show(|show| show.pointer = Pointer::Arrow)),
                "m" => state.edit(cx, |s| s.with_show(|show| show.ink_hidden = !show.ink_hidden)),
                "s" => state.edit(cx, |s| s.with_show(|show| show.see_all = !show.see_all)),
                "t" => window.toggle_fullscreen(),
                _ => return,
            }
            cx.stop_propagation();
            cx.notify();
            return;
        }
        if key == "escape" && self.menu.take().is_some() {
            cx.stop_propagation();
            cx.notify();
            return;
        }
        let plus = key == "+" || keys.key_char.as_deref() == Some("+");
        match key {
            _ if plus => state.edit(cx, |s| s.with_show(|show| show.zoom = Some((0.5, 0.5)))),
            "escape" if show.see_all => state.edit(cx, |s| s.with_show(|show| show.see_all = false)),
            "escape" | "-" if show.zoom.is_some() || show.zoom_pick => state.edit(cx, |s| {
                s.with_show(|show| {
                    show.zoom = None;
                    show.zoom_pick = false;
                })
            }),
            "escape" | "-" => state.edit(cx, |s| s.end_show()),
            "e" => state.edit(cx, |s| s.with_show(|show| show.ink.clear())),
            "g" => state.edit(cx, |s| s.with_show(|show| show.see_all = !show.see_all)),
            "s" => state.edit(cx, |s| s.with_show(Show::toggle_pause)),
            "space" | "enter" | "right" | "down" | "pagedown" | "n" => {
                if key == "enter" && !self.typed.is_empty() {
                    let n: usize = self.typed.parse().unwrap_or(0);
                    self.typed.clear();
                    if n >= 1 {
                        state.edit(cx, |s| s.show_go(n - 1));
                    }
                } else {
                    state.edit(cx, |s| s.show_step(true));
                }
            }
            "backspace" | "left" | "up" | "pageup" | "p" => state.edit(cx, |s| s.show_step(false)),
            "home" => state.edit(cx, |s| s.show_go(0)),
            "end" => state.edit(cx, |s| {
                let last = s.pres.slides.len().saturating_sub(1);
                s.show_go(last)
            }),
            "b" | "." => state.edit(cx, |s| s.with_show(Show::toggle_black)),
            "w" | "," => state.edit(cx, |s| s.with_show(Show::toggle_white)),
            k if k.len() == 1 && k.chars().all(|c| c.is_ascii_digit()) => self.typed.push_str(k),
            _ => return,
        }
        cx.stop_propagation();
    }

    /// Keep the frames coming while a transition runs, a timing waits, the
    /// presenter's clock runs or the toolbar fades.
    fn tick(&mut self, cx: &mut Context<Self>) {
        if self.ticking {
            return;
        }
        self.ticking = true;
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_millis(33)).await;
                let go = this.update(cx, |this, cx| {
                    let s = this.shared.state.read(cx);
                    let Some(show) = s.show.clone() else {
                        this.ticking = false;
                        return false;
                    };
                    let slide = s.pres.slide(show.slide);
                    let transition = slide.and_then(|sl| sl.transition.clone());
                    let length = transition.as_ref().map_or(Duration::ZERO, |t| Duration::from_millis(u64::from(t.duration())));
                    let after = transition.as_ref().and_then(|t| t.after_ms).map(|ms| Duration::from_millis(u64::from(ms)));
                    let animating = slide.and_then(|sl| sl.timing.as_ref()).is_some_and(|t| {
                        let (times, _) = adk_core::timing::schedule(&t.sequence);
                        let click_ms = show.click_since.elapsed().as_millis() as u32;
                        let main = t.sequence.iter().zip(&times).any(|(e, x)| e.trigger.is_none() && x.click == show.click && click_ms <= x.end_ms + 50);
                        let triggered = show.fired.iter().any(|(id, at)| at.elapsed().as_millis() as u32 <= adk_core::timing::trigger_length(&t.sequence, *id) + 50);
                        main || triggered
                    });
                    let elapsed = show.since.elapsed();
                    // The extra window leaves the slide's clock to the editor's.
                    if !this.extra
                        && let Some(after) = after
                        && elapsed >= after + length
                        && !show.black
                        && !show.white
                        && show.paused_at.is_none()
                    {
                        this.shared.state.edit(cx, |s| s.show_step(true));
                    }
                    cx.notify();
                    let presenter = show.mode == ShowMode::Presenter;
                    let toolbar = this.moved_at.is_some_and(|at| at.elapsed() < TOOLBAR_FOR + TOOLBAR_FADE + Duration::from_millis(100));
                    let waiting = after.is_some() || animating || presenter || toolbar || elapsed < length + Duration::from_millis(50);
                    if !waiting {
                        this.ticking = false;
                    }
                    waiting
                });
                if !matches!(go, Ok(true)) {
                    break;
                }
            }
        })
        .detach();
    }

    /// A window position as shares of the slide.
    fn share_of(&self, p: Point<Pixels>) -> (f32, f32) {
        let b = self.stage_bounds.get();
        let (x0, y0, w, h) = self.slide_box;
        ((f32::from(p.x - b.origin.x) - x0) / w.max(1.0), (f32::from(p.y - b.origin.y) - y0) / h.max(1.0))
    }

    /// Open one of the show's menus at a window position.
    fn open_menu(&mut self, which: ShowMenu, at: Point<Pixels>, cx: &mut Context<Self>) {
        self.menu = Some((which, at));
        cx.notify();
    }

    /// The mouse moved: the toolbar comes back, and the frames run to fade it.
    fn moved(&mut self, cx: &mut Context<Self>) {
        self.moved_at = Some(web_time::Instant::now());
        self.tick(cx);
        cx.notify();
    }

    fn stage_down(&mut self, e: &gpui::MouseDownEvent, cx: &mut Context<Self>) {
        // A click that closes a menu does only that.
        if self.menu.is_some() {
            return;
        }
        let state = self.state().clone();
        let Some(show) = state.read(cx).show.clone() else { return };
        let at = self.share_of(e.position);
        if show.see_all {
            return;
        }
        if show.zoom_pick {
            state.edit(cx, |s| {
                s.with_show(|show| {
                    show.zoom = Some((at.0.clamp(0.0, 1.0), at.1.clamp(0.0, 1.0)));
                    show.zoom_pick = false;
                })
            });
            return;
        }
        match show.pointer {
            Pointer::Pen | Pointer::Highlighter => {
                self.drawing = true;
                let highlighter = show.pointer == Pointer::Highlighter;
                state.edit(cx, |s| s.with_show(|show| show.ink.push(Stroke { points: vec![at], highlighter })));
            }
            Pointer::Eraser => {
                self.drawing = true;
                state.edit(cx, |s| s.with_show(|show| show.erase_at(at, ERASER_REACH)));
            }
            Pointer::Laser => {}
            Pointer::Arrow if show.zoom.is_some() => state.edit(cx, |s| s.with_show(|show| show.zoom = None)),
            Pointer::Arrow => {
                // A click on a trigger plays its effects, on a video or
                // audio plays it; anywhere else goes on.
                let played = state.update(cx, |s, _| {
                    let Some(show) = s.show.as_ref() else { return false };
                    let slide = show.slide;
                    let (sw, sh) = (s.pres.slide_size.cx.0 as f64, s.pres.slide_size.cy.0 as f64);
                    let (x, y) = (f64::from(at.0) * sw, f64::from(at.1) * sh);
                    let hit = s.pres.slide(slide).and_then(|sl| {
                        sl.tree.iter().rev().filter_map(|sh| Some((sh.id()?, *sh.xfrm()?))).find(|(_, xf)| xf.contains(x as i64, y as i64)).map(|(id, _)| id)
                    });
                    hit.is_some_and(|id| s.fire_trigger(id) || s.play_media(slide, id))
                });
                self.tick(cx);
                if !played {
                    state.edit(cx, |s| s.show_step(true));
                }
            }
        }
    }

    fn stage_move(&mut self, e: &gpui::MouseMoveEvent, cx: &mut Context<Self>) {
        let at = self.share_of(e.position);
        let state = self.state().clone();
        let Some(pointer) = state.read(cx).show.as_ref().map(|s| s.pointer) else { return };
        let pressed = e.pressed_button == Some(MouseButton::Left);
        match pointer {
            Pointer::Laser => state.edit(cx, |s| s.with_show(|show| show.laser = Some(at))),
            Pointer::Pen | Pointer::Highlighter if self.drawing && pressed => state.edit(cx, |s| {
                if let Some(stroke) = s.show.as_mut().and_then(|show| show.ink.last_mut()) {
                    stroke.points.push(at);
                }
            }),
            Pointer::Eraser if self.drawing && pressed => state.edit(cx, |s| s.with_show(|show| show.erase_at(at, ERASER_REACH))),
            _ => {}
        }
    }

    fn stage_scroll(&mut self, e: &ScrollEvent, cx: &mut Context<Self>) {
        let dy = f32::from(e.delta.pixel_delta(px(20.0)).y);
        self.wheel += dy;
        if self.wheel.abs() >= WHEEL_STEP {
            let forward = self.wheel < 0.0;
            self.wheel = 0.0;
            self.state().edit(cx, |s| s.show_step(forward));
        }
    }

    /// The slide on a stage `vw` by `vh`: its picture, its animated layers,
    /// Morph, the ink, the laser, and a black or white screen over it. The
    /// audience's stage is black round the slide; Presenter View's shows the
    /// slide alone, as a card.
    fn stage(&mut self, show: &Show, vw: f32, vh: f32, letterbox: bool, window: &mut Window, cx: &mut Context<Self>) -> gpui::Stateful<gpui::Div> {
        let (w0, h0, generation) = {
            let s = self.state().read(cx);
            let ratio = s.pres.slide_size.cy.0 as f32 / s.pres.slide_size.cx.0.max(1) as f32;
            let w = vw.min(vh / ratio).max(1.0);
            (w, w * ratio, s.generation)
        };
        let (bx, by) = ((vw - w0) / 2.0, (vh - h0) / 2.0);
        // Zoomed in, the slide is bigger than its box and moved so the
        // point zoomed into is in the middle, as far as the edges allow.
        let (ox, oy, w, h) = match show.zoom {
            Some((zx, zy)) => {
                let (w, h) = (w0 * ZOOM, h0 * ZOOM);
                ((w0 / 2.0 - zx * w).clamp(w0 - w, 0.0), (h0 / 2.0 - zy * h).clamp(h0 - h, 0.0), w, h)
            }
            None => (0.0, 0.0, w0, h0),
        };
        self.slide_box = (bx + ox, by + oy, w, h);
        let device = (w * window.scale_factor()).round() as u32;
        let sequence = self.state().read(cx).pres.slide(show.slide).and_then(|s| s.timing.as_ref()).map(|t| t.sequence.clone()).unwrap_or_default();
        let stale = self.current.as_ref().is_none_or(|(slide, g, d, _)| *slide != show.slide || *g != generation || *d != device);
        if stale {
            let animated: Vec<u32> = sequence.iter().map(|e| e.shape).collect();
            // The slide's order from the first animated shape up: everything
            // from there is drawn as layers, the rest is the base picture.
            let order: Vec<u32> = self.state().read(cx).pres.slide(show.slide).map(|sl| sl.tree.iter().filter_map(|sh| sh.id()).collect()).unwrap_or_default();
            let first = order.iter().position(|id| animated.contains(id)).unwrap_or(order.len());
            let above: Vec<u32> = order[first..].to_vec();
            let drawn = {
                let s = self.state().read(cx);
                crate::pictures::slide_without(&s.pres, show.slide, f64::from(device), false, above.clone())
            };
            if let Some((image, _)) = drawn {
                let moved = self.current.as_ref().is_some_and(|(slide, ..)| *slide != show.slide);
                if let Some((_, _, _, old)) = self.current.replace((show.slide, generation, device, image)) {
                    if moved {
                        if let Some(older) = self.previous.replace(old) {
                            self.retired.push(older);
                        }
                    } else {
                        self.retired.push(old);
                    }
                }
            }
            for (_, image, _) in self.layers.drain(..) {
                self.retired.push(image);
            }
            let s = self.state().read(cx);
            let (sw, sh) = (s.pres.slide_size.cx.0.max(1) as f32, s.pres.slide_size.cy.0.max(1) as f32);
            let per_inch = f64::from(device) / (f64::from(sw) / 914_400.0);
            let mut runs: Vec<(Option<u32>, Vec<u32>)> = Vec::new();
            for id in above {
                if animated.contains(&id) {
                    runs.push((Some(id), vec![id]));
                } else if let Some((None, still)) = runs.last_mut() {
                    still.push(id);
                } else {
                    runs.push((None, vec![id]));
                }
            }
            for (who, ids) in runs {
                if let Some((svg, (x, y, cw, ch))) = adk_render::svg::shapes(&s.pres, show.slide, &ids, per_inch)
                    && let Some(image) = crate::pictures::image_of(&svg)
                {
                    self.layers.push((who, image, (x as f32 / sw, y as f32 / sh, cw as f32 / sw, ch as f32 / sh)));
                }
            }
        }
        // Morph: built once per change of slide that has it.
        let morphing = show.from.filter(|_| {
            self.state().read(cx).pres.slide(show.slide).and_then(|sl| sl.transition.as_ref()).is_some_and(|t| t.kind.ends_with("morph"))
        });
        if self.morph.as_ref().map(|m| (m.from, m.to)) != morphing.map(|f| (f, show.slide)) {
            if let Some(old) = self.morph.take() {
                self.retired.push(old.before);
                self.retired.push(old.after);
                for (a, _, b, _) in old.pairs {
                    self.retired.push(a);
                    self.retired.push(b);
                }
            }
            if let Some(from) = morphing {
                self.morph = self.build_morph(from, show.slide, device, cx);
            }
        }
        self.tick(cx);

        let transition = self.state().read(cx).pres.slide(show.slide).and_then(|s| s.transition.clone());
        let length = transition.as_ref().map_or(DEFAULT_TRANSITION, |t| Duration::from_millis(u64::from(t.duration())));
        let t = if show.from.is_none() || transition.is_none() || length.is_zero() {
            1.0
        } else {
            (show.since.elapsed().as_secs_f32() / length.as_secs_f32()).clamp(0.0, 1.0)
        };
        let kind = transition.as_ref().map(|t| t.kind.rsplit(':').next().unwrap_or("").to_string()).unwrap_or_default();
        let dir = transition.as_ref().and_then(|t| t.dir.clone()).unwrap_or_else(|| "l".into());

        // Where the new slide is, and how opaque, partway through its entrance.
        // Morph is played as a cross-fade.
        let (dx, dy, alpha) = match kind.as_str() {
            "push" | "cover" | "pull" | "wipe" | "split" | "reveal" => {
                let off = 1.0 - t;
                match dir.as_str() {
                    "r" => (-w0 * off, 0.0, 1.0),
                    "u" => (0.0, h0 * off, 1.0),
                    "d" => (0.0, -h0 * off, 1.0),
                    _ => (w0 * off, 0.0, 1.0),
                }
            }
            "cut" | "" if transition.is_some() && kind == "cut" => (0.0, 0.0, 1.0),
            _ => (0.0, 0.0, t),
        };
        let fade_through_black = kind == "fade" && transition.as_ref().and_then(|t| t.dir.as_deref()) == Some("thruBlk");

        // The slide's own box, which clips it when zoomed in or moving in.
        let mut frame = div().absolute().left(px(bx)).top(px(by)).w(px(w0)).h(px(h0)).overflow_hidden().bg(gpui::black());
        if !letterbox {
            frame = frame.rounded(px(metrics::PANEL_RADIUS)).shadow_md();
        }
        if t < 1.0
            && let Some(prev) = self.previous.clone()
        {
            let prev_alpha = if fade_through_black { (1.0 - 2.0 * t).max(0.0) } else { 1.0 };
            let (px_, py_) = if kind == "push" { (dx - w0 * dx.signum(), dy - h0 * dy.signum()) } else { (0.0, 0.0) };
            frame = frame.child(div().absolute().left(px(px_)).top(px(py_)).w(px(w0)).h(px(h0)).opacity(prev_alpha).child(img(prev).size_full()));
        }
        if let Some((_, _, _, image)) = &self.current {
            let alpha = if fade_through_black { ((t - 0.5) * 2.0).clamp(0.0, 1.0) } else { alpha };
            let click_ms = show.click_since.elapsed().as_millis() as u32;
            let fired: Vec<(u32, u32)> = show.fired.iter().map(|(id, at)| (*id, at.elapsed().as_millis() as u32)).collect();
            let mut slide = div().absolute().left(px(ox + dx)).top(px(oy + dy)).w(px(w)).h(px(h)).opacity(alpha).child(img(image.clone()).size_full());
            for (who, layer, (lx, ly, lw, lh)) in &self.layers {
                let look = match who {
                    Some(id) => adk_core::timing::look_at(&sequence, *id, show.click, click_ms, &fired),
                    None => adk_core::timing::Look { visible: true, opacity: 1.0, dx: 0.0, dy: 0.0, scale: 1.0, turn: 0.0 },
                };
                if !look.visible || look.opacity <= 0.0 {
                    continue;
                }
                let scale = look.scale.max(0.01);
                let (cw, ch) = (lw * w * scale, lh * h * scale);
                let cx_ = (lx + lw / 2.0) * w + look.dx * w;
                let cy_ = (ly + lh / 2.0) * h + look.dy * h;
                slide = slide.child(
                    div().absolute().left(px(cx_ - cw / 2.0)).top(px(cy_ - ch / 2.0)).w(px(cw)).h(px(ch)).opacity(look.opacity).child(img(layer.clone()).size_full()),
                );
            }
            match &self.morph {
                Some(m) if t < 1.0 => {
                    let ease = t * t * (3.0 - 2.0 * t);
                    let mut morph = div().absolute().left(px(ox)).top(px(oy)).w(px(w)).h(px(h)).bg(gpui::black());
                    morph = morph.child(div().absolute().size_full().opacity(1.0 - ease).child(img(m.before.clone()).size_full()));
                    morph = morph.child(div().absolute().size_full().opacity(ease).child(img(m.after.clone()).size_full()));
                    for (a, ab, b, bb) in &m.pairs {
                        let mix = |p: f32, q: f32| p + (q - p) * ease;
                        let (bx, by, bw, bh) = (mix(ab.0, bb.0) * w, mix(ab.1, bb.1) * h, mix(ab.2, bb.2) * w, mix(ab.3, bb.3) * h);
                        let at = || div().absolute().left(px(bx)).top(px(by)).w(px(bw)).h(px(bh));
                        morph = morph.child(at().opacity(1.0 - ease).child(img(a.clone()).size_full()));
                        morph = morph.child(at().opacity(ease).child(img(b.clone()).size_full()));
                    }
                    frame = frame.child(morph);
                }
                _ => frame = frame.child(slide),
            }
        }
        // Ink and the laser.
        let strokes = if show.ink_hidden { Vec::new() } else { show.ink.clone() };
        if !strokes.is_empty() {
            frame = frame.child(
                canvas(
                    |_, _, _| {},
                    move |bounds, _, window, _| {
                        for stroke in &strokes {
                            if stroke.points.len() < 2 {
                                continue;
                            }
                            let (width, colour) = if stroke.highlighter { (16.0, gpui::rgba(0xFFE60070)) } else { (3.0, gpui::rgba(0xE81123FF)) };
                            let mut path = gpui::PathBuilder::stroke(px(width));
                            let at = |(sx, sy): (f32, f32)| point(bounds.origin.x + px(ox + sx * w), bounds.origin.y + px(oy + sy * h));
                            path.move_to(at(stroke.points[0]));
                            for p in &stroke.points[1..] {
                                path.line_to(at(*p));
                            }
                            if let Ok(path) = path.build() {
                                window.paint_path(path, colour);
                            }
                        }
                    },
                )
                .absolute()
                .size_full(),
            );
        }
        if show.pointer == Pointer::Laser
            && let Some((lx, ly)) = show.laser
        {
            frame = frame.child(
                div()
                    .absolute()
                    .left(px(ox + lx * w - 7.0))
                    .top(px(oy + ly * h - 7.0))
                    .size(px(14.0))
                    .rounded_full()
                    .bg(gpui::rgb(0xFF2020))
                    .border_2()
                    .border_color(gpui::rgba(0xFF808080)),
            );
        }

        let measured = self.stage_bounds.clone();
        let mut stage = div()
            .id("show-stage")
            .relative()
            .w(px(vw))
            .h(px(vh))
            .flex_none()
            .overflow_hidden()
            .when(letterbox, |d| d.bg(gpui::black()))
            .child(canvas(move |b, _, _| measured.set(b), |_, _, _, _| {}).absolute().size_full())
            .child(frame);
        let cover = || if letterbox { div().absolute().size_full() } else { div().absolute().left(px(bx)).top(px(by)).w(px(w0)).h(px(h0)).rounded(px(metrics::PANEL_RADIUS)) };
        if show.ended {
            stage = stage.child(
                cover()
                    .bg(gpui::black())
                    .flex()
                    .justify_center()
                    .pt(px(24.0))
                    .text_color(gpui::white())
                    .text_size(px(16.0))
                    .child("End of slide show, click to exit."),
            );
        } else if show.black {
            stage = stage.child(cover().bg(gpui::black()));
        } else if show.white {
            stage = stage.child(cover().bg(gpui::white()).when(!letterbox, |d| d.border_1().border_color(gpui::rgba(0x80808060))));
        }
        stage
            .cursor(if show.zoom_pick {
                gpui::CursorStyle::Crosshair
            } else {
                match show.pointer {
                    Pointer::Arrow => gpui::CursorStyle::Arrow,
                    Pointer::Pen | Pointer::Highlighter | Pointer::Laser | Pointer::Eraser => gpui::CursorStyle::Crosshair,
                }
            })
            .on_mouse_down(MouseButton::Left, cx.listener(|this, e: &gpui::MouseDownEvent, _, cx| this.stage_down(e, cx)))
            .on_mouse_move(cx.listener(|this, e: &gpui::MouseMoveEvent, _, cx| this.stage_move(e, cx)))
            .on_mouse_up(MouseButton::Left, cx.listener(|this, _, _, _| this.drawing = false))
            .on_mouse_down(MouseButton::Right, cx.listener(|this, e: &gpui::MouseDownEvent, _, cx| this.open_menu(ShowMenu::Context, e.position, cx)))
            .on_scroll(cx.listener(|this, e: &ScrollEvent, _, cx| this.stage_scroll(e, cx)))
    }

    /// The audience's toolbar, bottom left, there while the mouse moves and
    /// fading after it stops.
    fn toolbar(&self, show: &Show, cx: &mut Context<Self>) -> Option<AnyElement> {
        let since = self.moved_at?.elapsed();
        let opacity = if self.menu.is_some() || since < TOOLBAR_FOR {
            1.0
        } else {
            1.0 - (since - TOOLBAR_FOR).as_secs_f32() / TOOLBAR_FADE.as_secs_f32()
        };
        if opacity <= 0.02 || show.ended {
            return None;
        }
        let white: Hsla = gpui::white();
        let accent = cx.colours().accent;
        let button = |id: &'static str, tip: &'static str, active: bool, glyph: AnyElement| {
            div()
                .id(id)
                .size(px(36.0))
                .rounded_full()
                .flex()
                .items_center()
                .justify_center()
                .bg(if active { accent } else { gpui::rgba(0x00000080).into() })
                .border_1()
                .border_color(gpui::rgba(0xFFFFFF30))
                .hover(|d| d.bg(gpui::rgba(0x000000C0)))
                .tooltip(Tooltip::text(tip))
                .child(glyph)
        };
        let glyph = |name: &str, cx: &mut Context<Self>| icon(name, 16.0, cx).text_color(white).into_any_element();
        let state = self.state().clone();
        let (back, on, see, zoom) = (state.clone(), state.clone(), state.clone(), state);
        let zoomed = show.zoom.is_some() || show.zoom_pick;
        Some(
            div()
                .absolute()
                .left(px(18.0))
                .bottom(px(18.0))
                .flex()
                .gap(px(8.0))
                .opacity(opacity)
                .child(button("show-prev", "Previous", false, glyph("caret-left", cx)).on_mouse_down(MouseButton::Left, move |_, _, cx| {
                    cx.stop_propagation();
                    back.edit(cx, |s| s.show_step(false));
                }))
                .child(button("show-next", "Next", false, glyph("caret-right", cx)).on_mouse_down(MouseButton::Left, move |_, _, cx| {
                    cx.stop_propagation();
                    on.edit(cx, |s| s.show_step(true));
                }))
                .child(
                    button("show-pens", "Pen and laser pointer tools", show.pointer != Pointer::Arrow, glyph("drawing", cx))
                        .on_mouse_down(MouseButton::Left, cx.listener(|this, e: &gpui::MouseDownEvent, _, cx| {
                            cx.stop_propagation();
                            this.open_menu(ShowMenu::Pen, e.position, cx);
                        })),
                )
                .child(button("show-all", "See all slides", show.see_all, glyph("arrange-all", cx)).on_mouse_down(MouseButton::Left, move |_, _, cx| {
                    cx.stop_propagation();
                    see.edit(cx, |s| s.with_show(|show| show.see_all = !show.see_all));
                }))
                .child(button("show-zoom", "Zoom into the slide", zoomed, glyph("zoom-in", cx)).on_mouse_down(MouseButton::Left, move |_, _, cx| {
                    cx.stop_propagation();
                    zoom.edit(cx, |s| s.with_show(toggle_zoom));
                }))
                .child(button("show-more", "More slide show options", false, dots(white)).on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, e: &gpui::MouseDownEvent, _, cx| {
                        cx.stop_propagation();
                        this.open_menu(ShowMenu::More, e.position, cx);
                    }),
                ))
                .into_any_element(),
        )
    }

    /// See All Slides: every slide as a tile, the one showing marked; a
    /// click on one goes to it.
    fn grid(&mut self, show: &Show, width: f32, dark: bool, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let c = *cx.colours();
        let cols = ((width - 32.0) / 230.0).floor().clamp(2.0, 6.0);
        let tile_w = ((width - 32.0 - (cols - 1.0) * 14.0) / cols).floor().max(60.0);
        let device = (tile_w * window.scale_factor()).round() as u32;
        let (pictures, hidden, ratio) = {
            let state = self.state().clone();
            let s = state.read(cx);
            let ratio = s.pres.slide_size.cy.0 as f32 / s.pres.slide_size.cx.0.max(1) as f32;
            let pictures: Vec<Option<Arc<RenderImage>>> = (0..s.pres.slides.len()).map(|i| self.tiles.get(&s.pres, i, device)).collect();
            (pictures, s.pres.slides.iter().map(|sl| sl.hidden).collect::<Vec<_>>(), ratio)
        };
        let (ink, soft, panel) = if dark { (gpui::white(), gpui::rgba(0xFFFFFFA0).into(), gpui::rgba(0x101010F0).into()) } else { (c.ink, c.ink_soft, c.bg) };
        let tiles = pictures.into_iter().enumerate().map(|(i, picture)| {
            let state = self.state().clone();
            let here = i == show.slide;
            div()
                .id(("show-tile", i))
                .w(px(tile_w))
                .flex()
                .flex_col()
                .gap(px(5.0))
                .when(hidden[i], |d| d.opacity(0.5))
                .child(
                    div()
                        .w(px(tile_w))
                        .h(px(tile_w * ratio))
                        .rounded(px(metrics::PANEL_RADIUS))
                        .overflow_hidden()
                        .bg(gpui::white())
                        .border_2()
                        .border_color(if here { c.accent } else { c.line_soft })
                        .hover(|d| d.border_color(c.accent_bright))
                        .children(picture.map(|p| img(p).size_full())),
                )
                .child(div().text_size(px(text::SMALL)).text_color(if here { ink } else { soft }).child(format!("{}", i + 1)))
                .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                    cx.stop_propagation();
                    state.edit(cx, |s| s.show_go(i));
                })
        });
        let close = self.state().clone();
        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(panel)
            .child(
                div()
                    .h(px(44.0))
                    .px(px(16.0))
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .text_color(ink)
                    .child(div().text_size(px(text::HEADING)).child("All slides"))
                    .child(div().flex_1())
                    .child(
                        div()
                            .id("show-grid-back")
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .h(px(28.0))
                            .px(px(10.0))
                            .rounded(px(metrics::RADIUS))
                            .text_color(soft)
                            .hover(|d| d.bg(gpui::rgba(0x80808030)))
                            .child(icon("back", 14.0, cx).text_color(soft))
                            .child("Back to the slide")
                            .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                                cx.stop_propagation();
                                close.edit(cx, |s| s.with_show(|show| show.see_all = false));
                            }),
                    ),
            )
            .child(div().id("show-grid").flex_1().min_h_0().overflow_y_scroll().px(px(16.0)).pb(px(16.0)).flex().flex_wrap().content_start().gap(px(14.0)).children(tiles))
            .into_any_element()
    }

    /// The rows of one of the show's menus.
    fn menu_items(&self, which: ShowMenu, show: &Show) -> Vec<MenuItem> {
        let st = self.state();
        let presenter_view = show.mode == ShowMode::Presenter;
        let tools = || {
            vec![
                tool(st, "Laser Pointer", "inspect", Pointer::Laser, show.pointer),
                tool(st, "Pen", "drawing", Pointer::Pen, show.pointer),
                tool(st, "Highlighter", "highlight", Pointer::Highlighter, show.pointer),
                tool(st, "Eraser", "clear", Pointer::Eraser, show.pointer),
                row(st, "Erase All Ink on Slide", "trash", false, |s| s.with_show(|show| show.ink.clear())),
                row(st, if show.ink_hidden { "Show Ink Markup" } else { "Hide Ink Markup" }, if show.ink_hidden { "eye" } else { "eye-off" }, false, |s| {
                    s.with_show(|show| show.ink_hidden = !show.ink_hidden)
                }),
                MenuItem::separator(),
                tool(st, "Arrow", "shape-arrow", Pointer::Arrow, show.pointer),
            ]
        };
        let screens = || {
            vec![
                row(st, "Black Screen", "eye-off", show.black, |s| s.with_show(Show::toggle_black)),
                row(st, "White Screen", "page-single", show.white, |s| s.with_show(Show::toggle_white)),
            ]
        };
        let presenter = || {
            row(st, if presenter_view { "Hide Presenter View" } else { "Show Presenter View" }, if presenter_view { "layout" } else { "notes" }, false, move |s| {
                s.show_presenter_view(!presenter_view)
            })
        };
        let taskbar = || MenuItem::new("Show Taskbar").icon("switch-windows").on_click(|window, _| window.toggle_fullscreen());
        let pause = || row(st, if show.paused_at.is_some() { "Resume" } else { "Pause" }, "history", false, |s| s.with_show(Show::toggle_pause));
        let end = || row(st, "End Show", "x", false, |s| s.end_show());
        let last = show.last_viewed.map(|_| row(st, "Last Viewed", "back", false, |s| s.show_last_viewed()));
        let mut items = Vec::new();
        match which {
            ShowMenu::Pen => items = tools(),
            ShowMenu::More => {
                items.extend(last);
                items.extend(screens());
                items.push(MenuItem::separator());
                items.push(presenter());
                items.push(taskbar());
                items.push(pause());
                items.push(MenuItem::separator());
                items.push(end());
            }
            ShowMenu::Display => {
                if show.audience_window {
                    items.push(row(st, "Swap Presenter View and Slide Show", "switch-windows", show.swapped, |s| s.with_show(|show| show.swapped = !show.swapped)));
                }
                items.push(row(st, "Duplicate Slide Show", "layout-split", false, |s| s.show_presenter_view(false)));
            }
            ShowMenu::Context => {
                items.push(row(st, "Next", "caret-right", false, |s| s.show_step(true)));
                items.push(row(st, "Previous", "caret-left", false, |s| s.show_step(false)));
                items.extend(last);
                items.push(MenuItem::separator());
                items.push(row(st, "See All Slides", "arrange-all", show.see_all, |s| s.with_show(|show| show.see_all = !show.see_all)));
                items.push(row(st, if show.zoom.is_some() { "Zoom Out" } else { "Zoom In" }, if show.zoom.is_some() { "zoom-out" } else { "zoom-in" }, false, |s| {
                    s.with_show(toggle_zoom)
                }));
                items.push(presenter());
                items.push(MenuItem::separator());
                items.extend(screens());
                items.push(MenuItem::separator());
                items.extend(tools());
                items.push(MenuItem::separator());
                items.push(pause());
                items.push(end());
            }
        }
        items
    }

    /// Presenter View: the timer and clock over the slide, its tools and a
    /// navigator under it, the next slide and the notes beside it.
    fn presenter(&mut self, show: &Show, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let c = *cx.colours();
        let size = window.viewport_size();
        let (full_w, full_h) = (f32::from(size.width), f32::from(size.height));
        let area = self.area.get();
        let (aw, ah) = if f32::from(area.size.width) > 8.0 {
            (f32::from(area.size.width), f32::from(area.size.height))
        } else {
            ((full_w * self.split - 48.0).max(100.0), (full_h - 220.0).max(100.0))
        };
        let (total, notes, ratio, next_index, generation) = {
            let s = self.state().read(cx);
            let next = (show.slide + 1..s.pres.slides.len()).find(|i| !s.pres.slides[*i].hidden);
            (
                s.pres.slides.len(),
                s.pres.slide(show.slide).map(|sl| sl.notes_text()).unwrap_or_default(),
                s.pres.slide_size.cy.0 as f32 / s.pres.slide_size.cx.0.max(1) as f32,
                next,
                s.generation,
            )
        };
        // The next slide, drawn for the width beside the divider.
        let side = f32::from(self.side.get().size.width);
        let right_w = if side > 8.0 { side - 8.0 } else { (full_w * (1.0 - self.split) - 56.0).max(120.0) };
        let next_w = right_w.floor();
        // Drawn again only when the width moves by a step, not on every
        // pixel the divider is dragged.
        let device = ((next_w * window.scale_factor() / 32.0).round() * 32.0).max(32.0) as u32;
        let fresh = self.next.as_ref().is_some_and(|(i, g, d, _)| Some(*i) == next_index && *g == generation && *d == device);
        if !fresh {
            if let Some((_, _, _, old)) = self.next.take() {
                self.retired.push(old);
            }
            if let Some(i) = next_index {
                let s = self.state().read(cx);
                if let Some((image, _)) = crate::pictures::slide(&s.pres, i, f64::from(device), false) {
                    self.next = Some((i, generation, device, image));
                }
            }
        }

        let paused = show.paused_at.is_some();
        let secs = show.elapsed().as_secs();
        let timer = format!("{}:{:02}:{:02}", secs / 3600, secs / 60 % 60, secs % 60);
        let clock = chrono::Local::now().format("%-I:%M %p").to_string();
        let st = self.state().clone();

        // ---- the bar along the top
        let chip = |id: &'static str, glyph: &'static str, label: &'static str, cx: &mut Context<Self>| {
            div()
                .id(id)
                .flex()
                .items_center()
                .gap(px(6.0))
                .h(px(28.0))
                .px(px(10.0))
                .rounded(px(metrics::RADIUS))
                .text_size(px(text::SMALL))
                .text_color(c.ink_soft)
                .hover(|d| d.bg(c.hover).text_color(c.ink))
                .child(icon(glyph, 14.0, cx))
                .child(label)
        };
        let end = st.clone();
        let top = div()
            .h(px(40.0))
            .flex_none()
            .px(px(10.0))
            .flex()
            .items_center()
            .gap(px(2.0))
            .bg(c.surface)
            .border_b_1()
            .border_color(c.line_soft)
            .child(chip("pv-taskbar", "switch-windows", "Show Taskbar", cx).on_mouse_down(MouseButton::Left, |_, window, cx| {
                cx.stop_propagation();
                window.toggle_fullscreen();
            }))
            .child(
                chip("pv-display", "settings", "Display Settings", cx)
                    .child(icon("caret-down", 10.0, cx))
                    .on_mouse_down(MouseButton::Left, cx.listener(|this, e: &gpui::MouseDownEvent, _, cx| {
                        cx.stop_propagation();
                        this.open_menu(ShowMenu::Display, e.position, cx);
                    })),
            )
            .child(chip("pv-end", "x", "End Slide Show", cx).on_mouse_down(MouseButton::Left, move |_, _, cx| {
                cx.stop_propagation();
                end.edit(cx, |s| s.end_show());
            }));

        if show.see_all {
            let grid = self.grid(show, full_w, false, window, cx);
            return div().size_full().flex().flex_col().bg(c.bg).text_color(c.ink).child(top).child(div().flex_1().min_h_0().child(grid)).into_any_element();
        }

        // ---- the timer and the clock
        let (pause, reset) = (st.clone(), st.clone());
        let ink = c.ink;
        let timer_row = div()
            .h(px(36.0))
            .flex_none()
            .flex()
            .items_center()
            .gap(px(6.0))
            .child(div().text_size(px(22.0)).font_weight(gpui::FontWeight::SEMIBOLD).mr(px(4.0)).child(timer))
            .child(
                round("pv-pause", 28.0, paused, &c, if paused { icon("caret-right", 14.0, cx).text_color(c.on_accent).into_any_element() } else { bars(ink) })
                    .tooltip(Tooltip::text(if paused { "Resume the timer" } else { "Pause the timer" }))
                    .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                        cx.stop_propagation();
                        pause.edit(cx, |s| s.with_show(Show::toggle_pause));
                    }),
            )
            .child(round("pv-reset", 28.0, false, &c, icon("history", 14.0, cx).text_color(ink)).tooltip(Tooltip::text("Restart the timer")).on_mouse_down(
                MouseButton::Left,
                move |_, _, cx| {
                    cx.stop_propagation();
                    reset.edit(cx, |s| s.with_show(Show::reset_timer));
                },
            ))
            .child(div().flex_1())
            .child(div().text_size(px(15.0)).text_color(c.ink_soft).child(clock));

        // ---- the slide
        let stage = self.stage(show, aw, ah, false, window, cx);
        let measured = self.area.clone();
        let slide_area = div()
            .flex_1()
            .min_h_0()
            .relative()
            .child(
                canvas(
                    move |b, window, _| {
                        if measured.get() != b {
                            measured.set(b);
                            window.refresh();
                        }
                    },
                    |_, _, _, _| {},
                )
                .absolute()
                .size_full(),
            )
            .child(div().absolute().size_full().flex().items_center().justify_center().child(stage));

        // ---- the tools under it
        let glyph = |name: &str, active: bool, cx: &mut Context<Self>| icon(name, 16.0, cx).text_color(if active { c.on_accent } else { ink }).into_any_element();
        let pens_on = show.pointer != Pointer::Arrow;
        let zoomed = show.zoom.is_some() || show.zoom_pick;
        let (see, zoom, black) = (st.clone(), st.clone(), st.clone());
        let tools = div()
            .h(px(44.0))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .gap(px(10.0))
            .child(round("pv-pens", 36.0, pens_on, &c, glyph("drawing", pens_on, cx)).tooltip(Tooltip::text("Pen and laser pointer tools")).on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, e: &gpui::MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    this.open_menu(ShowMenu::Pen, e.position, cx);
                }),
            ))
            .child(round("pv-all", 36.0, show.see_all, &c, glyph("arrange-all", show.see_all, cx)).tooltip(Tooltip::text("See all slides")).on_mouse_down(
                MouseButton::Left,
                move |_, _, cx| {
                    cx.stop_propagation();
                    see.edit(cx, |s| s.with_show(|show| show.see_all = !show.see_all));
                },
            ))
            .child(round("pv-zoom", 36.0, zoomed, &c, glyph("zoom-in", zoomed, cx)).tooltip(Tooltip::text("Zoom into the slide")).on_mouse_down(
                MouseButton::Left,
                move |_, _, cx| {
                    cx.stop_propagation();
                    zoom.edit(cx, |s| s.with_show(toggle_zoom));
                },
            ))
            .child(
                round("pv-black", 36.0, show.black, &c, glyph("eye-off", show.black, cx))
                    .tooltip(Tooltip::text("Black or unblack the slide show"))
                    .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                        cx.stop_propagation();
                        black.edit(cx, |s| s.with_show(Show::toggle_black));
                    }),
            )
            .child(
                round("pv-subtitles", 36.0, false, &c, div().text_size(px(11.0)).font_weight(gpui::FontWeight::BOLD).text_color(c.ink_faint).child("CC"))
                    .tooltip(Tooltip::text("Subtitles are not available yet")),
            )
            .child(round("pv-more", 36.0, false, &c, dots(ink)).tooltip(Tooltip::text("More slide show options")).on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, e: &gpui::MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    this.open_menu(ShowMenu::More, e.position, cx);
                }),
            ));

        // ---- back, where we are, on
        let (back, on) = (st.clone(), st.clone());
        let share = if total == 0 { 0.0 } else { (show.slide + 1) as f32 / total as f32 };
        let label = if show.ended { "End of slide show".to_string() } else { format!("Slide {} of {}", show.slide + 1, total) };
        let nav = div()
            .h(px(52.0))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .gap(px(16.0))
            .child(round("pv-prev", 36.0, false, &c, glyph("caret-left", false, cx)).border_1().border_color(c.line).tooltip(Tooltip::text("Previous")).on_mouse_down(
                MouseButton::Left,
                move |_, _, cx| {
                    cx.stop_propagation();
                    back.edit(cx, |s| s.show_step(false));
                },
            ))
            .child(
                div()
                    .w(px(160.0))
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(6.0))
                    .child(div().text_size(px(13.0)).child(label))
                    .child(div().w(px(160.0)).h(px(3.0)).rounded_full().bg(c.line_soft).child(div().h_full().w(px(160.0 * share)).rounded_full().bg(c.accent))),
            )
            .child(round("pv-next", 36.0, false, &c, glyph("caret-right", false, cx)).border_1().border_color(c.line).tooltip(Tooltip::text("Next")).on_mouse_down(
                MouseButton::Left,
                move |_, _, cx| {
                    cx.stop_propagation();
                    on.edit(cx, |s| s.show_step(true));
                },
            ));

        let left = div().w(px(full_w * self.split - 22.0)).h_full().flex().flex_col().gap(px(6.0)).child(timer_row).child(slide_area).child(tools).child(nav);

        let divider = div()
            .id("pv-divider")
            .w(px(12.0))
            .h_full()
            .flex()
            .justify_center()
            .cursor(gpui::CursorStyle::ResizeLeftRight)
            .child(div().w(px(2.0)).h_full().rounded_full().bg(if self.dragging_split { c.accent } else { c.line_soft }))
            .on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, cx| {
                cx.stop_propagation();
                this.dragging_split = true;
                cx.notify();
            }));

        // ---- the next slide and the notes
        let next: AnyElement = match &self.next {
            Some((_, _, _, image)) if !show.ended => div()
                .w(px(next_w))
                .h(px(next_w * ratio))
                .flex_none()
                .rounded(px(metrics::PANEL_RADIUS))
                .overflow_hidden()
                .border_1()
                .border_color(c.line)
                .child(img(image.clone()).size_full())
                .into_any_element(),
            _ => div()
                .w(px(next_w))
                .h(px(next_w * ratio))
                .flex_none()
                .rounded(px(metrics::PANEL_RADIUS))
                .bg(c.surface_2)
                .border_1()
                .border_color(c.line_soft)
                .flex()
                .items_center()
                .justify_center()
                .text_color(c.ink_soft)
                .child("End of slide show")
                .into_any_element(),
        };
        let empty = notes.trim().is_empty();
        let notes_size = self.notes_size;
        let side_cell = self.side.clone();
        let right = div()
            .flex_1()
            .min_w_0()
            .h_full()
            .relative()
            .pl(px(8.0))
            .child(
                canvas(
                    move |b, window, _| {
                        if side_cell.get() != b {
                            side_cell.set(b);
                            window.refresh();
                        }
                    },
                    |_, _, _, _| {},
                )
                .absolute()
                .size_full(),
            )
            .flex()
            .flex_col()
            .gap(px(8.0))
            .child(div().h(px(36.0)).flex_none().flex().items_end().text_size(px(text::SMALL)).text_color(c.ink_soft).child("Next slide"))
            .child(next)
            .child(
                div()
                    .id("pv-notes")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .rounded(px(metrics::PANEL_RADIUS))
                    .bg(c.surface)
                    .border_1()
                    .border_color(c.line_soft)
                    .p(px(14.0))
                    .text_size(px(notes_size))
                    .line_height(gpui::relative(1.4))
                    .text_color(if empty { c.ink_soft } else { c.ink })
                    .child(if empty { "No notes.".to_string() } else { notes }),
            )
            .child(
                div()
                    .flex_none()
                    .flex()
                    .justify_end()
                    .gap(px(6.0))
                    .child(round("pv-bigger", 30.0, false, &c, icon("grow-font", 14.0, cx).text_color(ink)).tooltip(Tooltip::text("Make the text larger")).on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, _, cx| {
                            cx.stop_propagation();
                            this.notes_size = (this.notes_size + 2.0).min(48.0);
                            cx.notify();
                        }),
                    ))
                    .child(round("pv-smaller", 30.0, false, &c, icon("shrink-font", 14.0, cx).text_color(ink)).tooltip(Tooltip::text("Make the text smaller")).on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, _, cx| {
                            cx.stop_propagation();
                            this.notes_size = (this.notes_size - 2.0).max(10.0);
                            cx.notify();
                        }),
                    )),
            );

        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(c.bg)
            .text_color(c.ink)
            .child(top)
            .child(div().flex_1().min_h_0().flex().px(px(16.0)).pt(px(8.0)).pb(px(6.0)).child(left).child(divider).child(right))
            .into_any_element()
    }
}

impl Render for SlideShow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        for image in self.retired.drain(..) {
            let _ = window.drop_image(image);
        }
        for image in self.tiles.retired.drain(..) {
            let _ = window.drop_image(image);
        }
        let show = self.state().read(cx).show.clone();
        // The audience's window goes when Presenter View does.
        if self.extra && !show.as_ref().is_some_and(|s| s.mode == ShowMode::Presenter) {
            window.remove_window();
            return div().into_any_element();
        }
        let Some(show) = show else {
            if let Some((_, _, _, image)) = self.current.take() {
                self.retired.push(image);
            }
            if let Some(image) = self.previous.take() {
                self.retired.push(image);
            }
            if let Some((_, _, _, image)) = self.next.take() {
                self.retired.push(image);
            }
            self.menu = None;
            self.moved_at = None;
            return div().into_any_element();
        };
        if !self.focus.is_focused(window) && (!self.extra || window.is_window_active()) {
            window.focus(&self.focus, cx);
        }
        let role = self.role(&show);
        let size = window.viewport_size();
        let (full_w, full_h) = (f32::from(size.width), f32::from(size.height));
        let body: AnyElement = match role {
            Role::Audience => {
                let stage = self.stage(&show, full_w, full_h, true, window, cx);
                // With Presenter View on, the grid is the presenter's; the
                // audience keeps the slide.
                let grid = (show.see_all && show.mode != ShowMode::Presenter).then(|| self.grid(&show, full_w, true, window, cx));
                let toolbar = self.toolbar(&show, cx);
                div()
                    .size_full()
                    .bg(gpui::black())
                    .child(stage)
                    .children(grid.map(|g| div().absolute().top_0().left_0().size_full().child(g)))
                    .children(toolbar)
                    .into_any_element()
            }
            Role::Reading => {
                let stage = self.stage(&show, full_w, (full_h - 70.0).max(50.0), true, window, cx);
                div().flex_1().min_h_0().flex().justify_center().bg(gpui::black()).child(stage).into_any_element()
            }
            Role::Presenter => self.presenter(&show, window, cx),
        };
        let font = cx.theme().font.clone();
        let root = div()
            .id("slideshow")
            .key_context("SlideShow")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key_down))
            .occlude()
            .font_family(font)
            .on_mouse_move(cx.listener(|this, e: &gpui::MouseMoveEvent, window, cx| {
                if this.dragging_split {
                    if e.pressed_button == Some(MouseButton::Left) {
                        let width = f32::from(window.viewport_size().width).max(1.0);
                        this.split = (f32::from(e.position.x) / width).clamp(0.4, 0.8);
                    } else {
                        this.dragging_split = false;
                    }
                }
                this.moved(cx);
            }))
            .on_mouse_up(MouseButton::Left, cx.listener(|this, _, _, cx| {
                if this.dragging_split {
                    this.dragging_split = false;
                    cx.notify();
                }
            }));
        let mut root = match role {
            Role::Audience | Role::Presenter => root.absolute().top_0().left_0().size_full().child(body),
            Role::Reading => root.flex_1().min_h_0().flex().child(body),
        };
        if let Some((which, at)) = self.menu {
            let items = self.menu_items(which, &show);
            let me = cx.entity().downgrade();
            root = root.child(menu(
                at,
                items,
                move |_, cx| {
                    // After the click that closed it has been seen, so the
                    // slide under it knows not to go on.
                    let me = me.clone();
                    cx.defer(move |cx| {
                        let _ = me.update(cx, |this, cx| {
                            this.menu = None;
                            cx.notify();
                        });
                    });
                },
                cx,
            ));
        }
        root.into_any_element()
    }
}

impl SlideShow {
    /// The pictures Morph moves between: both slides without their paired
    /// shapes, and each pair drawn alone.
    fn build_morph(&self, from: usize, to: usize, device: u32, cx: &mut Context<Self>) -> Option<Morph> {
        let s = self.state().read(cx);
        let pairs = adk_core::transition::morph_pairs(s.pres.slide(from)?, s.pres.slide(to)?);
        let (before, _) = crate::pictures::slide_without(&s.pres, from, f64::from(device), false, pairs.iter().map(|p| p.0).collect())?;
        let (after, _) = crate::pictures::slide_without(&s.pres, to, f64::from(device), false, pairs.iter().map(|p| p.1).collect())?;
        let (sw, sh) = (s.pres.slide_size.cx.0.max(1) as f32, s.pres.slide_size.cy.0.max(1) as f32);
        let per_inch = f64::from(device) / (f64::from(sw) / 914_400.0);
        let one = |slide: usize, id: u32| {
            let (svg, (x, y, cw, ch)) = adk_render::svg::shapes(&s.pres, slide, &[id], per_inch)?;
            Some((crate::pictures::image_of(&svg)?, (x as f32 / sw, y as f32 / sh, cw as f32 / sw, ch as f32 / sh)))
        };
        let pairs = pairs
            .into_iter()
            .filter_map(|(a, b)| {
                let (ai, ab) = one(from, a)?;
                let (bi, bb) = one(to, b)?;
                Some((ai, ab, bi, bb))
            })
            .collect();
        Some(Morph { from, to, before, after, pairs })
    }
}

/// Zoom: out when zoomed in; otherwise the next click picks where.
fn toggle_zoom(show: &mut Show) {
    if show.zoom.is_some() || show.zoom_pick {
        show.zoom = None;
        show.zoom_pick = false;
    } else {
        show.zoom_pick = true;
    }
}

/// A menu row that is one change to the state.
fn row(state: &gpui::Entity<AppState>, label: &str, glyph: &str, checked: bool, f: impl Fn(&mut AppState) + 'static) -> MenuItem {
    let state = state.clone();
    MenuItem::new(SharedString::from(label.to_string())).icon(SharedString::from(glyph.to_string())).checked(checked).on_click(move |_, cx| state.edit(cx, |s| f(s)))
}

/// A menu row picking a pointer, ticked when it is the one in use.
fn tool(state: &gpui::Entity<AppState>, label: &str, glyph: &str, pointer: Pointer, current: Pointer) -> MenuItem {
    row(state, label, glyph, pointer == current, move |s| {
        s.with_show(|show| {
            show.pointer = pointer;
            show.zoom_pick = false;
        })
    })
}

/// A round button, filled with the accent while it is on.
fn round(id: &'static str, size: f32, active: bool, c: &Colours, child: impl IntoElement) -> gpui::Stateful<gpui::Div> {
    let (accent, hover) = (c.accent, c.hover);
    div()
        .id(id)
        .size(px(size))
        .flex_none()
        .rounded_full()
        .flex()
        .items_center()
        .justify_center()
        .when(active, move |d| d.bg(accent))
        .when(!active, move |d| d.hover(move |d| d.bg(hover)))
        .child(child)
}

/// Three dots: "more".
fn dots(colour: Hsla) -> AnyElement {
    div().flex().gap(px(3.0)).children((0..3).map(|_| div().size(px(4.0)).rounded_full().bg(colour))).into_any_element()
}

/// Two bars: "pause".
fn bars(colour: Hsla) -> AnyElement {
    div().flex().gap(px(3.0)).children((0..2).map(|_| div().w(px(3.0)).h(px(11.0)).rounded(px(1.0)).bg(colour))).into_any_element()
}

/// Presenter View: open the audience's window, full screen on a display
/// other than `presenter`'s when there is one and on the same display when
/// there is not. The browser has one window, so it has Presenter View alone.
pub fn open_audience(shared: Shared, presenter: Option<gpui::DisplayId>, cx: &mut gpui::App) -> bool {
    if cfg!(target_family = "wasm") {
        return false;
    }
    let displays = cx.displays();
    let other = displays.iter().find(|d| Some(d.id()) != presenter).cloned();
    let same_screen = other.is_none();
    let Some(display) = other.or_else(|| cx.primary_display()).or_else(|| displays.first().cloned()) else { return false };
    let options = gpui::WindowOptions {
        window_bounds: Some(gpui::WindowBounds::Fullscreen(display.bounds())),
        display_id: Some(display.id()),
        // On one screen the audience's window is the one in front, so the
        // keys go to it; on its own screen the presenter keeps them.
        focus: same_screen,
        titlebar: None,
        window_decorations: Some(gpui::WindowDecorations::Client),
        app_id: Some("alterion-open-deck".into()),
        ..Default::default()
    };
    let state = shared.state.clone();
    let opening = cx.open_window(options, move |window, cx| {
        cx.new(|cx| {
            let mut show = SlideShow::new(&shared, window, cx);
            show.extra = true;
            show
        })
    });
    cx.spawn(async move |cx| match opening.await {
        Ok(_) => cx.update(|cx| state.edit(cx, |s| s.with_show(|show| show.audience_window = true))),
        Err(why) => alterion_shell::applog::line(format_args!("audience window: could not open: {why:#}")),
    })
    .detach();
    true
}

#[cfg(all(test, not(target_family = "wasm")))]
mod tests {
    use super::*;

    /// A show of three slides in a window with no screen.
    fn open_show(mode: ShowMode, cx: &mut gpui::TestAppContext) -> (gpui::Entity<SlideShow>, &mut gpui::VisualTestContext) {
        cx.update(|cx| cx.set_global(alterion_shell::theme::Theme::new(alterion_shell::theme::Palette::Dark)));
        let (show, cx) = cx.add_window_view(|window, cx| {
            crate::named();
            let state = cx.new(|_| {
                let mut s = AppState::new();
                s.backstage = None;
                s.greetings.clear();
                s.new_slide(None);
                s.new_slide(None);
                s.start_show_as(0, mode);
                s
            });
            let shared = Shared { state, canvas_focus: cx.focus_handle(), notes: cx.new(|cx| alterion_shell::controls::TextInput::multi_line("", cx)) };
            SlideShow::new(&shared, window, cx)
        });
        cx.run_until_parked();
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
        (show, cx)
    }

    fn running(view: &gpui::Entity<SlideShow>, cx: &mut gpui::VisualTestContext) -> Option<Show> {
        view.read_with(cx, |v, cx| v.state().read(cx).show.clone())
    }

    #[gpui::test]
    fn presenter_view_keys_go_on_back_black_white_and_end(cx: &mut gpui::TestAppContext) {
        let (view, cx) = open_show(ShowMode::Presenter, cx);
        cx.simulate_keystrokes("right");
        assert_eq!(running(&view, cx).unwrap().slide, 1);
        cx.simulate_keystrokes("left");
        assert_eq!(running(&view, cx).unwrap().slide, 0);
        cx.simulate_keystrokes("3 enter");
        assert_eq!(running(&view, cx).unwrap().slide, 2);
        cx.simulate_keystrokes("b");
        assert!(running(&view, cx).unwrap().black);
        cx.simulate_keystrokes("w");
        let show = running(&view, cx).unwrap();
        assert!(show.white && !show.black);
        cx.simulate_keystrokes("ctrl-l");
        assert_eq!(running(&view, cx).unwrap().pointer, Pointer::Laser);
        cx.simulate_keystrokes("ctrl-i");
        assert_eq!(running(&view, cx).unwrap().pointer, Pointer::Highlighter);
        cx.simulate_keystrokes("g");
        assert!(running(&view, cx).unwrap().see_all);
        cx.simulate_keystrokes("escape");
        assert!(!running(&view, cx).unwrap().see_all, "Escape leaves the grid first");
        cx.simulate_keystrokes("escape");
        assert!(running(&view, cx).is_none());
    }

    #[gpui::test]
    fn the_editor_window_is_the_presenter_until_the_windows_swap(cx: &mut gpui::TestAppContext) {
        let (view, cx) = open_show(ShowMode::Presenter, cx);
        let role = |cx: &mut gpui::VisualTestContext| view.read_with(cx, |v, cx| v.role(v.state().read(cx).show.as_ref().unwrap()));
        assert_eq!(role(cx), Role::Presenter);
        view.update(cx, |v, cx| v.state().edit(cx, |s| s.with_show(|show| show.swapped = true)));
        assert_eq!(role(cx), Role::Audience);
        view.update(cx, |v, _| v.extra = true);
        assert_eq!(role(cx), Role::Presenter);
    }

    #[gpui::test]
    fn the_audience_toolbar_chevrons_move_through_the_show(cx: &mut gpui::TestAppContext) {
        let (view, cx) = open_show(ShowMode::Full, cx);
        cx.simulate_mouse_move(point(px(300.0), px(300.0)), None, Default::default());
        cx.run_until_parked();
        assert!(view.read_with(cx, |v, _| v.moved_at.is_some()), "moving the mouse brings the toolbar");
        // The toolbar sits bottom left: back, then on.
        let height = cx.update(|window, _| f32::from(window.viewport_size().height));
        let next = point(px(18.0 + 36.0 + 8.0 + 18.0), px(height - 18.0 - 18.0));
        cx.simulate_click(next, Default::default());
        assert_eq!(running(&view, cx).unwrap().slide, 1);
        let back = point(px(18.0 + 18.0), px(height - 18.0 - 18.0));
        cx.simulate_click(back, Default::default());
        assert_eq!(running(&view, cx).unwrap().slide, 0);
    }

    #[gpui::test]
    fn a_right_click_opens_the_show_menu_and_a_click_outside_only_closes_it(cx: &mut gpui::TestAppContext) {
        let (view, cx) = open_show(ShowMode::Full, cx);
        cx.simulate_event(gpui::MouseDownEvent { button: MouseButton::Right, position: point(px(400.0), px(300.0)), modifiers: Default::default(), click_count: 1, first_mouse: false });
        cx.run_until_parked();
        assert!(view.read_with(cx, |v, _| v.menu.is_some_and(|(m, _)| m == ShowMenu::Context)));
        cx.simulate_click(point(px(20.0), px(20.0)), Default::default());
        assert!(view.read_with(cx, |v, _| v.menu.is_none()));
        assert_eq!(running(&view, cx).unwrap().slide, 0, "the click that closed the menu did not go on");
    }
}
