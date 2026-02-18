//! The core of Alterion Open Deck: the presentation model, the `.pptx`
//! reader and writer, preset shape geometry, the blank templates and undo.
//! Nothing here draws or knows about windows.

pub mod chart;
pub mod comments;
pub mod diagram;
pub mod edit;
pub mod fields;
pub mod geometry;
pub mod history;
pub mod ink;
pub mod links;
pub mod master;
pub mod media;
pub mod odp;
pub mod picture;
pub mod potx;
pub mod ppt;
pub mod pptx;
pub mod presentation;
pub mod search;
pub mod sections;
pub mod shape;
pub mod spelling;
pub mod table;
pub mod templates;
pub mod text;
pub mod theme;
pub mod timing;
pub mod transition;
pub mod typing;
pub mod units;
pub mod xml;

pub use potx::DeckKind;
pub use presentation::{LayoutRef, Presentation, Slide};
