//! Application state and every command the ribbon can fire.
//!
//! One `Entity<AppState>` is created at the root and handed to every view.
//! Changes to the presentation go through methods here rather than being
//! written inline in the views, so the undo history and the unsaved changes
//! mark cannot be forgotten. The deck itself is `adk_core::Presentation`;
//! what lives here is everything around it: which slide is up, what is
//! selected, the text being typed, which page of the File menu is open.

use std::path::{Path, PathBuf};

use adk_core::edit::{self, BulletChoice, Order};
use adk_core::history::History;
use adk_core::shape::{Fill, Geometry, Line, Shape, Xfrm, new_preset, new_text_box};
use adk_core::text::{Align, RunProps, TextBody};
use adk_core::theme::{BUILT_IN, Colour};
use adk_core::transition::Transition;
use adk_core::units::{Emu, Hpt};
use adk_core::{DeckKind, Presentation, typing};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RibbonTab {
    Home,
    Insert,
    Design,
    Transitions,
    SlideShow,
    View,
    Help,
    Animations,
    Review,
    /// The contextual tab, offered while shapes are selected.
    ShapeFormat,
}

impl RibbonTab {
    /// The tabs the strip always shows, in PowerPoint's order.
    pub const ORDER: [RibbonTab; 9] = [
        RibbonTab::Home,
        RibbonTab::Insert,
        RibbonTab::Design,
        RibbonTab::Transitions,
        RibbonTab::Animations,
        RibbonTab::SlideShow,
        RibbonTab::Review,
        RibbonTab::View,
        RibbonTab::Help,
    ];

    pub fn label(self) -> &'static str {
        match self {
            RibbonTab::Home => "Home",
            RibbonTab::Insert => "Insert",
            RibbonTab::Design => "Design",
            RibbonTab::Transitions => "Transitions",
            RibbonTab::Animations => "Animations",
            RibbonTab::Review => "Review",
            RibbonTab::SlideShow => "Slide Show",
            RibbonTab::View => "View",
            RibbonTab::Help => "Help",
            RibbonTab::ShapeFormat => "Shape Format",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BackstagePage {
    Home,
    Info,
    New,
    Open,
    Save,
    SaveAs,
    Print,
    Export,
    Account,
    About,
    Options,
}

impl BackstagePage {
    pub fn label(self) -> &'static str {
        match self {
            BackstagePage::Home => "Home",
            BackstagePage::Info => "Info",
            BackstagePage::New => "New",
            BackstagePage::Open => "Open",
            BackstagePage::Save => "Save",
            BackstagePage::SaveAs => "Save As",
            BackstagePage::Print => "Print",
            BackstagePage::Export => "Export",
            BackstagePage::Account => "Account",
            BackstagePage::About => "About",
            BackstagePage::Options => "Options",
        }
    }

    pub fn glyph(self) -> &'static str {
        match self {
            BackstagePage::Home => "home",
            BackstagePage::Info => "info-circle",
            BackstagePage::New => "file-new",
            BackstagePage::Open => "folder-open",
            BackstagePage::Save => "save-mono",
            BackstagePage::SaveAs => "save-as",
            BackstagePage::Print => "printer",
            BackstagePage::Export => "file-output",
            BackstagePage::Account => "account",
            BackstagePage::About => "badge-info",
            BackstagePage::Options => "settings",
        }
    }
}

/// Categories down the left of the Options page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OptionsPage {
    General,
    Display,
    Proofing,
    Save,
    Advanced,
    Account,
    Keyboard,
}

impl OptionsPage {
    pub const ORDER: [OptionsPage; 7] = [
        OptionsPage::General,
        OptionsPage::Display,
        OptionsPage::Proofing,
        OptionsPage::Save,
        OptionsPage::Advanced,
        OptionsPage::Account,
        OptionsPage::Keyboard,
    ];

    pub fn label(self) -> &'static str {
        match self {
            OptionsPage::General => "General",
            OptionsPage::Display => "Display",
            OptionsPage::Proofing => "Proofing",
            OptionsPage::Save => "Save",
            OptionsPage::Advanced => "Advanced",
            OptionsPage::Account => "Alterion Account",
            OptionsPage::Keyboard => "Keyboard",
        }
    }
}

/// Writing the state from outside a view of it: `update` then `notify`, so
/// a change is never left undrawn.
pub trait Edit {
    fn edit<R>(&self, cx: &mut gpui::App, f: impl FnOnce(&mut AppState) -> R) -> R;
}

impl Edit for gpui::Entity<AppState> {
    fn edit<R>(&self, cx: &mut gpui::App, f: impl FnOnce(&mut AppState) -> R) -> R {
        self.update(cx, |state, cx| {
            let out = f(state);
            cx.notify();
            out
        })
    }
}

/// How the window shows the deck.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum View {
    /// Thumbnails, the slide and its notes.
    Normal,
    /// Every slide as a tile, to reorder and pick from.
    Sorter,
    /// Every slide's title and body text, to write and reorder words in.
    Outline,
    /// The slide over its notes, as the notes page prints.
    NotesPage,
}

/// An open right-click menu and the window position it was opened at.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ContextMenu {
    /// On the slide: on a shape when one is selected, on the slide otherwise.
    Canvas { x: f64, y: f64 },
    /// On a slide's thumbnail.
    Thumb { x: f64, y: f64, slide: usize },
}

impl ContextMenu {
    pub fn position(&self) -> (f64, f64) {
        match *self {
            ContextMenu::Canvas { x, y } | ContextMenu::Thumb { x, y, .. } => (x, y),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Dialog {
    UnsavedChanges(PendingAction),
    Recover(crate::recovery::Recovered),
    UpdateAvailable,
    ConfirmOverwrite { path: PathBuf, beside: PathBuf },
    Find { replace: bool },
    InsertTable,
    InsertPicture,
    InsertLink,
    HeaderFooter,
    SlideSize,
    AltText,
    ShapeSize,
    RenameSection(usize),
    /// Rename the Slide Master view's current layout.
    RenameLayout,
    /// Chart Data for chart `id` on the current slide.
    ChartData(u32),
    /// Insert > Equation > New Equation: the equation typed.
    Equation,
    /// Design > Colors > Customize Colors, and Fonts > Customize Fonts.
    CustomColours,
    CustomFonts,
    /// A new comment, or the text of comment `n` on the slide.
    Comment(Option<usize>),
    Message { title: String, body: String },
}

/// What the user was doing when unsaved work got in the way.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PendingAction {
    Quit,
    Close,
    /// Start a new presentation in one of the built-in themes, by index.
    New(usize),
    Open(PathBuf),
}

impl PendingAction {
    pub fn describe(&self) -> &'static str {
        match self {
            PendingAction::Quit => "closing",
            PendingAction::Close => "closing this presentation",
            PendingAction::New(_) => "starting a new presentation",
            PendingAction::Open(_) => "opening another presentation",
        }
    }
}

/// The zoom steps the status bar and the View tab move between, in percent.
pub const ZOOM_STEPS: [u16; 11] = [25, 33, 50, 66, 75, 100, 125, 150, 200, 300, 400];

/// The network work that can be under way.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Working {
    SigningIn,
    SigningOut,
    ReadingAccount,
}

impl Working {
    pub fn waiting(self) -> &'static str {
        match self {
            Working::SigningIn => "Your browser has opened. This window is waiting for you to finish signing in there.",
            Working::SigningOut => "Signing out...",
            Working::ReadingAccount => "Reading your account details again...",
        }
    }
}

fn describe_device() -> Option<String> {
    let components = alterion_shell::cloud::device::components().ok()?;
    let fingerprint = components.fingerprint_hex();
    let short: String = fingerprint.chars().take(8).collect();
    Some(format!("{} ({short})", components.platform))
}

pub const ACCOUNT_RECHECK: std::time::Duration = std::time::Duration::from_secs(20);

#[derive(Debug, Clone, PartialEq)]
pub struct RecentEntry {
    pub name: String,
    pub path: PathBuf,
}

/// Text being typed into: which shape, the caret and the other end of the
/// selection, as positions in the body's plain text (see `typing`).
#[derive(Debug, Clone, PartialEq)]
pub struct TextEdit {
    pub shape: u32,
    pub caret: usize,
    pub anchor: usize,
    /// A look picked with nothing selected, for the next thing typed.
    pub look: Option<RunProps>,
    /// Where the caret wants to be across lines, for Up and Down.
    pub goal_x: Option<f64>,
}

impl TextEdit {
    pub fn range(&self) -> (usize, usize) {
        (self.caret.min(self.anchor), self.caret.max(self.anchor))
    }

    pub fn has_selection(&self) -> bool {
        self.caret != self.anchor
    }
}

/// What Copy or Cut last took: shapes, with the picture parts they point at
/// so a paste on another slide can point at them too.
#[derive(Debug, Clone)]
pub struct Clip {
    pub shapes: Vec<Shape>,
    /// Relationship id on the slide copied from, and the part it named.
    pub pictures: Vec<(String, String)>,
    /// The text put on the system clipboard with it, so a paste can tell
    /// whether the clipboard still holds this copy.
    pub text: String,
}

/// A running slide show.
#[derive(Debug, Clone, PartialEq)]
pub struct Show {
    pub slide: usize,
    /// B or full stop: a black screen.
    pub black: bool,
    /// Past the last slide: the black end screen, when Options say so.
    pub ended: bool,
    /// When the slide came up, for its transition and its timing.
    pub since: web_time::Instant,
    /// The slide before, for the transition to come from.
    pub from: Option<usize>,
    /// The slide the show was started from, to go back to after.
    pub editing_slide: usize,
    /// Full screen, Reading View in the window, or Presenter View.
    pub mode: ShowMode,
    /// When the show began, for the presenter's timer.
    pub started: web_time::Instant,
    /// Clicks played on this slide's animations, and when the last landed.
    pub click: usize,
    pub click_since: web_time::Instant,
    /// Rehearse Timings: how long each slide was shown, by index.
    pub rehearsed: Option<Vec<(usize, u32)>>,
    /// Pen and highlighter strokes drawn on the slide.
    pub ink: Vec<Stroke>,
    /// Trigger shapes clicked on this slide, and when.
    pub fired: Vec<(u32, web_time::Instant)>,
    /// What the pointer does: arrow, pen, highlighter, laser or eraser.
    pub pointer: Pointer,
    /// W or comma: a white screen.
    pub white: bool,
    /// See All Slides: every slide as a tile, to pick one.
    pub see_all: bool,
    /// Zoomed into the slide, about this point in shares of it.
    pub zoom: Option<(f32, f32)>,
    /// The zoom tool is armed: the next click on the slide zooms there.
    pub zoom_pick: bool,
    /// Ctrl+M: the ink is kept but not drawn.
    pub ink_hidden: bool,
    /// The presenter's timer is paused, since then; automatic timings wait.
    pub paused_at: Option<web_time::Instant>,
    /// Time spent paused before the current pause.
    pub paused_for: std::time::Duration,
    /// Presenter View and the slide show have swapped windows.
    pub swapped: bool,
    /// The audience's slide has its own window.
    pub audience_window: bool,
    /// The slide shown before this one, for Last Viewed.
    pub last_viewed: Option<usize>,
    /// The laser pointer, in shares of the slide, so every window draws it.
    pub laser: Option<(f32, f32)>,
}

/// One pen or highlighter stroke, in shares of the slide's width and height.
#[derive(Debug, Clone, PartialEq)]
pub struct Stroke {
    pub points: Vec<(f32, f32)>,
    pub highlighter: bool,
}

impl Show {
    /// How long the show has run, leaving out its pauses.
    pub fn elapsed(&self) -> std::time::Duration {
        let end = self.paused_at.unwrap_or_else(web_time::Instant::now);
        end.saturating_duration_since(self.started).saturating_sub(self.paused_for)
    }

    /// The presenter's Pause and Resume.
    pub fn toggle_pause(&mut self) {
        match self.paused_at.take() {
            Some(at) => {
                let paused = at.elapsed();
                self.paused_for += paused;
                // The slide's own clock waits too, so a timing does not fire
                // the moment the show resumes.
                self.since += paused;
            }
            None => self.paused_at = Some(web_time::Instant::now()),
        }
    }

    /// The presenter's Reset: the timer starts again from nothing.
    pub fn reset_timer(&mut self) {
        let now = web_time::Instant::now();
        self.started = now;
        self.paused_for = std::time::Duration::ZERO;
        if self.paused_at.is_some() {
            self.paused_at = Some(now);
        }
    }

    /// Pick a tool; picking the one already in use goes back to the arrow.
    pub fn set_pointer(&mut self, pointer: Pointer) {
        self.pointer = if self.pointer == pointer { Pointer::Arrow } else { pointer };
        self.zoom_pick = false;
    }

    pub fn toggle_black(&mut self) {
        self.black = !self.black;
        self.white = false;
    }

    pub fn toggle_white(&mut self) {
        self.white = !self.white;
        self.black = false;
    }

    /// The eraser: strokes passing within `reach` (a share of the slide)
    /// of a point go.
    pub fn erase_at(&mut self, at: (f32, f32), reach: f32) {
        self.ink.retain(|stroke| !stroke.points.iter().any(|p| (p.0 - at.0).hypot(p.1 - at.1) <= reach));
    }

    /// Leave whatever the slide was showing over it: zoom, the grid, a
    /// black or white screen.
    fn clear_views(&mut self) {
        self.zoom = None;
        self.zoom_pick = false;
        self.see_all = false;
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Pointer {
    #[default]
    Arrow,
    Pen,
    Highlighter,
    Laser,
    Eraser,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ShowMode {
    #[default]
    Full,
    Reading,
    Presenter,
}

/// The find bar's state, kept between searches.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct FindState {
    pub needle: String,
    pub replacement: String,
    pub match_case: bool,
    pub whole_words: bool,
    pub last: Option<edit::Found>,
    pub message: Option<String>,
}

/// One slide's worth of EMU.
pub const EMU_PER_PT: f64 = 12_700.0;

pub struct AppState {
    // ---- the presentation ------------------------------------------------
    pub pres: Presentation,
    history: History<Presentation>,
    /// Changed on every edit, so views can cache what they draw.
    pub generation: u64,
    saved_generation: u64,
    pub path: Option<PathBuf>,
    /// Template, show or presentation: what Save writes it back as.
    pub kind: DeckKind,
    pub slide: usize,
    pub selected: Vec<u32>,
    pub editing: Option<TextEdit>,
    pub clip: Option<Clip>,
    /// Format Painter: a look picked up, waiting for a click to lay it on.
    pub painter: Option<Painter>,
    /// The slide to come back to when Slide Master view closes.
    pub master_return: usize,
    /// Review > Show Comments: the comments pane beside the slide.
    pub show_comments: bool,
    /// Words Ignore All was used on, this run.
    pub ignored_words: std::collections::HashSet<String>,
    /// The effect picked in the animation list.
    pub anim_focus: Option<usize>,
    /// Animation Painter: the effects picked up, waiting for a shape to be
    /// clicked to lay them on.
    pub anim_painter: Option<Vec<adk_core::timing::Effect>>,
    /// The outline box being typed in, for undo: (slide, title).
    pub outline_session: Option<(usize, bool)>,
    /// The table cell last typed in or right-clicked: (shape, row, column).
    pub table_focus: Option<(u32, usize, usize)>,
    /// What the picture browser's pick is for.
    pub picture_for: PictureFor,
    /// Zoom in percent, or `None` to fit the slide to the window.
    pub zoom: Option<u16>,
    /// The zoom fitting worked out last time it was drawn, so stepping from
    /// fit starts where the eye is.
    pub fitted_zoom: u16,
    pub view: View,
    pub show: Option<Show>,
    pub show_notes: bool,
    /// View, proofing, save and advanced preferences.
    pub prefs: crate::settings::Prefs,
    pub find: FindState,
    pub status: String,
    /// What Print and Export to PDF put on the page.
    pub print_setup: adk_render::pdf::Setup,
    /// The slides box on the Print page, as typed.
    pub print_range: String,
    /// The slide whose notes are being typed, so a run of typing is one
    /// undo step.
    notes_session: Option<usize>,

    // ---- the window around it ------------------------------------------
    pub after_save: Option<PendingAction>,
    pub quit_requested: bool,
    pub tab: RibbonTab,
    pub backstage: Option<BackstagePage>,
    pub dialog: Option<Dialog>,
    pub context_menu: Option<ContextMenu>,
    pub backstage_message: Option<String>,
    pub ribbon_collapsed: bool,
    pub options_page: OptionsPage,
    pub splash: bool,
    pub recent: Vec<RecentEntry>,
    pub greetings: Vec<alterion_shell::welcome::Greeting>,

    // ---- preferences -----------------------------------------------------
    pub user_name: String,
    pub user_initials: String,
    pub company: String,
    pub theme: alterion_shell::theme::ThemeChoice,
    pub keys: crate::keymap::Keymap,
    pub idp_issuer: String,
    pub idp_client_id: String,
    pub idp_account_url: String,
    pub sign_in: bool,
    pub licence_acknowledged: String,
    pub licence_acknowledged_at: String,
    pub last_version: String,
    pub patch_notes: bool,
    pub support_page: bool,
    pub update_check: bool,
    pub skip_version: String,
    pub recent_fonts: Vec<String>,

    // ---- updates ---------------------------------------------------------
    pub update_found: Option<alterion_shell::updates::Found>,
    pub update_message: Option<String>,
    pub updating: bool,
    pub update_ready: Option<alterion_shell::updates::Installed>,

    // ---- the account -----------------------------------------------------
    pub session: Option<alterion_shell::cloud::Session>,
    pub account: Option<alterion_shell::cloud::Account>,
    pub device: Option<String>,
    pub working: Option<Working>,
    pub cloud_message: Option<String>,
    pub account_page_opened: bool,
    pub account_checked_at: Option<web_time::Instant>,
}

/// What an unsaved, unnamed presentation is called, as PowerPoint calls its
/// first one.
pub const UNTITLED: &str = "Presentation1";

impl AppState {
    pub fn new() -> Self {
        Self {
            pres: adk_core::templates::blank(&BUILT_IN[0]),
            history: History::new(100),
            generation: 0,
            saved_generation: 0,
            path: None,
            kind: DeckKind::Presentation,
            slide: 0,
            selected: Vec::new(),
            editing: None,
            clip: None,
            painter: None,
            master_return: 0,
            show_comments: false,
            ignored_words: std::collections::HashSet::new(),
            anim_focus: None,
            anim_painter: None,
            outline_session: None,
            table_focus: None,
            picture_for: PictureFor::Insert,
            zoom: None,
            fitted_zoom: 100,
            view: View::Normal,
            show: None,
            show_notes: true,
            prefs: crate::settings::Prefs::default(),
            find: FindState::default(),
            status: "Ready".into(),
            notes_session: None,
            print_setup: adk_render::pdf::Setup::default(),
            print_range: String::new(),
            after_save: None,
            quit_requested: false,
            tab: RibbonTab::Home,
            backstage: Some(BackstagePage::Home),
            dialog: None,
            context_menu: None,
            backstage_message: None,
            ribbon_collapsed: false,
            options_page: OptionsPage::General,
            splash: true,
            recent: load_recent(),
            greetings: Vec::new(),
            user_name: String::new(),
            user_initials: String::new(),
            company: String::new(),
            theme: alterion_shell::theme::ThemeChoice::default(),
            keys: crate::keymap::Keymap::default(),
            idp_issuer: String::new(),
            idp_client_id: String::new(),
            idp_account_url: String::new(),
            sign_in: false,
            licence_acknowledged: String::new(),
            licence_acknowledged_at: String::new(),
            last_version: String::new(),
            patch_notes: true,
            support_page: true,
            update_check: true,
            skip_version: String::new(),
            recent_fonts: Vec::new(),
            update_found: None,
            update_message: None,
            updating: false,
            update_ready: None,
            session: None,
            account: None,
            device: None,
            working: None,
            cloud_message: None,
            account_page_opened: false,
            account_checked_at: None,
        }
    }

    // ---- the presentation as a file -------------------------------------------

    pub fn dirty(&self) -> bool {
        self.generation != self.saved_generation
    }

    pub fn title(&self) -> String {
        format!("{}{}", self.name(), if self.dirty() { "*" } else { "" })
    }

    pub fn name(&self) -> String {
        self.path
            .as_ref()
            .and_then(|p| p.file_stem())
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| UNTITLED.to_string())
    }

    fn replace_deck(&mut self, pres: Presentation, path: Option<PathBuf>, kind: DeckKind) {
        self.pres = pres;
        self.history.clear();
        self.generation += 1;
        self.saved_generation = self.generation;
        self.path = path;
        self.kind = kind;
        self.slide = 0;
        self.selected.clear();
        self.editing = None;
        self.backstage = None;
        self.dialog = None;
        self.context_menu = None;
        self.find = FindState::default();
        self.view = View::Normal;
    }

    /// Start a new presentation in a built-in theme.
    pub fn new_deck(&mut self, theme: usize) {
        let spec = BUILT_IN.get(theme).unwrap_or(&BUILT_IN[0]);
        self.replace_deck(adk_core::templates::blank(spec), None, DeckKind::Presentation);
        self.note(format!("New presentation in the {} theme", spec.name));
    }

    /// Open a presentation. A template opens as a new, untitled presentation
    /// built on it, as PowerPoint does.
    pub fn open_deck(&mut self, path: PathBuf) {
        let read = alterion_fs::read(&path).map_err(|e| e.to_string()).and_then(|bytes| read_deck(&path, &bytes));
        match read {
            Ok(pres) => {
                self.push_recent(&path);
                let kind = DeckKind::from_path(&path).unwrap_or(DeckKind::Presentation);
                if kind == DeckKind::Template {
                    self.replace_deck(pres, None, DeckKind::Presentation);
                    self.generation += 1;
                    self.note(format!("New presentation from the template {}", path.display()));
                } else if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("ppt")) {
                    // PowerPoint 97 to 2003 is read, not written: Save asks
                    // where to keep it as .pptx.
                    self.replace_deck(pres, None, DeckKind::Presentation);
                    self.generation += 1;
                    self.note(format!("Opened {} read only (text and slide order). Save keeps it as .pptx.", path.display()));
                } else {
                    self.replace_deck(pres, Some(path), kind);
                    self.note("Ready");
                }
            }
            Err(why) => {
                self.status = format!("Could not open {}: {why}", path.display());
                self.backstage_message = Some(self.status.clone());
            }
        }
    }

    /// Write the presentation. A name with no ending, or one nothing here
    /// writes, becomes `.pptx`.
    pub fn save_deck(&mut self, path: PathBuf) {
        self.commit_typing();
        self.close_master_view();
        let odp = path.extension().is_some_and(|e| e.eq_ignore_ascii_case("odp"));
        let kind = DeckKind::from_path(&path);
        let (path, kind) = match kind {
            Some(kind) => (path, kind),
            None if odp => (path, DeckKind::Presentation),
            None => (path.with_extension("pptx"), DeckKind::Presentation),
        };
        let bytes = if odp { adk_core::odp::write(&self.pres) } else { adk_core::pptx::write(&self.pres, kind).map_err(|e| e.to_string()) };
        let written = bytes
            .and_then(|bytes| alterion_fs::write(&path, bytes).map_err(|e| e.to_string()));
        match written {
            Ok(()) => {
                self.status = format!("Saved to {}", path.display());
                self.backstage_message = Some(format!("Saved {}", path.display()));
                self.saved_generation = self.generation;
                self.push_recent(&path);
                // The embedding page hears of every save, and a page that is
                // not embedded downloads it: the page's disk is not where
                // anyone keeps their work.
                #[cfg(target_family = "wasm")]
                crate::web::saved(&path);
                self.path = Some(path);
                self.kind = kind;
                crate::recovery::discard();
                self.backstage = None;
                if let Some(action) = self.after_save.take() {
                    self.carry_out(action);
                }
            }
            Err(why) => {
                self.status = format!("Could not save: {why}");
                self.backstage_message = Some(self.status.clone());
                self.after_save = None;
            }
        }
    }

    /// Save to the file the presentation came from. False when there is none
    /// yet, so the caller opens Save As.
    pub fn save(&mut self) -> bool {
        let Some(path) = self.path.clone() else {
            return false;
        };
        self.save_deck(path);
        true
    }

    pub fn snapshot(&self) {
        if self.dirty() && !self.pres.master_view {
            crate::recovery::write(&self.pres, self.path.as_deref());
        }
    }

    pub fn recover(&mut self, found: crate::recovery::Recovered) {
        let read = alterion_fs::read(&found.snapshot).map_err(|e| e.to_string()).and_then(|b| read_deck(&found.snapshot, &b));
        match read {
            Ok(pres) => {
                self.replace_deck(pres, found.origin.clone(), DeckKind::Presentation);
                self.generation += 1;
                self.status = match &found.origin {
                    Some(path) => format!("Recovered unsaved changes to {}. Save to keep them.", path.display()),
                    None => "Recovered an unsaved presentation. Save to keep it.".into(),
                };
            }
            Err(error) => self.dialog = Some(Dialog::Message { title: "Could not recover".into(), body: error }),
        }
        crate::recovery::clear(&found.snapshot);
    }

    pub fn guard(&mut self, action: PendingAction) {
        self.commit_typing();
        if self.dirty() {
            self.dialog = Some(Dialog::UnsavedChanges(action));
        } else {
            self.carry_out(action);
        }
    }

    pub fn carry_out(&mut self, action: PendingAction) {
        self.dialog = None;
        match action {
            PendingAction::Quit => {
                crate::recovery::discard();
                self.quit_requested = true;
            }
            PendingAction::Close => {
                self.new_deck(0);
                self.note("Closed the presentation");
            }
            PendingAction::New(theme) => self.new_deck(theme),
            PendingAction::Open(path) => self.open_deck(path),
        }
    }

    pub fn save_then(&mut self, action: PendingAction) {
        if self.save() {
            self.carry_out(action);
            return;
        }
        self.after_save = Some(action);
        self.dialog = None;
        self.backstage = Some(BackstagePage::SaveAs);
    }

    fn push_recent(&mut self, path: &Path) {
        let name = path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| UNTITLED.into());
        self.recent.retain(|entry| entry.path != path);
        self.recent.insert(0, RecentEntry { name, path: path.to_path_buf() });
        self.recent.truncate(12);
        save_recent(&self.recent);
    }

    pub fn note(&mut self, message: impl Into<String>) {
        self.status = message.into();
    }

    // ---- changes and undo -------------------------------------------------------

    /// Make one undoable change to the deck.
    pub fn change(&mut self, label: &str, f: impl FnOnce(&mut Presentation)) {
        let before = self.pres.clone();
        f(&mut self.pres);
        self.history.record(label, before);
        self.generation += 1;
        self.notes_session = None;
        self.outline_session = None;
        self.keep_in_range();
    }

    /// Record the deck as it is, before a run of changes that will be
    /// undone as one: a drag, a typing session.
    pub fn begin(&mut self, label: &str) {
        self.history.record(label, self.pres.clone());
    }

    pub fn can_undo(&self) -> bool {
        self.history.can_undo()
    }

    pub fn can_redo(&self) -> bool {
        self.history.can_redo()
    }

    pub fn undo_label(&self) -> Option<String> {
        self.history.undo_label().map(str::to_string)
    }

    pub fn undo(&mut self) {
        self.editing = None;
        if let Some(label) = self.undo_label()
            && let Some(before) = self.history.undo(self.pres.clone())
        {
            self.pres = before;
            self.generation += 1;
            self.keep_in_range();
            self.note(format!("Undid {label}"));
        }
    }

    pub fn redo(&mut self) {
        self.editing = None;
        if let Some(after) = self.history.redo(self.pres.clone()) {
            self.pres = after;
            self.generation += 1;
            self.keep_in_range();
            self.note("Redone");
        }
    }

    /// After anything that can remove slides or shapes: the slide index and
    /// the selection still point at something.
    fn keep_in_range(&mut self) {
        let count = self.pres.slides.len();
        if self.slide >= count {
            self.slide = count.saturating_sub(1);
        }
        let ids: Vec<u32> = self.current().map(|s| s.tree.iter().filter_map(Shape::id).collect()).unwrap_or_default();
        self.selected.retain(|id| ids.contains(id));
        if let Some(e) = &self.editing
            && !ids.contains(&e.shape)
        {
            self.editing = None;
        }
    }

    // ---- slides -------------------------------------------------------------------

    pub fn current(&self) -> Option<&adk_core::Slide> {
        self.pres.slide(self.slide)
    }

    pub fn go_to_slide(&mut self, index: usize) {
        self.commit_typing();
        self.notes_session = None;
        self.outline_session = None;
        if index < self.pres.slides.len() {
            self.slide = index;
            self.selected.clear();
            self.editing = None;
        }
    }

    pub fn step_slide(&mut self, by: i32) {
        let to = (self.slide as i64 + i64::from(by)).clamp(0, self.pres.slides.len() as i64 - 1) as usize;
        self.go_to_slide(to);
    }

    /// The layouts a new slide can take, with their names.
    pub fn layouts(&self) -> Vec<(adk_core::LayoutRef, String)> {
        self.pres.layouts()
    }

    /// A new slide after the current one: on `layout`, or on the layout the
    /// current one uses (Title and Content after a title slide, as PowerPoint
    /// does).
    pub fn new_slide(&mut self, layout: Option<adk_core::LayoutRef>) {
        self.commit_typing();
        let layouts = self.layouts();
        let layout = layout.or_else(|| {
            let current = self.current()?.layout;
            let name = layouts.iter().find(|(l, _)| *l == current).map(|(_, n)| n.clone()).unwrap_or_default();
            if name.to_lowercase().contains("title slide") {
                layouts.iter().find(|(_, n)| n.to_lowercase().contains("content")).map(|(l, _)| *l).or(Some(current))
            } else {
                Some(current)
            }
        });
        let Some(layout) = layout.or_else(|| layouts.first().map(|(l, _)| *l)) else { return };
        let after = self.slide;
        let mut made = None;
        self.change("New Slide", |p| made = p.add_slide(layout, Some(after)).ok());
        if let Some(index) = made {
            self.go_to_slide(index);
            self.note(format!("Slide {} added", index + 1));
        }
    }

    pub fn duplicate_slide(&mut self, index: usize) {
        let mut made = None;
        self.change("Duplicate Slide", |p| made = p.duplicate_slide(index).ok());
        if let Some(i) = made {
            self.go_to_slide(i);
        }
    }

    pub fn delete_slide(&mut self, index: usize) {
        if self.pres.slides.len() <= 1 {
            self.note("A presentation keeps at least one slide");
            return;
        }
        self.change("Delete Slide", |p| {
            let _ = p.delete_slide(index);
        });
        self.go_to_slide(index.min(self.pres.slides.len() - 1));
    }

    pub fn move_slide(&mut self, from: usize, to: usize) {
        if from == to || to >= self.pres.slides.len() {
            return;
        }
        self.change("Move Slide", |p| {
            let _ = p.move_slide(from, to);
        });
        self.go_to_slide(to);
    }

    // ---- comments --------------------------------------------------------------------

    pub fn comments(&self) -> Vec<adk_core::comments::Comment> {
        adk_core::comments::of(&self.pres, self.slide)
    }

    /// Write comment `index` (or a new one) on the current slide, as the
    /// user, beside the selected shape or at the top left.
    pub fn put_comment(&mut self, index: Option<usize>, text: &str) {
        let mut list = self.comments();
        let author = if self.user_name.trim().is_empty() { "Author".to_string() } else { self.user_name.clone() };
        let initials = if self.user_initials.trim().is_empty() {
            author.split_whitespace().filter_map(|w| w.chars().next()).collect::<String>().to_uppercase()
        } else {
            self.user_initials.clone()
        };
        match index.and_then(|i| list.get_mut(i)) {
            Some(c) => c.text = text.to_string(),
            None => {
                if text.trim().is_empty() {
                    return;
                }
                let (x, y) = self
                    .selected_shapes()
                    .first()
                    .and_then(|s| s.xfrm().copied())
                    .map_or((127_000, 127_000), |x| (x.off.x.0 + x.ext.cx.0, x.off.y.0));
                list.push(adk_core::comments::Comment {
                    author,
                    initials,
                    text: text.to_string(),
                    date: chrono::Local::now().format("%Y-%m-%dT%H:%M:%S%.3f").to_string(),
                    x,
                    y,
                });
            }
        }
        let index = self.slide;
        self.change("Comment", |p| adk_core::comments::set(p, index, &list));
        self.show_comments = true;
    }

    /// Delete comment `index`, or the slide's last.
    pub fn delete_comment(&mut self, index: Option<usize>) {
        let mut list = self.comments();
        let Some(i) = index.or(list.len().checked_sub(1)) else { return };
        if i < list.len() {
            list.remove(i);
        }
        let slide = self.slide;
        self.change("Delete Comment", |p| adk_core::comments::set(p, slide, &list));
    }

    /// Go to the next (or previous) slide that has comments.
    pub fn step_comment(&mut self, forward: bool) {
        let n = self.pres.slides.len();
        for k in 1..=n {
            let i = if forward { (self.slide + k) % n } else { (self.slide + n - k % n) % n };
            if !adk_core::comments::of(&self.pres, i).is_empty() {
                self.go_to_slide(i);
                self.show_comments = true;
                return;
            }
        }
        self.note("There are no comments in this presentation");
    }

    // ---- spelling ----------------------------------------------------------------------

    /// The misspelled words of a shape's text, as positions.
    pub fn misspellings(&self, id: u32) -> Vec<(usize, usize, String)> {
        if !self.prefs.check_spelling {
            return Vec::new();
        }
        let Some(body) = self.current().and_then(|s| s.shape(id)).and_then(Shape::text) else { return Vec::new() };
        crate::dictionary::with(|d| adk_core::spelling::in_body(body, d, &self.ignored_words)).unwrap_or_default()
    }

    /// The misspelled word the caret is in while typing, with suggestions.
    pub fn misspelling_at_caret(&self) -> Option<(usize, usize, String, Vec<String>)> {
        let e = self.editing.as_ref()?;
        let (a, b, word) = self.misspellings(e.shape).into_iter().find(|(a, b, _)| *a <= e.caret && e.caret <= *b)?;
        let suggestions = crate::dictionary::with(|d| d.suggest(&word, 5)).unwrap_or_default();
        Some((a, b, word, suggestions))
    }

    /// Review > Spelling: select the next misspelled word after the caret.
    pub fn next_misspelling(&mut self) {
        let Some(found) = crate::dictionary::with(|d| adk_core::spelling::check(&self.pres, d, &self.ignored_words)) else {
            self.note("No word list was found on this computer to check spelling against");
            return;
        };
        if found.is_empty() {
            self.note("The spelling check is complete. No misspelled words were found.");
            return;
        }
        let here = (self.slide, self.editing.as_ref().map_or(0, |e| e.caret.max(e.anchor)));
        let next = found.iter().find(|f| (f.slide, f.start) > (here.0, here.1) || f.slide > here.0).unwrap_or(&found[0]).clone();
        self.commit_typing();
        self.slide = next.slide;
        self.selected = vec![next.shape];
        self.start_typing(next.shape, Some(next.start));
        self.move_caret(next.end, true);
        let suggestions = crate::dictionary::with(|d| d.suggest(&next.word, 3)).unwrap_or_default();
        self.note(if suggestions.is_empty() {
            format!("Not in the dictionary: \"{}\". Right-click it to ignore or add it.", next.word)
        } else {
            format!("Not in the dictionary: \"{}\". Did you mean {}? Right-click it to change it.", next.word, suggestions.join(", "))
        });
    }

    /// Change the misspelled word at the caret to `with`.
    pub fn correct_word(&mut self, a: usize, b: usize, with: &str) {
        let Some(id) = self.editing.as_ref().map(|e| e.shape) else { return };
        self.begin("Spelling");
        if let Some(body) = self.pres.slide_mut(self.slide).and_then(|s| s.shape_mut(id)).and_then(Shape::text_mut) {
            typing::delete(body, a, b);
            typing::insert(body, a, with);
        }
        if let Some(e) = self.editing.as_mut() {
            e.caret = a + with.chars().count();
            e.anchor = e.caret;
        }
        self.generation += 1;
    }

    pub fn ignore_word(&mut self, word: &str) {
        self.ignored_words.insert(word.to_lowercase());
        self.generation += 1;
    }

    pub fn add_word(&mut self, word: &str) {
        crate::dictionary::add(word);
        if !self.prefs.dictionary.iter().any(|w| w.eq_ignore_ascii_case(word)) {
            self.prefs.dictionary.push(word.to_string());
        }
        self.generation += 1;
    }

    // ---- sections ----------------------------------------------------------------

    pub fn add_section(&mut self, at: usize) {
        let mut made = 0;
        self.change("Add Section", |p| made = adk_core::sections::add(p, at, "Untitled Section"));
        self.dialog = Some(Dialog::RenameSection(made));
    }

    pub fn rename_section(&mut self, index: usize, name: &str) {
        let name = if name.trim().is_empty() { "Untitled Section" } else { name.trim() };
        self.change("Rename Section", |p| adk_core::sections::rename(p, index, name));
    }

    pub fn remove_section(&mut self, index: usize, with_slides: bool) {
        if with_slides {
            self.change("Remove Section and Slides", |p| adk_core::sections::remove_with_slides(p, index));
        } else {
            self.change("Remove Section", |p| adk_core::sections::remove(p, index));
        }
    }

    pub fn shift_section(&mut self, index: usize, up: bool) {
        self.change("Move Section", |p| adk_core::sections::shift(p, index, up));
    }

    pub fn toggle_hidden(&mut self, index: usize) {
        self.change("Hide Slide", |p| {
            if let Some(s) = p.slide_mut(index) {
                s.hidden = !s.hidden;
            }
        });
    }

    /// Put the current slide on another layout. Placeholders the slide has
    /// keep their text and find the new layout's place by type.
    pub fn set_layout(&mut self, layout: adk_core::LayoutRef) {
        let index = self.slide;
        self.change("Layout", |p| {
            if let Some(s) = p.slide_mut(index) {
                s.layout = layout;
                // A position of their own would pin them where the old
                // layout had them.
                for shape in &mut s.tree {
                    if shape.placeholder().is_some()
                        && let Some(x) = shape.xfrm_mut()
                    {
                        *x = None;
                    }
                }
            }
        });
    }

    /// Notes typed in the notes pane: one undo step per run of typing on
    /// a slide.
    /// Outline view typing: a slide's title or body text, one undo step per
    /// stretch of typing in one box.
    pub fn set_outline_live(&mut self, index: usize, title: bool, text: &str) {
        let Some(slide) = self.pres.slide(index) else { return };
        let (t, b) = edit::outline_shapes(slide);
        let Some(id) = (if title { t } else { b }) else { return };
        let now = slide.shape(id).and_then(Shape::text).map(TextBody::plain_text).unwrap_or_default();
        if now == text {
            return;
        }
        let key = (index, title);
        if self.outline_session != Some(key) {
            self.begin("Typing");
            self.outline_session = Some(key);
        }
        if let Some(body) = self.pres.slide_mut(index).and_then(|s| s.shape_mut(id)).and_then(Shape::text_or_new) {
            body.set_plain_text(text);
        }
        self.generation += 1;
    }

    pub fn set_notes_live(&mut self, text: &str) {
        if self.current().map(|s| s.notes_text()).as_deref() == Some(text) {
            return;
        }
        if self.notes_session != Some(self.slide) {
            self.begin("Notes");
            self.notes_session = Some(self.slide);
        }
        let index = self.slide;
        let _ = self.pres.set_notes(index, text);
        self.generation += 1;
    }

    /// Ask for a picture, for `purpose`.
    pub fn browse_picture(&mut self, purpose: PictureFor) {
        self.picture_for = purpose;
        self.dialog = Some(Dialog::InsertPicture);
    }

    /// The picture browser's pick.
    pub fn use_picture(&mut self, path: &Path) {
        let purpose = std::mem::take(&mut self.picture_for);
        if path.extension().is_some_and(|e| adk_core::media::is_media(&e.to_string_lossy())) {
            self.insert_media(path);
            return;
        }
        if purpose == PictureFor::Insert {
            self.insert_picture(path);
            return;
        }
        let bytes = match alterion_fs::read(path) {
            Ok(b) => b,
            Err(e) => {
                self.note(format!("Could not read the picture: {e}"));
                return;
            }
        };
        let ext = path.extension().map(|e| e.to_string_lossy().to_string()).unwrap_or_else(|| "png".into());
        let index = self.slide;
        match purpose {
            PictureFor::Insert => {}
            PictureFor::ShapeFill => {
                let ids = self.selected.clone();
                self.change("Picture Fill", |p| {
                    let Some(rel) = edit::add_image_rel(p, index, bytes, &ext) else { return };
                    if let Some(s) = p.slide_mut(index) {
                        for id in &ids {
                            if let Some(Shape::Sp(sp)) = s.shape_mut(*id) {
                                sp.props.fill = Some(edit::picture_fill(&rel));
                            }
                        }
                    }
                });
            }
            PictureFor::Background { all } => {
                let count = self.pres.slides.len();
                self.change("Format Background", |p| {
                    let targets: Vec<usize> = if all { (0..count).collect() } else { vec![index] };
                    for i in targets {
                        if let Some(rel) = edit::add_image_rel(p, i, bytes.clone(), &ext)
                            && let Some(s) = p.slide_mut(i)
                        {
                            s.background = Some(adk_core::master::Background::Fill(edit::picture_fill(&rel)));
                        }
                    }
                });
            }
        }
    }

    /// Format Background > Apply to All: the current slide's background on
    /// every slide. A picture is related to each slide afresh.
    pub fn background_to_all(&mut self) {
        let Some(slide) = self.current() else { return };
        let bg = slide.background.clone();
        let picture = match &bg {
            Some(adk_core::master::Background::Fill(Fill::Other(e))) if e.is("blipFill") => e
                .child("blip")
                .and_then(|b| b.attr("r:embed"))
                .and_then(|id| slide.rels.get(id))
                .map(|r| adk_core::pptx::package::resolve(&slide.part, &r.target))
                .and_then(|part| self.pres.package.get(&part).map(|b| (b.to_vec(), part))),
            _ => None,
        };
        let (count, here) = (self.pres.slides.len(), self.slide);
        self.change("Format Background", |p| {
            for i in (0..count).filter(|i| *i != here) {
                let next = match &picture {
                    Some((bytes, part)) => {
                        let ext = part.rsplit('.').next().unwrap_or("png").to_string();
                        edit::add_image_rel(p, i, bytes.clone(), &ext).map(|rel| adk_core::master::Background::Fill(edit::picture_fill(&rel)))
                    }
                    None => bg.clone(),
                };
                if let Some(s) = p.slide_mut(i) {
                    s.background = next;
                }
            }
        });
    }

    /// A two-colour gradient background from the theme's accent `accent`
    /// (1 to 6) to the background colour.
    pub fn set_background_gradient(&mut self, accent: u8, all: bool) {
        let targets: Vec<usize> = if all { (0..self.pres.slides.len()).collect() } else { vec![self.slide] };
        let fill = edit::gradient_fill(&Colour::scheme("bg1"), &Colour::scheme(&format!("accent{accent}")), 90);
        self.change("Format Background", |p| {
            for i in targets {
                if let Some(s) = p.slide_mut(i) {
                    s.background = Some(adk_core::master::Background::Fill(fill.clone()));
                }
            }
        });
    }

    /// A gradient fill from the theme accent to a lighter tint of it.
    pub fn set_gradient_fill(&mut self, accent: u8, angle: i32) {
        let base = Colour::scheme(&format!("accent{accent}"));
        let light = base.clone().with("lumMod", 40_000).with("lumOff", 60_000);
        let fill = edit::gradient_fill(&light, &base, angle);
        self.change_selected("Gradient Fill", |shape| {
            if let Shape::Sp(sp) = shape {
                sp.props.fill = Some(fill.clone());
            }
        });
    }

    pub fn set_effect(&mut self, effect: edit::Effect) {
        self.change_selected("Shape Effects", |shape| {
            if let Shape::Sp(sp) | Shape::Connector(sp) = shape {
                edit::set_effect(&mut sp.props, effect);
            }
        });
    }

    /// A Shape Style from the gallery: `style` 0 is a filled accent with
    /// light text, 1 a light outline with accent text, 2 an intense
    /// gradient; `accent` is 1 to 6.
    pub fn quick_style(&mut self, style: u8, accent: u8) {
        let accent_c = Colour::scheme(&format!("accent{accent}"));
        self.change_selected("Shape Style", |shape| {
            let Shape::Sp(sp) = shape else { return };
            let (fill, line, text) = match style {
                0 => (Fill::Solid(accent_c.clone()), accent_c.clone().with("shade", 50_000), Colour::scheme("lt1")),
                1 => (Fill::Solid(Colour::scheme("lt1")), accent_c.clone(), accent_c.clone()),
                _ => (
                    edit::gradient_fill(&accent_c.clone().with("lumMod", 60_000).with("lumOff", 40_000), &accent_c, 90),
                    accent_c.clone(),
                    Colour::scheme("lt1"),
                ),
            };
            sp.props.fill = Some(fill);
            sp.props.line = Some(Line { width: Some(Emu(12_700)), fill: Some(Fill::Solid(line)), xml: sp.props.line.as_ref().and_then(|l| l.xml.clone()) });
            if let Some(body) = sp.text.as_mut() {
                body.restyle(&|p: &mut RunProps| p.colour = Some(text.clone()));
            }
        });
    }

    pub fn set_background(&mut self, colour: Option<u32>, all: bool) {
        let targets: Vec<usize> = if all { (0..self.pres.slides.len()).collect() } else { vec![self.slide] };
        self.change("Format Background", |p| {
            for i in targets {
                if let Some(s) = p.slide_mut(i) {
                    s.background = colour.map(|c| adk_core::master::Background::Fill(Fill::Solid(Colour::srgb(c))));
                }
            }
        });
    }

    // ---- design ---------------------------------------------------------------

    pub fn apply_theme(&mut self, index: usize) {
        let Some(spec) = BUILT_IN.get(index) else { return };
        self.change("Theme", |p| {
            for i in 0..p.themes.len() {
                edit::apply_theme(p, i, spec);
            }
        });
        self.note(format!("The {} theme is applied", spec.name));
    }

    /// Design > Variants and Colors: put a palette on every theme.
    pub fn set_theme_colours(&mut self, colours: [u32; 12]) {
        self.change("Theme Colors", |p| {
            for i in 0..p.themes.len() {
                edit::set_theme_look(p, i, Some(colours), None);
            }
        });
    }

    /// Design > Fonts: the heading and body fonts.
    pub fn set_theme_fonts(&mut self, major: &str, minor: &str) {
        let (major, minor) = (major.trim().to_string(), minor.trim().to_string());
        if major.is_empty() || minor.is_empty() {
            return;
        }
        self.change("Theme Fonts", |p| {
            for i in 0..p.themes.len() {
                edit::set_theme_look(p, i, None, Some((&major, &minor)));
            }
        });
    }

    /// Customize Colors: six accents typed as hex, the rest kept.
    pub fn set_accents_from_text(&mut self, text: &str) {
        let mut colours = edit::theme_colours(&self.pres, 0);
        let typed: Vec<u32> = text.split([',', ' ', ';']).filter(|w| !w.is_empty()).filter_map(|w| u32::from_str_radix(w.trim_start_matches('#'), 16).ok()).collect();
        if typed.is_empty() {
            self.note("Type up to six colours as hex, such as 2F7F86, D9774B");
            return;
        }
        for (slot, c) in colours[4..10].iter_mut().zip(typed) {
            *slot = c & 0xFF_FFFF;
        }
        self.set_theme_colours(colours);
    }

    // ---- slide master ------------------------------------------------------------

    /// View > Slide Master: the slides give way to the masters and their
    /// layouts, edited as slides are, until Close Master View.
    pub fn open_master_view(&mut self) {
        if self.pres.master_view {
            return;
        }
        self.commit_typing();
        let Some(template) = self.pres.slides.first().cloned() else { return };
        let here = self.slide;
        self.change("Slide Master", |p| {
            let proxies = master_proxies(p, &template);
            let real = std::mem::replace(&mut p.slides, proxies);
            let sections = std::mem::take(&mut p.sections);
            p.stash = Some(std::sync::Arc::new((real, sections)));
            p.master_view = true;
        });
        self.master_return = here;
        self.slide = 0;
        self.selected.clear();
        self.view = View::Normal;
        self.tab = RibbonTab::View;
        self.note("Slide Master view: edit the master and layouts, then Close Master View");
    }

    pub fn close_master_view(&mut self) {
        if !self.pres.master_view {
            return;
        }
        self.commit_typing();
        self.change("Close Master View", |p| {
            commit_master_proxies(p);
            if let Some(stash) = p.stash.take() {
                let (slides, sections) = (*stash).clone();
                p.slides = slides;
                p.sections = sections;
            }
            p.master_view = false;
        });
        self.slide = self.master_return.min(self.pres.slides.len().saturating_sub(1));
        self.selected.clear();
        self.note("Ready");
    }

    /// The master page the current Slide Master view slide stands for.
    pub fn master_page(&self) -> Option<adk_core::master::MasterPage> {
        if !self.pres.master_view {
            return None;
        }
        adk_core::master::pages(&self.pres).get(self.slide).copied()
    }

    /// Change the masters' layouts in Slide Master view: the pages are put
    /// back first, `f` gets the real slides, and the pages are made again.
    /// `f` gives the page to show after, by master and layout.
    fn change_layouts(&mut self, label: &str, f: impl FnOnce(&mut adk_core::Presentation, &mut Vec<std::sync::Arc<adk_core::presentation::Slide>>) -> Result<adk_core::master::MasterPage, String>) {
        if !self.pres.master_view {
            return;
        }
        self.commit_typing();
        let Some(template) = self.pres.slides.first().cloned() else { return };
        let mut outcome = Err(String::new());
        self.change(label, |p| {
            commit_master_proxies(p);
            let Some(stash) = p.stash.take() else { return };
            let (mut slides, sections) = (*stash).clone();
            outcome = f(p, &mut slides);
            p.stash = Some(std::sync::Arc::new((slides, sections)));
            p.slides = master_proxies(p, &template);
        });
        match outcome {
            Ok(page) => {
                self.slide = adk_core::master::pages(&self.pres).iter().position(|x| *x == page).unwrap_or(0);
                self.selected.clear();
            }
            Err(why) if !why.is_empty() => self.note(&why),
            Err(_) => {}
        }
    }

    /// Insert Layout, after the current master's layouts.
    pub fn insert_layout(&mut self) {
        let m = match self.master_page() {
            Some(adk_core::master::MasterPage::Master(m) | adk_core::master::MasterPage::Layout(m, _)) => m,
            None => return,
        };
        self.change_layouts("Insert Layout", |p, _| {
            let l = adk_core::master::add_layout(p, m, "Custom Layout").ok_or("The layout could not be made")?;
            Ok(adk_core::master::MasterPage::Layout(m, l))
        });
    }

    /// Rename the current layout.
    pub fn rename_layout(&mut self, name: &str) {
        let Some(adk_core::master::MasterPage::Layout(m, l)) = self.master_page() else { return };
        let name = name.trim().to_string();
        if name.is_empty() {
            return;
        }
        self.change_layouts("Rename Layout", |p, _| {
            adk_core::master::rename_layout(p, m, l, &name);
            Ok(adk_core::master::MasterPage::Layout(m, l))
        });
    }

    /// Delete the current layout, unless slides use it.
    pub fn delete_layout(&mut self) {
        let Some(adk_core::master::MasterPage::Layout(m, l)) = self.master_page() else { return };
        self.change_layouts("Delete Layout", |p, slides| {
            adk_core::master::delete_layout(p, slides, m, l)?;
            Ok(adk_core::master::MasterPage::Layout(m, l.saturating_sub(1)))
        });
    }

    pub fn theme_name(&self) -> String {
        self.pres.themes.first().map(|t| t.name.clone()).unwrap_or_default()
    }

    pub fn set_slide_size(&mut self, cx: i64, cy: i64) {
        self.change("Slide Size", |p| edit::set_slide_size(p, cx, cy));
    }

    // ---- transitions ---------------------------------------------------------------

    pub fn transition(&self) -> Option<&Transition> {
        self.current().and_then(|s| s.transition.as_ref())
    }

    /// Change the current slide's transition, starting from what it has.
    pub fn set_transition(&mut self, f: impl Fn(&mut Option<Transition>)) {
        let index = self.slide;
        self.change("Transition", |p| {
            if let Some(s) = p.slide_mut(index) {
                f(&mut s.transition);
            }
        });
    }

    pub fn transition_to_all(&mut self) {
        let t = self.transition().cloned();
        self.change("Apply To All", |p| {
            for i in 0..p.slides.len() {
                if let Some(s) = p.slide_mut(i) {
                    s.transition = t.clone();
                }
            }
        });
        self.note("Every slide has this transition");
    }

    // ---- selection -----------------------------------------------------------------

    pub fn select(&mut self, id: u32, add: bool) {
        self.commit_typing();
        if add {
            if let Some(at) = self.selected.iter().position(|s| *s == id) {
                self.selected.remove(at);
            } else {
                self.selected.push(id);
            }
        } else {
            self.selected = vec![id];
        }
        if self.painter.is_some() {
            self.paint_shape(id);
        }
        if self.anim_painter.is_some() {
            self.paint_animations(id);
        }
    }

    /// Format Painter: pick up the look of the selection (the text at the
    /// caret, the shape's fill and outline), to lay on the next shape or text
    /// selected. Clicking again puts it down.
    pub fn pick_up_format(&mut self) {
        if self.painter.take().is_some() {
            return;
        }
        let run = match &self.editing {
            Some(e) => self.current().and_then(|s| s.shape(e.shape)).and_then(Shape::text).map(|b| e.look.clone().unwrap_or_else(|| typing::props_at_position(b, e.caret.max(1)))),
            None => self.selected_shapes().first().and_then(|s| s.text()).and_then(|b| b.paragraphs.first()).map(|p| p.first_props()),
        };
        let (fill, line) = match self.selected_shapes().first() {
            Some(Shape::Sp(sp)) | Some(Shape::Connector(sp)) => (Some(sp.props.fill.clone()), Some(sp.props.line.clone())),
            _ => (None, None),
        };
        if run.is_none() && fill.is_none() {
            self.note("Select a shape or some text to copy its formatting");
            return;
        }
        self.painter = Some(Painter { run, fill, line });
        self.note("Format Painter: click a shape or select text to apply");
    }

    /// Lay the picked-up look on a shape.
    fn paint_shape(&mut self, id: u32) {
        let Some(painter) = self.painter.take() else { return };
        let index = self.slide;
        self.change("Format Painter", |p| {
            let Some(shape) = p.slide_mut(index).and_then(|s| s.shape_mut(id)) else { return };
            if let Shape::Sp(sp) | Shape::Connector(sp) = &mut *shape {
                if let Some(fill) = &painter.fill {
                    sp.props.fill.clone_from(fill);
                }
                if let Some(line) = &painter.line {
                    sp.props.line.clone_from(line);
                }
            }
            if let (Some(run), Some(body)) = (&painter.run, shape.text_mut()) {
                body.restyle(&|props: &mut RunProps| *props = run.clone());
            }
        });
    }

    /// Lay the picked-up look on the text selected while typing.
    pub fn paint_text_selection(&mut self) {
        let Some(e) = self.editing.clone().filter(|e| e.has_selection()) else { return };
        let Some(run) = self.painter.as_ref().and_then(|p| p.run.clone()) else { return };
        self.painter = None;
        let (a, b) = e.range();
        self.begin("Format Painter");
        if let Some((body, _)) = self.typing_body() {
            typing::restyle(body, a, b, &|props: &mut RunProps| *props = run.clone());
            self.generation += 1;
        }
    }

    pub fn deselect(&mut self) {
        self.commit_typing();
        self.selected.clear();
    }

    pub fn select_all(&mut self) {
        if let Some(e) = self.editing.as_mut() {
            let len = self.pres.slide(self.slide).and_then(|s| s.shape(e.shape)).and_then(Shape::text).map(typing::len).unwrap_or(0);
            e.anchor = 0;
            e.caret = len;
            return;
        }
        self.selected = self.current().map(|s| s.tree.iter().filter_map(Shape::id).collect()).unwrap_or_default();
    }

    pub fn selected_shapes(&self) -> Vec<&Shape> {
        let Some(slide) = self.current() else { return Vec::new() };
        self.selected.iter().filter_map(|id| slide.shape(*id)).collect()
    }

    /// Change every selected shape, as one step.
    pub fn change_selected(&mut self, label: &str, f: impl Fn(&mut Shape)) {
        if self.selected.is_empty() {
            return;
        }
        let (index, ids) = (self.slide, self.selected.clone());
        self.change(label, |p| {
            if let Some(s) = p.slide_mut(index) {
                for id in &ids {
                    if let Some(shape) = s.shape_mut(*id) {
                        f(shape);
                    }
                }
            }
        });
    }

    // ---- inserting ---------------------------------------------------------------

    /// A box in the middle of the slide, `w` by `h` EMU.
    fn centred(&self, w: i64, h: i64) -> Xfrm {
        let (sw, sh) = (self.pres.slide_size.cx.0, self.pres.slide_size.cy.0);
        Xfrm::new((sw - w) / 2, (sh - h) / 2, w, h)
    }

    fn insert(&mut self, label: &str, make: impl FnOnce(u32) -> Shape) -> Option<u32> {
        self.commit_typing();
        let index = self.slide;
        let id = self.current()?.next_shape_id();
        let shape = make(id);
        self.change(label, |p| {
            if let Some(s) = p.slide_mut(index) {
                s.tree.push(shape);
            }
        });
        self.selected = vec![id];
        Some(id)
    }

    pub fn insert_shape(&mut self, preset: &str, label: &str) {
        let xfrm = self.centred(2_286_000, 1_371_600);
        let preset = preset.to_string();
        let name = label.to_string();
        self.insert("Insert Shape", move |id| new_preset(id, &preset, &name, xfrm));
    }

    pub fn insert_text_box(&mut self) {
        let xfrm = self.centred(3_657_600, 457_200);
        if let Some(id) = self.insert("Insert Text Box", |id| new_text_box(id, xfrm)) {
            self.start_typing(id, None);
        }
    }

    pub fn insert_table(&mut self, rows: usize, cols: usize) {
        let w = (self.pres.slide_size.cx.0 as f64 * 0.8) as i64;
        let xfrm = self.centred(w, 370_840 * rows as i64);
        self.insert("Insert Table", |id| edit::new_table(id, rows, cols, xfrm));
    }

    // ---- insert: chart, icons, equation, media, SmartArt ----------------------

    /// Insert > Chart: a chart of `kind` with sample data, centred.
    pub fn insert_chart(&mut self, kind: adk_core::chart::Kind) {
        self.commit_typing();
        let (sw, sh) = (self.pres.slide_size.cx.0, self.pres.slide_size.cy.0);
        let xfrm = self.centred(sw * 6 / 10, sh * 6 / 10);
        let index = self.slide;
        let mut made = None;
        self.change("Insert Chart", |p| made = adk_core::chart::insert(p, index, &adk_core::chart::Chart::sample(kind), xfrm));
        if let Some(id) = made {
            self.selected = vec![id];
            self.dialog = Some(Dialog::ChartData(id));
        }
    }

    /// The chart a shape on the current slide shows.
    pub fn chart_of(&self, id: u32) -> Option<adk_core::chart::Chart> {
        match self.current()?.shape(id)? {
            Shape::Frame(f) if f.kind == adk_core::shape::FrameKind::Chart => adk_core::chart::of(&self.pres, self.slide, f),
            _ => None,
        }
    }

    /// The selected chart, if one is selected.
    pub fn selected_chart(&self) -> Option<u32> {
        self.selected.iter().copied().find(|id| self.chart_of(*id).is_some())
    }

    /// Chart Data: the data typed back, or the chart's kind changed.
    pub fn set_chart(&mut self, id: u32, kind: Option<adk_core::chart::Kind>, text: Option<&str>) {
        let Some(now) = self.chart_of(id) else { return };
        let kind = kind.unwrap_or(now.kind);
        let chart = match text {
            Some(t) => match adk_core::chart::Chart::from_text(kind, t) {
                Some(c) => c,
                None => {
                    self.note("Type a header row of series names, then a row per category, rows split by semicolons");
                    return;
                }
            },
            None => adk_core::chart::Chart { kind, ..now },
        };
        let index = self.slide;
        let Some(Shape::Frame(frame)) = self.current().and_then(|s| s.shape(id)).cloned() else { return };
        self.change("Chart Data", |p| adk_core::chart::set(p, index, &frame, &chart));
    }

    /// Insert > Icons: one of the icon set, drawn in the theme's first
    /// accent as a picture.
    pub fn insert_icon(&mut self, name: &str) {
        use gpui::AssetSource;
        let Ok(Some(svg)) = alterion_shell::icons::Assets.load(&format!("icons/{name}.svg")) else { return };
        let accent = adk_core::edit::theme_colours(&self.pres, 0)[4];
        let svg = String::from_utf8_lossy(&svg)
            .replace("stroke='#000'", &format!("stroke='#{accent:06X}'"))
            .replace("color='#000'", &format!("color='#{accent:06X}'"))
            .replace("width='24' height='24'", "width='512' height='512'");
        let Some(png) = adk_render::raster::draw(&svg).ok().and_then(|p| p.png().ok()) else { return };
        self.commit_typing();
        let size = 914_400;
        let xfrm = self.centred(size, size);
        let index = self.slide;
        let mut made = None;
        self.change("Insert Icon", |p| made = edit::add_picture(p, index, png, "png", xfrm, name));
        if let Some(id) = made {
            self.selected = vec![id];
        }
    }

    /// Insert > Equation: a text box with the equation in Unicode linear
    /// form, set in a maths face.
    pub fn insert_equation(&mut self, text: &str) {
        self.commit_typing();
        let (sw, sh) = (self.pres.slide_size.cx.0, self.pres.slide_size.cy.0);
        let xfrm = self.centred(sw / 2, sh / 8);
        let index = self.slide;
        let text = text.to_string();
        let mut made = None;
        self.change("Insert Equation", |p| {
            let Some(s) = p.slide_mut(index) else { return };
            let id = s.next_shape_id();
            let mut shape = adk_core::shape::new_text_box(id, xfrm);
            if let Some(body) = shape.text_mut() {
                body.paragraphs[0].props.align = Some(adk_core::text::Align::Centre);
                body.paragraphs[0].runs.push(adk_core::text::Run::Text {
                    props: adk_core::text::RunProps {
                        italic: Some(true),
                        size: Some(adk_core::units::Hpt(2800)),
                        latin: Some("Cambria Math".into()),
                        ..Default::default()
                    },
                    text,
                });
            }
            if let Shape::Sp(sp) = &mut shape {
                sp.nv.name = format!("Equation {}", id.saturating_sub(1).max(1));
            }
            s.tree.push(shape);
            made = Some(id);
        });
        if let Some(id) = made {
            self.selected = vec![id];
        }
    }

    /// Insert > Video or Audio: the file, shown by a poster with a play
    /// mark, played in the slide show by the system's player.
    pub fn insert_media(&mut self, path: &Path) {
        let bytes = match alterion_fs::read(path) {
            Ok(b) => b,
            Err(why) => {
                self.note(format!("Could not read {}: {why}", path.display()));
                return;
            }
        };
        let ext = path.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
        let audio = adk_core::media::is_audio(&ext);
        let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        let (w, h) = if audio { (300, 300) } else { (640, 360) };
        let poster = format!(
            "<svg xmlns='http://www.w3.org/2000/svg' width='{w}' height='{h}' viewBox='0 0 {w} {h}'><rect width='{w}' height='{h}' fill='#1b1f23'/><circle cx='{}' cy='{}' r='{}' fill='#ffffff' fill-opacity='0.85'/><path d='M{} {} L{} {} L{} {} Z' fill='#1b1f23'/>{}</svg>",
            w / 2, h / 2, h / 6,
            w / 2 - h / 18, h / 2 - h / 12, w / 2 - h / 18, h / 2 + h / 12, w / 2 + h / 10, h / 2,
            if audio { String::new() } else { format!("<text x='16' y='{}' font-family='sans-serif' font-size='18' fill='#ffffff'>{}</text>", h - 16, name.replace('&', "&amp;").replace('<', "&lt;")) }
        );
        let Some(png) = adk_render::raster::draw(&poster).ok().and_then(|p| p.png().ok()) else { return };
        self.commit_typing();
        let xfrm = self.centred(i64::from(w) * 9525 * 2, i64::from(h) * 9525 * 2);
        let index = self.slide;
        let mut made = None;
        self.change(if audio { "Insert Audio" } else { "Insert Video" }, |p| made = adk_core::media::insert(p, index, bytes, &ext, png, xfrm, &name));
        if let Some(id) = made {
            self.selected = vec![id];
        }
    }

    /// Play the media a shape holds with the system's player, from a copy
    /// in the cache folder. False when the shape holds none.
    pub fn play_media(&mut self, index: usize, id: u32) -> bool {
        let Some(part) = adk_core::media::part_of(&self.pres, index, id) else { return false };
        let Some(bytes) = self.pres.package.get(&part).map(<[u8]>::to_vec) else { return false };
        let name = part.rsplit('/').next().unwrap_or("media.mp4").to_string();
        // A page cannot start the system's player, so the browser build hands
        // the file over as a download for the person to play.
        #[cfg(target_family = "wasm")]
        return alterion_shell::web::download(&name, "application/octet-stream", &bytes).is_ok();
        #[cfg_attr(target_family = "wasm", allow(unreachable_code))]
        let dir = std::env::temp_dir().join("alterion-open-deck-media");
        let path = dir.join(name);
        if alterion_fs::create_dir_all(&dir).and_then(|_| alterion_fs::write(&path, bytes)).is_err() {
            return false;
        }
        let opener = if cfg!(target_os = "macos") {
            std::process::Command::new("open").arg(&path).spawn()
        } else if cfg!(target_os = "windows") {
            std::process::Command::new("cmd").args(["/C", "start", ""]).arg(&path).spawn()
        } else {
            std::process::Command::new("xdg-open").arg(&path).spawn()
        };
        opener.is_ok()
    }

    /// Insert > SmartArt: a list, process or cycle drawn as a group of
    /// shapes in the theme's colours, each holding one item's text.
    pub fn insert_smartart(&mut self, kind: &str, items: &[&str]) {
        self.commit_typing();
        let (sw, sh) = (self.pres.slide_size.cx.0, self.pres.slide_size.cy.0);
        let area = self.centred(sw * 7 / 10, sh / 2);
        let n = items.len().max(1) as i64;
        let index = self.slide;
        let kind = kind.to_string();
        let items: Vec<String> = items.iter().map(|s| s.to_string()).collect();
        let mut made = Vec::new();
        self.change("Insert SmartArt", |p| {
            let Some(s) = p.slide_mut(index) else { return };
            let (x0, y0, w, h) = (area.off.x.0, area.off.y.0, area.ext.cx.0, area.ext.cy.0);
            for (i, item) in items.iter().enumerate() {
                let i64i = i as i64;
                let (preset, xfrm) = match kind.as_str() {
                    "process" => {
                        let cw = w / (n * 4 / 3).max(1);
                        let gap = if n > 1 { (w - cw * n) / (n - 1) } else { 0 };
                        ("homePlate", Xfrm::new(x0 + i64i * (cw + gap), y0 + h / 4, cw, h / 2))
                    }
                    "cycle" => {
                        let r = (w.min(h) as f64) / 2.0 - (h / 6) as f64;
                        let a = std::f64::consts::TAU * i as f64 / n as f64 - std::f64::consts::FRAC_PI_2;
                        let (cx, cy) = (x0 as f64 + w as f64 / 2.0 + r * a.cos(), y0 as f64 + h as f64 / 2.0 + r * a.sin());
                        let d = h / 3;
                        ("ellipse", Xfrm::new(cx as i64 - d / 2, cy as i64 - d / 2, d, d))
                    }
                    _ => {
                        let rh = h / n;
                        ("roundRect", Xfrm::new(x0, y0 + i64i * rh, w, rh * 9 / 10))
                    }
                };
                let id = s.next_shape_id();
                let mut shape = adk_core::shape::new_preset(id, preset, "SmartArt Item", xfrm);
                if let Shape::Sp(sp) = &mut shape {
                    if let Some(style) = sp.style.as_mut() {
                        let accent = adk_core::theme::Colour::scheme(&format!("accent{}", i % 6 + 1));
                        style.fill.colour = Some(accent.clone());
                        style.line.colour = Some(adk_core::theme::Colour::scheme("lt1"));
                    }
                    if let Some(body) = sp.text.as_mut() {
                        body.paragraphs[0].runs.push(adk_core::text::Run::Text { props: Default::default(), text: item.clone() });
                    }
                }
                s.tree.push(shape);
                made.push(id);
            }
        });
        self.selected = made;
    }

    /// Insert a picture from a file, at its own proportions and no larger
    /// than most of the slide.
    pub fn insert_picture(&mut self, path: &Path) {
        let bytes = match alterion_fs::read(path) {
            Ok(bytes) => bytes,
            Err(why) => {
                self.dialog = Some(Dialog::Message { title: "Could not insert the picture".into(), body: why.to_string() });
                return;
            }
        };
        let ext = path.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
        self.insert_picture_bytes(bytes, &ext, &path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default());
    }

    pub fn insert_picture_bytes(&mut self, bytes: Vec<u8>, ext: &str, name: &str) {
        self.commit_typing();
        let Some((pw, ph)) = edit::image_size(&bytes) else {
            self.dialog = Some(Dialog::Message {
                title: "Not a picture this can read".into(),
                body: "Pictures can be PNG, JPEG or GIF files.".into(),
            });
            return;
        };
        let (sw, sh) = (self.pres.slide_size.cx.0 as f64, self.pres.slide_size.cy.0 as f64);
        // At 96 pixels to the inch, shrunk to fit three quarters of the slide.
        let (mut w, mut h) = (f64::from(pw) * 9525.0, f64::from(ph) * 9525.0);
        let fit = (sw * 0.75 / w).min(sh * 0.75 / h).min(1.0);
        w *= fit;
        h *= fit;
        let xfrm = self.centred(w as i64, h as i64);
        let index = self.slide;
        let mut made = None;
        let (bytes, ext, name) = (bytes, ext.to_string(), name.to_string());
        self.change("Insert Picture", |p| made = edit::add_picture(p, index, bytes, &ext, xfrm, &name));
        if let Some(id) = made {
            self.selected = vec![id];
        }
    }

    // ---- shapes ---------------------------------------------------------------------

    pub fn delete_selected(&mut self) {
        if self.selected.is_empty() {
            return;
        }
        let (index, ids) = (self.slide, std::mem::take(&mut self.selected));
        self.editing = None;
        self.change("Delete", |p| {
            if let Some(s) = p.slide_mut(index) {
                s.tree.retain(|shape| !shape.id().is_some_and(|id| ids.contains(&id)));
            }
        });
    }

    /// Move the selection by `dx`, `dy` EMU.
    pub fn nudge(&mut self, dx: i64, dy: i64) {
        self.change_selected("Move", |shape| {
            if let Some(Some(x)) = shape.xfrm_mut() {
                x.off.x.0 += dx;
                x.off.y.0 += dy;
            }
        });
    }

    /// Set a shape's box while it is being dragged. The step was recorded
    /// when the drag began.
    pub fn set_xfrm_live(&mut self, id: u32, xfrm: Xfrm) {
        let index = self.slide;
        if let Some(shape) = self.pres.slide_mut(index).and_then(|s| s.shape_mut(id))
            && let Some(x) = shape.xfrm_mut()
        {
            *x = Some(xfrm);
            self.generation += 1;
        }
    }

    pub fn duplicate_selected(&mut self) {
        self.copy_selected();
        self.paste_shapes(457_200 / 2);
    }

    pub fn reorder(&mut self, order: Order) {
        let (index, ids) = (self.slide, self.selected.clone());
        self.change("Arrange", |p| {
            if let Some(s) = p.slide_mut(index) {
                let ids: Vec<u32> = if matches!(order, Order::Front | Order::Forward) { ids.clone() } else { ids.iter().rev().copied().collect() };
                for id in ids {
                    edit::reorder(&mut s.tree, id, order);
                }
            }
        });
    }

    /// Line the selection up: with one shape, against the slide; with more,
    /// against the box around them all.
    pub fn align(&mut self, how: AlignTo) {
        let boxes: Vec<Xfrm> = self.selected_shapes().iter().filter_map(|s| s.xfrm().copied()).collect();
        if boxes.is_empty() {
            return;
        }
        let (l, t, r, b) = if boxes.len() == 1 {
            (0, 0, self.pres.slide_size.cx.0, self.pres.slide_size.cy.0)
        } else {
            (
                boxes.iter().map(|x| x.off.x.0).min().unwrap_or(0),
                boxes.iter().map(|x| x.off.y.0).min().unwrap_or(0),
                boxes.iter().map(|x| x.off.x.0 + x.ext.cx.0).max().unwrap_or(0),
                boxes.iter().map(|x| x.off.y.0 + x.ext.cy.0).max().unwrap_or(0),
            )
        };
        self.change_selected("Align", |shape| {
            if let Some(Some(x)) = shape.xfrm_mut() {
                match how {
                    AlignTo::Left => x.off.x.0 = l,
                    AlignTo::Centre => x.off.x.0 = (l + r - x.ext.cx.0) / 2,
                    AlignTo::Right => x.off.x.0 = r - x.ext.cx.0,
                    AlignTo::Top => x.off.y.0 = t,
                    AlignTo::Middle => x.off.y.0 = (t + b - x.ext.cy.0) / 2,
                    AlignTo::Bottom => x.off.y.0 = b - x.ext.cy.0,
                }
            }
        });
    }

    /// Space three or more shapes evenly, across or down.
    pub fn distribute(&mut self, across: bool) {
        let mut items: Vec<(u32, Xfrm)> =
            self.selected.iter().filter_map(|id| self.current()?.shape(*id)?.xfrm().map(|x| (*id, *x))).collect();
        if items.len() < 3 {
            self.note("Select three or more shapes to distribute");
            return;
        }
        let key = |x: &Xfrm| if across { x.off.x.0 } else { x.off.y.0 };
        let size = |x: &Xfrm| if across { x.ext.cx.0 } else { x.ext.cy.0 };
        items.sort_by_key(|(_, x)| key(x));
        let first = key(&items[0].1);
        let last = items.last().map(|(_, x)| key(x) + size(x)).unwrap_or(first);
        let total: i64 = items.iter().map(|(_, x)| size(x)).sum();
        let gap = (last - first - total) / (items.len() as i64 - 1);
        let mut at = first;
        let mut targets = Vec::new();
        for (id, x) in &items {
            targets.push((*id, at));
            at += size(x) + gap;
        }
        let index = self.slide;
        self.change("Distribute", |p| {
            if let Some(s) = p.slide_mut(index) {
                for (id, at) in &targets {
                    if let Some(Some(x)) = s.shape_mut(*id).and_then(Shape::xfrm_mut) {
                        if across {
                            x.off.x.0 = *at;
                        } else {
                            x.off.y.0 = *at;
                        }
                    }
                }
            }
        });
    }

    pub fn rotate(&mut self, degrees: i32) {
        self.change_selected("Rotate", |shape| {
            if let Some(Some(x)) = shape.xfrm_mut() {
                x.rot.0 = (x.rot.0 + degrees * 60_000).rem_euclid(21_600_000);
            }
        });
    }

    pub fn flip(&mut self, horizontal: bool) {
        self.change_selected("Flip", |shape| {
            if let Some(Some(x)) = shape.xfrm_mut() {
                if horizontal {
                    x.flip_h = !x.flip_h;
                } else {
                    x.flip_v = !x.flip_v;
                }
            }
        });
    }

    pub fn group(&mut self) {
        if self.selected.len() < 2 {
            self.note("Select two or more shapes to group");
            return;
        }
        let (index, ids) = (self.slide, self.selected.clone());
        let next = self.current().map(|s| s.next_shape_id()).unwrap_or(2);
        let mut made = None;
        self.change("Group", |p| {
            if let Some(s) = p.slide_mut(index) {
                made = edit::group(&mut s.tree, &ids, next);
            }
        });
        if let Some(id) = made {
            self.selected = vec![id];
        }
    }

    pub fn ungroup(&mut self) {
        let groups: Vec<u32> =
            self.selected_shapes().iter().filter(|s| matches!(s, Shape::Group(_))).filter_map(|s| s.id()).collect();
        if groups.is_empty() {
            return;
        }
        let index = self.slide;
        let mut freed = Vec::new();
        self.change("Ungroup", |p| {
            if let Some(s) = p.slide_mut(index) {
                for g in &groups {
                    freed.extend(edit::ungroup(&mut s.tree, *g));
                }
            }
        });
        self.selected = freed;
    }

    pub fn set_fill(&mut self, colour: Option<u32>) {
        self.change_selected("Shape Fill", |shape| {
            let fill = Some(colour.map_or(Fill::None, |c| Fill::Solid(Colour::srgb(c))));
            match shape {
                Shape::Sp(sp) | Shape::Connector(sp) => sp.props.fill = fill,
                Shape::Pic(pic) => pic.props.fill = fill,
                _ => {}
            }
        });
    }

    pub fn set_outline(&mut self, colour: Option<u32>, width_pt: Option<f64>) {
        self.change_selected("Shape Outline", |shape| {
            let props = match shape {
                Shape::Sp(sp) | Shape::Connector(sp) => &mut sp.props,
                Shape::Pic(pic) => &mut pic.props,
                _ => return,
            };
            let line = props.line.get_or_insert_with(Line::default);
            line.xml = None;
            line.fill = Some(colour.map_or(Fill::None, |c| Fill::Solid(Colour::srgb(c))));
            if let Some(w) = width_pt {
                line.width = Some(Emu((w * EMU_PER_PT) as i64));
            } else if colour.is_some() && line.width.is_none() {
                line.width = Some(Emu(12_700));
            }
        });
    }

    pub fn set_outline_width(&mut self, width_pt: f64) {
        self.change_selected("Shape Outline", |shape| {
            let props = match shape {
                Shape::Sp(sp) | Shape::Connector(sp) => &mut sp.props,
                Shape::Pic(pic) => &mut pic.props,
                _ => return,
            };
            let line = props.line.get_or_insert_with(Line::default);
            line.width = Some(Emu((width_pt * EMU_PER_PT) as i64));
        });
    }

    /// Change the selected shapes' preset, as Edit Shape does.
    pub fn change_geometry(&mut self, preset: &str) {
        let preset = preset.to_string();
        self.change_selected("Change Shape", |shape| {
            if let Shape::Sp(sp) = shape {
                sp.props.geometry = Some(Geometry::preset(&preset));
            }
        });
    }

    pub fn set_alt_text(&mut self, text: &str) {
        let text = text.to_string();
        self.change_selected("Alt Text", |shape| {
            if let Some(nv) = shape.nv_mut() {
                nv.descr = (!text.is_empty()).then(|| text.clone());
            }
        });
    }

    // ---- text ---------------------------------------------------------------------

    /// Start typing into a shape: the caret at `at`, or after the text.
    pub fn start_typing(&mut self, id: u32, at: Option<usize>) {
        let index = self.slide;
        let Some(shape) = self.pres.slide(index).and_then(|s| s.shape(id)) else { return };
        if !matches!(shape, Shape::Sp(_)) {
            return;
        }
        let len = shape.text().map(typing::len).unwrap_or(0);
        let at = at.unwrap_or(len).min(len);
        self.begin("Typing");
        self.selected = vec![id];
        self.editing = Some(TextEdit { shape: id, caret: at, anchor: at, look: None, goal_x: None });
    }

    /// The shape being typed in while it has no text yet: the editor draws
    /// it without its prompt.
    pub fn blank_typing(&self) -> Option<u32> {
        let id = self.editing.as_ref()?.shape;
        self.current()?.shape(id)?.text().is_none_or(TextBody::is_blank).then_some(id)
    }

    /// Stop typing. An empty text box goes, as in PowerPoint.
    pub fn commit_typing(&mut self) {
        let Some(e) = self.editing.take() else { return };
        let index = self.slide;
        let empty_box = self
            .pres
            .slide(index)
            .and_then(|s| s.shape(e.shape))
            .is_some_and(|s| s.nv().is_some_and(|nv| nv.text_box) && s.text().is_none_or(TextBody::is_blank));
        if empty_box && let Some(s) = self.pres.slide_mut(index) {
            s.tree.retain(|shape| shape.id() != Some(e.shape));
            self.selected.retain(|id| *id != e.shape);
            self.generation += 1;
        }
    }

    /// The body being typed into.
    fn typing_body(&mut self) -> Option<(&mut TextBody, &mut TextEdit)> {
        let e = self.editing.as_mut()?;
        let shape = self.pres.slide_mut(self.slide)?.shape_mut(e.shape)?;
        Some((shape.text_or_new()?, e))
    }

    /// Type text at the caret, over the selection.
    pub fn type_text(&mut self, text: &str) {
        let Some((body, e)) = self.typing_body() else { return };
        let (a, b) = e.range();
        typing::delete(body, a, b);
        let look = e.look.take();
        e.caret = typing::insert_styled(body, a, text, look.as_ref());
        e.anchor = e.caret;
        e.goal_x = None;
        self.generation += 1;
        self.grow_to_fit();
    }

    /// Backspace or Delete: the selection, or one character (a word with
    /// Ctrl) before or after the caret.
    pub fn delete_text(&mut self, forward: bool, word: bool) {
        let Some((body, e)) = self.typing_body() else { return };
        let (a, b) = if e.has_selection() {
            e.range()
        } else if forward {
            let len = typing::len(body);
            let to = if word { typing::word_right(body, e.caret) } else { (e.caret + 1).min(len) };
            (e.caret, to)
        } else {
            let from = if word { typing::word_left(body, e.caret) } else { e.caret.saturating_sub(1) };
            (from, e.caret)
        };
        if a == b {
            return;
        }
        typing::delete(body, a, b);
        e.caret = a;
        e.anchor = a;
        e.goal_x = None;
        self.generation += 1;
        self.grow_to_fit();
    }

    /// Move the caret, extending the selection with Shift.
    pub fn move_caret(&mut self, to: usize, extend: bool) {
        let Some((body, e)) = self.typing_body() else { return };
        let to = to.min(typing::len(body));
        e.caret = to;
        if !extend {
            e.anchor = to;
        }
        e.look = None;
    }

    /// The selected text, or `None` with nothing selected.
    pub fn selected_text(&self) -> Option<String> {
        let e = self.editing.as_ref()?;
        if !e.has_selection() {
            return None;
        }
        let body = self.current()?.shape(e.shape)?.text()?;
        let (a, b) = e.range();
        Some(typing::slice(body, a, b).replace('\u{b}', "\n"))
    }

    /// A text box with Resize Shape to Fit Text grows and shrinks to its
    /// text's height.
    fn grow_to_fit(&mut self) {
        let Some(e) = &self.editing else { return };
        let id = e.shape;
        let index = self.slide;
        let resize = self
            .current()
            .and_then(|s| s.shape(id))
            .and_then(Shape::text)
            .is_some_and(|b| matches!(b.body.autofit, Some(adk_core::text::Autofit::Resize)));
        if !resize {
            return;
        }
        let Some((laid, _, _)) = adk_render::svg::shape_text(&self.pres, index, id) else { return };
        let insets = self
            .current()
            .and_then(|s| s.shape(id))
            .and_then(Shape::text)
            .map(|b| b.body.insets[1].map_or(45_720, |e| e.0) + b.body.insets[3].map_or(45_720, |e| e.0))
            .unwrap_or(91_440);
        let height = laid.height as i64 + insets;
        if let Some(Some(x)) = self.pres.slide_mut(index).and_then(|s| s.shape_mut(id)).and_then(Shape::xfrm_mut) {
            x.ext.cy.0 = height.max(1);
        }
    }

    /// Change the look of text: the selection while typing (or the look of
    /// what is typed next, with nothing selected), else every selected
    /// shape's whole text.
    pub fn restyle(&mut self, label: &str, change: impl Fn(&mut RunProps)) {
        if let Some(e) = &self.editing {
            if e.has_selection() {
                let (a, b) = e.range();
                if let Some((body, _)) = self.typing_body() {
                    typing::restyle(body, a, b, &change);
                    self.generation += 1;
                }
            } else {
                let at = e.caret;
                let base = self.current().and_then(|s| s.shape(e.shape)).and_then(Shape::text).map(|b| typing::props_at_position(b, at));
                if let Some(e) = self.editing.as_mut() {
                    let mut look = e.look.clone().or(base).unwrap_or_default();
                    change(&mut look);
                    e.look = Some(look);
                }
            }
            return;
        }
        self.change_selected(label, |shape| {
            if let Some(body) = shape.text_mut() {
                body.restyle(&change);
            }
        });
    }

    /// Change paragraph properties: the paragraphs the caret or selection is
    /// in while typing, else every paragraph of the selected shapes.
    pub fn reparagraph(&mut self, label: &str, change: impl Fn(&mut adk_core::text::ParaProps)) {
        if let Some(e) = self.editing.clone() {
            if let Some((body, _)) = self.typing_body() {
                for i in typing::paragraphs_of(body, e.caret, e.anchor) {
                    if let Some(p) = body.paragraphs.get_mut(i) {
                        change(&mut p.props);
                    }
                }
                self.generation += 1;
            }
            return;
        }
        self.change_selected(label, |shape| {
            if let Some(body) = shape.text_mut() {
                body.reparagraph(&change);
            }
        });
    }

    /// The look of the text the ribbon reflects: at the caret while typing,
    /// else the first selected shape's first run. Resolved through the
    /// renderer, so inherited sizes and fonts show as they draw.
    pub fn text_look(&self) -> TextLook {
        let mut look = TextLook::default();
        let Some(id) = self.editing.as_ref().map(|e| e.shape).or_else(|| self.selected.first().copied()) else {
            return look;
        };
        if let Some((family, pt, bold, italic, underline)) = adk_render::svg::shape_font(&self.pres, self.slide, id) {
            look = TextLook { family, points: pt, bold, italic, underline, ..look };
        }
        let Some(shape) = self.current().and_then(|s| s.shape(id)) else { return look };
        let Some(body) = shape.text() else { return look };
        let props = match &self.editing {
            Some(e) => e.look.clone().unwrap_or_else(|| typing::props_at_position(body, e.caret.max(e.anchor.min(e.caret) + 1).min(e.caret.max(e.anchor)))),
            None => body.paragraphs.first().map(|p| p.first_props()).unwrap_or_default(),
        };
        if let Some(b) = props.bold {
            look.bold = b;
        }
        if let Some(i) = props.italic {
            look.italic = i;
        }
        if let Some(u) = &props.underline {
            look.underline = u != "none";
        }
        if let Some(s) = &props.strike {
            look.strike = s != "noStrike";
        }
        if let Some(size) = props.size {
            look.points = f64::from(size.0) / 100.0;
        }
        look.shadow = props.shadow();
        look.spacing = props.char_spacing().unwrap_or(0);
        if let Some(face) = &props.latin
            && !face.starts_with('+')
        {
            look.family = face.clone();
        }
        let para = match &self.editing {
            Some(e) => body.paragraphs.get(typing::locate(body, e.caret).0),
            None => body.paragraphs.first(),
        };
        if let Some(p) = para {
            look.align = p.props.align;
            look.bullet = p.props.bullet();
        }
        look
    }

    pub fn set_font(&mut self, family: &str) {
        let family = family.to_string();
        self.recent_fonts.retain(|f| *f != family);
        self.recent_fonts.insert(0, family.clone());
        self.recent_fonts.truncate(8);
        self.restyle("Font", move |p| p.latin = Some(family.clone()));
    }

    pub fn set_size(&mut self, points: f64) {
        let h = Hpt((points * 100.0).round() as i32);
        self.restyle("Font Size", move |p| p.size = Some(h));
    }

    /// Grow or shrink through the size list, as Ctrl+] and Ctrl+[ do.
    pub fn step_size(&mut self, up: bool) {
        let now = self.text_look().points;
        let sizes: Vec<f64> = crate::ribbon::FONT_SIZES.iter().filter_map(|s| s.parse().ok()).collect();
        let next = if up {
            sizes.iter().copied().find(|s| *s > now + 0.01).unwrap_or(now + 12.0)
        } else {
            sizes.iter().rev().copied().find(|s| *s < now - 0.01).unwrap_or((now - 1.0).max(1.0))
        };
        self.set_size(next);
    }

    pub fn toggle_bold(&mut self) {
        let on = !self.text_look().bold;
        self.restyle("Bold", move |p| p.bold = Some(on));
    }

    pub fn toggle_italic(&mut self) {
        let on = !self.text_look().italic;
        self.restyle("Italic", move |p| p.italic = Some(on));
    }

    pub fn toggle_underline(&mut self) {
        let on = !self.text_look().underline;
        self.restyle("Underline", move |p| p.underline = Some(if on { "sng" } else { "none" }.into()));
    }

    pub fn toggle_strike(&mut self) {
        let on = !self.text_look().strike;
        self.restyle("Strikethrough", move |p| p.strike = Some(if on { "sngStrike" } else { "noStrike" }.into()));
    }

    pub fn set_text_colour(&mut self, colour: Option<u32>) {
        self.restyle("Font Colour", move |p| p.colour = colour.map(Colour::srgb));
    }

    /// Character spacing, hundredths of a point (0 is normal).
    pub fn set_char_spacing(&mut self, spc: i32) {
        self.restyle("Character Spacing", move |p| p.set_char_spacing(Some(spc)));
    }

    pub fn toggle_shadow(&mut self) {
        let on = !self.text_look().shadow;
        self.restyle("Text Shadow", move |p| p.set_shadow(on));
    }

    pub fn set_highlight(&mut self, colour: Option<u32>) {
        self.restyle("Text Highlight Colour", move |p| p.set_highlight(colour.map(Colour::srgb)));
    }

    /// Change Case: the selection while typing, else every character of the
    /// selected shapes.
    pub fn change_case(&mut self, case: typing::Case) {
        if let Some(e) = self.editing.clone() {
            let (a, b) = if e.has_selection() {
                e.range()
            } else {
                self.current().and_then(|s| s.shape(e.shape)).and_then(Shape::text).map_or((e.caret, e.caret), |body| typing::word_at(body, e.caret))
            };
            self.begin("Change Case");
            if let Some((body, _)) = self.typing_body() {
                typing::change_case(body, a, b, case);
                self.generation += 1;
            }
            return;
        }
        self.change_selected("Change Case", move |shape| {
            if let Some(body) = shape.text_mut() {
                let n = typing::len(body);
                typing::change_case(body, 0, n, case);
            }
        });
    }

    pub fn clear_formatting(&mut self) {
        self.restyle("Clear Formatting", |p| *p = RunProps { xml: p.xml.take().map(strip_look), ..RunProps::default() });
    }

    pub fn align_text(&mut self, how: Align) {
        self.reparagraph("Align", move |p| p.align = Some(how));
    }

    pub fn set_bullets(&mut self, bullet: BulletChoice) {
        self.reparagraph("Bullets", move |p| p.set_bullet(&bullet));
    }

    pub fn step_level(&mut self, by: i8) {
        self.reparagraph("Indent", move |p| p.step_level(by));
    }

    pub fn set_line_spacing(&mut self, multiple: f64) {
        self.reparagraph("Line Spacing", move |p| p.set_line_spacing(multiple));
    }

    /// Columns: the text of the selected shapes in `n` columns, a quarter
    /// inch apart.
    pub fn set_columns(&mut self, n: u8) {
        self.change_selected("Columns", move |shape| {
            if let Some(body) = shape.text_or_new() {
                let e = body.body.xml.get_or_insert_with(|| adk_core::xml::Element::new("a:bodyPr"));
                e.put_attr("numCol", (n > 1).then(|| n.to_string()));
                e.put_attr("spcCol", (n > 1).then(|| "228600".to_string()));
            }
        });
    }

    /// Text Direction: `horz`, `vert` (turned 90 degrees) or `vert270`.
    pub fn set_text_direction(&mut self, vert: &str) {
        let vert = (vert != "horz").then(|| vert.to_string());
        self.change_selected("Text Direction", move |shape| {
            if let Some(body) = shape.text_or_new() {
                body.body.vertical.clone_from(&vert);
            }
        });
    }

    pub fn set_anchor(&mut self, anchor: adk_core::text::Anchor) {
        self.change_selected("Align Text", move |shape| {
            if let Some(body) = shape.text_or_new() {
                body.body.anchor = Some(anchor);
            }
        });
    }

    // ---- links -------------------------------------------------------------------

    /// Link the selected shapes' text (or the text being typed in) to an
    /// address; an empty one takes the link off.
    pub fn set_link(&mut self, target: &str) {
        let index = self.slide;
        let target = target.trim().to_string();
        let ids: Vec<u32> = match &self.editing {
            Some(e) => vec![e.shape],
            None => self.selected.clone(),
        };
        if ids.is_empty() {
            self.note("Select a shape or some text to link");
            return;
        }
        let range = self.editing.as_ref().filter(|e| e.has_selection()).map(|e| e.range());
        self.change("Link", |p| {
            let rel = if target.is_empty() { None } else { edit::add_link(p, index, &target) };
            if let Some(s) = p.slide_mut(index) {
                for id in &ids {
                    if let Some(body) = s.shape_mut(*id).and_then(Shape::text_mut) {
                        match range {
                            Some((a, b)) => typing::restyle(body, a, b, &|props| link_props(props, rel.as_deref())),
                            None => edit::set_body_link(body, rel.as_deref()),
                        }
                    }
                }
            }
        });
    }

    pub fn current_link(&self) -> String {
        let id = self.editing.as_ref().map(|e| e.shape).or_else(|| self.selected.first().copied());
        id.and_then(|id| self.current()?.shape(id)?.text().and_then(|b| edit::body_link(&self.pres, self.slide, b)))
            .unwrap_or_default()
    }

    // ---- table cells ---------------------------------------------------------------

    /// The text of a table cell, and the cell's box on the slide (EMU).
    pub fn table_cell(&self, id: u32, row: usize, col: usize) -> Option<(String, Xfrm)> {
        let Shape::Frame(frame) = self.current()?.shape(id)? else { return None };
        let table = frame.table.as_ref()?;
        let x = frame.xfrm?;
        if row >= table.rows.len() || col >= table.columns.len() {
            return None;
        }
        let left: i64 = table.columns[..col].iter().map(|c| c.0).sum();
        let top: i64 = table.rows[..row].iter().map(|r| r.0).sum();
        let text = edit::table_text(frame).get(row).and_then(|r| r.get(col)).cloned().unwrap_or_default();
        Some((text, Xfrm::new(x.off.x.0 + left, x.off.y.0 + top, table.columns[col].0, table.rows[row].0)))
    }

    /// Which cell of a table a point on the slide falls in.
    pub fn table_cell_at(&self, id: u32, px: f64, py: f64) -> Option<(usize, usize)> {
        let Shape::Frame(frame) = self.current()?.shape(id)? else { return None };
        let table = frame.table.as_ref()?;
        let x = frame.xfrm?;
        let find = |start: i64, sizes: &[adk_core::units::Emu], at: f64| {
            let mut edge = start as f64;
            for (i, size) in sizes.iter().enumerate() {
                edge += size.0 as f64;
                if at < edge {
                    return Some(i);
                }
            }
            sizes.len().checked_sub(1)
        };
        Some((find(x.off.y.0, &table.rows, py)?, find(x.off.x.0, &table.columns, px)?))
    }

    /// Set a table cell's text, as one step.
    pub fn set_cell_text(&mut self, id: u32, row: usize, col: usize, text: &str) {
        if self.table_cell(id, row, col).is_some_and(|(old, _)| old == text) {
            return;
        }
        let index = self.slide;
        self.change("Typing", |p| {
            if let Some(Shape::Frame(frame)) = p.slide_mut(index).and_then(|s| s.shape_mut(id)) {
                edit::set_table_cell(frame, row, col, text);
            }
        });
    }

    /// Insert a row (above or below) or a column (left or right) beside the
    /// focused cell, or take its row or column away.
    pub fn table_change(&mut self, row: bool, insert: bool, after: bool) {
        let Some((id, r, c)) = self.table_focus else { return };
        let index = self.slide;
        let at = if row { r } else { c } + usize::from(insert && after);
        let label = match (insert, row) {
            (true, true) => "Insert Row",
            (true, false) => "Insert Column",
            (false, true) => "Delete Row",
            (false, false) => "Delete Column",
        };
        self.change(label, |p| {
            if let Some(Shape::Frame(frame)) = p.slide_mut(index).and_then(|s| s.shape_mut(id)) {
                if insert {
                    edit::table_insert(frame, row, at);
                } else {
                    edit::table_delete(frame, row, at);
                }
            }
        });
        self.table_focus = None;
    }

    /// The table's size in rows and columns.
    pub fn table_size(&self, id: u32) -> Option<(usize, usize)> {
        let Shape::Frame(frame) = self.current()?.shape(id)? else { return None };
        frame.table.as_ref().map(|t| (t.rows.len(), t.columns.len()))
    }

    // ---- clipboard -------------------------------------------------------------------

    /// Take the selected shapes for a paste.
    pub fn copy_selected(&mut self) -> Option<String> {
        let slide = self.current()?;
        let shapes: Vec<Shape> = self.selected.iter().filter_map(|id| slide.shape(*id).cloned()).collect();
        if shapes.is_empty() {
            return None;
        }
        let mut pictures = Vec::new();
        for shape in &shapes {
            collect_pictures(shape, &mut |rel| {
                if let Some(r) = slide.rels.get(rel) {
                    pictures.push((rel.to_string(), adk_core::pptx::package::resolve(&slide.part, &r.target)));
                }
            });
        }
        let text = shapes.iter().filter_map(Shape::text).map(TextBody::plain_text).collect::<Vec<_>>().join("\n");
        let text = if text.trim().is_empty() { format!("[{} shape{}]", shapes.len(), if shapes.len() == 1 { "" } else { "s" }) } else { text };
        self.clip = Some(Clip { shapes, pictures, text: text.clone() });
        Some(text)
    }

    /// Put the copied shapes on the current slide, `offset` EMU down and
    /// right of where they were, with new ids.
    pub fn paste_shapes(&mut self, offset: i64) {
        let Some(clip) = self.clip.clone() else { return };
        self.commit_typing();
        let index = self.slide;
        let mut new_ids = Vec::new();
        self.change("Paste", |p| {
            let Some(s) = p.slide_mut(index) else { return };
            let mut next = s.next_shape_id();
            // The pictures' parts get a relationship on this slide.
            let mut rels: Vec<(String, String)> = Vec::new();
            for (old, part) in &clip.pictures {
                let target = adk_core::pptx::package::relative_target(&s.part, part);
                let id = s.rels.add(adk_core::pptx::package::rel_type::IMAGE, target);
                rels.push((old.clone(), id));
            }
            for shape in &clip.shapes {
                let mut copy = shape.clone();
                renumber(&mut copy, &mut next);
                repoint_pictures(&mut copy, &rels);
                if let Some(Some(x)) = copy.xfrm_mut() {
                    x.off.x.0 += offset;
                    x.off.y.0 += offset;
                }
                // A placeholder pasted is a shape of its own.
                if let Some(nv) = copy.nv_mut()
                    && nv.placeholder.is_some()
                {
                    nv.placeholder = None;
                }
                new_ids.extend(copy.id());
                s.tree.push(copy);
            }
        });
        self.selected = new_ids;
    }

    /// Paste Special: the copied shapes as one picture, where they were.
    pub fn paste_as_picture(&mut self) {
        if self.clip.is_none() {
            self.note("Copy some shapes first");
            return;
        }
        self.paste_shapes(0);
        let ids = self.selected.clone();
        let drawn = adk_render::svg::shapes(&self.pres, self.slide, &ids, 192.0)
            .and_then(|(svg, at)| adk_render::raster::draw(&svg).ok().and_then(|p| p.png().ok()).map(|png| (png, at)));
        self.undo();
        let Some((png, (x, y, w, h))) = drawn else {
            self.note("Those shapes could not be drawn as a picture");
            return;
        };
        let index = self.slide;
        let mut new_id = None;
        let xfrm = Xfrm::new(x, y, w, h);
        self.change("Paste as Picture", |p| new_id = edit::add_picture(p, index, png, "png", xfrm, "Picture"));
        if let Some(id) = new_id {
            self.selected = vec![id];
        }
    }

    /// Paste Special: only the copied text, taking the look of where it goes.
    pub fn paste_text_only(&mut self) {
        match self.clip.as_ref().map(|c| c.text.clone()) {
            Some(text) => self.paste_text(&text),
            None => self.note("Copy some text first"),
        }
    }

    /// Put plain text from outside on the slide: into the text being typed,
    /// or as a new text box.
    pub fn paste_text(&mut self, text: &str) {
        if self.editing.is_some() {
            self.type_text(text);
            return;
        }
        let xfrm = self.centred(5_486_400, 914_400);
        let text = text.to_string();
        self.insert("Paste", move |id| {
            let mut shape = new_text_box(id, xfrm);
            if let Some(body) = shape.text_or_new() {
                body.set_plain_text(&text);
            }
            shape
        });
    }

    // ---- find and replace ------------------------------------------------------------

    /// Find the next match after the last one, going to its slide and
    /// selecting it.
    pub fn find_next(&mut self) -> bool {
        self.commit_typing();
        let found = edit::find_all(&self.pres, &self.find.needle, self.find.match_case, self.find.whole_words);
        if found.is_empty() {
            self.find.message = Some(format!("\"{}\" was not found.", self.find.needle));
            self.find.last = None;
            return false;
        }
        let next = match self.find.last {
            Some(last) => found.iter().position(|f| *f == last).map_or(0, |i| (i + 1) % found.len()),
            None => found.iter().position(|f| f.slide >= self.slide).unwrap_or(0),
        };
        let f = found[next];
        self.find.last = Some(f);
        self.find.message = Some(format!("Match {} of {}", next + 1, found.len()));
        self.slide = f.slide;
        self.selected = vec![f.shape];
        if let Some(body) = self.current().and_then(|s| s.shape(f.shape)).and_then(Shape::text) {
            let a = typing::position(body, f.paragraph, f.start);
            let b = typing::position(body, f.paragraph, f.end);
            self.editing = Some(TextEdit { shape: f.shape, caret: b, anchor: a, look: None, goal_x: None });
        }
        true
    }

    /// Replace the match that is selected, then find the next.
    pub fn replace_one(&mut self) {
        if let Some(f) = self.find.last {
            let with = self.find.replacement.clone();
            self.editing = None;
            self.change("Replace", |p| {
                if let Some(body) = p.slide_mut(f.slide).and_then(|s| s.shape_mut(f.shape)).and_then(Shape::text_mut) {
                    edit::replace_in(body, f.paragraph, f.start, f.end, &with);
                }
            });
            self.find.last = None;
        }
        self.find_next();
    }

    pub fn replace_all(&mut self) {
        self.commit_typing();
        self.editing = None;
        let (needle, with, case, whole) =
            (self.find.needle.clone(), self.find.replacement.clone(), self.find.match_case, self.find.whole_words);
        let mut count = 0;
        self.change("Replace All", |p| count = edit::replace_all(p, &needle, &with, case, whole));
        self.find.last = None;
        self.find.message = Some(match count {
            0 => format!("\"{needle}\" was not found."),
            1 => "Replaced one match.".into(),
            n => format!("Replaced {n} matches."),
        });
    }

    // ---- view ------------------------------------------------------------------------

    pub fn zoom_percent(&self) -> u16 {
        self.zoom.unwrap_or(self.fitted_zoom)
    }

    pub fn zoom_in(&mut self) {
        let now = self.zoom_percent();
        self.zoom = Some(ZOOM_STEPS.iter().copied().find(|z| *z > now).unwrap_or(*ZOOM_STEPS.last().expect("steps")));
    }

    pub fn zoom_out(&mut self) {
        let now = self.zoom_percent();
        self.zoom = Some(ZOOM_STEPS.iter().rev().copied().find(|z| *z < now).unwrap_or(ZOOM_STEPS[0]));
    }

    // ---- slide show -----------------------------------------------------------------

    /// F5 and Shift+F5. With Use Presenter View on, as PowerPoint has it,
    /// the presenter gets Presenter View and the audience the slide in a
    /// window of its own. The browser has one window, so there the slide
    /// show is the slide alone and Presenter View is asked for by name.
    pub fn start_show(&mut self, from: usize) {
        let presenter = self.prefs.use_presenter_view && cfg!(not(target_family = "wasm"));
        self.start_show_as(from, if presenter { ShowMode::Presenter } else { ShowMode::Full });
    }

    pub fn start_show_as(&mut self, from: usize, mode: ShowMode) {
        self.commit_typing();
        let from = (from..self.pres.slides.len()).find(|i| !self.pres.slides[*i].hidden).unwrap_or(from);
        if from >= self.pres.slides.len() {
            return;
        }
        self.context_menu = None;
        let now = web_time::Instant::now();
        self.show = Some(Show {
            slide: from,
            black: false,
            ended: false,
            since: now,
            from: None,
            editing_slide: self.slide,
            mode,
            started: now,
            click: 0,
            click_since: now,
            rehearsed: None,
            ink: Vec::new(),
            fired: Vec::new(),
            pointer: Pointer::Arrow,
            white: false,
            see_all: false,
            zoom: None,
            zoom_pick: false,
            ink_hidden: false,
            paused_at: None,
            paused_for: std::time::Duration::ZERO,
            swapped: false,
            audience_window: false,
            last_viewed: None,
            laser: None,
        });
    }

    /// The next or previous shown slide; past the last ends the show.
    pub fn show_step(&mut self, forward: bool) {
        let count = self.pres.slides.len();
        let end_black = self.prefs.end_with_black;
        let Some(show) = self.show.as_mut() else { return };
        if show.black || show.white {
            show.black = false;
            show.white = false;
            return;
        }
        show.clear_views();
        if show.ended {
            if forward {
                self.end_show();
            } else {
                show.ended = false;
            }
            return;
        }
        // The slide's animations take the clicks before the next slide does.
        let clicks = self.pres.slides.get(show.slide).and_then(|s| s.timing.as_ref()).map_or(0, |t| adk_core::timing::schedule(&t.sequence).1);
        if forward && show.click < clicks {
            show.click += 1;
            show.click_since = web_time::Instant::now();
            return;
        }
        if !forward && show.click > 0 {
            show.click -= 1;
            show.click_since = web_time::Instant::now() - std::time::Duration::from_secs(3600);
            return;
        }
        let leaving = (show.slide, show.since.elapsed().as_millis() as u32);
        if let Some(r) = show.rehearsed.as_mut() {
            r.push(leaving);
        }
        show.ink.clear();
        show.fired.clear();
        let mut at = show.slide as i64;
        loop {
            at += if forward { 1 } else { -1 };
            if at < 0 {
                return;
            }
            if at as usize >= count {
                if end_black {
                    show.ended = true;
                } else {
                    self.end_show();
                }
                return;
            }
            if !self.pres.slides[at as usize].hidden {
                break;
            }
        }
        show.from = Some(show.slide);
        show.last_viewed = Some(show.slide);
        show.slide = at as usize;
        show.since = web_time::Instant::now();
        show.click_since = show.since;
        // Going back lands on the slide with its animations played.
        show.click = if forward {
            0
        } else {
            self.pres.slides.get(at as usize).and_then(|s| s.timing.as_ref()).map_or(0, |t| adk_core::timing::schedule(&t.sequence).1)
        };
    }

    pub fn show_go(&mut self, index: usize) {
        if let Some(show) = self.show.as_mut()
            && index < self.pres.slides.len()
        {
            show.clear_views();
            show.black = false;
            show.white = false;
            show.ended = false;
            if index != show.slide {
                show.ink.clear();
                show.fired.clear();
                show.last_viewed = Some(show.slide);
                show.from = Some(show.slide);
            }
            show.slide = index;
            show.click = 0;
            show.since = web_time::Instant::now();
            show.click_since = show.since;
        }
    }

    /// Last Viewed: back to the slide shown before this one.
    pub fn show_last_viewed(&mut self) {
        if let Some(back) = self.show.as_ref().and_then(|s| s.last_viewed) {
            self.show_go(back);
        }
    }

    /// Presenter View on or off while the show runs: off, every window
    /// shows the slide ("Duplicate Slide Show"); on, the presenter has
    /// their own window again.
    pub fn show_presenter_view(&mut self, on: bool) {
        if let Some(show) = self.show.as_mut() {
            show.mode = if on { ShowMode::Presenter } else { ShowMode::Full };
            show.swapped = false;
            show.audience_window = false;
        }
    }

    /// Change the running show, if there is one.
    pub fn with_show(&mut self, f: impl FnOnce(&mut Show)) {
        if let Some(show) = self.show.as_mut() {
            f(show);
        }
    }

    pub fn end_show(&mut self) {
        if let Some(mut show) = self.show.take() {
            self.slide = show.editing_slide.min(self.pres.slides.len().saturating_sub(1));
            if let Some(mut times) = show.rehearsed.take() {
                if !show.ended {
                    times.push((show.slide, show.since.elapsed().as_millis() as u32));
                }
                self.keep_timings(&times);
            }
        }
    }

    /// Rehearse Timings: start the show with a clock on each slide.
    pub fn rehearse(&mut self) {
        self.start_show_as(0, ShowMode::Full);
        if let Some(show) = self.show.as_mut() {
            show.rehearsed = Some(Vec::new());
        }
    }

    /// Keep rehearsed times: each slide moves on by itself after the time it
    /// was shown for, rounded to the second.
    fn keep_timings(&mut self, times: &[(usize, u32)]) {
        let times = times.to_vec();
        self.change("Rehearse Timings", |p| {
            for (index, ms) in &times {
                if let Some(slide) = p.slide_mut(*index) {
                    let mut t = slide.transition.clone().unwrap_or(Transition { on_click: true, ..Transition::default() });
                    t.after_ms = Some((ms + 500) / 1000 * 1000);
                    slide.transition = Some(t);
                }
            }
        });
        let total: u32 = times.iter().map(|(_, ms)| ms).sum();
        self.note(format!("Timings kept: {} slides, {}:{:02} in all", times.len(), total / 60_000, total / 1000 % 60));
    }

    // ---- animations ------------------------------------------------------------------

    /// The current slide's effects, in order.
    pub fn animations(&self) -> Vec<adk_core::timing::Effect> {
        self.current().and_then(|s| s.timing.as_ref()).map(|t| t.sequence.clone()).unwrap_or_default()
    }

    fn change_animations(&mut self, label: &str, f: impl FnOnce(&mut Vec<adk_core::timing::Effect>)) {
        let index = self.slide;
        self.change(label, |p| {
            if let Some(slide) = p.slide_mut(index) {
                let mut timing = slide.timing.clone().unwrap_or_default();
                f(&mut timing.sequence);
                timing.effects = timing.sequence.len();
                slide.timing = (!timing.sequence.is_empty()).then_some(timing);
            }
        });
    }

    /// Add an effect to each selected shape, at the end of the sequence.
    pub fn add_animation(&mut self, preset: adk_core::timing::Preset) {
        let ids = self.selected.clone();
        if ids.is_empty() {
            self.note("Select a shape to animate");
            return;
        }
        self.change_animations("Add Animation", |seq| {
            for (i, id) in ids.iter().enumerate() {
                let mut e = adk_core::timing::Effect::new(*id, preset);
                if i > 0 {
                    e.start = adk_core::timing::Start::WithPrevious;
                }
                seq.push(e);
            }
        });
        self.anim_focus = Some(self.animations().len() - 1);
    }

    /// Add a motion path to each selected shape.
    pub fn add_path_animation(&mut self, kind: adk_core::timing::PathKind) {
        let ids = self.selected.clone();
        if ids.is_empty() {
            self.note("Select a shape to animate");
            return;
        }
        self.change_animations("Add Motion Path", |seq| {
            for (i, id) in ids.iter().enumerate() {
                let mut e = adk_core::timing::Effect::path(*id, kind);
                if i > 0 {
                    e.start = adk_core::timing::Start::WithPrevious;
                }
                seq.push(e);
            }
        });
        self.anim_focus = Some(self.animations().len() - 1);
    }

    /// Effect Options: Fly and Wipe's direction, or a path turned around.
    pub fn set_effect_option(&mut self, value: &str) {
        use adk_core::timing::Direction;
        if value == "reverse" {
            self.change_focused_animation("Reverse Path Direction", |e| {
                let Some(&(lx, ly)) = e.motion.last() else { return };
                e.motion = e.motion.iter().rev().map(|(x, y)| (x - lx, y - ly)).collect();
            });
        } else if let Some(d) = Direction::ALL.into_iter().find(|d| d.label() == value) {
            self.change_focused_animation("Effect Options", |e| e.direction = d);
        }
    }

    /// Trigger: play the picked effect when `shape` is clicked in the show,
    /// or put it back in the click order.
    pub fn set_animation_trigger(&mut self, shape: Option<u32>) {
        self.change_focused_animation("Animation Trigger", |e| e.trigger = shape);
    }

    /// Animation Painter: pick up the selected shape's effects; the next
    /// shape clicked gets them. Clicking it again puts them down.
    pub fn pick_up_animations(&mut self) {
        if self.anim_painter.take().is_some() {
            return;
        }
        let Some(id) = self.selected.first().copied() else { return };
        let mine: Vec<_> = self.animations().into_iter().filter(|e| e.shape == id).collect();
        if mine.is_empty() {
            self.note("The selected shape has no animations to copy");
            return;
        }
        self.anim_painter = Some(mine);
        self.note("Animation Painter: click a shape to give it these animations");
    }

    /// Animation Painter: replace `id`'s effects with the ones picked up,
    /// at the end of the order.
    pub fn paint_animations(&mut self, id: u32) {
        let Some(effects) = self.anim_painter.take() else { return };
        if effects.first().is_some_and(|e| e.shape == id) {
            self.anim_painter = Some(effects);
            return;
        }
        self.change_animations("Animation Painter", |seq| {
            seq.retain(|e| e.shape != id);
            seq.extend(effects.iter().map(|e| e.for_shape(id)));
        });
    }

    /// In the show: a click on a shape that triggers effects plays them.
    /// False when it triggers nothing.
    pub fn fire_trigger(&mut self, id: u32) -> bool {
        let Some(show) = self.show.as_mut() else { return false };
        let triggers = self.pres.slides.get(show.slide).and_then(|s| s.timing.as_ref()).is_some_and(|t| t.sequence.iter().any(|e| e.trigger == Some(id)));
        if triggers {
            show.fired.retain(|(t, _)| *t != id);
            show.fired.push((id, web_time::Instant::now()));
        }
        triggers
    }

    /// The effect the Timing group changes: the one picked, else the selected
    /// shape's last.
    pub fn focused_animation(&self) -> Option<usize> {
        let seq = self.animations();
        if let Some(i) = self.anim_focus.filter(|i| *i < seq.len()) {
            return Some(i);
        }
        let id = self.selected.first()?;
        seq.iter().rposition(|e| e.shape == *id)
    }

    pub fn change_focused_animation(&mut self, label: &str, f: impl FnOnce(&mut adk_core::timing::Effect)) {
        let Some(i) = self.focused_animation() else { return };
        self.change_animations(label, |seq| f(&mut seq[i]));
    }

    pub fn move_animation(&mut self, earlier: bool) {
        let Some(i) = self.focused_animation() else { return };
        let len = self.animations().len();
        let j = if earlier { i.checked_sub(1) } else { Some(i + 1).filter(|j| *j < len) };
        let Some(j) = j else { return };
        self.change_animations(if earlier { "Move Earlier" } else { "Move Later" }, |seq| seq.swap(i, j));
        self.anim_focus = Some(j);
    }

    pub fn remove_animation(&mut self, index: Option<usize>) {
        let Some(i) = index.or_else(|| self.focused_animation()) else { return };
        self.change_animations("Remove Animation", |seq| {
            if i < seq.len() {
                seq.remove(i);
            }
        });
        self.anim_focus = None;
    }

    // ---- headers and footers ---------------------------------------------------------

    pub fn header_footer(&mut self, all: bool, date: bool, number: bool, footer: Option<String>, skip_title: bool) {
        let only = (!all).then_some(self.slide);
        self.change("Header & Footer", |p| edit::header_footer(p, only, date, number, footer.as_deref(), skip_title));
    }

    // ---- properties ---------------------------------------------------------------------

    pub fn set_properties(&mut self, title: &str, author: &str, subject: &str, keywords: &str) {
        let (t, a, s, k) = (title.to_string(), author.to_string(), subject.to_string(), keywords.to_string());
        self.change("Properties", |p| edit::set_properties(p, &t, &a, &s, &k));
    }

    // ---- preferences --------------------------------------------------------------

    pub fn settings(&self) -> crate::settings::Settings {
        crate::settings::Settings {
            core: alterion_shell::settings::CoreSettings {
                user_name: self.user_name.clone(),
                user_initials: self.user_initials.clone(),
                company: self.company.clone(),
                theme: self.theme,
                idp_issuer: self.idp_issuer.clone(),
                idp_client_id: self.idp_client_id.clone(),
                idp_account_url: self.idp_account_url.clone(),
                sign_in: self.sign_in,
                licence_acknowledged: self.licence_acknowledged.clone(),
                licence_acknowledged_at: self.licence_acknowledged_at.clone(),
                last_version: self.last_version.clone(),
                patch_notes: self.patch_notes,
                support_page: self.support_page,
                update_check: self.update_check,
                skip_version: self.skip_version.clone(),
                recent_fonts: self.recent_fonts.clone(),
            },
            show_notes: self.show_notes,
            prefs: self.prefs.clone(),
            keys: self.keys.clone(),
        }
    }

    fn apply_settings(&mut self, mut settings: crate::settings::Settings) {
        settings.forget_a_spent_skip(crate::identity::IDENTITY.version);
        let crate::settings::Settings { core, show_notes, prefs, keys } = settings;
        self.history = History::new(prefs.undo_levels as usize);
        self.prefs = prefs;
        self.user_name = core.user_name;
        self.user_initials = core.user_initials;
        self.company = core.company;
        self.theme = core.theme;
        self.show_notes = show_notes;
        self.idp_issuer = core.idp_issuer;
        self.idp_client_id = core.idp_client_id;
        self.idp_account_url = core.idp_account_url;
        self.sign_in = core.sign_in;
        self.licence_acknowledged = core.licence_acknowledged;
        self.licence_acknowledged_at = core.licence_acknowledged_at;
        self.last_version = core.last_version;
        self.patch_notes = core.patch_notes;
        self.support_page = core.support_page;
        self.update_check = core.update_check;
        self.recent_fonts = core.recent_fonts;
        self.skip_version = core.skip_version;
        self.keys = keys;
    }

    pub fn begin_greetings(&mut self) {
        let settings = self.settings();
        self.greetings = alterion_shell::welcome::on_start(&settings, crate::identity::IDENTITY.version);
        self.last_version = crate::identity::IDENTITY.version.to_string();
    }

    pub fn acknowledge_licence(&mut self) {
        self.licence_acknowledged = crate::identity::IDENTITY.version.to_string();
        self.licence_acknowledged_at = chrono::Utc::now().to_rfc3339();
        self.greeting_answered();
    }

    pub fn greeting_answered(&mut self) {
        if !self.greetings.is_empty() {
            self.greetings.remove(0);
        }
    }

    pub fn show_support(&mut self) {
        self.backstage = None;
        self.greetings.insert(0, alterion_shell::welcome::Greeting::Support { after_update: false });
    }

    // ---- updates ------------------------------------------------------------------

    pub fn update_landed(&mut self, outcome: Result<Option<alterion_shell::updates::Found>, String>) {
        self.updating = false;
        match outcome {
            Ok(Some(found)) if crate::settings::is_skipped(&self.skip_version, &found.version) => {
                self.update_found = None;
                self.update_message = Some(format!(
                    "Version {} is available. You chose to skip it, so it is not offered. Options, under General, offers it again.",
                    found.version
                ));
            }
            Ok(Some(found)) => {
                self.note(format!("Version {} is available", found.version));
                self.update_message = None;
                self.update_found = Some(found);
            }
            Ok(None) => {
                self.update_found = None;
                self.update_message = Some(format!("Version {} is the newest there is.", crate::identity::IDENTITY.version));
            }
            Err(why) => {
                self.update_found = None;
                self.update_message = Some(why);
            }
        }
    }

    pub fn update_blocked(&self) -> Option<String> {
        if self.dirty() {
            return Some(
                "This presentation has unsaved changes. Save it first, because installing an update replaces the running program."
                    .into(),
            );
        }
        if self.updating {
            return Some("An update is already being fetched.".into());
        }
        self.update_found.as_ref().and_then(|found| found.why_not())
    }

    pub fn skip_the_found_version(&mut self) {
        let Some(found) = self.update_found.take() else { return };
        self.note(format!("Version {} will not be offered again. Later versions still will.", found.version));
        self.skip_version = found.version;
        self.update_message = None;
    }

    pub fn offer_the_skipped_version_again(&mut self) {
        if self.skip_version.is_empty() {
            return;
        }
        self.note(format!("Version {} will be offered again at the next check.", self.skip_version));
        self.skip_version.clear();
    }

    pub fn install_landed(&mut self, outcome: Result<alterion_shell::updates::Installed, String>) {
        self.updating = false;
        match outcome {
            Ok(installed) => {
                self.update_message = Some(match &installed {
                    alterion_shell::updates::Installed::Replaced { kept } => format!(
                        "The new version is in place and starts the next time you open this application. The previous one has been kept at {}.",
                        kept.display()
                    ),
                    alterion_shell::updates::Installed::Downloaded { .. } => {
                        "The installer has been downloaded and checked against its published checksum. Installing closes this application, which is what frees its files to be replaced, and starts the new version when it is done."
                            .into()
                    }
                });
                self.update_ready = Some(installed);
                self.update_found = None;
            }
            Err(why) => self.update_message = Some(why),
        }
    }

    // ---- the account ------------------------------------------------------------------

    pub fn restore_session(&mut self) {
        let Some(session) = alterion_shell::cloud::restore() else { return };
        alterion_shell::applog::applog!("restore: signed in as {}", session.account().name);
        self.account = Some(session.account().clone());
        self.device = describe_device();
        self.session = Some(session);
    }

    pub fn display_name(&self) -> String {
        match self.account.as_ref() {
            Some(account) if !account.name.trim().is_empty() => account.name.trim().to_string(),
            _ => self.user_name.trim().to_string(),
        }
    }

    pub fn account_page_url(&self) -> Option<String> {
        let issuer = match self.session.as_ref() {
            Some(session) => session.issuer().to_string(),
            None => self.idp_issuer.clone(),
        };
        alterion_shell::cloud::account_page(&issuer, &self.idp_account_url)
    }

    pub fn session_summary(&self) -> Option<(String, String)> {
        let session = self.session.as_ref()?;
        Some((session.issuer().to_string(), session.expires_at().naive_local().format("%Y-%m-%d %H:%M").to_string()))
    }

    pub fn hand_over(&mut self, working: Working) -> Option<alterion_shell::cloud::Session> {
        if self.working.is_some() {
            return None;
        }
        let session = self.session.take()?;
        self.working = Some(working);
        self.cloud_message = None;
        Some(session)
    }

    pub fn hand_back(&mut self, session: alterion_shell::cloud::Session) {
        self.account = Some(session.account().clone());
        self.session = Some(session);
        self.working = None;
    }

    pub fn worker_lost(&mut self, what: &str) {
        self.working = None;
        self.cloud_message = Some(format!("{what} stopped unexpectedly. Try it again."));
        if self.session.is_none() {
            self.restore_session();
        }
    }

    pub fn sign_in_blocked(&self) -> Option<&'static str> {
        if self.idp_issuer.trim().is_empty() {
            return Some("Fill in the identity provider address first.");
        }
        if self.idp_client_id.trim().is_empty() {
            return Some("Fill in the client ID first.");
        }
        if self.working.is_some() {
            return Some("Something else is talking to the server. Wait for it to finish.");
        }
        None
    }

    pub fn start_sign_in(&mut self) -> Option<(String, String)> {
        if self.sign_in_blocked().is_some() {
            return None;
        }
        self.working = Some(Working::SigningIn);
        self.cloud_message = None;
        Some((self.idp_issuer.trim().to_string(), self.idp_client_id.trim().to_string()))
    }

    pub fn sign_in_landed(&mut self, outcome: Result<alterion_shell::cloud::Session, alterion_shell::cloud::SignInError>) {
        self.working = None;
        match outcome {
            Ok(session) => {
                let account = session.account().clone();
                let who = if account.email.is_empty() { account.name.clone() } else { account.email.clone() };
                self.device = describe_device();
                self.account = Some(account);
                self.session = Some(session);
                self.cloud_message = Some(format!("Signed in as {who}."));
                self.status = format!("Signed in as {who}");
            }
            Err(error) => self.cloud_message = Some(error.to_string()),
        }
    }

    pub fn sign_out_landed(&mut self, outcome: Result<(), String>) {
        self.working = None;
        self.session = None;
        self.account = None;
        self.device = None;
        self.cloud_message = Some(match outcome {
            Ok(()) => "Signed out. Nothing has been removed from this machine.".to_string(),
            Err(why) => why,
        });
        self.status = "Signed out".into();
    }

    pub fn open_what_was_asked(&mut self, asked: alterion_shell::handoff::Handed) {
        match asked {
            alterion_shell::handoff::Handed::Path(path) => self.open_deck(path),
            alterion_shell::handoff::Handed::Link(_) => {}
        }
        self.splash = false;
    }
}

impl Default for AppState {
    fn default() -> Self {
        Self::new()
    }
}

/// The look of text, as the Home tab shows it.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct TextLook {
    pub family: String,
    pub points: f64,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub strike: bool,
    pub shadow: bool,
    pub spacing: i32,
    pub align: Option<Align>,
    pub bullet: Option<BulletChoice>,
}

/// What a picture picked in the browser is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PictureFor {
    #[default]
    Insert,
    ShapeFill,
    Background { all: bool },
}

/// Slide Master view's slides: one per master and layout, made from
/// `template` with the page's part, shapes and background.
fn master_proxies(p: &adk_core::Presentation, template: &adk_core::presentation::Slide) -> Vec<std::sync::Arc<adk_core::presentation::Slide>> {
    let pages = adk_core::master::pages(p);
    let mut proxies = Vec::new();
    for (i, page) in pages.iter().enumerate() {
        let mut slide = template.clone();
        let (part, layout, name, tree, background, rels) = match *page {
            adk_core::master::MasterPage::Master(m) => {
                let master = &p.masters[m];
                let blank = master.layouts.iter().position(|l| l.kind == "blank").unwrap_or(0);
                (master.part.clone(), adk_core::LayoutRef { master: m, layout: blank }, format!("Slide Master {}", m + 1), master.tree.clone(), master.background.clone(), master.rels.clone())
            }
            adk_core::master::MasterPage::Layout(m, l) => {
                let layout = &p.masters[m].layouts[l];
                (layout.part.clone(), adk_core::LayoutRef { master: m, layout: l }, format!("{} Layout", layout.name), layout.tree.clone(), layout.background.clone(), layout.rels.clone())
            }
        };
        slide.id = 0x7FFF_0000 + i as u32;
        slide.xml = p.package.xml(&part).map(|d| d.root).unwrap_or_else(|_| slide.xml.clone());
        slide.part = part;
        slide.layout = layout;
        slide.name = Some(name);
        slide.tree = tree;
        slide.background = background;
        slide.rels = rels;
        slide.hidden = false;
        slide.transition = None;
        slide.timing = None;
        slide.notes = None;
        slide.loaded = None;
        proxies.push(std::sync::Arc::new(slide));
    }
    proxies
}

/// Put Slide Master view's slides back into the masters and layouts.
fn commit_master_proxies(p: &mut adk_core::Presentation) {
    let pages = adk_core::master::pages(p);
    let proxies = std::mem::take(&mut p.slides);
    for (page, slide) in pages.into_iter().zip(proxies.iter()) {
        adk_core::master::commit(p, page, slide.tree.clone(), slide.background.clone(), slide.rels.clone());
    }
}

/// A look the Format Painter carries: run properties, and a shape's fill
/// and outline (each `None` when the source had none to give).
#[derive(Debug, Clone)]
pub struct Painter {
    pub run: Option<RunProps>,
    pub fill: Option<Option<Fill>>,
    pub line: Option<Option<Line>>,
}

/// Where Align lines shapes up.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AlignTo {
    Left,
    Centre,
    Right,
    Top,
    Middle,
    Bottom,
}

/// Read a presentation from bytes, by what its name says it is.
pub fn read_deck(path: &Path, bytes: &[u8]) -> Result<Presentation, String> {
    match path.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).as_deref() {
        Some("odp") => adk_core::odp::read(bytes),
        Some("ppt") => adk_core::ppt::read(bytes),
        _ => adk_core::pptx::read(bytes).map_err(|e| e.to_string()),
    }
}

/// Keep only what Clear Formatting leaves: the language and the like, not
/// fills, outlines or effects.
fn strip_look(mut e: adk_core::xml::Element) -> adk_core::xml::Element {
    e.attrs.retain(|(k, _)| matches!(k.as_str(), "lang" | "altLang" | "dirty" | "err"));
    e.children.retain(|n| match n {
        adk_core::xml::Node::Element(c) => c.is("hlinkClick") || c.is("hlinkMouseOver"),
        _ => false,
    });
    e
}

fn link_props(props: &mut RunProps, rel: Option<&str>) {
    let e = props.xml.get_or_insert_with(|| adk_core::xml::Element::new("a:rPr"));
    e.remove_children(&["hlinkClick"]);
    if let Some(id) = rel {
        e.children.push(adk_core::xml::Node::Element(adk_core::xml::Element::new("a:hlinkClick").with_attr("r:id", id)));
    }
}

/// Every picture relationship a shape (or a group's children) points at.
fn collect_pictures(shape: &Shape, found: &mut dyn FnMut(&str)) {
    match shape {
        Shape::Pic(pic) => {
            if let Some(rel) = &pic.embed {
                found(rel);
            }
        }
        Shape::Group(g) => {
            for child in &g.children {
                collect_pictures(child, found);
            }
        }
        _ => {}
    }
}

/// Point a pasted shape's pictures at this slide's relationships.
fn repoint_pictures(shape: &mut Shape, map: &[(String, String)]) {
    match shape {
        Shape::Pic(pic) => {
            if let Some(rel) = &pic.embed
                && let Some((_, new)) = map.iter().find(|(old, _)| old == rel)
            {
                pic.embed = Some(new.clone());
                // The kept markup names the old relationship; the writer
                // writes the picture whole without it.
                pic.xml = None;
            }
        }
        Shape::Group(g) => {
            for child in &mut g.children {
                repoint_pictures(child, map);
            }
            g.xml = None;
        }
        _ => {}
    }
}

/// Give a shape, and a group's children, new ids from `next`.
fn renumber(shape: &mut Shape, next: &mut u32) {
    if let Some(nv) = shape.nv_mut() {
        nv.id = *next;
        *next += 1;
    }
    if let Shape::Group(g) = shape {
        for child in &mut g.children {
            renumber(child, next);
        }
    }
}

/// Start with the settings, and with whatever account the last run left.
pub fn from_command_line() -> AppState {
    let mut state = AppState::new();
    state.apply_settings(crate::settings::Settings::load());
    crate::dictionary::load_in_background(state.prefs.dictionary.clone());
    if state.sign_in {
        state.restore_session();
    }
    state.begin_greetings();
    state
}

pub fn asked_for_on_the_command_line() -> Option<alterion_shell::handoff::Handed> {
    std::env::args().nth(1).as_deref().and_then(alterion_shell::handoff::Handed::from_argument)
}

// ---- recent file list -----------------------------------------------------------

fn recent_path() -> Option<PathBuf> {
    crate::settings::config_root().map(|dir| dir.join("recent.json"))
}

fn load_recent() -> Vec<RecentEntry> {
    let Some(path) = recent_path() else { return Vec::new() };
    let Ok(text) = alterion_fs::read_to_string(path) else { return Vec::new() };
    let Ok(paths) = serde_json::from_str::<Vec<String>>(&text) else { return Vec::new() };
    paths
        .into_iter()
        .map(PathBuf::from)
        .filter(|p| alterion_fs::path_exists(p))
        .map(|path| RecentEntry {
            name: path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| UNTITLED.into()),
            path,
        })
        .collect()
}

fn save_recent(entries: &[RecentEntry]) {
    let Some(path) = recent_path() else { return };
    if let Some(parent) = path.parent() {
        let _ = alterion_fs::create_dir_all(parent);
    }
    let paths: Vec<String> = entries.iter().map(|e| e.path.to_string_lossy().to_string()).collect();
    if let Ok(text) = serde_json::to_string_pretty(&paths) {
        let _ = alterion_fs::write(path, text);
    }
}

/// A file was written on the person's behalf: an export, a PDF. In the
/// browser it is handed over as a download, since the page's own disk is not
/// somewhere they can reach, and the embedding page hears of it.
pub fn delivered(path: &Path) {
    #[cfg(target_family = "wasm")]
    crate::web::delivered(path);
    #[cfg(not(target_family = "wasm"))]
    let _ = path;
}

/// A name beside `path` that is not taken: `deck.pptx` becomes `deck (1).pptx`.
pub fn free_name_beside(path: &Path) -> Option<PathBuf> {
    if !alterion_fs::path_exists(path) {
        return Some(path.to_path_buf());
    }
    let parent = path.parent().unwrap_or(Path::new("."));
    let stem = path.file_stem()?.to_string_lossy().to_string();
    let extension = path.extension().map(|e| e.to_string_lossy().to_string());
    for n in 1..=999u32 {
        let mut name = format!("{stem} ({n})");
        if let Some(extension) = &extension {
            name.push('.');
            name.push_str(extension);
        }
        let candidate = parent.join(name);
        if !alterion_fs::path_exists(&candidate) {
            return Some(candidate);
        }
    }
    None
}

pub fn home_dir() -> Option<PathBuf> {
    // The browser's disk has one user, and this is their folder.
    #[cfg(target_family = "wasm")]
    return Some(PathBuf::from(alterion_fs::WEB_HOME));
    #[cfg_attr(target_family = "wasm", allow(unreachable_code))]
    let names: &[&str] = if cfg!(windows) { &["USERPROFILE", "HOME"] } else { &["HOME", "USERPROFILE"] };
    for name in names {
        if let Some(value) = std::env::var_os(name) {
            let path = PathBuf::from(value);
            if !path.as_os_str().is_empty() {
                return Some(path);
            }
        }
    }
    None
}

pub fn documents_dir() -> PathBuf {
    let Some(home) = home_dir() else { return PathBuf::from(".") };
    let documents = home.join("Documents");
    if alterion_fs::is_dir(&documents) { documents } else { home }
}

pub fn browser_roots() -> Vec<(String, PathBuf)> {
    #[cfg(windows)]
    {
        (b'A'..=b'Z')
            .map(|letter| format!("{}:\\", letter as char))
            .filter(|root| Path::new(root).exists())
            .map(|root| (root.clone(), PathBuf::from(root)))
            .collect()
    }
    #[cfg(not(windows))]
    {
        Vec::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fresh() -> AppState {
        crate::named();
        let mut s = AppState::new();
        s.backstage = None;
        s
    }

    #[test]
    fn a_change_is_undone_and_redone() {
        let mut s = fresh();
        assert!(!s.dirty());
        s.insert_shape("rect", "Rectangle");
        assert!(s.dirty());
        let shapes = s.current().unwrap().tree.len();
        s.undo();
        assert_eq!(s.current().unwrap().tree.len(), shapes - 1);
        s.redo();
        assert_eq!(s.current().unwrap().tree.len(), shapes);
    }

    /// A running show of three slides.
    fn showing(mode: ShowMode) -> AppState {
        let mut s = fresh();
        s.new_slide(None);
        s.new_slide(None);
        s.start_show_as(0, mode);
        s
    }

    #[test]
    fn f5_opens_presenter_view_unless_it_is_switched_off() {
        let mut s = fresh();
        s.start_show(0);
        assert_eq!(s.show.as_ref().unwrap().mode, ShowMode::Presenter);
        s.end_show();
        s.prefs.use_presenter_view = false;
        s.start_show(0);
        assert_eq!(s.show.as_ref().unwrap().mode, ShowMode::Full);
    }

    #[test]
    fn the_presenters_timer_leaves_out_its_pauses_and_resets() {
        let mut s = showing(ShowMode::Presenter);
        let show = s.show.as_mut().unwrap();
        show.started -= std::time::Duration::from_secs(10);
        show.toggle_pause();
        let at_pause = show.elapsed();
        show.paused_at = Some(show.paused_at.unwrap() - std::time::Duration::from_secs(30));
        show.toggle_pause();
        assert!(show.elapsed() < at_pause + std::time::Duration::from_secs(1), "the 30 s paused did not count");
        show.reset_timer();
        assert!(show.elapsed() < std::time::Duration::from_secs(1));
    }

    #[test]
    fn black_and_white_screens_take_turns_and_the_next_click_lifts_them() {
        let mut s = showing(ShowMode::Full);
        s.with_show(Show::toggle_black);
        s.with_show(Show::toggle_white);
        let show = s.show.as_ref().unwrap();
        assert!(show.white && !show.black);
        s.show_step(true);
        let show = s.show.as_ref().unwrap();
        assert!(!show.white && show.slide == 0, "the click lifted the screen and stayed");
    }

    #[test]
    fn going_to_a_slide_remembers_the_last_one_viewed() {
        let mut s = showing(ShowMode::Full);
        s.with_show(|show| {
            show.see_all = true;
            show.zoom = Some((0.5, 0.5));
        });
        s.show_go(2);
        let show = s.show.as_ref().unwrap();
        assert_eq!((show.slide, show.last_viewed, show.see_all, show.zoom), (2, Some(0), false, None));
        s.show_last_viewed();
        assert_eq!(s.show.as_ref().unwrap().slide, 0);
    }

    #[test]
    fn the_eraser_takes_only_strokes_it_touches() {
        let mut s = showing(ShowMode::Full);
        s.with_show(|show| {
            show.ink.push(Stroke { points: vec![(0.1, 0.1), (0.2, 0.2)], highlighter: false });
            show.ink.push(Stroke { points: vec![(0.8, 0.8), (0.9, 0.9)], highlighter: true });
            show.erase_at((0.2, 0.21), 0.02);
        });
        let ink = &s.show.as_ref().unwrap().ink;
        assert_eq!(ink.len(), 1);
        assert!(ink[0].highlighter);
    }

    #[test]
    fn duplicate_slide_show_hides_presenter_view() {
        let mut s = showing(ShowMode::Presenter);
        s.with_show(|show| show.swapped = true);
        s.show_presenter_view(false);
        let show = s.show.as_ref().unwrap();
        assert_eq!((show.mode, show.swapped), (ShowMode::Full, false));
    }

    #[test]
    fn typing_is_one_undo_step() {
        let mut s = fresh();
        let id = s.current().unwrap().tree[0].id().unwrap();
        s.start_typing(id, None);
        s.type_text("Hello");
        s.type_text(" there");
        s.delete_text(false, true);
        s.commit_typing();
        assert_eq!(s.current().unwrap().shape(id).unwrap().text().unwrap().plain_text(), "Hello ");
        s.undo();
        assert!(s.current().unwrap().shape(id).unwrap().text().is_none_or(|b| b.is_blank()));
    }

    #[test]
    fn formatting_a_selection_while_typing_touches_only_it() {
        let mut s = fresh();
        let id = s.current().unwrap().tree[0].id().unwrap();
        s.start_typing(id, None);
        s.type_text("abcdef");
        s.move_caret(2, false);
        s.move_caret(4, true);
        s.toggle_bold();
        let body = s.current().unwrap().shape(id).unwrap().text().unwrap().clone();
        assert_eq!(body.paragraphs[0].runs.len(), 3);
        assert_eq!(body.paragraphs[0].runs[1].props().bold, Some(true));
    }

    #[test]
    fn slides_are_added_duplicated_moved_and_deleted() {
        let mut s = fresh();
        s.new_slide(None);
        assert_eq!(s.pres.slides.len(), 2);
        assert_eq!(s.slide, 1);
        s.duplicate_slide(1);
        assert_eq!(s.pres.slides.len(), 3);
        s.move_slide(2, 0);
        assert_eq!(s.slide, 0);
        s.delete_slide(0);
        assert_eq!(s.pres.slides.len(), 2);
        s.delete_slide(0);
        s.delete_slide(0);
        assert_eq!(s.pres.slides.len(), 1, "the last slide stays");
    }

    #[test]
    fn copy_and_paste_makes_new_shapes() {
        let mut s = fresh();
        s.insert_shape("ellipse", "Oval");
        let before = s.current().unwrap().tree.len();
        s.copy_selected();
        s.paste_shapes(10);
        assert_eq!(s.current().unwrap().tree.len(), before + 1);
        let ids: Vec<u32> = s.current().unwrap().tree.iter().filter_map(Shape::id).collect();
        let mut unique = ids.clone();
        unique.dedup();
        assert_eq!(ids.len(), unique.len());
    }

    #[test]
    fn an_empty_text_box_goes_when_typing_stops() {
        let mut s = fresh();
        let before = s.current().unwrap().tree.len();
        s.insert_text_box();
        assert!(s.editing.is_some());
        s.deselect();
        assert_eq!(s.current().unwrap().tree.len(), before);
    }

    #[test]
    fn find_walks_through_matches_and_replace_all_counts() {
        let mut s = fresh();
        let id = s.current().unwrap().tree[0].id().unwrap();
        s.start_typing(id, None);
        s.type_text("one two one");
        s.commit_typing();
        s.find.needle = "one".into();
        assert!(s.find_next());
        assert_eq!(s.editing.as_ref().map(|e| e.range()), Some((0, 3)));
        assert!(s.find_next());
        assert_eq!(s.editing.as_ref().map(|e| e.range()), Some((8, 11)));
        s.find.replacement = "1".into();
        s.replace_all();
        assert_eq!(s.current().unwrap().shape(id).unwrap().text().unwrap().plain_text(), "1 two 1");
    }

    #[test]
    fn a_saved_deck_reopens() {
        let mut s = fresh();
        s.new_slide(None);
        let dir = std::env::temp_dir().join(format!("adk-test-{}", std::process::id()));
        alterion_fs::create_dir_all(&dir).unwrap();
        let path = dir.join("deck.pptx");
        s.save_deck(path.clone());
        assert!(!s.dirty());
        let mut t = fresh();
        t.open_deck(path);
        assert_eq!(t.pres.slides.len(), 2);
        let _ = alterion_fs::remove_dir_all(dir);
    }

    #[test]
    fn zoom_steps_from_fit() {
        let mut s = fresh();
        s.fitted_zoom = 60;
        s.zoom_in();
        assert_eq!(s.zoom, Some(66));
        s.zoom_out();
        assert_eq!(s.zoom, Some(50));
    }

    #[test]
    fn the_show_skips_hidden_slides_and_ends_past_the_last() {
        let mut s = fresh();
        s.new_slide(None);
        s.new_slide(None);
        s.toggle_hidden(1);
        s.start_show(0);
        s.show_step(true);
        assert_eq!(s.show.as_ref().map(|x| x.slide), Some(2));
        // Past the last slide: the black end screen, then out.
        s.show_step(true);
        assert!(s.show.as_ref().is_some_and(|x| x.ended));
        s.show_step(true);
        assert!(s.show.is_none());
        s.prefs.end_with_black = false;
        s.start_show(2);
        s.show_step(true);
        assert!(s.show.is_none());
    }

    #[test]
    fn slide_master_view_edits_the_master_and_gives_the_slides_back() {
        let mut s = fresh();
        s.new_slide(None);
        let slides = s.pres.slides.len();
        s.open_master_view();
        assert!(s.pres.master_view);
        assert_eq!(s.pres.slides.len(), adk_core::master::pages(&s.pres).len());
        // Move the master's first shape a little.
        let id = s.pres.slides[0].tree[0].id().unwrap();
        let before = *s.pres.slides[0].tree[0].xfrm().unwrap();
        s.change("Move", |p| {
            if let Some(Some(x)) = p.slide_mut(0).and_then(|sl| sl.shape_mut(id)).and_then(|sh| sh.xfrm_mut()) {
                x.off.x.0 += 127_000;
            }
        });
        s.close_master_view();
        assert!(!s.pres.master_view);
        assert_eq!(s.pres.slides.len(), slides);
        assert_eq!(s.pres.masters[0].tree[0].xfrm().unwrap().off.x.0, before.off.x.0 + 127_000);
        let bytes = adk_core::pptx::write(&s.pres, DeckKind::Presentation).unwrap();
        let back = adk_core::pptx::read(&bytes).unwrap();
        assert_eq!(back.masters[0].tree[0].xfrm().unwrap().off.x.0, before.off.x.0 + 127_000);
        // Undo goes back through the master view to how things were.
        s.undo();
        assert!(s.pres.master_view);
        s.undo();
        s.undo();
        assert!(!s.pres.master_view);
        assert_eq!(s.pres.masters[0].tree[0].xfrm().unwrap().off.x.0, before.off.x.0);
    }

    #[test]
    fn slide_master_view_adds_renames_and_deletes_layouts() {
        use adk_core::master::MasterPage;
        let mut s = fresh();
        let slides = s.pres.slides.len();
        s.open_master_view();
        let layouts = s.pres.masters[0].layouts.len();
        s.insert_layout();
        assert_eq!(s.pres.masters[0].layouts.len(), layouts + 1);
        assert_eq!(s.master_page(), Some(MasterPage::Layout(0, layouts)));
        assert_eq!(s.pres.slides.len(), 1 + layouts + 1);
        s.rename_layout("Quote");
        assert_eq!(s.pres.masters[0].layouts[layouts].name, "Quote");
        assert_eq!(s.current().unwrap().name.as_deref(), Some("Quote Layout"));
        s.delete_layout();
        assert_eq!(s.pres.masters[0].layouts.len(), layouts);
        // The layout the first slide uses stays.
        let used = s.pres.stash.as_ref().unwrap().0[0].layout.layout;
        s.slide = 1 + used;
        s.delete_layout();
        assert_eq!(s.pres.masters[0].layouts.len(), layouts);
        s.close_master_view();
        assert_eq!(s.pres.slides.len(), slides);
        s.undo();
        assert!(s.pres.master_view);
    }

    #[test]
    fn paths_options_triggers_and_the_animation_painter() {
        use adk_core::timing::{Direction, PathKind, Preset};
        let mut s = fresh();
        let ids: Vec<u32> = s.current().unwrap().tree.iter().filter_map(Shape::id).collect();
        let (a, b) = (ids[0], ids[1]);
        s.select(a, false);
        s.add_animation(Preset::FlyIn);
        s.set_effect_option("From Left");
        s.add_path_animation(PathKind::Right);
        s.set_effect_option("reverse");
        let seq = s.animations();
        assert_eq!(seq[0].direction, Direction::Left);
        assert_eq!(seq[1].motion, vec![(0, 0), (-25_000, 0)]);
        s.set_animation_trigger(Some(b));
        assert_eq!(s.animations()[1].trigger, Some(b));

        s.pick_up_animations();
        assert!(s.anim_painter.is_some());
        s.select(b, false);
        assert!(s.anim_painter.is_none());
        let seq = s.animations();
        assert_eq!(seq.iter().filter(|e| e.shape == b).count(), 2);
        assert!(seq.iter().any(|e| e.shape == b && e.preset == Preset::Path && e.trigger == Some(b)));

        // In the show, a click on the trigger plays its effects.
        s.start_show_as(s.slide, ShowMode::Full);
        assert!(s.fire_trigger(b));
        assert!(!s.fire_trigger(9999));
        assert_eq!(s.show.as_ref().unwrap().fired.len(), 1);
    }

    #[test]
    fn charts_icons_equations_and_smartart_are_inserted() {
        let mut s = fresh();
        s.insert_chart(adk_core::chart::Kind::Column);
        let id = s.selected_chart().expect("the new chart is selected");
        assert_eq!(s.dialog, Some(Dialog::ChartData(id)));
        s.set_chart(id, Some(adk_core::chart::Kind::Line), Some("Category, Sales; Q1, 3; Q2, 7"));
        let chart = s.chart_of(id).unwrap();
        assert_eq!(chart.kind, adk_core::chart::Kind::Line);
        assert_eq!(chart.series, vec![("Sales".to_string(), vec![3.0, 7.0])]);
        let shapes = s.current().unwrap().tree.len();
        s.insert_icon("globe");
        s.insert_equation("E = mc²");
        s.insert_smartart("process", &["A", "B", "C"]);
        assert_eq!(s.current().unwrap().tree.len(), shapes + 1 + 1 + 3);
        assert!(s.current().unwrap().tree.iter().filter_map(Shape::text).any(|b| b.plain_text() == "E = mc²"));
    }

    #[test]
    fn table_cells_are_found_and_typed_in() {
        let mut s = fresh();
        s.insert_table(2, 3);
        let id = s.selected[0];
        let (_, b) = s.table_cell(id, 1, 2).unwrap();
        let (x, y) = (b.off.x.0 as f64 + 10.0, b.off.y.0 as f64 + 10.0);
        assert_eq!(s.table_cell_at(id, x, y), Some((1, 2)));
        s.set_cell_text(id, 1, 2, "Total");
        assert_eq!(s.table_cell(id, 1, 2).unwrap().0, "Total");
        s.undo();
        assert_eq!(s.table_cell(id, 1, 2).unwrap().0, "");
    }

}
