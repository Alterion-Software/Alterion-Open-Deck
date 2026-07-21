//! Owned by WP3 (themes, masters, layouts, Design). Written by the scaffold.
//!
//! Slide masters and their layouts. The scaffold reads them so slides can be
//! drawn with what they inherit and new slides can be made from a layout;
//! it never writes them, so their parts go back byte for byte.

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
