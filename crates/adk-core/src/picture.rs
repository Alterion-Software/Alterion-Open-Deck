//! Owned by WP5 (pictures and Picture Format). Written by the scaffold.
//!
//! What a picture says beyond the shape it sits in. The scaffold reads the
//! crop (`a:srcRect`); recolouring, effects and the rest stay in the picture's
//! kept XML until WP5 models them.

use crate::units::Pct;

/// The part of a picture's own shape that the scaffold names.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PictureExtras {
    /// `a:srcRect l t r b`: how much of each edge is cropped away.
    pub crop: [Pct; 4],
}

/// The picture formats a deck can carry, by part extension, with the content
/// type each one is declared as.
pub const FORMATS: [(&str, &str); 8] = [
    ("png", "image/png"),
    ("jpeg", "image/jpeg"),
    ("jpg", "image/jpeg"),
    ("gif", "image/gif"),
    ("bmp", "image/bmp"),
    ("tiff", "image/tiff"),
    ("svg", "image/svg+xml"),
    ("emf", "image/x-emf"),
];
