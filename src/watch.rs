//! Notices changes made in the open folder by anything else: a script, a Git pull, another editor
//! (FEATURES.md V1.3). Backlinks (§4b) and search (§9b) are meant to listen to this same watcher.
//!
//! The work happens on a thread of its own. It drops what Git would ignore, waits for a burst of
//! changes to end, and then sends one `News::Changed`.
//!
//! Windows and macOS watch a whole folder tree at once, so there the ignored files are filtered out
//! as they are reported. Linux watches one folder at a time and allows each user only so many, so
//! there the ignored folders are never watched: a `target` or `.venv` can hold thousands.

use ignore::gitignore::{Gitignore, GitignoreBuilder};
use ignore::Match;
use notify::event::ModifyKind;
use notify::{Config, ErrorKind, Event, EventKind, EventKindMask, RecommendedWatcher, RecursiveMode, Watcher as _};
use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};

/// A burst of changes is over once this long passes without another.
const QUIET: Duration = Duration::from_millis(if cfg!(test) { 100 } else { 300 });
/// Changes that never stop (a log being written) are still reported this often.
const LONGEST: Duration = Duration::from_secs(2);
/// More folders than this aren't watched one by one: someone opened a whole home folder.
const MOST_FOLDERS: usize = 10_000;

/// Whether folders are watched one by one, as inotify needs, or as a whole tree.
const ONE_BY_ONE: bool = cfg!(any(target_os = "linux", target_os = "android"));

#[derive(Debug, PartialEq)]
pub enum News {
    /// Something in the folder changed. Also sent once when watching starts, because a change may
    /// have come just before.
    Changed,
    /// The folder can't be watched, or not any more, and why. Nothing comes after this.
    Stopped(String),
}

enum Msg {
    Event(notify::Result<Event>),
    Quit,
}

/// Watches one folder until it's dropped.
pub struct Watcher {
    pub folder: PathBuf,
    pub news: Receiver<News>,
    quit: Sender<Msg>,
}

impl Watcher {
    /// `wake` is called after each piece of news, from the watcher's thread.
    pub fn start(folder: PathBuf, wake: impl Fn() + Send + 'static) -> Self {
        Self::start_with(folder, ONE_BY_ONE, MOST_FOLDERS, wake)
    }

    fn start_with(folder: PathBuf, one_by_one: bool, most: usize, wake: impl Fn() + Send + 'static) -> Self {
        let (quit, inbox) = channel();
        let (out, news) = channel();
        let (events, dir) = (quit.clone(), folder.clone());
        std::thread::spawn(move || {
            let tell = |n: News| {
                let _ = out.send(n);
                wake();
            };
            if let Err(why) = run(&dir, one_by_one, most, events, &inbox, &tell) {
                tell(News::Stopped(why));
            }
        });
        Watcher { folder, news, quit }
    }
}

impl Drop for Watcher {
    fn drop(&mut self) {
        let _ = self.quit.send(Msg::Quit);
    }
}

fn run(folder: &Path, one_by_one: bool, most: usize, events: Sender<Msg>, inbox: &Receiver<Msg>, tell: &dyn Fn(News)) -> Result<(), String> {
    let config = Config::default().with_event_kinds(EventKindMask::CORE).with_follow_symlinks(false);
    let handler = move |e| {
        let _ = events.send(Msg::Event(e));
    };
    let mut watcher = RecommendedWatcher::new(handler, config).map_err(|e| in_words(&e))?;
    let mut rules = Rules::new(folder);
    let mut tree = one_by_one.then(|| Tree { watched: BTreeSet::new(), most });
    match &mut tree {
        Some(t) => t.add(folder, &mut rules, &mut watcher)?,
        None => watcher.watch(folder, RecursiveMode::Recursive).map_err(|e| in_words(&e))?,
    }
    tell(News::Changed);

    // when the first and the latest change not told about yet came
    let mut burst: Option<(Instant, Instant)> = None;
    loop {
        let msg = match burst {
            None => inbox.recv().map_err(|_| RecvTimeoutError::Disconnected),
            Some((first, last)) => {
                let until = (last + QUIET).min(first + LONGEST);
                // checked first, or changes that keep coming would always be read before the time is up
                match until.saturating_duration_since(Instant::now()) {
                    Duration::ZERO => Err(RecvTimeoutError::Timeout),
                    wait => inbox.recv_timeout(wait),
                }
            }
        };
        let event = match msg {
            Ok(Msg::Event(Ok(event))) => event,
            Ok(Msg::Event(Err(e))) => {
                tell(News::Changed);
                return Err(in_words(&e));
            }
            Ok(Msg::Quit) | Err(RecvTimeoutError::Disconnected) => return Ok(()),
            Err(RecvTimeoutError::Timeout) => {
                burst = None;
                tell(News::Changed);
                if !folder.is_dir() {
                    return Err("the folder isn't there any more".into());
                }
                continue;
            }
        };
        if !matters(&event, &mut rules) {
            continue;
        }
        let now = Instant::now();
        burst = Some((burst.map_or(now, |(first, _)| first), now));

        let new_rules = event.paths.iter().any(|p| p.file_name().is_some_and(|n| n == ".gitignore" || n == ".git"));
        if new_rules {
            rules = Rules::new(folder);
        }
        if let Some(t) = &mut tree {
            if new_rules || event.need_rescan() {
                t.drop_under(folder, &mut watcher);
                t.add(folder, &mut rules, &mut watcher)?;
            } else if names_changed(&event.kind) {
                // notify lets go of a folder that's moved or removed. Dropping each name keeps our
                // list in step, and then whatever folder is there now is watched afresh.
                for p in &event.paths {
                    t.drop_under(p, &mut watcher);
                }
                for p in event.paths.iter().filter(|p| is_folder(p)) {
                    t.add(p, &mut rules, &mut watcher)?;
                }
            }
        }
    }
}

/// Files or folders were added, removed or renamed, rather than written to.
fn names_changed(kind: &EventKind) -> bool {
    matches!(kind, EventKind::Create(_) | EventKind::Remove(_) | EventKind::Modify(ModifyKind::Name(_)))
}

/// Whether this event is about something the user would see.
fn matters(event: &Event, rules: &mut Rules) -> bool {
    if event.need_rescan() || event.paths.is_empty() {
        return true;
    }
    let names = names_changed(&event.kind);
    event.paths.iter().any(|p| {
        let dir = is_folder(p);
        if p.file_name().is_some_and(|n| n == ".git") && p.parent() == Some(&rules.folder) {
            // a repository was made or removed here. What goes on inside one doesn't count.
            return names;
        }
        // A folder "written to" is one with something new or gone inside, which is reported by itself.
        (names || !dir) && !rules.ignored(p, dir)
    })
}

/// A folder itself, not a link to one: links aren't followed, as in the folder browser.
fn is_folder(p: &Path) -> bool {
    std::fs::symlink_metadata(p).is_ok_and(|m| m.is_dir())
}

fn in_words(e: &notify::Error) -> String {
    match &e.kind {
        ErrorKind::MaxFilesWatch => "the system's limit on watched folders is reached".into(),
        ErrorKind::PathNotFound => "the folder isn't there".into(),
        ErrorKind::Io(e) => e.to_string(),
        _ => e.to_string(),
    }
}

/// The folders watched one by one.
struct Tree {
    watched: BTreeSet<PathBuf>,
    most: usize,
}

impl Tree {
    /// Watches `dir` and every folder in it that isn't ignored.
    fn add(&mut self, dir: &Path, rules: &mut Rules, watcher: &mut RecommendedWatcher) -> Result<(), String> {
        if dir != rules.folder && rules.ignored(dir, true) {
            return Ok(());
        }
        let mut todo = vec![dir.to_path_buf()];
        while let Some(d) = todo.pop() {
            if self.watched.len() >= self.most {
                return Err(format!("it has more than {} folders", self.most));
            }
            // before looking inside, so nothing that's made in between is missed
            match watcher.watch(&d, RecursiveMode::NonRecursive) {
                Ok(()) => {}
                Err(e) if d == rules.folder || matches!(e.kind, ErrorKind::MaxFilesWatch) => return Err(in_words(&e)),
                // gone again already, or not ours to read
                Err(_) => continue,
            }
            let Ok(entries) = std::fs::read_dir(&d) else { continue };
            let folders = entries.flatten().filter(|e| e.file_type().is_ok_and(|t| t.is_dir())).map(|e| e.path());
            todo.extend(folders.filter(|p| !rules.ignored(p, true)));
            self.watched.insert(d);
        }
        Ok(())
    }

    /// Stops watching `dir` and everything in it.
    fn drop_under(&mut self, dir: &Path, watcher: &mut RecommendedWatcher) {
        // paths sort by their parts, so what's in a folder comes right after it
        let gone: Vec<PathBuf> = self.watched.range(dir.to_path_buf()..).take_while(|p| p.starts_with(dir)).cloned().collect();
        for p in gone {
            let _ = watcher.unwatch(&p);
            self.watched.remove(&p);
        }
    }
}

/// What Git ignores in the open folder: the `.gitignore` files from the repository's top folder down,
/// `.git/info/exclude`, and the user's own ignore file. Without a repository, the `.gitignore` files in
/// the folder still count.
pub(crate) struct Rules {
    folder: PathBuf,
    /// Where the rules start: the repository's top folder, or `folder`.
    top: PathBuf,
    /// Each folder's own `.gitignore`, read when it's first needed.
    files: HashMap<PathBuf, Gitignore>,
    /// `.git/info/exclude`, then the user's own file. Asked in this order, after the `.gitignore` files.
    others: [Gitignore; 2],
}

impl Rules {
    pub(crate) fn new(folder: &Path) -> Self {
        let top = folder.ancestors().find(|d| d.join(".git").exists()).unwrap_or(folder).to_path_buf();
        let mut exclude = GitignoreBuilder::new(&top);
        exclude.add(top.join(".git").join("info").join("exclude"));
        let others = [exclude.build().unwrap_or_else(|_| Gitignore::empty()), GitignoreBuilder::new(&top).build_global().0];
        let mut rules = Rules { folder: folder.to_path_buf(), top, files: HashMap::new(), others };
        // someone who opens an ignored folder wants to see it, so then only its own rules count
        let ignored = folder.ancestors().take_while(|d| *d != rules.top).map(Path::to_path_buf).collect::<Vec<_>>();
        if ignored.iter().any(|d| rules.matches(d, true)) {
            rules.top = folder.to_path_buf();
            rules.files.clear();
            rules.others = [Gitignore::empty(), Gitignore::empty()];
        }
        rules
    }

    /// Whether Git would ignore `path`, by itself or because it's in a folder that's ignored.
    fn ignored(&mut self, path: &Path, is_dir: bool) -> bool {
        let Ok(rel) = path.strip_prefix(&self.folder) else { return false };
        let mut at = self.folder.clone();
        let mut parts = rel.components().peekable();
        while let Some(part) = parts.next() {
            at.push(part);
            if part.as_os_str() == ".git" || self.matches(&at, is_dir || parts.peek().is_some()) {
                return true;
            }
        }
        false
    }

    /// Whether a rule names `path` itself. The closest `.gitignore` with something to say decides.
    pub(crate) fn matches(&mut self, path: &Path, is_dir: bool) -> bool {
        let parents: Vec<&Path> = path.ancestors().skip(1).take_while(|d| d.starts_with(&self.top)).collect();
        for dir in parents {
            let file = self.files.entry(dir.to_path_buf()).or_insert_with(|| {
                let mut b = GitignoreBuilder::new(dir);
                b.add(dir.join(".gitignore"));
                b.build().unwrap_or_else(|_| Gitignore::empty())
            });
            match file.matched(path, is_dir) {
                Match::None => {}
                m => return m.is_ignore(),
            }
        }
        self.others.iter().map(|o| o.matched(path, is_dir)).find(|m| !m.is_none()).is_some_and(|m| m.is_ignore())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_util::{link_folder, unlink_folder};
    use std::fs;

    /// A folder for one test. Removed when dropped.
    struct Temp(PathBuf);

    impl Temp {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("pyroxene-watch-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).unwrap();
            Temp(dir)
        }
    }

    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    const LONG: Duration = Duration::from_secs(20);
    /// Long enough without news to say none is coming.
    const SILENCE: Duration = Duration::from_millis(500);

    /// A watcher that has started and has nothing more to say.
    fn started(folder: &Path, one_by_one: bool) -> Watcher {
        let w = Watcher::start_with(folder.to_path_buf(), one_by_one, MOST_FOLDERS, || {});
        assert_eq!(w.news.recv_timeout(LONG), Ok(News::Changed));
        settle(&w);
        w
    }

    /// Waits until no news has come for a while.
    fn settle(w: &Watcher) {
        while w.news.recv_timeout(SILENCE).is_ok() {}
    }

    /// Does something to the files, which the watcher must notice.
    fn noticed(w: &Watcher, what: &str, act: impl FnOnce()) {
        act();
        assert_eq!(w.news.recv_timeout(LONG), Ok(News::Changed), "{what}");
        settle(w);
    }

    /// Does something to the files, which the watcher must not report.
    fn unnoticed(w: &Watcher, what: &str, act: impl FnOnce()) {
        act();
        assert!(w.news.recv_timeout(SILENCE).is_err(), "{what}");
    }

    /// Runs a test with this system's way of watching, and on Linux with the others' way too.
    fn each_way(test: fn(bool)) {
        std::thread::scope(|s| {
            s.spawn(|| test(ONE_BY_ONE));
            if ONE_BY_ONE {
                s.spawn(|| test(false));
            }
        });
    }

    #[test]
    fn changes_are_noticed_in_new_and_moved_folders_too() {
        each_way(|way| {
            let t = Temp::new(&format!("changes-{way}"));
            let dir = &t.0;
            let w = started(dir, way);
            noticed(&w, "a new file", || fs::write(dir.join("a.md"), "one").unwrap());
            noticed(&w, "an edit", || fs::write(dir.join("a.md"), "one two").unwrap());
            noticed(&w, "a rename", || fs::rename(dir.join("a.md"), dir.join("b.md")).unwrap());
            noticed(&w, "a deletion", || fs::remove_file(dir.join("b.md")).unwrap());
            noticed(&w, "new folders", || fs::create_dir_all(dir.join("x/y")).unwrap());
            noticed(&w, "a file in a new folder", || fs::write(dir.join("x/y/c.md"), "").unwrap());
            noticed(&w, "a moved folder", || fs::rename(dir.join("x"), dir.join("z")).unwrap());
            noticed(&w, "a file in the moved folder", || fs::write(dir.join("z/y/d.md"), "").unwrap());
            noticed(&w, "a new folder with the old name", || fs::create_dir_all(dir.join("x/y")).unwrap());
            noticed(&w, "a file in that one", || fs::write(dir.join("x/y/e.md"), "").unwrap());
        });
    }

    /// Linux ties a watch to the folder, not its name, so it could go on after the folder has left.
    #[test]
    fn a_folder_moved_out_of_the_project_isnt_watched_any_more() {
        each_way(|way| {
            let t = Temp::new(&format!("moved-out-{way}"));
            let (dir, outside) = (t.0.join("project"), t.0.join("outside"));
            fs::create_dir_all(dir.join("notes/deep")).unwrap();
            let w = started(&dir, way);
            noticed(&w, "the folder going", || fs::rename(dir.join("notes"), &outside).unwrap());
            unnoticed(&w, "files in it afterwards", || {
                fs::write(outside.join("a.md"), "x").unwrap();
                fs::write(outside.join("deep/b.md"), "x").unwrap();
            });
        });
    }

    #[test]
    fn what_git_ignores_and_git_itself_are_not_reported() {
        each_way(|way| {
            let t = Temp::new(&format!("ignored-{way}"));
            let dir = &t.0;
            for d in [".git", "build/deep", "notes"] {
                fs::create_dir_all(dir.join(d)).unwrap();
            }
            fs::write(dir.join(".gitignore"), "build/\n*.log\n").unwrap();
            let w = started(dir, way);
            unnoticed(&w, "ignored and Git's own files", || {
                fs::write(dir.join("build/deep/out.bin"), "x").unwrap();
                fs::write(dir.join("build/new.bin"), "x").unwrap();
                fs::write(dir.join("notes/run.log"), "x").unwrap();
                fs::write(dir.join(".git/index"), "x").unwrap();
            });
            noticed(&w, "a file that isn't ignored", || fs::write(dir.join("notes/run.md"), "x").unwrap());
            // new rules count straight away
            noticed(&w, "the rules", || fs::write(dir.join(".gitignore"), "*.log\n").unwrap());
            noticed(&w, "a file that isn't ignored any more", || fs::write(dir.join("build/deep/out.bin"), "xy").unwrap());
        });
    }

    #[test]
    fn a_burst_is_reported_together_and_an_endless_one_still_is() {
        let t = Temp::new("burst");
        let w = started(&t.0, ONE_BY_ONE);
        for i in 0..200 {
            fs::write(t.0.join(format!("{i}.md")), "x").unwrap();
        }
        let mut told = 0;
        while w.news.recv_timeout(SILENCE).is_ok() {
            told += 1;
        }
        assert!((1..=5).contains(&told), "200 files were reported {told} times");

        // a log written to without a pause
        let start = Instant::now();
        while w.news.try_recv().is_err() {
            assert!(start.elapsed() < LONG, "never reported");
            fs::write(t.0.join("0.md"), format!("{:?}", start.elapsed())).unwrap();
            std::thread::sleep(Duration::from_millis(30));
        }
        assert!(start.elapsed() > QUIET, "it waited for a pause first");
    }

    #[test]
    fn a_folder_opened_through_a_link_is_watched() {
        let t = Temp::new("link");
        let (real, link) = (t.0.join("real"), t.0.join("link"));
        fs::create_dir_all(real.join("notes")).unwrap();
        fs::write(real.join(".gitignore"), "*.log\n").unwrap();
        if !link_folder(&real, &link) {
            return;
        }
        let w = started(&link, ONE_BY_ONE);
        noticed(&w, "a file", || fs::write(real.join("notes/a.md"), "x").unwrap());
        unnoticed(&w, "an ignored file", || fs::write(real.join("notes/a.log"), "x").unwrap());
        drop(w);
        unlink_folder(&link);
    }

    #[test]
    fn a_folder_that_cant_be_watched_says_why() {
        let t = Temp::new("stopped");
        let w = Watcher::start(t.0.join("nowhere"), || {});
        assert!(matches!(w.news.recv_timeout(LONG), Ok(News::Stopped(_))));

        for d in ["a", "b", "c"] {
            fs::create_dir(t.0.join(d)).unwrap();
        }
        if ONE_BY_ONE {
            let w = Watcher::start_with(t.0.clone(), true, 3, || {});
            assert_eq!(w.news.recv_timeout(LONG), Ok(News::Stopped("it has more than 3 folders".into())));
        }
    }

    #[test]
    #[cfg(target_os = "linux")]
    fn a_folder_that_goes_away_says_so() {
        let t = Temp::new("gone");
        let dir = t.0.join("project");
        fs::create_dir(&dir).unwrap();
        let w = started(&dir, true);
        fs::rename(&dir, t.0.join("elsewhere")).unwrap();
        assert_eq!(w.news.recv_timeout(LONG), Ok(News::Changed));
        assert!(matches!(w.news.recv_timeout(LONG), Ok(News::Stopped(_))));
    }

    #[test]
    fn dropping_the_watcher_ends_its_thread() {
        let t = Temp::new("drop");
        let (alive, ended) = channel::<()>();
        // the thread owns `alive` through its `wake`, so the channel closes when the thread ends
        let w = Watcher::start(t.0.clone(), move || drop(alive.clone()));
        assert_eq!(w.news.recv_timeout(LONG), Ok(News::Changed));
        drop(w);
        assert_eq!(ended.recv_timeout(LONG), Err(RecvTimeoutError::Disconnected));
    }

    /// The rules must agree with Git's own answer, `git check-ignore`.
    #[test]
    fn the_rules_agree_with_git() {
        if !crate::git::available() {
            return;
        }
        let t = Temp::new("rules");
        crate::git::init(&t.0).unwrap();
        let files = [
            "a.md", "a.log", "keep.log", "build/x.md", "notes/build/x.md", "notes/a.log", "notes/secret.md", "notes/draft.tmp",
            "notes/deep/draft.tmp", "notes/deep/keep.tmp", "only/top.txt", "notes/only/top.txt", "excluded.md", "notes/build.md",
        ];
        for f in files {
            fs::create_dir_all(t.0.join(f).parent().unwrap()).unwrap();
            fs::write(t.0.join(f), "x").unwrap();
        }
        fs::write(t.0.join(".gitignore"), "# rules\n*.log\n!keep.log\nbuild/\n/only\n").unwrap();
        fs::write(t.0.join("notes/.gitignore"), "secret.md\n*.tmp\n").unwrap();
        fs::write(t.0.join("notes/deep/.gitignore"), "!keep.tmp\n").unwrap();
        fs::write(t.0.join(".git/info/exclude"), "excluded.md\n").unwrap();
        let git = |f: &str| std::process::Command::new("git").arg("-C").arg(&t.0).args(["check-ignore", "-q", f]).status().unwrap().success();
        let answers: Vec<bool> = files.iter().map(|f| git(f)).collect();
        assert_eq!(answers.iter().filter(|a| **a).count(), 9, "the files don't test both answers: {answers:?}");
        // from the top, and with only a folder inside the repository open
        for open in ["", "notes"] {
            let folder = if open.is_empty() { t.0.clone() } else { t.0.join(open) };
            let mut rules = Rules::new(&folder);
            for (f, git) in files.iter().zip(&answers).filter(|(f, _)| f.starts_with(open)) {
                let path = f.split('/').fold(t.0.clone(), |p, part| p.join(part));
                assert_eq!(rules.ignored(&path, false), *git, "{f}, with {open:?} open");
            }
        }
        // an ignored folder that was opened on purpose isn't ignored any more
        assert!(!Rules::new(&t.0.join("build")).ignored(&t.0.join("build").join("x.md"), false));
    }
}
