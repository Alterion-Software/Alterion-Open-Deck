//! The units PresentationML counts in, as types that cannot be mixed up.
//!
//! The model holds these and nothing else. Conversion to pixels happens in
//! one place in `adk-render`, with the zoom and the window's scale; a value
//! that went to pixels and back would drift by an EMU at a time and make a
//! file look changed that was not.

/// English Metric Units: 914400 to the inch, 12700 to the point, 360000 to
/// the centimetre. Every offset and size in a deck.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct Emu(pub i64);

/// An angle in 60000ths of a degree, as `rot` and the guide formulas count.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct Angle(pub i32);

/// A share in thousandths of a percent: 100000 is 100%.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct Pct(pub i32);

/// A font size in hundredths of a point: `sz="1800"` is 18 pt.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct Hpt(pub i32);

impl Emu {
    pub const PER_INCH: i64 = 914_400;
    pub const PER_POINT: i64 = 12_700;
    pub const PER_CM: i64 = 360_000;

    pub fn from_points(points: f64) -> Self {
        Emu((points * Self::PER_POINT as f64).round() as i64)
    }

    pub fn from_inches(inches: f64) -> Self {
        Emu((inches * Self::PER_INCH as f64).round() as i64)
    }

    pub fn points(self) -> f64 {
        self.0 as f64 / Self::PER_POINT as f64
    }

    pub fn inches(self) -> f64 {
        self.0 as f64 / Self::PER_INCH as f64
    }
}

impl std::ops::Add for Emu {
    type Output = Emu;
    fn add(self, other: Emu) -> Emu {
        Emu(self.0 + other.0)
    }
}

impl std::ops::Sub for Emu {
    type Output = Emu;
    fn sub(self, other: Emu) -> Emu {
        Emu(self.0 - other.0)
    }
}

impl Angle {
    pub const PER_DEGREE: i32 = 60_000;

    pub fn degrees(self) -> f64 {
        self.0 as f64 / Self::PER_DEGREE as f64
    }

    pub fn from_degrees(degrees: f64) -> Self {
        Angle((degrees * Self::PER_DEGREE as f64).round() as i32)
    }
}

impl Pct {
    pub const WHOLE: i32 = 100_000;

    pub fn fraction(self) -> f64 {
        self.0 as f64 / Self::WHOLE as f64
    }
}

impl Hpt {
    pub fn points(self) -> f64 {
        self.0 as f64 / 100.0
    }

    pub fn from_points(points: f64) -> Self {
        Hpt((points * 100.0).round() as i32)
    }
}

/// A position or a size, in EMU.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Point {
    pub x: Emu,
    pub y: Emu,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Size {
    pub cx: Emu,
    pub cy: Emu,
}

impl Size {
    pub const WIDESCREEN: Size = Size { cx: Emu(12_192_000), cy: Emu(6_858_000) };
    pub const STANDARD: Size = Size { cx: Emu(9_144_000), cy: Emu(6_858_000) };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn units_convert_both_ways_without_drift() {
        assert_eq!(Emu::from_points(18.0), Emu(228_600));
        assert_eq!(Emu(228_600).points(), 18.0);
        assert_eq!(Emu::from_inches(1.0).0, Emu::PER_INCH);
        assert_eq!(Emu(Emu::PER_INCH).inches(), 1.0);
        for points in [0.5, 7.25, 18.0, 44.0, 612.0] {
            assert_eq!(Emu::from_points(points).points(), points);
        }
        assert_eq!(Angle::from_degrees(90.0), Angle(5_400_000));
        assert_eq!(Angle(2_700_000).degrees(), 45.0);
        assert_eq!(Pct(75_000).fraction(), 0.75);
        assert_eq!(Hpt(1800).points(), 18.0);
        assert_eq!(Hpt::from_points(10.5), Hpt(1050));
        assert_eq!(Emu(10) + Emu(5) - Emu(3), Emu(12));
    }

    #[test]
    fn the_default_slide_is_widescreen() {
        assert_eq!(Size::WIDESCREEN.cx.inches(), 13.333333333333334);
        assert_eq!(Size::WIDESCREEN.cy.inches(), 7.5);
    }
}
