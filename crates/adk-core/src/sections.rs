//! Owned by WP6 (views and organisation). Written by the scaffold.
//!
//! Sections, from `p14:sectionLst` in `presentation.xml`'s extension list.
//! Read so they can be shown; the list stays in the presentation's kept tree
//! and is written back untouched, which keeps it right as long as no slide is
//! added or removed. WP6 rewrites it when slides change.

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Section {
    pub name: String,
    /// `p14:sldId id`, the slide ids in the section, in order.
    pub slide_ids: Vec<u32>,
}
