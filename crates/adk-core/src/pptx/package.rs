//! The Open Packaging container: the zip, its parts, their relationships and
//! content types.

use std::io::{Cursor, Read, Write};

use crate::xml::{self, Element};

/// One part of the package, by name (no leading slash), and its bytes as
/// they were read. Shared, so a copy of the deck kept for undo does not copy
/// every picture in it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Part {
    pub name: String,
    pub data: std::sync::Arc<Vec<u8>>,
}

/// Every part of a file, in the order the zip held them.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Package {
    pub parts: Vec<Part>,
}

/// Relationship types, by what they point at.
pub mod rel_type {
    const BASE: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/";
    pub const OFFICE_DOCUMENT: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument";
    pub const SLIDE: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide";
    pub const SLIDE_LAYOUT: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideLayout";
    pub const SLIDE_MASTER: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideMaster";
    pub const NOTES_SLIDE: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/notesSlide";
    pub const NOTES_MASTER: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/notesMaster";
    pub const THEME: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/theme";
    pub const IMAGE: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/image";
    pub const CORE_PROPERTIES: &str =
        "http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties";
    pub const EXTENDED_PROPERTIES: &str =
        "http://schemas.openxmlformats.org/officeDocument/2006/relationships/extended-properties";

    /// Whether `kind` is `name` in the transitional namespace or the strict
    /// one (`http://purl.oclc.org/ooxml/officeDocument/relationships/...`).
    pub fn is(kind: &str, name: &str) -> bool {
        kind.strip_prefix(BASE).or_else(|| kind.rsplit_once('/').map(|(_, last)| last)) == Some(name)
    }
}

/// The content types of the parts this crate writes itself.
pub mod content_type {
    pub const SLIDE: &str = "application/vnd.openxmlformats-officedocument.presentationml.slide+xml";
    pub const NOTES_SLIDE: &str = "application/vnd.openxmlformats-officedocument.presentationml.notesSlide+xml";
    pub const NOTES_MASTER: &str = "application/vnd.openxmlformats-officedocument.presentationml.notesMaster+xml";
    pub const SLIDE_LAYOUT: &str = "application/vnd.openxmlformats-officedocument.presentationml.slideLayout+xml";
    pub const SLIDE_MASTER: &str = "application/vnd.openxmlformats-officedocument.presentationml.slideMaster+xml";
    pub const THEME: &str = "application/vnd.openxmlformats-officedocument.theme+xml";
    pub const RELATIONSHIPS: &str = "application/vnd.openxmlformats-package.relationships+xml";
    pub const CORE: &str = "application/vnd.openxmlformats-package.core-properties+xml";
    pub const EXTENDED: &str = "application/vnd.openxmlformats-officedocument.extended-properties+xml";
    pub const PRES_PROPS: &str = "application/vnd.openxmlformats-officedocument.presentationml.presProps+xml";
    pub const VIEW_PROPS: &str = "application/vnd.openxmlformats-officedocument.presentationml.viewProps+xml";
    pub const TABLE_STYLES: &str = "application/vnd.openxmlformats-officedocument.presentationml.tableStyles+xml";
}

/// The content type a part this crate may write has, from its name.
pub fn content_type_for(name: &str) -> Option<&'static str> {
    let file = name.rsplit('/').next().unwrap_or(name);
    let stem = file.trim_end_matches(".xml").trim_end_matches(|c: char| c.is_ascii_digit());
    Some(match stem {
        "slide" => content_type::SLIDE,
        "notesSlide" => content_type::NOTES_SLIDE,
        "notesMaster" => content_type::NOTES_MASTER,
        "slideLayout" => content_type::SLIDE_LAYOUT,
        "slideMaster" => content_type::SLIDE_MASTER,
        "theme" => content_type::THEME,
        "core" => content_type::CORE,
        "app" => content_type::EXTENDED,
        "presProps" => content_type::PRES_PROPS,
        "viewProps" => content_type::VIEW_PROPS,
        "tableStyles" => content_type::TABLE_STYLES,
        "comment" => crate::comments::CONTENT_TYPE,
        "chart" => crate::chart::CONTENT_TYPE,
        "commentAuthors" => crate::comments::AUTHORS_CONTENT_TYPE,
        _ => return None,
    })
}

/// One relationship.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rel {
    pub id: String,
    pub kind: String,
    /// As written: relative to the part's folder unless `external`.
    pub target: String,
    pub external: bool,
}

/// A part's relationships.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Rels {
    pub items: Vec<Rel>,
}

impl Rels {
    pub fn parse(bytes: &[u8]) -> Result<Self, xml::XmlError> {
        let doc = xml::parse(bytes)?;
        let items = doc
            .root
            .children_named("Relationship")
            .map(|r| Rel {
                id: r.attr("Id").unwrap_or_default().to_string(),
                kind: r.attr("Type").unwrap_or_default().to_string(),
                target: r.attr("Target").unwrap_or_default().to_string(),
                external: r.attr("TargetMode") == Some("External"),
            })
            .collect();
        Ok(Rels { items })
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        let mut root = Element::new("Relationships")
            .with_attr("xmlns", "http://schemas.openxmlformats.org/package/2006/relationships");
        for rel in &self.items {
            let mut item = Element::new("Relationship")
                .with_attr("Id", rel.id.clone())
                .with_attr("Type", rel.kind.clone())
                .with_attr("Target", rel.target.clone());
            if rel.external {
                item.set_attr("TargetMode", "External");
            }
            root.children.push(xml::Node::Element(item));
        }
        xml::Document::new(root).to_bytes()
    }

    pub fn get(&self, id: &str) -> Option<&Rel> {
        self.items.iter().find(|rel| rel.id == id)
    }

    /// The first relationship of a type, by its last name (`slideLayout`).
    pub fn first_of(&self, kind: &str) -> Option<&Rel> {
        self.items.iter().find(|rel| rel_type::is(&rel.kind, kind))
    }

    /// An id not yet used: `rId` and one more than the highest number.
    pub fn free_id(&self) -> String {
        let highest = self
            .items
            .iter()
            .filter_map(|rel| rel.id.strip_prefix("rId").and_then(|n| n.parse::<u32>().ok()))
            .max()
            .unwrap_or(0);
        format!("rId{}", highest + 1)
    }

    /// Add a relationship and return its id.
    pub fn add(&mut self, kind: &str, target: String) -> String {
        let id = self.free_id();
        self.items.push(Rel { id: id.clone(), kind: kind.to_string(), target, external: false });
        id
    }
}

/// The relationships part of a part: `ppt/slides/_rels/slide1.xml.rels`.
pub fn rels_name(part: &str) -> String {
    match part.rsplit_once('/') {
        Some((dir, file)) => format!("{dir}/_rels/{file}.rels"),
        None => format!("_rels/{part}.rels"),
    }
}

/// The part a relative target from `from` names, with `..` resolved.
pub fn resolve(from: &str, target: &str) -> String {
    if let Some(absolute) = target.strip_prefix('/') {
        return absolute.to_string();
    }
    let mut segments: Vec<&str> = from.split('/').collect();
    segments.pop();
    for piece in target.split('/') {
        match piece {
            "" | "." => {}
            ".." => {
                segments.pop();
            }
            other => segments.push(other),
        }
    }
    segments.join("/")
}

/// The relative target from `from` to the part `to`.
pub fn relative_target(from: &str, to: &str) -> String {
    let from_dir: Vec<&str> = from.split('/').collect::<Vec<_>>().split_last().map(|(_, d)| d.to_vec()).unwrap_or_default();
    let to_parts: Vec<&str> = to.split('/').collect();
    let common = from_dir.iter().zip(&to_parts).take_while(|(a, b)| a == b).count();
    let mut out: Vec<&str> = vec![".."; from_dir.len() - common];
    out.extend(&to_parts[common..]);
    out.join("/")
}

/// Why a file could not be read as a package.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackageError(pub String);

impl Package {
    pub fn get(&self, name: &str) -> Option<&[u8]> {
        self.parts.iter().find(|p| p.name == name).map(|p| p.data.as_slice())
    }

    /// Put a part in, replacing one of the same name in place.
    pub fn put(&mut self, name: &str, data: Vec<u8>) {
        match self.parts.iter_mut().find(|p| p.name == name) {
            Some(part) => part.data = data.into(),
            None => self.parts.push(Part { name: name.to_string(), data: data.into() }),
        }
    }

    pub fn remove(&mut self, name: &str) {
        self.parts.retain(|p| p.name != name);
    }

    /// A part's relationships; none when it has no relationships part.
    pub fn rels_of(&self, part: &str) -> Result<Rels, PackageError> {
        match self.get(&rels_name(part)) {
            Some(bytes) => Rels::parse(bytes).map_err(|e| PackageError(format!("{}: {e}", rels_name(part)))),
            None => Ok(Rels::default()),
        }
    }

    pub fn xml(&self, part: &str) -> Result<xml::Document, PackageError> {
        let bytes = self.get(part).ok_or_else(|| PackageError(format!("the part {part} is missing")))?;
        xml::parse(bytes).map_err(|e| PackageError(format!("{part}: {e}")))
    }

    /// Read a zip. Directories are skipped; names lose any leading slash.
    pub fn from_zip(bytes: &[u8]) -> Result<Self, PackageError> {
        let mut archive = zip::ZipArchive::new(Cursor::new(bytes))
            .map_err(|e| PackageError(format!("this is not a presentation file ({e})")))?;
        let mut parts = Vec::with_capacity(archive.len());
        for index in 0..archive.len() {
            let mut entry = archive.by_index(index).map_err(|e| PackageError(format!("a part could not be read: {e}")))?;
            if entry.is_dir() {
                continue;
            }
            let name = entry
                .name()
                .map_err(|e| PackageError(format!("a part has a name that cannot be read: {e}")))?
                .trim_start_matches('/')
                .to_string();
            let mut data = Vec::with_capacity(entry.size() as usize);
            entry.read_to_end(&mut data).map_err(|e| PackageError(format!("{name} could not be read: {e}")))?;
            parts.push(Part { name, data: data.into() });
        }
        Ok(Package { parts })
    }

    /// Write a zip: `[Content_Types].xml` first, as Office does, then the
    /// rest in order. Pictures and media are stored, everything else deflated.
    pub fn to_zip(&self) -> Result<Vec<u8>, PackageError> {
        let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
        let types = self.parts.iter().filter(|p| p.name == CONTENT_TYPES);
        let rest = self.parts.iter().filter(|p| p.name != CONTENT_TYPES);
        for part in types.chain(rest) {
            let stored = matches!(
                part.name.rsplit('.').next().map(str::to_ascii_lowercase).as_deref(),
                Some("png" | "jpg" | "jpeg" | "gif" | "mp4" | "m4a" | "mp3" | "wmv" | "mov")
            );
            let method = if stored { zip::CompressionMethod::Stored } else { zip::CompressionMethod::Deflated };
            let options = zip::write::SimpleFileOptions::default().compression_method(method);
            writer.start_file(part.name.as_str(), options).map_err(|e| PackageError(format!("{}: {e}", part.name)))?;
            writer.write_all(&part.data).map_err(|e| PackageError(format!("{}: {e}", part.name)))?;
        }
        let cursor = writer.finish().map_err(|e| PackageError(format!("the file could not be finished: {e}")))?;
        Ok(cursor.into_inner())
    }
}

/// The content types part.
pub const CONTENT_TYPES: &str = "[Content_Types].xml";

/// The content types part, as a tree to adjust.
pub struct ContentTypes {
    pub root: Element,
}

impl ContentTypes {
    pub fn parse(bytes: &[u8]) -> Result<Self, xml::XmlError> {
        Ok(ContentTypes { root: xml::parse(bytes)?.root })
    }

    pub fn empty() -> Self {
        ContentTypes {
            root: Element::new("Types")
                .with_attr("xmlns", "http://schemas.openxmlformats.org/package/2006/content-types"),
        }
    }

    /// The content type of a part: its override, else its extension's default.
    pub fn of(&self, part: &str) -> Option<&str> {
        let with_slash = format!("/{part}");
        self.root
            .children_named("Override")
            .find(|o| o.attr("PartName").is_some_and(|p| p.eq_ignore_ascii_case(&with_slash)))
            .and_then(|o| o.attr("ContentType"))
            .or_else(|| {
                let ext = part.rsplit('.').next()?.to_ascii_lowercase();
                self.root
                    .children_named("Default")
                    .find(|d| d.attr("Extension").is_some_and(|e| e.eq_ignore_ascii_case(&ext)))
                    .and_then(|d| d.attr("ContentType"))
            })
    }

    /// Say a part's content type, as an override.
    pub fn set_override(&mut self, part: &str, content_type: &str) {
        let with_slash = format!("/{part}");
        if let Some(existing) = self
            .root
            .elements_mut()
            .find(|o| o.is("Override") && o.attr("PartName").is_some_and(|p| p.eq_ignore_ascii_case(&with_slash)))
        {
            existing.set_attr("ContentType", content_type);
            return;
        }
        self.root.children.push(xml::Node::Element(
            Element::new("Override").with_attr("PartName", with_slash).with_attr("ContentType", content_type),
        ));
    }

    /// Say the content type of every part with an extension, unless it is
    /// said already.
    pub fn ensure_default(&mut self, extension: &str, content_type: &str) {
        let known = self
            .root
            .children_named("Default")
            .any(|d| d.attr("Extension").is_some_and(|e| e.eq_ignore_ascii_case(extension)));
        if !known {
            let default = Element::new("Default").with_attr("Extension", extension).with_attr("ContentType", content_type);
            // Defaults come before overrides in what Office writes.
            let at = self.root.children.iter().position(|n| matches!(n, xml::Node::Element(e) if e.is("Override")));
            match at {
                Some(at) => self.root.children.insert(at, xml::Node::Element(default)),
                None => self.root.children.push(xml::Node::Element(default)),
            }
        }
    }

    /// Drop the overrides of parts that are not in the package any more.
    pub fn keep_only(&mut self, present: &dyn Fn(&str) -> bool) {
        self.root.children.retain(|node| match node {
            xml::Node::Element(e) if e.is("Override") => {
                e.attr("PartName").is_none_or(|p| present(p.trim_start_matches('/')))
            }
            _ => true,
        });
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        xml::Document::new(self.root.clone()).to_bytes()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn targets_resolve_and_relativise_both_ways() {
        assert_eq!(resolve("ppt/slides/slide1.xml", "../slideLayouts/slideLayout2.xml"), "ppt/slideLayouts/slideLayout2.xml");
        assert_eq!(resolve("ppt/presentation.xml", "slides/slide1.xml"), "ppt/slides/slide1.xml");
        assert_eq!(resolve("ppt/presentation.xml", "/ppt/slides/slide1.xml"), "ppt/slides/slide1.xml");
        assert_eq!(resolve("", "ppt/presentation.xml"), "ppt/presentation.xml");
        assert_eq!(relative_target("ppt/slides/slide1.xml", "ppt/slideLayouts/slideLayout2.xml"), "../slideLayouts/slideLayout2.xml");
        assert_eq!(relative_target("ppt/presentation.xml", "ppt/slides/slide3.xml"), "slides/slide3.xml");
        assert_eq!(relative_target("ppt/slides/slide1.xml", "ppt/media/image1.png"), "../media/image1.png");
    }

    #[test]
    fn relationships_parts_sit_beside_their_part() {
        assert_eq!(rels_name("ppt/slides/slide1.xml"), "ppt/slides/_rels/slide1.xml.rels");
        assert_eq!(rels_name(""), "_rels/.rels");
    }

    #[test]
    fn a_free_id_follows_the_highest() {
        let mut rels = Rels::default();
        assert_eq!(rels.add(rel_type::SLIDE_LAYOUT, "a".into()), "rId1");
        rels.items.push(Rel { id: "rId7".into(), kind: "x".into(), target: "b".into(), external: false });
        assert_eq!(rels.free_id(), "rId8");
        let back = Rels::parse(&rels.to_bytes()).unwrap();
        assert_eq!(back, rels);
        assert!(back.first_of("slideLayout").is_some());
        assert!(rel_type::is("http://purl.oclc.org/ooxml/officeDocument/relationships/slide", "slide"));
    }

    #[test]
    fn content_types_answer_by_override_then_extension() {
        let mut types = ContentTypes::empty();
        types.ensure_default("png", "image/png");
        types.set_override("ppt/slides/slide1.xml", content_type::SLIDE);
        assert_eq!(types.of("ppt/slides/slide1.xml"), Some(content_type::SLIDE));
        assert_eq!(types.of("ppt/media/image1.PNG"), Some("image/png"));
        types.keep_only(&|_| false);
        assert_eq!(types.of("ppt/slides/slide1.xml"), None);
        assert_eq!(content_type_for("ppt/notesSlides/notesSlide12.xml"), Some(content_type::NOTES_SLIDE));
        assert_eq!(content_type_for("ppt/media/image1.png"), None);
    }
}
