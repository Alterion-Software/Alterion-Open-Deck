//! The File menu (backstage): Home, Info, New, Open, Save, Save As, Print,
//! Export, Account, About and Options, covering the whole window while it
//! is open, as PowerPoint's does.

use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

use adk_core::theme::BUILT_IN;
use adk_render::pdf::Layout as PdfLayout;
use alterion_shell::backstage::{
    About, AttributionGroup, Typed, confirmation, ending_with, field, fill, hint, info_card, kilobytes,
    link_button, opt_aside, opt_check, opt_head, opt_note, read_only, sep, setting, stat_tiles, sub,
    title,
};
use gpui::{
    AnyElement, App, AppContext as _, Context, Div, Entity, FontWeight, MouseButton, RenderImage, ScrollHandle, SharedString,
    Stateful, Subscription, Window, div, img, point, prelude::*, px,
};

use crate::browser::{Browse, Export, FileBrowser};
use crate::controls::{Button, Choice, Scrollbar, Select, TextInput};
use crate::keymap::Action;
use crate::state::{AppState, BackstagePage, Dialog, Edit, OptionsPage, PendingAction, UNTITLED, Working, documents_dir};
use crate::theme::{ActiveTheme, metrics};
use crate::workspace::Shared;

fn edit_or_dash(text: &str) -> String {
    if text.trim().is_empty() { "-".to_string() } else { text.trim().to_string() }
}

struct Fields {
    user_name: Entity<TextInput>,
    initials: Entity<TextInput>,
    company: Entity<TextInput>,
    issuer: Entity<TextInput>,
    client_id: Entity<TextInput>,
    copies: Entity<TextInput>,
    pdf_target: Entity<TextInput>,
    print_range: Entity<TextInput>,
    doc_title: Entity<TextInput>,
    doc_author: Entity<TextInput>,
}

/// The File menu, covering the whole window while it is open.
pub struct Backstage {
    shared: Shared,
    scroll: ScrollHandle,
    page: Option<BackstagePage>,
    options_page: Option<OptionsPage>,
    fields: Fields,
    browser: Entity<FileBrowser>,
    export: Entity<FileBrowser>,
    /// The built-in themes' title slides, drawn once.
    theme_pictures: Vec<Arc<RenderImage>>,
    /// The first slide, for the Info page.
    cover: Option<Arc<RenderImage>>,
    print_thumbs: Vec<Option<Arc<RenderImage>>>,
    retired: Vec<Arc<RenderImage>>,
    queues: Option<Result<Vec<crate::spooler::Printer>, crate::spooler::NoPrinters>>,
    chosen: Option<String>,
    busy: bool,
    print_message: Option<String>,
    show_attributions: bool,
    recording: Option<Action>,
    displaced: Option<(Action, Action)>,
    interceptor: Option<Subscription>,
    details_open: bool,
}

impl Backstage {
    pub fn new(shared: &Shared, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let state = shared.state.clone();
        cx.observe(&state, |this, state, cx| {
            if state.read(cx).backstage.is_none() {
                this.page = None;
                this.options_page = None;
            }
        })
        .detach();
        let fields = Fields {
            user_name: field("", window, cx, |this, text, _, _, cx| this.shared.state.edit(cx, |s| s.user_name = text)),
            initials: field("", window, cx, |this, text, _, _, cx| this.shared.state.edit(cx, |s| s.user_initials = text)),
            company: field("", window, cx, |this, text, _, _, cx| this.shared.state.edit(cx, |s| s.company = text)),
            issuer: field("https://auth.example.com", window, cx, |this, text, _, _, cx| {
                let value = text.trim().trim_end_matches('/').to_string();
                if this.shared.state.read(cx).idp_issuer != value {
                    this.shared.state.edit(cx, |s| s.idp_issuer = value);
                }
            }),
            client_id: field("alterion-open-deck", window, cx, |this, text, _, _, cx| {
                let value = text.trim().to_string();
                if this.shared.state.read(cx).idp_client_id != value {
                    this.shared.state.edit(cx, |s| s.idp_client_id = value);
                }
            }),
            copies: field("1", window, cx, |_, _, _, _, _| {}),
            pdf_target: field("", window, cx, |_, _, _, _, _| {}),
            print_range: field("All slides", window, cx, |this, text, _, _, cx| {
                this.shared.state.edit(cx, |s| s.print_range = text)
            }),
            doc_title: field("Add a title", window, cx, |this, text, typed, _, cx| {
                if typed == Typed::Settled {
                    let author = this.shared.state.read(cx).pres.props.creator.clone();
                    if this.shared.state.read(cx).pres.props.title != text {
                        this.shared.state.edit(cx, |s| s.set_properties(&text, &author, "", ""));
                    }
                }
            }),
            doc_author: field("Add an author", window, cx, |this, text, typed, _, cx| {
                if typed == Typed::Settled {
                    let title = this.shared.state.read(cx).pres.props.title.clone();
                    if this.shared.state.read(cx).pres.props.creator != text {
                        this.shared.state.edit(cx, |s| s.set_properties(&title, &text, "", ""));
                    }
                }
            }),
        };
        let browser = cx.new(|cx| FileBrowser::new(shared, Browse::Open, window, cx));
        let export = cx.new(|cx| FileBrowser::new(shared, Browse::Export(Export::Pdf), window, cx));
        Self {
            shared: shared.clone(),
            scroll: ScrollHandle::new(),
            page: None,
            options_page: None,
            fields,
            browser,
            export,
            theme_pictures: Vec::new(),
            cover: None,
            print_thumbs: Vec::new(),
            retired: Vec::new(),
            queues: None,
            chosen: None,
            busy: false,
            print_message: None,
            show_attributions: false,
            recording: None,
            displaced: None,
            interceptor: None,
            details_open: false,
        }
    }

    fn state(&self) -> &Entity<AppState> {
        &self.shared.state
    }

    /// Start a page afresh.
    fn enter(&mut self, page: BackstagePage, cx: &mut Context<Self>) {
        self.scroll.set_offset(point(px(0.0), px(0.0)));
        self.show_attributions = false;
        self.stop_recording();
        if self.theme_pictures.is_empty() && matches!(page, BackstagePage::Home | BackstagePage::New) {
            self.theme_pictures = BUILT_IN
                .iter()
                .filter_map(|spec| crate::pictures::slide(&adk_core::templates::blank(spec), 0, 416.0, false).map(|(p, _)| p))
                .collect();
        }
        match page {
            BackstagePage::Info => {
                let cover = {
                    let s = self.state().read(cx);
                    crate::pictures::slide(&s.pres, 0, 480.0, false).map(|(p, _)| p)
                };
                if let Some(old) = std::mem::replace(&mut self.cover, cover) {
                    self.retired.push(old);
                }
                let (t, a) = {
                    let p = &self.state().read(cx).pres.props;
                    (p.title.clone(), p.creator.clone())
                };
                fill(&self.fields.doc_title.clone(), t, cx);
                fill(&self.fields.doc_author.clone(), a, cx);
            }
            BackstagePage::Open => self.browser.update(cx, |b, cx| b.reset(Browse::Open, cx)),
            BackstagePage::Save | BackstagePage::SaveAs => self.browser.update(cx, |b, cx| b.reset(Browse::Save, cx)),
            BackstagePage::Print => self.enter_print(cx),
            BackstagePage::Export => self.export.update(cx, |b, cx| b.reset(Browse::Export(Export::Pdf), cx)),
            BackstagePage::Account => self.refresh_if_due(cx),
            BackstagePage::Home | BackstagePage::New | BackstagePage::About | BackstagePage::Options => {}
        }
    }

    /// Fill every field an Options page shows from the state.
    fn enter_options(&mut self, page: OptionsPage, cx: &mut Context<Self>) {
        self.stop_recording();
        self.displaced = None;
        let (name, initials, company, issuer, client) = {
            let s = self.state().read(cx);
            (
                s.user_name.clone(),
                s.user_initials.clone(),
                s.company.clone(),
                s.idp_issuer.clone(),
                s.idp_client_id.clone(),
            )
        };
        let f = &self.fields;
        let pairs = [
            (f.user_name.clone(), name),
            (f.initials.clone(), initials),
            (f.company.clone(), company),
            (f.issuer.clone(), issuer),
            (f.client_id.clone(), client),
        ];
        for (input, text) in pairs {
            fill(&input, text, cx);
        }
        if page == OptionsPage::Account {
            self.refresh_if_due(cx);
        }
    }

    /// Read the account back from the provider when a page showing it is
    /// opened. The window focus handler is the other trigger, and it is the
    /// one that cannot be relied on: a compositor is under no obligation to
    /// report focus the way an application expects. The staleness floor is
    /// shared with the focus path, so opening the page repeatedly does not
    /// turn into a stream of requests.
    fn refresh_if_due(&self, cx: &mut Context<Self>) {
        let due = {
            let read = self.state().read(cx);
            read.session.is_some()
                && read.account_checked_at.is_none_or(|at| at.elapsed() >= crate::state::ACCOUNT_RECHECK)
        };
        if due {
            let state = self.state().clone();
            cx.defer(move |cx| {
                state.edit(cx, |s| s.account_checked_at = Some(web_time::Instant::now()));
                crate::account::refresh_account(&state, cx);
            });
        }
    }

    // ------------------------------------------------------------- nav

    fn nav(&self, page: BackstagePage, cx: &mut Context<Self>) -> Div {
        let c = *cx.colours();
        let shared = self.shared.clone();
        let item = |entry: BackstagePage, cx: &App| {
            let active = entry == page;
            let shared = shared.clone();
            let group: SharedString = format!("bs-{entry:?}").into();
            div()
                .id(SharedString::from(format!("bs-item-{entry:?}")))
                .group(group.clone())
                .flex()
                .items_center()
                .gap(px(11.0))
                .px(px(18.0))
                .py(px(8.0))
                .border_l_2()
                .border_color(if active { c.accent } else { gpui::transparent_black() })
                .bg(if active { c.accent_dim } else { gpui::transparent_black() })
                .text_size(px(13.0))
                .text_color(if active { c.accent_bright } else { c.ink_soft })
                .when(!active, |d| d.hover(move |s| s.bg(c.hover).text_color(c.ink)))
                .on_click(move |_, window, cx| {
                    shared.state.edit(cx, |s| s.backstage_message = None);
                    if entry == BackstagePage::Save {
                        crate::workspace::run_action(&shared, Action::Save, window, cx);
                    } else {
                        shared.state.edit(cx, |s| s.backstage = Some(entry));
                    }
                })
                .child(
                    div().w(px(16.0)).flex_none().flex().justify_center().child(
                        crate::icons::icon(entry.glyph(), 16.0, cx)
                            .text_color(if active { c.accent } else { c.ink_faint })
                            .group_hover(group, move |s| s.text_color(c.accent)),
                    ),
                )
                .child(entry.label())
        };
        let rule = || div().h(px(1.0)).mx(px(14.0)).my(px(7.0)).bg(c.line);
        let back = self.state().clone();
        let close = self.state().clone();

        div()
            .w(px(196.0))
            .flex_none()
            .h_full()
            .flex()
            .flex_col()
            .pt(px(6.0))
            .pb(px(10.0))
            .bg(c.surface_2)
            .border_r_1()
            .border_color(c.line)
            .child(
                div()
                    .id("bs-back")
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .h(px(40.0))
                    .px(px(14.0))
                    .text_size(px(13.0))
                    .text_color(c.accent)
                    .hover(move |s| s.bg(c.hover))
                    .on_click(move |_, _, cx| {
                        back.edit(cx, |s| {
                            s.backstage = None;
                            s.backstage_message = None;
                        })
                    })
                    .child(crate::icons::icon("back", 18.0, cx).text_color(c.accent))
                    .child("Back"),
            )
            .children(
                [
                    BackstagePage::Home,
                    BackstagePage::Info,
                    BackstagePage::New,
                    BackstagePage::Open,
                    BackstagePage::Save,
                    BackstagePage::SaveAs,
                    BackstagePage::Print,
                    BackstagePage::Export,
                ]
                .into_iter()
                .map(|entry| item(entry, cx)),
            )
            // Everything above is about the presentation; what follows is about
            // the application, so it sits at the foot of the list.
            .child(div().flex_1().min_h(px(12.0)))
            .child(rule())
            .child(item(BackstagePage::Account, cx))
            .child(item(BackstagePage::About, cx))
            .child(item(BackstagePage::Options, cx))
            .child(rule())
            .child(
                div()
                    .id("bs-close")
                    .flex()
                    .items_center()
                    .gap(px(11.0))
                    .px(px(18.0))
                    .py(px(8.0))
                    .border_l_2()
                    .border_color(gpui::transparent_black())
                    .text_size(px(13.0))
                    .text_color(c.ink_soft)
                    .hover(move |s| s.bg(c.hover).text_color(c.ink))
                    .on_click(move |_, _, cx| close.edit(cx, |s| s.guard(PendingAction::Close)))
                    .child(
                        div()
                            .w(px(16.0))
                            .flex()
                            .justify_center()
                            .child(crate::icons::icon("x", 16.0, cx).text_color(c.ink_faint)),
                    )
                    .child("Close"),
            )
    }

    // ------------------------------------------------------------- Info

    /// What the presentation is and what it holds.
    fn info(&self, cx: &mut Context<Self>) -> AnyElement {
        let c = *cx.colours();
        let s = self.state().read(cx);
        let pres = &s.pres;
        let path = s.path.as_ref().map(|p| p.display().to_string()).unwrap_or_else(|| "Not saved yet".to_string());
        let hidden = pres.slides.iter().filter(|sl| sl.hidden).count();
        let words: usize = pres
            .slides
            .iter()
            .flat_map(|sl| sl.tree.iter())
            .filter_map(|sh| sh.text())
            .map(|b| b.plain_text().split_whitespace().count())
            .sum();
        let notes = pres.slides.iter().filter(|sl| !sl.notes_text().trim().is_empty()).count();
        let figures = vec![
            ("Slides", pres.slides.len().to_string()),
            ("Hidden slides", hidden.to_string()),
            ("Words", words.to_string()),
            ("Slides with notes", notes.to_string()),
        ];
        let on_disk = s.path.as_ref().and_then(|p| alterion_fs::metadata(p).ok());
        let size = on_disk.as_ref().map(|m| kilobytes(m.len())).unwrap_or_else(|| "-".to_string());
        let modified = on_disk
            .as_ref()
            .and_then(|m| m.modified().ok())
            // By way of the epoch: the browser's disk keeps web_time's
            // SystemTime, which chrono does not convert from.
            .and_then(|time| time.duration_since(web_time::SystemTime::UNIX_EPOCH).ok())
            .and_then(|since| chrono::DateTime::from_timestamp_millis(i64::try_from(since.as_millis()).ok()?))
            .map(|time| time.with_timezone(&chrono::Local).format("%-d %B %Y, %H:%M").to_string())
            .unwrap_or_else(|| "-".to_string());
        let (w, h) = (pres.slide_size.cx.0 as f64 / 914_400.0, pres.slide_size.cy.0 as f64 / 914_400.0);
        let properties = vec![
            ("Format".to_string(), crate::browser::SAVE_KINDS.iter().find(|(k, _)| *k == s.kind).map_or("", |(_, n)| n).to_string()),
            ("Size".to_string(), size),
            ("Modified".to_string(), modified),
            ("Slide size".to_string(), format!("{w:.2} x {h:.2} in")),
            ("Theme".to_string(), s.theme_name()),
            ("Unsaved changes".to_string(), if s.dirty() { "Yes" } else { "No" }.to_string()),
        ];
        let people = vec![
            ("Title".to_string(), edit_or_dash(&pres.props.title)),
            ("Author".to_string(), edit_or_dash(&pres.props.creator)),
        ];
        let thumbnail = self.cover.clone();

        div()
            .child(
                div()
                    .mb(px(20.0))
                    .child(title(s.name(), cx).mb(px(0.0)))
                    .child(div().mt(px(5.0)).text_size(px(11.0)).text_color(c.ink_faint).child(path)),
            )
            .children(confirmation(s.backstage_message.clone(), cx))
            .child(stat_tiles(figures, cx))
            .child(
                div()
                    .mt(px(16.0))
                    .flex()
                    .flex_wrap()
                    .items_start()
                    .gap(px(14.0))
                    .max_w(px(940.0))
                    .children(thumbnail.map(|image| {
                        div()
                            .flex_none()
                            .p(px(10.0))
                            .bg(c.surface_2)
                            .border_1()
                            .border_color(c.line)
                            .rounded(px(8.0))
                            .child(img(image).w(px(240.0)).h(px(135.0)))
                    }))
                    .child(info_card("Properties", properties, cx).flex_1().min_w(px(280.0)).max_w(px(360.0)))
                    .child(info_card("Related people", people, cx).flex_1().min_w(px(240.0)).max_w(px(320.0))),
            )
            .child(opt_head("Properties", false, cx))
            .child(setting("Title", "Written into the file, and shown by file browsers", self.fields.doc_title.clone(), cx))
            .child(setting("Author", "", self.fields.doc_author.clone(), cx))
            .into_any_element()
    }

    // ------------------------------------------------------------- Home

    fn home(&self, cx: &mut Context<Self>) -> AnyElement {
        let c = *cx.colours();
        let greeting = {
            let name = self.state().read(cx).display_name();
            if name.is_empty() { "Good to see you".to_string() } else { format!("Welcome, {name}") }
        };
        let recent = self.state().read(cx).recent.clone();
        let state = self.state().clone();
        let tiles = self.theme_tiles(cx);
        div()
            .child(title(greeting, cx))
            .child(sub("New", cx))
            .child(div().flex().flex_wrap().gap(px(14.0)).children(tiles))
            .child(sub("Recent", cx))
            .child(if recent.is_empty() {
                hint("Presentations you open or save show here.", cx).into_any_element()
            } else {
                div()
                    .max_w(px(680.0))
                    .children(recent.iter().take(8).enumerate().map(|(index, entry)| {
                        let path = entry.path.clone();
                        let state = state.clone();
                        div()
                            .id(("home-recent", index))
                            .flex()
                            .items_center()
                            .gap(px(12.0))
                            .px(px(10.0))
                            .py(px(8.0))
                            .rounded(px(4.0))
                            .hover(move |s| s.bg(c.hover))
                            .on_click(move |_, _, cx| state.edit(cx, |s| s.guard(PendingAction::Open(path.clone()))))
                            .child(crate::icons::icon("file-output", 20.0, cx).text_color(c.accent))
                            .child(
                                div()
                                    .min_w_0()
                                    .child(div().text_size(px(13.0)).child(entry.name.clone()))
                                    .child(div().text_size(px(11.0)).text_color(c.ink_faint).child(entry.path.display().to_string())),
                            )
                    }))
                    .into_any_element()
            })
            .into_any_element()
    }

    /// A tile per built-in theme, each a picture of its title slide.
    fn theme_tiles(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let c = *cx.colours();
        BUILT_IN
            .iter()
            .enumerate()
            .map(|(i, spec)| {
                let state = self.state().clone();
                let picture = self.theme_pictures.get(i).cloned();
                div()
                    .id(("new-theme", i))
                    .w(px(208.0))
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .on_click(move |_, _, cx| state.edit(cx, |s| s.guard(PendingAction::New(i))))
                    .child(
                        div()
                            .w(px(208.0))
                            .h(px(117.0))
                            .border_1()
                            .border_color(c.line)
                            .rounded(px(4.0))
                            .overflow_hidden()
                            .hover(move |s| s.border_color(c.accent))
                            .children(picture.map(|p| img(p).w(px(206.0)).h(px(115.0)))),
                    )
                    .child(div().text_size(px(12.0)).child(if i == 0 { format!("Blank ({})", spec.name) } else { spec.name.to_string() }))
                    .into_any_element()
            })
            .collect()
    }

    fn new_page(&self, cx: &mut Context<Self>) -> AnyElement {
        let tiles = self.theme_tiles(cx);
        div()
            .child(title("New", cx))
            .child(hint("Each theme sets the colours, fonts and backgrounds of every layout. The Design tab changes the theme later.", cx))
            .child(div().mt(px(12.0)).flex().flex_wrap().gap(px(14.0)).children(tiles))
            .into_any_element()
    }

    // ------------------------------------------------------------- Print

    fn print_page(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let c = *cx.colours();
        let (setup, count, range) = {
            let s = self.state().read(cx);
            (s.print_setup.clone(), s.pres.slides.len(), s.print_range.clone())
        };
        let state = self.state().clone();
        let this = cx.entity().downgrade();
        let layout_value = match setup.layout {
            PdfLayout::Slides => "slides".to_string(),
            PdfLayout::Notes => "notes".into(),
            PdfLayout::Outline => "outline".into(),
            PdfLayout::Handouts(n) => format!("handouts-{n}"),
        };
        let layouts = vec![
            Choice::new("slides", "Full Page Slides"),
            Choice::new("notes", "Notes Pages"),
            Choice::new("outline", "Outline"),
            Choice::new("handouts-1", "Handouts: 1 Slide"),
            Choice::new("handouts-2", "Handouts: 2 Slides"),
            Choice::new("handouts-3", "Handouts: 3 Slides"),
            Choice::new("handouts-4", "Handouts: 4 Slides"),
            Choice::new("handouts-6", "Handouts: 6 Slides"),
            Choice::new("handouts-9", "Handouts: 9 Slides"),
        ];
        let set_layout = state.clone();
        let layout = Select::new("print-layout", layout_value, layouts).on_change(move |value, _, cx| {
            let layout = match value {
                "notes" => PdfLayout::Notes,
                "outline" => PdfLayout::Outline,
                v => match v.strip_prefix("handouts-").and_then(|n| n.parse().ok()) {
                    Some(n) => PdfLayout::Handouts(n),
                    None => PdfLayout::Slides,
                },
            };
            set_layout.edit(cx, |s| s.print_setup.layout = layout);
        });
        let set_paper = state.clone();
        let paper = Select::new(
            "print-paper",
            if setup.paper == adk_render::pdf::LETTER { "letter" } else { "a4" },
            vec![Choice::new("a4", "A4"), Choice::new("letter", "Letter")],
        )
        .on_change(move |value, _, cx| {
            let paper = if value == "letter" { adk_render::pdf::LETTER } else { adk_render::pdf::A4 };
            set_paper.edit(cx, |s| s.print_setup.paper = paper);
        });
        let toggles = state.clone();
        let grey = state.clone();

        let printers: AnyElement = match &self.queues {
            None => hint("Looking for printers...", cx).into_any_element(),
            Some(Err(why)) => opt_note(why.message(), cx).into_any_element(),
            Some(Ok(list)) => {
                let chosen = self.chosen.clone().or_else(|| list.first().map(|p| p.name.clone())).unwrap_or_default();
                let pick = this.clone();
                Select::new("print-printer", chosen, list.iter().map(|p| Choice::new(&p.name, &p.name)).collect())
                    .on_change(move |value, _, cx| {
                        let value = value.to_string();
                        let _ = pick.update(cx, |this, cx| {
                            this.chosen = Some(value);
                            cx.notify();
                        });
                    })
                    .into_any_element()
            }
        };
        let can_print = matches!(&self.queues, Some(Ok(list)) if !list.is_empty()) && !self.busy;
        let send = this.clone();
        let save_pdf = this.clone();

        let range_ok = range.trim().is_empty() || adk_render::pdf::parse_range(&range, count).is_some();
        let settings = div()
            .w(px(340.0))
            .flex_none()
            .child(title("Print", cx))
            .children(confirmation(self.print_message.clone(), cx))
            .child(sub("Printer", cx))
            .child(printers)
            .child(setting("Copies", "", div().max_w(px(80.0)).child(self.fields.copies.clone()), cx))
            .child(
                div().mt(px(8.0)).flex().gap(px(8.0)).child(
                    Button::new("print-go", if self.busy { "Printing..." } else { "Print" })
                        .primary()
                        .disabled(!can_print || !range_ok)
                        .on_click(move |_, _, cx| {
                            let _ = send.update(cx, |this, cx| this.send(cx));
                        }),
                ),
            )
            .child(sub("Settings", cx))
            .child(setting("Slides", "Blank prints them all; or 1-3, 5", self.fields.print_range.clone(), cx))
            .children((!range_ok).then(|| alterion_shell::dialogs::problem(format!("There is no slide {range} in a deck of {count}."), c)))
            .child(setting("Layout", "", layout, cx))
            .child(setting("Paper", "For notes, outlines and handouts", paper, cx))
            .child(opt_check("print-frame", "Frame slides", setup.frame, move |_, cx| {
                toggles.edit(cx, |s| s.print_setup.frame = !s.print_setup.frame)
            }, cx))
            .child(opt_check("print-grey", "Grayscale", setup.grayscale, move |_, cx| {
                grey.edit(cx, |s| s.print_setup.grayscale = !s.print_setup.grayscale)
            }, cx))
            .child(sub("Save as PDF", cx))
            .child(setting("File", "", self.fields.pdf_target.clone(), cx))
            .child(Button::new("print-pdf", "Save as PDF").disabled(!range_ok).on_click(move |_, _, cx| {
                let _ = save_pdf.update(cx, |this, cx| this.save_pdf(cx));
            }));

        // The preview: the slides that will print, small.
        let slides = self.print_slides(cx);
        let (pw, ph) = {
            let s = self.state().read(cx);
            (180.0, crate::pictures::height_for(&s.pres, 180.0))
        };
        let thumbs: Vec<AnyElement> = slides
            .iter()
            .take(24)
            .filter_map(|i| {
                let image = self.print_thumbs.get(*i).cloned().flatten()?;
                Some(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(3.0))
                        .child(div().border_1().border_color(c.line).child(img(image).w(px(pw as f32)).h(px(ph as f32))))
                        .child(div().text_size(px(10.0)).text_color(c.ink_faint).child(format!("Slide {}", i + 1)))
                        .into_any_element(),
                )
            })
            .collect();
        let preview = div()
            .id("print-preview")
            .flex_1()
            .min_w_0()
            .h_full()
            .overflow_y_scroll()
            .p(px(16.0))
            .bg(c.surface_3)
            .rounded(px(6.0))
            .child(div().flex().flex_wrap().gap(px(12.0)).children(thumbs))
            .child(hint(format!("{} slide{} will print.", slides.len(), if slides.len() == 1 { "" } else { "s" }), cx));

        div().size_full().flex().gap(px(26.0)).child(div().id("print-settings").h_full().overflow_y_scroll().child(settings)).child(preview).into_any_element()
    }

    /// The slides Print and Save as PDF take: the range typed, else every
    /// slide that is not hidden.
    fn print_slides(&self, cx: &App) -> Vec<usize> {
        let s = self.state().read(cx);
        let count = s.pres.slides.len();
        if s.print_range.trim().is_empty() {
            (0..count).filter(|i| !s.pres.slides[*i].hidden).collect()
        } else {
            adk_render::pdf::parse_range(&s.print_range, count).unwrap_or_default()
        }
    }

    fn print_document(&self, cx: &App) -> Vec<u8> {
        let mut setup = self.state().read(cx).print_setup.clone();
        setup.slides = self.print_slides(cx);
        adk_render::pdf::write(&self.state().read(cx).pres, &setup)
    }

    fn send(&mut self, cx: &mut Context<Self>) {
        let Some(Ok(list)) = &self.queues else { return };
        let Some(printer) = self.chosen.clone().or_else(|| list.first().map(|p| p.name.clone())) else { return };
        let copies = self.fields.copies.read(cx).text().trim().parse::<u16>().unwrap_or(1).clamp(1, 999);
        let document = self.print_document(cx);
        let title = self.state().read(cx).name();
        self.busy = true;
        cx.notify();
        let this = cx.entity().downgrade();
        crate::cloud::off_thread(
            cx,
            move || crate::spooler::spool(&printer, &title, &document, copies),
            move |outcome, cx| {
                let message = match outcome {
                    Some(Ok(job)) => format!("Sent to the printer ({job})"),
                    Some(Err(why)) => format!("Could not print: {why}"),
                    None => "Could not print: the print job stopped unexpectedly".to_string(),
                };
                let _ = this.update(cx, |this, cx| {
                    this.busy = false;
                    this.print_message = Some(message);
                    cx.notify();
                });
            },
        );
    }

    fn save_pdf(&mut self, cx: &mut Context<Self>) {
        let typed = self.fields.pdf_target.read(cx).text().trim().to_string();
        if typed.is_empty() {
            return;
        }
        let target = ending_with(Path::new(&typed), "pdf", &["pdf"]);
        let document = self.print_document(cx);
        self.print_message = Some(match alterion_fs::write(&target, document) {
            Ok(()) => {
                crate::state::delivered(&target);
                format!("Saved {}", target.display())
            }
            Err(why) => format!("Could not save the PDF: {why}"),
        });
        cx.notify();
    }

    fn enter_print(&mut self, cx: &mut Context<Self>) {
        let base = self.base_name(cx);
        fill(&self.fields.pdf_target.clone(), format!("{}.pdf", base.display()), cx);
        fill(&self.fields.copies.clone(), "1", cx);
        let range = self.state().read(cx).print_range.clone();
        fill(&self.fields.print_range.clone(), range, cx);
        self.print_message = None;
        self.busy = false;
        self.queues = None;
        self.chosen = None;
        // The slides drawn small for the preview.
        let pictures: Vec<Option<Arc<RenderImage>>> = {
            let s = self.state().read(cx);
            (0..s.pres.slides.len()).map(|i| crate::pictures::slide(&s.pres, i, 360.0, false).map(|(p, _)| p)).collect()
        };
        self.retired.extend(std::mem::replace(&mut self.print_thumbs, pictures).into_iter().flatten());
        let this = cx.entity().downgrade();
        crate::cloud::off_thread(cx, crate::spooler::printers, move |found, cx| {
            let _ = this.update(cx, |this, cx| {
                this.queues = Some(found.unwrap_or(Err(crate::spooler::NoPrinters::NotRunning)));
                cx.notify();
            });
        });
    }

    fn base_name(&self, cx: &App) -> PathBuf {
        self.state().read(cx).path.as_ref().map(|p| p.with_extension("")).unwrap_or_else(|| documents_dir().join(UNTITLED))
    }

    // ------------------------------------------------------------- Export

    fn export_page(&self, cx: &mut Context<Self>) -> AnyElement {
        let c = *cx.colours();
        let mode = self.export.read(cx).mode();
        let card = |id: &'static str, glyph: &'static str, name: &'static str, blurb: &'static str, kind: Export| {
            let on = mode == Browse::Export(kind);
            let export = self.export.clone();
            div()
                .id(id)
                .w(px(300.0))
                .p(px(14.0))
                .flex()
                .gap(px(12.0))
                .rounded(px(6.0))
                .border_1()
                .border_color(if on { c.accent } else { c.line })
                .bg(if on { c.accent_dim } else { c.surface })
                .hover(move |s| s.border_color(c.accent))
                .on_click(move |_, _, cx| export.update(cx, |b, cx| b.reset(Browse::Export(kind), cx)))
                .child(crate::icons::icon(glyph, 26.0, cx).text_color(c.accent))
                .child(
                    div()
                        .flex_1()
                        .child(div().text_size(px(13.0)).child(name))
                        .child(div().mt(px(3.0)).text_size(px(11.0)).text_color(c.ink_soft).child(blurb)),
                )
        };
        div()
            .child(
                div()
                    .mb(px(18.0))
                    .flex()
                    .flex_wrap()
                    .gap(px(14.0))
                    .child(card("export-pdf", "file-pdf", "PDF", "A document that looks the same everywhere, one slide to a page", Export::Pdf))
                    .child(card("export-png", "image", "PNG pictures", "Each slide as a picture, for documents and web pages", Export::Png))
                    .child(card("export-jpeg", "image", "JPEG pictures", "Each slide as a smaller picture, for email and the web", Export::Jpeg))
                    .child(card("export-svg", "file-output", "SVG pictures", "Each slide as a picture that scales without blur", Export::Svg))
                    .child(card("export-handouts", "printer", "Handouts", "Three slides to a page with lines for notes", Export::Handouts)),
            )
            .child(self.export.clone())
            .into_any_element()
    }
}

impl Backstage {
    // ------------------------------------------------------------- Account

    fn account_page(&self, cx: &mut Context<Self>) -> AnyElement {
        let (sign_in, name, company, working, message) = {
            let s = self.state().read(cx);
            (s.sign_in, s.display_name(), s.company.clone(), s.working, s.cloud_message.clone())
        };
        let to_options = self.state().clone();
        let user = vec![
            ("Name".to_string(), if name.trim().is_empty() { "Not set".to_string() } else { name }),
            ("Company".to_string(), if company.trim().is_empty() { "Not set".to_string() } else { company }),
        ];

        let page = div()
            .child(title("Account", cx))
            .child(div().max_w(px(560.0)).mb(px(20.0)).child(info_card("This copy", user, cx)))
            .child(opt_head("Alterion account", true, cx));
        let page = if sign_in {
            page.child(div().max_w(px(740.0)).child(self.account_card(cx))).children(match (working, message) {
                (Some(working), _) => Some(opt_note(working.waiting(), cx)),
                (None, Some(message)) => Some(opt_note(message, cx)),
                _ => None,
            })
        } else {
            page.child(opt_note(
                "Signing in is off, so nothing about this copy leaves the machine. It can be turned on in Options.",
                cx,
            ))
        };
        page.child(link_button("account-options", "Account options", cx, move |_, cx| {
            to_options.edit(cx, |s| {
                s.options_page = OptionsPage::Account;
                s.backstage = Some(BackstagePage::Options);
            })
        }))
        .into_any_element()
    }
}

// ------------------------------------------------------------------ About

/// What this application actually uses, grouped by what each thing does
/// here. An attributions page that names the wrong libraries is worse than
/// none: it is a licence claim that is not true.
const ATTRIBUTIONS: [AttributionGroup; 4] = [
    (
        "Application",
        &[
            ("gpui", "Apache-2.0", "https://github.com/zed-industries/zed"),
            ("ureq", "MIT / Apache-2.0", "https://github.com/algesten/ureq"),
            ("sha2", "MIT / Apache-2.0", "https://github.com/RustCrypto/hashes"),
            ("chrono", "MIT / Apache-2.0", "https://github.com/chronotope/chrono"),
            ("serde", "MIT / Apache-2.0", "https://github.com/serde-rs/serde"),
            ("serde_json", "MIT / Apache-2.0", "https://github.com/serde-rs/json"),
        ],
    ),
    (
        "Reading, drawing and writing presentations",
        &[
            ("zip", "MIT", "https://github.com/zip-rs/zip2"),
            ("resvg", "Apache-2.0 / MIT", "https://github.com/linebender/resvg"),
            ("usvg", "Apache-2.0 / MIT", "https://github.com/linebender/resvg"),
            ("ttf-parser", "MIT / Apache-2.0", "https://github.com/harfbuzz/ttf-parser"),
            ("image", "MIT / Apache-2.0", "https://github.com/image-rs/image"),
            ("flate2", "MIT / Apache-2.0", "https://github.com/rust-lang/flate2-rs"),
            ("pdf-writer", "MIT / Apache-2.0", "https://github.com/typst/pdf-writer"),
        ],
    ),
    ("Fonts", &[("Inter", "OFL-1.1", "https://github.com/rsms/inter")]),
    ("Artwork", &[("Lucide", "ISC", "https://github.com/lucide-icons/lucide")]),
];

impl Backstage {
    fn about_page(&self, cx: &mut Context<Self>) -> AnyElement {
        let this = cx.entity().downgrade();
        let support = self.state().clone();
        let updates = self.state().clone();
        alterion_shell::backstage::about_page(
            About {
                kind: "PowerPoint presentations",
                formats: vec![
                    ("File format".into(), "PowerPoint Presentation (.pptx)".into()),
                    ("Also opens".into(), "PowerPoint templates (.potx) and shows (.ppsx)".into()),
                ],
                skipped: self.state().read(cx).skip_version.clone(),
                attributions: &ATTRIBUTIONS,
                show_attributions: self.show_attributions,
                on_attributions: Rc::new(move |show, cx| {
                    let _ = this.update(cx, |this, cx| {
                        this.show_attributions = show;
                        cx.notify();
                    });
                }),
                on_support: Box::new(move |cx| support.edit(cx, |s| s.show_support())),
                on_updates: Box::new(move |cx| {
                    crate::updates::ask_in_background(&updates, cx);
                    updates.edit(cx, |s| s.dialog = Some(Dialog::UpdateAvailable));
                }),
            },
            cx,
        )
    }
}

// ---------------------------------------------------------------- Options

/// A tick box on an Options page that flips one field of the state.
fn state_check(
    state: &Entity<AppState>,
    id: &'static str,
    label: &'static str,
    on: bool,
    flip: fn(&mut AppState),
    cx: &App,
) -> Stateful<Div> {
    let state = state.clone();
    opt_check(id, label, on, move |_, cx| state.edit(cx, flip), cx)
}

impl Backstage {
    fn options_view(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let c = *cx.colours();
        let page = self.state().read(cx).options_page;
        let nav = div()
            .w(px(200.0))
            .flex_none()
            .flex()
            .flex_col()
            .border_1()
            .border_color(c.line)
            .rounded(px(6.0))
            .overflow_hidden()
            .children(OptionsPage::ORDER.into_iter().map(|entry| {
                let active = entry == page;
                let state = self.state().clone();
                div()
                    .id(SharedString::from(format!("opt-{entry:?}")))
                    .px(px(14.0))
                    .py(px(9.0))
                    .border_l_2()
                    .border_color(if active { c.accent } else { gpui::transparent_black() })
                    .bg(if active { c.accent_dim } else { gpui::transparent_black() })
                    .text_size(px(12.5))
                    .text_color(if active { c.accent_bright } else { c.ink_soft })
                    .when(!active, |d| d.hover(move |s| s.bg(c.hover).text_color(c.ink)))
                    .on_click(move |_, _, cx| state.edit(cx, |s| s.options_page = entry))
                    .child(entry.label())
            }));

        let body = match page {
            OptionsPage::General => self.opt_general(cx),
            OptionsPage::Display => self.opt_display(cx),
            OptionsPage::Proofing => self.opt_proofing(cx),
            OptionsPage::Save => self.opt_save(cx),
            OptionsPage::Advanced => self.opt_advanced(cx),
            OptionsPage::Account => self.opt_account(cx),
            OptionsPage::Keyboard => self.opt_keyboard(cx),
        };

        div()
            .child(title("Options", cx))
            .child(
                div()
                    .flex()
                    .items_start()
                    .gap(px(26.0))
                    .max_w(px(940.0))
                    .child(nav)
                    .child(div().flex_1().min_w_0().child(body)),
            )
            .into_any_element()
    }

    fn opt_general(&self, cx: &mut Context<Self>) -> AnyElement {
        let state = self.state().clone();
        let (name, update_check, patch_notes, support_page, skipped, sign_in) = {
            let s = state.read(cx);
            (
                s.user_name.clone(),
                s.update_check,
                s.patch_notes,
                s.support_page,
                s.skip_version.clone(),
                s.sign_in,
            )
        };
        // The name on the account, while there is one, filtered the way
        // `display_name` filters it, so what is shown here is exactly what
        // the application calls this person.
        let from_server = state
            .read(cx)
            .account
            .as_ref()
            .map(|account| account.name.trim().to_string())
            .filter(|name| !name.is_empty());

        let mut page = div().child(opt_head("Personalize your copy of Alterion Open Deck", true, cx));
        page = match &from_server {
            Some(server_name) => page
                .child(setting(
                    "User name",
                    "From your Alterion account. Changed on your account page.",
                    read_only(server_name.clone(), cx),
                    cx,
                ))
                // Not thrown away, and said so. Somebody who typed a name here
                // before signing in should be able to see that it is still
                // there rather than wonder what happened to it.
                .when(!name.trim().is_empty() && name.trim() != server_name, |page| {
                    page.child(opt_aside(
                        format!(
                            "The name you typed here, {name}, is kept on this machine and used again when you sign out."
                        ),
                        cx,
                    ))
                }),
            None => page
                .child(setting("User name", "Written as the author of presentations you save", self.fields.user_name.clone(), cx))
                .when(sign_in, |page| {
                    page.child(opt_aside(
                        "Signing in shows your account name here instead. This one is kept either way.",
                        cx,
                    ))
                }),
        };

        let skip_state = state.clone();

        page.child(setting("Initials", "", div().max_w(px(110.0)).child(self.fields.initials.clone()), cx))
            .child(setting("Company", "", self.fields.company.clone(), cx))
            .child(opt_head("Updates", false, cx))
            .child(opt_note(
                "Nothing is downloaded or installed without being asked for. Turning the check off stops it happening at all, including at start up.",
                cx,
            ))
            .child(state_check(&state, "opt-update-check", "Check for a newer version", update_check, |s| {
                s.update_check = !s.update_check
            }, cx))
            .child(state_check(&state, "opt-patch-notes", "Show what changed after an update", patch_notes, |s| {
                s.patch_notes = !s.patch_notes
            }, cx))
            .child(state_check(
                &state,
                "opt-support-page",
                "Offer the support page after an update",
                support_page,
                |s| s.support_page = !s.support_page,
                cx,
            ))
            // Only while there is one. A skip that cannot be found again is
            // somebody quietly not being offered a fix.
            .when(!skipped.is_empty(), |page| {
                page.child(setting(
                    "Skipped version",
                    "Not offered again. Anything newer still is.",
                    div()
                        .flex()
                        .items_center()
                        .gap(px(10.0))
                        .child(div().text_size(px(10.5)).text_color(cx.colours().ink_faint).child(format!("v{skipped}")))
                        .child(Button::new("opt-unskip", "Offer it again").on_click(move |_, _, cx| {
                            skip_state.edit(cx, |s| s.offer_the_skipped_version_again())
                        })),
                    cx,
                ))
            })
            .into_any_element()
    }

    fn opt_display(&self, cx: &mut Context<Self>) -> AnyElement {
        let state = self.state().clone();
        let (theme, notes) = {
            let s = state.read(cx);
            (s.theme, s.show_notes)
        };
        let theme_state = state.clone();

        div()
            .child(opt_head("Appearance", true, cx))
            .child(setting(
                "Theme",
                "System follows the desktop and changes with it",
                Select::new(
                    "opt-theme",
                    theme.label(),
                    crate::theme::ThemeChoice::ORDER.iter().map(|choice| Choice::plain(choice.label())).collect(),
                )
                .on_change(move |value, _, cx| {
                    theme_state.edit(cx, |s| s.theme = crate::theme::ThemeChoice::from_label(value))
                }),
                cx,
            ))
            .child(opt_head("Show", false, cx))
            .child(state_check(&state, "opt-notes", "Notes pane under the slide", notes, |s| {
                s.show_notes = !s.show_notes
            }, cx))
            .into_any_element()
    }



    // ------------------------------------------------------- Proofing, Save, Advanced

    fn opt_proofing(&self, cx: &mut Context<Self>) -> AnyElement {
        let state = self.state().clone();
        let (check, words) = {
            let s = state.read(cx);
            (s.prefs.check_spelling, s.prefs.dictionary.len())
        };
        let clear = state.clone();
        div()
            .child(opt_head("When correcting spelling", true, cx))
            .child(state_check(&state, "opt-spelling", "Check spelling as you type", check, |s| {
                s.prefs.check_spelling = !s.prefs.check_spelling
            }, cx))
            .child(opt_note("Misspelled words get a red underline. Right-click one for suggestions, or use Review > Spelling to go through the deck.", cx))
            .child(opt_head("Custom dictionary", false, cx))
            .child(opt_note(format!("{words} word{} added to the dictionary.", if words == 1 { "" } else { "s" }), cx))
            .child(link_button("opt-dictionary-clear", "Clear the custom dictionary", cx, move |_, cx| {
                clear.edit(cx, |s| s.prefs.dictionary.clear())
            }))
            .into_any_element()
    }

    fn opt_save(&self, cx: &mut Context<Self>) -> AnyElement {
        let state = self.state().clone();
        let (auto, minutes, format) = {
            let s = state.read(cx);
            (s.prefs.autorecover, s.prefs.autorecover_minutes, s.prefs.save_format.clone())
        };
        let minutes_state = state.clone();
        let format_state = state.clone();
        div()
            .child(opt_head("Save presentations", true, cx))
            .child(setting(
                "Save files in this format",
                "What Save As picks first",
                Select::new(
                    "opt-save-format",
                    if format == "odp" { "OpenDocument Presentation (.odp)" } else { "PowerPoint Presentation (.pptx)" },
                    vec![Choice::plain("PowerPoint Presentation (.pptx)"), Choice::plain("OpenDocument Presentation (.odp)")],
                )
                .on_change(move |value, _, cx| {
                    let odp = value.contains(".odp");
                    format_state.edit(cx, |s| s.prefs.save_format = if odp { "odp".into() } else { "pptx".into() })
                }),
                cx,
            ))
            .child(state_check(&state, "opt-autorecover", "Save AutoRecover information", auto, |s| {
                s.prefs.autorecover = !s.prefs.autorecover
            }, cx))
            .child(setting(
                "Every",
                "Minutes between recovery copies",
                Select::new(
                    "opt-autorecover-minutes",
                    format!("{minutes} minutes"),
                    [1, 2, 5, 10, 15, 30].iter().map(|m| Choice::plain(format!("{m} minutes"))).collect(),
                )
                .on_change(move |value, _, cx| {
                    if let Some(m) = value.split_whitespace().next().and_then(|v| v.parse().ok()) {
                        minutes_state.edit(cx, |s| s.prefs.autorecover_minutes = m)
                    }
                }),
                cx,
            ))
            .into_any_element()
    }

    fn opt_advanced(&self, cx: &mut Context<Self>) -> AnyElement {
        let state = self.state().clone();
        let (undo, black, width) = {
            let s = state.read(cx);
            (s.prefs.undo_levels, s.prefs.end_with_black, s.prefs.export_width)
        };
        let undo_state = state.clone();
        let width_state = state.clone();
        div()
            .child(opt_head("Editing options", true, cx))
            .child(setting(
                "Maximum number of undos",
                "Takes effect the next time the app starts",
                Select::new(
                    "opt-undo",
                    undo.to_string(),
                    [20, 50, 100, 150, 200, 500].iter().map(|n| Choice::plain(n.to_string())).collect(),
                )
                .on_change(move |value, _, cx| {
                    if let Ok(n) = value.parse() {
                        undo_state.edit(cx, |s| s.prefs.undo_levels = n)
                    }
                }),
                cx,
            ))
            .child(opt_head("Slide Show", false, cx))
            .child(state_check(&state, "opt-black", "End with black slide", black, |s| s.prefs.end_with_black = !s.prefs.end_with_black, cx))
            .child(opt_head("Export", false, cx))
            .child(setting(
                "Picture width",
                "Pixels across for PNG and JPEG export",
                Select::new(
                    "opt-export-width",
                    format!("{width} px"),
                    [1280, 1920, 2560, 3840].iter().map(|w| Choice::plain(format!("{w} px"))).collect(),
                )
                .on_change(move |value, _, cx| {
                    if let Some(w) = value.split_whitespace().next().and_then(|v| v.parse().ok()) {
                        width_state.edit(cx, |s| s.prefs.export_width = w)
                    }
                }),
                cx,
            ))
            .into_any_element()
    }

    // ------------------------------------------------------- Account

    /// The Alterion account: which identity provider, and who this copy is
    /// signed in as.
    ///
    /// Two addresses and no secret. Everything else about a provider comes
    /// from its own discovery document, so somebody running their own changes
    /// the address and nothing else follows. There are no defaults either:
    /// the identity provider is self hosted, and shipping one address as the
    /// out of the box answer would point every copy that never changed it at
    /// somebody else's server.
    fn opt_account(&self, cx: &mut Context<Self>) -> AnyElement {
        let state = self.state().clone();
        let (on, working, message) = {
            let s = state.read(cx);
            (s.sign_in, s.working, s.cloud_message.clone())
        };
        let toggle = state.clone();
        let page = div()
            .child(opt_head("Alterion account", true, cx))
            .child(opt_note(
                "Signing in is optional. Everything in this application works without it, and nothing leaves this machine until you do.",
                cx,
            ))
            .child(opt_check("opt-sign-in", "Offer signing in", on, move |_, cx| {
                toggle.edit(cx, |s| {
                    s.sign_in = !s.sign_in;
                    // Start up skips the token store when this is off, so
                    // turning it on part way through a session is the other
                    // moment a sign in from last time can be picked up.
                    if s.sign_in && s.account.is_none() {
                        s.restore_session();
                    }
                })
            }, cx));
        if !on {
            return page.into_any_element();
        }

        page.child(sep(cx))
            .child(setting(
                "Identity provider URL",
                "The address you sign in at. Everything else about it, including where the browser goes, is read from its own discovery document.",
                self.fields.issuer.clone(),
                cx,
            ))
            .child(setting(
                "Client ID",
                "How this copy identifies itself to the identity provider. It is not a password, and there is no client secret to fill in: this application signs in with PKCE.",
                self.fields.client_id.clone(),
                cx,
            ))
            .child(sep(cx))
            .child(opt_head("This machine", true, cx))
            .child(self.account_card(cx))
            .children(match (working, message) {
                (Some(working), _) => Some(opt_note(working.waiting(), cx)),
                (None, Some(message)) => Some(opt_note(message, cx)),
                _ => None,
            })
            .into_any_element()
    }

    /// Who this copy is signed in as.
    ///
    /// A card rather than a paragraph, because "who am I signed in as" is a
    /// thing people look at rather than read. Managing the account itself
    /// happens in the browser, at the provider: a desktop application that
    /// collects a password is a place credentials can be taken with nothing
    /// gained, so there is nothing to edit here, on purpose.
    fn account_card(&self, cx: &mut Context<Self>) -> AnyElement {
        let c = *cx.colours();
        let state = self.state().clone();
        let (account, device, working, signed_in_at, manage, cannot_sign_in, issuer) = {
            let s = state.read(cx);
            (
                s.account.clone(),
                s.device.clone(),
                s.working,
                s.session_summary(),
                s.account_page_url(),
                s.sign_in_blocked(),
                s.idp_issuer.clone(),
            )
        };
        let shell = || {
            div()
                .flex()
                .items_center()
                .gap(px(14.0))
                .px(px(16.0))
                .py(px(14.0))
                .mb(px(12.0))
                .bg(c.surface_2)
                .border_1()
                .border_color(c.line)
                .rounded(px(8.0))
        };
        let avatar = |nobody: bool| {
            div()
                .size(px(44.0))
                .flex_none()
                .rounded(px(999.0))
                .flex()
                .items_center()
                .justify_center()
                .overflow_hidden()
                .bg(if nobody { c.surface_3 } else { c.accent_dim })
                .border_1()
                .border_color(if nobody { c.line } else { c.accent_line })
                .text_color(if nobody { c.ink_faint } else { c.accent_bright })
        };
        let who = |name: String, email: Option<String>| {
            div()
                .flex_1()
                .min_w_0()
                .child(
                    div()
                        .text_size(px(13.5))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(c.ink)
                        .whitespace_nowrap()
                        .overflow_hidden()
                        .text_ellipsis()
                        .child(name),
                )
                .children(email.map(|email| {
                    div()
                        .mt(px(2.0))
                        .text_size(px(11.5))
                        .text_color(c.ink_soft)
                        .whitespace_nowrap()
                        .overflow_hidden()
                        .text_ellipsis()
                        .child(email)
                }))
        };

        let Some(account) = account else {
            let sign_in = state.clone();
            let button = match (working, cannot_sign_in) {
                // The wait is the whole reason this state is drawn: a browser
                // opens somewhere else and this window looks asleep. A button
                // that says nothing gets pressed twice, and the second press
                // is a second sign in.
                (Some(Working::SigningIn), _) => {
                    Button::new("sign-in", "Waiting for your browser...").primary().disabled(true)
                }
                (_, Some(_)) => Button::new("sign-in", "Sign in with your browser").primary().disabled(true),
                (_, None) => Button::new("sign-in", "Sign in with your browser")
                    .primary()
                    .on_click(move |_, _, cx| crate::account::sign_in(&sign_in, cx)),
            };
            let aside = match (working, cannot_sign_in) {
                (Some(Working::SigningIn), _) => {
                    "Your browser has opened. Finish signing in there and this window will carry on by itself."
                        .to_string()
                }
                (_, Some(why)) => why.to_string(),
                (_, None) => format!("This opens your browser at {issuer}. Come back here when it says you are done."),
            };
            return div()
                .child(
                    shell()
                        .child(avatar(true).child(crate::icons::icon("account", 22.0, cx).text_color(c.ink_faint)))
                        .child(who(
                            "Not signed in".into(),
                            Some("Nothing leaves this machine until somebody signs in.".into()),
                        ))
                        .child(div().flex_none().flex().items_center().gap(px(8.0)).child(button)),
                )
                .child(opt_aside(aside, cx).ml(px(0.0)).mt(px(0.0)))
                .into_any_element();
        };

        let initials = account.initials();
        let face: AnyElement = match &account.picture {
            // Fetched by the image loader; nothing here waits on it, and the
            // initials stand in when it cannot be had.
            Some(url) => {
                let fallback = initials.clone();
                img(url.clone())
                    .size_full()
                    .with_fallback(move || {
                        div().text_size(px(15.0)).font_weight(FontWeight::SEMIBOLD).child(fallback.clone()).into_any_element()
                    })
                    .into_any_element()
            }
            None => div()
                .text_size(px(15.0))
                .font_weight(FontWeight::SEMIBOLD)
                .child(initials)
                .into_any_element(),
        };

        let busy = working.is_some();
        let manage_offered = manage.is_some();
        let open = state.clone();
        let refresh = state.clone();
        let sign_out = state.clone();
        let this = cx.entity().downgrade();
        let expanded = self.details_open;

        div()
            .child(
                shell()
                    .child(avatar(false).child(face))
                    .child(who(account.name.clone(), (!account.email.is_empty()).then(|| account.email.clone())))
                    .child(
                        div()
                            .flex_none()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .children(manage.map(|url| {
                                Button::new("manage-account", "Manage account").primary().disabled(busy).on_click(
                                    move |_, _, cx| {
                                        // Remembered, so that coming back to
                                        // this window is taken as "they may
                                        // have changed something" and the
                                        // details are read again.
                                        match crate::cloud::oauth::open_in_browser(&url) {
                                            Ok(()) => open.edit(cx, |s| s.account_page_opened = true),
                                            Err(why) => open.edit(cx, |s| s.cloud_message = Some(why.to_string())),
                                        }
                                    },
                                )
                            }))
                            // A way to ask, rather than wait to be told.
                            .child(Button::new("account-refresh", "Refresh").disabled(busy).on_click(move |_, _, cx| {
                                // Stamped here so the automatic triggers do
                                // not immediately ask again on top of this.
                                refresh.edit(cx, |s| s.account_checked_at = Some(web_time::Instant::now()));
                                crate::account::refresh_account(&refresh, cx);
                            }))
                            .child(
                                Button::new("sign-out", "Sign out")
                                    .disabled(busy)
                                    .on_click(move |_, _, cx| crate::account::sign_out(&sign_out, cx)),
                            ),
                    ),
            )
            .when(manage_offered, |d| {
                d.child(
                    opt_aside(
                        "Your name, address and picture are changed on your account page, in your browser. This application never asks for your password.",
                        cx,
                    )
                    .ml(px(0.0))
                    .mt(px(0.0)),
                )
            })
            // Collapsed, because these are answers to questions nobody asks
            // twice.
            .child(
                div()
                    .mb(px(14.0))
                    .child(
                        div()
                            .id("acct-details")
                            .py(px(3.0))
                            .text_size(px(11.5))
                            .text_color(c.ink_soft)
                            .hover(move |s| s.text_color(c.ink))
                            .on_click(move |_, _, cx| {
                                let _ = this.update(cx, |this, cx| {
                                    this.details_open = !this.details_open;
                                    cx.notify();
                                });
                            })
                            .flex()
                            .items_center()
                            .gap(px(4.0))
                            .child(crate::icons::icon(if expanded { "caret-down" } else { "caret-right" }, 11.0, cx))
                            .child("Details"),
                    )
                    .when(expanded, |d| {
                        let line = |text: String| {
                            div()
                                .mt(px(6.0))
                                .ml(px(14.0))
                                .max_w(px(560.0))
                                .text_size(px(11.0))
                                .line_height(px(17.0))
                                .text_color(c.ink_faint)
                                .child(text)
                        };
                        d.children(signed_in_at.map(|(at, until)| {
                            line(format!(
                                "Signed in at {at}. This pass lasts until {until}, and is renewed by itself before then."
                            ))
                        }))
                        .children(device.map(|device| {
                            line(format!(
                                "Tied to this machine ({device}), so the stored sign in is no use on another one. Replace the hardware and you simply sign in again."
                            ))
                        }))
                        .child(line(format!("Where the sign in is kept: {}", crate::cloud::tokens::store().describe())))
                    }),
            )
            .into_any_element()
    }

    // ---------------------------------------------------------- Keyboard

    /// Every command the keyboard can reach, bound or not.
    ///
    /// Listing the unbound ones is the point: a list of only what is already
    /// bound tells you what the keyboard does, not what it could do. The list
    /// is generated from the action table, so a command added later turns up
    /// here without anyone remembering to add it.
    fn opt_keyboard(&self, cx: &mut Context<Self>) -> AnyElement {
        let c = *cx.colours();
        let keys = self.state().read(cx).keys.clone();
        let mono = cx.theme().mono.clone();
        let this = cx.entity().downgrade();
        let reset_all = self.state().clone();
        let reset_this = this.clone();

        let mut group_names: Vec<&'static str> = Vec::new();
        for action in Action::ALL.into_iter().filter(|a| a.available()) {
            if !group_names.contains(&action.group()) {
                group_names.push(action.group());
            }
        }
        let groups = group_names.into_iter().enumerate().map(|(position, group)| {
            let actions: Vec<Action> = Action::ALL.iter().copied().filter(|a| a.available() && a.group() == group).collect();
            let count = actions.len();
            div()
                .when(position > 0, |d| d.mt(px(26.0)))
                .child(opt_head(group, true, cx).mb(px(9.0)))
                .child(
                    div()
                        .border_1()
                        .border_color(c.line)
                        .rounded(px(6.0))
                        .overflow_hidden()
                        .children(actions.into_iter().enumerate().map(|(index, action)| {
                            let binding = keys.binding(action);
                            let listening = self.recording == Some(action);
                            let record = this.clone();
                            let clear = this.clone();
                            let reset = this.clone();
                            div()
                                .id(SharedString::from(format!("key-{action:?}")))
                                .flex()
                                .items_center()
                                .gap(px(10.0))
                                .px(px(12.0))
                                .py(px(7.0))
                                .when(index + 1 < count, |r| r.border_b_1().border_color(c.line_soft))
                                .bg(if listening { c.accent_dim } else { gpui::transparent_black() })
                                .when(!listening, |r| r.hover(move |s| s.bg(c.hover)))
                                .child(div().flex_1().min_w_0().text_size(px(12.0)).text_color(c.ink).child(action.label()))
                                .when(keys.is_customised(action), |r| {
                                    r.child(
                                        div()
                                            .id(SharedString::from(format!("key-changed-{action:?}")))
                                            .flex_none()
                                            .px(px(7.0))
                                            .py(px(1.0))
                                            .border_1()
                                            .border_color(c.accent_line)
                                            .rounded(px(999.0))
                                            .text_size(px(9.5))
                                            .text_color(c.accent)
                                            .tooltip(crate::controls::Tooltip::text("Changed from the default"))
                                            .child("CHANGED"),
                                    )
                                })
                                .child(
                                    div()
                                        .id(SharedString::from(format!("key-bind-{action:?}")))
                                        .min_w(px(190.0))
                                        .px(px(9.0))
                                        .py(px(4.0))
                                        .border_1()
                                        .border_color(if listening { c.accent } else { c.line })
                                        .rounded(px(5.0))
                                        .bg(c.surface_3)
                                        .text_size(px(11.5))
                                        .hover(move |s| s.border_color(c.accent_line))
                                        .on_click(move |_, _, cx| {
                                            let _ = record.update(cx, |this, cx| this.start_recording(action, cx));
                                        })
                                        .child(if listening {
                                            div().text_color(c.accent_bright).child("Press keys, Escape to cancel")
                                        } else if let Some(binding) = binding {
                                            div().font_family(mono.clone()).text_size(px(11.0)).text_color(c.ink).child(binding)
                                        } else {
                                            div().italic().text_color(c.ink_faint).child("Not assigned")
                                        }),
                                )
                                .child(
                                    Button::icon_only(SharedString::from(format!("key-clear-{action:?}")), "x")
                                        .icon_size(13.0)
                                        .tooltip("Remove this shortcut")
                                        .on_click(move |_, _, cx| {
                                            let _ = clear.update(cx, |this, cx| {
                                                this.stop_recording();
                                                this.shared.state.edit(cx, |s| s.keys.clear(action));
                                            });
                                        }),
                                )
                                .child(
                                    Button::icon_only(SharedString::from(format!("key-reset-{action:?}")), "undo")
                                        .icon_size(13.0)
                                        .tooltip("Put the default back")
                                        .on_click(move |_, _, cx| {
                                            let _ = reset.update(cx, |this, cx| {
                                                this.stop_recording();
                                                this.shared.state.edit(cx, |s| s.keys.reset(action));
                                            });
                                        }),
                                )
                        })),
                )
        });

        div()
            .child(
                div()
                    .flex()
                    .items_baseline()
                    .justify_between()
                    .gap(px(16.0))
                    .child(opt_head("Keyboard shortcuts", true, cx).mb(px(0.0)).flex_1())
                    .child(Button::new("keys-reset-all", "Reset all").on_click(move |_, _, cx| {
                        reset_all.edit(cx, |s| s.keys.reset_all());
                        let _ = reset_this.update(cx, |this, cx| {
                            this.stop_recording();
                            this.displaced = None;
                            cx.notify();
                        });
                    })),
            )
            .child(
                hint(
                    "Click a shortcut and press the keys you want. A key press already in use is taken from whatever had it.",
                    cx,
                )
                .mt(px(6.0))
                .mb(px(16.0)),
            )
            .children(self.displaced.map(|(taken, from)| {
                opt_note(format!("{} took that key press from {}, which now has none.", taken.label(), from.label()), cx)
            }))
            .children(groups)
            .into_any_element()
    }

    /// Wait for the next key press and bind it to `action`.
    ///
    /// The press is taken before the keymap sees it, which is exactly what
    /// lets a key that is already in use be captured instead of running.
    fn start_recording(&mut self, action: Action, cx: &mut Context<Self>) {
        self.displaced = None;
        self.recording = Some(action);
        if self.interceptor.is_none() {
            let this = cx.entity().downgrade();
            self.interceptor = Some(cx.intercept_keystrokes(move |event, _window, cx| {
                let Some(view) = this.upgrade() else { return };
                let Some(action) = view.read(cx).recording else { return };
                let keystroke = &event.keystroke;
                if keystroke.key == "escape" {
                    view.update(cx, |this, cx| {
                        this.recording = None;
                        cx.notify();
                    });
                    cx.stop_propagation();
                    return;
                }
                // A modifier on its own is not a shortcut, and is left to
                // pass so the next key can arrive with it held.
                let Some(pressed) = alterion_shell::keymap::shortcut_for(keystroke) else { return };
                let state = view.read(cx).shared.state.clone();
                let taken = state.edit(cx, |s| s.keys.bind(action, &pressed));
                view.update(cx, |this, cx| {
                    this.displaced = taken.map(|from| (action, from));
                    this.recording = None;
                    cx.notify();
                });
                cx.stop_propagation();
            }));
        }
        cx.notify();
    }

    /// Stop listening for a shortcut. The interceptor stays registered and
    /// does nothing while nothing is recording; it is dropped when the page is
    /// left, never from inside its own callback.
    fn stop_recording(&mut self) {
        self.recording = None;
    }
}

// --------------------------------------------------------------- rendering

impl Render for Backstage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        for image in self.retired.drain(..) {
            let _ = window.drop_image(image);
        }
        let (page, options_page) = {
            let s = self.state().read(cx);
            (s.backstage.unwrap_or(BackstagePage::Home), s.options_page)
        };
        if self.page != Some(page) {
            self.page = Some(page);
            self.options_page = None;
            if page != BackstagePage::Options || self.recording.is_none() {
                self.interceptor = None;
            }
            self.enter(page, cx);
        }
        if page == BackstagePage::Options && self.options_page != Some(options_page) {
            self.options_page = Some(options_page);
            self.interceptor = None;
            self.enter_options(options_page, cx);
        }

        let c = *cx.colours();
        let nav = self.nav(page, cx);
        let body = match page {
            BackstagePage::Home => self.home(cx),
            BackstagePage::Info => self.info(cx),
            BackstagePage::New => self.new_page(cx),
            BackstagePage::Open | BackstagePage::Save | BackstagePage::SaveAs => {
                self.browser.clone().into_any_element()
            }
            BackstagePage::Print => self.print_page(cx),
            BackstagePage::Export => self.export_page(cx),
            BackstagePage::Account => self.account_page(cx),
            BackstagePage::About => self.about_page(cx),
            BackstagePage::Options => self.options_view(cx),
        };

        // The print page fills the window and scrolls its own columns, so the
        // preview can be as tall as there is room for; every other page is a
        // column that scrolls as a whole.
        let content = if page == BackstagePage::Print {
            div().size_full().pt(px(26.0)).px(px(40.0)).pb(px(40.0)).child(body).into_any_element()
        } else {
            div()
                .size_full()
                .relative()
                .child(
                    div()
                        .id("bs-body")
                        .size_full()
                        .overflow_y_scroll()
                        .track_scroll(&self.scroll)
                        .pt(px(26.0))
                        .px(px(40.0))
                        .pb(px(40.0))
                        .child(body),
                )
                .child(
                    div()
                        .absolute()
                        .top_0()
                        .right_0()
                        .h_full()
                        .child(Scrollbar::vertical("bs-scrollbar", self.scroll.clone())),
                )
                .into_any_element()
        };

        // The File menu covers the whole window, title bar included, so its
        // navigation runs from the top edge to the bottom. The strip above
        // the page keeps what the title bar did: drag to move, double click
        // to maximise, and the window buttons.
        let strip = div()
            .h(px(metrics::TITLE_BAR_H))
            .flex_none()
            .flex()
            .items_center()
            .child(crate::chrome::drag_region(div()))
            .when(!crate::chrome::platform_draws_buttons(), |strip| {
                strip.child(crate::chrome::window_buttons(crate::workspace::ask_to_quit(self.state()), window, cx))
            });
        let nav = div()
            .h_full()
            .flex_none()
            // Room for the traffic lights, which macOS draws over this corner.
            .when(crate::chrome::platform_draws_buttons(), |nav| nav.pt(px(metrics::TITLE_BAR_H)))
            .child(nav);
        let content = div()
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .flex_col()
            .child(strip)
            .child(div().flex_1().min_h_0().child(content));

        div()
            .id("backstage")
            .absolute()
            .top_0()
            .left_0()
            .right_0()
            .bottom_0()
            .flex()
            .bg(c.bg)
            .text_color(c.ink)
            .occlude()
            // Nothing behind the File menu answers a right click.
            .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
            .child(nav)
            .child(content)
    }
}
