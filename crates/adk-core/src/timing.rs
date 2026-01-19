//! Owned by WP9 (animations). Written by the scaffold.
//!
//! `p:timing`, the animation tree. The scaffold keeps it in the slide's tree
//! and records only how many effects the main sequence has, so the slide
//! sorter can mark animated slides; WP9 models and evaluates the tree.

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Timing {
    /// Effects in the main sequence (`p:cTn presetClass`), counted.
    pub effects: usize,
}
