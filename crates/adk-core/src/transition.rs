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

/// Morph's pairs: which shape on the slide before becomes which on the
/// slide after, as (before id, after id). A name that starts with `!!` on
/// both slides is a forced match, as in PowerPoint; otherwise shapes match
/// by the same name, then text shapes by the same text. Each shape is used
/// once.
pub fn morph_pairs(before: &crate::presentation::Slide, after: &crate::presentation::Slide) -> Vec<(u32, u32)> {
    use crate::shape::Shape;
    type Info = (u32, String, String);
    let info = |s: &Shape| -> Option<Info> {
        let nv = s.nv()?;
        let text = s.text().map(crate::text::TextBody::plain_text).unwrap_or_default();
        Some((nv.id, nv.name.clone(), text))
    };
    let a: Vec<Info> = before.tree.iter().filter_map(info).collect();
    let b: Vec<Info> = after.tree.iter().filter_map(info).collect();
    let mut used_a = Vec::new();
    let mut used_b = Vec::new();
    let mut out = Vec::new();
    type Rule = dyn Fn(&Info, &Info) -> bool;
    let rules: [&Rule; 3] = [
        &|x, y| x.1.starts_with("!!") && x.1 == y.1,
        &|x, y| !x.1.is_empty() && x.1 == y.1,
        &|x, y| !x.2.trim().is_empty() && x.2 == y.2,
    ];
    for rule in rules {
        for x in &a {
            if used_a.contains(&x.0) {
                continue;
            }
            if let Some(y) = b.iter().find(|y| !used_b.contains(&y.0) && rule(x, y)) {
                used_a.push(x.0);
                used_b.push(y.0);
                out.push((x.0, y.0));
            }
        }
    }
    out
}

#[cfg(test)]
mod morph_tests {
    #[test]
    fn shapes_pair_by_forced_name_then_name_then_text() {
        let mut pres = crate::templates::blank(&crate::theme::BUILT_IN[0]);
        let layout = pres.slides[0].layout;
        pres.add_slide(layout, Some(0)).unwrap();
        let rename = |pres: &mut crate::presentation::Presentation, slide: usize, at: usize, name: &str| {
            let s = pres.slide_mut(slide).unwrap();
            if let crate::shape::Shape::Sp(sp) = &mut s.tree[at] {
                sp.nv.name = name.into();
            }
        };
        rename(&mut pres, 0, 0, "!!Logo");
        rename(&mut pres, 1, 1, "!!Logo");
        let pairs = super::morph_pairs(&pres.slides[0], &pres.slides[1]);
        let a0 = pres.slides[0].tree[0].id().unwrap();
        let b1 = pres.slides[1].tree[1].id().unwrap();
        assert!(pairs.contains(&(a0, b1)), "{pairs:?}");
        // The others are named differently ("Title 1", "Subtitle 2") and hold no text.
        assert_eq!(pairs.len(), 1);
    }
}
