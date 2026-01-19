//! Owned by WP2 (shapes, geometry and arrange). Written by the scaffold.
//!
//! The starter set of preset shapes, written out from the guide formulas
//! the standard describes for each (ECMA-376 Part 1, 20.1.10.56). This file
//! is our own transcription in a short notation, not the standard's XML:
//!
//! - `guides`: `name = formula` pairs separated by `;`, in order.
//! - `path`: commands separated by `;`: `M x y`, `L x y`, `A wR hR st sw`
//!   (an arc), `Z` (close).
//! - `text`: the text rectangle as four guides, left top right bottom.
//!
//! Where the standard's text rectangle needs guides beyond the outline, the
//! shapes below use a plainer one of their own, noted at the shape.

pub struct Preset {
    /// The `prst` value.
    pub name: &'static str,
    /// The name Insert, Shapes shows.
    pub display: &'static str,
    /// Adjust values and their defaults.
    pub adjust: &'static [(&'static str, i64)],
    pub guides: &'static str,
    pub path: &'static str,
    pub text: &'static str,
    /// Whether the outline is filled: a line is only stroked.
    pub fill: bool,
}

pub const STARTER: [Preset; 19] = [
    Preset {
        name: "rect",
        display: "Rectangle",
        adjust: &[],
        guides: "",
        path: "M l t; L r t; L r b; L l b; Z",
        text: "l t r b",
        fill: true,
    },
    Preset {
        name: "roundRect",
        display: "Rectangle: Rounded Corners",
        adjust: &[("adj", 16_667)],
        guides: "a = pin 0 adj 50000; dx1 = */ ss a 100000; x2 = +- r 0 dx1; y2 = +- b 0 dx1; \
                 il = */ dx1 29289 100000; ir = +- r 0 il; ib = +- b 0 il",
        path: "M l dx1; A dx1 dx1 cd2 cd4; L x2 t; A dx1 dx1 3cd4 cd4; L r y2; A dx1 dx1 0 cd4; L dx1 b; \
               A dx1 dx1 cd4 cd4; Z",
        text: "il il ir ib",
        fill: true,
    },
    Preset {
        name: "ellipse",
        display: "Oval",
        adjust: &[],
        guides: "idx = cos wd2 2700000; idy = sin hd2 2700000; il = +- hc 0 idx; ir = +- hc idx 0; \
                 it = +- vc 0 idy; ib = +- vc idy 0",
        path: "M l vc; A wd2 hd2 cd2 cd4; A wd2 hd2 3cd4 cd4; A wd2 hd2 0 cd4; A wd2 hd2 cd4 cd4; Z",
        text: "il it ir ib",
        fill: true,
    },
    Preset {
        name: "triangle",
        display: "Isosceles Triangle",
        adjust: &[("adj", 50_000)],
        guides: "a = pin 0 adj 100000; x1 = */ w a 200000; x2 = */ w a 100000; x3 = +- x1 wd2 0",
        path: "M l b; L x2 t; L r b; Z",
        text: "x1 vc x3 b",
        fill: true,
    },
    Preset {
        name: "rtTriangle",
        display: "Right Triangle",
        adjust: &[],
        guides: "it = */ h 7 12; ir = */ w 7 12; ib = */ h 11 12",
        path: "M l b; L l t; L r b; Z",
        text: "wd12 it ir ib",
        fill: true,
    },
    Preset {
        name: "diamond",
        display: "Diamond",
        adjust: &[],
        guides: "ir = */ w 3 4; ib = */ h 3 4",
        path: "M l vc; L hc t; L r vc; L hc b; Z",
        text: "wd4 hd4 ir ib",
        fill: true,
    },
    Preset {
        name: "pentagon",
        display: "Pentagon",
        adjust: &[("hf", 105_146), ("vf", 110_557)],
        guides: "swd2 = */ wd2 hf 100000; shd2 = */ hd2 vf 100000; svc = */ vc vf 100000; \
                 dx1 = cos swd2 1080000; dx2 = cos swd2 18360000; dy1 = sin shd2 1080000; dy2 = sin shd2 18360000; \
                 x1 = +- hc 0 dx1; x2 = +- hc 0 dx2; x3 = +- hc dx2 0; x4 = +- hc dx1 0; \
                 y1 = +- svc 0 dy1; y2 = +- svc 0 dy2; it = */ y1 dx2 dx1",
        path: "M x1 y1; L hc t; L x4 y1; L x3 y2; L x2 y2; Z",
        text: "x2 it x3 y2",
        fill: true,
    },
    // Text rectangle: the inner box between the slanted sides (our own).
    Preset {
        name: "hexagon",
        display: "Hexagon",
        adjust: &[("adj", 25_000), ("vf", 115_470)],
        guides: "maxAdj = */ 50000 w ss; a = pin 0 adj maxAdj; shd2 = */ hd2 vf 100000; x1 = */ ss a 100000; \
                 x2 = +- r 0 x1; dy1 = sin shd2 3600000; y1 = +- vc 0 dy1; y2 = +- vc dy1 0",
        path: "M l vc; L x1 y1; L x2 y1; L r vc; L x2 y2; L x1 y2; Z",
        text: "x1 y1 x2 y2",
        fill: true,
    },
    Preset {
        name: "octagon",
        display: "Octagon",
        adjust: &[("adj", 29_289)],
        guides: "a = pin 0 adj 50000; x1 = */ ss a 100000; x2 = +- r 0 x1; y2 = +- b 0 x1; il = */ x1 1 2; \
                 ir = +- r 0 il; ib = +- b 0 il",
        path: "M l x1; L x1 t; L x2 t; L r x1; L r y2; L x2 b; L x1 b; L l y2; Z",
        text: "il il ir ib",
        fill: true,
    },
    Preset {
        name: "star5",
        display: "Star: 5 Points",
        adjust: &[("adj", 19_098), ("hf", 105_146), ("vf", 110_557)],
        guides: "a = pin 0 adj 50000; swd2 = */ wd2 hf 100000; shd2 = */ hd2 vf 100000; svc = */ vc vf 100000; \
                 dx1 = cos swd2 1080000; dx2 = cos swd2 18360000; dy1 = sin shd2 1080000; dy2 = sin shd2 18360000; \
                 x1 = +- hc 0 dx1; x2 = +- hc 0 dx2; x3 = +- hc dx2 0; x4 = +- hc dx1 0; \
                 y1 = +- svc 0 dy1; y2 = +- svc 0 dy2; iwd2 = */ swd2 a 50000; ihd2 = */ shd2 a 50000; \
                 sdx1 = cos iwd2 20520000; sdx2 = cos iwd2 3240000; sdy1 = sin ihd2 3240000; sdy2 = sin ihd2 20520000; \
                 sx1 = +- hc 0 sdx1; sx2 = +- hc 0 sdx2; sx3 = +- hc sdx2 0; sx4 = +- hc sdx1 0; \
                 sy1 = +- svc 0 sdy1; sy2 = +- svc 0 sdy2; sy3 = +- svc ihd2 0",
        path: "M x1 y1; L sx2 sy1; L hc t; L sx3 sy1; L x4 y1; L sx4 sy2; L x3 y2; L hc sy3; L x2 y2; L sx1 sy2; Z",
        text: "sx1 sy1 sx4 sy3",
        fill: true,
    },
    Preset {
        name: "rightArrow",
        display: "Arrow: Right",
        adjust: &[("adj1", 50_000), ("adj2", 50_000)],
        guides: "maxAdj2 = */ 100000 w ss; a1 = pin 0 adj1 100000; a2 = pin 0 adj2 maxAdj2; dx1 = */ ss a2 100000; \
                 x1 = +- r 0 dx1; dy1 = */ h a1 200000; y1 = +- vc 0 dy1; y2 = +- vc dy1 0; dx2 = */ y1 dx1 hd2; \
                 x2 = +- x1 dx2 0",
        path: "M l y1; L x1 y1; L x1 t; L r vc; L x1 b; L x1 y2; L l y2; Z",
        text: "l y1 x2 y2",
        fill: true,
    },
    Preset {
        name: "leftArrow",
        display: "Arrow: Left",
        adjust: &[("adj1", 50_000), ("adj2", 50_000)],
        guides: "maxAdj2 = */ 100000 w ss; a1 = pin 0 adj1 100000; a2 = pin 0 adj2 maxAdj2; dx2 = */ ss a2 100000; \
                 x2 = +- l dx2 0; dy1 = */ h a1 200000; y1 = +- vc 0 dy1; y2 = +- vc dy1 0; dx1 = */ y1 dx2 hd2; \
                 x1 = +- x2 0 dx1",
        path: "M l vc; L x2 t; L x2 y1; L r y1; L r y2; L x2 y2; L x2 b; Z",
        text: "x1 y1 r y2",
        fill: true,
    },
    Preset {
        name: "upArrow",
        display: "Arrow: Up",
        adjust: &[("adj1", 50_000), ("adj2", 50_000)],
        guides: "maxAdj2 = */ 100000 h ss; a1 = pin 0 adj1 100000; a2 = pin 0 adj2 maxAdj2; dy2 = */ ss a2 100000; \
                 y2 = +- t dy2 0; dx1 = */ w a1 200000; x1 = +- hc 0 dx1; x2 = +- hc dx1 0; dy1 = */ x1 dy2 wd2; \
                 y1 = +- y2 0 dy1",
        path: "M l y2; L hc t; L r y2; L x2 y2; L x2 b; L x1 b; L x1 y2; Z",
        text: "x1 y1 x2 b",
        fill: true,
    },
    Preset {
        name: "downArrow",
        display: "Arrow: Down",
        adjust: &[("adj1", 50_000), ("adj2", 50_000)],
        guides: "maxAdj2 = */ 100000 h ss; a1 = pin 0 adj1 100000; a2 = pin 0 adj2 maxAdj2; dy1 = */ ss a2 100000; \
                 y1 = +- b 0 dy1; dx1 = */ w a1 200000; x1 = +- hc 0 dx1; x2 = +- hc dx1 0; dy2 = */ x1 dy1 wd2; \
                 y2 = +- y1 dy2 0",
        path: "M l y1; L x1 y1; L x1 t; L x2 t; L x2 y1; L r y1; L hc b; Z",
        text: "x1 t x2 y2",
        fill: true,
    },
    Preset {
        name: "line",
        display: "Line",
        adjust: &[],
        guides: "",
        path: "M l t; L r b",
        text: "l t r b",
        fill: false,
    },
    Preset {
        name: "chevron",
        display: "Arrow: Chevron",
        adjust: &[("adj", 50_000)],
        guides: "maxAdj = */ 100000 w ss; a = pin 0 adj maxAdj; x1 = */ ss a 100000; x2 = +- r 0 x1; \
                 dx = +- x2 0 x1; il = ?: dx x1 l; ir = ?: dx x2 r",
        path: "M l t; L x2 t; L r vc; L x2 b; L l b; L x1 vc; Z",
        text: "il t ir b",
        fill: true,
    },
    Preset {
        name: "homePlate",
        display: "Arrow: Pentagon",
        adjust: &[("adj", 50_000)],
        guides: "maxAdj = */ 100000 w ss; a = pin 0 adj maxAdj; dx1 = */ ss a 100000; x1 = +- r 0 dx1; \
                 ir = +/ x1 r 2",
        path: "M l t; L x1 t; L r vc; L x1 b; L l b; Z",
        text: "l t ir b",
        fill: true,
    },
    // Text rectangle: halfway into each slant (our own).
    Preset {
        name: "parallelogram",
        display: "Parallelogram",
        adjust: &[("adj", 25_000)],
        guides: "maxAdj = */ 100000 w ss; a = pin 0 adj maxAdj; x1 = */ ss a 200000; x2 = */ ss a 100000; \
                 x5 = +- r 0 x1; x6 = +- r 0 x2",
        path: "M l b; L x2 t; L r t; L x6 b; Z",
        text: "x1 t x5 b",
        fill: true,
    },
    Preset {
        name: "trapezoid",
        display: "Trapezoid",
        adjust: &[("adj", 25_000)],
        guides: "maxAdj = */ 50000 w ss; a = pin 0 adj maxAdj; x2 = */ ss a 100000; x3 = +- r 0 x2; \
                 il = */ wd3 a maxAdj; it = */ hd3 a maxAdj; ir = +- r 0 il",
        path: "M l b; L x2 t; L x3 t; L r b; Z",
        text: "il it ir b",
        fill: true,
    },
];

pub fn find(name: &str) -> Option<&'static Preset> {
    STARTER.iter().find(|p| p.name == name)
}
