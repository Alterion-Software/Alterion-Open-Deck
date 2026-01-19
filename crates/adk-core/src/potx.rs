//! Owned by WP8 (backstage, print, export, other formats). Written by the
//! scaffold.
//!
//! A presentation, a template and a show are the same package with a
//! different content type on `presentation.xml`. Saving a template as a
//! presentation has to change it, or PowerPoint asks to repair the file.

/// Which of the three a package is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeckKind {
    Presentation,
    Template,
    Show,
}

impl DeckKind {
    pub const ALL: [DeckKind; 3] = [DeckKind::Presentation, DeckKind::Template, DeckKind::Show];

    /// The content type of the main part.
    pub fn content_type(self) -> &'static str {
        match self {
            DeckKind::Presentation => "application/vnd.openxmlformats-officedocument.presentationml.presentation.main+xml",
            DeckKind::Template => "application/vnd.openxmlformats-officedocument.presentationml.template.main+xml",
            DeckKind::Show => "application/vnd.openxmlformats-officedocument.presentationml.slideshow.main+xml",
        }
    }

    pub fn extension(self) -> &'static str {
        match self {
            DeckKind::Presentation => "pptx",
            DeckKind::Template => "potx",
            DeckKind::Show => "ppsx",
        }
    }

    /// The kind a file name says, by its ending.
    pub fn from_path(path: &std::path::Path) -> Option<Self> {
        let ext = path.extension()?.to_str()?.to_ascii_lowercase();
        DeckKind::ALL.into_iter().find(|kind| kind.extension() == ext)
    }

    /// The kind a main part's content type says. Macro-enabled variants
    /// read as their plain kind; the macros are kept as parts either way.
    pub fn from_content_type(content_type: &str) -> Option<Self> {
        let plain = content_type.replace("macroEnabled.", "").replace("ms-powerpoint.", "openxmlformats-officedocument.presentationml.");
        DeckKind::ALL.into_iter().find(|kind| kind.content_type() == plain)
            .or_else(|| content_type.contains("presentationml").then_some(DeckKind::Presentation))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_kind_reads_back_from_its_name_and_its_type() {
        for kind in DeckKind::ALL {
            let name = format!("deck.{}", kind.extension().to_uppercase());
            assert_eq!(DeckKind::from_path(std::path::Path::new(&name)), Some(kind));
            assert_eq!(DeckKind::from_content_type(kind.content_type()), Some(kind));
        }
        assert_eq!(DeckKind::from_path(std::path::Path::new("deck.odp")), None);
    }
}
