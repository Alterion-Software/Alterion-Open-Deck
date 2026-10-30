//! Owned by WP3 (themes, masters, layouts, Design). Written by the scaffold.
//!
//! Slide masters and their layouts. The scaffold reads them so slides can be
//! drawn with what they inherit and new slides can be made from a layout.
//! Slide Master view writes a page back when it changed, and adds, renames
//! and deletes layouts; parts nobody touched go back byte for byte.

use crate::pptx::package::Rels;
use crate::shape::{Fill, Shape, StyleRef};
use crate::xml::Element;

/// `p:bg`: a fill of its own, or a reference into the theme's background
/// fill list.
#[derive(Debug, Clone, PartialEq)]
pub enum Background {
    Fill(Fill),
    Reference(StyleRef),
}

/// `p:sldLayout`.
#[derive(Debug, Clone, PartialEq)]
pub struct Layout {
    pub part: String,
    /// `p:cSld name`: "Title and Content".
    pub name: String,
    /// `type`: `title`, `obj`, `twoObj`, `secHead`, `titleOnly`, `blank`,
    /// `cust` and the rest.
    pub kind: String,
    pub tree: Vec<Shape>,
    pub background: Option<Background>,
    /// `p:clrMapOvr` with an override in it, as `(name, slot)` pairs.
    pub colour_map: Option<Vec<(String, String)>>,
    /// `showMasterSp`, true unless it says otherwise.
    pub show_master_shapes: bool,
    pub rels: Rels,
}

/// `p:sldMaster`.
#[derive(Debug, Clone, PartialEq)]
pub struct Master {
    pub part: String,
    pub tree: Vec<Shape>,
    pub background: Option<Background>,
    /// `p:clrMap`: `bg1` to `lt1` and so on.
    pub colour_map: Vec<(String, String)>,
    /// `p:txStyles`: `p:titleStyle`, `p:bodyStyle`, `p:otherStyle`.
    pub title_style: Option<Element>,
    pub body_style: Option<Element>,
    pub other_style: Option<Element>,
    /// Index into the presentation's themes.
    pub theme: usize,
    pub layouts: Vec<Layout>,
    pub rels: Rels,
}

/// The colour map every master in the wild uses, which is also what a map
/// missing from a damaged file falls back to.
pub const DEFAULT_COLOUR_MAP: [(&str, &str); 12] = [
    ("bg1", "lt1"),
    ("tx1", "dk1"),
    ("bg2", "lt2"),
    ("tx2", "dk2"),
    ("accent1", "accent1"),
    ("accent2", "accent2"),
    ("accent3", "accent3"),
    ("accent4", "accent4"),
    ("accent5", "accent5"),
    ("accent6", "accent6"),
    ("hlink", "hlink"),
    ("folHlink", "folHlink"),
];

/// Which page of the masters a Slide Master view slide stands for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MasterPage {
    Master(usize),
    Layout(usize, usize),
}

/// The masters and layouts, in the order Slide Master view lists them:
/// each master, then its layouts.
pub fn pages(pres: &crate::presentation::Presentation) -> Vec<MasterPage> {
    let mut out = Vec::new();
    for (m, master) in pres.masters.iter().enumerate() {
        out.push(MasterPage::Master(m));
        out.extend((0..master.layouts.len()).map(|l| MasterPage::Layout(m, l)));
    }
    out
}

/// Put a page's shapes, background and relationships back in the model and
/// in its part, as Close Master View does.
pub fn commit(pres: &mut crate::presentation::Presentation, page: MasterPage, tree: Vec<Shape>, background: Option<Background>, rels: Rels) {
    let (part, old_rels) = match page {
        MasterPage::Master(m) => {
            let Some(master) = pres.masters.get_mut(m) else { return };
            master.tree = tree.clone();
            master.background = background.clone();
            (master.part.clone(), std::mem::replace(&mut master.rels, rels.clone()))
        }
        MasterPage::Layout(m, l) => {
            let Some(layout) = pres.masters.get_mut(m).and_then(|x| x.layouts.get_mut(l)) else { return };
            layout.tree = tree.clone();
            layout.background = background.clone();
            (layout.part.clone(), std::mem::replace(&mut layout.rels, rels.clone()))
        }
    };
    let Ok(doc) = pres.package.xml(&part) else { return };
    let root = crate::pptx::slide::write_page(&doc.root, &tree, background.as_ref());
    if root != doc.root {
        pres.package.put(&part, crate::xml::Document::new(root).to_bytes());
    }
    if rels != old_rels {
        pres.package.put(&crate::pptx::package::rels_name(&part), rels.to_bytes());
    }
}

/// Insert Layout: a new layout at the end of master `m`'s, a copy of its
/// Title Only layout (else its first) named `name`, with no type, as
/// PowerPoint makes one. Gives the new layout's index.
pub fn add_layout(pres: &mut crate::presentation::Presentation, m: usize, name: &str) -> Option<usize> {
    use crate::pptx::package::{rel_type, rels_name, relative_target};
    let master = pres.masters.get(m)?;
    let source = master.layouts.iter().find(|l| l.kind == "titleOnly").or_else(|| master.layouts.first())?;
    let mut root = pres.package.xml(&source.part).ok()?.root;
    let source_rels = source.rels.clone();
    let master_part = master.part.clone();
    let mut n = 1;
    let part = loop {
        let candidate = format!("ppt/slideLayouts/slideLayout{n}.xml");
        if pres.package.get(&candidate).is_none() {
            break candidate;
        }
        n += 1;
    };
    root.attrs.retain(|(k, _)| k != "type" && k != "preserve");
    root.set_attr("preserve", "1");
    if let Some(c_sld) = root.child_mut("cSld") {
        c_sld.set_attr("name", name);
    }
    pres.package.put(&part, crate::xml::Document::new(root).to_bytes());
    pres.package.put(&rels_name(&part), source_rels.to_bytes());

    // The master lists it, by a relationship and an id above every master's
    // and layout's.
    let mut master_rels = pres.package.rels_of(&master_part).ok()?;
    let rid = master_rels.add(rel_type::SLIDE_LAYOUT, relative_target(&master_part, &part));
    pres.package.put(&rels_name(&master_part), master_rels.to_bytes());
    let id = next_layout_id(pres);
    let mut doc = pres.package.xml(&master_part).ok()?;
    let mut list = doc.root.child("sldLayoutIdLst").cloned().unwrap_or_else(|| crate::xml::Element::new("p:sldLayoutIdLst"));
    list.children.push(crate::xml::Node::Element(crate::xml::Element::new("p:sldLayoutId").with_attr("id", id.to_string()).with_attr("r:id", rid)));
    doc.root.set_child(list, &["cSld", "clrMap", "sldLayoutIdLst", "transition", "timing", "hf", "txStyles", "extLst"]);
    pres.package.put(&master_part, doc.to_bytes());

    let layout = crate::pptx::master::read_layout(&pres.package, &part).ok()?;
    let master = pres.masters.get_mut(m)?;
    master.rels = master_rels;
    master.layouts.push(layout);
    Some(master.layouts.len() - 1)
}

/// The next free `sldLayoutId`/`sldMasterId`: they share one range, from
/// 2147483648 up.
fn next_layout_id(pres: &crate::presentation::Presentation) -> u64 {
    let mut highest = 2_147_483_647u64;
    let mut seen = |e: &crate::xml::Element| {
        for list in ["sldLayoutIdLst", "sldMasterIdLst"] {
            for item in e.child(list).into_iter().flat_map(|l| l.elements()) {
                if let Some(id) = item.attr("id").and_then(|v| v.parse::<u64>().ok()) {
                    highest = highest.max(id);
                }
            }
        }
    };
    seen(&pres.xml);
    for master in &pres.masters {
        if let Ok(doc) = pres.package.xml(&master.part) {
            seen(&doc.root);
        }
    }
    highest + 1
}

/// Rename Layout.
pub fn rename_layout(pres: &mut crate::presentation::Presentation, m: usize, l: usize, name: &str) -> bool {
    let Some(layout) = pres.masters.get_mut(m).and_then(|x| x.layouts.get_mut(l)) else { return false };
    layout.name = name.to_string();
    let part = layout.part.clone();
    let Ok(mut doc) = pres.package.xml(&part) else { return false };
    if let Some(c_sld) = doc.root.child_mut("cSld") {
        c_sld.set_attr("name", name);
    }
    pres.package.put(&part, doc.to_bytes());
    true
}

/// Why a layout cannot be deleted, if it cannot: slides use it, or it is
/// the master's last.
pub fn cannot_delete_layout(pres: &crate::presentation::Presentation, slides: &[std::sync::Arc<crate::presentation::Slide>], m: usize, l: usize) -> Option<String> {
    let master = pres.masters.get(m)?;
    if master.layouts.len() <= 1 {
        return Some("A master keeps at least one layout".into());
    }
    let users = slides.iter().filter(|s| s.layout.master == m && s.layout.layout == l).count();
    (users > 0).then(|| format!("{users} slide{} use{} this layout", if users == 1 { "" } else { "s" }, if users == 1 { "s" } else { "" }))
}

/// Delete Layout: its part goes, the master's list and relationships lose
/// it, and `slides` that point past it are moved down one.
pub fn delete_layout(pres: &mut crate::presentation::Presentation, slides: &mut [std::sync::Arc<crate::presentation::Slide>], m: usize, l: usize) -> Result<(), String> {
    use crate::pptx::package::{rels_name, resolve};
    if let Some(why) = cannot_delete_layout(pres, slides, m, l) {
        return Err(why);
    }
    let master = &mut pres.masters[m];
    let layout = master.layouts.remove(l);
    let master_part = master.part.clone();
    let rid = master.rels.items.iter().find(|r| resolve(&master_part, &r.target) == layout.part).map(|r| r.id.clone());
    if let Some(rid) = &rid {
        master.rels.items.retain(|r| &r.id != rid);
        let rels = master.rels.to_bytes();
        pres.package.put(&rels_name(&master_part), rels);
        if let Ok(mut doc) = pres.package.xml(&master_part) {
            if let Some(list) = doc.root.child_mut("sldLayoutIdLst") {
                list.children.retain(|n| !matches!(n, crate::xml::Node::Element(e) if e.attr("r:id") == Some(rid.as_str())));
            }
            pres.package.put(&master_part, doc.to_bytes());
        }
    }
    pres.package.remove(&layout.part);
    pres.package.remove(&rels_name(&layout.part));
    for slide in slides.iter_mut() {
        if slide.layout.master == m && slide.layout.layout > l {
            std::sync::Arc::make_mut(slide).layout.layout -= 1;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn layouts_are_added_renamed_and_deleted() {
        let mut pres = crate::templates::blank(&crate::theme::BUILT_IN[0]);
        let before = pres.masters[0].layouts.len();
        let l = super::add_layout(&mut pres, 0, "Custom Layout").unwrap();
        assert_eq!(l, before);
        assert!(super::rename_layout(&mut pres, 0, l, "Quote"));
        let bytes = crate::pptx::write(&pres, crate::DeckKind::Presentation).unwrap();
        let back = crate::pptx::read(&bytes).unwrap();
        assert_eq!(back.masters[0].layouts.len(), before + 1);
        assert_eq!(back.masters[0].layouts[l].name, "Quote");
        assert_eq!(back.masters[0].layouts[l].kind, "cust");

        // The first slide's layout cannot go; the new one can.
        let mut slides = pres.slides.clone();
        let used = slides[0].layout.layout;
        assert!(super::delete_layout(&mut pres, &mut slides, 0, used).is_err());
        super::delete_layout(&mut pres, &mut slides, 0, l).unwrap();
        pres.slides = slides;
        let bytes = crate::pptx::write(&pres, crate::DeckKind::Presentation).unwrap();
        let back = crate::pptx::read(&bytes).unwrap();
        assert_eq!(back.masters[0].layouts.len(), before);
        assert!(back.masters[0].layouts.iter().all(|x| x.name != "Quote"));
    }
}
