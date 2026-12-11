//! The root view: the window's layout, the status bar, the timers that keep
//! the presentation safe, and the keyboard.

use std::time::Duration;

use alterion_shell::controls::{TextInput, TextInputEvent, Tooltip};
use alterion_shell::keymap::Cancel;
use alterion_shell::theme::{self, ActiveTheme, metrics, text};
use gpui::{App, AppContext as _, Context, Entity, FocusHandle, Focusable, MouseButton, Render, Window, div, prelude::*, px};

use crate::keymap::{self, Action, Run};
use crate::settings::Settings;
use crate::state::{AppState, BackstagePage, Dialog, Edit, PendingAction, View};

/// The handles every view is built with: the state, the slide's keyboard
/// focus (which everything hands the keyboard back to), and the notes box.
#[derive(Clone)]
pub struct Shared {
    pub state: Entity<AppState>,
    pub canvas_focus: FocusHandle,
    pub notes: Entity<TextInput>,
}

impl alterion_shell::welcome::WelcomeHost for Shared {
    fn greeting(&self, cx: &App) -> Option<alterion_shell::welcome::Greeting> {
        self.state.read(cx).greetings.first().copied()
    }

    fn acknowledge_licence(&self, cx: &mut App) {
        self.state.edit(cx, |s| s.acknowledge_licence());
    }

    fn answered(&self, cx: &mut App) {
        self.state.edit(cx, |s| s.greeting_answered());
    }

    fn patch_notes(&self, cx: &App) -> bool {
        self.state.read(cx).patch_notes
    }

    fn set_patch_notes(&self, on: bool, cx: &mut App) {
        self.state.edit(cx, |s| s.patch_notes = on);
    }

    fn support_page(&self, cx: &App) -> bool {
        self.state.read(cx).support_page
    }

    fn set_support_page(&self, on: bool, cx: &mut App) {
        self.state.edit(cx, |s| s.support_page = on);
    }
}

pub struct Workspace {
    shared: Shared,
    title_bar: Entity<crate::ribbon::TitleBar>,
    ribbon: Entity<crate::ribbon::Ribbon>,
    thumbs: Entity<crate::thumbs::Thumbs>,
    canvas: Entity<crate::canvas::Canvas>,
    backstage: Entity<crate::backstage::Backstage>,
    context_menu: Entity<crate::contextmenu::ContextMenuHost>,
    dialogs: Entity<crate::dialogs::DialogHost>,
    welcome: Entity<alterion_shell::welcome::Welcome<Shared>>,
    show: Entity<crate::slideshow::SlideShow>,
    outline: Entity<crate::views::Outline>,
    notes_page: Entity<crate::views::NotesPage>,
    written: Settings,
    installed_keys: keymap::Keymap,
    reported_ready: bool,
    come_forward: bool,
    /// The slide the notes box was last filled for, and the deck's
    /// generation then, so it is refilled when either moves.
    notes_for: (usize, u64),
    /// Whether the window was made full screen for the show.
    full_screen_for_show: bool,
    /// Presenter View has opened the audience's window on another screen
    /// (or found only one screen) for this show.
    audience_asked: bool,
}

impl Workspace {
    pub fn new(state: Entity<AppState>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let notes = cx.new(|cx| TextInput::multi_line("Click to add notes", cx));
        let shared = Shared { state: state.clone(), canvas_focus: cx.focus_handle(), notes: notes.clone() };

        {
            let state = state.clone();
            cx.subscribe_in(&notes, window, move |this, input, event, window, cx| match event {
                TextInputEvent::Changed => {
                    let text = input.read(cx).text().to_string();
                    state.edit(cx, |s| s.set_notes_live(&text));
                    this.notes_for = (state.read(cx).slide, state.read(cx).generation);
                }
                TextInputEvent::Cancel => window.focus(&this.shared.canvas_focus, cx),
                _ => {}
            })
            .detach();
        }

        cx.observe(&state, |this, _, cx| {
            this.after_state_changed(cx);
            cx.notify();
        })
        .detach();
        cx.observe_window_appearance(window, |_, _, cx| cx.notify()).detach();
        cx.observe_window_activation(window, |this, window, cx| {
            if window.is_window_active() {
                this.account_maybe_changed(cx);
            }
        })
        .detach();
        alterion_shell::chrome::guard_close(
            {
                let state = state.clone();
                move |_, cx| {
                    state.edit(cx, |s| s.guard(PendingAction::Quit));
                    state.read(cx).quit_requested
                }
            },
            window,
            cx,
        );

        let keys = state.read(cx).keys.clone();
        alterion_shell::keymap::install(&keys, fixed_bindings, |action| Box::new(Run(action)), cx);

        let this = Self {
            title_bar: cx.new(|cx| crate::ribbon::TitleBar::new(&shared, window, cx)),
            ribbon: cx.new(|cx| crate::ribbon::Ribbon::new(&shared, window, cx)),
            thumbs: cx.new(|cx| crate::thumbs::Thumbs::new(&shared, window, cx)),
            canvas: cx.new(|cx| crate::canvas::Canvas::new(&shared, window, cx)),
            backstage: cx.new(|cx| crate::backstage::Backstage::new(&shared, window, cx)),
            context_menu: cx.new(|cx| crate::contextmenu::ContextMenuHost::new(&shared, window, cx)),
            dialogs: cx.new(|cx| crate::dialogs::DialogHost::new(&shared, window, cx)),
            welcome: cx.new(|_| alterion_shell::welcome::Welcome::new(shared.clone())),
            show: cx.new(|cx| crate::slideshow::SlideShow::new(&shared, window, cx)),
            outline: cx.new(|cx| crate::views::Outline::new(&shared, window, cx)),
            notes_page: cx.new(|cx| crate::views::NotesPage::new(&shared, window, cx)),
            shared,
            written: Settings::load(),
            installed_keys: keys,
            reported_ready: false,
            come_forward: false,
            notes_for: (usize::MAX, u64::MAX),
            full_screen_for_show: false,
            audience_asked: false,
        };
        this.start_timers(cx);
        window.focus(&this.shared.canvas_focus, cx);

        if let Some(found) = crate::recovery::find_abandoned().into_iter().next() {
            state.edit(cx, |s| s.dialog = Some(Dialog::Recover(found)));
        }
        this
    }

    fn state(&self) -> &Entity<AppState> {
        &self.shared.state
    }

    fn after_state_changed(&mut self, cx: &mut Context<Self>) {
        let current = self.state().read(cx).settings();
        if current != self.written {
            current.save();
            self.written = current;
        }
        let keys = self.state().read(cx).keys.clone();
        if keys != self.installed_keys {
            alterion_shell::keymap::install(&keys, fixed_bindings, |action| Box::new(Run(action)), cx);
            self.installed_keys = keys;
        }
        if self.state().read(cx).quit_requested {
            cx.quit();
        }
    }

    fn account_maybe_changed(&mut self, cx: &mut Context<Self>) {
        let due = {
            let read = self.state().read(cx);
            read.session.is_some()
                && (read.account_page_opened
                    || read.account_checked_at.is_none_or(|at| at.elapsed() >= crate::state::ACCOUNT_RECHECK))
        };
        if !due {
            return;
        }
        let state = self.state().clone();
        state.edit(cx, |s| {
            s.account_page_opened = false;
            s.account_checked_at = Some(web_time::Instant::now());
        });
        crate::account::refresh_account(&state, cx);
    }

    fn start_timers(&self, cx: &mut Context<Self>) {
        // A recovery copy every so many minutes, as Options > Save says.
        let ticks = std::cell::Cell::new(0u32);
        every(cx, Duration::from_secs(60), move |this, cx| {
            let s = this.state().read(cx);
            ticks.set(ticks.get() + 1);
            if s.prefs.autorecover && ticks.get() >= s.prefs.autorecover_minutes.max(1) {
                ticks.set(0);
                s.snapshot();
            }
        });

        every(cx, Duration::from_millis(HANDOFF_POLL_MILLIS), |this, cx| {
            let Some(alterion_shell::handoff::Handed::Path(path)) = alterion_shell::handoff::arrivals().pop() else {
                return;
            };
            this.state().edit(cx, |s| s.guard(PendingAction::Open(path)));
            this.come_forward = true;
            cx.notify();
        });

        cx.spawn(async move |this, cx| {
            alterion_shell::updates::sweep_previous();
            cx.background_executor().timer(Duration::from_secs(alterion_shell::updates::STARTUP_DELAY_SECONDS)).await;
            let _ = this.update(cx, |this, cx| {
                let state = this.state().clone();
                crate::updates::ask_in_background(&state, cx);
            });
        })
        .detach();
    }

    fn after_first_frame(&mut self, window: &mut Window, _cx: &mut Context<Self>) {
        if self.reported_ready {
            return;
        }
        self.reported_ready = true;
        let state = self.state().clone();
        window.on_next_frame(move |_, cx| {
            alterion_shell::applog::applog!("window: first frame drawn");
            state.edit(cx, |s| s.splash = false);
            if let Some(what) = crate::state::asked_for_on_the_command_line() {
                cx.spawn(async move |cx| {
                    cx.background_executor().timer(Duration::from_millis(350)).await;
                    cx.update(|cx| state.edit(cx, |s| s.open_what_was_asked(what)));
                })
                .detach();
            }
        });
    }

    fn run(&mut self, Run(action): &Run, window: &mut Window, cx: &mut Context<Self>) {
        if self.something_modal(cx) {
            return;
        }
        let shared = self.shared.clone();
        run_action(&shared, *action, window, cx);
    }

    fn something_modal(&self, cx: &App) -> bool {
        let s = self.state().read(cx);
        s.dialog.is_some() || s.backstage.is_some() || s.context_menu.is_some() || !s.greetings.is_empty() || s.show.is_some()
    }

    /// Keep the notes box showing the current slide's notes, unless it is
    /// what changed them.
    fn sync_notes(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (slide, generation, text) = {
            let s = self.state().read(cx);
            (s.slide, s.generation, s.current().map(|sl| sl.notes_text()).unwrap_or_default())
        };
        if self.notes_for == (slide, generation) {
            return;
        }
        self.notes_for = (slide, generation);
        let notes = self.shared.notes.clone();
        let focused = notes.read(cx).focus_handle(cx).is_focused(window);
        if focused && notes.read(cx).text() == text {
            return;
        }
        if notes.read(cx).text() != text {
            notes.update(cx, |input, cx| input.set_text(text, cx));
        }
    }

    /// Review > Show Comments: the slide's comments, each with Edit and
    /// Delete, and a box to start a new one.
    fn comments_pane(&self, cx: &App) -> impl IntoElement {
        let c = *cx.colours();
        let comments = self.state().read(cx).comments();
        let state = self.state().clone();
        let close = self.state().clone();
        let mut list = div().flex().flex_col().gap(px(8.0));
        if comments.is_empty() {
            list = list.child(div().text_color(c.ink_soft).text_size(px(12.0)).child("No comments on this slide."));
        }
        for (i, cm) in comments.into_iter().enumerate() {
            let (edit, delete) = (state.clone(), state.clone());
            let date = cm.date.get(..16).unwrap_or(&cm.date).replace('T', " ");
            list = list.child(
                div()
                    .p(px(8.0))
                    .rounded(px(4.0))
                    .bg(c.surface_2)
                    .flex()
                    .flex_col()
                    .gap(px(4.0))
                    .child(div().flex().justify_between().child(div().font_weight(gpui::FontWeight::SEMIBOLD).child(cm.author.clone())).child(div().text_size(px(11.0)).text_color(c.ink_faint).child(date)))
                    .child(div().text_size(px(12.0)).child(cm.text.clone()))
                    .child(
                        div()
                            .flex()
                            .gap(px(10.0))
                            .text_size(px(11.0))
                            .text_color(c.accent_bright)
                            .child(div().id(("comment-edit", i)).hover(|s| s.underline()).child("Edit").on_click(move |_, _, cx| edit.edit(cx, |s| s.dialog = Some(Dialog::Comment(Some(i))))))
                            .child(div().id(("comment-delete", i)).hover(|s| s.underline()).child("Delete").on_click(move |_, _, cx| delete.edit(cx, |s| s.delete_comment(Some(i))))),
                    ),
            );
        }
        let new = self.state().clone();
        div()
            .id("comments-pane")
            .w(px(260.0))
            .flex_none()
            .border_l_1()
            .border_color(c.line)
            .bg(c.surface)
            .p(px(10.0))
            .flex()
            .flex_col()
            .gap(px(10.0))
            .overflow_y_scroll()
            .child(
                div()
                    .flex()
                    .justify_between()
                    .child(div().font_weight(gpui::FontWeight::SEMIBOLD).child("Comments"))
                    .child(div().id("comments-close").text_color(c.ink_soft).hover(|s| s.text_color(c.ink)).child("x").on_click(move |_, _, cx| close.edit(cx, |s| s.show_comments = false))),
            )
            .child(div().id("comments-new").text_color(c.accent_bright).hover(|s| s.underline()).child("+ New Comment").on_click(move |_, _, cx| new.edit(cx, |s| s.dialog = Some(Dialog::Comment(None)))))
            .child(list)
    }

    fn status_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let c = *cx.colours();
        let (slide, count, status, zoom, fitting, available, dirty, notes, view) = {
            let s = self.state().read(cx);
            (
                s.slide + 1,
                s.pres.slides.len(),
                s.status.clone(),
                s.zoom_percent(),
                s.zoom.is_none(),
                s.update_found.as_ref().map(|found| found.version.clone()),
                s.dirty(),
                s.show_notes,
                s.view,
            )
        };
        let chip = |text: String| div().whitespace_nowrap().child(text);
        let state = self.state().clone();
        let bar_button = |id: &'static str, label: &'static str, tip: &'static str, on: bool, f: fn(&mut AppState)| {
            let state = state.clone();
            div()
                .id(id)
                .px(px(7.0))
                .h(px(19.0))
                .flex()
                .items_center()
                .rounded(px(3.0))
                .when(on, |d| d.bg(c.accent_dim).text_color(c.accent_bright))
                .hover(move |s| s.bg(c.hover))
                .tooltip(Tooltip::text(tip))
                .on_click(move |_, _, cx| state.edit(cx, f))
                .child(label)
        };
        let zoom_button = |id: &'static str, glyph: &'static str, inward: bool| {
            let state = state.clone();
            div()
                .id(id)
                .tooltip(Tooltip::text(if inward { "Zoom In" } else { "Zoom Out" }))
                .w(px(24.0))
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(13.0))
                .hover(move |s| s.bg(c.hover).text_color(c.accent_bright))
                .on_click(move |_, _, cx| state.edit(cx, |s| if inward { s.zoom_in() } else { s.zoom_out() }))
                .child(glyph)
        };
        let update_state = self.state().clone();

        div()
            .h(px(metrics::STATUS_BAR_H))
            .flex_none()
            .flex()
            .items_center()
            .gap(px(12.0))
            .px(px(10.0))
            .bg(c.surface_2)
            .border_t_1()
            .border_color(c.line)
            .text_size(px(text::SMALL))
            .text_color(c.ink_soft)
            .child(chip(format!("Slide {slide} of {count}")))
            .child(chip(status))
            .when(dirty, |bar| bar.child(chip("Unsaved changes".into())))
            .child(div().flex_1())
            .when_some(available, |bar, version| {
                bar.child(
                    div()
                        .id("update-chip")
                        .text_color(c.accent_bright)
                        .hover(|s| s.underline())
                        .tooltip(Tooltip::text("A newer version is available"))
                        .on_click(move |_, _, cx| update_state.edit(cx, |s| s.dialog = Some(Dialog::UpdateAvailable)))
                        .child(format!("Version {version} available")),
                )
            })
            .child(bar_button("bar-notes", "Notes", "Show or hide the notes pane", notes, |s| s.show_notes = !s.show_notes))
            .child(bar_button("bar-normal", "Normal", "Normal view", view == View::Normal, |s| s.view = View::Normal))
            .child(bar_button("bar-sorter", "Slide Sorter", "Slide Sorter view", view == View::Sorter, |s| {
                s.commit_typing();
                s.view = View::Sorter
            }))
            .child(bar_button("bar-reading", "Reading View", "Show the slides in this window", false, |s| {
                let from = s.slide;
                s.start_show_as(from, crate::state::ShowMode::Reading)
            }))
            .child(bar_button("bar-show", "Slide Show", "Start the show from this slide (Shift+F5)", false, |s| {
                let from = s.slide;
                s.start_show(from)
            }))
            .child(
                div()
                    .flex()
                    .h(px(19.0))
                    .border_1()
                    .border_color(c.line)
                    .rounded(px(4.0))
                    .overflow_hidden()
                    .child(zoom_button("zoom-out", "\u{2212}", false))
                    .child(
                        div()
                            .min_w(px(52.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .border_l_1()
                            .border_r_1()
                            .border_color(c.line)
                            .child(format!("{zoom}%")),
                    )
                    .child(zoom_button("zoom-in", "+", true)),
            )
            .child(bar_button("bar-fit", "Fit", "Fit the slide to the window", fitting, |s| s.zoom = None))
    }
}

/// The bindings outside the keymap: the text inputs' editing keys, Escape.
fn fixed_bindings() -> Vec<gpui::KeyBinding> {
    let mut bindings = alterion_shell::controls::text_input_bindings();
    bindings.push(gpui::KeyBinding::new("escape", Cancel, Some(alterion_shell::keymap::CONTEXT)));
    bindings
}

const HANDOFF_POLL_MILLIS: u64 = 250;

fn every(cx: &mut Context<Workspace>, interval: Duration, tick: impl Fn(&mut Workspace, &mut Context<Workspace>) + 'static) {
    cx.spawn(async move |this, cx| {
        loop {
            cx.background_executor().timer(interval).await;
            if this.update(cx, |this, cx| tick(this, cx)).is_err() {
                break;
            }
        }
    })
    .detach();
}

impl Render for Workspace {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let choice = self.state().read(cx).theme;
        theme::sync(choice, window, cx);
        self.after_first_frame(window, cx);
        if std::mem::take(&mut self.come_forward) {
            window.activate_window();
        }
        self.sync_notes(window, cx);

        let c = *cx.colours();
        let font = cx.theme().font.clone();
        let (backstage, dialog, menu, greeting, show, notes, view) = {
            let s = self.state().read(cx);
            (
                s.backstage.is_some(),
                s.dialog.is_some(),
                s.context_menu.is_some(),
                !s.greetings.is_empty(),
                s.show.is_some(),
                s.show_notes,
                s.view,
            )
        };
        let reading = self.state().read(cx).show.as_ref().is_some_and(|x| x.mode == crate::state::ShowMode::Reading);
        // Reading View is a show in the window: the title and status bars stay.
        let show_full = show && !reading;
        // Presenter View with a second screen: the audience gets the slide
        // full screen there.
        let presenting = self.state().read(cx).show.as_ref().is_some_and(|x| x.mode == crate::state::ShowMode::Presenter);
        if presenting && !self.audience_asked {
            self.audience_asked = true;
            let here = window.display(cx).map(|d| d.id());
            let shared = self.shared.clone();
            cx.defer(move |cx| {
                crate::slideshow::open_audience(shared, here, cx);
            });
        } else if !presenting {
            self.audience_asked = false;
        }
        // The show takes the whole screen, and gives it back after.
        if show_full != self.full_screen_for_show {
            if show_full != window.is_fullscreen() {
                window.toggle_fullscreen();
            }
            self.full_screen_for_show = show_full;
        }

        let body = match view {
            View::Normal => div()
                .flex_1()
                .min_h_0()
                .flex()
                .child(self.thumbs.clone())
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .child(self.canvas.clone())
                        .when(notes, |col| {
                            col.child(
                                div()
                                    .h(px(96.0))
                                    .flex_none()
                                    .border_t_1()
                                    .border_color(c.line)
                                    .bg(c.surface)
                                    .p(px(6.0))
                                    .child(self.shared.notes.clone()),
                            )
                        }),
                )
                .when(self.state().read(cx).show_comments, |row| row.child(self.comments_pane(cx))),
            View::Sorter => div().flex_1().min_h_0().flex().child(self.thumbs.clone()),
            View::Outline => div().flex_1().min_h_0().flex().child(self.outline.clone()),
            View::NotesPage => div().flex_1().min_h_0().flex().child(self.notes_page.clone()),
        };

        div()
            .id("workspace")
            .key_context(alterion_shell::keymap::CONTEXT)
            .on_action(cx.listener(Self::run))
            .on_action(cx.listener(|this, _: &Cancel, _, cx| this.state().edit(cx, |s| s.context_menu = None)))
            .capture_any_mouse_down(|event, window, cx| {
                if event.button == MouseButton::Left && alterion_shell::chrome::begin_resize(event.position, window) {
                    cx.stop_propagation();
                }
            })
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .overflow_hidden()
            .bg(c.bg)
            .text_color(c.ink)
            .font_family(font)
            .text_size(px(text::BODY))
            .border_1()
            .border_color(c.line_soft)
            .when(!backstage && !show, |root| {
                root.child(self.title_bar.clone()).child(self.ribbon.clone()).child(body).child(self.status_bar(cx))
            })
            .when(backstage && !show, |root| root.child(self.backstage.clone()))
            .when(reading, |root| {
                root.child(self.title_bar.clone()).child(div().flex_1().min_h_0().flex().child(self.show.clone())).child(self.status_bar(cx))
            })
            .when(show_full, |root| root.child(self.show.clone()))
            .when(menu, |root| root.child(self.context_menu.clone()))
            .when(dialog, |root| root.child(self.dialogs.clone()))
            .when(greeting, |root| root.child(self.welcome.clone()))
            .child(alterion_shell::chrome::resize_edges(window))
    }
}

/// Carry out one action, however it was asked for: a key, a ribbon button or
/// a menu row.
pub fn run_action(shared: &Shared, action: Action, window: &mut Window, cx: &mut App) {
    let state = &shared.state;
    let typing = state.read(cx).editing.is_some();
    match action {
        Action::New => state.edit(cx, |s| s.backstage = Some(BackstagePage::New)),
        Action::Open => state.edit(cx, |s| s.backstage = Some(BackstagePage::Open)),
        Action::Save => state.edit(cx, |s| {
            if !s.save() {
                s.backstage = Some(BackstagePage::SaveAs);
            }
        }),
        Action::SaveAs => state.edit(cx, |s| s.backstage = Some(BackstagePage::SaveAs)),
        Action::Print => state.edit(cx, |s| s.backstage = Some(BackstagePage::Print)),
        Action::Export => state.edit(cx, |s| s.backstage = Some(BackstagePage::Export)),
        Action::Close => state.edit(cx, |s| s.guard(PendingAction::Close)),

        Action::Undo => state.edit(cx, |s| s.undo()),
        Action::Redo => state.edit(cx, |s| s.redo()),
        Action::Copy => copy(shared, false, cx),
        Action::Cut => copy(shared, true, cx),
        Action::Paste => paste(shared, cx),
        Action::Duplicate => {
            let thumbs = state.read(cx).view == View::Sorter || crate::thumbs::has_focus(window, cx);
            state.edit(cx, |s| {
                if thumbs || s.selected.is_empty() {
                    let i = s.slide;
                    s.duplicate_slide(i)
                } else {
                    s.duplicate_selected()
                }
            })
        }
        Action::Delete => {
            let thumbs = state.read(cx).view == View::Sorter || crate::thumbs::has_focus(window, cx);
            state.edit(cx, |s| {
                if typing {
                    s.delete_text(true, false)
                } else if thumbs {
                    let i = s.slide;
                    s.delete_slide(i)
                } else {
                    s.delete_selected()
                }
            })
        }
        Action::SelectAll => state.edit(cx, |s| s.select_all()),
        Action::Find => state.edit(cx, |s| s.dialog = Some(Dialog::Find { replace: false })),
        Action::Replace => state.edit(cx, |s| s.dialog = Some(Dialog::Find { replace: true })),

        Action::Bold => state.edit(cx, |s| s.toggle_bold()),
        Action::Italic => state.edit(cx, |s| s.toggle_italic()),
        Action::Underline => state.edit(cx, |s| s.toggle_underline()),
        Action::AlignLeft => state.edit(cx, |s| s.align_text(adk_core::text::Align::Left)),
        Action::AlignCentre => state.edit(cx, |s| s.align_text(adk_core::text::Align::Centre)),
        Action::AlignRight => state.edit(cx, |s| s.align_text(adk_core::text::Align::Right)),
        Action::Justify => state.edit(cx, |s| s.align_text(adk_core::text::Align::Justify)),
        Action::GrowFont => state.edit(cx, |s| s.step_size(true)),
        Action::ShrinkFont => state.edit(cx, |s| s.step_size(false)),

        Action::NewSlide => state.edit(cx, |s| s.new_slide(None)),
        Action::Group => state.edit(cx, |s| s.group()),
        Action::Ungroup => state.edit(cx, |s| s.ungroup()),
        Action::InsertLink => state.edit(cx, |s| s.dialog = Some(Dialog::InsertLink)),
        Action::InsertTextBox => state.edit(cx, |s| s.insert_text_box()),
        Action::InsertPicture => state.edit(cx, |s| s.dialog = Some(Dialog::InsertPicture)),

        Action::StartShow => state.edit(cx, |s| s.start_show(0)),
        Action::StartFromCurrent => state.edit(cx, |s| {
            let from = s.slide;
            s.start_show(from)
        }),

        Action::ZoomIn => state.edit(cx, |s| s.zoom_in()),
        Action::ZoomOut => state.edit(cx, |s| s.zoom_out()),
        Action::FitToWindow => state.edit(cx, |s| s.zoom = None),
        Action::NextSlide => state.edit(cx, |s| s.step_slide(1)),
        Action::PreviousSlide => state.edit(cx, |s| s.step_slide(-1)),
    }
    if window.focused(cx).is_none() {
        window.focus(&shared.canvas_focus, cx);
    }
}

/// Copy or cut: the selected text while typing, else the selected shapes,
/// with their text on the system clipboard for other programs.
pub fn copy(shared: &Shared, cut: bool, cx: &mut App) {
    let state = &shared.state;
    if state.read(cx).editing.is_some() {
        if let Some(text) = state.read(cx).selected_text() {
            cx.write_to_clipboard(gpui::ClipboardItem::new_string(text));
            if cut {
                state.edit(cx, |s| s.delete_text(false, false));
            }
        }
        return;
    }
    let text = state.edit(cx, |s| s.copy_selected());
    if let Some(text) = text {
        cx.write_to_clipboard(gpui::ClipboardItem::new_string(text));
        if cut {
            state.edit(cx, |s| s.delete_selected());
        }
    }
}

/// Paste: this application's own shapes when the clipboard still holds
/// what was copied here, else a picture, else text.
pub fn paste(shared: &Shared, cx: &mut App) {
    let state = &shared.state;
    let item = cx.read_from_clipboard();
    let text = item.as_ref().and_then(|i| i.text());
    let ours = state.read(cx).clip.as_ref().map(|c| c.text.clone());
    if state.read(cx).editing.is_none()
        && let Some(ours) = ours
        && text.as_deref().is_none_or(|t| t == ours)
    {
        state.edit(cx, |s| s.paste_shapes(457_200 / 2));
        return;
    }
    if let Some(item) = &item {
        for entry in item.entries() {
            if let gpui::ClipboardEntry::Image(image) = entry {
                let ext = match image.format {
                    gpui::ImageFormat::Jpeg => "jpeg",
                    gpui::ImageFormat::Gif => "gif",
                    _ => "png",
                };
                if matches!(image.format, gpui::ImageFormat::Png | gpui::ImageFormat::Jpeg | gpui::ImageFormat::Gif) {
                    let bytes = image.bytes.clone();
                    state.edit(cx, |s| s.insert_picture_bytes(bytes, ext, "Pasted picture"));
                    return;
                }
            }
        }
    }
    if let Some(text) = text {
        state.edit(cx, |s| s.paste_text(&text));
    }
}

/// What the window's close button does: ask about unsaved work first.
pub fn ask_to_quit(state: &Entity<AppState>) -> impl Fn(&mut Window, &mut App) + 'static {
    let state = state.clone();
    move |_, cx| state.edit(cx, |s| s.guard(PendingAction::Quit))
}

#[cfg(all(test, not(target_family = "wasm")))]
mod tests {
    use super::*;

    /// The whole editor in a window with no screen.
    fn open_editor(cx: &mut gpui::TestAppContext) -> (Entity<Workspace>, &mut gpui::VisualTestContext) {
        cx.update(|cx| cx.set_global(alterion_shell::theme::Theme::new(alterion_shell::theme::Palette::Light)));
        let (workspace, cx) = cx.add_window_view(|window, cx| {
            crate::named();
            let state = cx.new(|_| {
                let mut s = AppState::new();
                s.backstage = None;
                s.greetings.clear();
                s.dialog = None;
                s
            });
            Workspace::new(state, window, cx)
        });
        for _ in 0..3 {
            cx.run_until_parked();
            cx.update(|window, _| window.refresh());
        }
        cx.run_until_parked();
        (workspace, cx)
    }

    #[gpui::test]
    fn a_double_click_in_the_editor_starts_typing(cx: &mut gpui::TestAppContext) {
        let (workspace, cx) = open_editor(cx);
        let canvas = workspace.read_with(cx, |w, _| w.canvas.clone());
        let (id, at) = canvas.read_with(cx, |c, _| c.middle_of_first_shape()).expect("the slide was never drawn");
        for count in [1, 2] {
            cx.simulate_event(gpui::MouseDownEvent { button: MouseButton::Left, position: at, modifiers: Default::default(), click_count: count, first_mouse: false });
            cx.simulate_event(gpui::MouseUpEvent { button: MouseButton::Left, position: at, modifiers: Default::default(), click_count: count });
            cx.run_until_parked();
        }
        let editing = workspace.read_with(cx, |w, cx| w.state().read(cx).editing.as_ref().map(|e| e.shape));
        assert_eq!(editing, Some(id), "a double click did not start typing");
        cx.simulate_keystrokes("H i");
        let text = workspace.read_with(cx, |w, cx| {
            let s = w.state().read(cx);
            s.current().and_then(|sl| sl.shape(id)).and_then(adk_core::shape::Shape::text).map(|b| b.plain_text()).unwrap_or_default()
        });
        assert_eq!(text, "Hi");
    }
}
