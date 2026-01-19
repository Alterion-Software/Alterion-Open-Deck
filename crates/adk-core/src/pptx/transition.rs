//! Owned by WP4 (slide show, presenter view, transitions). Written by the
//! scaffold.
//!
//! A slide's `p:transition`, read for what it says. PowerPoint 2010 and
//! later wrap it in `mc:AlternateContent`, with the full effect in the
//! choice and a plainer one in the fallback; the choice is read first.

use crate::transition::Transition;
use crate::xml::{Element, local};

/// The transition of a slide's root element, wherever it is.
pub fn read(slide: &Element) -> Option<Transition> {
    let element = slide.child("transition").or_else(|| {
        slide.children_named("AlternateContent").find_map(|alt| {
            alt.children_named("Choice")
                .chain(alt.children_named("Fallback"))
                .find_map(|branch| branch.child("transition"))
        })
    })?;
    let kind = element
        .elements()
        .find(|e| !matches!(local(&e.name), "sndAc" | "extLst"))
        .map(|e| e.name.clone())
        .unwrap_or_default();
    Some(Transition {
        kind,
        duration_ms: element.attr_i64("p14:dur").map(|d| d as u32),
        on_click: element.attr_bool("advClick").unwrap_or(true),
        after_ms: element.attr_i64("advTm").map(|t| t as u32),
    })
}
