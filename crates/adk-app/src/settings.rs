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
    pub prefs: Prefs,
    pub keys: crate::keymap::Keymap,
}

impl Default for Settings {
    fn default() -> Self {
        Settings { core: CoreSettings::default(), show_notes: true, prefs: Prefs::default(), keys: crate::keymap::Keymap::default() }
    }
}

/// The view's and the Options pages' own preferences.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Prefs {
    pub show_ruler: bool,
    pub show_grid: bool,
    pub show_guides: bool,
    pub snap_to_grid: bool,
    /// Proofing: mark misspelled words while typing.
    pub check_spelling: bool,
    /// Proofing: words added to the dictionary.
    pub dictionary: Vec<String>,
    /// Save: keep a recovery copy every so many minutes.
    pub autorecover: bool,
    pub autorecover_minutes: u32,
    /// Save: the format Save As offers first, `pptx` or `odp`.
    pub save_format: String,
    /// Advanced: how many steps Undo keeps.
    pub undo_levels: u32,
    /// Advanced: a black slide after the last one in the slide show.
    pub end_with_black: bool,
    /// Advanced: the width of an exported picture, pixels.
    pub export_width: u32,
    /// Slide Show: the presenter gets Presenter View and the audience the
    /// slide in its own window.
    pub use_presenter_view: bool,
}

impl Default for Prefs {
    fn default() -> Self {
        Prefs {
            show_ruler: false,
            show_grid: false,
            show_guides: false,
            snap_to_grid: true,
            check_spelling: true,
            dictionary: Vec::new(),
            autorecover: true,
            autorecover_minutes: 10,
            save_format: "pptx".into(),
            undo_levels: 100,
            end_with_black: true,
            export_width: 1920,
            use_presenter_view: true,
        }
    }
}

impl Prefs {
    fn to_text(&self) -> String {
        format!(
            "ruler = {}\ngridlines = {}\nguides = {}\nsnap_to_grid = {}\n\n[proofing]\ncheck_spelling = {}\ndictionary = {}\n\n[save]\nautorecover = {}\nautorecover_minutes = {}\nsave_format = {}\n\n[advanced]\nundo_levels = {}\nend_with_black = {}\nexport_width = {}\nuse_presenter_view = {}\n",
            self.show_ruler,
            self.show_grid,
            self.show_guides,
            self.snap_to_grid,
            self.check_spelling,
            self.dictionary.join(" "),
            self.autorecover,
            self.autorecover_minutes,
            self.save_format,
            self.undo_levels,
            self.end_with_black,
            self.export_width,
            self.use_presenter_view
        )
    }

    fn read(values: &Values) -> Self {
        let d = Prefs::default();
        let number = |key: &str, fallback: u32, low: u32, high: u32| {
            values.text(key).and_then(|v| v.trim().parse::<u32>().ok()).map_or(fallback, |v| v.clamp(low, high))
        };
        Prefs {
            show_ruler: values.flag("ruler", d.show_ruler),
            show_grid: values.flag("gridlines", d.show_grid),
            show_guides: values.flag("guides", d.show_guides),
            snap_to_grid: values.flag("snap_to_grid", d.snap_to_grid),
            check_spelling: values.flag("check_spelling", d.check_spelling),
            dictionary: values.text("dictionary").map(|v| v.split_whitespace().map(String::from).collect()).unwrap_or_default(),
            autorecover: values.flag("autorecover", d.autorecover),
            autorecover_minutes: number("autorecover_minutes", d.autorecover_minutes, 1, 120),
            save_format: values.text("save_format").filter(|v| v == "pptx" || v == "odp").unwrap_or(d.save_format),
            undo_levels: number("undo_levels", d.undo_levels, 1, 1000),
            end_with_black: values.flag("end_with_black", d.end_with_black),
            export_width: number("export_width", d.export_width, 320, 7680),
            use_presenter_view: values.flag("use_presenter_view", d.use_presenter_view),
        }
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
        let view = format!("\n[view]\nnotes = {}\n{}", self.show_notes, self.prefs.to_text());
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
        settings.prefs = Prefs::read(&values);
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
        settings.prefs.show_grid = true;
        settings.prefs.undo_levels = 40;
        settings.prefs.dictionary = vec!["Alterion".into(), "gpui".into()];
        settings.prefs.save_format = "odp".into();
        settings.keys.bind(crate::keymap::Action::FitToWindow, "Ctrl+Shift+F");
        settings.keys.clear(crate::keymap::Action::Print);
        assert_eq!(Settings::from_text(&settings.to_text()), settings);
    }

    #[test]
    fn an_absent_file_reads_as_the_defaults() {
        assert_eq!(Settings::from_text(""), Settings::default());
    }
}
