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
        dir: element.elements().find(|e| !matches!(local(&e.name), "sndAc" | "extLst")).and_then(|e| e.attr("dir")).map(String::from),
    })
    .map(|mut t| {
        if t.duration_ms.is_none() {
            t.duration_ms = match element.attr("spd") {
                Some("fast") => Some(500),
                Some("slow") => Some(1000),
                Some("med") => Some(750),
                _ => None,
            };
        }
        t
    })
}

/// Put a transition into a slide's root, in place of whatever it had,
/// wrapped or not. `None` takes it away.
pub fn write(root: &mut Element, transition: Option<&Transition>) {
    // An `mc:AlternateContent` that holds a transition is the transition.
    root.children.retain(|n| match n {
        crate::xml::Node::Element(e) => {
            !(e.is("transition")
                || (e.is("AlternateContent")
                    && e.elements().any(|b| b.elements().any(|c| c.is("transition")))))
        }
        _ => true,
    });
    let Some(t) = transition else { return };
    let mut e = Element::new("p:transition");
    let spd = match t.duration() {
        0..=599 => "fast",
        600..=899 => "med",
        _ => "slow",
    };
    e.set_attr("spd", spd);
    if !t.on_click {
        e.set_attr("advClick", "0");
    }
    if let Some(after) = t.after_ms {
        e.set_attr("advTm", after.to_string());
    }
    if !t.kind.is_empty() {
        let mut effect = Element::new(t.kind.clone());
        if let Some(dir) = &t.dir {
            effect.set_attr("dir", dir.clone());
        }
        e.children.push(crate::xml::Node::Element(effect));
    }
    // After `p:cSld` and `p:clrMapOvr`, before `p:timing` and `p:extLst`.
    let at = root
        .children
        .iter()
        .position(|n| matches!(n, crate::xml::Node::Element(c) if c.is("timing") || c.is("extLst")))
        .unwrap_or(root.children.len());
    root.children.insert(at, crate::xml::Node::Element(e));
}
