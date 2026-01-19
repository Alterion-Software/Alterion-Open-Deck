//! Owned by WP3 (themes, masters, layouts, Design). Written by the scaffold.
//!
//! Slide masters and layouts, read. The scaffold never writes them: their
//! parts go back byte for byte.

use crate::master::{Background, DEFAULT_COLOUR_MAP, Layout, Master};
use crate::shape::StyleRef;
use crate::xml::Element;

use super::package::{Package, PackageError, resolve};
use super::shape::{read_fill, read_tree};
use super::theme::colour_in;

/// `p:bg`, wherever it sits in a `p:cSld`.
pub fn read_background(c_sld: Option<&Element>) -> Option<Background> {
    let bg = c_sld?.child("bg")?;
    if let Some(pr) = bg.child("bgPr") {
        return read_fill(pr).map(Background::Fill);
    }
    let reference = bg.child("bgRef")?;
    Some(Background::Reference(StyleRef {
        idx: reference.attr_i64("idx").unwrap_or(0) as u32,
        colour: colour_in(reference),
    }))
}

fn colour_map(element: &Element) -> Vec<(String, String)> {
    element.attrs.iter().filter(|(k, _)| !k.contains(':')).cloned().collect()
}

pub fn read_layout(package: &Package, part: &str) -> Result<Layout, PackageError> {
    let root = package.xml(part)?.root;
    let c_sld = root.child("cSld");
    Ok(Layout {
        part: part.to_string(),
        name: c_sld.and_then(|c| c.attr("name")).unwrap_or_default().to_string(),
        kind: root.attr("type").unwrap_or("cust").to_string(),
        tree: c_sld.and_then(|c| c.child("spTree")).map(read_tree).unwrap_or_default(),
        background: read_background(c_sld),
        colour_map: root.find(&["clrMapOvr", "overrideClrMapping"]).map(colour_map),
        show_master_shapes: root.attr_bool("showMasterSp").unwrap_or(true),
        rels: package.rels_of(part)?,
    })
}

/// A master and its layouts. `theme` is the index its theme will have; the
/// caller reads the theme part itself, once however many masters share it.
pub fn read_master(package: &Package, part: &str, theme: usize) -> Result<Master, PackageError> {
    let root = package.xml(part)?.root;
    let rels = package.rels_of(part)?;
    let c_sld = root.child("cSld");
    let mut layouts = Vec::new();
    if let Some(list) = root.child("sldLayoutIdLst") {
        for id in list.children_named("sldLayoutId") {
            let Some(rel) = id.attr("r:id").and_then(|r| rels.get(r)) else { continue };
            // A layout that cannot be read is left out rather than losing
            // the deck: slides that used it draw from the master.
            if let Ok(layout) = read_layout(package, &resolve(part, &rel.target)) {
                layouts.push(layout);
            }
        }
    }
    let styles = root.child("txStyles");
    let mut map = root.child("clrMap").map(colour_map).unwrap_or_default();
    if map.is_empty() {
        map = DEFAULT_COLOUR_MAP.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect();
    }
    Ok(Master {
        part: part.to_string(),
        tree: c_sld.and_then(|c| c.child("spTree")).map(read_tree).unwrap_or_default(),
        background: read_background(c_sld),
        colour_map: map,
        title_style: styles.and_then(|s| s.child("titleStyle")).cloned(),
        body_style: styles.and_then(|s| s.child("bodyStyle")).cloned(),
        other_style: styles.and_then(|s| s.child("otherStyle")).cloned(),
        theme,
        layouts,
        rels,
    })
}
