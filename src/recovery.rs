//! Crash recovery: a copy of every tab's unsaved text, so a crash or a power cut loses a few
//! seconds of typing at most (FEATURES.md V1.1).
//!
//! Each running Pyroxene keeps its copies in a folder of its own under `<data dir>/Pyroxene/recovery`,
//! and holds a lock on the file beside it (`<folder>.lock`) for as long as it runs. The system drops
//! the lock however the program ends. So at the next start, a folder whose lock is free was left by a
//! crash, and one that's still locked belongs to another window and is left alone.
//!
//! A copy is two files: `<Doc::id>.md`, the text exactly as it is in the tab, and `<Doc::id>.json`,
//! what else the tab needs (`Meta`). The text is written first and deleted first, so a crash in
//! between leaves text without its details, never details that promise text which isn't there.

use crate::app::{hash_str, read_text, write_atomic, DiskStamp, Doc};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs::{File, TryLockError};
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

/// A copy is written once the text has stayed the same for this long.
const QUIET: Duration = Duration::from_secs(2);
/// And at least this often while someone types without a pause.
const LONGEST: Duration = Duration::from_secs(20);
/// How often the tabs' text is compared with their copies.
const CHECK: Duration = Duration::from_millis(500);
/// How long to wait after a copy couldn't be written.
const RETRY: Duration = Duration::from_secs(30);

/// What a copy records besides the text.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Meta {
    /// The tab's file. None if it was never saved.
    pub path: Option<PathBuf>,
    pub title: String,
    pub crlf: bool,
    /// The file as the tab last read or wrote it (`Doc::disk`).
    pub disk: Option<DiskStamp>,
}

impl Meta {
    fn of(d: &Doc) -> Self {
        // a file given on the command line can be relative to a folder the next start won't be in
        let path = d.path.as_ref().map(|p| std::path::absolute(p).unwrap_or_else(|_| p.clone()));
        Meta { path, title: d.title.clone(), crlf: d.crlf, disk: d.disk }
    }

    fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_else(|_| {
            // a path JSON can't hold (not Unicode): the text comes back as an untitled tab
            let plain = Meta { path: None, disk: None, ..self.clone() };
            serde_json::to_string_pretty(&plain).unwrap_or_default()
        })
    }
}

/// How a copy's file on disk compares with the one its tab had open.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum OnDisk {
    NeverSaved,
    Same,
    Changed,
    Missing,
}

/// A copy left by a Pyroxene that didn't close cleanly.
#[derive(Clone, Debug)]
pub struct Found {
    file: PathBuf,
    pub meta: Meta,
    pub text: String,
    pub written: SystemTime,
    pub on_disk: OnDisk,
}

impl Found {
    /// Reads a copy. None if its text can't be read; it then stays where it is.
    fn read(file: PathBuf) -> Option<Self> {
        let (text, _) = read_text(&file).ok()?;
        let written = std::fs::metadata(&file).and_then(|m| m.modified()).ok()?;
        let json = std::fs::read_to_string(file.with_extension("json")).unwrap_or_default();
        let meta: Meta = serde_json::from_str(&json).unwrap_or_else(|_| Meta { title: "Untitled".into(), ..Meta::default() });
        let on_disk = match &meta.path {
            None => OnDisk::NeverSaved,
            Some(p) => match DiskStamp::of(p) {
                None => OnDisk::Missing,
                now if now == meta.disk => OnDisk::Same,
                _ => OnDisk::Changed,
            },
        };
        Some(Found { file, meta, text, written, on_disk })
    }

    /// Nothing to give back: the file already holds this text (the crash came just after a save), or
    /// it's an untitled tab with nothing in it.
    fn is_pointless(&self) -> bool {
        match &self.meta.path {
            None => self.text.trim().is_empty(),
            Some(p) => read_text(p).is_ok_and(|(t, _)| t.replace("\r\n", "\n") == self.text.replace("\r\n", "\n")),
        }
    }

    /// One that isn't on disk, to draw the dialog with.
    #[cfg(test)]
    pub fn example(title: &str) -> Self {
        let meta = Meta { title: title.into(), path: Some(title.into()), ..Meta::default() };
        Found { file: "no-such-copy.md".into(), meta, text: "# Notes\n".into(), written: SystemTime::now(), on_disk: OnDisk::Changed }
    }

    pub fn first_line(&self) -> &str {
        self.text.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("(empty)")
    }
}

/// One running Pyroxene's folder of copies, held by the lock on the file beside it.
struct Session {
    dir: PathBuf,
    lock: Option<File>,
}

impl Session {
    fn lock_file(dir: &Path) -> PathBuf {
        dir.with_extension("lock")
    }

    /// Opens a folder's lock file, making it if it isn't there. It has to be opened for writing:
    /// Windows refuses to lock a file opened only to append, and `claim` would take that for free.
    fn open_lock(dir: &Path) -> io::Result<File> {
        File::options().write(true).create(true).truncate(false).open(Self::lock_file(dir))
    }

    /// A new folder for this run. The lock comes first, so the folder is never there without it.
    fn start(root: &Path) -> io::Result<Self> {
        std::fs::create_dir_all(root)?;
        // unsaved notes are nobody else's business
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(root, std::fs::Permissions::from_mode(0o700))?;
        }
        let now = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap_or_default();
        let dir = root.join(format!("{}-{}", now.as_nanos(), std::process::id()));
        let lock = Self::open_lock(&dir)?;
        // Where locks don't work the copies are still worth having. The cost is that another window
        // could offer them while this one runs.
        let _ = lock.try_lock();
        std::fs::create_dir(&dir)?;
        Ok(Session { dir, lock: Some(lock) })
    }

    /// Takes over a folder left behind. None if the Pyroxene that made it is still running.
    fn claim(dir: PathBuf) -> Option<Self> {
        let lock = Self::open_lock(&dir).ok();
        if let Some(Err(TryLockError::WouldBlock)) = lock.as_ref().map(File::try_lock) {
            return None;
        }
        Some(Session { dir, lock })
    }

    /// The copies' text files.
    fn copies(&self) -> Vec<PathBuf> {
        let Ok(entries) = std::fs::read_dir(&self.dir) else { return Vec::new() };
        // a name starting with a dot is `write_atomic`'s temporary file, cut off by the crash
        let is_copy = |p: &PathBuf| p.extension().is_some_and(|e| e == "md") && !p.file_name().is_some_and(|n| n.to_string_lossy().starts_with('.'));
        let mut files: Vec<PathBuf> = entries.filter_map(|e| e.ok()).map(|e| e.path()).filter(is_copy).collect();
        files.sort();
        files
    }

    /// Deletes the folder and lets go of it.
    fn remove(mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
        // Windows won't delete a file that's still open
        if let Some(lock) = self.lock.take() {
            let _ = lock.unlock();
        }
        let _ = std::fs::remove_file(Self::lock_file(&self.dir));
    }
}

/// Lets go of the lock, and leaves the files. Closing the file isn't enough: a program being started at
/// that moment (Git, `fc-match`) has it open too until it's running, and would hold the lock.
impl Drop for Session {
    fn drop(&mut self) {
        if let Some(lock) = &self.lock {
            let _ = lock.unlock();
        }
    }
}

/// Deletes a copy, its text first.
fn remove_copy(text: &Path) {
    let gone = match std::fs::remove_file(text) {
        Ok(()) => true,
        Err(e) => e.kind() == io::ErrorKind::NotFound,
    };
    if gone {
        let _ = std::fs::remove_file(text.with_extension("json"));
    }
}

/// How far one tab's copy has got.
struct Tracked {
    /// The tab's text and details when last looked at, hashed, and when they last changed.
    seen: u64,
    changed: Instant,
    /// When the first change that isn't in the copy yet was noticed.
    waiting: Option<Instant>,
    /// What the copy holds, hashed like `seen`.
    written: Option<u64>,
}

/// Keeps the copies for this run, and holds the folders an earlier one left.
#[derive(Default)]
pub struct Recovery {
    /// The recovery folder. None in tests and screenshot mode, so they never write there.
    pub root: Option<PathBuf>,
    /// This run's folder, made when the first copy is.
    session: Option<Session>,
    /// By `Doc::id`.
    tabs: HashMap<u64, Tracked>,
    /// Folders left by a crash that still have copies in them. Held until Pyroxene closes, so
    /// another window doesn't offer the same copies.
    left: Vec<Session>,
    next_check: Option<Instant>,
}

/// `<data dir>/Pyroxene/recovery`.
pub fn own_dir() -> Option<PathBuf> {
    dirs::data_dir().map(|d| d.join("Pyroxene").join("recovery"))
}

fn fingerprint(d: &Doc) -> (u64, String) {
    let json = Meta::of(d).to_json();
    (hash_str(&d.text, &json), json)
}

impl Recovery {
    /// Brings the copies in step with the tabs. Call it every frame. A tab that was saved or closed
    /// loses its copy at once; new text is copied after a pause in typing. Returns how long until
    /// it should be called again, if a copy is waiting.
    ///
    /// The text itself is compared rather than trusting a flag set at each edit, so no kind of edit
    /// can be forgotten.
    pub fn update(&mut self, docs: &[Doc], now: Instant) -> io::Result<Option<Duration>> {
        if self.root.is_none() {
            return Ok(None);
        }
        let unsaved = |id: &u64| docs.iter().any(|d| d.id == *id && d.dirty);
        let done: Vec<u64> = self.tabs.keys().filter(|id| !unsaved(id)).copied().collect();
        for id in done {
            self.tabs.remove(&id);
            if let Some(s) = &self.session {
                remove_copy(&s.dir.join(format!("{id}.md")));
            }
        }
        if !docs.iter().any(|d| d.dirty) {
            return Ok(None);
        }
        if let Some(wait) = self.next_check.and_then(|t| t.checked_duration_since(now)).filter(|w| !w.is_zero()) {
            return Ok(Some(wait));
        }
        self.next_check = Some(now + CHECK);

        let mut wait: Option<Duration> = None;
        for d in docs.iter().filter(|d| d.dirty) {
            let (hash, _) = fingerprint(d);
            let t = self.tabs.entry(d.id).or_insert(Tracked { seen: hash, changed: now, waiting: None, written: None });
            if t.seen != hash {
                t.seen = hash;
                t.changed = now;
            }
            if t.written == Some(hash) {
                t.waiting = None;
                continue;
            }
            let since = *t.waiting.get_or_insert(now);
            let left = QUIET.saturating_sub(now - t.changed).min(LONGEST.saturating_sub(now - since));
            if left.is_zero() {
                if let Err(e) = self.copy(d, now) {
                    self.next_check = Some(now + RETRY);
                    return Err(e);
                }
            } else {
                wait = Some(wait.map_or(left, |w| w.min(left)));
            }
        }
        Ok(wait)
    }

    /// Writes this tab's copy now.
    pub fn copy(&mut self, d: &Doc, now: Instant) -> io::Result<()> {
        let Some(root) = &self.root else { return Ok(()) };
        if self.session.as_ref().is_none_or(|s| !s.dir.is_dir()) {
            self.session = Some(Session::start(root)?);
            // a folder that was deleted under us took every copy with it
            self.tabs.values_mut().for_each(|t| t.written = None);
        }
        let Some(session) = &self.session else { return Ok(()) };
        let (hash, json) = fingerprint(d);
        let file = session.dir.join(format!("{}.md", d.id));
        write_atomic(&file, d.text.as_bytes())?;
        let meta = file.with_extension("json");
        // it rarely changes, and every write waits for the disk
        if std::fs::read_to_string(&meta).ok().as_ref() != Some(&json) {
            write_atomic(&meta, json.as_bytes())?;
        }
        self.tabs.insert(d.id, Tracked { seen: hash, changed: now, waiting: None, written: Some(hash) });
        Ok(())
    }

    /// The copies left by a Pyroxene that crashed, newest first. Call it once, at the start.
    pub fn find(&mut self) -> Vec<Found> {
        let Some(entries) = self.root.as_ref().and_then(|r| std::fs::read_dir(r).ok()) else { return Vec::new() };
        let dirs = entries.filter_map(|e| e.ok()).map(|e| e.path()).filter(|p| p.is_dir());
        self.left = dirs.filter_map(Session::claim).collect();
        let mut found = Vec::new();
        for file in self.left.iter().flat_map(Session::copies) {
            match Found::read(file) {
                Some(f) if f.is_pointless() => remove_copy(&f.file),
                Some(f) => found.push(f),
                None => {}
            }
        }
        self.drop_empty();
        found.sort_by_key(|f| std::cmp::Reverse(f.written));
        found
    }

    /// Deletes a copy that was restored or discarded, and its folder once that's empty.
    pub fn forget(&mut self, f: &Found) {
        remove_copy(&f.file);
        self.drop_empty();
    }

    fn drop_empty(&mut self) {
        let (keep, empty): (Vec<_>, Vec<_>) = std::mem::take(&mut self.left).into_iter().partition(|s| !s.copies().is_empty());
        self.left = keep;
        empty.into_iter().for_each(Session::remove);
    }

    /// Pyroxene is closing. The copies go, unless unsaved text is being left behind without anyone
    /// having agreed to it (`settled` is false): then the last of it is copied for the next start.
    pub fn finish(&mut self, docs: &[Doc], settled: bool) -> io::Result<()> {
        let unsaved: Vec<&Doc> = docs.iter().filter(|d| d.dirty).collect();
        if settled || unsaved.is_empty() {
            if let Some(s) = self.session.take() {
                s.remove();
            }
            self.tabs.clear();
            return Ok(());
        }
        unsaved.into_iter().try_for_each(|d| self.copy(d, Instant::now()))
    }
}

/// How long ago something was, in words.
pub fn ago(then: SystemTime, now: SystemTime) -> String {
    let mins = now.duration_since(then).unwrap_or_default().as_secs() / 60;
    let (n, unit) = match mins {
        0 => return "less than a minute ago".into(),
        1..60 => (mins, "minute"),
        60..1440 => (mins / 60, "hour"),
        _ => (mins / 1440, "day"),
    };
    format!("{n} {unit}{} ago", if n == 1 { "" } else { "s" })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::App;
    use crate::settings::Settings;

    /// A folder for one test, with `recovery/` for the copies. Removed when dropped.
    struct Temp(PathBuf);

    impl Temp {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("pyroxene-recovery-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            Temp(dir)
        }

        fn root(&self) -> PathBuf {
            self.0.join("recovery")
        }

        /// An app that keeps its copies here, as `App::new` sets it up.
        fn app(&self) -> App {
            let mut app = App::with_settings(Settings::default(), None);
            app.recovery.root = Some(self.root());
            app
        }

        /// Everything in the recovery folder.
        fn left(&self) -> Vec<PathBuf> {
            std::fs::read_dir(self.root()).map(|d| d.map(|e| e.unwrap().path()).collect()).unwrap_or_default()
        }

        /// Runs an app with one unsaved untitled tab for each text, and crashes it.
        fn crash_with(&self, texts: &[&str]) {
            let mut app = self.app();
            for t in texts {
                edit(&mut app, None, t);
                app.recovery.copy(app.docs.last().unwrap(), Instant::now()).unwrap();
            }
        }
    }

    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// Opens `file`, or a new tab, and types `text` into it without saving.
    fn edit(app: &mut App, file: Option<&Path>, text: &str) {
        match file {
            Some(f) => app.open_path(f),
            None => app.new_doc(String::new(), None),
        }
        let i = app.active.unwrap();
        app.docs[i].text = text.into();
        app.docs[i].dirty = true;
    }

    fn copies(app: &App) -> Vec<String> {
        let files = app.recovery.session.as_ref().map(Session::copies).unwrap_or_default();
        files.iter().map(|f| std::fs::read_to_string(f).unwrap()).collect()
    }

    #[test]
    fn a_copy_is_made_after_a_pause_and_goes_when_the_tab_is_saved_or_closed() {
        let t = Temp::new("pause");
        let mut app = t.app();
        let start = Instant::now();
        let at = |s: f32| start + Duration::from_secs_f32(s);
        assert_eq!(app.recovery.update(&app.docs, at(0.0)).unwrap(), None);
        edit(&mut app, None, "one");
        edit(&mut app, None, "two");
        assert_eq!(app.recovery.update(&app.docs, at(0.0)).unwrap(), Some(QUIET), "it asks to be called again");
        app.docs[1].text = "two, longer".into();
        app.recovery.update(&app.docs, at(1.0)).unwrap();
        assert!(copies(&app).is_empty() && t.left().is_empty(), "nothing is written while typing");
        app.recovery.update(&app.docs, at(2.1)).unwrap();
        assert_eq!(copies(&app), ["one"], "the second tab changed a second ago");
        assert_eq!(app.recovery.update(&app.docs, at(3.1)).unwrap(), None, "nothing left to wait for");
        assert_eq!(copies(&app), ["one", "two, longer"]);

        // saved: gone on the very next frame
        app.docs[0].dirty = false;
        app.recovery.update(&app.docs, at(3.11)).unwrap();
        assert_eq!(copies(&app), ["two, longer"]);
        // closed with Don't Save
        app.close_doc(1, true);
        app.recovery.update(&app.docs, at(3.12)).unwrap();
        assert!(copies(&app).is_empty());
    }

    #[test]
    fn typing_without_a_pause_is_still_copied() {
        let t = Temp::new("typing");
        let mut app = t.app();
        edit(&mut app, None, "");
        let start = Instant::now();
        for s in 0..=LONGEST.as_secs() {
            assert!(copies(&app).is_empty(), "too soon, after {s} s");
            app.docs[0].text.push('x');
            app.recovery.update(&app.docs, start + Duration::from_secs(s)).unwrap();
        }
        assert_eq!(copies(&app), [app.docs[0].text.clone()]);
    }

    /// Commands such as Bold and Undo change the text without going through the editor.
    #[test]
    fn a_change_made_by_a_command_is_copied() {
        let t = Temp::new("command");
        let mut app = t.app();
        let ctx = egui::Context::default();
        edit(&mut app, None, "");
        app.recovery.copy(&app.docs[0], Instant::now()).unwrap();
        app.run(&ctx, crate::app::Cmd::InsertText("added".into()));
        let now = Instant::now();
        app.recovery.update(&app.docs, now).unwrap();
        app.recovery.update(&app.docs, now + QUIET).unwrap();
        assert_eq!(copies(&app), ["added"]);
    }

    #[test]
    fn copies_left_by_a_crash_are_found_but_not_those_of_a_running_window() {
        let t = Temp::new("crash");
        let mut first = t.app();
        edit(&mut first, None, "unsaved\r\nwords");
        first.recovery.copy(&first.docs[0], Instant::now()).unwrap();

        let mut second = t.app();
        second.offer_recovery();
        assert!(second.dialog.is_none(), "the first window is still running");
        assert_eq!(copies(&first), ["unsaved\r\nwords"], "and keeps its copy");

        // a crash: the lock goes with the program, the files stay
        drop(first);
        let found = second.recovery.find();
        assert_eq!(found.iter().map(|f| (f.meta.title.as_str(), f.text.as_str())).collect::<Vec<_>>(), [("Untitled", "unsaved\r\nwords")]);
        assert_eq!(found[0].on_disk, OnDisk::NeverSaved);
        // while this window is asking about it, a third one doesn't
        assert!(t.app().recovery.find().is_empty());

        second.recovery.forget(&found[0]);
        assert!(t.left().is_empty(), "{:?}", t.left());
    }

    #[test]
    fn a_clean_exit_leaves_nothing_and_an_unasked_one_keeps_the_text() {
        let t = Temp::new("exit");
        let mut app = t.app();
        edit(&mut app, None, "words");
        app.recovery.copy(&app.docs[0], Instant::now()).unwrap();
        app.recovery.finish(&app.docs, true).unwrap();
        assert!(t.left().is_empty(), "{:?}", t.left());

        // the window went away without the question being answered
        app.docs[0].text = "newer words".into();
        app.recovery.finish(&app.docs, false).unwrap();
        drop(app);
        assert_eq!(t.app().recovery.find()[0].text, "newer words");
    }

    #[test]
    fn copies_with_nothing_to_give_back_are_dropped_quietly() {
        let t = Temp::new("pointless");
        let file = t.0.join("notes.md");
        std::fs::write(&file, "one\r\ntwo\r\n").unwrap();
        let mut app = t.app();
        // the crash came just after the save, before the copy was deleted
        edit(&mut app, Some(&file), "one\ntwo\n");
        edit(&mut app, None, " \n");
        for d in &app.docs {
            app.recovery.copy(d, Instant::now()).unwrap();
        }
        drop(app);
        assert!(t.app().recovery.find().is_empty());
        assert!(t.left().is_empty(), "{:?}", t.left());
    }

    #[test]
    fn text_is_offered_even_when_its_details_are_damaged() {
        let t = Temp::new("damaged");
        t.crash_with(&["words"]);
        let dir = t.left().into_iter().find(|p| p.is_dir()).unwrap();
        for e in std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().path()) {
            if e.extension().unwrap() == "json" {
                std::fs::write(e, "{ \"path\": ").unwrap();
            }
        }
        std::fs::write(dir.join(".9.md.pyroxene-tmp"), "half a wri").unwrap();
        let found = t.app().recovery.find();
        assert_eq!(found.len(), 1);
        assert_eq!((found[0].text.as_str(), found[0].on_disk), ("words", OnDisk::NeverSaved));
    }

    /// Restoring gives the tab back unsaved, over the clean tab its file was reopened in, and the
    /// file on disk isn't touched. A file that changed since is asked about when saving.
    #[test]
    fn restored_text_is_unsaved_and_never_overwrites_a_newer_file() {
        let t = Temp::new("restore");
        let (same, changed) = (t.0.join("same.md"), t.0.join("changed.md"));
        std::fs::write(&same, "old\r\n").unwrap();
        std::fs::write(&changed, "old\n").unwrap();
        let mut app = t.app();
        edit(&mut app, Some(&same), "mine\n");
        edit(&mut app, Some(&changed), "mine\n");
        for d in &app.docs {
            app.recovery.copy(d, Instant::now()).unwrap();
        }
        drop(app);
        std::fs::write(&changed, "theirs, and longer\n").unwrap();

        let mut app = t.app();
        app.open_path(&same);
        app.open_path(&changed);
        for f in app.recovery.find() {
            assert_eq!(f.on_disk, if f.meta.path.as_ref() == Some(&same) { OnDisk::Same } else { OnDisk::Changed });
            app.restore_copy(&f);
        }
        assert_eq!(app.docs.len(), 2, "each went into its own tab");
        assert!(app.docs.iter().all(|d| d.dirty && d.text == "mine\n"));
        assert_eq!(std::fs::read_to_string(&same).unwrap(), "old\r\n");
        assert_eq!(copies(&app).len(), 2, "this run has its own copies already");
        assert!(app.recovery.left.is_empty(), "and the old ones are gone");

        assert!(app.save_doc(0, false));
        assert_eq!(std::fs::read_to_string(&same).unwrap(), "mine\r\n", "line endings are kept");
        assert!(!app.save_doc(1, false));
        assert!(matches!(app.dialog, Some(crate::app::Dialog::ChangedOnDisk(_))));
        assert_eq!(std::fs::read_to_string(&changed).unwrap(), "theirs, and longer\n");
    }

    #[test]
    fn restoring_beside_a_tab_with_its_own_changes_keeps_both() {
        let t = Temp::new("both");
        let file = t.0.join("notes.md");
        std::fs::write(&file, "old\n").unwrap();
        let mut app = t.app();
        edit(&mut app, Some(&file), "before the crash");
        app.recovery.copy(&app.docs[0], Instant::now()).unwrap();
        drop(app);
        let mut app = t.app();
        edit(&mut app, Some(&file), "after the crash");
        let found = app.recovery.find();
        app.restore_copy(&found[0]);
        assert_eq!(app.docs.iter().map(|d| d.text.as_str()).collect::<Vec<_>>(), ["after the crash", "before the crash"]);
    }

    /// If this run can't make its own copy, the old one must stay.
    #[test]
    fn the_old_copy_stays_when_a_new_one_cant_be_written() {
        let t = Temp::new("cant-write");
        t.crash_with(&["words"]);
        let mut app = t.app();
        let found = app.recovery.find();
        let blocked = t.0.join("a-file");
        std::fs::write(&blocked, "").unwrap();
        app.recovery.root = Some(blocked);
        app.restore_copy(&found[0]);
        assert_eq!(app.docs[0].text, "words");
        assert!(app.status_err);
        assert!(found[0].file.is_file());
    }

    #[test]
    fn times_are_told_in_words() {
        let now = SystemTime::now();
        let told = |s: u64| ago(now - Duration::from_secs(s), now);
        assert_eq!([told(5), told(60), told(59 * 60), told(3600), told(50 * 3600)],
            ["less than a minute ago", "1 minute ago", "59 minutes ago", "1 hour ago", "2 days ago"]);
        assert_eq!(ago(now + Duration::from_secs(90), now), "less than a minute ago", "the clock was set back");
    }

    /// The dialog's buttons, clicked where they're drawn. Discard deletes, so it takes two clicks.
    #[test]
    fn the_dialog_restores_and_discards() {
        let t = Temp::new("dialog");
        t.crash_with(&["only one"]);
        let ctx = egui::Context::default();
        crate::setup_fonts(&ctx);
        let mut app = t.app();
        app.offer_recovery();
        click(&mut app, &ctx, "Discard");
        assert!(app.dialog.is_some() && !t.left().is_empty(), "one click deletes nothing");
        click(&mut app, &ctx, "Delete for Good?");
        assert!(app.dialog.is_none() && app.docs.is_empty() && t.left().is_empty());

        t.crash_with(&["first", "second"]);
        app.offer_recovery();
        click(&mut app, &ctx, "Decide Later");
        assert!(app.dialog.is_none());
        drop(app);
        let mut app = t.app();
        app.offer_recovery();
        click(&mut app, &ctx, "Restore All");
        assert!(app.dialog.is_none());
        let mut texts: Vec<_> = app.docs.iter().map(|d| d.text.as_str()).collect();
        texts.sort();
        assert_eq!(texts, ["first", "second"]);
    }

    /// Clicks the button with this label in the open dialog.
    fn click(app: &mut App, ctx: &egui::Context, label: &str) {
        let mut frame = |events: Vec<egui::Event>| {
            let screen_rect = Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1200.0, 900.0)));
            ctx.run_ui(egui::RawInput { screen_rect, events, ..Default::default() }, |ui| app.dialogs(ui.ctx()))
        };
        // the window sizes itself on the first frame
        frame(vec![]);
        frame(vec![]);
        let at = frame(vec![]).shapes.iter().find_map(|c| match &c.shape {
            egui::Shape::Text(t) if t.galley.text() == label => Some(t.visual_bounding_rect().center()),
            _ => None,
        });
        let pos = at.unwrap_or_else(|| panic!("no {label:?} in the dialog"));
        let button = |pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        frame(vec![egui::Event::PointerMoved(pos)]);
        frame(vec![button(true)]);
        frame(vec![button(false)]);
    }
}
