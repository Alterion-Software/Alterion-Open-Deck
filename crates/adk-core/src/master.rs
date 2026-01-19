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
