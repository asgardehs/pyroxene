//! The folder browser in the sidebar.

use crate::git::normalize;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

#[derive(Clone)]
pub struct Entry {
    pub name: String,
    pub path: PathBuf,
    pub is_dir: bool,
}

#[derive(Default)]
pub struct FolderBrowser {
    pub expanded: HashSet<PathBuf>,
    /// Goes up each time the files may have changed
    pub changes: u64,
    cache: HashMap<PathBuf, Vec<Entry>>,
    /// Whether the lists in `cache` have the hidden files
    cached_hidden: bool,
    search_cache: Option<(PathBuf, String, Vec<Entry>)>,
    /// The name being typed for a new note or folder, or for one that's being renamed
    pub naming: Option<Naming>,
    /// The row to scroll to the next time the tree is drawn
    pub reveal: Option<PathBuf>,
    /// The folder a dragged row would go into, which the tree marks. `drop_next` is collected while the
    /// tree is drawn, for the next frame.
    pub drop_on: Option<PathBuf>,
    pub drop_next: Option<PathBuf>,
}

/// The file or folder being dragged in the tree
pub struct Dragged(pub PathBuf);

/// A name being typed in the tree, for something new or something being renamed. Nothing happens until
/// Enter.
pub struct Naming {
    /// The folder it's in, or will be made in
    pub dir: PathBuf,
    /// What's being renamed. None for a new note or folder.
    pub from: Option<PathBuf>,
    /// A folder, not a note
    pub folder: bool,
    pub name: String,
    /// Why the name was refused, shown under it until it's changed
    pub problem: Option<String>,
    /// The field has been given the keyboard. Once it loses it, the name is dropped.
    pub focused: bool,
    /// The tree drew the field this frame
    pub drawn: bool,
}

impl Naming {
    pub fn new(dir: PathBuf, folder: bool) -> Self {
        Naming { dir, from: None, folder, name: String::new(), problem: None, focused: false, drawn: false }
    }

    pub fn rename(from: PathBuf) -> Self {
        let dir = from.parent().map(Path::to_path_buf).unwrap_or_default();
        let name = name_of(&from);
        Naming { name, from: Some(from.clone()), ..Naming::new(dir, from.is_dir()) }
    }

    /// The name the file or folder would get.
    pub fn result(&self) -> String {
        match &self.from {
            _ if self.folder => self.name.trim().to_string(),
            Some(from) => new_file_name(from, &self.name),
            None => note_name(&self.name),
        }
    }
}

/// The file name for a note called `typed`: `.md` is added, unless it already ends the way a text file
/// does. A dot that's only part of the name ("v1.2") doesn't count.
pub fn note_name(typed: &str) -> String {
    let typed = typed.trim();
    if has_ending(typed) { typed.to_string() } else { format!("{typed}.md") }
}

/// Whether a name ends the way a text file does, or is only a dot and a name (.gitignore).
fn has_ending(name: &str) -> bool {
    let p = Path::new(name);
    match p.extension() {
        Some(ext) => !ext.is_empty() && is_text_file(p),
        None => name.starts_with('.'),
    }
}

/// The new file name for `old` when `typed` is its new name. The old ending is kept when none was typed,
/// so a note stays a note.
pub fn new_file_name(old: &Path, typed: &str) -> String {
    let typed = typed.trim();
    let Some(ext) = old.extension().filter(|e| !e.is_empty()) else { return typed.to_string() };
    let given = Path::new(typed).extension().filter(|e| !e.is_empty());
    let whole = has_ending(typed) || given.is_some_and(|g| g.eq_ignore_ascii_case(ext) || !is_text_file(old));
    if whole { typed.to_string() } else { format!("{typed}.{}", ext.to_string_lossy()) }
}

pub fn name_of(p: &Path) -> String {
    p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

/// Whether a new file or folder may have this name. What Windows refuses is refused everywhere, because
/// a project is shared through Git, which couldn't check such a file out there.
pub fn check_name(name: &str) -> Result<(), String> {
    if let Some(c) = name.chars().find(|c| "<>:\"/\\|?*".contains(*c)) {
        return Err(format!("A name can't have {c} in it"));
    }
    if name.chars().any(char::is_control) {
        return Err("A name can't have a line break or tab in it".into());
    }
    if name.ends_with('.') {
        return Err("A name can't end with a dot".into());
    }
    let stem = name.split('.').next().unwrap_or("").trim_end().to_ascii_uppercase();
    let numbered = |s: &str| (s.starts_with("COM") || s.starts_with("LPT")) && s.len() == 4 && s.ends_with(|c: char| c.is_ascii_digit());
    if matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL") || numbered(&stem) {
        return Err(format!("Windows keeps the name {stem} for itself"));
    }
    Ok(())
}

/// Makes an empty note in `dir` and returns its path. A file that's already there is never touched.
pub fn create_note(dir: &Path, typed: &str) -> Result<PathBuf, String> {
    create(dir, &note_name(typed), |p| std::fs::File::create_new(p).map(drop))
}

/// Makes a folder in `dir` and returns its path.
pub fn create_folder(dir: &Path, typed: &str) -> Result<PathBuf, String> {
    create(dir, typed.trim(), |p| std::fs::create_dir(p))
}

fn create(dir: &Path, name: &str, make: impl Fn(&Path) -> std::io::Result<()>) -> Result<PathBuf, String> {
    check_name(name)?;
    let path = dir.join(name);
    // `make` refuses too, but not every system says why
    if std::fs::symlink_metadata(&path).is_ok() {
        return Err(format!("{name} is already here"));
    }
    make(&path).map_err(|e| format!("Couldn't make {name}: {e}"))?;
    Ok(path)
}

pub fn is_text_file(p: &Path) -> bool {
    let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    matches!(
        ext.as_str(),
        "md" | "markdown" | "mdown" | "mkd" | "mkdn" | "typ" | "txt" | "json" | "html" | "htm" | "css" | "js" | "ts" | "cs"
            | "py" | "rs" | "toml" | "yaml" | "yml" | "xml" | "ini" | "log" | "sql" | "sh" | "ps1" | "bat" | "cmd" | "c"
            | "cpp" | "h" | "go" | "java" | "php" | "csv" | "j2" | ""
    )
}

pub fn is_markdown(p: &Path) -> bool {
    let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    matches!(ext.as_str(), "md" | "markdown" | "mdown" | "mkd" | "mkdn")
}

/// A Typst file, which the preview shows as pages.
pub fn is_typst(p: &Path) -> bool {
    p.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("typ"))
}

impl FolderBrowser {
    pub fn refresh(&mut self) {
        self.changes += 1;
        self.cache.clear();
        self.search_cache = None;
    }

    /// What's in `dir`, with the hidden files if `show_hidden` (`Settings::show_hidden`).
    pub fn entries(&mut self, dir: &Path, show_hidden: bool) -> &[Entry] {
        if self.cached_hidden != show_hidden {
            self.cached_hidden = show_hidden;
            self.cache.clear();
        }
        if !self.cache.contains_key(dir) {
            let mut v: Vec<Entry> = std::fs::read_dir(dir)
                .map(|rd| {
                    rd.filter_map(|e| e.ok())
                        .filter_map(|e| {
                            let name = e.file_name().to_string_lossy().to_string();
                            if name.starts_with('.') && !show_hidden {
                                return None;
                            }
                            let is_dir = e.file_type().map(|t| t.is_dir()).unwrap_or(false);
                            Some(Entry { name, path: e.path(), is_dir })
                        })
                        .collect()
                })
                .unwrap_or_default();
            v.sort_by(|a, b| b.is_dir.cmp(&a.is_dir).then(a.name.to_lowercase().cmp(&b.name.to_lowercase())));
            self.cache.insert(dir.to_path_buf(), v);
        }
        &self.cache[dir]
    }

    /// Files under `root` whose names contain `query` (bounded walk).
    pub fn search(&mut self, root: &Path, query: &str) -> Vec<Entry> {
        if let Some((r, q, v)) = &self.search_cache {
            if r == root && q == query {
                return v.clone();
            }
        }
        let q = query.to_lowercase();
        let mut out = Vec::new();
        let mut stack = vec![(root.to_path_buf(), 0)];
        let mut seen = 0;
        while let Some((dir, depth)) = stack.pop() {
            if let Ok(rd) = std::fs::read_dir(&dir) {
                for e in rd.flatten() {
                    seen += 1;
                    if seen > 5000 || out.len() > 300 {
                        break;
                    }
                    let name = e.file_name().to_string_lossy().to_string();
                    if name.starts_with('.') || name == "node_modules" || name == "target" {
                        continue;
                    }
                    let is_dir = e.file_type().map(|t| t.is_dir()).unwrap_or(false);
                    if is_dir {
                        if depth < 6 {
                            stack.push((e.path(), depth + 1));
                        }
                    } else if name.to_lowercase().contains(&q) {
                        out.push(Entry { name, path: e.path(), is_dir });
                    }
                }
            }
        }
        out.sort_by_key(|a| a.name.to_lowercase());
        self.search_cache = Some((root.to_path_buf(), query.to_string(), out.clone()));
        out
    }
}

/// Gives a file or folder another name in the same folder, and returns its new path. `name` is whole,
/// with its ending.
pub fn rename(from: &Path, name: &str) -> Result<PathBuf, String> {
    check_name(name)?;
    relocate(from, from.with_file_name(name), "rename")
}

/// Whether the tree may move `from` into `dir`: not where it already is, and not a folder into itself.
pub fn can_move(from: &Path, dir: &Path) -> bool {
    from.parent() != Some(dir) && !dir.starts_with(from)
}

/// Moves a file or folder into `dir`, and returns its new path.
pub fn move_into(from: &Path, dir: &Path) -> Result<PathBuf, String> {
    let name = from.file_name().ok_or("That can't be moved")?;
    if !can_move(from, dir) {
        return Err(format!("{} can't go there", name_of(from)));
    }
    relocate(from, dir.join(name), "move")
}

/// What the system calls the place deleted files go to.
pub const TRASH: &str = if cfg!(windows) { "Recycle Bin" } else { "Trash" };

/// Moves a file or folder to the Recycle Bin or Trash. It's never deleted for good: where there's no
/// Recycle Bin (a network drive), this fails and the file stays.
///
/// On a thread of its own, because Windows' shell runs the calling thread's window messages while it
/// works, and the window's thread is in the middle of a frame.
pub fn to_trash(path: &Path) -> Result<(), String> {
    let p = path.to_path_buf();
    let done = std::thread::spawn(move || trash::delete(p).map_err(|e| e.to_string())).join();
    done.unwrap_or_else(|_| Err("something went wrong in the system's file operation".into()))
}

/// The menu's name for `show_in_files`, with what the system calls its file manager.
pub const SHOW_IN_FILES: &str = if cfg!(windows) {
    "Show in Explorer"
} else if cfg!(target_os = "macos") {
    "Reveal in Finder"
} else {
    "Show in Files"
};

/// Shows a file or folder in the system's file manager. Not through egui's `open_url`: on Windows that
/// starts the web browser, for a folder too.
pub fn show_in_files(path: &Path) -> Result<(), String> {
    // Explorer opens the Documents folder when it can't find what it's asked for
    if !path.exists() {
        return Err(format!("{} isn't there any more", name_of(path)));
    }
    start(show_command(path, path.is_dir()))
}

/// Opens a file in the program the system has for it. Only for a file `is_document` knows: the system
/// runs a program or a script it's given.
pub fn open_outside(path: &Path) -> Result<(), String> {
    if !path.exists() {
        return Err(format!("{} isn't there any more", name_of(path)));
    }
    start(open_command(path))
}

/// Files that are safe to open with one click, because their programs only show them. It's a list of
/// what may be opened, not of what may not: a folder can come from anyone, and Windows runs dozens of
/// kinds of files. Office files that can carry macros (`.docm`, `.xlsm`) aren't on it either.
pub fn is_document(p: &Path) -> bool {
    let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    matches!(
        ext.as_str(),
        "pdf" | "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" | "svg" | "tif" | "tiff" | "heic" | "avif" | "ico"
            | "docx" | "xlsx" | "pptx" | "odt" | "ods" | "odp" | "rtf" | "epub"
            | "mp3" | "wav" | "flac" | "ogg" | "m4a" | "mp4" | "mov" | "mkv" | "webm" | "avi"
            | "zip" | "7z" | "tar" | "gz"
            | "dwg" | "dxf" | "step" | "stp" | "stl"
    )
}

fn start(mut cmd: Command) -> Result<(), String> {
    cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    let mut child = cmd.spawn().map_err(|e| format!("Couldn't start {}: {e}", cmd.get_program().display()))?;
    // Waited for, or Linux keeps the finished program in its list. How it ended says nothing:
    // Explorer reports a failure every time.
    std::thread::spawn(move || child.wait());
    Ok(())
}

/// Explorer, given a file, opens it in its own program, as a double click does.
fn open_command(path: &Path) -> Command {
    show_command(path, true)
}

/// The program that shows a folder, or the folder a file is in. Explorer and Finder select the file too.
fn show_command(path: &Path, is_dir: bool) -> Command {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let mut cmd = Command::new("explorer.exe");
        // Written out, because Explorer splits what isn't in quotes at its commas, and wants the quotes
        // after `/select,`. A file name can't have a quote in it on Windows.
        let path = path.display().to_string().replace('/', "\\");
        cmd.raw_arg(format!("{}\"{path}\"", if is_dir { "" } else { "/select," }));
        cmd
    }
    #[cfg(target_os = "macos")]
    {
        let mut cmd = Command::new("open");
        if !is_dir {
            cmd.arg("-R");
        }
        cmd.arg(path);
        cmd
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        let mut cmd = Command::new("xdg-open");
        cmd.arg(if is_dir { path } else { path.parent().unwrap_or(path) });
        cmd
    }
}

/// How many files are in a folder, counted up to `most`. Links aren't followed.
pub fn count_files(dir: &Path, most: usize) -> usize {
    let mut n = 0;
    let mut todo = vec![dir.to_path_buf()];
    while let Some(d) = todo.pop() {
        for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
            if e.file_type().is_ok_and(|t| t.is_dir()) {
                todo.push(e.path());
            } else {
                n += 1;
                if n >= most {
                    return n;
                }
            }
        }
    }
    n
}

/// Renames `from` to `to`, never over something that's there: the system would replace a file without
/// a word.
fn relocate(from: &Path, to: PathBuf, verb: &str) -> Result<PathBuf, String> {
    if to == from {
        return Ok(to);
    }
    if std::fs::symlink_metadata(&to).is_ok() && !only_case_differs(from, &to) {
        return Err(format!("{} is already {}", name_of(&to), if verb == "move" { "there" } else { "here" }));
    }
    crate::app::rename_over(from, &to).map_err(|e| format!("Couldn't {verb} {}: {e}", name_of(from)))?;
    Ok(to)
}

/// Whether `to` is `from` itself, found under the same name in other letters: Windows and macOS see
/// `Oven.md` and `oven.md` as one file. On Linux those are two, and a link can make them look like one.
fn only_case_differs(from: &Path, to: &Path) -> bool {
    let link = |p: &Path| std::fs::symlink_metadata(p).map_or(true, |m| m.is_symlink());
    let real = |p: &Path| p.canonicalize().ok();
    name_of(from).to_lowercase() == name_of(to).to_lowercase() && !link(from) && !link(to) && real(from) == real(to)
}

/// Where `path` is now that `from` has become `to`. None if it wasn't `from` or inside it.
pub fn followed(path: &Path, from: &Path, to: &Path) -> Option<PathBuf> {
    if !normalize(path).starts_with(normalize(from)) {
        return None;
    }
    let rest: PathBuf = path.components().skip(from.components().count()).collect();
    // joining nothing would add a separator to the end
    Some(if rest.as_os_str().is_empty() { to.to_path_buf() } else { to.join(rest) })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_note_gets_md_unless_its_name_says_otherwise() {
        for (typed, name) in [
            ("Cure oven drift", "Cure oven drift.md"),
            (" 2026-12-23 ", "2026-12-23.md"),
            ("Oven v1.2", "Oven v1.2.md"),
            ("Dr. Smith", "Dr. Smith.md"),
            ("report.typ", "report.typ"),
            ("Notes.MD", "Notes.MD"),
            ("data.csv", "data.csv"),
            (".gitignore", ".gitignore"),
            ("etc.", "etc..md"),
        ] {
            assert_eq!(note_name(typed), name);
        }
    }

    #[test]
    fn names_windows_refuses_are_refused_everywhere() {
        for bad in ["a/b.md", "a\\b.md", "What?.md", "10:30.md", "a\"b", "a\tb", "..", "Ends.", "con", "NUL.md", "com1.txt", "Lpt9"] {
            assert!(check_name(bad).is_err(), "{bad}");
        }
        for good in ["Cure oven (2).md", "Prüfung №3.md", ".gitignore", "console.md", "com.md", "COM10.md", "a..b"] {
            assert_eq!(check_name(good), Ok(()), "{good}");
        }
    }

    #[test]
    fn making_a_note_or_folder_never_touches_what_is_there() {
        let dir = std::env::temp_dir().join(format!("pyroxene-test-create-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let note = create_note(&dir, "Oven").unwrap();
        assert_eq!(note, dir.join("Oven.md"));
        assert_eq!(std::fs::read(&note).unwrap(), b"");
        std::fs::write(&note, "kept").unwrap();
        for typed in ["Oven", "Oven.md", " Oven "] {
            assert_eq!(create_note(&dir, typed), Err("Oven.md is already here".into()));
        }
        assert_eq!(std::fs::read(&note).unwrap(), b"kept");

        let sub = create_folder(&dir, "Equipment v1.2").unwrap();
        assert!(sub.is_dir() && sub.ends_with("Equipment v1.2"));
        assert!(create_folder(&dir, "Equipment v1.2").is_err());
        assert!(create_folder(&dir, "Oven.md").is_err());
        assert!(create_folder(&dir, "../outside").is_err());
        assert!(create_note(&dir.join("gone"), "a").is_err());
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 2);
        let _ = std::fs::remove_dir_all(&dir);
    }
    #[test]
    fn a_renamed_file_keeps_its_ending_unless_another_is_typed() {
        for (old, typed, name) in [
            ("Oven.md", "Cure oven", "Cure oven.md"),
            ("Oven.md", "Oven v1.2", "Oven v1.2.md"),
            ("Oven.md", "Oven.typ", "Oven.typ"),
            ("Oven.MD", " Oven 2 ", "Oven 2.MD"),
            ("data.xlsx", "data 2", "data 2.xlsx"),
            ("data.xlsx", "data.xlsm", "data.xlsm"),
            ("photo.jpeg", "photo.JPEG", "photo.JPEG"),
            ("LICENSE", "COPYING", "COPYING"),
            (".gitignore", ".ignore", ".ignore"),
        ] {
            assert_eq!(new_file_name(Path::new(old), typed), name);
        }
    }

    #[test]
    fn renaming_and_moving_never_replace_anything() {
        let dir = std::env::temp_dir().join(format!("pyroxene-test-rename-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("Sub").join("Deep")).unwrap();
        for (f, text) in [("a.md", "a"), ("b.md", "b"), ("Sub/a.md", "sub a")] {
            std::fs::write(dir.join(f), text).unwrap();
        }
        let read = |f: &str| std::fs::read_to_string(dir.join(f)).unwrap();
        let (a, sub) = (dir.join("a.md"), dir.join("Sub"));

        assert_eq!(rename(&a, "b.md"), Err("b.md is already here".into()));
        assert_eq!(move_into(&a, &sub), Err("a.md is already there".into()));
        assert!(rename(&a, "Sub").is_err() && rename(&a, "x/y.md").is_err() && rename(&dir.join("no.md"), "c.md").is_err());
        assert_eq!((read("a.md"), read("b.md"), read("Sub/a.md")), ("a".into(), "b".into(), "sub a".into()));

        assert_eq!(rename(&a, "a.md"), Ok(a.clone()));
        assert_eq!(rename(&a, "A.md"), Ok(dir.join("A.md")));
        let names: Vec<_> = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().file_name()).collect();
        assert!(names.contains(&"A.md".into()) && !names.contains(&"a.md".into()), "{names:?}");

        // a folder can't go into itself, or where it already is
        for to in [&sub, &sub.join("Deep"), &dir] {
            assert!(!can_move(&sub, to) && move_into(&sub, to).is_err());
        }
        // its name starts like the other's, but it isn't inside it
        std::fs::create_dir(dir.join("Sub 2")).unwrap();
        assert_eq!(move_into(&sub, &dir.join("Sub 2")), Ok(dir.join("Sub 2").join("Sub")));
        assert_eq!(read("Sub 2/Sub/a.md"), "sub a");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// On Linux `Note.md` can be a link to `note.md`. They look like one file under two spellings, but
    /// renaming one to the other would replace it.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_link_to_the_same_name_in_other_letters_is_not_the_same_file() {
        let dir = std::env::temp_dir().join(format!("pyroxene-test-rename-link-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("note.md"), "text").unwrap();
        std::os::unix::fs::symlink("note.md", dir.join("Note.md")).unwrap();
        assert!(rename(&dir.join("Note.md"), "note.md").is_err());
        assert!(rename(&dir.join("note.md"), "Note.md").is_err());
        assert_eq!(std::fs::read_to_string(dir.join("note.md")).unwrap(), "text");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_path_follows_what_it_is_in() {
        let p = |s: &str| s.split('/').collect::<PathBuf>();
        let f = |path: &str| followed(&p(path), &p("n/Oven"), &p("n/Equipment/Oven 2"));
        assert_eq!(f("n/Oven"), Some(p("n/Equipment/Oven 2")));
        assert_eq!(f("n/Oven/a/b.md"), Some(p("n/Equipment/Oven 2/a/b.md")));
        assert_eq!(f("n/Oven 2/a.md"), None);
        assert_eq!(f("n"), None);
        if cfg!(windows) {
            assert_eq!(f("N/oven/a.md"), Some(p("n/Equipment/Oven 2/a.md")));
        }
    }
    #[test]
    fn files_are_counted_through_subfolders_up_to_a_limit() {
        let dir = std::env::temp_dir().join(format!("pyroxene-test-count-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("a").join("empty")).unwrap();
        assert_eq!(count_files(&dir, 100), 0);
        for f in ["1.md", "a/2.md", "a/3.md"] {
            std::fs::write(dir.join(f), "").unwrap();
        }
        assert_eq!((count_files(&dir, 100), count_files(&dir, 2)), (3, 2));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The path reaches the file manager as it is, whatever characters are in it.
    #[test]
    fn a_file_is_shown_by_the_systems_file_manager() {
        let dir = Path::new(if cfg!(windows) { "C:\\notes\\100%25 #1, oven" } else { "/notes/100%25 #1, oven" });
        let file = dir.join("log.md");
        let line = |path: &Path, is_dir| {
            let cmd = show_command(path, is_dir);
            let args = cmd.get_args().map(|a| a.to_str().unwrap().to_string());
            std::iter::once(cmd.get_program().to_str().unwrap().to_string()).chain(args).collect::<Vec<_>>()
        };
        let (d, f) = (dir.to_str().unwrap(), file.to_str().unwrap());
        if cfg!(windows) {
            assert_eq!(line(dir, true), ["explorer.exe", &format!("\"{d}\"")]);
            assert_eq!(line(&file, false), ["explorer.exe", &format!("/select,\"{f}\"")]);
            assert_eq!(line(Path::new("C:/notes"), true), ["explorer.exe", "\"C:\\notes\""]);
        } else if cfg!(target_os = "macos") {
            assert_eq!(line(dir, true), ["open", d]);
            assert_eq!(line(&file, false), ["open", "-R", f]);
        } else {
            assert_eq!(line(dir, true), ["xdg-open", d]);
            assert_eq!(line(&file, false), ["xdg-open", d]);
        }
        assert!(show_in_files(&file).unwrap_err().contains("log.md"));
        // opened, not selected in its folder
        assert_eq!(open_command(&file).get_args().collect::<Vec<_>>(), show_command(&file, true).get_args().collect::<Vec<_>>());
        assert!(open_outside(&file).unwrap_err().contains("log.md"));
    }

    /// One click in the tree opens these, so nothing the system would run may be among them.
    #[test]
    fn a_program_or_script_is_not_a_document() {
        for name in ["oven.pdf", "Oven.PNG", "log.xlsx", "part.dwg"] {
            assert!(is_document(Path::new(name)), "{name}");
        }
        let run = [
            "exe", "com", "scr", "pif", "msi", "msix", "lnk", "url", "vbs", "vbe", "jse", "wsf", "wsh", "hta", "cpl", "reg", "msc", "chm", "jar",
            "py", "bat", "cmd", "ps1", "sh", "docm", "xlsm", "pptm", "desktop", "appimage", "run", "command", "app", "pkg", "dmg", "iso", "webloc",
        ];
        for ext in run {
            assert!(!is_document(Path::new(&format!("oven.pdf.{ext}"))), "{ext}");
        }
        assert!(!is_document(Path::new("pdf")) && !is_document(Path::new("oven.pdf ")));
    }

    /// Opens windows of the real file manager, for looking at.
    #[test]
    #[ignore = "opens the real file manager; run it by name after a change to `show_in_files` or `open_outside`"]
    fn the_real_file_manager_opens() {
        let dir = std::env::current_dir().unwrap().join("target").join("pyroxene-test-show 100%25 #1, Prüfung");
        std::fs::create_dir_all(dir.join("Oven")).unwrap();
        std::fs::write(dir.join("log, 1.md"), "shown").unwrap();
        std::fs::write(dir.join("Oven").join("inside.md"), "shown").unwrap();
        assert_eq!(show_in_files(&dir.join("log, 1.md")), Ok(()));
        assert_eq!(show_in_files(&dir.join("Oven")), Ok(()));
        let picture = dir.join("photo 100%25 #1, a.png");
        image::RgbImage::from_pixel(300, 200, image::Rgb([200, 60, 30])).save(&picture).unwrap();
        assert_eq!(open_outside(&picture), Ok(()));
    }

    /// Uses the system's real Recycle Bin or Trash, and takes out only what it put there.
    #[cfg(not(target_os = "macos"))]
    #[test]
    #[ignore = "puts files in the real Recycle Bin or Trash; run it by name after a change to `to_trash`"]
    fn deleted_files_are_in_the_real_trash() {
        let dir = std::env::current_dir().unwrap().join("target").join(format!("pyroxene-test-trash-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("Oven")).unwrap();
        std::fs::write(dir.join("Oven").join("log.md"), "in a folder").unwrap();
        std::fs::write(dir.join("Prüfung 1.md"), "a file").unwrap();
        for name in ["Oven", "Prüfung 1.md"] {
            assert_eq!(to_trash(&dir.join(name)), Ok(()));
            assert!(!dir.join(name).exists());
        }
        assert!(to_trash(&dir.join("not there.md")).is_err());
        let real = dir.canonicalize().unwrap();
        let ours = |t: &trash::TrashItem| normalize(&t.original_parent).file_name() == normalize(&real).file_name();
        let items: Vec<_> = trash::os_limited::list().unwrap().into_iter().filter(ours).collect();
        assert_eq!(items.len(), 2, "{items:?}");
        trash::os_limited::restore_all(items).unwrap();
        assert_eq!(std::fs::read_to_string(dir.join("Oven").join("log.md")).unwrap(), "in a folder");
        assert_eq!(std::fs::read_to_string(dir.join("Prüfung 1.md")).unwrap(), "a file");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
