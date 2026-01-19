//! Owned by WP5 (pictures and Picture Format). Written by the scaffold.
//!
//! `p:blipFill`: which picture part a picture shows, and its crop.

use crate::picture::PictureExtras;
use crate::shape::Pic;
use crate::units::Pct;
use crate::xml::Element;

pub fn read_extras(blip_fill: &Element) -> PictureExtras {
    let rect = blip_fill.child("srcRect");
    let edge = |key: &str| Pct(rect.and_then(|r| r.attr_i64(key)).unwrap_or(0) as i32);
    PictureExtras { crop: [edge("l"), edge("t"), edge("r"), edge("b")] }
}

/// The picture's `p:blipFill`, patched with the relationship it shows.
pub fn write_blip_fill(pic: &Pic, existing: Option<&Element>) -> Element {
    let mut fill = existing.cloned().unwrap_or_else(|| {
        Element::new("p:blipFill")
            .with_child(Element::new("a:blip"))
            .with_child(Element::new("a:stretch").with_child(Element::new("a:fillRect")))
    });
    let blip = fill.ensure_child("blip", &["blip", "srcRect", "tile", "stretch"]);
    blip.put_attr("r:embed", pic.embed.clone());
    fill
}
