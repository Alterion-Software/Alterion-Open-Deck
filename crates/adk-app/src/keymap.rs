//! The commands the keyboard can run in Open Deck.
//!
//! The mechanism (bindings held as data, written to the settings file,
//! installed with gpui) is the shell's; this is the list.

use alterion_shell::keymap::Command;

/// Something the keyboard can be pointed at. Everything the application can
/// do from a key press is here, including what has no binding by default:
/// the Keyboard page is generated from this list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Action {
    // File
    New,
    Open,
    Save,
    SaveAs,
    Print,
    Export,
    Close,
    // Edit
    Undo,
    Redo,
    Cut,
    Copy,
    Paste,
    Duplicate,
    Delete,
    SelectAll,
    Find,
    Replace,
    // Format
    Bold,
    Italic,
    Underline,
    AlignLeft,
    AlignCentre,
    AlignRight,
    Justify,
    GrowFont,
    ShrinkFont,
    // Slides and objects
    NewSlide,
    Group,
    Ungroup,
    InsertLink,
    InsertTextBox,
    InsertPicture,
    // Slide Show
    StartShow,
    StartFromCurrent,
    // View
    ZoomIn,
    ZoomOut,
    FitToWindow,
    NextSlide,
    PreviousSlide,
}

impl Action {
    /// Whether the command is built. Every command here is.
    pub fn available(self) -> bool {
        true
    }

    pub const ALL: [Action; 39] = [
        Action::New,
        Action::Open,
        Action::Save,
        Action::SaveAs,
        Action::Print,
        Action::Export,
        Action::Close,
        Action::Undo,
        Action::Redo,
        Action::Cut,
        Action::Copy,
        Action::Paste,
        Action::Duplicate,
        Action::Delete,
        Action::SelectAll,
        Action::Find,
        Action::Replace,
        Action::Bold,
        Action::Italic,
        Action::Underline,
        Action::AlignLeft,
        Action::AlignCentre,
        Action::AlignRight,
        Action::Justify,
        Action::GrowFont,
        Action::ShrinkFont,
        Action::NewSlide,
        Action::Group,
        Action::Ungroup,
        Action::InsertLink,
        Action::InsertTextBox,
        Action::InsertPicture,
        Action::StartShow,
        Action::StartFromCurrent,
        Action::ZoomIn,
        Action::ZoomOut,
        Action::FitToWindow,
        Action::NextSlide,
        Action::PreviousSlide,
    ];

    /// The part of the Keyboard page the action is listed under.
    pub fn group(self) -> &'static str {
        use Action::*;
        match self {
            New | Open | Save | SaveAs | Print | Export | Close => "File",
            Undo | Redo | Cut | Copy | Paste | Duplicate | Delete | SelectAll | Find | Replace => "Edit",
            Bold | Italic | Underline | AlignLeft | AlignCentre | AlignRight | Justify | GrowFont | ShrinkFont => {
                "Format"
            }
            NewSlide | Group | Ungroup | InsertLink | InsertTextBox | InsertPicture => "Insert",
            StartShow | StartFromCurrent => "Slide Show",
            ZoomIn | ZoomOut | FitToWindow | NextSlide | PreviousSlide => "View",
        }
    }

    /// What the Keyboard page calls it.
    pub fn label(self) -> &'static str {
        use Action::*;
        match self {
            New => "New presentation",
            Open => "Open",
            Save => "Save",
            SaveAs => "Save As",
            Print => "Print",
            Export => "Export",
            Close => "Close presentation",
            Undo => "Undo",
            Redo => "Redo",
            Cut => "Cut",
            Copy => "Copy",
            Paste => "Paste",
            Duplicate => "Duplicate",
            Delete => "Delete",
            SelectAll => "Select all",
            Find => "Find",
            Replace => "Replace",
            Bold => "Bold",
            Italic => "Italic",
            Underline => "Underline",
            AlignLeft => "Align left",
            AlignCentre => "Centre",
            AlignRight => "Align right",
            Justify => "Justify",
            GrowFont => "Increase font size",
            ShrinkFont => "Decrease font size",
            NewSlide => "New slide",
            Group => "Group",
            Ungroup => "Ungroup",
            InsertLink => "Insert link",
            InsertTextBox => "Insert text box",
            InsertPicture => "Insert picture",
            StartShow => "From beginning",
            StartFromCurrent => "From current slide",
            ZoomIn => "Zoom in",
            ZoomOut => "Zoom out",
            FitToWindow => "Fit slide to window",
            NextSlide => "Next slide",
            PreviousSlide => "Previous slide",
        }
    }

    /// The name used in the settings file. Stable: renaming one loses a
    /// user's binding for it.
    pub fn key(self) -> &'static str {
        use Action::*;
        match self {
            New => "new",
            Open => "open",
            Save => "save",
            SaveAs => "save_as",
            Print => "print",
            Export => "export",
            Close => "close",
            Undo => "undo",
            Redo => "redo",
            Cut => "cut",
            Copy => "copy",
            Paste => "paste",
            Duplicate => "duplicate",
            Delete => "delete",
            SelectAll => "select_all",
            Find => "find",
            Replace => "replace",
            Bold => "bold",
            Italic => "italic",
            Underline => "underline",
            AlignLeft => "align_left",
            AlignCentre => "align_centre",
            AlignRight => "align_right",
            Justify => "justify",
            GrowFont => "grow_font",
            ShrinkFont => "shrink_font",
            NewSlide => "new_slide",
            Group => "group",
            Ungroup => "ungroup",
            InsertLink => "insert_link",
            InsertTextBox => "insert_text_box",
            InsertPicture => "insert_picture",
            StartShow => "start_show",
            StartFromCurrent => "start_from_current",
            ZoomIn => "zoom_in",
            ZoomOut => "zoom_out",
            FitToWindow => "fit_to_window",
            NextSlide => "next_slide",
            PreviousSlide => "previous_slide",
        }
    }

    /// What the action is bound to out of the box. PowerPoint's chords, so
    /// muscle memory carries over.
    pub fn default_binding(self) -> Option<&'static str> {
        use Action::*;
        Some(match self {
            New => "Ctrl+N",
            Open => "Ctrl+O",
            Save => "Ctrl+S",
            SaveAs => "F12",
            Print => "Ctrl+P",
            Close => "Ctrl+W",
            Undo => "Ctrl+Z",
            Redo => "Ctrl+Y",
            Cut => "Ctrl+X",
            Copy => "Ctrl+C",
            Paste => "Ctrl+V",
            Duplicate => "Ctrl+D",
            Delete => "Delete",
            SelectAll => "Ctrl+A",
            Find => "Ctrl+F",
            Replace => "Ctrl+H",
            Bold => "Ctrl+B",
            Italic => "Ctrl+I",
            Underline => "Ctrl+U",
            AlignLeft => "Ctrl+L",
            AlignCentre => "Ctrl+E",
            AlignRight => "Ctrl+R",
            Justify => "Ctrl+J",
            GrowFont => "Ctrl+]",
            ShrinkFont => "Ctrl+[",
            NewSlide => "Ctrl+M",
            Group => "Ctrl+G",
            Ungroup => "Ctrl+Shift+G",
            InsertLink => "Ctrl+K",
            StartShow => "F5",
            StartFromCurrent => "Shift+F5",
            ZoomIn => "Ctrl+=",
            ZoomOut => "Ctrl+-",
            NextSlide => "PageDown",
            PreviousSlide => "PageUp",
            _ => return None,
        })
    }
}

impl Command for Action {
    const ALL: &'static [Action] = &Action::ALL;

    fn key(self) -> &'static str {
        Action::key(self)
    }

    fn default_binding(self) -> Option<&'static str> {
        Action::default_binding(self)
    }
}

/// Run one keymap action. The single gpui action every shortcut dispatches,
/// carrying which one it was, so rebinding is reinstalling data.
#[derive(Clone, PartialEq, gpui::Action)]
#[action(namespace = adk, no_json)]
pub struct Run(pub Action);

/// Which key press runs which command.
pub type Keymap = alterion_shell::keymap::Keymap<Action>;

#[cfg(test)]
mod tests {
    use super::*;
    use alterion_shell::keymap::to_gpui;
    use gpui::Keystroke;

    #[test]
    fn every_action_has_a_stable_key_and_survives_a_round_trip() {
        for action in Action::ALL {
            assert_eq!(Action::from_key(action.key()), Some(action));
        }
    }

    #[test]
    fn no_two_actions_share_a_config_key() {
        let mut keys: Vec<&str> = Action::ALL.iter().map(|a| a.key()).collect();
        keys.sort_unstable();
        let before = keys.len();
        keys.dedup();
        assert_eq!(keys.len(), before);
    }

    #[test]
    fn no_two_actions_start_on_the_same_key_press() {
        let mut seen: Vec<&str> = Action::ALL.iter().filter_map(|a| a.default_binding()).collect();
        seen.sort();
        let before = seen.len();
        seen.dedup();
        assert_eq!(before, seen.len());
    }

    #[test]
    fn every_default_binding_can_be_spelled_for_gpui() {
        for action in Action::ALL {
            if let Some(binding) = action.default_binding() {
                let spelled = to_gpui(binding).unwrap_or_else(|| panic!("{binding}"));
                let spelled: &'static str = spelled.replace("secondary-", "ctrl-").leak();
                Keystroke::parse(spelled).unwrap_or_else(|_| panic!("{spelled}"));
            }
        }
    }

    #[test]
    fn the_defaults_are_powerpoints() {
        let map = Keymap::default();
        assert_eq!(map.action_for("Ctrl+M"), Some(Action::NewSlide));
        assert_eq!(map.action_for("F5"), Some(Action::StartShow));
        assert_eq!(map.binding(Action::Duplicate).as_deref(), Some("Ctrl+D"));
    }
}
