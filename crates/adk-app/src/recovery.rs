//! Keeping unsaved work through a crash, a kill, or a forgotten window.
//!
//! The mechanism (where snapshots live, whose they are, which are abandoned)
//! is the shell's, in `alterion_shell::recovery`. What is Open Deck's own is
//! what a snapshot is: the presentation written as `.pptx`, and read back the
//! same way to be sure it opens before it is offered.

use std::path::Path;

use adk_core::{DeckKind, Presentation};
use alterion_shell::recovery::Snapshot;
pub use alterion_shell::recovery::{INTERVAL_SECONDS, Recovered, clear};

/// A presentation as a snapshot.
struct Deck<'a>(&'a Presentation);

impl Snapshot for Deck<'_> {
    const EXTENSION: &'static str = "pptx";
    const UNTITLED: &'static str = "Untitled presentation";

    fn write_to(&self, path: &Path) -> Result<(), String> {
        let bytes = adk_core::pptx::write(self.0, DeckKind::Presentation).map_err(|e| e.to_string())?;
        std::fs::write(path, bytes).map_err(|e| e.to_string())
    }

    fn opens(path: &Path) -> bool {
        std::fs::read(path).ok().is_some_and(|bytes| adk_core::pptx::read(&bytes).is_ok())
    }
}

/// Snapshot the presentation, remembering where it was saved if it ever was.
pub fn write(pres: &Presentation, origin: Option<&Path>) {
    alterion_shell::recovery::write(&Deck(pres), origin);
}

/// Remove this session's snapshot: the work it held is saved or abandoned.
pub fn discard() {
    alterion_shell::recovery::discard::<Deck<'_>>();
}

/// Snapshots left by sessions that are no longer running.
pub fn find_abandoned() -> Vec<Recovered> {
    alterion_shell::recovery::find_abandoned::<Deck<'_>>()
}
