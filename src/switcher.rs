//! What the quick switcher (Ctrl+P) finds: the open folder's text files with the titles of its notes,
//! and which of them match what was typed, best first (FEATURES.md 9a). `app_switcher.rs` draws it.
//!
//! The folder is read on a thread of its own. The last list is kept, so the switcher opens with
//! something in it while the folder is read again.

use crate::folder::{is_markdown, is_text_file, is_typst};
use crate::watch::Rules;
use std::cmp::Reverse;
use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, TryRecvError};
use std::sync::Arc;

/// More files than this aren't listed: someone opened a whole home folder.
const MOST_FILES: usize = 50_000;
/// A note's front matter is looked for in this much of its start.
const HEAD: u64 = 16 * 1024;
/// A longer title isn't one. The YAML reader calls itself for every list in a list, so a made-up title
/// of thousands of them would use up the stack and end the program.
const LONGEST_TITLE: usize = 500;

/// One file the switcher can open.
#[derive(Debug)]
pub struct File {
    pub path: PathBuf,
    pub name: String,
    /// The `title` in a note's front matter
    pub title: Option<String>,
    /// The folder it's in, from the open folder down, with `/` between the names
    pub folder: String,
    find_name: Text,
    /// How much of the name is matched when no ending was typed: a note's `.md` says nothing
    stem: usize,
    find_title: Option<Text>,
    find_folder: Text,
}

impl File {
    fn new(path: PathBuf, folder: String, title: Option<String>) -> Self {
        let name = crate::folder::name_of(&path);
        let find_name = Text::new(&name);
        let stem = match name.rfind('.') {
            Some(dot) if is_markdown(&path) => Text::new(&name[..dot]).chars.len(),
            _ => find_name.chars.len(),
        };
        File { find_title: title.as_deref().map(Text::new), find_folder: Text::new(&folder), path, name, title, folder, find_name, stem }
    }
}

/// Text ready to be searched: in lower case, with where its words start.
#[derive(Debug)]
struct Text {
    chars: Vec<char>,
    starts: Vec<bool>,
}

impl Text {
    fn new(s: &str) -> Self {
        let mut t = Text { chars: Vec::new(), starts: Vec::new() };
        let mut before: Option<char> = None;
        for c in s.chars() {
            // "Cure oven", "cure-oven" and "CureOven" have two words each
            let start = c.is_alphanumeric() && before.is_none_or(|b| !b.is_alphanumeric() || b.is_lowercase() && c.is_uppercase());
            for (n, l) in c.to_lowercase().enumerate() {
                t.chars.push(l);
                t.starts.push(start && n == 0);
            }
            before = Some(c);
        }
        t
    }
}

/// How well a word matches, best first. `Gaps` holds how far its letters are spread.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Fit {
    /// At the very start
    Start,
    /// At the start of a word
    Word,
    /// By the starts of several words: "cov" for "Cure Oven"
    Starts,
    /// Inside a word
    Inside,
    /// Only the folder it's in matches
    Folder,
    /// The letters are there in order, the first one at the start of a word
    Gaps(usize),
}

impl Fit {
    fn cost(self) -> (usize, usize) {
        match self {
            Fit::Start => (0, 0),
            Fit::Word => (1, 0),
            Fit::Starts => (2, 0),
            Fit::Inside => (3, 0),
            Fit::Folder => (4, 0),
            Fit::Gaps(n) => (5, n),
        }
    }
}

/// How `word` fits the first `len` characters of `text`.
fn fit(word: &[char], text: &Text, len: usize) -> Option<Fit> {
    let (chars, starts) = (&text.chars[..len], &text.starts[..len]);
    if chars.starts_with(word) {
        return Some(Fit::Start);
    }
    let places = || chars.windows(word.len()).enumerate().filter(|(_, w)| *w == word).map(|(i, _)| i);
    if places().any(|i| starts[i]) {
        return Some(Fit::Word);
    }
    if word_starts(word, chars, starts) {
        return Some(Fit::Starts);
    }
    if places().next().is_some() {
        return Some(Fit::Inside);
    }
    let spread = |from: usize| {
        let mut left = word.iter().peekable();
        for (i, c) in chars.iter().enumerate().skip(from) {
            if left.next_if_eq(&c).is_some() && left.peek().is_none() {
                return Some(i - from);
            }
        }
        None
    };
    (0..len).filter(|&i| starts[i] && chars[i] == word[0]).filter_map(spread).min().map(Fit::Gaps)
}

/// Whether `word` is made of the first letters of words: each letter comes right after the one before
/// it, or starts a later word.
fn word_starts(word: &[char], chars: &[char], starts: &[bool]) -> bool {
    // where the letters so far can end
    let mut ends: Vec<usize> = (0..chars.len()).filter(|&i| starts[i] && chars[i] == word[0]).collect();
    for c in &word[1..] {
        let Some(&first) = ends.first() else { return false };
        ends = (first + 1..chars.len()).filter(|&i| chars[i] == *c && (starts[i] || ends.binary_search(&(i - 1)).is_ok())).collect();
    }
    !ends.is_empty()
}

/// The files that match `query`, best first, as indices into `files`. Every word has to match the name,
/// the title or the folder. Among equal matches, those in `recent` come first, in its order. An empty
/// query lists everything, with the `current` file last, so Enter goes back to the one before it.
pub fn rank(query: &str, files: &[File], recent: &[PathBuf], current: Option<&Path>) -> Vec<usize> {
    let whole = Text::new(query.trim()).chars;
    let words: Vec<&[char]> = whole.split(|c| c.is_whitespace() || matches!(c, '/' | '\\')).filter(|w| !w.is_empty()).collect();
    let recent: HashMap<&Path, usize> = recent.iter().enumerate().map(|(i, p)| (p.as_path(), i)).collect();
    let mut found: Vec<_> = files.iter().enumerate().filter_map(|(i, f)| {
        let mut cost = (0, 0);
        for w in &words {
            let len = if w.contains(&'.') { f.find_name.chars.len() } else { f.stem };
            let in_name = fit(w, &f.find_name, len);
            let in_title = f.find_title.as_ref().and_then(|t| fit(w, t, t.chars.len()));
            // letters spread over a whole path match nearly anything
            let in_folder = || fit(w, &f.find_folder, f.find_folder.chars.len()).filter(|f| *f <= Fit::Inside).map(|_| Fit::Folder);
            let best = in_name.into_iter().chain(in_title).chain(in_folder()).min()?.cost();
            cost = (cost.0 + best.0, cost.1 + best.1);
        }
        let exact = f.find_name.chars == whole || f.find_name.chars[..f.stem] == whole[..] || f.find_title.as_ref().is_some_and(|t| t.chars == whole);
        let last = words.is_empty() && current == Some(f.path.as_path());
        let note = is_markdown(&f.path) || is_typst(&f.path);
        // with nothing typed, a short name is no better than a long one
        let len = if words.is_empty() { 0 } else { f.find_name.chars.len() };
        Some((last, Reverse(exact), cost, recent.get(f.path.as_path()).copied().unwrap_or(usize::MAX), Reverse(note), len, &f.find_name.chars, &f.find_folder.chars, i))
    }).collect();
    found.sort_unstable();
    found.into_iter().map(|f| f.8).collect()
}

/// The text files in a folder.
#[derive(Default)]
pub struct Listing {
    pub files: Vec<File>,
    /// There are more files than were listed
    pub cut: bool,
}

/// Something `walk` came to.
pub struct Entry<'a> {
    pub path: PathBuf,
    /// The folder it's in, from the open folder down, with `/` between the names
    pub folder: &'a str,
    pub name: &'a str,
    pub is_dir: bool,
}

/// Goes through everything under `start`, without what Git ignores and, unless `hidden`, without names
/// that start with a dot. `start` is the open folder `root` or a folder in it, with its path from `root`.
/// Links to folders aren't followed. Stops early once `stop` is set or `each` returns false.
pub fn walk(root: &Path, start: (PathBuf, String), hidden: bool, stop: &AtomicBool, each: &mut dyn FnMut(Entry) -> bool) {
    let mut rules = Rules::new(root);
    let mut todo = vec![start];
    while let Some((dir, folder)) = todo.pop() {
        for e in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
            if stop.load(Ordering::Relaxed) {
                return;
            }
            let (path, name) = (e.path(), e.file_name());
            let name = name.to_string_lossy();
            let Ok(kind) = e.file_type() else { continue };
            if name == ".git" || !hidden && name.starts_with('.') || rules.matches(&path, kind.is_dir()) {
                continue;
            }
            if !each(Entry { path: path.clone(), folder: &folder, name: &name, is_dir: kind.is_dir() }) {
                return;
            }
            if kind.is_dir() {
                todo.push((path, if folder.is_empty() { name.into_owned() } else { format!("{folder}/{name}") }));
            }
        }
    }
}

/// Lists the text files under `root`.
fn list(root: &Path, hidden: bool, most: usize, stop: &AtomicBool) -> Listing {
    let mut out = Listing::default();
    walk(root, (root.to_path_buf(), String::new()), hidden, stop, &mut |e| {
        // a link to a file counts, but a broken one doesn't
        if e.is_dir || !is_text_file(&e.path) || !e.path.is_file() {
            return true;
        }
        if out.files.len() == most {
            out.cut = true;
            return false;
        }
        let title = title(&e.path);
        out.files.push(File::new(e.path, e.folder.to_string(), title));
        true
    });
    out
}

/// With no folder open there are only the files opened lately.
fn list_recent(recent: &[PathBuf]) -> Listing {
    let file = |p: &PathBuf| {
        let folder = p.parent().map(|d| d.display().to_string()).unwrap_or_default();
        File::new(p.clone(), folder, title(p))
    };
    Listing { files: recent.iter().filter(|p| p.is_file()).map(file).collect(), cut: false }
}

/// The title in a note's front matter.
fn title(path: &Path) -> Option<String> {
    if !is_markdown(path) {
        return None;
    }
    let mut head = Vec::new();
    std::fs::File::open(path).ok()?.take(HEAD).read_to_end(&mut head).ok()?;
    title_in(&String::from_utf8_lossy(&head))
}

/// Only the title's own lines are read as YAML. That's quicker, and a mistake in another field doesn't
/// hide the title.
pub fn title_in(md: &str) -> Option<String> {
    let md = md.strip_prefix('\u{feff}').unwrap_or(md);
    let front = &md[..md.len() - crate::preview::strip_front_matter(md).len()];
    let mut lines = front.lines().skip(1).skip_while(|l| !l.starts_with("title:"));
    let first = lines.next()?;
    let more = lines.take_while(|l| l.starts_with([' ', '\t']) || l.is_empty());
    let field: String = std::iter::once(first).chain(more).flat_map(|l| [l, "\n"]).collect();
    if field.len() > LONGEST_TITLE {
        return None;
    }
    let fields = crate::publish::front_matter::read(&format!("---\n{field}---\n")).ok()?;
    let title = crate::publish::front_matter::scalar_text(&fields.first()?.1)?;
    // a folded title is one line here too
    let title = title.split_whitespace().collect::<Vec<_>>().join(" ");
    (!title.is_empty()).then_some(title)
}

/// Where the list comes from. A change of any part makes the old list useless.
#[derive(Clone, PartialEq)]
pub struct Source {
    pub folder: Option<PathBuf>,
    pub hidden: bool,
}

/// Keeps the list, and reads it again on a thread of its own.
#[derive(Default)]
pub struct Finder {
    pub list: Listing,
    /// Goes up with every new list
    pub version: u64,
    source: Option<Source>,
    job: Option<(Receiver<Listing>, Arc<AtomicBool>)>,
    /// Something changed while the folder was being read
    again: bool,
}

impl Finder {
    /// Reads the list again. The old one stays until the new one is there, if it's of the same folder.
    /// `wake` is called from the thread when it's done.
    pub fn start(&mut self, source: Source, recent: &[PathBuf], wake: impl Fn() + Send + 'static) {
        self.stop();
        if self.source.as_ref() != Some(&source) {
            self.list = Listing::default();
            self.version += 1;
        }
        let (out, job) = channel();
        let stop = Arc::new(AtomicBool::new(false));
        self.job = Some((job, stop.clone()));
        self.source = Some(source.clone());
        let recent = recent.to_vec();
        std::thread::spawn(move || {
            let list = match &source.folder {
                Some(root) => list(root, source.hidden, MOST_FILES, &stop),
                None => list_recent(&recent),
            };
            let _ = out.send(list);
            wake();
        });
    }

    /// The folder's files changed. True if it should be read again now: a reading that's under way is
    /// finished first, so changes that never stop can't keep the list from appearing.
    pub fn changed(&mut self) -> bool {
        self.again = self.busy();
        !self.again
    }

    /// Takes in a list that's ready. True if the folder has to be read again.
    pub fn poll(&mut self) -> bool {
        let Some((job, _)) = &self.job else { return false };
        match job.try_recv() {
            Ok(list) => {
                self.list = list;
                self.version += 1;
                self.job = None;
            }
            Err(TryRecvError::Empty) => return false,
            Err(TryRecvError::Disconnected) => self.job = None,
        }
        std::mem::take(&mut self.again)
    }

    pub fn is_of(&self, source: &Source) -> bool {
        self.source.as_ref() == Some(source)
    }

    pub fn busy(&self) -> bool {
        self.job.is_some()
    }

    /// Gives up reading the folder.
    pub fn stop(&mut self) {
        if let Some((_, stop)) = self.job.take() {
            stop.store(true, Ordering::Relaxed);
        }
        self.again = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn files(list: &[&str]) -> Vec<File> {
        let file = |f: &&str| {
            // "folder/name.md = Title"
            let (path, title) = f.split_once(" = ").map_or((*f, None), |(p, t)| (p, Some(t.to_string())));
            File::new(path.into(), path.rsplit_once('/').map_or("", |(d, _)| d).into(), title)
        };
        list.iter().map(file).collect()
    }

    /// What `query` finds in `list`, as the files' paths.
    fn found(query: &str, list: &[&str]) -> Vec<String> {
        let files = files(list);
        rank(query, &files, &[], None).into_iter().map(|i| files[i].path.to_str().unwrap().to_string()).collect()
    }

    #[test]
    fn better_matches_come_first() {
        let list = ["Scoven.md", "Discover.md", "Cure Oven.md", "The coven.md", "c-o-v-e-n.md", "Coven notes.md", "Clear old vent.md", "washer.md"];
        assert_eq!(
            found("cov", &list),
            ["Coven notes.md", "The coven.md", "c-o-v-e-n.md", "Cure Oven.md", "Clear old vent.md", "Scoven.md", "Discover.md"]
        );
        assert_eq!(found("COVEN", &["Scoven.md", "coven.md"]), ["coven.md", "Scoven.md"]);
        // letters left out, but the first one has to start a word
        assert_eq!(found("cre", &["Cure Oven.md", "secret.md", "acure.md"]), ["secret.md", "Cure Oven.md"]);
        assert_eq!(found("drft", &["Daily report of the tests.md", "Oven drift.md"]), ["Oven drift.md", "Daily report of the tests.md"]);
        assert!(found("xyz", &list).is_empty());
    }

    #[test]
    fn every_word_has_to_match_in_any_order() {
        let list = ["Cure oven drift.md", "cure-oven-log.md", "CureOven.md", "Oven.md"];
        assert_eq!(found("ov cure", &list), ["CureOven.md", "cure-oven-log.md", "Cure oven drift.md"]);
        assert_eq!(found("cure drift", &list), ["Cure oven drift.md"]);
        assert_eq!(found("Prüf 2", &["Prüfung 1.md", "PRÜFUNG 2.md"]), ["PRÜFUNG 2.md"]);
    }

    /// The whole name wins over a longer one that starts the same, opened lately or not.
    #[test]
    fn the_exact_name_comes_first_then_what_was_opened_lately() {
        let files = files(&["log 2025.md", "log.md", "log 2026.md", "weblog.md"]);
        let recent = ["weblog.md".into(), "log 2026.md".into()];
        assert_eq!(rank("log", &files, &recent, None), [1, 2, 0, 3]);
        assert_eq!(rank("log.md", &files, &recent, None)[0], 1);
        // nothing typed: lately opened, then by name, and the one being edited last
        assert_eq!(rank(" ", &files, &recent, Some(Path::new("weblog.md"))), [2, 0, 1, 3]);
    }

    /// Several notes can have one name, so the folder tells them apart. It counts less than the name.
    #[test]
    fn a_folder_can_be_typed_too() {
        let list = ["Equipment/Washer/log.md", "Equipment/Oven/log.md", "Oven.md"];
        assert_eq!(found("oven log", &list), ["Equipment/Oven/log.md"]);
        assert_eq!(found("oven/log", &list), ["Equipment/Oven/log.md"]);
        assert_eq!(found("oven", &list), ["Oven.md", "Equipment/Oven/log.md"]);
        assert!(found("eqwlog", &list).is_empty());
    }

    #[test]
    fn a_note_is_found_by_its_title() {
        assert_eq!(found("cure drift", &["2026-11-30-obs.md = Cure oven drift", "2026-12-01-obs.md = Washer"]), ["2026-11-30-obs.md"]);
        assert_eq!(found("cure oven", &["Cure oven PM.md", "a.md = Cure Oven"]), ["a.md", "Cure oven PM.md"]);
    }

    /// Every note ends in .md, so typing an m must not list them all. Notes come before other files.
    #[test]
    fn endings_count_only_when_they_say_something() {
        let list = ["plan.py", "plan.md", "Meeting.md", "report.typ"];
        assert_eq!(found("m", &list), ["Meeting.md"]);
        assert_eq!(found("py", &list), ["plan.py"]);
        assert_eq!(found("plan", &list), ["plan.md", "plan.py"]);
        assert_eq!(found("n.md", &list), ["plan.md"]);
    }

    #[test]
    fn titles_are_read_from_front_matter() {
        for (md, title) in [
            ("---\ntype: observation\ntitle: Cure oven drift\n---\n# Other\n", Some("Cure oven drift")),
            ("\u{feff}---\r\ntitle: \"Oven: 4 °C # not a comment\" # a comment\r\n---\r\n", Some("Oven: 4 °C # not a comment")),
            ("---\ntitle: >\n  A long\n  title\ntags: x\n---\n", Some("A long title")),
            ("---\ntitle: 2026\n---\n", Some("2026")),
            // a mistake in another field
            ("---\ntags: [unclosed\ntitle: Still found\n---\n", Some("Still found")),
            ("---\ntitle:\n---\n", None),
            ("---\ntitle: [a, list]\n---\n", None),
            ("---\nmeta:\n  title: not the note's\n---\n", None),
            ("---\ntitle: never closed\n", None),
            ("title: no front matter\n", None),
            ("", None),
        ] {
            assert_eq!(title_in(md).as_deref(), title, "{md:?}");
        }
        for deep in ["- ".repeat(8000), format!("{}{}", "[".repeat(8000), "]".repeat(8000)), "- ".repeat(240), format!("{}{}", "[".repeat(240), "]".repeat(240))] {
            assert_eq!(title_in(&format!("---\ntitle:\n  {deep}\n---\n")), None);
        }
    }

    #[test]
    fn a_folder_lists_its_text_files_without_what_git_ignores() {
        let dir = std::env::temp_dir().join(format!("pyroxene-switcher-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        for (f, text) in [
            ("a.md", "---\ntitle: First\n---\n"),
            ("Equipment/Oven/log.md", "x"),
            ("Equipment/photo.png", "x"),
            (".gitignore", "out/\n*.log\n"),
            ("out/made.md", "x"),
            ("run.log", "x"),
            (".git/description.txt", "x"),
            (".obsidian/app.json", "{}"),
        ] {
            let p = dir.join(f);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, text).unwrap();
        }
        let names = |hidden, most| {
            let l = list(&dir, hidden, most, &AtomicBool::new(false));
            let mut v: Vec<_> = l.files.iter().map(|f| (f.folder.clone(), f.name.clone(), f.title.clone())).collect();
            v.sort();
            (v, l.cut)
        };
        let row = |f: &str, n: &str, t: Option<&str>| (f.to_string(), n.to_string(), t.map(str::to_string));
        let (a, log) = (row("", "a.md", Some("First")), row("Equipment/Oven", "log.md", None));
        assert_eq!(names(false, 100), (vec![a.clone(), log.clone()], false));
        assert_eq!(names(true, 100), (vec![row("", ".gitignore", None), a, row(".obsidian", "app.json", None), log], false));
        assert_eq!((names(false, 1).0.len(), names(false, 1).1), (1, true));
        assert!(list(&dir, false, 100, &AtomicBool::new(true)).files.is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A change while the folder is being read doesn't start over, or changes that never stop would keep
    /// the list from ever appearing. It's read once more afterwards.
    #[test]
    fn a_change_during_a_reading_waits_for_it() {
        let (out, job) = channel();
        let mut f = Finder { job: Some((job, Default::default())), ..Default::default() };
        assert!(!f.changed() && !f.poll());
        out.send(Listing { files: files(&["a.md"]), cut: false }).unwrap();
        assert!(f.poll(), "it has to be read again");
        assert_eq!((f.list.files.len(), f.version, f.busy()), (1, 1, false));
        assert!(!f.poll() && f.changed());
    }
}
