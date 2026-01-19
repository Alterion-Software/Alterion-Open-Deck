//! Owned by WP3 (themes, masters, layouts, Design). Written by the scaffold.
//!
//! Colours as DrawingML states them, and the theme they are resolved
//! against. A colour is kept as it was written (`schemeClr accent1` with a
//! `lumMod`), never as the value it came out as: resolving is
//! `adk-render`'s job, done every time it is drawn, so a change of theme
//! changes every colour that follows the theme.

use crate::xml::Element;

/// What a colour starts from, before its transforms.
#[derive(Debug, Clone, PartialEq)]
pub enum ColourBase {
    /// `a:srgbClr val="RRGGBB"`.
    Srgb(u32),
    /// `a:schemeClr val="accent1"`: a theme slot, by its scheme name, or one
    /// of the mapped names (`tx1`, `bg1`, `tx2`, `bg2`) or `phClr`.
    Scheme(String),
    /// `a:sysClr val="windowText" lastClr="000000"`.
    System { name: String, last: Option<u32> },
    /// `a:prstClr val="black"`.
    Preset(String),
    /// `a:hslClr`: hue in 60000ths of a degree, the others in thousandths of
    /// a percent.
    Hsl { hue: i32, sat: i32, lum: i32 },
    /// `a:scrgbClr`, linear, in thousandths of a percent.
    ScRgb { r: i32, g: i32, b: i32 },
}

/// A colour and the transforms applied to it, in order: `lumMod`, `lumOff`,
/// `tint`, `shade`, `alpha` and the rest, by their element names. A
/// transform with no `val` (`comp`, `inv`, `gray`) has none here either.
#[derive(Debug, Clone, PartialEq)]
pub struct Colour {
    pub base: ColourBase,
    pub transforms: Vec<(String, Option<i32>)>,
}

impl Colour {
    pub fn srgb(rgb: u32) -> Self {
        Colour { base: ColourBase::Srgb(rgb), transforms: Vec::new() }
    }

    pub fn scheme(slot: &str) -> Self {
        Colour { base: ColourBase::Scheme(slot.to_string()), transforms: Vec::new() }
    }

    pub fn with(mut self, transform: &str, value: i32) -> Self {
        self.transforms.push((transform.to_string(), Some(value)));
        self
    }
}

/// The twelve slots of a colour scheme, in the order the schema writes them.
pub const SLOTS: [&str; 12] =
    ["dk1", "lt1", "dk2", "lt2", "accent1", "accent2", "accent3", "accent4", "accent5", "accent6", "hlink", "folHlink"];

/// One entry of the theme's fill style list, as far as drawing needs it.
#[derive(Debug, Clone, PartialEq)]
pub enum StyleFill {
    /// A solid fill. `None` is `phClr`: the colour of the reference.
    Solid(Option<Colour>),
    /// A gradient, drawn for now in the reference's colour.
    Gradient,
    NoFill,
    /// A picture or pattern fill, drawn for now in the reference's colour.
    Other,
}

/// A theme: its colours, its fonts and the style lists shapes refer to.
#[derive(Debug, Clone, PartialEq)]
pub struct Theme {
    pub name: String,
    /// `(slot, colour)` for each of [`SLOTS`] the theme defines.
    pub colours: Vec<(String, Colour)>,
    /// The heading font, `+mj-lt`.
    pub major_latin: String,
    /// The body font, `+mn-lt`.
    pub minor_latin: String,
    /// `a:fillStyleLst`, for `fillRef idx="1"` to `"3"`.
    pub fill_styles: Vec<StyleFill>,
    /// `a:bgFillStyleLst`, for `bgRef idx="1001"` and on.
    pub background_fills: Vec<StyleFill>,
    /// The widths of `a:lnStyleLst`, for `lnRef`.
    pub line_widths: Vec<i64>,
    /// The part this theme was read from, and its tree. A built-in theme not
    /// yet written has neither.
    pub part: Option<String>,
    pub xml: Option<Element>,
}

impl Theme {
    /// The colour a slot holds, by scheme name.
    pub fn slot(&self, name: &str) -> Option<&Colour> {
        self.colours.iter().find(|(slot, _)| slot == name).map(|(_, colour)| colour)
    }
}

/// A theme written from values rather than read from a file: the built-in
/// themes and the blank presentation's.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ThemeSpec {
    pub name: &'static str,
    /// `dk1`, `lt1`, `dk2`, `lt2`, `accent1` to `accent6`, `hlink`, `folHlink`.
    pub colours: [u32; 12],
    pub major: &'static str,
    pub minor: &'static str,
}

/// Open Deck's own themes. Colours and fonts are chosen here, not copied
/// from any Office theme; the fonts are ones free systems carry, so a deck
/// made with them looks the same on the machine it is opened on.
pub const BUILT_IN: [ThemeSpec; 4] = [
    ThemeSpec {
        name: "Alterion",
        colours: [
            0x1B1F23, 0xFFFFFF, 0x24414F, 0xE9EEF0, 0x2F7F86, 0xD9774B, 0x5C8F3E, 0x3C6FB5, 0x8A5AA8, 0xC9A227,
            0x2F6FA8, 0x7A5C99,
        ],
        major: "Liberation Sans",
        minor: "Liberation Sans",
    },
    ThemeSpec {
        name: "Slate",
        colours: [
            0x222831, 0xFAFAF7, 0x393E46, 0xDDE3E8, 0x4F6D8A, 0xC0614D, 0x6E8B5A, 0xD3A24C, 0x7B6896, 0x3E9AA6,
            0x3E7CB1, 0x8E6F9E,
        ],
        major: "Liberation Serif",
        minor: "Liberation Sans",
    },
    ThemeSpec {
        name: "Harbour",
        colours: [
            0x10263B, 0xFFFFFF, 0x0E4C6B, 0xE3F1F7, 0x1C7DB4, 0x24A69A, 0xF0A33C, 0xE15A5A, 0x6A5ACD, 0x7AB648,
            0x1A73C9, 0x5E4FA2,
        ],
        major: "DejaVu Sans",
        minor: "DejaVu Sans",
    },
    ThemeSpec {
        name: "Ember",
        colours: [
            0x2B1D1A, 0xFFF9F3, 0x5A2E22, 0xF6E7DA, 0xC2491D, 0xE39B2D, 0x8C6A3F, 0x5D7A6E, 0xA23E5A, 0x3F6F94,
            0xB5541E, 0x8A5276,
        ],
        major: "Liberation Serif",
        minor: "Liberation Serif",
    },
];

impl ThemeSpec {
    /// The theme this spec describes, not yet written to any part.
    pub fn theme(&self) -> Theme {
        Theme {
            name: self.name.to_string(),
            colours: SLOTS.iter().zip(self.colours).map(|(slot, rgb)| (slot.to_string(), Colour::srgb(rgb))).collect(),
            major_latin: self.major.to_string(),
            minor_latin: self.minor.to_string(),
            fill_styles: vec![StyleFill::Solid(None), StyleFill::Solid(None), StyleFill::Solid(None)],
            background_fills: vec![StyleFill::Solid(None), StyleFill::Solid(None), StyleFill::Solid(None)],
            line_widths: vec![12_700, 19_050, 28_575],
            part: None,
            xml: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_built_in_theme_has_a_distinct_name_and_twelve_colours() {
        let mut names: Vec<&str> = BUILT_IN.iter().map(|spec| spec.name).collect();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), BUILT_IN.len());
        for spec in BUILT_IN {
            let theme = spec.theme();
            assert_eq!(theme.colours.len(), 12);
            assert_eq!(theme.slot("accent1"), Some(&Colour::srgb(spec.colours[4])));
            // Text on the background has to be readable.
            assert_ne!(spec.colours[0], spec.colours[1]);
        }
    }
}
