//! Colours worked out: a DrawingML colour (a theme slot, a system colour, a
//! value) with its transforms, resolved against a theme and a colour map into
//! the red, green, blue and alpha that get painted.

use adk_core::theme::{Colour, ColourBase, Theme};

/// A colour ready to paint. Alpha runs from 0 (clear) to 1 (opaque).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rgba {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: f32,
}

impl Rgba {
    pub const BLACK: Rgba = Rgba { r: 0, g: 0, b: 0, a: 1.0 };
    pub const WHITE: Rgba = Rgba { r: 255, g: 255, b: 255, a: 1.0 };

    pub fn rgb(value: u32) -> Self {
        Rgba { r: (value >> 16) as u8, g: (value >> 8) as u8, b: value as u8, a: 1.0 }
    }

    pub fn to_u32(self) -> u32 {
        (u32::from(self.r) << 16) | (u32::from(self.g) << 8) | u32::from(self.b)
    }

    /// `#rrggbb`, for SVG.
    pub fn hex(self) -> String {
        format!("#{:02x}{:02x}{:02x}", self.r, self.g, self.b)
    }

    /// Relative brightness, 0 to 1, for choosing text that reads on it.
    pub fn luma(self) -> f32 {
        (0.299 * f32::from(self.r) + 0.587 * f32::from(self.g) + 0.114 * f32::from(self.b)) / 255.0
    }
}

/// What a scheme colour is resolved against: the theme, and the colour map
/// that turns `tx1` and `bg1` into `dk1` and `lt1`.
#[derive(Clone, Copy)]
pub struct Palette<'a> {
    pub theme: &'a Theme,
    pub map: &'a [(String, String)],
}

impl Palette<'_> {
    /// The slot a mapped name (`tx1`, `bg2`) stands for.
    fn mapped<'n>(&'n self, name: &'n str) -> &'n str {
        self.map.iter().find(|(from, _)| from == name).map_or_else(
            || match name {
                "tx1" => "dk1",
                "bg1" => "lt1",
                "tx2" => "dk2",
                "bg2" => "lt2",
                other => other,
            },
            |(_, to)| to.as_str(),
        )
    }

    /// Resolve a colour. `placeholder` is what `phClr` stands for, the
    /// colour of the style reference that pointed here.
    pub fn resolve(&self, colour: &Colour, placeholder: Option<Rgba>) -> Rgba {
        let base = match &colour.base {
            ColourBase::Srgb(rgb) => Rgba::rgb(*rgb),
            ColourBase::Scheme(name) if name == "phClr" => placeholder.unwrap_or(Rgba::BLACK),
            ColourBase::Scheme(name) => {
                let slot = self.mapped(name);
                match self.theme.slot(slot) {
                    // A theme slot is itself a colour, usually a plain value
                    // or a system colour, never another scheme reference.
                    Some(inner) if !matches!(inner.base, ColourBase::Scheme(_)) => self.resolve(inner, None),
                    _ => fallback_slot(slot),
                }
            }
            ColourBase::System { name, last } => last.map(Rgba::rgb).unwrap_or_else(|| system(name)),
            ColourBase::Preset(name) => preset(name),
            ColourBase::Hsl { hue, sat, lum } => {
                let (r, g, b) = hsl_to_rgb(f64::from(*hue) / 60_000.0 / 360.0, f64::from(*sat) / 100_000.0, f64::from(*lum) / 100_000.0);
                Rgba { r, g, b, a: 1.0 }
            }
            ColourBase::ScRgb { r, g, b } => Rgba {
                r: to_srgb(f64::from(*r) / 100_000.0),
                g: to_srgb(f64::from(*g) / 100_000.0),
                b: to_srgb(f64::from(*b) / 100_000.0),
                a: 1.0,
            },
        };
        apply(base, &colour.transforms)
    }
}

/// The value a slot falls back to when a theme does not define it.
fn fallback_slot(slot: &str) -> Rgba {
    Rgba::rgb(match slot {
        "dk1" => 0x000000,
        "lt1" => 0xFFFFFF,
        "dk2" => 0x44546A,
        "lt2" => 0xE7E6E6,
        "accent1" => 0x4472C4,
        "accent2" => 0xED7D31,
        "accent3" => 0xA5A5A5,
        "accent4" => 0xFFC000,
        "accent5" => 0x5B9BD5,
        "accent6" => 0x70AD47,
        "hlink" => 0x0563C1,
        "folHlink" => 0x954F72,
        _ => 0x000000,
    })
}

fn system(name: &str) -> Rgba {
    match name {
        "window" | "highlightText" | "btnHighlight" => Rgba::WHITE,
        "btnFace" | "menu" => Rgba::rgb(0xF0F0F0),
        "grayText" => Rgba::rgb(0x6D6D6D),
        "highlight" => Rgba::rgb(0x0078D7),
        _ => Rgba::BLACK,
    }
}

/// The preset colours files actually use; anything else is black.
fn preset(name: &str) -> Rgba {
    Rgba::rgb(match name {
        "white" => 0xFFFFFF,
        "red" => 0xFF0000,
        "green" => 0x008000,
        "lime" => 0x00FF00,
        "blue" => 0x0000FF,
        "yellow" => 0xFFFF00,
        "cyan" | "aqua" => 0x00FFFF,
        "magenta" | "fuchsia" => 0xFF00FF,
        "gray" | "grey" => 0x808080,
        "silver" => 0xC0C0C0,
        "ltGray" | "ltGrey" => 0xD3D3D3,
        "dkGray" | "dkGrey" => 0xA9A9A9,
        "orange" => 0xFFA500,
        "purple" => 0x800080,
        "navy" => 0x000080,
        "maroon" => 0x800000,
        "olive" => 0x808000,
        "teal" => 0x008080,
        _ => 0x000000,
    })
}

fn to_linear(c: u8) -> f64 {
    let c = f64::from(c) / 255.0;
    if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
}

fn to_srgb(linear: f64) -> u8 {
    let linear = linear.clamp(0.0, 1.0);
    let c = if linear <= 0.003_130_8 { linear * 12.92 } else { 1.055 * linear.powf(1.0 / 2.4) - 0.055 };
    (c * 255.0).round().clamp(0.0, 255.0) as u8
}

pub fn rgb_to_hsl(r: u8, g: u8, b: u8) -> (f64, f64, f64) {
    let (r, g, b) = (f64::from(r) / 255.0, f64::from(g) / 255.0, f64::from(b) / 255.0);
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let l = (max + min) / 2.0;
    if (max - min).abs() < f64::EPSILON {
        return (0.0, 0.0, l);
    }
    let d = max - min;
    let s = if l > 0.5 { d / (2.0 - max - min) } else { d / (max + min) };
    let h = if max == r {
        (g - b) / d + if g < b { 6.0 } else { 0.0 }
    } else if max == g {
        (b - r) / d + 2.0
    } else {
        (r - g) / d + 4.0
    };
    (h / 6.0, s, l)
}

pub fn hsl_to_rgb(h: f64, s: f64, l: f64) -> (u8, u8, u8) {
    let to = |v: f64| (v * 255.0).round().clamp(0.0, 255.0) as u8;
    if s <= 0.0 {
        return (to(l), to(l), to(l));
    }
    let q = if l < 0.5 { l * (1.0 + s) } else { l + s - l * s };
    let p = 2.0 * l - q;
    let hue = |mut t: f64| {
        if t < 0.0 {
            t += 1.0;
        }
        if t > 1.0 {
            t -= 1.0;
        }
        if t < 1.0 / 6.0 {
            p + (q - p) * 6.0 * t
        } else if t < 0.5 {
            q
        } else if t < 2.0 / 3.0 {
            p + (q - p) * (2.0 / 3.0 - t) * 6.0
        } else {
            p
        }
    };
    (to(hue(h + 1.0 / 3.0)), to(hue(h)), to(hue(h - 1.0 / 3.0)))
}

/// Apply the transforms in order, as PowerPoint does.
fn apply(mut c: Rgba, transforms: &[(String, Option<i32>)]) -> Rgba {
    for (name, value) in transforms {
        let v = value.map_or(0.0, |v| f64::from(v) / 100_000.0);
        match name.as_str() {
            "lumMod" | "lumOff" | "satMod" | "satOff" | "hueMod" | "hueOff" => {
                let (mut h, mut s, mut l) = rgb_to_hsl(c.r, c.g, c.b);
                match name.as_str() {
                    "lumMod" => l *= v,
                    "lumOff" => l += v,
                    "satMod" => s *= v,
                    "satOff" => s += v,
                    "hueMod" => h *= v,
                    // hueOff is in 60000ths of a degree.
                    _ => h += value.map_or(0.0, |v| f64::from(v) / 60_000.0 / 360.0),
                }
                let (r, g, b) = hsl_to_rgb(h.rem_euclid(1.0), s.clamp(0.0, 1.0), l.clamp(0.0, 1.0));
                c = Rgba { r, g, b, a: c.a };
            }
            "shade" => {
                let f = |x: u8| to_srgb(to_linear(x) * v);
                c = Rgba { r: f(c.r), g: f(c.g), b: f(c.b), a: c.a };
            }
            "tint" => {
                let f = |x: u8| to_srgb(to_linear(x) * v + (1.0 - v));
                c = Rgba { r: f(c.r), g: f(c.g), b: f(c.b), a: c.a };
            }
            "alpha" => c.a = v as f32,
            "alphaMod" => c.a *= v as f32,
            "alphaOff" => c.a = (c.a + v as f32).clamp(0.0, 1.0),
            "comp" => {
                let (h, s, l) = rgb_to_hsl(c.r, c.g, c.b);
                let (r, g, b) = hsl_to_rgb((h + 0.5).rem_euclid(1.0), s, l);
                c = Rgba { r, g, b, a: c.a };
            }
            "inv" => c = Rgba { r: 255 - c.r, g: 255 - c.g, b: 255 - c.b, a: c.a },
            "gray" => {
                let y = (c.luma() * 255.0).round() as u8;
                c = Rgba { r: y, g: y, b: y, a: c.a };
            }
            _ => {}
        }
    }
    c
}

#[cfg(test)]
mod tests {
    use super::*;
    use adk_core::theme::BUILT_IN;

    #[test]
    fn scheme_colours_follow_the_map_and_the_theme() {
        let theme = BUILT_IN[0].theme();
        let map = vec![("tx1".to_string(), "dk1".to_string()), ("bg1".to_string(), "lt1".to_string())];
        let palette = Palette { theme: &theme, map: &map };
        assert_eq!(palette.resolve(&Colour::scheme("tx1"), None).to_u32(), BUILT_IN[0].colours[0]);
        assert_eq!(palette.resolve(&Colour::scheme("bg1"), None), Rgba::WHITE);
        assert_eq!(palette.resolve(&Colour::scheme("phClr"), Some(Rgba::rgb(0x123456))).to_u32(), 0x123456);
    }

    #[test]
    fn luminance_transforms_lighten_and_darken() {
        let theme = BUILT_IN[0].theme();
        let palette = Palette { theme: &theme, map: &[] };
        let base = palette.resolve(&Colour::srgb(0x4080C0), None);
        let lighter = palette.resolve(&Colour::srgb(0x4080C0).with("lumMod", 60_000).with("lumOff", 40_000), None);
        let darker = palette.resolve(&Colour::srgb(0x4080C0).with("lumMod", 50_000), None);
        assert!(lighter.luma() > base.luma());
        assert!(darker.luma() < base.luma());
        let half = palette.resolve(&Colour::srgb(0).with("alpha", 50_000), None);
        assert!((half.a - 0.5).abs() < 1e-6);
    }

    #[test]
    fn hsl_round_trips() {
        for rgb in [0x000000u32, 0xFFFFFF, 0x336699, 0xC2491D] {
            let c = Rgba::rgb(rgb);
            let (h, s, l) = rgb_to_hsl(c.r, c.g, c.b);
            let (r, g, b) = hsl_to_rgb(h, s, l);
            assert_eq!((r, g, b), (c.r, c.g, c.b));
        }
    }
}
