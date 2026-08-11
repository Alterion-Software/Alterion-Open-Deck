//! The presentation: its slides, masters and themes, and the package they
//! came from.
//!
//! Slides are held behind `Arc`, so an undo snapshot is a list of pointers
//! and only the slide an edit touches is copied (`Arc::make_mut`).

use std::sync::Arc;

use crate::master::Master;
use crate::pptx::package::{Package, Rel, Rels, rel_type};
use crate::sections::Section;
use crate::shape::{Placeholder, Shape, max_id};
use crate::text::TextBody;
use crate::theme::Theme;
use crate::timing::Timing;
use crate::transition::Transition;
use crate::units::Size;
use crate::xml::Element;

/// Which layout of which master a slide follows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct LayoutRef {
    pub master: usize,
    pub layout: usize,
}

/// A notes page: its part and its shapes, the body placeholder among them.
#[derive(Debug, Clone, PartialEq)]
pub struct Notes {
    pub part: String,
    pub tree: Vec<Shape>,
    pub rels: Rels,
    pub xml: Element,
    /// What the writer made of this page as it was read; see `Slide::loaded`.
    pub loaded: Option<Vec<u8>>,
}

impl Notes {
    /// The text body of the notes placeholder, the one the notes pane edits.
    pub fn body(&self) -> Option<&TextBody> {
        self.tree.iter().find(|shape| shape.placeholder().is_some_and(|ph| ph.kind == "body")).and_then(Shape::text)
    }

    pub fn body_mut(&mut self) -> Option<&mut TextBody> {
        self.tree
            .iter_mut()
            .find(|shape| shape.placeholder().is_some_and(|ph| ph.kind == "body"))
            .and_then(Shape::text_or_new)
    }

    pub fn text(&self) -> String {
        self.body().map(TextBody::plain_text).unwrap_or_default()
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Slide {
    /// `p:sldId id`: stable for the life of the file, which is what tools
    /// and collaboration address a slide by.
    pub id: u32,
    pub part: String,
    pub layout: LayoutRef,
    /// `p:cSld name`, which is rarely set.
    pub name: Option<String>,
    pub tree: Vec<Shape>,
    pub background: Option<crate::master::Background>,
    /// `show="0"`.
    pub hidden: bool,
    pub transition: Option<Transition>,
    pub timing: Option<Timing>,
    pub notes: Option<Notes>,
    pub rels: Rels,
    /// The slide's whole tree as read, which the writer patches.
    pub xml: Element,
    /// The bytes the writer made of this slide when it was read. While it
    /// still makes the same, nothing changed and the original part is written
    /// back instead, byte for byte.
    pub loaded: Option<Vec<u8>>,
}

impl Slide {
    /// The title placeholder's text, which the thumbnails' tooltips and the
    /// outline show.
    pub fn title(&self) -> Option<String> {
        self.tree
            .iter()
            .find(|shape| shape.placeholder().is_some_and(Placeholder::is_title))
            .and_then(Shape::text)
            .map(TextBody::plain_text)
            .filter(|text| !text.trim().is_empty())
    }

    pub fn shape(&self, id: u32) -> Option<&Shape> {
        self.tree.iter().find(|shape| shape.id() == Some(id))
    }

    pub fn shape_mut(&mut self, id: u32) -> Option<&mut Shape> {
        self.tree.iter_mut().find(|shape| shape.id() == Some(id))
    }

    pub fn next_shape_id(&self) -> u32 {
        max_id(&self.tree) + 1
    }

    pub fn notes_text(&self) -> String {
        self.notes.as_ref().map(Notes::text).unwrap_or_default()
    }
}

/// `docProps/core.xml`, as far as the Info page shows it.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Properties {
    pub title: String,
    pub creator: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Presentation {
    pub slide_size: Size,
    pub notes_size: Size,
    pub slides: Vec<Arc<Slide>>,
    pub masters: Vec<Master>,
    pub themes: Vec<Theme>,
    /// `p:defaultTextStyle`, the bottom of every text inheritance chain.
    pub default_text_style: Option<Element>,
    pub sections: Vec<Section>,
    pub props: Properties,
    /// Every part of the file, as read.
    pub package: Package,
    /// The main part's name (`ppt/presentation.xml`), tree and relationships.
    pub main_part: String,
    pub xml: Element,
    pub rels: Rels,
    /// The notes master, which a new notes page has to point at.
    pub notes_master: Option<String>,
    /// Whether the file was a presentation, a template or a show.
    pub kind: crate::potx::DeckKind,
    /// The slide and notes parts (and their relationships) the file had.
    /// The writer makes these from the model, so a slide deleted here is
    /// gone from the file.
    pub slide_parts: Vec<String>,
    /// Slide Master view: the slides stand for the masters and layouts, and
    /// are drawn without the shapes of a master or layout under them.
    pub master_view: bool,
    /// While in Slide Master view: the real slides and sections, put back
    /// when it closes. Kept here so undo carries them with the rest.
    pub stash: Option<Arc<Stash>>,
}

/// The real slides and sections, kept aside while Slide Master view shows.
pub type Stash = (Vec<Arc<Slide>>, Vec<Section>);

/// Why a slide operation could not be done.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SlideError {
    NoSuchSlide,
    NoSuchLayout,
}

impl Presentation {
    pub fn slide(&self, index: usize) -> Option<&Slide> {
        self.slides.get(index).map(Arc::as_ref)
    }

    /// A slide to change. Copied first if an undo snapshot still shares it.
    pub fn slide_mut(&mut self, index: usize) -> Option<&mut Slide> {
        self.slides.get_mut(index).map(Arc::make_mut)
    }

    pub fn index_of(&self, id: u32) -> Option<usize> {
        self.slides.iter().position(|slide| slide.id == id)
    }

    pub fn master_of(&self, slide: &Slide) -> Option<&Master> {
        self.masters.get(slide.layout.master)
    }

    pub fn layout_of(&self, slide: &Slide) -> Option<&crate::master::Layout> {
        self.master_of(slide).and_then(|master| master.layouts.get(slide.layout.layout))
    }

    pub fn theme_of(&self, slide: &Slide) -> Option<&Theme> {
        self.master_of(slide).and_then(|master| self.themes.get(master.theme))
    }

    /// Every layout, as `(reference, name)`, for the New Slide gallery.
    pub fn layouts(&self) -> Vec<(LayoutRef, String)> {
        let mut out = Vec::new();
        for (m, master) in self.masters.iter().enumerate() {
            for (l, layout) in master.layouts.iter().enumerate() {
                out.push((LayoutRef { master: m, layout: l }, layout.name.clone()));
            }
        }
        out
    }

    /// A part name not yet used, from a pattern with one `{}` for a number.
    pub fn free_part(&self, pattern: &str) -> String {
        let taken = |name: &str| {
            self.package.get(name).is_some()
                || self.slides.iter().any(|s| s.part == name || s.notes.as_ref().is_some_and(|n| n.part == name))
        };
        (1..).map(|n| pattern.replace("{}", &n.to_string())).find(|name| !taken(name)).expect("an unbounded range")
    }

    fn next_slide_id(&self) -> u32 {
        // Slide ids start at 256 and must stay under 2147483648.
        self.slides.iter().map(|s| s.id).max().map_or(256, |id| id + 1)
    }

    /// A new slide after `after` (at the start when `None`), following
    /// `layout`, with an empty copy of each of the layout's content
    /// placeholders, as PowerPoint makes one. Returns its index.
    pub fn add_slide(&mut self, layout: LayoutRef, after: Option<usize>) -> Result<usize, SlideError> {
        let layout_def = self
            .masters
            .get(layout.master)
            .and_then(|m| m.layouts.get(layout.layout))
            .ok_or(SlideError::NoSuchLayout)?;
        let part = self.free_part("ppt/slides/slide{}.xml");
        let mut tree = Vec::new();
        let mut id = 2;
        for shape in &layout_def.tree {
            let Some(ph) = shape.placeholder() else { continue };
            // Dates, footers and slide numbers appear only when Header and
            // Footer turns them on.
            if matches!(ph.kind.as_str(), "dt" | "ftr" | "sldNum" | "hdr") {
                continue;
            }
            tree.push(crate::pptx::slide::placeholder_copy(shape, id));
            id += 1;
        }
        let target = crate::pptx::package::relative_target(&part, &layout_def.part);
        let mut rels = Rels::default();
        rels.items.push(Rel { id: "rId1".into(), kind: rel_type::SLIDE_LAYOUT.into(), target, external: false });
        let slide = Slide {
            id: self.next_slide_id(),
            part,
            layout,
            name: None,
            tree,
            background: None,
            hidden: false,
            transition: None,
            timing: None,
            notes: None,
            rels,
            xml: crate::pptx::slide::empty_slide(),
            loaded: None,
        };
        let at = after.map_or(0, |after| (after + 1).min(self.slides.len()));
        self.slides.insert(at, Arc::new(slide));
        Ok(at)
    }

    /// A copy of a slide straight after it, notes and all. Returns its index.
    pub fn duplicate_slide(&mut self, index: usize) -> Result<usize, SlideError> {
        let mut copy = self.slide(index).ok_or(SlideError::NoSuchSlide)?.clone();
        copy.id = self.next_slide_id();
        copy.part = self.free_part("ppt/slides/slide{}.xml");
        copy.loaded = None;
        if let Some(notes) = copy.notes.as_mut() {
            notes.part = self.free_part("ppt/notesSlides/notesSlide{}.xml");
            notes.loaded = None;
        }
        self.slides.insert(index + 1, Arc::new(copy));
        Ok(index + 1)
    }

    pub fn delete_slide(&mut self, index: usize) -> Result<Arc<Slide>, SlideError> {
        if index >= self.slides.len() {
            return Err(SlideError::NoSuchSlide);
        }
        Ok(self.slides.remove(index))
    }

    /// Move the slide at `from` so it ends up at `to`.
    pub fn move_slide(&mut self, from: usize, to: usize) -> Result<(), SlideError> {
        if from >= self.slides.len() {
            return Err(SlideError::NoSuchSlide);
        }
        let slide = self.slides.remove(from);
        self.slides.insert(to.min(self.slides.len()), slide);
        Ok(())
    }

    /// Set a slide's notes text, making its notes page if it has none.
    pub fn set_notes(&mut self, index: usize, text: &str) -> Result<(), SlideError> {
        let needs_page = self.slide(index).ok_or(SlideError::NoSuchSlide)?.notes.is_none();
        if needs_page {
            if text.is_empty() {
                return Ok(());
            }
            let part = self.free_part("ppt/notesSlides/notesSlide{}.xml");
            let master = self.ensure_notes_master();
            let slide_part = self.slides[index].part.clone();
            let notes = crate::pptx::slide::new_notes(&part, &slide_part, &master);
            self.slide_mut(index).expect("checked above").notes = Some(notes);
        }
        let slide = self.slide_mut(index).expect("checked above");
        if let Some(body) = slide.notes.as_mut().and_then(Notes::body_mut) {
            body.set_plain_text(text);
        }
        Ok(())
    }

    /// The notes master's part, writing a plain one into the package when the
    /// file has none.
    fn ensure_notes_master(&mut self) -> String {
        if let Some(part) = &self.notes_master {
            return part.clone();
        }
        let theme_part = self.free_part("ppt/theme/theme{}.xml");
        let part = crate::templates::add_notes_master(self, &theme_part);
        self.notes_master = Some(part.clone());
        part
    }
}
