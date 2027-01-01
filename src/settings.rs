//! Saved preferences.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct Settings {
    pub dark: bool,
    pub editor_theme: String,
    pub preview_theme: String,
    pub editor_font_size: f32,
    pub line_height: f32,
    pub editor_zoom: u32,
    pub preview_zoom: u32,
    pub word_wrap: bool,
    /// Line numbers in a gutter beside the editor (FEATURES.md §7).
    pub line_numbers: bool,
    pub highlight_active_line: bool,
    pub centered_max_width: f32,
    pub show_preview: bool,
    pub show_sidebar: bool,
    pub sidebar_width: f32,
    /// Files and folders whose names start with a dot: in the folder browser, the quick switcher and search.
    pub show_hidden: bool,
    pub italic_symbol: String,
    pub list_symbol: String,
    pub tab_size: usize,
    pub soft_breaks_as_hard: bool,
    pub list_auto_completion: bool,
    pub spell_check: bool,
    /// Harper's grammar rules as well as spelling (FEATURES.md §6).
    pub check_grammar: bool,
    /// Harper's rules turned off, by name (`UseTitleCase`).
    pub rules_off: Vec<String>,
    pub dictionary: String,
    /// Front matter fields whose entries are links to notes (FEATURES.md 9e).
    pub link_fields: Vec<String>,
    /// The folder, beside the note, that pasted and dropped images go into (FEATURES.md V1.4).
    pub image_folder: String,
    /// The folder saved searches are kept in (FEATURES.md 15a, `saved::file`). Empty for the project's `.pyroxene`.
    pub searches_folder: String,
    pub recent_files: Vec<PathBuf>,
    pub recent_folders: Vec<PathBuf>,
    pub folder: Option<PathBuf>,
    pub open_files: Vec<PathBuf>,
    /// The `template.json` that Export to Typst uses (FEATURES.md §2a), or None for the built-in template.
    pub typst_template: Option<PathBuf>,
    /// Templates imported from outside the template folders, which stay where they are (FEATURES.md 2b).
    pub typst_templates: Vec<PathBuf>,
    /// Ask GitHub once a day for the latest version (`update.rs`). Off until turned on.
    pub check_version: bool,
    /// When that was last answered, in seconds since 1970, and the answer
    pub version_checked: u64,
    pub newest_version: String,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            dark: true,
            editor_theme: "Nótt".into(),
            preview_theme: "Nótt".into(),
            editor_font_size: 16.0,
            line_height: 1.45,
            editor_zoom: 100,
            preview_zoom: 100,
            word_wrap: true,
            line_numbers: false,
            highlight_active_line: true,
            centered_max_width: 970.0,
            show_preview: true,
            show_sidebar: true,
            sidebar_width: 275.0,
            show_hidden: false,
            italic_symbol: "*".into(),
            list_symbol: "*".into(),
            tab_size: 4,
            soft_breaks_as_hard: true,
            list_auto_completion: true,
            spell_check: true,
            check_grammar: true,
            rules_off: crate::spell::default_rules_off(),
            dictionary: "en-US".into(),
            link_fields: vec!["related".into()],
            image_folder: "assets".into(),
            searches_folder: String::new(),
            recent_files: Vec::new(),
            recent_folders: Vec::new(),
            folder: None,
            open_files: Vec::new(),
            typst_template: None,
            typst_templates: Vec::new(),
            check_version: false,
            version_checked: 0,
            newest_version: String::new(),
        }
    }
}

/// Where the settings are kept: `settings.json` in Pyroxene's folder under the user's config folder.
pub fn path() -> Option<PathBuf> {
    dirs::config_dir().map(|d| d.join("Pyroxene").join("settings.json"))
}

impl Settings {
    pub fn load() -> Self {
        path()
            .and_then(|p| std::fs::read_to_string(p).ok())
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    /// The settings as they are written to the file. A path that isn't Unicode is left out, because
    /// JSON can't hold it: the file isn't reopened next time, but every other setting is kept.
    pub fn to_json(&self) -> serde_json::Result<String> {
        serde_json::to_string_pretty(self).or_else(|_| {
            let fits = |p: &PathBuf| p.to_str().is_some();
            let mut s = self.clone();
            for list in [&mut s.recent_files, &mut s.recent_folders, &mut s.open_files, &mut s.typst_templates] {
                list.retain(fits);
            }
            s.folder = s.folder.filter(fits);
            s.typst_template = s.typst_template.filter(fits);
            serde_json::to_string_pretty(&s)
        })
    }

    /// Writes settings already turned into JSON (see `to_json`) to `file`, crash-safely.
    pub fn write_json(file: &Path, json: &str) -> std::io::Result<()> {
        if let Some(dir) = file.parent() {
            std::fs::create_dir_all(dir)?;
        }
        crate::app::write_atomic(file, json.as_bytes())
    }

    pub fn add_recent_file(&mut self, p: PathBuf) {
        self.recent_files.retain(|x| x != &p);
        self.recent_files.insert(0, p);
        self.recent_files.truncate(12);
    }

    pub fn add_recent_folder(&mut self, p: PathBuf) {
        self.recent_folders.retain(|x| x != &p);
        self.recent_folders.insert(0, p);
        self.recent_folders.truncate(8);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A settings file from before the emoji panel was removed still holds its three settings. It
    /// must still load, keeping everything else, because `load` falls back to the defaults (losing
    /// every setting) when the file doesn't parse.
    #[test]
    fn a_settings_file_with_the_old_emoji_settings_still_loads() {
        let json = r#"{ "sidebar_width": 300.0, "emoji_share": 0.4, "emoji_as_font": false, "emoji_collapsed": true }"#;
        let s: Settings = serde_json::from_str(json).unwrap();
        assert_eq!(s.sidebar_width, 300.0);
    }
}
