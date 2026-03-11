//! The preferences file: the shell's shared settings, the view's own, and
//! the keyboard bindings that differ from the defaults.

use std::ops::{Deref, DerefMut};

use alterion_shell::settings::{CoreSettings, Values};
pub use alterion_shell::settings::{config_root, is_skipped};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settings {
    pub core: CoreSettings,
    /// The notes pane under the slide.
    pub show_notes: bool,
    pub keys: crate::keymap::Keymap,
}

impl Default for Settings {
    fn default() -> Self {
        Settings { core: CoreSettings::default(), show_notes: true, keys: crate::keymap::Keymap::default() }
    }
}

impl Deref for Settings {
    type Target = CoreSettings;

    fn deref(&self) -> &CoreSettings {
        &self.core
    }
}

impl DerefMut for Settings {
    fn deref_mut(&mut self) -> &mut CoreSettings {
        &mut self.core
    }
}

impl Settings {
    pub fn to_text(&self) -> String {
        let view = format!("\n[view]\nnotes = {}\n", self.show_notes);
        self.core.to_text(&view, &self.keyboard_section())
    }

    fn keyboard_section(&self) -> String {
        let mut out = String::from(
            "\n[keyboard]\n\
             # Only bindings you have changed. Delete a line to go back to the\n\
             # default. An empty value means the command has no shortcut.\n\
             # Written as Ctrl+S, Alt+Shift+Right, F5.\n",
        );
        for (action, binding) in self.keys.customised() {
            out.push_str(&format!("{} = {}\n", action.key(), binding.map(String::as_str).unwrap_or("")));
        }
        out
    }

    pub fn from_text(text: &str) -> Self {
        let values = Values::parse(text);
        let mut settings = Settings { core: CoreSettings::read(&values), ..Settings::default() };
        for (key, value) in values.iter() {
            settings.keys.set_from_config(key, value);
        }
        settings.show_notes = values.flag("notes", settings.show_notes);
        settings
    }

    pub fn load() -> Self {
        match alterion_shell::settings::read_file() {
            Some(text) => Settings::from_text(&text),
            None => {
                let settings = Settings::default();
                settings.save();
                settings
            }
        }
    }

    pub fn save(&self) {
        alterion_shell::settings::write_file(&self.to_text());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alterion_shell::theme::ThemeChoice;

    #[test]
    fn settings_survive_a_round_trip() {
        crate::named();
        let mut settings = Settings::default();
        settings.core.user_name = "A Person".into();
        settings.core.theme = ThemeChoice::Light;
        settings.core.update_check = false;
        settings.show_notes = false;
        settings.keys.bind(crate::keymap::Action::FitToWindow, "Ctrl+Shift+F");
        settings.keys.clear(crate::keymap::Action::Print);
        assert_eq!(Settings::from_text(&settings.to_text()), settings);
    }

    #[test]
    fn an_absent_file_reads_as_the_defaults() {
        assert_eq!(Settings::from_text(""), Settings::default());
    }
}
