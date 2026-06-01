//! The slide strip down the left of Normal view, and the Slide Sorter.
//!
//! Both are the same view: a list of slide pictures, one column in Normal
//! view and a grid filling the window in the sorter. A click goes to a
//! slide, a drag moves it, a right click offers the slide commands, and the
//! keyboard moves through them while the strip has the focus.

use std::cell::Cell;
use std::rc::Rc;

use alterion_shell::theme::ActiveTheme;
use gpui::{
    AnyElement, App, Bounds, Context, FocusHandle, KeyDownEvent, MouseButton, Pixels, ScrollHandle, Window, canvas, div, img,
    prelude::*, px,
};

use crate::pictures::Thumbnails;
use crate::state::{AppState, ContextMenu, Edit, View};
use crate::workspace::Shared;

/// The strip's width in Normal view.
const STRIP_W: f32 = 200.0;
/// A tile's width in the sorter.
const TILE_W: f32 = 220.0;

thread_local! {
    /// The strip's focus, so `Delete` and `Ctrl+D` know a slide is meant.
    static FOCUS: std::cell::RefCell<Option<FocusHandle>> = const { std::cell::RefCell::new(None) };
}

/// Whether the slide strip has the keyboard.
pub fn has_focus(window: &Window, _cx: &App) -> bool {
    FOCUS.with(|f| f.borrow().as_ref().is_some_and(|h| h.is_focused(window)))
}

pub struct Thumbs {
    shared: Shared,
    focus: FocusHandle,
    cache: Thumbnails,
    scroll: ScrollHandle,
    /// The slide being dragged, and the place it would drop.
    drag: Option<(usize, usize)>,
    /// Where each tile was drawn this frame, for a drag to find its place.
    tiles: Rc<Cell<Vec<Bounds<Pixels>>>>,
    shown_slide: usize,
}

impl Thumbs {
    pub fn new(shared: &Shared, _window: &mut Window, cx: &mut Context<Self>) -> Self {
        cx.observe(&shared.state, |_, _, cx| cx.notify()).detach();
        let focus = cx.focus_handle();
        FOCUS.with(|f| *f.borrow_mut() = Some(focus.clone()));
        Self {
            shared: shared.clone(),
            focus,
            cache: Thumbnails::default(),
            scroll: ScrollHandle::new(),
            drag: None,
            tiles: Rc::new(Cell::new(Vec::new())),
            shown_slide: usize::MAX,
        }
    }

    fn state(&self) -> &gpui::Entity<AppState> {
        &self.shared.state
    }

    fn key_down(&mut self, event: &KeyDownEvent, _window: &mut Window, cx: &mut Context<Self>) {
        let key = event.keystroke.key.as_str();
        let m = event.keystroke.modifiers;
        let sorter = self.state().read(cx).view == View::Sorter;
        let across = if sorter { self.columns() } else { 1 } as i32;
        let state = self.state().clone();
        let handled = match key {
            "up" if m.control => {
                state.edit(cx, |s| {
                    let i = s.slide;
                    if i > 0 {
                        s.move_slide(i, i - 1)
                    }
                });
                true
            }
            "down" if m.control => {
                state.edit(cx, |s| {
                    let i = s.slide;
                    s.move_slide(i, i + 1)
                });
                true
            }
            "up" => {
                state.edit(cx, |s| s.step_slide(-across));
                true
            }
            "down" => {
                state.edit(cx, |s| s.step_slide(across));
                true
            }
            "left" if sorter => {
                state.edit(cx, |s| s.step_slide(-1));
                true
            }
            "right" if sorter => {
                state.edit(cx, |s| s.step_slide(1));
                true
            }
            "home" => {
                state.edit(cx, |s| s.go_to_slide(0));
                true
            }
            "end" => {
                state.edit(cx, |s| {
                    let last = s.pres.slides.len() - 1;
                    s.go_to_slide(last)
                });
                true
            }
            "enter" if sorter => {
                state.edit(cx, |s| s.view = View::Normal);
                true
            }
            "enter" => {
                state.edit(cx, |s| s.new_slide(None));
                true
            }
            "backspace" => {
                state.edit(cx, |s| {
                    let i = s.slide;
                    s.delete_slide(i)
                });
                true
            }
            _ => false,
        };
        if handled {
            cx.stop_propagation();
        }
    }

    fn columns(&self) -> usize {
        let tiles = self.tiles.take();
        let first_top = tiles.first().map(|b| b.origin.y);
        let n = tiles.iter().take_while(|b| Some(b.origin.y) == first_top).count().max(1);
        self.tiles.set(tiles);
        n
    }

    /// The place a drop at `y` (or `x`, `y` in the sorter) goes.
    fn drop_place(&self, x: Pixels, y: Pixels) -> usize {
        let tiles = self.tiles.take();
        let mut place = tiles.len();
        for (i, b) in tiles.iter().enumerate() {
            let in_row = y < b.origin.y + b.size.height;
            if in_row && (y < b.origin.y + b.size.height / 2.0 || x < b.origin.x + b.size.width / 2.0) {
                place = i;
                break;
            }
        }
        self.tiles.set(tiles);
        place
    }
}

impl Render for Thumbs {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.cache.sweep(window);
        let c = *cx.colours();
        let (count, current, sorter, hidden, transitions) = {
            let s = self.state().read(cx);
            (
                s.pres.slides.len(),
                s.slide,
                s.view == View::Sorter,
                s.pres.slides.iter().map(|sl| sl.hidden).collect::<Vec<_>>(),
                s.pres.slides.iter().map(|sl| sl.transition.is_some()).collect::<Vec<_>>(),
            )
        };
        self.cache.trim(count);
        if self.shown_slide != current {
            self.shown_slide = current;
            // Section headings are children of the list too.
            let headings = {
                let s = self.state().read(cx);
                if s.pres.sections.is_empty() {
                    0
                } else {
                    let owner = adk_core::sections::owners(&s.pres);
                    (0..=current.min(owner.len().saturating_sub(1))).filter(|i| *i == 0 || owner[*i] != owner[*i - 1]).count()
                }
            };
            self.scroll.scroll_to_item(current + headings);
        }
        let width = if sorter { TILE_W } else { STRIP_W - 46.0 };
        let device = (width * window.scale_factor()).round() as u32;
        let height = {
            let s = self.state().read(cx);
            crate::pictures::height_for(&s.pres, f64::from(width)) as f32
        };

        let mut tiles: Vec<AnyElement> = Vec::new();
        let positions = self.tiles.clone();
        positions.set(Vec::new());
        // Where each section starts, with its name and how many slides it holds.
        let section_starts: Vec<Option<(usize, String, usize)>> = {
            let s = self.state().read(cx);
            let owner = adk_core::sections::owners(&s.pres);
            (0..count)
                .map(|i| {
                    let o = *owner.get(i)?;
                    (!s.pres.sections.is_empty() && (i == 0 || owner.get(i - 1) != Some(&o)))
                        .then(|| (o, s.pres.sections.get(o).map(|x| x.name.clone()).unwrap_or_default(), owner.iter().filter(|x| **x == o).count()))
                })
                .collect()
        };
        for i in 0..count {
            if let Some(Some((index, name, slides))) = section_starts.get(i).cloned() {
                let state = self.state().clone();
                tiles.push(
                    div()
                        .id(("section", index))
                        .when(sorter, |d| d.w_full())
                        .px(px(8.0))
                        .pt(px(8.0))
                        .pb(px(2.0))
                        .flex()
                        .gap(px(6.0))
                        .text_size(px(11.0))
                        .text_color(c.ink_soft)
                        .child(div().font_weight(gpui::FontWeight::SEMIBOLD).child(name))
                        .child(div().text_color(c.ink_faint).child(format!("({slides})")))
                        .on_mouse_down(MouseButton::Right, move |event, _, cx| {
                            let (x, y) = (f64::from(f32::from(event.position.x)), f64::from(f32::from(event.position.y)));
                            state.edit(cx, |s| {
                                s.go_to_slide(i);
                                s.context_menu = Some(ContextMenu::Thumb { x, y, slide: i });
                            });
                            cx.stop_propagation();
                        })
                        .into_any_element(),
                );
            }
            let image = {
                let s = self.shared.state.read(cx);
                self.cache.get(&s.pres, i, device)
            };
            let state = self.state().clone();
            let state_menu = self.state().clone();
            let active = i == current;
            let this = cx.entity().downgrade();
            let this_up = cx.entity().downgrade();
            let positions = positions.clone();
            let gap_before = self.drag.is_some_and(|(from, to)| to == i && from != i && from + 1 != i);
            let tile = div()
                .id(("thumb", i))
                .relative()
                .flex()
                .gap(px(6.0))
                .when(sorter, |d| d.flex_col())
                .p(px(6.0))
                .rounded(px(4.0))
                .when(gap_before, |d| if sorter { d.border_l_2().border_color(c.accent) } else { d.border_t_2().border_color(c.accent) })
                .on_mouse_down(MouseButton::Left, move |event, window, cx| {
                    window.focus(&FOCUS.with(|f| f.borrow().clone()).expect("strip focus"), cx);
                    let double = event.click_count >= 2;
                    state.edit(cx, |s| {
                        s.go_to_slide(i);
                        if double && s.view == View::Sorter {
                            s.view = View::Normal;
                        }
                    });
                    let _ = this.update(cx, |t, _| t.drag = Some((i, i)));
                })
                .on_mouse_up(MouseButton::Left, move |event, _, cx| {
                    let _ = this_up.update(cx, |t, cx| {
                        if let Some((from, _)) = t.drag.take() {
                            let to = t.drop_place(event.position.x, event.position.y);
                            let to = if to > from { to - 1 } else { to };
                            if to != from {
                                t.shared.state.edit(cx, |s| s.move_slide(from, to.min(s.pres.slides.len() - 1)));
                            }
                        }
                        cx.notify();
                    });
                })
                .on_mouse_down(MouseButton::Right, move |event, window, cx| {
                    window.focus(&FOCUS.with(|f| f.borrow().clone()).expect("strip focus"), cx);
                    let (x, y) = (f64::from(f32::from(event.position.x)), f64::from(f32::from(event.position.y)));
                    state_menu.edit(cx, |s| {
                        s.go_to_slide(i);
                        s.context_menu = Some(ContextMenu::Thumb { x, y, slide: i });
                    });
                    cx.stop_propagation();
                })
                .child(
                    div()
                        .w(px(22.0))
                        .flex()
                        .flex_col()
                        .items_end()
                        .gap(px(3.0))
                        .text_size(px(11.0))
                        .text_color(if active { c.accent_bright } else { c.ink_soft })
                        .when(sorter, |d| d.flex_row().w_full().justify_between())
                        .child(if hidden[i] { format!("({})", i + 1) } else { (i + 1).to_string() })
                        .when(transitions[i], |d| d.child(div().text_size(px(9.0)).text_color(c.ink_faint).child("\u{2605}"))),
                )
                .child(
                    div()
                        .w(px(width))
                        .h(px(height))
                        .flex_none()
                        .border_2()
                        .border_color(if active { c.accent } else { c.line })
                        .bg(c.paper)
                        .when(hidden[i], |d| d.opacity(0.5))
                        .children(image.map(|p| img(p).w(px(width - 4.0)).h(px(height - 4.0)))),
                )
                .child(
                    canvas(
                        move |b, _, _| {
                            let mut list = positions.take();
                            list.push(b);
                            positions.set(list);
                        },
                        |_, _, _, _| {},
                    )
                    .absolute()
                    .size_full(),
                );
            tiles.push(tile.into_any_element());
        }

        let this_move = cx.entity().downgrade();
        let state_bg = self.state().clone();
        div()
            .id("thumbs")
            .key_context("Thumbs")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key_down))
            .on_mouse_move(move |event, _, cx| {
                if event.pressed_button != Some(MouseButton::Left) {
                    return;
                }
                let _ = this_move.update(cx, |t, cx| {
                    if let Some((from, _)) = t.drag {
                        let to = t.drop_place(event.position.x, event.position.y);
                        t.drag = Some((from, to));
                        cx.notify();
                    }
                });
            })
            .on_mouse_down(MouseButton::Right, move |event, _, cx| {
                // Below the last slide: the menu offers New Slide.
                let (x, y) = (f64::from(f32::from(event.position.x)), f64::from(f32::from(event.position.y)));
                state_bg.edit(cx, |s| {
                    let slide = s.slide;
                    s.context_menu = Some(ContextMenu::Thumb { x, y, slide })
                });
            })
            .when(sorter, |d| d.flex_1())
            .when(!sorter, |d| d.w(px(STRIP_W)).flex_none().border_r_1().border_color(c.line))
            .h_full()
            .bg(c.surface)
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .p(px(8.0))
            .flex()
            .content_start()
            .when(sorter, |d| d.flex_wrap().gap(px(14.0)).p(px(18.0)))
            .when(!sorter, |d| d.flex_col().gap(px(4.0)))
            .children(tiles)
    }
}
