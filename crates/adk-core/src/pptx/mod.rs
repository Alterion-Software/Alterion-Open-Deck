//! `.pptx`, `.potx` and `.ppsx`, read and written.
//!
//! The rule from day one: **the writer never loses what the reader did not
//! understand.** Every part this crate does not model is written back byte
//! for byte. A modelled part that nothing changed is written back byte for
//! byte too: each slide remembers what the writer made of it as it was read,
//! and while the writer still makes the same, the original part goes out.
//! A part that did change is written by patching the tree it was read from,
//! so the elements nobody modelled come back where they were.

pub mod chart;
pub mod diagram;
pub mod master;
pub mod package;
pub mod picture;
pub mod shape;
pub mod slide;
pub mod table;
pub mod text;
pub mod theme;
pub mod timing;
pub mod transition;

use std::collections::HashMap;
use std::sync::Arc;

use crate::potx::DeckKind;
use crate::presentation::{LayoutRef, Presentation, Properties};
use crate::sections::Section;
use crate::units::{Emu, Size};
use crate::xml::{self, Element, Node};

use package::{CONTENT_TYPES, ContentTypes, Package, PackageError, Rels, content_type_for, rel_type, rels_name, resolve};

/// The DrawingML main namespace.
pub const NS_A: &str = "http://schemas.openxmlformats.org/drawingml/2006/main";

/// The children of `p:presentation`, in schema order.
const PRESENTATION_ORDER: [&str; 14] = [
    "sldMasterIdLst", "notesMasterIdLst", "handoutMasterIdLst", "sldIdLst", "sldSz", "notesSz", "smartTags",
    "embeddedFontLst", "custShowLst", "photoAlbum", "custDataLst", "kinsoku", "defaultTextStyle", "modifyVerifier",
];

/// Why a file could not be opened or saved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error(pub String);

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl From<PackageError> for Error {
    fn from(e: PackageError) -> Self {
        Error(e.0)
    }
}

fn size_of(element: Option<&Element>, fallback: Size) -> Size {
    match element {
        Some(e) => Size { cx: Emu(e.attr_i64("cx").unwrap_or(fallback.cx.0)), cy: Emu(e.attr_i64("cy").unwrap_or(fallback.cy.0)) },
        None => fallback,
    }
}

fn read_sections(root: &Element) -> Vec<Section> {
    let Some(ext_list) = root.child("extLst") else { return Vec::new() };
    ext_list
        .children_named("ext")
        .filter_map(|ext| ext.child("sectionLst"))
        .flat_map(|list| list.children_named("section"))
        .map(|section| Section {
            name: section.attr("name").unwrap_or_default().to_string(),
            id: section.attr("id").unwrap_or_default().to_string(),
            slide_ids: section
                .child("sldIdLst")
                .map(|ids| ids.children_named("sldId").filter_map(|s| s.attr_i64("id")).map(|id| id as u32).collect())
                .unwrap_or_default(),
        })
        .collect()
}

fn read_properties(package: &Package) -> Properties {
    let Ok(core) = package.xml("docProps/core.xml") else { return Properties::default() };
    let field = |name: &str| core.root.child(name).map(|e| e.text()).unwrap_or_default();
    Properties { title: field("title"), creator: field("creator") }
}

/// Read a presentation from the bytes of a `.pptx`, `.potx` or `.ppsx`.
pub fn read(bytes: &[u8]) -> Result<Presentation, Error> {
    let package = Package::from_zip(bytes)?;
    let root_rels = package.rels_of("")?;
    let main_part = root_rels
        .first_of("officeDocument")
        .map(|rel| resolve("", &rel.target))
        .ok_or_else(|| Error("this file has no presentation in it".into()))?;
    let kind = package
        .get(CONTENT_TYPES)
        .and_then(|bytes| ContentTypes::parse(bytes).ok())
        .and_then(|types| types.of(&main_part).and_then(DeckKind::from_content_type))
        .unwrap_or(DeckKind::Presentation);
    let root = package.xml(&main_part)?.root;
    let rels = package.rels_of(&main_part)?;

    // Masters, and the themes they use, each theme read once.
    let mut themes = Vec::new();
    let mut theme_index: HashMap<String, usize> = HashMap::new();
    let mut masters = Vec::new();
    for id in root.find(&["sldMasterIdLst"]).into_iter().flat_map(|l| l.children_named("sldMasterId")) {
        let Some(rel) = id.attr("r:id").and_then(|r| rels.get(r)) else { continue };
        let part = resolve(&main_part, &rel.target);
        let master_rels = package.rels_of(&part)?;
        let theme_part = master_rels.first_of("theme").map(|r| resolve(&part, &r.target));
        let index = match theme_part {
            Some(theme_part) => match theme_index.get(&theme_part) {
                Some(index) => *index,
                None => {
                    let doc = package.xml(&theme_part)?;
                    themes.push(theme::read_theme(&doc.root, &theme_part));
                    theme_index.insert(theme_part, themes.len() - 1);
                    themes.len() - 1
                }
            },
            None => {
                themes.push(crate::theme::BUILT_IN[0].theme());
                themes.len() - 1
            }
        };
        masters.push(master::read_master(&package, &part, index)?);
    }
    if masters.is_empty() {
        return Err(Error("this presentation has no slide master".into()));
    }

    let layout_of = |part: &str| {
        masters.iter().enumerate().find_map(|(m, master)| {
            master.layouts.iter().position(|l| l.part == part).map(|l| LayoutRef { master: m, layout: l })
        })
    };
    let mut slides = Vec::new();
    let mut slide_parts = Vec::new();
    for id in root.find(&["sldIdLst"]).into_iter().flat_map(|l| l.children_named("sldId")) {
        let Some(rel) = id.attr("r:id").and_then(|r| rels.get(r)) else { continue };
        let part = resolve(&main_part, &rel.target);
        let slide = slide::read_slide(&package, &part, id.attr_i64("id").unwrap_or(0) as u32, &layout_of)?;
        slide_parts.push(rels_name(&part));
        if let Some(notes) = &slide.notes {
            slide_parts.push(notes.part.clone());
            slide_parts.push(rels_name(&notes.part));
        }
        slide_parts.push(part);
        slides.push(Arc::new(slide));
    }

    let notes_master = rels.first_of("notesMaster").map(|rel| resolve(&main_part, &rel.target));
    Ok(Presentation {
        slide_size: size_of(root.child("sldSz"), Size::WIDESCREEN),
        notes_size: size_of(root.child("notesSz"), Size { cx: Emu(6_858_000), cy: Emu(9_144_000) }),
        slides,
        masters,
        themes,
        default_text_style: root.child("defaultTextStyle").cloned(),
        sections: read_sections(&root),
        props: read_properties(&package),
        main_part,
        kind,
        xml: root,
        rels,
        notes_master,
        slide_parts,
        package,
        master_view: false,
        stash: None,
    })
}

/// `presentation.xml` and its relationships, as they must be written for
/// the slides there are now.
fn write_main(pres: &Presentation) -> (Element, Rels) {
    let mut rels = pres.rels.clone();
    // Each slide's relationship, the one it had where it had one.
    let mut slide_rel = Vec::with_capacity(pres.slides.len());
    for slide in &pres.slides {
        let target = package::relative_target(&pres.main_part, &slide.part);
        let id = match rels.items.iter().find(|r| rel_type::is(&r.kind, "slide") && r.target == target) {
            Some(rel) => rel.id.clone(),
            None => rels.add(rel_type::SLIDE, target),
        };
        slide_rel.push(id);
    }
    rels.items.retain(|rel| !rel_type::is(&rel.kind, "slide") || slide_rel.contains(&rel.id));

    let mut root = pres.xml.clone();
    let old_list = root.child("sldIdLst").cloned();
    let mut list = old_list.clone().unwrap_or_else(|| Element::new("p:sldIdLst"));
    list.children.clear();
    for (slide, rel) in pres.slides.iter().zip(&slide_rel) {
        let existing = old_list
            .as_ref()
            .and_then(|l| l.children_named("sldId").find(|s| s.attr_i64("id") == Some(i64::from(slide.id))))
            .cloned();
        let mut entry = existing.unwrap_or_else(|| Element::new("p:sldId"));
        entry.set_attr("id", slide.id.to_string());
        entry.set_attr("r:id", rel.clone());
        list.children.push(Node::Element(entry));
    }
    patch_sections(&mut root, pres);
    if pres.slides.is_empty() {
        root.remove_children(&["sldIdLst"]);
    } else {
        root.set_child(list, &PRESENTATION_ORDER);
    }
    let size = root.ensure_child("sldSz", &PRESENTATION_ORDER);
    size.set_attr("cx", pres.slide_size.cx.0.to_string());
    size.set_attr("cy", pres.slide_size.cy.0.to_string());
    (root, rels)
}

/// Write `p14:sectionLst` from the model's sections, each listing its
/// slides in deck order (see [`crate::sections::owners`]). With no sections
/// the list goes. PowerPoint repairs a file whose sections name a slide
/// that is not there.
fn patch_sections(root: &mut Element, pres: &Presentation) {
    const URI: &str = "{521415D9-36F7-43E2-AB2F-B90AF26B5E84}";
    const P14: &str = "http://schemas.microsoft.com/office/powerpoint/2010/main";
    let holds_list = |e: &Element| e.child("sectionLst").is_some();
    if pres.sections.is_empty() {
        if let Some(ext_list) = root.child_mut("extLst") {
            ext_list.children.retain(|n| !matches!(n, Node::Element(e) if holds_list(e)));
            if ext_list.elements().next().is_none() {
                root.remove_children(&["extLst"]);
            }
        }
        return;
    }
    let owner = crate::sections::owners(pres);
    let mut list = Element::new("p14:sectionLst").with_attr("xmlns:p14", P14);
    for (index, section) in pres.sections.iter().enumerate() {
        let mut ids = Element::new("p14:sldIdLst");
        for (slide, _) in pres.slides.iter().zip(&owner).filter(|(_, o)| **o == index) {
            ids.children.push(Node::Element(Element::new("p14:sldId").with_attr("id", slide.id.to_string())));
        }
        let mut e = Element::new("p14:section").with_attr("name", section.name.clone());
        if !section.id.is_empty() {
            e.set_attr("id", section.id.clone());
        }
        e.children.push(Node::Element(ids));
        list.children.push(Node::Element(e));
    }
    let ext_list = root.ensure_child("extLst", &["extLst"]);
    let prefix = ext_list.elements().next().map(|e| e.name.split(':').next().unwrap_or("p").to_string()).unwrap_or_else(|| "p".into());
    let at = ext_list.elements().position(holds_list);
    match at {
        Some(i) => {
            let ext = ext_list.elements_mut().nth(i).expect("found above");
            ext.children.retain(|n| !matches!(n, Node::Element(e) if e.is("sectionLst")));
            ext.children.push(Node::Element(list));
        }
        None => {
            let mut ext = Element::new(format!("{prefix}:ext")).with_attr("uri", URI);
            ext.children.push(Node::Element(list));
            ext_list.children.push(Node::Element(ext));
        }
    }
}

/// What to write for a part whose model may or may not have changed: the
/// bytes it was read as when the writer still makes what it made then.
fn unchanged_or<'a>(original: Option<&'a [u8]>, loaded: Option<&Vec<u8>>, now: &'a [u8]) -> &'a [u8] {
    match (original, loaded) {
        (Some(original), Some(loaded)) if loaded.as_slice() == now => original,
        _ => now,
    }
}

/// Relationships: the original bytes when they say the same.
fn rels_bytes(package: &Package, part: &str, rels: &Rels) -> Option<Vec<u8>> {
    let name = rels_name(part);
    let original = package.get(&name);
    if let Some(bytes) = original
        && Rels::parse(bytes).is_ok_and(|parsed| &parsed == rels)
    {
        return Some(bytes.to_vec());
    }
    (!rels.items.is_empty()).then(|| rels.to_bytes())
}

/// Write a presentation as the bytes of a file of `kind`.
pub fn write(pres: &Presentation, kind: DeckKind) -> Result<Vec<u8>, Error> {
    let mut out = Package::default();
    let regenerated = |name: &str| {
        name == CONTENT_TYPES
            || name == pres.main_part
            || name == rels_name(&pres.main_part)
            || pres.slide_parts.iter().any(|p| p == name)
    };
    for part in &pres.package.parts {
        if !regenerated(&part.name) {
            out.parts.push(part.clone());
        }
    }

    // The main part and its relationships.
    let (main, main_rels) = write_main(pres);
    let main_bytes = match pres.package.get(&pres.main_part) {
        Some(original) if main == pres.xml => original.to_vec(),
        _ => xml::Document::new(main).to_bytes(),
    };
    out.put(&pres.main_part, main_bytes);
    if let Some(bytes) = rels_bytes(&pres.package, &pres.main_part, &main_rels) {
        out.put(&rels_name(&pres.main_part), bytes);
    }

    for slide in &pres.slides {
        let now = slide::write_slide(slide);
        let bytes = unchanged_or(pres.package.get(&slide.part), slide.loaded.as_ref(), &now).to_vec();
        out.put(&slide.part, bytes);
        if let Some(bytes) = rels_bytes(&pres.package, &slide.part, &slide::slide_rels(slide)) {
            out.put(&rels_name(&slide.part), bytes);
        }
        if let Some(notes) = &slide.notes {
            let now = slide::write_notes(notes);
            let bytes = unchanged_or(pres.package.get(&notes.part), notes.loaded.as_ref(), &now).to_vec();
            out.put(&notes.part, bytes);
            if let Some(bytes) = rels_bytes(&pres.package, &notes.part, &slide::notes_rels(notes, &slide.part)) {
                out.put(&rels_name(&notes.part), bytes);
            }
        }
    }

    // Content types: the original list, less the parts that are gone, plus
    // the ones that are new, with the main part saying what kind this is.
    let original_types = pres.package.get(CONTENT_TYPES);
    let mut types = original_types.and_then(|b| ContentTypes::parse(b).ok()).unwrap_or_else(ContentTypes::empty);
    let present: Vec<String> = out.parts.iter().map(|p| p.name.to_ascii_lowercase()).collect();
    types.keep_only(&|name| present.contains(&name.to_ascii_lowercase()));
    types.ensure_default("rels", package::content_type::RELATIONSHIPS);
    types.ensure_default("xml", "application/xml");
    for name in out.parts.iter().map(|p| p.name.clone()).collect::<Vec<_>>() {
        if types.of(&name).is_none_or(|t| t == "application/xml")
            && let Some(content_type) = content_type_for(&name)
        {
            types.set_override(&name, content_type);
        }
        let ext = name.rsplit('.').next().unwrap_or_default().to_ascii_lowercase();
        if let Some((_, image)) = crate::picture::FORMATS.iter().find(|(e, _)| *e == ext) {
            types.ensure_default(&ext, image);
        }
        if let Some((_, media)) = crate::media::FORMATS.iter().find(|(e, _)| *e == ext) {
            types.ensure_default(&ext, media);
        }
        if ext == "xlsx" {
            types.ensure_default(&ext, crate::chart::WORKBOOK_CONTENT_TYPE);
        }
    }
    types.set_override(&pres.main_part, kind.content_type());
    let type_bytes = match original_types {
        Some(original) if ContentTypes::parse(original).is_ok_and(|o| o.root == types.root) => original.to_vec(),
        _ => types.to_bytes(),
    };
    out.parts.retain(|p| p.name != CONTENT_TYPES);
    out.parts.insert(0, package::Part { name: CONTENT_TYPES.into(), data: type_bytes.into() });
    Ok(out.to_zip()?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unchanged_bytes_are_kept_only_while_nothing_changed() {
        let original: &[u8] = b"original";
        let loaded = b"made".to_vec();
        assert_eq!(unchanged_or(Some(original), Some(&loaded), b"made"), b"original");
        assert_eq!(unchanged_or(Some(original), Some(&loaded), b"changed"), b"changed");
        assert_eq!(unchanged_or(None, None, b"new"), b"new");
    }
}
