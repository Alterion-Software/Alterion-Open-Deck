//! Owned by WP7 (tables). Written by the scaffold.
//!
//! A table's grid, enough to draw its outline. Cell text, styles, merges and
//! borders stay in the frame's kept XML until WP7 models them.

use crate::units::Emu;

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Table {
    /// `a:gridCol w`, left to right.
    pub columns: Vec<Emu>,
    /// `a:tr h`, top to bottom.
    pub rows: Vec<Emu>,
}
