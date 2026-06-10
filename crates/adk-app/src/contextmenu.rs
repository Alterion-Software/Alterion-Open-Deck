//! Right-click menus: on the slide, on a shape, on text being typed, and on
//! a slide's thumbnail. Every row runs the same command its ribbon button
//! or key does.

use alterion_shell::floating::{MenuItem, menu};
use gpui::{App, Context, Window, div, point, prelude::*, px};

use crate::keymap::Action;
use crate::state::{AppState, ContextMenu, Dialog, Edit, View};
use crate::workspace::{Shared, run_action};

pub struct ContextMenuHost {
    shared: Shared,
}

impl ContextMenuHost {
    pub fn new(shared: &Shared, _window: &mut Window, cx: &mut Context<Self>) -> Self {
        cx.observe(&shared.state, |_, _, cx| cx.notify()).detach();
        Self { shared: shared.clone() }
    }
}

/// A row that runs an action as its key would, then closes the menu.
fn action(shared: &Shared, label: &str, glyph: &str, a: Action) -> MenuItem {
    let shared = shared.clone();
    MenuItem::new(label.to_string()).icon(glyph.to_string()).on_click(move |window, cx| {
        shared.state.edit(cx, |s| s.context_menu = None);
        run_action(&shared, a, window, cx);
    })
}

/// A row that is one change to the state.
fn change(shared: &Shared, label: &str, glyph: &str, f: impl Fn(&mut AppState) + 'static) -> MenuItem {
    let state = shared.state.clone();
    MenuItem::new(label.to_string()).icon(glyph.to_string()).on_click(move |_, cx| {
        state.edit(cx, |s| {
            s.context_menu = None;
            f(s)
        })
    })
}

fn canvas_items(shared: &Shared, cx: &App) -> Vec<MenuItem> {
    let s = shared.state.read(cx);
    let typing = s.editing.is_some();
    let shapes = s.selected.len();
    let mut items = Vec::new();
    // A misspelled word under the caret: its suggestions first.
    if let Some((a, b, word, suggestions)) = s.misspelling_at_caret() {
        if suggestions.is_empty() {
            items.push(MenuItem::new("(no suggestions)".to_string()).icon("info-circle".to_string()));
        }
        for suggestion in suggestions {
            let with = suggestion.clone();
            items.push(change(shared, &suggestion, "check", move |s| s.correct_word(a, b, &with)));
        }
        let (w1, w2) = (word.clone(), word.clone());
        items.push(change(shared, "Ignore All", "eye-off", move |s| s.ignore_word(&w1)));
        items.push(change(shared, "Add to Dictionary", "plus", move |s| s.add_word(&w2)));
        items.push(MenuItem::separator());
    }
    items.extend([
        action(shared, "Cut", "cut", Action::Cut),
        action(shared, "Copy", "copy", Action::Copy),
        action(shared, "Paste", "paste", Action::Paste),
    ]);
    if typing {
        items.push(MenuItem::separator());
        items.push(change(shared, "Font: Bold", "bold", |s| s.toggle_bold()));
        items.push(change(shared, "Font: Italic", "italic", |s| s.toggle_italic()));
        items.push(action(shared, "Link...", "link", Action::InsertLink));
        items.push(action(shared, "Select All", "select-all", Action::SelectAll));
        items.push(change(shared, "New Comment", "notes", |s| s.dialog = Some(Dialog::Comment(None))));
        return items;
    }
    if shapes == 0 {
        items.push(MenuItem::separator());
        items.push(change(shared, "New Slide", "plus", |s| s.new_slide(None)));
        items.push(change(shared, "Format Background...", "fill-color", |s| s.tab = crate::state::RibbonTab::Design));
        items.push(action(shared, "Select All", "select-all", Action::SelectAll));
        items.push(change(shared, "New Comment", "notes", |s| s.dialog = Some(Dialog::Comment(None))));
        return items;
    }
    items.push(action(shared, "Duplicate", "copy", Action::Duplicate));
    items.push(action(shared, "Delete", "trash", Action::Delete));
    items.push(MenuItem::separator());
    if shapes == 1 && s.table_focus.is_some_and(|(id, _, _)| s.selected == vec![id]) {
        items.push(change(shared, "Insert Row Above", "plus", |s| s.table_change(true, true, false)));
        items.push(change(shared, "Insert Row Below", "plus", |s| s.table_change(true, true, true)));
        items.push(change(shared, "Insert Column Left", "plus", |s| s.table_change(false, true, false)));
        items.push(change(shared, "Insert Column Right", "plus", |s| s.table_change(false, true, true)));
        items.push(change(shared, "Delete Row", "trash", |s| s.table_change(true, false, false)));
        items.push(change(shared, "Delete Column", "trash", |s| s.table_change(false, false, false)));
        items.push(MenuItem::separator());
    }
    if shapes == 1 && s.selected_shapes().first().is_some_and(|sh| matches!(sh, adk_core::shape::Shape::Sp(_))) {
        let id = s.selected[0];
        items.push(change(shared, "Edit Text", "shape-text", move |s| s.start_typing(id, None)));
    }
    if shapes >= 2 {
        items.push(action(shared, "Group", "group-by", Action::Group));
    }
    if s.selected_shapes().iter().any(|sh| matches!(sh, adk_core::shape::Shape::Group(_))) {
        items.push(action(shared, "Ungroup", "group-by", Action::Ungroup));
    }
    items.push(change(shared, "Bring to Front", "move", |s| s.reorder(adk_core::edit::Order::Front)));
    items.push(change(shared, "Send to Back", "move", |s| s.reorder(adk_core::edit::Order::Back)));
    items.push(MenuItem::separator());
    items.push(action(shared, "Link...", "link", Action::InsertLink));
    if shapes == 1 {
        items.push(change(shared, "Edit Alt Text...", "tag", |s| s.dialog = Some(Dialog::AltText)));
        items.push(change(shared, "Size and Position...", "scale", |s| s.dialog = Some(Dialog::ShapeSize)));
    }
    items.push(change(shared, "Format Shape", "shapes", |s| s.tab = crate::state::RibbonTab::ShapeFormat));
    items
}

fn thumb_items(shared: &Shared, slide: usize, cx: &App) -> Vec<MenuItem> {
    let s = shared.state.read(cx);
    let hidden = s.pres.slide(slide).is_some_and(|sl| sl.hidden);
    let count = s.pres.slides.len();
    let mut items = vec![
        action(shared, "Cut", "cut", Action::Cut),
        action(shared, "Copy", "copy", Action::Copy),
        action(shared, "Paste", "paste", Action::Paste),
        MenuItem::separator(),
        change(shared, "New Slide", "plus", |s| s.new_slide(None)),
        change(shared, "Duplicate Slide", "copy", move |s| s.duplicate_slide(slide)),
        change(shared, "Delete Slide", "trash", move |s| s.delete_slide(slide)),
        MenuItem::separator(),
        change(shared, if hidden { "Unhide Slide" } else { "Hide Slide" }, if hidden { "eye" } else { "eye-off" }, move |s| s.toggle_hidden(slide)),
        change(shared, "Move Up", "caret-up", move |s| {
            if slide > 0 {
                s.move_slide(slide, slide - 1)
            }
        }),
        change(shared, "Move Down", "caret-down", move |s| {
            if slide + 1 < count {
                s.move_slide(slide, slide + 1)
            }
        }),
        MenuItem::separator(),
        change(shared, "Add Section", "plus", move |s| s.add_section(slide)),
    ];
    let section = (!s.pres.sections.is_empty()).then(|| adk_core::sections::owners(&s.pres).get(slide).copied()).flatten();
    if let Some(index) = section {
        let sections = s.pres.sections.len();
        items.push(change(shared, "Rename Section...", "tag", move |s| s.dialog = Some(Dialog::RenameSection(index))));
        items.push(change(shared, "Remove Section", "x", move |s| s.remove_section(index, false)));
        items.push(change(shared, "Remove Section and Slides", "trash", move |s| s.remove_section(index, true)));
        if index > 0 {
            items.push(change(shared, "Move Section Up", "caret-up", move |s| s.shift_section(index, true)));
        }
        if index + 1 < sections {
            items.push(change(shared, "Move Section Down", "caret-down", move |s| s.shift_section(index, false)));
        }
    }
    items.extend([
        MenuItem::separator(),
        change(shared, "Start Show Here", "next-over", move |s| s.start_show(slide)),
        change(shared, "Open in Normal View", "layout", |s| s.view = View::Normal),
    ]);
    items
}

impl Render for ContextMenuHost {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(open) = self.shared.state.read(cx).context_menu else {
            return div().into_any_element();
        };
        let (x, y) = open.position();
        let items = match open {
            ContextMenu::Canvas { .. } => canvas_items(&self.shared, cx),
            ContextMenu::Thumb { slide, .. } => thumb_items(&self.shared, slide, cx),
        };
        let state = self.shared.state.clone();
        div()
            .child(menu(point(px(x as f32), px(y as f32)), items, move |_, cx| state.edit(cx, |s| s.context_menu = None), cx))
            .into_any_element()
    }
}
