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
    /// The effect's direction (`dir`: `l`, `r`, `u`, `d`, `horz`, `in`),
    /// where it has one.
    pub dir: Option<String>,
}

/// The effects the Transitions gallery offers: element name, label. All but
/// Morph are in the 2006 namespace every reader knows; Morph is written with
/// a fade as its fallback.
pub const GALLERY: [(&str, &str); 15] = [
    ("", "None"),
    ("p:cut", "Cut"),
    ("p:fade", "Fade"),
    ("p:push", "Push"),
    ("p:wipe", "Wipe"),
    ("p:split", "Split"),
    ("p:cover", "Cover"),
    ("p:pull", "Uncover"),
    ("p:randomBar", "Random Bars"),
    ("p:zoom", "Zoom"),
    ("p:dissolve", "Dissolve"),
    ("p:circle", "Shape"),
    ("p:checker", "Checkerboard"),
    ("p:blinds", "Blinds"),
    ("p159:morph", "Morph"),
];

impl Transition {
    /// The gallery's name for the effect.
    pub fn label(&self) -> &'static str {
        let local = self.kind.rsplit(':').next().unwrap_or_default();
        GALLERY.iter().find(|(k, _)| k.rsplit(':').next() == Some(local)).map_or("Custom", |(_, l)| l)
    }

    /// How long the effect runs: its own duration, else the speed preset.
    pub fn duration(&self) -> u32 {
        self.duration_ms.unwrap_or(700)
    }
}
