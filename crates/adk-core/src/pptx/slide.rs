//! Slides and notes pages, in and out of their parts.

use crate::master::Background;
use crate::presentation::{LayoutRef, Notes, Slide};
use crate::shape::{NonVisual, Shape, ShapeProps, Sp};
use crate::text::TextBody;
use crate::xml::{self, Element};

use super::NS_A;
use super::package::{Package, PackageError, Rel, Rels, rel_type, relative_target, resolve};
use super::shape::{read_tree, write_tree};
use super::theme::{colour_element, solid_fill};

const NS_P: &str = "http://schemas.openxmlformats.org/presentationml/2006/main";
const NS_R: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
/// The children of `p:cSld`, in schema order.
const C_SLD_ORDER: [&str; 5] = ["bg", "spTree", "custDataLst", "controls", "extLst"];

/// The group properties every shape tree starts with.
fn tree_frame() -> Element {
    Element::new("p:spTree")
        .with_child(
            Element::new("p:nvGrpSpPr")
                .with_child(Element::new("p:cNvPr").with_attr("id", "1").with_attr("name", ""))
                .with_child(Element::new("p:cNvGrpSpPr"))
                .with_child(Element::new("p:nvPr")),
        )
        .with_child(Element::new("p:grpSpPr"))
}

/// The root of a slide with nothing on it, following its master's colours.
pub fn empty_slide() -> Element {
    page_root("p:sld")
}

fn page_root(name: &str) -> Element {
    Element::new(name)
        .with_attr("xmlns:a", NS_A)
        .with_attr("xmlns:r", NS_R)
        .with_attr("xmlns:p", NS_P)
        .with_child(Element::new("p:cSld").with_child(tree_frame()))
        .with_child(Element::new("p:clrMapOvr").with_child(Element::new("a:masterClrMapping")))
}

/// An empty copy of a layout's placeholder, for a new slide: the same
/// placeholder, its own id, nothing of its own so it inherits everything.
pub fn placeholder_copy(layout_shape: &Shape, id: u32) -> Shape {
    let nv = layout_shape.nv().cloned().unwrap_or_default();
    Shape::Sp(Sp {
        nv: NonVisual { id, name: nv.name, placeholder: nv.placeholder, ..NonVisual::default() },
        props: ShapeProps::default(),
        style: None,
        text: Some(TextBody::empty()),
        xml: None,
    })
}

fn background_element(background: &Background) -> Element {
    match background {
        Background::Fill(fill) => {
            let fill = match fill {
                crate::shape::Fill::None => Element::new("a:noFill"),
                crate::shape::Fill::Solid(colour) => solid_fill(colour),
                crate::shape::Fill::Other(e) => e.clone(),
            };
            Element::new("p:bg").with_child(Element::new("p:bgPr").with_child(fill).with_child(Element::new("a:effectLst")))
        }
        Background::Reference(reference) => {
            let mut bg_ref = Element::new("p:bgRef").with_attr("idx", reference.idx.to_string());
            if let Some(colour) = &reference.colour {
                bg_ref = bg_ref.with_child(colour_element(colour));
            }
            Element::new("p:bg").with_child(bg_ref)
        }
    }
}

/// Patch a page's tree (`p:sld`, `p:notes`) with its shapes and background.
pub(crate) fn write_page(root: &Element, tree: &[Shape], background: Option<&Background>) -> Element {
    let mut root = root.clone();
    let c_sld = root.ensure_child("cSld", &["cSld"]);
    // The background is written only when it is not what the tree says,
    // so one nobody changed keeps whatever the model does not name.
    let current = super::master::read_background(Some(c_sld));
    if current.as_ref() != background {
        c_sld.remove_children(&["bg"]);
        if let Some(background) = background {
            c_sld.set_child(background_element(background), &C_SLD_ORDER);
        }
    }
    if c_sld.child("spTree").is_none() {
        c_sld.set_child(tree_frame(), &C_SLD_ORDER);
    }
    let sp_tree = c_sld.child_mut("spTree").expect("just ensured");
    write_tree(sp_tree, tree);
    root
}

/// A slide's part, as bytes.
pub fn write_slide(slide: &Slide) -> Vec<u8> {
    let mut root = write_page(&slide.xml, &slide.tree, slide.background.as_ref());
    root.put_attr("show", slide.hidden.then(|| "0".to_string()));
    // The transition is written only when it differs from what the tree
    // says, so one nobody touched keeps its 2010 effect and fallback.
    if super::transition::read(&root) != slide.transition {
        super::transition::write(&mut root, slide.transition.as_ref());
    }
    // So is the animation tree: one nobody touched keeps what the effect
    // list does not hold.
    if super::timing::read(&root) != slide.timing {
        super::timing::write(&mut root, slide.timing.as_ref());
    }
    if let Some(c_sld) = root.child_mut("cSld") {
        c_sld.put_attr("name", slide.name.clone());
    }
    xml::Document::new(root).to_bytes()
}

pub fn write_notes(notes: &Notes) -> Vec<u8> {
    xml::Document::new(write_page(&notes.xml, &notes.tree, None)).to_bytes()
}

/// Read a notes page.
pub fn read_notes(package: &Package, part: &str) -> Result<Notes, PackageError> {
    let root = package.xml(part)?.root;
    let tree = root.find(&["cSld", "spTree"]).map(read_tree).unwrap_or_default();
    let mut notes = Notes { part: part.to_string(), tree, rels: package.rels_of(part)?, xml: root, loaded: None };
    notes.loaded = Some(write_notes(&notes));
    Ok(notes)
}

/// A new notes page for a slide: the slide's picture and an empty body.
pub fn new_notes(part: &str, slide_part: &str, master_part: &str) -> Notes {
    let placeholder = |id: u32, name: &str, kind: &str, idx: Option<u32>, text: bool| {
        Shape::Sp(Sp {
            nv: NonVisual {
                id,
                name: name.to_string(),
                placeholder: Some(crate::shape::Placeholder { kind: kind.to_string(), idx }),
                ..NonVisual::default()
            },
            text: text.then(TextBody::empty),
            ..Sp::default()
        })
    };
    let mut rels = Rels::default();
    rels.add(rel_type::NOTES_MASTER, relative_target(part, master_part));
    rels.add(rel_type::SLIDE, relative_target(part, slide_part));
    Notes {
        part: part.to_string(),
        tree: vec![
            placeholder(2, "Slide Image Placeholder 1", "sldImg", None, false),
            placeholder(3, "Notes Placeholder 2", "body", Some(1), true),
        ],
        rels,
        xml: page_root("p:notes"),
        loaded: None,
    }
}

/// Read a slide; `layout` finds which layout a part is.
pub fn read_slide(
    package: &Package,
    part: &str,
    id: u32,
    layout: &dyn Fn(&str) -> Option<LayoutRef>,
) -> Result<Slide, PackageError> {
    let root = package.xml(part)?.root;
    let rels = package.rels_of(part)?;
    let layout_ref = rels.first_of("slideLayout").and_then(|rel| layout(&resolve(part, &rel.target))).unwrap_or_default();
    let notes = match rels.first_of("notesSlide") {
        Some(rel) => read_notes(package, &resolve(part, &rel.target)).ok(),
        None => None,
    };
    let c_sld = root.child("cSld");
    let mut slide = Slide {
        id,
        part: part.to_string(),
        layout: layout_ref,
        name: c_sld.and_then(|c| c.attr("name")).map(String::from),
        tree: c_sld.and_then(|c| c.child("spTree")).map(read_tree).unwrap_or_default(),
        background: super::master::read_background(c_sld),
        hidden: root.attr_bool("show") == Some(false),
        transition: super::transition::read(&root),
        timing: super::timing::read(&root),
        notes,
        rels,
        xml: root,
        loaded: None,
    };
    slide.loaded = Some(write_slide(&slide));
    Ok(slide)
}

/// A slide's relationships as they must be written: pointing at its notes
/// page where it has one, whatever it pointed at before.
pub fn slide_rels(slide: &Slide) -> Rels {
    let mut rels = slide.rels.clone();
    let existing = rels.items.iter().position(|rel| rel_type::is(&rel.kind, "notesSlide"));
    match (&slide.notes, existing) {
        (Some(notes), Some(at)) => rels.items[at].target = relative_target(&slide.part, &notes.part),
        (Some(notes), None) => {
            rels.add(rel_type::NOTES_SLIDE, relative_target(&slide.part, &notes.part));
        }
        (None, Some(at)) => {
            rels.items.remove(at);
        }
        (None, None) => {}
    }
    rels
}

/// A notes page's relationships, pointing back at the slide it belongs to.
pub fn notes_rels(notes: &Notes, slide_part: &str) -> Rels {
    let mut rels = notes.rels.clone();
    let target = relative_target(&notes.part, slide_part);
    if let Some(rel) = rels.items.iter_mut().find(|rel| rel_type::is(&rel.kind, "slide")) {
        rel.target = target;
    } else {
        let id = rels.free_id();
        rels.items.push(Rel { id, kind: rel_type::SLIDE.into(), target, external: false });
    }
    rels
}
