//! Slides worked out into what to paint: inheritance resolved, colours
//! resolved, text laid out, all of it written as SVG by one renderer. The
//! canvas, the thumbnails, the slide show, exported pictures and the PDF are
//! all drawn from that one SVG. No windowing.

pub mod colour;
pub mod fonts;
pub mod layout;
pub mod pdf;
pub mod raster;
pub mod resolve;
pub mod style;
pub mod svg;

pub use svg::{Options, Placed};
