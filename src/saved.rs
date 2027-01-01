//! Searches kept under a name (FEATURES.md 15a): the file they're in, and how it's changed.
//! `app_search.rs` shows and runs them.
//!
//! The file is `searches.json`, one search per line and sorted by name, so that Git can show what changed:
//!
//! ```json
//! {
//!   "Closed without a date": "FROM Tasks WHERE status = 'closed' AND NOT closed LIKE '____-__-__'"
//! }
//! ```
//!
//! It's in the project's `.pyroxene` folder, or wherever `Settings::searches_folder` says.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// The folder in the project that's used unless the settings name another.
pub const FOLDER: &str = ".pyroxene";
const FILE: &str = "searches.json";

#[derive(Clone, Debug, PartialEq)]
pub struct Saved {
    pub name: String,
    pub query: String,
}

/// The saved searches as they were last read.
#[derive(Default)]
pub struct Searches {
    /// Where they're kept. None with no folder open, unless the settings give a full path.
    pub file: Option<PathBuf>,
    /// Sorted by name
    pub list: Vec<Saved>,
    /// Why the file couldn't be read. It isn't written to until that's put right.
    pub problem: Option<String>,
    /// The file may have changed since it was read
    pub stale: bool,
    /// The folder that was open then
    pub project: Option<PathBuf>,
}

impl Searches {
    /// Names are the same in upper and lower case.
    pub fn named(&self, name: &str) -> Option<&Saved> {
        self.list.iter().find(|s| same(&s.name, name))
    }

    /// The saved search that looks for exactly this.
    pub fn with_query(&self, query: &str) -> Option<&Saved> {
        let query = one_line(query);
        self.list.iter().find(|s| s.query == query)
    }

    pub fn read(&mut self, file: Option<PathBuf>) {
        self.stale = false;
        (self.list, self.problem) = match file.as_deref().map_or(Ok(Vec::new()), read) {
            Ok(list) => (list, None),
            Err(why) => (Vec::new(), Some(why)),
        };
        self.file = file;
    }
}

fn same(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}

/// The file for what the settings say: nothing for the project's `.pyroxene`, a folder in the project, or a
/// full path, which every project then shares. `~` is the home folder.
pub fn file(setting: &str, folder: Option<&Path>) -> Option<PathBuf> {
    let written = setting.trim();
    let home = written.strip_prefix('~').filter(|rest| rest.is_empty() || rest.starts_with(['/', '\\']));
    let dir = match home.and_then(|rest| Some(dirs::home_dir()?.join(rest.trim_start_matches(['/', '\\'])))) {
        Some(dir) => dir,
        None if written.is_empty() => FOLDER.into(),
        None => PathBuf::from(written),
    };
    if dir.is_absolute() {
        return Some(dir.join(FILE));
    }
    Some(folder?.join(dir).join(FILE))
}

/// A folder that was picked, as the settings keep it: from the project down if it's in there, so that it means
/// the same in the next project and on another computer.
pub fn setting_for(picked: &Path, folder: Option<&Path>) -> String {
    match folder.and_then(|f| picked.strip_prefix(f).ok()) {
        Some(inside) if inside.as_os_str().is_empty() => ".".into(),
        Some(inside) if inside == Path::new(FOLDER) => String::new(),
        Some(inside) => inside.to_string_lossy().replace('\\', "/"),
        None => picked.to_string_lossy().into_owned(),
    }
}

/// A name or query without line breaks, which a pasted one can have.
pub fn one_line(text: &str) -> String {
    text.trim().chars().map(|c| if c.is_control() { ' ' } else { c }).collect()
}

/// The searches in a file, by name. One that isn't there has none.
fn read(file: &Path) -> Result<Vec<Saved>, String> {
    let text = match crate::app::read_text(file) {
        Ok((text, None)) => text,
        Ok((_, Some(_))) => return Err(format!("{} isn't UTF-8, so the saved searches can't be read", file.display())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(format!("Couldn't read {}: {e}", file.display())),
    };
    let wrong = |why: String| format!("{} has a mistake in it, so the saved searches can't be read: {why}", file.display());
    let found: BTreeMap<String, String> = serde_json::from_str(&text).map_err(|e| wrong(e.to_string()))?;
    if let Some(name) = found.keys().find(|n| n.is_empty() || **n != one_line(n)) {
        return Err(wrong(format!("{name:?} can't be a name")));
    }
    let mut list: Vec<Saved> = found.into_iter().map(|(name, query)| Saved { name, query: one_line(&query) }).collect();
    list.sort_by_cached_key(|s| s.name.to_lowercase());
    Ok(list)
}

/// Takes the search called `old` out of the file, and puts `new` in, over one that has its name. The file is read
/// again first, so what another program or a pull wrote in the meantime stays.
pub fn change(file: &Path, old: Option<&str>, new: Option<Saved>) -> Result<(), String> {
    let mut list = read(file)?;
    list.retain(|s| old.is_none_or(|o| !same(o, &s.name)) && new.as_ref().is_none_or(|n| !same(&n.name, &s.name)));
    list.extend(new);
    let sorted: BTreeMap<&str, &str> = list.iter().map(|s| (s.name.as_str(), s.query.as_str())).collect();
    let json = serde_json::to_string_pretty(&sorted).map_err(|e| e.to_string())? + "\n";
    let written = file.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|_| crate::app::write_atomic(file, json.as_bytes()));
    written.map_err(|e| format!("Couldn't write {}: {e}", file.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn saved(name: &str, query: &str) -> Saved {
        Saved { name: name.into(), query: query.into() }
    }

    #[test]
    fn the_settings_say_where_they_are() {
        let project = std::env::temp_dir().join("project");
        let shared = std::env::temp_dir().join("shared");
        let at = |setting: &str| file(setting, Some(&project)).unwrap();
        assert_eq!(at(""), project.join(".pyroxene").join("searches.json"));
        assert_eq!(at("  "), at(""));
        assert_eq!(at("Meta/Searches"), project.join("Meta/Searches").join("searches.json"));
        assert_eq!(at(shared.to_str().unwrap()), shared.join("searches.json"));
        assert_eq!(at("~/notes"), dirs::home_dir().unwrap().join("notes").join("searches.json"));
        assert_eq!(at("~old"), project.join("~old").join("searches.json"));
        // with no folder open, only a full path says where
        assert_eq!(file("", None), None);
        assert_eq!(file("Meta", None), None);
        assert_eq!(file(shared.to_str().unwrap(), None), Some(shared.join("searches.json")));
        // a folder that was picked leads back to itself
        for dir in [project.join(".pyroxene"), project.join("Meta").join("Searches"), shared, project.clone()] {
            assert_eq!(at(&setting_for(&dir, Some(&project))), dir.join("searches.json"));
        }
        assert_eq!(setting_for(&project.join(".pyroxene"), Some(&project)), "");
        assert_eq!(setting_for(&project.join("Meta").join("Searches"), Some(&project)), "Meta/Searches");
    }

    #[test]
    fn a_change_keeps_every_other_search() {
        let dir = std::env::temp_dir().join(format!("pyroxene-test-saved-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let file = dir.join(".pyroxene").join("searches.json");
        assert_eq!(read(&file), Ok(vec![]));
        let dateless = "FROM Tasks WHERE status = 'closed' AND NOT closed LIKE '____-__-__'";
        change(&file, None, Some(saved("Ovens", "\"night shift\" oven"))).unwrap();
        change(&file, None, Some(saved("closed without a date", dateless))).unwrap();
        // one per line, sorted, so a diff shows only what changed
        let text = std::fs::read_to_string(&file).unwrap();
        assert_eq!(text, format!("{{\n  \"Ovens\": \"\\\"night shift\\\" oven\",\n  \"closed without a date\": \"{dateless}\"\n}}\n"));
        assert_eq!(read(&file).unwrap(), [saved("closed without a date", dateless), saved("Ovens", "\"night shift\" oven")]);

        // another program adds one between two changes
        std::fs::write(&file, text.replace("{\n", "{\n  \"Theirs\": \"theirs\",\n")).unwrap();
        change(&file, None, Some(saved("OVENS", "oven"))).unwrap();
        assert_eq!(read(&file).unwrap(), [saved("closed without a date", dateless), saved("OVENS", "oven"), saved("Theirs", "theirs")]);
        change(&file, Some("ovens"), Some(saved("Oven notes", "oven"))).unwrap();
        change(&file, Some("closed without a date"), None).unwrap();
        assert_eq!(read(&file).unwrap(), [saved("Oven notes", "oven"), saved("Theirs", "theirs")]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Taken for an empty list, it would be written over with only the new search.
    #[test]
    fn a_file_that_cant_be_read_is_never_written_over() {
        let dir = std::env::temp_dir().join(format!("pyroxene-test-saved-bad-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("searches.json");
        let conflict = b"{\n<<<<<<< HEAD\n  \"a\": \"b\"\n=======\n  \"a\": \"c\"\n>>>>>>> other\n}\n";
        for bytes in [&conflict[..], b"", b"{\"a\": {\"query\": \"b\"}}", b"{\"\": \"b\"}", b"{\"a\\nb\": \"c\"}", b"{\"caf\xe9\": \"b\"}"] {
            std::fs::write(&file, bytes).unwrap();
            let mut searches = Searches::default();
            searches.read(Some(file.clone()));
            assert!(searches.list.is_empty() && searches.problem.is_some(), "{}", String::from_utf8_lossy(bytes));
            assert!(change(&file, None, Some(saved("new", "x"))).is_err());
            assert_eq!(std::fs::read(&file).unwrap(), bytes);
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
