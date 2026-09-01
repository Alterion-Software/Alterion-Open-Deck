//! A file browser of the application's own, so Open, Save As, Export and
//! Insert Picture work the same on every desktop, with or without a native
//! dialog.

use std::path::{Path, PathBuf};
use std::rc::Rc;

use adk_core::DeckKind;
use alterion_shell::backstage::{Typed, confirmation, ending_with, field, field_row, fill, hint, sub, title};
use alterion_shell::controls::{Button, Choice, Select, TextInput, TextInputEvent};
use alterion_shell::theme::ActiveTheme;
use gpui::{Context, Div, Entity, Stateful, Window, div, prelude::*, px, uniform_list};

use crate::state::{Dialog, Edit, PendingAction, UNTITLED, documents_dir};
use crate::workspace::Shared;

/// What a browser is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Browse {
    /// Open a presentation, through the unsaved work guard.
    Open,
    /// Save As: a file sets the name, and Save writes.
    Save,
    /// Pick a picture to put on the slide.
    Picture,
    /// Write the deck as a PDF or as one PNG per slide.
    Export(Export),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Export {
    Pdf,
    Png,
    Jpeg,
    Svg,
    /// Handouts, three slides to a page with lines for notes, as a PDF.
    Handouts,
}

/// The endings Save As writes, and their names.
pub const SAVE_KINDS: [(DeckKind, &str); 3] = [
    (DeckKind::Presentation, "PowerPoint Presentation (.pptx)"),
    (DeckKind::Template, "PowerPoint Template (.potx)"),
    (DeckKind::Show, "PowerPoint Show (.ppsx)"),
];

const DECK_ENDINGS: [&str; 4] = ["pptx", "potx", "ppsx", "odp"];
/// What Open lists: the endings Save writes, and PowerPoint 97 to 2003.
const OPEN_ENDINGS: [&str; 5] = ["pptx", "potx", "ppsx", "odp", "ppt"];
const PICTURE_ENDINGS: [&str; 4] = ["png", "jpg", "jpeg", "gif"];

/// Where Save As writes `name` in `dir` as `kind`. A name that already ends
/// in one of the deck endings is taken at its word.
pub fn save_target(dir: &Path, name: &str, kind: DeckKind, odp: bool) -> PathBuf {
    let typed = dir.join(name);
    if DeckKind::from_path(&typed).is_some() || ending(&typed) == "odp" {
        return typed;
    }
    ending_with(&typed, if odp { "odp" } else { kind.extension() }, &DECK_ENDINGS)
}

fn ending(path: &Path) -> String {
    path.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default()
}

/// Whether a file is listed while browsing for `mode`.
pub fn offered(path: &Path, mode: Browse) -> bool {
    let e = ending(path);
    match mode {
        Browse::Open => OPEN_ENDINGS.contains(&e.as_str()),
        Browse::Save => DECK_ENDINGS.contains(&e.as_str()),
        Browse::Picture => PICTURE_ENDINGS.contains(&e.as_str()) || adk_core::media::is_media(&e),
        Browse::Export(Export::Pdf | Export::Handouts) => e == "pdf",
        Browse::Export(Export::Png) => e == "png",
        Browse::Export(Export::Jpeg) => e == "jpg" || e == "jpeg",
        Browse::Export(Export::Svg) => e == "svg",
    }
}

fn glyph_for(path: &Path) -> &'static str {
    match ending(path).as_str() {
        "pptx" | "potx" | "ppsx" => "file-output",
        "pdf" => "file-pdf",
        "png" | "jpg" | "jpeg" | "gif" => "image",
        _ => "new",
    }
}

pub struct FileBrowser {
    shared: Shared,
    mode: Browse,
    dir: PathBuf,
    folder: Entity<TextInput>,
    filename: Entity<TextInput>,
    kind: DeckKind,
    /// Save as type: OpenDocument rather than `kind`.
    odp: bool,
    listing: Option<(PathBuf, Listing)>,
    message: Option<String>,
}

type Listing = Rc<Vec<(String, PathBuf, bool)>>;

const ROW: f32 = 36.0;

impl FileBrowser {
    pub fn new(shared: &Shared, mode: Browse, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let folder = field("", window, cx, |this: &mut Self, text, typed, _, cx| {
            if typed == Typed::Settled {
                let candidate = PathBuf::from(text);
                if alterion_fs::is_dir(&candidate) && candidate != this.dir {
                    this.go(candidate, cx);
                }
            }
        });
        let filename = field("", window, cx, |_: &mut Self, _, _, _, _| {});
        let mut this = Self {
            shared: shared.clone(),
            mode,
            dir: documents_dir(),
            folder,
            filename,
            kind: DeckKind::Presentation,
            odp: false,
            listing: None,
            message: None,
        };
        cx.subscribe(&this.filename, |this, _, event: &TextInputEvent, cx| {
            if *event == TextInputEvent::Submit {
                this.write(cx);
            }
        })
        .detach();
        this.reset(mode, cx);
        this
    }

    pub fn mode(&self) -> Browse {
        self.mode
    }

    /// Start again from where the presentation lives.
    pub fn reset(&mut self, mode: Browse, cx: &mut Context<Self>) {
        self.mode = mode;
        self.message = None;
        let (dir, name, kind) = {
            let s = self.shared.state.read(cx);
            (
                s.path.as_ref().and_then(|p| p.parent().map(PathBuf::from)).unwrap_or_else(documents_dir),
                s.name(),
                s.kind,
            )
        };
        self.kind = kind;
        self.odp = self.shared.state.read(cx).path.as_ref().is_some_and(|p| ending(p) == "odp");
        fill(&self.filename.clone(), if mode == Browse::Picture { String::new() } else { name }, cx);
        self.go(dir, cx);
    }

    fn go(&mut self, dir: PathBuf, cx: &mut Context<Self>) {
        fill(&self.folder.clone(), dir.display().to_string(), cx);
        self.dir = dir;
        self.listing = None;
        cx.notify();
    }

    fn listing(&mut self) -> Listing {
        if let Some((dir, list)) = &self.listing
            && *dir == self.dir
        {
            return list.clone();
        }
        let mut folders = Vec::new();
        let mut files = Vec::new();
        if let Ok(entries) = alterion_fs::read_dir(&self.dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                let name = entry.file_name().to_string_lossy().to_string();
                if name.starts_with('.') {
                    continue;
                }
                if alterion_fs::is_dir(&path) {
                    folders.push((name, path, true));
                } else if offered(&path, self.mode) {
                    files.push((name, path, false));
                }
            }
        }
        folders.sort_by_key(|a| a.0.to_lowercase());
        files.sort_by_key(|a| a.0.to_lowercase());
        folders.extend(files);
        let list = Rc::new(folders);
        self.listing = Some((self.dir.clone(), list.clone()));
        list
    }

    fn typed_name(&self, cx: &Context<Self>) -> String {
        let name = self.filename.read(cx).text().trim().to_string();
        if name.is_empty() { UNTITLED.to_string() } else { name }
    }

    /// Save, or export, to the folder under the typed name.
    fn write(&mut self, cx: &mut Context<Self>) {
        match self.mode {
            Browse::Save => {
                let target = save_target(&self.dir, &self.typed_name(cx), self.kind, self.odp);
                if alterion_fs::path_exists(&target) {
                    let beside = crate::state::free_name_beside(&target).unwrap_or_else(|| target.clone());
                    self.shared.state.edit(cx, |s| s.dialog = Some(Dialog::ConfirmOverwrite { path: target, beside }));
                    return;
                }
                self.shared.state.edit(cx, |s| s.save_deck(target));
            }
            Browse::Export(kind) => {
                let name = self.typed_name(cx);
                let result = match kind {
                    Export::Pdf => {
                        let target = ending_with(&self.dir.join(&name), "pdf", &["pdf"]);
                        let setup = self.shared.state.read(cx).print_setup.clone();
                        let bytes = adk_render::pdf::write(&self.shared.state.read(cx).pres, &setup);
                        alterion_fs::write(&target, bytes).map(|_| {
                            crate::state::delivered(&target);
                            format!("Exported {}", target.display())
                        })
                    }
                    Export::Handouts => {
                        let target = ending_with(&self.dir.join(&name), "pdf", &["pdf"]);
                        let s = self.shared.state.read(cx);
                        let setup = adk_render::pdf::Setup { layout: adk_render::pdf::Layout::Handouts(3), ..s.print_setup.clone() };
                        let bytes = adk_render::pdf::write(&s.pres, &setup);
                        alterion_fs::write(&target, bytes).map(|_| {
                            crate::state::delivered(&target);
                            format!("Exported {}", target.display())
                        })
                    }
                    Export::Png | Export::Jpeg | Export::Svg => {
                        let s = self.shared.state.read(cx);
                        export_pictures(&s.pres, &self.dir, &name, kind, s.prefs.export_width)
                    }
                };
                let message = result.unwrap_or_else(|e| format!("Could not export: {e}"));
                self.shared.state.edit(cx, |s| s.note(message.clone()));
                self.message = Some(message);
                self.listing = None;
                cx.notify();
            }
            Browse::Open | Browse::Picture => {}
        }
    }
}

/// Every slide as a picture (PNG, JPEG or SVG) `width` pixels across, in a
/// folder named after the deck.
pub fn export_pictures(pres: &adk_core::Presentation, dir: &Path, name: &str, kind: Export, width: u32) -> std::io::Result<String> {
    let stem = Path::new(name).file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| name.to_string());
    let folder = dir.join(&stem);
    alterion_fs::create_dir_all(&folder)?;
    let opts = adk_render::Options { width: Some(f64::from(width)), ..adk_render::Options::default() };
    let mut written = 0;
    for i in 0..pres.slides.len() {
        let Some((svg, _)) = adk_render::svg::slide(pres, i, &opts) else { continue };
        let n = i + 1;
        match kind {
            Export::Svg => alterion_fs::write(folder.join(format!("Slide{n}.svg")), svg.as_bytes())?,
            Export::Jpeg => {
                let picture = adk_render::raster::draw(&svg).map_err(std::io::Error::other)?;
                let (w, h) = (picture.width, picture.height);
                let rgb = image::RgbImage::from_raw(w, h, picture.rgb()).ok_or_else(|| std::io::Error::other("picture size"))?;
                let mut out = Vec::new();
                image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 90).encode_image(&rgb).map_err(std::io::Error::other)?;
                alterion_fs::write(folder.join(format!("Slide{n}.jpg")), out)?;
            }
            _ => {
                let picture = adk_render::raster::draw(&svg).map_err(std::io::Error::other)?;
                alterion_fs::write(folder.join(format!("Slide{n}.png")), picture.png().map_err(std::io::Error::other)?)?;
            }
        }
        written += 1;
    }
    // One archive of the folder, rather than a download per slide.
    #[cfg(target_family = "wasm")]
    crate::web::delivered_folder(&folder);
    Ok(format!("Exported {written} slide{} to {}", if written == 1 { "" } else { "s" }, folder.display()))
}

impl Render for FileBrowser {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = *cx.colours();
        let mode = self.mode;
        let writing = matches!(mode, Browse::Save | Browse::Export(_));
        let recent = self.shared.state.read(cx).recent.clone();
        let list = self.listing();
        let this = cx.entity().downgrade();

        let row = move |d: Stateful<Div>| {
            d.flex()
                .items_center()
                .gap(px(12.0))
                .px(px(10.0))
                .py(px(9.0))
                .rounded(px(4.0))
                .w_full()
                .text_color(c.ink)
                .hover(move |s| s.bg(c.hover))
        };

        let recent_list = (mode == Browse::Open && !recent.is_empty()).then(|| {
            div().child(sub("Recent", cx)).child(div().max_w(px(680.0)).children(recent.iter().take(5).enumerate().map(
                |(index, entry)| {
                    let path = entry.path.clone();
                    let state = self.shared.state.clone();
                    row(div().id(("recent-row", index)))
                        .on_click(move |_, _, cx| state.edit(cx, |s| s.guard(PendingAction::Open(path.clone()))))
                        .child(alterion_shell::icons::icon(glyph_for(&entry.path), 22.0, cx).text_color(c.accent))
                        .child(
                            div()
                                .min_w_0()
                                .child(div().text_size(px(13.0)).child(entry.name.clone()))
                                .child(div().text_size(px(11.0)).text_color(c.ink_faint).child(entry.path.display().to_string())),
                        )
                },
            )))
        });

        let up = this.clone();
        let home = this.clone();
        let mut folder_row = field_row("Folder", cx)
            .child(div().flex_1().min_w_0().child(self.folder.clone()))
            .child(Button::new("browse-up", "Up").on_click(move |_, _, cx| {
                let _ = up.update(cx, |this, cx| {
                    if let Some(parent) = this.dir.parent().map(PathBuf::from) {
                        this.go(parent, cx);
                    }
                });
            }))
            .child(Button::new("browse-home", "Home").on_click(move |_, _, cx| {
                let _ = home.update(cx, |this, cx| this.go(documents_dir(), cx));
            }));
        for (index, (label, root)) in crate::state::browser_roots().into_iter().enumerate() {
            let to = this.clone();
            folder_row = folder_row.child(Button::new(("browse-root", index), label).on_click(move |_, _, cx| {
                let _ = to.update(cx, |this, cx| this.go(root.clone(), cx));
            }));
        }

        // In the browser the folders here are the page's own disk, so a file
        // on the person's computer is brought onto it first: copied into this
        // folder and, when it is one this mode takes, opened or inserted.
        #[cfg(target_family = "wasm")]
        if matches!(mode, Browse::Open | Browse::Picture) {
            let upload = this.clone();
            let state = self.shared.state.clone();
            let accept = match mode {
                Browse::Open => ".pptx,.potx,.ppsx,.odp,.ppt",
                _ => "image/png,image/jpeg,image/gif,video/*,audio/*",
            };
            folder_row = folder_row.child(Button::new("browse-upload", "Upload\u{2026}").on_click(move |_, _, cx| {
                // Asked for inside the click: the browser only opens its
                // picker for one.
                let picked = alterion_shell::web::pick_file(accept);
                let state = state.clone();
                let _ = upload.update(cx, |_, cx| {
                    cx.spawn(async move |this, cx| {
                        let Some((name, bytes)) = picked.await else { return };
                        let _ = this.update(cx, |this, cx| {
                            let path = this.dir.join(&name);
                            if let Err(why) = alterion_fs::write(&path, &bytes) {
                                this.message = Some(format!("Could not upload {name}: {why}"));
                                cx.notify();
                                return;
                            }
                            this.listing = None;
                            cx.notify();
                            if !offered(&path, mode) {
                                return;
                            }
                            match mode {
                                Browse::Open => state.edit(cx, |s| s.guard(PendingAction::Open(path))),
                                _ => state.edit(cx, |s| {
                                    s.dialog = None;
                                    s.backstage = None;
                                    s.use_picture(&path)
                                }),
                            }
                        });
                    })
                    .detach();
                });
            }));
        }

        let write_row = writing.then(|| {
            let save = this.clone();
            let kind = this.clone();
            let mut block = div().child(field_row("File name", cx).child(div().flex_1().min_w_0().child(self.filename.clone())));
            if mode == Browse::Save {
                block = block.child(
                    field_row("Save as type", cx).child(
                        div().flex_1().min_w_0().child(
                            Select::new(
                                "browse-format",
                                if self.odp { "odp" } else { self.kind.extension() },
                                SAVE_KINDS
                                    .iter()
                                    .map(|(k, name)| Choice::new(k.extension(), *name))
                                    .chain([Choice::new("odp", "OpenDocument Presentation (.odp)")])
                                    .collect(),
                            )
                            .on_change(move |value, _, cx| {
                                let picked = SAVE_KINDS.iter().find(|(k, _)| k.extension() == value).map_or(DeckKind::Presentation, |(k, _)| *k);
                                let odp = value == "odp";
                                let _ = kind.update(cx, |this, cx| {
                                    this.kind = picked;
                                    this.odp = odp;
                                    cx.notify();
                                });
                            }),
                        ),
                    ),
                );
            }
            let caption = match mode {
                Browse::Export(Export::Pdf) => "Export PDF",
                Browse::Export(Export::Png) => "Export PNGs",
                Browse::Export(Export::Jpeg) => "Export JPEGs",
                Browse::Export(Export::Svg) => "Export SVGs",
                Browse::Export(Export::Handouts) => "Export Handouts",
                _ => "Save",
            };
            block.child(field_row("", cx).child(Button::new("browse-save", caption).primary().on_click(move |_, _, cx| {
                let _ = save.update(cx, |this, cx| this.write(cx));
            })))
        });

        let count = list.len();
        let height = (count as f32 * ROW).clamp(ROW, 320.0);
        let shown = list.clone();
        let state = self.shared.state.clone();
        let files = uniform_list("browse-list", count, move |range, _, cx| {
            range
                .map(|index| {
                    let (name, path, is_dir) = shown[index].clone();
                    let target = path.clone();
                    let this = this.clone();
                    let state = state.clone();
                    let glyph = if is_dir { "folder" } else { glyph_for(&path) };
                    row(div().id(("browse-row", index)))
                        .h(px(ROW))
                        .on_click(move |_, _, cx| {
                            if is_dir {
                                let _ = this.update(cx, |this, cx| this.go(target.clone(), cx));
                                return;
                            }
                            match mode {
                                Browse::Save | Browse::Export(_) => {
                                    let stem = target.file_stem().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                                    let picked = DeckKind::from_path(&target);
                                    let odp = ending(&target) == "odp";
                                    let _ = this.update(cx, |this, cx| {
                                        if let Some(k) = picked {
                                            this.kind = k;
                                        }
                                        this.odp = odp;
                                        fill(&this.filename.clone(), stem, cx);
                                        cx.notify();
                                    });
                                }
                                Browse::Open => state.edit(cx, |s| s.guard(PendingAction::Open(target.clone()))),
                                Browse::Picture => state.edit(cx, |s| {
                                    s.dialog = None;
                                    s.backstage = None;
                                    s.use_picture(&target)
                                }),
                            }
                        })
                        .child(alterion_shell::icons::icon(glyph, 20.0, cx).text_color(c.accent))
                        .child(div().text_size(px(13.0)).child(name))
                })
                .collect()
        })
        .h(px(height))
        .max_w(px(680.0));

        let (heading, note) = match mode {
            Browse::Open => (
                "Open",
                "Opens PowerPoint presentations (.pptx), templates (.potx) and shows (.ppsx). A template opens as a new presentation built on it.",
            ),
            Browse::Save => (
                "Save As",
                "A PowerPoint presentation (.pptx) opens in PowerPoint, Keynote, LibreOffice Impress and Google Slides. A template (.potx) opens as a new presentation; a show (.ppsx) opens straight into the slide show.",
            ),
            Browse::Picture => ("Insert Picture", "PNG, JPEG and GIF pictures can be inserted."),
            Browse::Export(Export::Pdf) => ("Export to PDF", "Every slide that is not hidden, one to a page, with the settings on the Print page."),
            Browse::Export(Export::Png) => ("Export to PNG", "Every slide as a PNG, as wide as Options > Advanced says, in a folder of the name given."),
            Browse::Export(Export::Jpeg) => ("Export to JPEG", "Every slide as a JPEG, as wide as Options > Advanced says, in a folder of the name given."),
            Browse::Export(Export::Svg) => ("Export to SVG", "Every slide as a scalable SVG picture, in a folder of the name given."),
            Browse::Export(Export::Handouts) => ("Create Handouts", "Three slides to a page with lines for notes beside each, as a PDF."),
        };
        let message = self.message.clone().or_else(|| self.shared.state.read(cx).backstage_message.clone());

        div()
            .child(title(heading, cx))
            .children(confirmation(message, cx))
            .children(recent_list)
            .child(sub("Browse", cx))
            .child(folder_row)
            .children(write_row)
            .child(div().mt(px(10.0)).child(files))
            .child(hint(note, cx))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn save_as_takes_a_typed_ending_at_its_word() {
        let dir = Path::new("/decks");
        assert_eq!(save_target(dir, "Pitch", DeckKind::Presentation, false), dir.join("Pitch.pptx"));
        assert_eq!(save_target(dir, "Pitch.potx", DeckKind::Presentation, false), dir.join("Pitch.potx"));
        assert_eq!(save_target(dir, "Q1 2.5", DeckKind::Show, false), dir.join("Q1 2.5.ppsx"));
        assert_eq!(save_target(dir, "Pitch", DeckKind::Presentation, true), dir.join("Pitch.odp"));
    }

    #[test]
    fn a_browser_lists_what_it_is_for() {
        assert!(offered(Path::new("a.pptx"), Browse::Open));
        assert!(!offered(Path::new("a.png"), Browse::Open));
        assert!(offered(Path::new("a.JPG"), Browse::Picture));
        assert!(offered(Path::new("a.pdf"), Browse::Export(Export::Pdf)));
    }

    #[test]
    fn slides_export_as_jpeg_and_svg() {
        let pres = adk_core::templates::blank(&adk_core::theme::BUILT_IN[0]);
        let dir = std::env::temp_dir().join(format!("adk-export-{}", std::process::id()));
        alterion_fs::create_dir_all(&dir).unwrap();
        export_pictures(&pres, &dir, "Deck", Export::Jpeg, 320).unwrap();
        export_pictures(&pres, &dir, "Vector", Export::Svg, 320).unwrap();
        let jpeg = alterion_fs::read(dir.join("Deck/Slide1.jpg")).unwrap();
        assert_eq!(&jpeg[..2], &[0xFF, 0xD8]);
        let svg = alterion_fs::read_to_string(dir.join("Vector/Slide1.svg")).unwrap();
        assert!(svg.starts_with("<svg"));
        let _ = alterion_fs::remove_dir_all(&dir);
    }

}
