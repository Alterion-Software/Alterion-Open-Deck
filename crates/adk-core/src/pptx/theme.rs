//! Owned by WP3 (themes, masters, layouts, Design). Written by the scaffold.
//!
//! Colours in and out of DrawingML, and theme parts: read from a file, or
//! written for a built-in theme.

use crate::theme::{Colour, ColourBase, SLOTS, StyleFill, Theme, ThemeSpec};
use crate::xml::{Element, Node};

const COLOUR_ELEMENTS: [&str; 6] = ["srgbClr", "schemeClr", "sysClr", "prstClr", "hslClr", "scrgbClr"];

fn hex(value: &str) -> Option<u32> {
    u32::from_str_radix(value.trim(), 16).ok()
}

/// A colour element (`a:srgbClr` and the rest) as a colour.
pub fn read_colour(element: &Element) -> Option<Colour> {
    let int = |key: &str| element.attr_i64(key).map(|v| v as i32);
    let base = match crate::xml::local(&element.name) {
        "srgbClr" => ColourBase::Srgb(hex(element.attr("val")?)?),
        "schemeClr" => ColourBase::Scheme(element.attr("val")?.to_string()),
        "sysClr" => ColourBase::System {
            name: element.attr("val")?.to_string(),
            last: element.attr("lastClr").and_then(hex),
        },
        "prstClr" => ColourBase::Preset(element.attr("val")?.to_string()),
        "hslClr" => ColourBase::Hsl { hue: int("hue")?, sat: int("sat")?, lum: int("lum")? },
        "scrgbClr" => ColourBase::ScRgb { r: int("r")?, g: int("g")?, b: int("b")? },
        _ => return None,
    };
    let transforms = element
        .elements()
        .map(|t| (crate::xml::local(&t.name).to_string(), t.attr_i64("val").map(|v| v as i32)))
        .collect();
    Some(Colour { base, transforms })
}

/// The first colour element among `parent`'s children.
pub fn colour_in(parent: &Element) -> Option<Colour> {
    parent.elements().find(|e| COLOUR_ELEMENTS.contains(&crate::xml::local(&e.name))).and_then(read_colour)
}

/// A colour as its DrawingML element.
pub fn colour_element(colour: &Colour) -> Element {
    let mut element = match &colour.base {
        ColourBase::Srgb(rgb) => Element::new("a:srgbClr").with_attr("val", format!("{rgb:06X}")),
        ColourBase::Scheme(slot) => Element::new("a:schemeClr").with_attr("val", slot.clone()),
        ColourBase::System { name, last } => {
            let mut e = Element::new("a:sysClr").with_attr("val", name.clone());
            if let Some(last) = last {
                e.set_attr("lastClr", format!("{last:06X}"));
            }
            e
        }
        ColourBase::Preset(name) => Element::new("a:prstClr").with_attr("val", name.clone()),
        ColourBase::Hsl { hue, sat, lum } => Element::new("a:hslClr")
            .with_attr("hue", hue.to_string())
            .with_attr("sat", sat.to_string())
            .with_attr("lum", lum.to_string()),
        ColourBase::ScRgb { r, g, b } => Element::new("a:scrgbClr")
            .with_attr("r", r.to_string())
            .with_attr("g", g.to_string())
            .with_attr("b", b.to_string()),
    };
    for (name, value) in &colour.transforms {
        let mut t = Element::new(format!("a:{name}"));
        if let Some(value) = value {
            t.set_attr("val", value.to_string());
        }
        element.children.push(Node::Element(t));
    }
    element
}

/// `a:solidFill` around a colour.
pub fn solid_fill(colour: &Colour) -> Element {
    Element::new("a:solidFill").with_child(colour_element(colour))
}

fn style_fill(element: &Element) -> StyleFill {
    match crate::xml::local(&element.name) {
        "solidFill" => {
            let colour = colour_in(element).filter(|c| c.base != ColourBase::Scheme("phClr".into()));
            StyleFill::Solid(colour)
        }
        "gradFill" => StyleFill::Gradient,
        "noFill" => StyleFill::NoFill,
        _ => StyleFill::Other,
    }
}

/// Read a theme part.
pub fn read_theme(root: &Element, part: &str) -> Theme {
    let elements = root.child("themeElements");
    let scheme = elements.and_then(|e| e.child("clrScheme"));
    let colours = SLOTS
        .iter()
        .filter_map(|slot| {
            let colour = scheme?.child(slot).and_then(colour_in)?;
            Some((slot.to_string(), colour))
        })
        .collect();
    let font = |which: &str| {
        elements
            .and_then(|e| e.find(&["fontScheme", which, "latin"]))
            .and_then(|latin| latin.attr("typeface"))
            .unwrap_or_default()
            .to_string()
    };
    let format = elements.and_then(|e| e.child("fmtScheme"));
    let list = |name: &str| -> Vec<StyleFill> {
        format.and_then(|f| f.child(name)).map(|l| l.elements().map(style_fill).collect()).unwrap_or_default()
    };
    let line_widths = format
        .and_then(|f| f.child("lnStyleLst"))
        .map(|l| l.elements().map(|ln| ln.attr_i64("w").unwrap_or(9525)).collect())
        .unwrap_or_default();
    Theme {
        name: root.attr("name").unwrap_or_default().to_string(),
        colours,
        major_latin: font("majorFont"),
        minor_latin: font("minorFont"),
        fill_styles: list("fillStyleLst"),
        background_fills: list("bgFillStyleLst"),
        line_widths,
        part: Some(part.to_string()),
        xml: Some(root.clone()),
    }
}

/// The theme part for a built-in theme.
pub fn write_theme(spec: &ThemeSpec) -> Element {
    let mut scheme = Element::new("a:clrScheme").with_attr("name", spec.name);
    for (slot, rgb) in SLOTS.iter().zip(spec.colours) {
        scheme = scheme.with_child(Element::new(format!("a:{slot}")).with_child(colour_element(&Colour::srgb(rgb))));
    }
    let font = |name: &str, face: &str| {
        Element::new(name)
            .with_child(Element::new("a:latin").with_attr("typeface", face))
            .with_child(Element::new("a:ea").with_attr("typeface", ""))
            .with_child(Element::new("a:cs").with_attr("typeface", ""))
    };
    let fonts = Element::new("a:fontScheme")
        .with_attr("name", spec.name)
        .with_child(font("a:majorFont", spec.major))
        .with_child(font("a:minorFont", spec.minor));
    let placeholder = || Colour::scheme("phClr");
    let fills = |name: &str| {
        Element::new(name)
            .with_child(solid_fill(&placeholder()))
            .with_child(solid_fill(&placeholder().with("tint", 50_000)))
            .with_child(solid_fill(&placeholder().with("shade", 80_000)))
    };
    let mut lines = Element::new("a:lnStyleLst");
    for width in [12_700, 19_050, 28_575] {
        lines = lines.with_child(
            Element::new("a:ln")
                .with_attr("w", width.to_string())
                .with_attr("cap", "flat")
                .with_attr("cmpd", "sng")
                .with_attr("algn", "ctr")
                .with_child(solid_fill(&placeholder()))
                .with_child(Element::new("a:prstDash").with_attr("val", "solid"))
                .with_child(Element::new("a:miter").with_attr("lim", "800000")),
        );
    }
    let mut effects = Element::new("a:effectStyleLst");
    for _ in 0..3 {
        effects = effects.with_child(Element::new("a:effectStyle").with_child(Element::new("a:effectLst")));
    }
    let format = Element::new("a:fmtScheme")
        .with_attr("name", spec.name)
        .with_child(fills("a:fillStyleLst"))
        .with_child(lines)
        .with_child(effects)
        .with_child(fills("a:bgFillStyleLst"));
    Element::new("a:theme")
        .with_attr("xmlns:a", super::NS_A)
        .with_attr("name", spec.name)
        .with_child(Element::new("a:themeElements").with_child(scheme).with_child(fonts).with_child(format))
        .with_child(Element::new("a:objectDefaults"))
        .with_child(Element::new("a:extraClrSchemeLst"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_written_theme_reads_back_as_its_spec() {
        for spec in crate::theme::BUILT_IN {
            let theme = read_theme(&write_theme(&spec), "ppt/theme/theme1.xml");
            let expected = spec.theme();
            assert_eq!(theme.name, expected.name);
            assert_eq!(theme.colours, expected.colours);
            assert_eq!(theme.major_latin, spec.major);
            assert_eq!(theme.minor_latin, spec.minor);
            assert_eq!(theme.line_widths, expected.line_widths);
            assert_eq!(theme.fill_styles, expected.fill_styles);
        }
    }

    #[test]
    fn colours_survive_the_round_trip_with_their_transforms() {
        let colours = [
            Colour::srgb(0x00FF7F),
            Colour::scheme("accent2").with("lumMod", 75_000).with("lumOff", 25_000),
            Colour { base: ColourBase::System { name: "windowText".into(), last: Some(0) }, transforms: vec![] },
            Colour { base: ColourBase::Hsl { hue: 600_000, sat: 50_000, lum: 50_000 }, transforms: vec![("comp".into(), None)] },
            Colour { base: ColourBase::Preset("black".into()), transforms: vec![("alpha".into(), Some(40_000))] },
            Colour { base: ColourBase::ScRgb { r: 0, g: 50_000, b: 100_000 }, transforms: vec![] },
        ];
        for colour in colours {
            let back = colour_in(&solid_fill(&colour)).unwrap();
            assert_eq!(back, colour);
        }
    }
}
