//! Owned by WP9 (animations). Written by the scaffold.
//!
//! `p:timing`, counted. The tree stays in the slide's kept XML.

use crate::timing::Timing;
use crate::xml::Element;

pub fn read(slide: &Element) -> Option<Timing> {
    let timing = slide.child("timing")?;
    Some(Timing { effects: count(timing) })
}

/// Effects are the time nodes that name a preset class.
fn count(element: &Element) -> usize {
    let own = usize::from(element.is("cTn") && element.attr("presetClass").is_some());
    own + element.elements().map(count).sum::<usize>()
}
