//! Inheritance: what a slide's shape takes from the layout and master
//! placeholder it stands in, and which list styles its text folds.

use adk_core::master::{Layout, Master};
use adk_core::presentation::{Presentation, Slide};
use adk_core::shape::{Placeholder, Shape, Xfrm};
use adk_core::text::BodyProps;
use adk_core::theme::Theme;
use adk_core::xml::Element;

use crate::colour::Palette;

/// Where a page sits in the inheritance chain, which decides what its
/// placeholders inherit from.
#[derive(Clone, Copy)]
pub enum Level<'a> {
    Slide(&'a Slide),
    Layout(&'a Layout),
    Master,
}

/// Everything one slide is drawn against.
pub struct Context<'a> {
    pub pres: &'a Presentation,
    pub master: &'a Master,
    pub layout: Option<&'a Layout>,
    pub theme: &'a Theme,
    pub map: Vec<(String, String)>,
}

impl<'a> Context<'a> {
    pub fn of(pres: &'a Presentation, slide: &'a Slide) -> Option<Self> {
        let master = pres.master_of(slide).or_else(|| pres.masters.first())?;
        let layout = pres.layout_of(slide);
        let theme = pres.themes.get(master.theme).or_else(|| pres.themes.first())?;
        let mut map = master.colour_map.clone();
        if let Some(over) = layout.and_then(|l| l.colour_map.as_ref()) {
            map.clone_from(over);
        }
        Some(Context { pres, master, layout, theme, map })
    }

    /// A context for a master and one of its layouts, for drawing layout
    /// thumbnails.
    pub fn of_layout(pres: &'a Presentation, master: usize, layout: usize) -> Option<Self> {
        let master = pres.masters.get(master)?;
        let layout = master.layouts.get(layout);
        let theme = pres.themes.get(master.theme).or_else(|| pres.themes.first())?;
        Some(Context { pres, master, layout, theme, map: master.colour_map.clone() })
    }

    pub fn palette(&self) -> Palette<'_> {
        Palette { theme: self.theme, map: &self.map }
    }

    /// The typeface a theme reference (`+mj-lt`) stands for.
    pub fn typeface(&self, name: &str) -> String {
        match name {
            "+mj-lt" | "+mj-ea" | "+mj-cs" => self.theme.major_latin.clone(),
            "+mn-lt" | "+mn-ea" | "+mn-cs" | "" => self.theme.minor_latin.clone(),
            other => other.to_string(),
        }
    }
}

/// Which master placeholder type a placeholder type inherits from.
fn master_kind(kind: &str) -> &str {
    match kind {
        "title" | "ctrTitle" => "title",
        "dt" | "ftr" | "sldNum" | "hdr" => kind,
        _ => "body",
    }
}

/// A placeholder in a tree that `ph` inherits from: by index first, then
/// by type, as PowerPoint matches them.
fn matching<'t>(tree: &'t [Shape], ph: &Placeholder, by_master: bool) -> Option<&'t Shape> {
    let kind = |p: &Placeholder| if p.kind.is_empty() { "obj".to_string() } else { p.kind.clone() };
    let wanted = kind(ph);
    if !by_master
        && let Some(idx) = ph.idx
        && let Some(found) = tree.iter().find(|s| s.placeholder().is_some_and(|p| p.idx == Some(idx)))
    {
        return Some(found);
    }
    let target = if by_master { master_kind(&wanted).to_string() } else { wanted.clone() };
    tree.iter()
        .find(|s| s.placeholder().is_some_and(|p| kind(p) == target))
        .or_else(|| {
            // A layout's title placeholder for a slide's `ctrTitle` and the
            // other way round, and `obj` for `body`.
            let near = match target.as_str() {
                "ctrTitle" => "title",
                "title" => "ctrTitle",
                "obj" => "body",
                "body" => "obj",
                "subTitle" => "body",
                _ => return None,
            };
            tree.iter().find(|s| s.placeholder().is_some_and(|p| kind(p) == near))
        })
}

/// The layout and master placeholders a shape inherits from, nearest first.
pub fn ancestors<'a>(ctx: &Context<'a>, level: Level<'_>, shape: &Shape) -> Vec<&'a Shape> {
    let Some(ph) = shape.placeholder() else { return Vec::new() };
    let mut out = Vec::new();
    match level {
        Level::Slide(_) => {
            if let Some(layout) = ctx.layout
                && let Some(found) = matching(&layout.tree, ph, false)
            {
                out.push(found);
                if let Some(lph) = found.placeholder()
                    && let Some(m) = matching(&ctx.master.tree, lph, true)
                {
                    out.push(m);
                }
            } else if let Some(m) = matching(&ctx.master.tree, ph, true) {
                out.push(m);
            }
        }
        Level::Layout(_) => {
            if let Some(m) = matching(&ctx.master.tree, ph, true) {
                out.push(m);
            }
        }
        Level::Master => {}
    }
    out
}

/// Where a shape is: its own transform, or the nearest ancestor's.
pub fn xfrm(shape: &Shape, ancestors: &[&Shape]) -> Option<Xfrm> {
    shape.xfrm().copied().or_else(|| ancestors.iter().find_map(|a| a.xfrm().copied()))
}

/// Body properties, each one from the nearest level that states it.
pub fn body_props(shape: &Shape, ancestors: &[&Shape]) -> BodyProps {
    let mut out = BodyProps::default();
    // Farthest first, so nearer levels overwrite.
    let chain: Vec<&Shape> = ancestors.iter().rev().copied().chain(std::iter::once(shape)).collect();
    for s in chain {
        let Some(body) = s.text().map(|t| &t.body) else { continue };
        for (slot, value) in out.insets.iter_mut().zip(body.insets) {
            if value.is_some() {
                *slot = value;
            }
        }
        if body.anchor.is_some() {
            out.anchor = body.anchor;
        }
        if body.wrap.is_some() {
            out.wrap = body.wrap;
        }
        if body.autofit.is_some() {
            out.autofit = body.autofit;
        }
        if body.rotation.is_some() {
            out.rotation = body.rotation;
        }
        if body.vertical.is_some() {
            out.vertical.clone_from(&body.vertical);
        }
        // `anchorCtr` and the rest are read from the nearest element.
        if body.xml.is_some() {
            out.xml.clone_from(&body.xml);
        }
    }
    out
}

/// The list styles a shape's text folds, bottom first: the presentation's
/// default, the master's title, body or other style, the ancestors' list
/// styles farthest first, then the shape's own.
pub fn list_chain<'s>(ctx: &'s Context<'_>, shape: &'s Shape, ancestors: &[&'s Shape], is_master_level: bool) -> Vec<&'s Element> {
    let mut chain: Vec<&Element> = Vec::new();
    if let Some(default) = &ctx.pres.default_text_style {
        chain.push(default);
    }
    let ph = shape.placeholder().or_else(|| ancestors.iter().find_map(|a| a.placeholder()));
    let master_style = match ph {
        Some(p) if p.is_title() => ctx.master.title_style.as_ref(),
        Some(p) if !matches!(p.kind.as_str(), "dt" | "ftr" | "sldNum" | "hdr") => ctx.master.body_style.as_ref(),
        Some(_) => ctx.master.other_style.as_ref(),
        // Shapes of the master's own (and its layouts') take the other
        // style; a slide's own text boxes the presentation's default.
        None if is_master_level => ctx.master.other_style.as_ref(),
        None => None,
    };
    if let Some(style) = master_style {
        chain.push(style);
    }
    for a in ancestors.iter().rev() {
        if let Some(list) = a.text().and_then(|t| t.list_style.as_ref()) {
            chain.push(list);
        }
    }
    if let Some(list) = shape.text().and_then(|t| t.list_style.as_ref()) {
        chain.push(list);
    }
    chain
}

/// The prompt an empty placeholder shows in the editor.
pub fn prompt(ph: &Placeholder) -> Option<&'static str> {
    Some(match ph.kind.as_str() {
        "title" | "ctrTitle" => "Click to add title",
        "subTitle" => "Click to add subtitle",
        "body" | "" | "obj" => "Click to add text",
        "pic" => "Click icon to add picture",
        "tbl" => "Click to add table",
        "chart" => "Click to add chart",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_title_slide_inherits_its_boxes_from_the_layout() {
        let pres = adk_core::templates::blank(&adk_core::theme::BUILT_IN[0]);
        let slide = pres.slide(0).unwrap();
        let ctx = Context::of(&pres, slide).unwrap();
        for shape in &slide.tree {
            let chain = ancestors(&ctx, Level::Slide(slide), shape);
            assert!(!chain.is_empty(), "{}", shape.name());
            assert!(xfrm(shape, &chain).is_some(), "{}", shape.name());
        }
        // The centred title takes the layout's 60 point size.
        let title = &slide.tree[0];
        let chain = ancestors(&ctx, Level::Slide(slide), title);
        let lists = list_chain(&ctx, title, &chain, false);
        let style = crate::style::fold(&lists, 0);
        assert_eq!(style.run.size, 6000);
        assert_eq!(style.align, adk_core::text::Align::Centre);
    }
}
