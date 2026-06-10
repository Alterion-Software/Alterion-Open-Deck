//! Comments on a slide: the legacy kind (`p:cmLst`, authors in
//! `commentAuthors.xml`) and the modern kind (`p188:cmLst`, authors in
//! `authors.xml`), read from the package. Changing a slide's comments
//! writes them in the legacy form, which every PowerPoint reads, and drops
//! the slide's modern list.

use crate::pptx::package::{relative_target, resolve};
use crate::presentation::Presentation;
use crate::xml::{Element, Node};

const LEGACY: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/comments";
const AUTHORS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/commentAuthors";
const NS_P: &str = "http://schemas.openxmlformats.org/presentationml/2006/main";
pub const CONTENT_TYPE: &str = "application/vnd.openxmlformats-officedocument.presentationml.comments+xml";
pub const AUTHORS_CONTENT_TYPE: &str = "application/vnd.openxmlformats-officedocument.presentationml.commentAuthors+xml";

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Comment {
    pub author: String,
    pub initials: String,
    pub text: String,
    /// When it was written, ISO 8601 as the file has it.
    pub date: String,
    /// Where its marker sits, EMU from the slide's top left.
    pub x: i64,
    pub y: i64,
}

/// A legacy position unit is an eighth of a point.
const POS_UNIT: i64 = 12_700 / 8;

fn is_modern(kind: &str) -> bool {
    kind.ends_with("/relationships/comments") && kind.contains("office/2018")
}

fn is_legacy(kind: &str) -> bool {
    kind == LEGACY || (kind.ends_with("/relationships/comments") && !is_modern(kind))
}

fn authors_of(pres: &Presentation, modern: bool) -> Vec<(String, String, String)> {
    let kind_test = |k: &str| if modern { k.ends_with("/relationships/authors") } else { k.ends_with("/relationships/commentAuthors") };
    let Some(rel) = pres.rels.items.iter().find(|r| kind_test(&r.kind)) else { return Vec::new() };
    let Ok(doc) = pres.package.xml(&resolve(&pres.main_part, &rel.target)) else { return Vec::new() };
    doc.root
        .elements()
        .map(|a| {
            (
                a.attr("id").unwrap_or_default().to_string(),
                a.attr("name").unwrap_or_default().to_string(),
                a.attr("initials").unwrap_or_default().to_string(),
            )
        })
        .collect()
}

fn text_of(e: &Element) -> String {
    let mut paragraphs = Vec::new();
    fn walk(e: &Element, out: &mut Vec<String>) {
        if crate::xml::local(&e.name) == "p" {
            out.push(e.elements().filter(|r| crate::xml::local(&r.name) == "r").filter_map(|r| r.child("t")).map(|t| t.text()).collect());
            return;
        }
        for c in e.elements() {
            walk(c, out);
        }
    }
    walk(e, &mut paragraphs);
    paragraphs.join("\n")
}

/// The comments on slide `index`, legacy and modern.
pub fn of(pres: &Presentation, index: usize) -> Vec<Comment> {
    let Some(slide) = pres.slide(index) else { return Vec::new() };
    let mut out = Vec::new();
    for rel in slide.rels.items.iter().filter(|r| !r.external) {
        let modern = is_modern(&rel.kind);
        if !modern && !is_legacy(&rel.kind) {
            continue;
        }
        let Ok(doc) = pres.package.xml(&resolve(&slide.part, &rel.target)) else { continue };
        let authors = authors_of(pres, modern);
        let author = |id: &str| authors.iter().find(|a| a.0 == id).map(|a| (a.1.clone(), a.2.clone())).unwrap_or_default();
        for cm in doc.root.elements().filter(|e| crate::xml::local(&e.name) == "cm") {
            let (name, initials) = author(cm.attr("authorId").unwrap_or_default());
            let (text, date, x, y) = if modern {
                let pos = cm.elements().find(|e| crate::xml::local(&e.name) == "pos");
                (
                    cm.elements().find(|e| crate::xml::local(&e.name) == "txBody").map(text_of).unwrap_or_default(),
                    cm.attr("created").unwrap_or_default().to_string(),
                    pos.and_then(|p| p.attr_i64("x")).unwrap_or(0),
                    pos.and_then(|p| p.attr_i64("y")).unwrap_or(0),
                )
            } else {
                let pos = cm.child("pos");
                (
                    cm.child("text").map(|t| t.text()).unwrap_or_default(),
                    cm.attr("dt").unwrap_or_default().to_string(),
                    pos.and_then(|p| p.attr_i64("x")).unwrap_or(0) * POS_UNIT,
                    pos.and_then(|p| p.attr_i64("y")).unwrap_or(0) * POS_UNIT,
                )
            };
            out.push(Comment { author: name, initials, text, date, x, y });
        }
    }
    out
}

/// Set slide `index`'s comments, writing them as a legacy list.
pub fn set(pres: &mut Presentation, index: usize, comments: &[Comment]) {
    // Authors: everyone already listed, plus anyone new.
    let mut authors: Vec<(String, String)> = authors_of(pres, false).into_iter().map(|(_, n, i)| (n, i)).collect();
    for c in comments {
        if !authors.iter().any(|(n, _)| *n == c.author) {
            authors.push((c.author.clone(), c.initials.clone()));
        }
    }
    let Some(slide_part) = pres.slide(index).map(|s| s.part.clone()) else { return };
    let existing = pres.slide(index).and_then(|s| s.rels.items.iter().find(|r| is_legacy(&r.kind)).map(|r| resolve(&s.part, &r.target)));
    let part = existing.unwrap_or_else(|| pres.free_part("ppt/comments/comment{}.xml"));

    let mut list = Element::new("p:cmLst").with_attr("xmlns:p", NS_P);
    for (i, c) in comments.iter().enumerate() {
        let author = authors.iter().position(|(n, _)| *n == c.author).unwrap_or(0);
        let mut cm = Element::new("p:cm").with_attr("authorId", author.to_string()).with_attr("dt", c.date.clone()).with_attr("idx", (i + 1).to_string());
        cm.children.push(Node::Element(Element::new("p:pos").with_attr("x", (c.x / POS_UNIT).to_string()).with_attr("y", (c.y / POS_UNIT).to_string())));
        let mut text = Element::new("p:text");
        text.children.push(Node::Text(c.text.clone()));
        cm.children.push(Node::Element(text));
        list.children.push(Node::Element(cm));
    }
    let Some(slide) = pres.slide_mut(index) else { return };
    slide.rels.items.retain(|r| !is_modern(&r.kind) && !(comments.is_empty() && is_legacy(&r.kind)));
    if comments.is_empty() {
        pres.package.remove(&part);
        return;
    }
    if !slide.rels.items.iter().any(|r| is_legacy(&r.kind)) {
        slide.rels.add(LEGACY, relative_target(&slide_part, &part));
    }
    pres.package.put(&part, crate::xml::Document::new(list).to_bytes());

    let mut author_list = Element::new("p:cmAuthorLst").with_attr("xmlns:p", NS_P);
    for (i, (name, initials)) in authors.iter().enumerate() {
        let last = comments.iter().filter(|c| c.author == *name).count().max(1);
        author_list.children.push(Node::Element(
            Element::new("p:cmAuthor")
                .with_attr("id", i.to_string())
                .with_attr("name", name.clone())
                .with_attr("initials", initials.clone())
                .with_attr("lastIdx", last.to_string())
                .with_attr("clrIdx", (i % 8).to_string()),
        ));
    }
    let authors_part = match pres.rels.items.iter().find(|r| r.kind.ends_with("/relationships/commentAuthors")) {
        Some(r) => resolve(&pres.main_part, &r.target),
        None => {
            let p = "ppt/commentAuthors.xml".to_string();
            let target = relative_target(&pres.main_part, &p);
            pres.rels.add(AUTHORS, target);
            p
        }
    };
    pres.package.put(&authors_part, crate::xml::Document::new(author_list).to_bytes());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn comments_are_written_and_read_back_and_survive_saving() {
        let mut pres = crate::templates::blank(&crate::theme::BUILT_IN[0]);
        assert!(of(&pres, 0).is_empty());
        let c = Comment { author: "A Person".into(), initials: "AP".into(), text: "Check this number".into(), date: "2026-12-19T10:00:00.000".into(), x: POS_UNIT * 80, y: POS_UNIT * 160 };
        set(&mut pres, 0, std::slice::from_ref(&c));
        assert_eq!(of(&pres, 0), vec![c.clone()]);
        let bytes = crate::pptx::write(&pres, crate::potx::DeckKind::Presentation).unwrap();
        let back = crate::pptx::read(&bytes).unwrap();
        assert_eq!(of(&back, 0), vec![c]);
        set(&mut pres, 0, &[]);
        assert!(of(&pres, 0).is_empty());
    }
}
