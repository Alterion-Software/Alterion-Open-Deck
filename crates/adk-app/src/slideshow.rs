//! The slide show: the slides full screen, one at a time, with their
//! transitions and timings.
//!
//! Keys follow PowerPoint: Space, Enter, Right, Down, Page Down and N go
//! on; Backspace, Left, Up, Page Up and P go back; Home and End go to the
//! ends; a number then Enter goes to that slide; B or full stop blacks the
//! screen; Escape ends the show. A click goes on, a right click goes back.

use std::sync::Arc;
use std::time::Duration;

use gpui::{Context, FocusHandle, KeyDownEvent, MouseButton, RenderImage, Window, div, img, prelude::*, px};

use crate::state::{AppState, Edit};
use crate::workspace::Shared;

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
        }
    }

    fn state(&self) -> &gpui::Entity<AppState> {
        &self.shared.state
    }

    fn key_down(&mut self, event: &KeyDownEvent, _window: &mut Window, cx: &mut Context<Self>) {
        let key = event.keystroke.key.as_str();
        let state = self.state().clone();
        match key {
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
                    let elapsed = show.since.elapsed();
                    if let Some(after) = after
                        && elapsed >= after + length
                        && !show.black
                    {
                        this.shared.state.edit(cx, |s| s.show_step(true));
                    }
                    cx.notify();
                    let waiting = after.is_some() || elapsed < length + Duration::from_millis(50);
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
        if !self.focus.is_focused(window) {
            window.focus(&self.focus, cx);
        }
        let Some(show) = self.state().read(cx).show.clone() else {
            if let Some((_, _, _, image)) = self.current.take() {
                self.retired.push(image);
            }
            if let Some(image) = self.previous.take() {
                self.retired.push(image);
            }
            return div().into_any_element();
        };
        let size = window.viewport_size();
        let (vw, vh) = (f32::from(size.width), f32::from(size.height));
        let (w, h, generation) = {
            let s = self.state().read(cx);
            let ratio = s.pres.slide_size.cy.0 as f32 / s.pres.slide_size.cx.0.max(1) as f32;
            let w = vw.min(vh / ratio);
            (w, w * ratio, s.generation)
        };
        let device = (w * window.scale_factor()).round() as u32;
        let stale = self.current.as_ref().is_none_or(|(slide, g, d, _)| *slide != show.slide || *g != generation || *d != device);
        if stale {
            let drawn = {
                let s = self.state().read(cx);
                crate::pictures::slide(&s.pres, show.slide, f64::from(device), false)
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

        // Where the new slide is, and how opaque, partway through its entrance.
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
        let mut stage = div().relative().size_full().overflow_hidden().bg(gpui::black());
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
            stage = stage.child(
                div().absolute().left(px(x0 + dx)).top(px(y0 + dy)).w(px(w)).h(px(h)).opacity(alpha).child(img(image.clone()).size_full()),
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

        div()
            .id("slideshow")
            .key_context("SlideShow")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key_down))
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .occlude()
            .cursor(gpui::CursorStyle::Arrow)
            .on_mouse_down(MouseButton::Left, move |_, _, cx| state.edit(cx, |s| s.show_step(true)))
            .on_mouse_down(MouseButton::Right, move |_, _, cx| back.edit(cx, |s| s.show_step(false)))
            .child(stage)
            .into_any_element()
    }
}
