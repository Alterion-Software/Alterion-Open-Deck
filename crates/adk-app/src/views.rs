//! The Outline view and the Notes Page view.
//!
//! The outline is every slide's title and body text as boxes to type in,
//! one slide under another; typing changes the slide. The notes page is the
//! slide over its notes, as the notes page prints, with the notes to type in.

use std::sync::Arc;

use alterion_shell::controls::{TextInput, TextInputEvent};
use alterion_shell::theme::ActiveTheme;
use gpui::{Context, Entity, Focusable, RenderImage, ScrollHandle, Subscription, Window, div, img, prelude::*, px};

use crate::pictures::Thumbnails;
use crate::state::{AppState, Edit};
use crate::workspace::Shared;

/// One slide's boxes in the outline.
struct Row {
    title: Entity<TextInput>,
    body: Entity<TextInput>,
    _events: [Subscription; 2],
}

pub struct Outline {
    shared: Shared,
    rows: Vec<Row>,
    /// The deck's generation the boxes were last filled at.
    filled: Option<u64>,
    scroll: ScrollHandle,
}

impl Outline {
    pub fn new(shared: &Shared, _window: &mut Window, cx: &mut Context<Self>) -> Self {
        cx.observe(&shared.state, |_, _, cx| cx.notify()).detach();
        Self { shared: shared.clone(), rows: Vec::new(), filled: None, scroll: ScrollHandle::new() }
    }

    fn state(&self) -> &Entity<AppState> {
        &self.shared.state
    }

    fn texts(s: &AppState, index: usize) -> (String, String) {
        let Some(slide) = s.pres.slide(index) else { return Default::default() };
        let (t, b) = adk_core::edit::outline_shapes(slide);
        let text = |id: Option<u32>| id.and_then(|id| slide.shape(id)).and_then(|sh| sh.text()).map(|b| b.plain_text()).unwrap_or_default();
        (text(t), text(b))
    }

    /// Make a box per slide and fill them from the deck, leaving alone the
    /// box being typed in.
    fn sync(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (count, generation) = {
            let s = self.state().read(cx);
            (s.pres.slides.len(), s.generation)
        };
        while self.rows.len() < count {
            let index = self.rows.len();
            let make = |placeholder: &str, multi: bool, cx: &mut Context<Self>| {
                cx.new(|cx| if multi { TextInput::multi_line(placeholder.to_string(), cx) } else { TextInput::new(placeholder.to_string(), cx) })
            };
            let title = make("Slide title", false, cx);
            let body = make("Text", true, cx);
            let events = [title.clone(), body.clone()].map(|input| {
                let is_title = input == title;
                cx.subscribe_in(&input, window, move |this, input, event: &TextInputEvent, _, cx| {
                    if matches!(event, TextInputEvent::Changed) {
                        let text = input.read(cx).text().to_string();
                        this.state().edit(cx, |s| {
                            s.set_outline_live(index, is_title, &text);
                            s.slide = index;
                        });
                    }
                })
            });
            self.rows.push(Row { title, body, _events: events });
        }
        self.rows.truncate(count);
        if self.filled == Some(generation) {
            return;
        }
        self.filled = Some(generation);
        for (i, row) in self.rows.iter().enumerate() {
            let (title, body) = Self::texts(self.state().read(cx), i);
            for (input, text) in [(&row.title, title), (&row.body, body)] {
                let focused = input.read(cx).focus_handle(cx).is_focused(window);
                if !focused && input.read(cx).text() != text {
                    input.update(cx, |t, cx| t.set_text(text, cx));
                }
            }
        }
    }
}

impl Render for Outline {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.sync(window, cx);
        let c = *cx.colours();
        let current = self.state().read(cx).slide;
        let rows = self.rows.iter().enumerate().map(|(i, row)| {
            div()
                .flex()
                .gap(px(10.0))
                .py(px(6.0))
                .px(px(8.0))
                .rounded(px(4.0))
                .when(i == current, |d| d.bg(c.surface_2))
                .child(div().w(px(28.0)).text_size(px(12.0)).text_color(c.ink_soft).pt(px(6.0)).child((i + 1).to_string()))
                .child(
                    div()
                        .flex_1()
                        .flex()
                        .flex_col()
                        .gap(px(4.0))
                        .child(div().font_weight(gpui::FontWeight::SEMIBOLD).child(row.title.clone()))
                        .child(div().pl(px(16.0)).child(row.body.clone())),
                )
        });
        div()
            .id("outline")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .bg(c.surface)
            .p(px(16.0))
            .child(div().max_w(px(820.0)).mx_auto().flex().flex_col().gap(px(2.0)).children(rows))
    }
}

/// The Notes Page view: the current slide over its notes.
pub struct NotesPage {
    shared: Shared,
    cache: Thumbnails,
}

impl NotesPage {
    pub fn new(shared: &Shared, _window: &mut Window, cx: &mut Context<Self>) -> Self {
        cx.observe(&shared.state, |_, _, cx| cx.notify()).detach();
        Self { shared: shared.clone(), cache: Thumbnails::default() }
    }
}

impl Render for NotesPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.cache.sweep(window);
        let c = *cx.colours();
        let page_w = 560.0_f32;
        let slide_w = page_w - 80.0;
        let device = (slide_w * window.scale_factor()).round() as u32;
        let (image, slide_h): (Option<Arc<RenderImage>>, f32) = {
            let s = self.shared.state.read(cx);
            let h = crate::pictures::height_for(&s.pres, f64::from(slide_w)) as f32;
            (self.cache.get(&s.pres, s.slide, device), h)
        };
        div().id("notes-page").flex_1().min_h_0().overflow_y_scroll().bg(c.surface_3).py(px(24.0)).child(
            div()
                .w(px(page_w))
                .mx_auto()
                .bg(c.paper)
                .shadow_md()
                .p(px(40.0))
                .flex()
                .flex_col()
                .gap(px(24.0))
                .child(div().w(px(slide_w)).h(px(slide_h)).border_1().border_color(c.line).children(image.map(|i| img(i).w(px(slide_w)).h(px(slide_h)))))
                .child(div().min_h(px(320.0)).text_color(gpui::black()).child(self.shared.notes.clone())),
        )
    }
}
