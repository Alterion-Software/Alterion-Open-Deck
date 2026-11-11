//! The slide show: the slides full screen, one at a time, with their
//! transitions and timings.
//!
//! Keys follow PowerPoint: Space, Enter, Right, Down, Page Down and N go
//! on; Backspace, Left, Up, Page Up and P go back; Home and End go to the
//! ends; a number then Enter goes to that slide; B or full stop blacks the
//! screen; Escape ends the show. A click goes on, a right click goes back.
//! Ctrl+P is the pen, Ctrl+L the laser pointer, Ctrl+A the arrow again, and
//! E erases the ink.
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

use std::sync::Arc;
use std::time::Duration;

use gpui::{Context, FocusHandle, KeyDownEvent, MouseButton, RenderImage, Window, div, img, prelude::*, px};

use crate::state::{AppState, Edit, Pointer, ShowMode};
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
    /// The next slide, for the presenter.
    next: Option<(usize, u64, Arc<RenderImage>)>,
    /// The pointer, in shares of the slide, for the laser.
    laser: Option<(f32, f32)>,
    /// Where the slide was last laid out, in window pixels.
    stage_box: (f32, f32, f32, f32),
    drawing: bool,
    mode: Option<ShowMode>,
    /// The audience's window on a second screen while the presenter has
    /// Presenter View on the first: always the full slide, never focused,
    /// closed when the show ends.
    audience: bool,
}

/// How long a transition runs when the slide does not say.
const DEFAULT_TRANSITION: Duration = Duration::from_millis(700);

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
            laser: None,
            stage_box: (0.0, 0.0, 1.0, 1.0),
            drawing: false,
            mode: None,
            audience: false,
        }
    }

    fn state(&self) -> &gpui::Entity<AppState> {
        &self.shared.state
    }

    fn key_down(&mut self, event: &KeyDownEvent, _window: &mut Window, cx: &mut Context<Self>) {
        let key = event.keystroke.key.as_str();
        let state = self.state().clone();
        if event.keystroke.modifiers.control || event.keystroke.modifiers.platform {
            let pointer = match key {
                "p" => Pointer::Pen,
                "l" => Pointer::Laser,
                "a" => Pointer::Arrow,
                _ => return,
            };
            state.edit(cx, |s| {
                if let Some(show) = s.show.as_mut() {
                    show.pointer = if show.pointer == pointer { Pointer::Arrow } else { pointer };
                }
            });
            cx.stop_propagation();
            return;
        }
        match key {
            "e" => state.edit(cx, |s| {
                if let Some(show) = s.show.as_mut() {
                    show.ink.clear();
                }
            }),
            "escape" | "-" => state.edit(cx, |s| s.end_show()),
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
            "b" | "." | "w" | "," => state.edit(cx, |s| {
                if let Some(show) = s.show.as_mut() {
                    show.black = !show.black;
                }
            }),
            k if k.len() == 1 && k.chars().all(|c| c.is_ascii_digit()) => self.typed.push_str(k),
            _ => return,
        }
        cx.stop_propagation();
    }

    /// Keep the frames coming while a transition runs or a timing waits.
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
                    if let Some(after) = after
                        && elapsed >= after + length
                        && !show.black
                    {
                        this.shared.state.edit(cx, |s| s.show_step(true));
                    }
                    cx.notify();
                    let presenter = show.mode == ShowMode::Presenter;
                    let waiting = after.is_some() || animating || presenter || elapsed < length + Duration::from_millis(50);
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
}

impl Render for SlideShow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        for image in self.retired.drain(..) {
            let _ = window.drop_image(image);
        }
        if !self.audience && !self.focus.is_focused(window) {
            window.focus(&self.focus, cx);
        }
        let mut show = self.state().read(cx).show.clone();
        if self.audience {
            match show.as_mut() {
                Some(show) if show.mode == ShowMode::Presenter => show.mode = ShowMode::Full,
                // The show ended, or left Presenter View: the screen is given back.
                _ => {
                    window.remove_window();
                    return div().into_any_element();
                }
            }
        }
        let Some(show) = show else {
            if let Some((_, _, _, image)) = self.current.take() {
                self.retired.push(image);
            }
            if let Some(image) = self.previous.take() {
                self.retired.push(image);
            }
            return div().into_any_element();
        };
        let size = window.viewport_size();
        let (full_w, full_h) = (f32::from(size.width), f32::from(size.height));
        // Where the slide goes: the whole window; Reading View, between the
        // title and status bars; the presenter, the left of the window.
        let (vw, vh) = match show.mode {
            ShowMode::Full => (full_w, full_h),
            ShowMode::Reading => (full_w, (full_h - 70.0).max(50.0)),
            ShowMode::Presenter => (full_w * 0.62, (full_h - 70.0).max(50.0)),
        };
        let (w, h, generation, ratio) = {
            let s = self.state().read(cx);
            let ratio = s.pres.slide_size.cy.0 as f32 / s.pres.slide_size.cx.0.max(1) as f32;
            let w = vw.min(vh / ratio);
            (w, w * ratio, s.generation, ratio)
        };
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
        if show.mode == ShowMode::Presenter {
            let next_index = (show.slide + 1..self.state().read(cx).pres.slides.len()).find(|i| !self.state().read(cx).pres.slides[*i].hidden);
            let fresh = self.next.as_ref().is_some_and(|(i, g, _)| Some(*i) == next_index && *g == generation);
            if !fresh {
                if let Some((_, _, old)) = self.next.take() {
                    self.retired.push(old);
                }
                if let Some(i) = next_index {
                    let s = self.state().read(cx);
                    if let Some((image, _)) = crate::pictures::slide(&s.pres, i, f64::from((full_w * 0.3 * window.scale_factor()) as u32), false) {
                        self.next = Some((i, generation, image));
                    }
                }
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
        let (x0, y0) = ((vw - w) / 2.0, (vh - h) / 2.0);
        self.stage_box = (x0, y0, w, h);
        self.mode = Some(show.mode);

        // Where the new slide is, and how opaque, partway through its entrance.
        // Morph is played as a cross-fade.
        let (dx, dy, alpha) = match kind.as_str() {
            "push" | "cover" | "pull" | "wipe" | "split" | "reveal" => {
                let off = 1.0 - t;
                match dir.as_str() {
                    "r" => (-w * off, 0.0, 1.0),
                    "u" => (0.0, h * off, 1.0),
                    "d" => (0.0, -h * off, 1.0),
                    _ => (w * off, 0.0, 1.0),
                }
            }
            "cut" | "" if transition.is_some() && kind == "cut" => (0.0, 0.0, 1.0),
            _ => (0.0, 0.0, t),
        };
        let fade_through_black = kind == "fade" && transition.as_ref().and_then(|t| t.dir.as_deref()) == Some("thruBlk");

        let state = self.state().clone();
        let back = self.state().clone();
        let mut stage = div().relative().w(px(vw)).h(px(vh)).flex_none().overflow_hidden().bg(gpui::black());
        if t < 1.0
            && let Some(prev) = self.previous.clone()
        {
            let prev_alpha = if fade_through_black { (1.0 - 2.0 * t).max(0.0) } else { 1.0 };
            let (px_, py_) = if kind == "push" { (dx - w * dx.signum(), dy - h * dy.signum()) } else { (0.0, 0.0) };
            stage = stage.child(
                div().absolute().left(px(x0 + px_)).top(px(y0 + py_)).w(px(w)).h(px(h)).opacity(prev_alpha).child(img(prev).size_full()),
            );
        }
        if let Some((_, _, _, image)) = &self.current {
            let alpha = if fade_through_black { ((t - 0.5) * 2.0).clamp(0.0, 1.0) } else { alpha };
            let click_ms = show.click_since.elapsed().as_millis() as u32;
            let fired: Vec<(u32, u32)> = show.fired.iter().map(|(id, at)| (*id, at.elapsed().as_millis() as u32)).collect();
            let mut slide = div().absolute().left(px(x0 + dx)).top(px(y0 + dy)).w(px(w)).h(px(h)).opacity(alpha).child(img(image.clone()).size_full());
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
                    let mut morph = div().absolute().left(px(x0)).top(px(y0)).w(px(w)).h(px(h)).bg(gpui::black());
                    morph = morph.child(div().absolute().size_full().opacity(1.0 - ease).child(img(m.before.clone()).size_full()));
                    morph = morph.child(div().absolute().size_full().opacity(ease).child(img(m.after.clone()).size_full()));
                    for (a, ab, b, bb) in &m.pairs {
                        let mix = |p: f32, q: f32| p + (q - p) * ease;
                        let (bx, by, bw, bh) = (mix(ab.0, bb.0) * w, mix(ab.1, bb.1) * h, mix(ab.2, bb.2) * w, mix(ab.3, bb.3) * h);
                        let at = || div().absolute().left(px(bx)).top(px(by)).w(px(bw)).h(px(bh));
                        morph = morph.child(at().opacity(1.0 - ease).child(img(a.clone()).size_full()));
                        morph = morph.child(at().opacity(ease).child(img(b.clone()).size_full()));
                    }
                    stage = stage.child(morph);
                }
                _ => stage = stage.child(slide),
            }
        }
        // Ink and the laser.
        let (bx, by) = (x0, y0);
        let strokes = show.ink.clone();
        if !strokes.is_empty() {
            stage = stage.child(
                gpui::canvas(
                    |_, _, _| {},
                    move |bounds, _, window, _| {
                        for stroke in &strokes {
                            if stroke.len() < 2 {
                                continue;
                            }
                            let mut path = gpui::PathBuilder::stroke(px(3.0));
                            let at = |(sx, sy): (f32, f32)| gpui::point(bounds.origin.x + px(bx + sx * w), bounds.origin.y + px(by + sy * h));
                            path.move_to(at(stroke[0]));
                            for p in &stroke[1..] {
                                path.line_to(at(*p));
                            }
                            if let Ok(path) = path.build() {
                                window.paint_path(path, gpui::rgb(0xE81123));
                            }
                        }
                    },
                )
                .absolute()
                .size_full(),
            );
        }
        if show.pointer == Pointer::Laser
            && let Some((lx, ly)) = self.laser
        {
            stage = stage.child(
                div().absolute().left(px(bx + lx * w - 7.0)).top(px(by + ly * h - 7.0)).size(px(14.0)).rounded_full().bg(gpui::rgb(0xFF2020)).border_2().border_color(gpui::rgba(0xFF808080)),
            );
        }
        if show.ended {
            stage = stage.child(
                div()
                    .absolute()
                    .size_full()
                    .bg(gpui::black())
                    .flex()
                    .justify_center()
                    .pt(px(24.0))
                    .text_color(gpui::white())
                    .text_size(px(16.0))
                    .child("End of slide show, click to exit."),
            );
        } else if show.black {
            stage = stage.child(div().absolute().size_full().bg(gpui::black()));
        }

        let pointer = show.pointer;
        let down = self.state().clone();
        let root = div()
            .id("slideshow")
            .key_context("SlideShow")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key_down))
            .occlude()
            .cursor(match pointer {
                Pointer::Arrow => gpui::CursorStyle::Arrow,
                Pointer::Pen => gpui::CursorStyle::Crosshair,
                Pointer::Laser => gpui::CursorStyle::Crosshair,
            })
            .on_mouse_down(MouseButton::Left, cx.listener(move |this, e: &gpui::MouseDownEvent, _, cx| {
                if pointer == Pointer::Pen {
                    let at = this.share_of(e.position);
                    this.drawing = true;
                    down.edit(cx, |s| {
                        if let Some(show) = s.show.as_mut() {
                            show.ink.push(vec![at]);
                        }
                    });
                } else {
                    // A click on a trigger plays its effects, on a video or
                    // audio plays it; anywhere else goes on.
                    let at = this.share_of(e.position);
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
                    this.tick(cx);
                    if !played {
                        state.edit(cx, |s| s.show_step(true));
                    }
                }
            }))
            .on_mouse_move(cx.listener(|this, e: &gpui::MouseMoveEvent, _, cx| {
                let at = this.share_of(e.position);
                let pointer = this.state().read(cx).show.as_ref().map(|s| s.pointer);
                if pointer == Some(Pointer::Laser) {
                    this.laser = Some(at);
                    cx.notify();
                } else if pointer == Some(Pointer::Pen) && this.drawing && e.pressed_button == Some(MouseButton::Left) {
                    this.state().edit(cx, |s| {
                        if let Some(stroke) = s.show.as_mut().and_then(|show| show.ink.last_mut()) {
                            stroke.push(at);
                        }
                    });
                }
            }))
            .on_mouse_up(MouseButton::Left, cx.listener(|this, _, _, _| this.drawing = false))
            .on_mouse_down(MouseButton::Right, move |_, _, cx| back.edit(cx, |s| s.show_step(false)));

        match show.mode {
            ShowMode::Full => root.absolute().top_0().left_0().size_full().child(stage).into_any_element(),
            ShowMode::Reading => root.flex_1().min_h_0().flex().justify_center().bg(gpui::black()).child(stage).into_any_element(),
            ShowMode::Presenter => {
                let s = self.state().read(cx);
                let total = s.pres.slides.len();
                let notes = s.pres.slide(show.slide).map(|sl| sl.notes_text()).unwrap_or_default();
                let secs = show.started.elapsed().as_secs();
                let on_slide = show.since.elapsed().as_secs();
                let clock = chrono::Local::now().format("%H:%M").to_string();
                let next: gpui::AnyElement = match &self.next {
                    Some((_, _, image)) => div().w(px(full_w * 0.3)).h(px(full_w * 0.3 * ratio)).child(img(image.clone()).size_full()).into_any_element(),
                    None => div().text_color(gpui::rgb(0xAAAAAA)).child("End of slide show").into_any_element(),
                };
                let tool = |id: &'static str, label: &'static str, p: Pointer| {
                    let st = self.state().clone();
                    div()
                        .id(id)
                        .px(px(8.0))
                        .py(px(3.0))
                        .rounded(px(3.0))
                        .when(pointer == p, |d| d.bg(gpui::rgb(0x3A3A3A)))
                        .hover(|d| d.bg(gpui::rgb(0x333333)))
                        .child(label)
                        .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                            cx.stop_propagation();
                            st.edit(cx, |s| {
                                if let Some(show) = s.show.as_mut() {
                                    show.pointer = p;
                                }
                            });
                        })
                        .into_any_element()
                };
                let tools = vec![tool("pv-arrow", "Arrow", Pointer::Arrow), tool("pv-pen", "Pen", Pointer::Pen), tool("pv-laser", "Laser", Pointer::Laser)];
                root.absolute()
                    .top_0()
                    .left_0()
                    .size_full()
                    .bg(gpui::rgb(0x1E1E1E))
                    .text_color(gpui::white())
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .h(px(40.0))
                            .px(px(14.0))
                            .flex()
                            .items_center()
                            .gap(px(18.0))
                            .child(format!("{:02}:{:02}:{:02}", secs / 3600, secs / 60 % 60, secs % 60))
                            .child(div().text_color(gpui::rgb(0xAAAAAA)).child(format!("this slide {}:{:02}", on_slide / 60, on_slide % 60)))
                            .child(div().text_color(gpui::rgb(0xAAAAAA)).child(clock))
                            .child(div().flex_1())
                            .children(tools),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_h_0()
                            .flex()
                            .child(stage)
                            .child(
                                div()
                                    .flex_1()
                                    .p(px(14.0))
                                    .flex()
                                    .flex_col()
                                    .gap(px(10.0))
                                    .child(div().text_color(gpui::rgb(0xAAAAAA)).child("Next"))
                                    .child(next)
                                    .child(div().text_color(gpui::rgb(0xAAAAAA)).child("Notes"))
                                    .child(div().id("pv-notes").flex_1().overflow_y_scroll().text_size(px(18.0)).child(if notes.is_empty() { "No notes.".to_string() } else { notes })),
                            ),
                    )
                    .child(
                        div()
                            .h(px(30.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(format!("Slide {} of {}", show.slide + 1, total)),
                    )
                    .into_any_element()
            }
        }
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

    /// A window position as shares of the slide.
    fn share_of(&self, p: gpui::Point<gpui::Pixels>) -> (f32, f32) {
        let (x0, y0, w, h) = self.stage_box;
        let top = match self.state_mode() {
            Some(ShowMode::Presenter) => 40.0,
            Some(ShowMode::Reading) => 36.0,
            _ => 0.0,
        };
        ((f32::from(p.x) - x0) / w.max(1.0), (f32::from(p.y) - top - y0) / h.max(1.0))
    }

    fn state_mode(&self) -> Option<ShowMode> {
        self.mode
    }
}

/// Presenter View with a second screen: open the audience's window full
/// screen on a display other than `presenter`'s. Nothing happens with one
/// screen, where Presenter View keeps the slide in its own window.
pub fn open_audience(shared: Shared, presenter: Option<gpui::DisplayId>, cx: &mut gpui::App) -> bool {
    let displays = cx.displays();
    if displays.len() < 2 {
        return false;
    }
    let Some(display) = displays.iter().find(|d| Some(d.id()) != presenter).cloned() else { return false };
    let options = gpui::WindowOptions {
        window_bounds: Some(gpui::WindowBounds::Fullscreen(display.bounds())),
        display_id: Some(display.id()),
        focus: false,
        titlebar: None,
        window_decorations: Some(gpui::WindowDecorations::Client),
        app_id: Some("alterion-open-deck".into()),
        ..Default::default()
    };
    let opening = cx.open_window(options, move |window, cx| {
        cx.new(|cx| {
            let mut show = SlideShow::new(&shared, window, cx);
            show.audience = true;
            show
        })
    });
    cx.spawn(async move |_| {
        if let Err(why) = opening.await {
            alterion_shell::applog::line(format_args!("audience window: could not open: {why:#}"));
        }
    })
    .detach();
    true
}
