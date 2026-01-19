//! Owned by WP4 (slide show, presenter view, transitions). Written by the
//! scaffold.
//!
//! A slide's transition as data. The scaffold reads it so the show and the
//! Transitions tab can say what it is; the element itself stays in the
//! slide's kept tree (inside `mc:AlternateContent` when PowerPoint 2010 or
//! later wrote it) and is written back untouched.

/// `p:transition`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Transition {
    /// The effect's element name (`fade`, `push`, `p14:vortex`), or empty
    /// for a cut with no effect element.
    pub kind: String,
    /// `p14:dur` (milliseconds) where it is given.
    pub duration_ms: Option<u32>,
    /// `advClick`, true unless it says otherwise.
    pub on_click: bool,
    /// `advTm`, milliseconds.
    pub after_ms: Option<u32>,
}
