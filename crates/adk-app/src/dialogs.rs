//! Dialogs: the questions (unsaved work, recovery, overwrite, updates) and
//! the forms (Find and Replace, Insert Table, Link, Header and Footer, Slide
//! Size, Alt Text, Size and Position).

use alterion_shell::dialogs::{Answers, Shape, form_row, grow, hint, problem, sync_row, tick};
use gpui::{
    App, AppContext as _, ClickEvent, Context, Entity, FocusHandle, Focusable, FontWeight, Subscription, Window, div, prelude::*,
    px,
};

use crate::controls::{Button, TextInput, TextInputEvent};
use crate::state::{AppState, Dialog, Edit, PendingAction};
use crate::theme::ActiveTheme;
use crate::workspace::Shared;

/// A form's fields and switches, kept while its dialog is up.
enum Form {
    Plain,
    Find { what: Entity<TextInput>, with: Option<Entity<TextInput>> },
    Two { a: Entity<TextInput>, b: Entity<TextInput>, error: Option<String> },
    One { input: Entity<TextInput>, error: Option<String> },
    HeaderFooter { footer: Entity<TextInput>, date: bool, number: bool, use_footer: bool, skip_title: bool },
    SlideSize { w: Entity<TextInput>, h: Entity<TextInput>, error: Option<String> },
    Size { w: Entity<TextInput>, h: Entity<TextInput>, x: Entity<TextInput>, y: Entity<TextInput>, rot: Entity<TextInput>, error: Option<String> },
}

pub struct DialogHost {
    shared: Shared,
    focus: FocusHandle,
    open: Option<(Dialog, Form)>,
    subscriptions: Vec<Subscription>,
    picture: Option<Entity<crate::browser::FileBrowser>>,
}

/// EMU per inch, and per point.
const EMU_IN: f64 = 914_400.0;
const EMU_PT: f64 = 12_700.0;

fn inches(emu: i64) -> String {
    let v = emu as f64 / EMU_IN;
    let s = format!("{v:.2}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

/// A length typed in inches (or with `cm`, `mm`, `pt`, `in` after it) as EMU.
pub fn parse_length(text: &str) -> Option<i64> {
    let t = text.trim().to_ascii_lowercase().replace('"', "");
    let (number, unit) = match t.find(|c: char| c.is_ascii_alphabetic()) {
        Some(at) => (t[..at].trim().to_string(), t[at..].trim().to_string()),
        None => (t.clone(), "in".to_string()),
    };
    let v: f64 = number.parse().ok()?;
    let emu = match unit.as_str() {
        "in" | "" => v * EMU_IN,
        "cm" => v * 360_000.0,
        "mm" => v * 36_000.0,
        "pt" => v * EMU_PT,
        _ => return None,
    };
    (emu.is_finite() && emu >= 0.0).then_some(emu.round() as i64)
}

impl DialogHost {
    pub fn new(shared: &Shared, _window: &mut Window, cx: &mut Context<Self>) -> Self {
        cx.observe(&shared.state, |this, state, cx| {
            if state.read(cx).dialog.is_none() && this.open.is_some() {
                this.open = None;
                this.subscriptions.clear();
            }
            cx.notify();
        })
        .detach();
        Self { shared: shared.clone(), focus: cx.focus_handle(), open: None, subscriptions: Vec::new(), picture: None }
    }

    fn state(&self) -> Entity<AppState> {
        self.shared.state.clone()
    }

    fn dismiss(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.shared.state.edit(cx, |s| s.dialog = None);
        window.focus(&self.shared.canvas_focus, cx);
    }

    fn input(&mut self, placeholder: &str, value: impl Into<String>, window: &mut Window, cx: &mut Context<Self>) -> Entity<TextInput> {
        let placeholder = placeholder.to_string();
        let value = value.into();
        let input = cx.new(|cx| {
            let mut input = TextInput::new(placeholder, cx);
            input.set_text(value, cx);
            input
        });
        let subscription = cx.subscribe_in(&input, window, |this, _, event: &TextInputEvent, window, cx| match event {
            TextInputEvent::Submit | TextInputEvent::SubmitBack | TextInputEvent::SubmitEverywhere => this.confirm(window, cx),
            TextInputEvent::Cancel => this.dismiss(window, cx),
            TextInputEvent::Tab { back } => this.tab(*back, window, cx),
            TextInputEvent::Changed => cx.notify(),
            TextInputEvent::Leave(_) => {}
        });
        self.subscriptions.push(subscription);
        input
    }

    fn build(&mut self, dialog: &Dialog, window: &mut Window, cx: &mut Context<Self>) -> Form {
        match dialog {
            Dialog::Find { replace } => {
                let (needle, with) = {
                    let s = self.shared.state.read(cx);
                    (s.selected_text().unwrap_or_else(|| s.find.needle.clone()), s.find.replacement.clone())
                };
                self.shared.state.edit(cx, |s| {
                    s.find.message = None;
                    s.find.last = None;
                });
                let what = self.input("Find what", needle, window, cx);
                let with = replace.then(|| self.input("Replace with", with, window, cx));
                Form::Find { what, with }
            }
            Dialog::InsertTable => Form::Two {
                a: self.input("Columns", "5", window, cx),
                b: self.input("Rows", "2", window, cx),
                error: None,
            },
            Dialog::InsertLink => {
                let now = self.shared.state.read(cx).current_link();
                Form::One { input: self.input("https://", now, window, cx), error: None }
            }
            Dialog::ChartData(id) => {
                let now = self.shared.state.read(cx).chart_of(*id).map(|c| c.to_text()).unwrap_or_default();
                Form::One { input: self.input("Category, Series 1; Row 1, 4.3", now, window, cx), error: None }
            }
            Dialog::Equation => Form::One { input: self.input("Type an equation, such as a² + b² = c²", String::new(), window, cx), error: None },
            Dialog::CustomColours => {
                let now = adk_core::edit::theme_colours(&self.shared.state.read(cx).pres, 0)[4..10].iter().map(|c| format!("{c:06X}")).collect::<Vec<_>>().join(", ");
                Form::One { input: self.input("Accent 1 to 6, as hex", now, window, cx), error: None }
            }
            Dialog::CustomFonts => {
                let now = self.shared.state.read(cx).pres.themes.first().map(|t| format!("{}, {}", t.major_latin, t.minor_latin)).unwrap_or_default();
                Form::One { input: self.input("Heading font, body font", now, window, cx), error: None }
            }
            Dialog::Comment(index) => {
                let now = index.and_then(|i| self.shared.state.read(cx).comments().get(i).map(|c| c.text.clone())).unwrap_or_default();
                Form::One { input: self.input("Type a comment", now, window, cx), error: None }
            }
            Dialog::RenameSection(index) => {
                let now = self.shared.state.read(cx).pres.sections.get(*index).map(|x| x.name.clone()).unwrap_or_default();
                Form::One { input: self.input("Section name", now, window, cx), error: None }
            }
            Dialog::RenameLayout => {
                let s = self.shared.state.read(cx);
                let now = match s.master_page() {
                    Some(adk_core::master::MasterPage::Layout(m, l)) => s.pres.masters[m].layouts[l].name.clone(),
                    _ => String::new(),
                };
                Form::One { input: self.input("Layout name", now, window, cx), error: None }
            }
            Dialog::AltText => {
                let now = self.shared.state.read(cx).selected_shapes().first().and_then(|s| s.nv()).and_then(|nv| nv.descr.clone()).unwrap_or_default();
                Form::One { input: self.input("Describe the picture or shape for someone who cannot see it", now, window, cx), error: None }
            }
            Dialog::HeaderFooter => Form::HeaderFooter {
                footer: self.input("Footer text", "", window, cx),
                date: false,
                number: true,
                use_footer: false,
                skip_title: true,
            },
            Dialog::SlideSize => {
                let (w, h) = {
                    let s = self.shared.state.read(cx);
                    (s.pres.slide_size.cx.0, s.pres.slide_size.cy.0)
                };
                Form::SlideSize { w: self.input("Width", inches(w), window, cx), h: self.input("Height", inches(h), window, cx), error: None }
            }
            Dialog::ShapeSize => {
                let x = self.shared.state.read(cx).selected_shapes().first().and_then(|s| s.xfrm().copied()).unwrap_or_default();
                Form::Size {
                    w: self.input("Width", inches(x.ext.cx.0), window, cx),
                    h: self.input("Height", inches(x.ext.cy.0), window, cx),
                    x: self.input("Horizontal", inches(x.off.x.0), window, cx),
                    y: self.input("Vertical", inches(x.off.y.0), window, cx),
                    rot: self.input("Degrees", format!("{}", x.rot.0 / 60_000), window, cx),
                    error: None,
                }
            }
            Dialog::InsertPicture => {
                let shared = self.shared.clone();
                let browser = cx.new(|cx| crate::browser::FileBrowser::new(&shared, crate::browser::Browse::Picture, window, cx));
                self.picture = Some(browser);
                Form::Plain
            }
            _ => Form::Plain,
        }
    }

    fn tab_order(&self) -> Vec<Entity<TextInput>> {
        let Some((_, form)) = &self.open else { return Vec::new() };
        match form {
            Form::Find { what, with } => std::iter::once(what.clone()).chain(with.clone()).collect(),
            Form::Two { a, b, .. } => vec![a.clone(), b.clone()],
            Form::One { input, .. } => vec![input.clone()],
            Form::HeaderFooter { footer, .. } => vec![footer.clone()],
            Form::SlideSize { w, h, .. } => vec![w.clone(), h.clone()],
            Form::Size { w, h, x, y, rot, .. } => vec![w.clone(), h.clone(), x.clone(), y.clone(), rot.clone()],
            Form::Plain => Vec::new(),
        }
    }

    fn tab(&mut self, back: bool, window: &mut Window, cx: &mut Context<Self>) {
        let order = self.tab_order();
        if order.is_empty() {
            return;
        }
        let at = order.iter().position(|input| input.focus_handle(cx).is_focused(window));
        let next = match (at, back) {
            (None, false) => 0,
            (None, true) => order.len() - 1,
            (Some(at), false) => (at + 1) % order.len(),
            (Some(at), true) => (at + order.len() - 1) % order.len(),
        };
        let handle = order[next].focus_handle(cx);
        window.focus(&handle, cx);
        order[next].update(cx, |input, cx| input.select_everything(cx));
    }

    fn confirm(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let state = self.state();
        let Some((dialog, _)) = &self.open else { return };
        match dialog.clone() {
            Dialog::UnsavedChanges(action) => state.edit(cx, |s| s.save_then(action)),
            Dialog::Recover(found) => state.edit(cx, |s| s.recover(found)),
            Dialog::Find { .. } => self.find_next(cx),
            Dialog::InsertTable => self.apply_table(window, cx),
            Dialog::InsertLink => self.apply_one(window, cx, |s, text| s.set_link(text)),
            Dialog::AltText => self.apply_one(window, cx, |s, text| s.set_alt_text(text)),
            Dialog::RenameSection(index) => self.apply_one(window, cx, move |s, text| s.rename_section(index, text)),
            Dialog::RenameLayout => self.apply_one(window, cx, |s, text| s.rename_layout(text)),
            Dialog::Comment(index) => self.apply_one(window, cx, move |s, text| s.put_comment(index, text)),
            Dialog::ChartData(id) => self.apply_one(window, cx, move |s, text| s.set_chart(id, None, Some(text))),
            Dialog::Equation => self.apply_one(window, cx, |s, text| {
                if !text.trim().is_empty() {
                    s.insert_equation(text.trim())
                }
            }),
            Dialog::CustomColours => self.apply_one(window, cx, |s, text| s.set_accents_from_text(text)),
            Dialog::CustomFonts => self.apply_one(window, cx, |s, text| {
                let (major, minor) = text.split_once(',').unwrap_or((text, text));
                s.set_theme_fonts(major, minor)
            }),
            Dialog::HeaderFooter => self.apply_header_footer(true, window, cx),
            Dialog::SlideSize => self.apply_slide_size(window, cx),
            Dialog::ShapeSize => self.apply_shape_size(window, cx),
            Dialog::ConfirmOverwrite { .. } | Dialog::UpdateAvailable | Dialog::InsertPicture => {}
            Dialog::Message { .. } => self.dismiss(window, cx),
        }
    }

    fn texts(&self, cx: &App) -> Vec<String> {
        self.tab_order().iter().map(|i| i.read(cx).text().trim().to_string()).collect()
    }

    fn refuse(&mut self, why: impl Into<String>, cx: &mut Context<Self>) {
        let why = why.into();
        if let Some((_, Form::Two { error, .. } | Form::One { error, .. } | Form::SlideSize { error, .. } | Form::Size { error, .. })) = &mut self.open {
            *error = Some(why);
        }
        cx.notify();
    }

    fn change(cx: &mut Context<Self>, change: impl Fn(&mut Form) + 'static) -> impl Fn(&mut Window, &mut App) + 'static {
        let this = cx.entity().downgrade();
        move |_, cx| {
            let _ = this.update(cx, |this, cx| {
                if let Some((_, form)) = &mut this.open {
                    change(form);
                }
                cx.notify();
            });
        }
    }
}

impl Render for DialogHost {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(dialog) = self.shared.state.read(cx).dialog.clone() else {
            self.open = None;
            self.subscriptions.clear();
            return div().into_any_element();
        };
        if self.open.as_ref().is_none_or(|(built_for, _)| *built_for != dialog) {
            self.subscriptions.clear();
            self.open = None;
            self.picture = None;
            let form = self.build(&dialog, window, cx);
            self.open = Some((dialog.clone(), form));
            let first = self.tab_order().into_iter().next();
            let handle = first.as_ref().map(|input| input.focus_handle(cx)).unwrap_or_else(|| self.focus.clone());
            window.defer(cx, move |window, cx| {
                window.focus(&handle, cx);
                if let Some(input) = first {
                    input.update(cx, |input, cx| input.select_everything(cx));
                }
            });
        }
        let Some((built_for, mut form)) = self.open.take() else {
            return div().into_any_element();
        };
        let shape = self.shape(&built_for, &mut form, cx);
        self.open = Some((built_for, form));
        let shared = self.shared.clone();
        alterion_shell::dialogs::frame(
            shape,
            &self.focus,
            Answers { dismiss: Self::dismiss, confirm: Self::confirm, tab: Self::tab },
            move |window, cx| {
                shared.state.edit(cx, |s| s.dialog = None);
                window.focus(&shared.canvas_focus, cx);
            },
            cx,
        )
    }
}

impl DialogHost {
    fn shape(&mut self, dialog: &Dialog, form: &mut Form, cx: &mut Context<Self>) -> Shape {
        match dialog {
            Dialog::UnsavedChanges(action) => self.unsaved_changes(action, cx),
            Dialog::Recover(found) => self.recover(found, cx),
            Dialog::UpdateAvailable => self.update_available(cx),
            Dialog::ConfirmOverwrite { path, beside } => self.confirm_overwrite(path, beside, cx),
            Dialog::Message { title, body } => self.message_box(title, body, cx),
            Dialog::Find { replace } => self.find(*replace, form, cx),
            Dialog::InsertTable => self.two_fields("Insert Table", ("Number of columns", "Number of rows"), form, cx),
            Dialog::InsertLink => self.one_field("Insert Link", "Address", "Typed with nothing selected, the link goes on the whole text of the selected shapes. An empty address takes the link off.", form, cx),
            Dialog::ChartData(_) => self.one_field("Chart Data", "Data", "A header row of series names, then a row per category; rows split by semicolons, cells by commas.", form, cx),
            Dialog::Equation => self.one_field("New Equation", "Equation", "Unicode maths: ² ³ √ ∑ ∫ π ≤ ≥ ≠ ± × ÷ and the rest.", form, cx),
            Dialog::CustomColours => self.one_field("Customize Colors", "Accents", "Six colours as hex, separated by commas. Text and background colours are kept.", form, cx),
            Dialog::CustomFonts => self.one_field("Customize Fonts", "Fonts", "The heading font, a comma, then the body font.", form, cx),
            Dialog::Comment(index) => self.one_field(if index.is_some() { "Edit Comment" } else { "New Comment" }, "Comment", "Comments are saved in the presentation and shown in the comments pane.", form, cx),
            Dialog::RenameLayout => self.one_field("Rename Layout", "Layout name", "New slides made from this layout show the name in New Slide and Layout.", form, cx),
            Dialog::RenameSection(_) => self.one_field("Rename Section", "Section name", "The name shows above the section's slides and in the outline.", form, cx),
            Dialog::AltText => self.one_field("Alt Text", "Description", "Read out by screen readers in place of the shape, and written into the file.", form, cx),
            Dialog::HeaderFooter => self.header_footer(form, cx),
            Dialog::SlideSize => self.slide_size(form, cx),
            Dialog::ShapeSize => self.shape_size(form, cx),
            Dialog::InsertPicture => {
                let body = div().h(px(460.0)).child(self.picture.clone().map(|b| b.into_any_element()).unwrap_or_else(|| div().into_any_element()));
                Shape::new("Insert Picture", 760.0, body).foot(self.cancel_button(cx))
            }
        }
    }

    /// Cancel, which every dialog with edits offers.
    pub fn cancel_button(&self, cx: &mut Context<Self>) -> Button {
        Button::new("dlg-cancel", "Cancel").on_click(cx.listener(|this, _: &ClickEvent, window, cx| this.dismiss(window, cx)))
    }

    /// The one button of a dialog that only shows things.
    fn close_button(&self, label: &'static str, cx: &mut Context<Self>) -> Button {
        Button::new("dlg-close", label)
            .primary()
            .on_click(cx.listener(|this, _: &ClickEvent, window, cx| this.dismiss(window, cx)))
    }

    /// OK, which runs what Enter runs.
    pub fn ok_button(&self, label: &'static str, cx: &mut Context<Self>) -> Button {
        Button::new("dlg-ok", label)
            .primary()
            .on_click(cx.listener(|this, _: &ClickEvent, window, cx| this.confirm(window, cx)))
    }

    // ---------------------------------------------------- message boxes

    fn message_box(&mut self, title: &str, body: &str, cx: &mut Context<Self>) -> Shape {
        let c = *cx.colours();
        let body = div()
            .flex()
            .gap(px(12.0))
            .items_start()
            .child(crate::icons::icon("warning", 28.0, cx).text_color(c.warn))
            .child(div().flex_1().line_height(px(18.0)).child(body.to_string()));
        Shape::new(title.to_string(), 470.0, body).foot(self.close_button("OK", cx))
    }
    /// Ask what to do with unsaved work before something throws it away.
    ///
    /// The wording names the presentation and what is about to happen, because the
    /// whole point of the question is that the answer is not recoverable:
    /// Don't Save cannot be undone once the presentation is gone.
    fn unsaved_changes(&mut self, action: &PendingAction, cx: &mut Context<Self>) -> Shape {
        let c = *cx.colours();
        let (name, saved_to) = {
            let s = self.shared.state.read(cx);
            (s.name(), s.path.as_ref().map(|p| p.display().to_string()).unwrap_or_default())
        };
        let what = action.describe();
        let body = div()
            .flex()
            .gap(px(14.0))
            .items_start()
            .child(crate::icons::icon("warning", 28.0, cx).text_color(c.contextual).flex_none())
            .child(
                div()
                    .flex_1()
                    .line_height(px(19.0))
                    .child(div().font_weight(FontWeight::SEMIBOLD).mb(px(4.0)).child(format!("Save changes to \"{name}\"?")))
                    .child(
                        div()
                            .text_color(c.ink_soft)
                            .text_size(px(12.0))
                            .child("Your changes will be lost if you continue without saving."),
                    )
                    // The path wraps, and may break inside a word, because a
                    // path is one long word: left to the ordinary rules it
                    // would run off the side of the dialog and take the
                    // buttons with it.
                    .when(!saved_to.is_empty(), |d| {
                        d.child(
                            div()
                                .text_color(c.ink_faint)
                                .text_size(px(11.0))
                                .mt(px(6.0))
                                .min_w_0()
                                .overflow_hidden()
                                .whitespace_normal()
                                .child(saved_to),
                        )
                    }),
            );
        // Each button owns its own copy, since a click handler outlives this
        // render.
        let (state, discard, save) = (self.state(), action.clone(), action.clone());
        let save_state = state.clone();
        Shape::new(crate::identity::IDENTITY.name, 470.0, body)
            .foot(
                Button::new("unsaved-cancel", format!("Cancel {what}"))
                    .on_click(cx.listener(|this, _: &ClickEvent, window, cx| this.dismiss(window, cx))),
            )
            .foot(
                Button::new("unsaved-discard", "Don't Save")
                    .danger()
                    .on_click(move |_, _, cx| state.edit(cx, |s| s.carry_out(discard.clone()))),
            )
            .foot(
                Button::new("unsaved-save", "Save")
                    .primary()
                    .on_click(move |_, _, cx| save_state.edit(cx, |s| s.save_then(save.clone()))),
            )
    }

    /// Offer back work left behind by a session that never finished.
    ///
    /// The offer is deliberately not automatic. Loading it without asking
    /// would replace whatever the user opened the application to look at, and
    /// a snapshot is not necessarily the version they want.
    fn recover(&mut self, found: &crate::recovery::Recovered, cx: &mut Context<Self>) -> Shape {
        let c = *cx.colours();
        let origin = found
            .origin
            .as_ref()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| "a presentation that was never saved".into());
        let body = div()
            .flex()
            .gap(px(14.0))
            .items_start()
            .child(crate::icons::icon("history", 28.0, cx).text_color(c.accent_bright).flex_none())
            .child(
                div()
                    .flex_1()
                    .line_height(px(19.0))
                    .child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .mb(px(4.0))
                            .child(format!("\"{}\" was not saved before it closed.", found.name)),
                    )
                    .child(div().text_color(c.ink_soft).text_size(px(12.0)).child(
                        "A snapshot of it was kept. Opening it brings the changes back unsaved, so you choose where they go.",
                    ))
                    .child(div().text_color(c.ink_faint).text_size(px(11.0)).mt(px(6.0)).child(format!("From {origin}"))),
            );
        let (state, take, drop) = (self.state(), found.clone(), found.clone());
        let drop_state = state.clone();
        Shape::new("Recover unsaved work", 470.0, body)
            .foot(Button::new("recover-discard", "Discard").danger().on_click(move |_, _, cx| {
                crate::recovery::clear(&drop.snapshot);
                drop_state.edit(cx, |s| s.dialog = None);
            }))
            .foot(
                Button::new("recover-take", "Recover")
                    .primary()
                    .on_click(move |_, _, cx| state.edit(cx, |s| s.recover(take.clone()))),
            )
    }

    /// Saving would write over a file that is already there.
    ///
    /// Three answers rather than two. Replacing is what somebody usually
    /// means when they type a name that already exists, but not always, and
    /// the way out has to be as easy as the way through or people stop
    /// reading the question. The suggested name is worked out before the
    /// question is asked, so the button can say exactly what it will do
    /// rather than promising to pick something.
    fn confirm_overwrite(&mut self, path: &std::path::Path, beside: &std::path::Path, cx: &mut Context<Self>) -> Shape {
        let c = *cx.colours();
        let name_of = |p: &std::path::Path| {
            p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| p.display().to_string())
        };
        let existing = name_of(path);
        let suggested = name_of(beside);
        let folder = path.parent().map(|dir| dir.display().to_string()).unwrap_or_default();
        // Only offered when a free name was actually found. A folder holding
        // every numbered name up to the bound is stranger than the question
        // itself, and a button that might not work is worse than one fewer.
        let can_keep_both = beside != path;
        let body = div()
            .flex()
            .flex_col()
            .gap(px(10.0))
            .line_height(px(18.0))
            .child(div().text_color(c.ink_soft).text_size(px(11.0)).child(format!("In {folder}.")))
            .child("Replacing it cannot be undone: the file on disk is gone, whatever is in this presentation.")
            .when(can_keep_both, |d| {
                d.child(div().text_color(c.ink_soft).text_size(px(11.0)).child(format!("Keeping both saves as {suggested}.")))
            });
        let mut shape = Shape::new(format!("{existing} already exists"), 460.0, body)
            .foot(self.cancel_button(cx))
            .spacer();
        if can_keep_both {
            let (state, beside) = (self.state(), beside.to_path_buf());
            shape = shape.foot(Button::new("overwrite-beside", format!("Save as {suggested}")).on_click(
                move |_, _, cx| {
                    state.edit(cx, |s| {
                        s.dialog = None;
                        s.save_deck(beside.clone());
                    })
                },
            ));
        }
        let (state, path) = (self.state(), path.to_path_buf());
        shape.foot(Button::new("overwrite-replace", "Replace").danger().on_click(move |_, _, cx| {
            state.edit(cx, |s| {
                s.dialog = None;
                s.save_deck(path.clone());
            })
        }))
    }


    fn update_available(&mut self, cx: &mut Context<Self>) -> Shape {
        use alterion_shell::updates::Installed;
        let c = *cx.colours();
        let mono = cx.theme().mono.clone();
        let (found, message, working, ready, blocked) = {
            let s = self.shared.state.read(cx);
            (s.update_found.clone(), s.update_message.clone(), s.updating, s.update_ready.clone(), s.update_blocked())
        };
        let why = |text: String| div().mt(px(12.0)).text_size(px(11.0)).line_height(px(16.5)).text_color(c.ink_soft).child(text);

        let mut body = div();
        match (&found, &ready) {
            (_, Some(Installed::Downloaded { installer, .. })) => {
                body = body
                    .child(
                        hint(
                            "The installer has been downloaded and checked against the checksum published with it. \
                             Installing closes this application, which is what frees its files to be replaced, and \
                             starts the new version when it is done.",
                            c,
                        )
                        .mt(px(0.0)),
                    )
                    .child(sync_row("Installer", installer.display().to_string(), Some(c.accent), Some(mono.clone()), c));
                // Closing is no longer something to walk through a wizard
                // first: this window goes the moment the button is pressed,
                // so anything unsaved has to be said before it rather than
                // after.
                if let Some(blocked) = &blocked {
                    body = body.child(why(blocked.clone()));
                }
            }
            (Some(found), _) => {
                body = body
                    .child(sync_row("Installed", crate::identity::IDENTITY.version.to_string(), None, None, c))
                    .child(sync_row("Available", found.version.to_string(), Some(c.accent_bright), None, c));
                if let Some(artefact) = &found.artefact {
                    body = body.child(sync_row("Download", artefact.name.clone(), Some(c.accent), Some(mono.clone()), c));
                }
                body = body.child(sync_row("Release page", found.page.to_string(), Some(c.accent), Some(mono.clone()), c));
                body = match &blocked {
                    Some(blocked) => body.child(why(blocked.clone())),
                    None => body.child(hint(
                        "The download is checked against the checksum published beside it, and refused if it does not \
                         match. The current version is kept, so a new one that will not start can be put back.",
                        c,
                    )),
                };
            }
            (None, _) => {
                body = body.child(
                    hint(
                        message
                            .clone()
                            .unwrap_or_else(|| format!("Version {} is the newest there is.", crate::identity::IDENTITY.version)),
                        c,
                    )
                    .mt(px(0.0)),
                );
            }
        }
        if working {
            body = body.child(hint("Fetching and checking the new version...", c));
        } else if let Some(message) = message.clone().filter(|_| found.is_some()) {
            body = body.child(why(message));
        }

        let state = self.state();
        let ask_state = state.clone();
        let mut shape = Shape::new("Update", 500.0, body)
            .foot(
                Button::new("update-check", "Check again")
                    .disabled(working)
                    .on_click(move |_, _, cx| crate::updates::ask_in_background(&ask_state, cx)),
            )
            .spacer();
        if let Some(Installed::Downloaded { installer, sha256 }) = ready {
            let run_state = state.clone();
            shape = shape.foot(
                Button::new("update-install", "Install and restart")
                    .primary()
                    .disabled(blocked.is_some() || working)
                    .on_click(move |_, _, cx| match alterion_shell::updates::run_installer(&installer, &sha256) {
                        Ok(()) => run_state.edit(cx, |s| s.quit_requested = true),
                        // Refusing to run it is the point of checking, so say
                        // so rather than closing on a failure.
                        Err(why) => run_state.edit(cx, |s| s.update_message = Some(why)),
                    }),
            );
        } else if found.as_ref().is_some_and(|found| found.installable()) {
            let install_state = state.clone();
            shape = shape.foot(
                Button::new("update-install", "Install it")
                    .primary()
                    .disabled(blocked.is_some() || working)
                    .on_click(move |_, _, cx| crate::updates::install_in_background(&install_state, cx)),
            );
        }
        // Offered for any release that was found, including one this copy
        // will not install itself: somebody told to run a package manager
        // command is exactly the person who may want to be left alone about
        // this version and told about the next.
        if found.is_some() {
            let skip_state = state.clone();
            shape = shape.foot(
                Button::new("update-skip", "Skip this version")
                    .disabled(working)
                    .tooltip("This version is never offered again. Later versions still are.")
                    .on_click(move |_, _, cx| {
                        skip_state.edit(cx, |writer| {
                            writer.skip_the_found_version();
                            writer.dialog = None;
                        })
                    }),
            );
        }
        // What closing the dialog has always meant, said out loud. Leaving it
        // as a dismissal makes "ask me again" the one answer of the three with
        // no button, which reads as though it were not an answer at all.
        shape.foot(
            Button::new("update-close", if found.is_some() { "Not now" } else { "Close" })
                .on_click(cx.listener(|this, _: &ClickEvent, window, cx| this.dismiss(window, cx))),
        )
    }

    // ------------------------------------------------------- the forms

    fn find(&mut self, replace: bool, form: &mut Form, cx: &mut Context<Self>) -> Shape {
        let c = *cx.colours();
        let Form::Find { what, with } = form else { return Shape::new("Find", 440.0, div()) };
        let (case, whole, message) = {
            let s = self.shared.state.read(cx);
            (s.find.match_case, s.find.whole_words, s.find.message.clone())
        };
        let state = self.state();
        let (flip_case, flip_whole) = (state.clone(), state.clone());
        let mut body = div()
            .child(form_row("Find what", c).child(grow(what.clone())))
            .children(with.clone().map(|w| form_row("Replace with", c).child(grow(w))))
            .child(
                div()
                    .id("find-case")
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .mb(px(6.0))
                    .on_click(move |_, _, cx| flip_case.edit(cx, |s| s.find.match_case = !s.find.match_case))
                    .child(tick(case, c, cx))
                    .child("Match case"),
            )
            .child(
                div()
                    .id("find-whole")
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .on_click(move |_, _, cx| flip_whole.edit(cx, |s| s.find.whole_words = !s.find.whole_words))
                    .child(tick(whole, c, cx))
                    .child("Find whole words only"),
            );
        if let Some(message) = message {
            body = body.child(hint(message, c));
        }
        let mut shape = Shape::new(if replace { "Replace" } else { "Find" }, 460.0, body).spacer();
        if replace {
            shape = shape
                .foot(Button::new("find-replace", "Replace").on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                    this.sync_find(cx);
                    this.shared.state.edit(cx, |s| s.replace_one());
                })))
                .foot(Button::new("find-replace-all", "Replace All").on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                    this.sync_find(cx);
                    this.shared.state.edit(cx, |s| s.replace_all());
                })));
        }
        shape
            .foot(Button::new("find-next", "Find Next").primary().on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.find_next(cx))))
            .foot(self.close_button("Close", cx))
    }

    /// Copy what is typed into the state's find settings.
    fn sync_find(&mut self, cx: &mut Context<Self>) {
        let Some((_, Form::Find { what, with })) = &self.open else { return };
        let needle = what.read(cx).text().to_string();
        let replacement = with.as_ref().map(|w| w.read(cx).text().to_string());
        self.shared.state.edit(cx, |s| {
            if s.find.needle != needle {
                s.find.last = None;
            }
            s.find.needle = needle;
            if let Some(r) = replacement {
                s.find.replacement = r;
            }
        });
    }

    fn find_next(&mut self, cx: &mut Context<Self>) {
        self.sync_find(cx);
        if self.shared.state.read(cx).find.needle.is_empty() {
            return;
        }
        self.shared.state.edit(cx, |s| s.find_next());
    }

    fn one_field(&mut self, title: &'static str, label: &'static str, note: &'static str, form: &mut Form, cx: &mut Context<Self>) -> Shape {
        let c = *cx.colours();
        let Form::One { input, error } = form else { return Shape::new(title, 440.0, div()) };
        let body = div()
            .child(form_row(label, c).child(grow(input.clone())))
            .children(error.clone().map(|e| problem(e, c)))
            .child(hint(note, c));
        Shape::new(title, 520.0, body).spacer().foot(self.cancel_button(cx)).foot(self.ok_button("OK", cx))
    }

    fn two_fields(&mut self, title: &'static str, (la, lb): (&'static str, &'static str), form: &mut Form, cx: &mut Context<Self>) -> Shape {
        let c = *cx.colours();
        let Form::Two { a, b, error } = form else { return Shape::new(title, 400.0, div()) };
        let body = div()
            .child(form_row(la, c).child(div().w(px(80.0)).child(a.clone())))
            .child(form_row(lb, c).child(div().w(px(80.0)).child(b.clone())))
            .children(error.clone().map(|e| problem(e, c)));
        Shape::new(title, 360.0, body).spacer().foot(self.cancel_button(cx)).foot(self.ok_button("OK", cx))
    }

    fn apply_one(&mut self, window: &mut Window, cx: &mut Context<Self>, f: impl FnOnce(&mut AppState, &str)) {
        let text = self.texts(cx).into_iter().next().unwrap_or_default();
        self.shared.state.edit(cx, |s| f(s, &text));
        self.dismiss(window, cx);
    }

    fn apply_table(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let t = self.texts(cx);
        let (Some(cols), Some(rows)) = (t.first().and_then(|v| v.parse::<usize>().ok()), t.get(1).and_then(|v| v.parse::<usize>().ok())) else {
            return self.refuse("Type whole numbers of columns and rows.", cx);
        };
        if !(1..=75).contains(&cols) || !(1..=75).contains(&rows) {
            return self.refuse("A table has between 1 and 75 columns and rows.", cx);
        }
        self.shared.state.edit(cx, |s| s.insert_table(rows, cols));
        self.dismiss(window, cx);
    }

    fn header_footer(&mut self, form: &mut Form, cx: &mut Context<Self>) -> Shape {
        let c = *cx.colours();
        let Form::HeaderFooter { footer, date, number, use_footer, skip_title } = form else { return Shape::new("Header and Footer", 400.0, div()) };
        let row = |id: &'static str, label: &'static str, on: bool, flip: fn(&mut Form), cx: &mut Context<Self>| {
            let change = Self::change(cx, flip);
            div()
                .id(id)
                .flex()
                .items_center()
                .gap(px(8.0))
                .mb(px(8.0))
                .on_click(move |_, window, cx| change(window, cx))
                .child(tick(on, c, cx))
                .child(label)
        };
        let body = div()
            .child(row("hf-date", "Date and time", *date, |f| if let Form::HeaderFooter { date, .. } = f { *date = !*date }, cx))
            .child(row("hf-number", "Slide number", *number, |f| if let Form::HeaderFooter { number, .. } = f { *number = !*number }, cx))
            .child(row("hf-footer", "Footer", *use_footer, |f| if let Form::HeaderFooter { use_footer, .. } = f { *use_footer = !*use_footer }, cx))
            .child(div().ml(px(20.0)).mb(px(10.0)).child(footer.clone()))
            .child(row("hf-title", "Don't show on title slide", *skip_title, |f| if let Form::HeaderFooter { skip_title, .. } = f { *skip_title = !*skip_title }, cx))
            .child(hint("Uses the layout's own date, number and footer placeholders, so where they sit and how they look follows the design.", c));
        Shape::new("Header and Footer", 460.0, body)
            .spacer()
            .foot(self.cancel_button(cx))
            .foot(Button::new("hf-apply", "Apply").on_click(cx.listener(|this, _: &ClickEvent, window, cx| this.apply_header_footer(false, window, cx))))
            .foot(Button::new("hf-all", "Apply to All").primary().on_click(cx.listener(|this, _: &ClickEvent, window, cx| this.apply_header_footer(true, window, cx))))
    }

    fn apply_header_footer(&mut self, all: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some((_, Form::HeaderFooter { footer, date, number, use_footer, skip_title })) = &self.open else { return };
        let text = use_footer.then(|| footer.read(cx).text().to_string());
        let (date, number, skip) = (*date, *number, *skip_title);
        self.shared.state.edit(cx, |s| s.header_footer(all, date, number, text.clone(), skip));
        self.dismiss(window, cx);
    }

    fn slide_size(&mut self, form: &mut Form, cx: &mut Context<Self>) -> Shape {
        let c = *cx.colours();
        let Form::SlideSize { w, h, error } = form else { return Shape::new("Slide Size", 400.0, div()) };
        let preset = |id: &'static str, label: &'static str, cw: i64, ch: i64, cx: &mut Context<Self>| {
            let this = cx.entity().downgrade();
            Button::new(id, label).on_click(move |_, _, cx| {
                let _ = this.update(cx, |this, cx| {
                    if let Some((_, Form::SlideSize { w, h, .. })) = &this.open {
                        let (w, h) = (w.clone(), h.clone());
                        w.update(cx, |i, cx| i.set_text(inches(cw), cx));
                        h.update(cx, |i, cx| i.set_text(inches(ch), cx));
                    }
                });
            })
        };
        let body = div()
            .child(div().flex().gap(px(8.0)).mb(px(12.0))
                .child(preset("size-wide", "Widescreen (16:9)", 12_192_000, 6_858_000, cx))
                .child(preset("size-standard", "Standard (4:3)", 9_144_000, 6_858_000, cx))
                .child(preset("size-a4", "A4 Paper", 9_906_000, 6_858_000, cx)))
            .child(form_row("Width", c).child(div().w(px(110.0)).child(w.clone())))
            .child(form_row("Height", c).child(div().w(px(110.0)).child(h.clone())))
            .children(error.clone().map(|e| problem(e, c)))
            .child(hint("In inches, or with cm, mm or pt after the number. Shapes are scaled to the new size.", c));
        Shape::new("Slide Size", 480.0, body).spacer().foot(self.cancel_button(cx)).foot(self.ok_button("OK", cx))
    }

    fn apply_slide_size(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let t = self.texts(cx);
        let (Some(w), Some(h)) = (t.first().and_then(|v| parse_length(v)), t.get(1).and_then(|v| parse_length(v))) else {
            return self.refuse("Type a width and a height, such as 13.33 or 33.87 cm.", cx);
        };
        // PowerPoint's own bounds: one inch to 56 inches.
        if !(914_400..=51_206_400).contains(&w) || !(914_400..=51_206_400).contains(&h) {
            return self.refuse("A slide is between 1 and 56 inches each way.", cx);
        }
        self.shared.state.edit(cx, |s| s.set_slide_size(w, h));
        self.dismiss(window, cx);
    }

    fn shape_size(&mut self, form: &mut Form, cx: &mut Context<Self>) -> Shape {
        let c = *cx.colours();
        let Form::Size { w, h, x, y, rot, error } = form else { return Shape::new("Size and Position", 400.0, div()) };
        let body = div()
            .child(form_row("Width", c).child(div().w(px(110.0)).child(w.clone())))
            .child(form_row("Height", c).child(div().w(px(110.0)).child(h.clone())))
            .child(form_row("Horizontal", c).child(div().w(px(110.0)).child(x.clone())))
            .child(form_row("Vertical", c).child(div().w(px(110.0)).child(y.clone())))
            .child(form_row("Rotation", c).child(div().w(px(110.0)).child(rot.clone())))
            .children(error.clone().map(|e| problem(e, c)))
            .child(hint("Lengths in inches, or with cm, mm or pt after the number. The position is from the slide's top left corner.", c));
        Shape::new("Size and Position", 420.0, body).spacer().foot(self.cancel_button(cx)).foot(self.ok_button("OK", cx))
    }

    fn apply_shape_size(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let t = self.texts(cx);
        let lengths: Vec<Option<i64>> = t.iter().take(4).map(|v| parse_length(v)).collect();
        let rot: Option<f64> = t.get(4).and_then(|v| v.trim().trim_end_matches('\u{b0}').parse().ok());
        let (Some(Some(w)), Some(Some(h)), Some(Some(x)), Some(Some(y)), Some(rot)) = (lengths.first(), lengths.get(1), lengths.get(2), lengths.get(3), rot) else {
            return self.refuse("Every box needs a number.", cx);
        };
        let (w, h, x, y) = (*w, *h, *x, *y);
        self.shared.state.edit(cx, |s| {
            s.change_selected("Size and Position", |shape| {
                if let Some(Some(xf)) = shape.xfrm_mut() {
                    xf.ext.cx.0 = w.max(1);
                    xf.ext.cy.0 = h.max(1);
                    xf.off.x.0 = x;
                    xf.off.y.0 = y;
                    xf.rot.0 = ((rot * 60_000.0).round() as i32).rem_euclid(21_600_000);
                }
            })
        });
        self.dismiss(window, cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lengths_read_in_any_unit() {
        assert_eq!(parse_length("1"), Some(914_400));
        assert_eq!(parse_length("2.54 cm"), Some(914_400));
        assert_eq!(parse_length("72pt"), Some(914_400));
        assert_eq!(parse_length("10\""), Some(9_144_000));
        assert_eq!(parse_length("ten"), None);
        assert_eq!(inches(12_192_000), "13.33");
    }
}
