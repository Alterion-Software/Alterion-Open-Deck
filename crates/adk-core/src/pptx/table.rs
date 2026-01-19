//! Owned by WP7 (tables). Written by the scaffold.
//!
//! The grid of an `a:tbl`, enough to draw its outline. The table itself is
//! kept whole in its frame and written back untouched.

use crate::table::Table;
use crate::units::Emu;
use crate::xml::Element;

pub fn read_grid(tbl: &Element) -> Table {
    Table {
        columns: tbl
            .child("tblGrid")
            .map(|g| g.children_named("gridCol").map(|c| Emu(c.attr_i64("w").unwrap_or(0))).collect())
            .unwrap_or_default(),
        rows: tbl.children_named("tr").map(|r| Emu(r.attr_i64("h").unwrap_or(0))).collect(),
    }
}
