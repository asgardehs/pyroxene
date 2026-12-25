//! Built-in Git support, using the git program installed on the computer.
//! What's here is what notes need: seeing what changed, committing, pushing and pulling, undoing
//! a file's changes, and making, cloning and connecting a repository.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc::{channel, Receiver};

fn git(dir: &Path, args: &[&str]) -> Result<String, String> {
    let mut cmd = Command::new("git");
    // --literal-pathspecs: a path Pyroxene passes is a file's name, never a pattern. Without it a
    // note named `a[b].md` would also match `ab.md`, and Undo Changes would throw away its changes.
    cmd.arg("-C").arg(dir).arg("--literal-pathspecs").args(args);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // no console window
    }
    match cmd.output() {
        Ok(o) if o.status.success() => Ok(String::from_utf8_lossy(&o.stdout).to_string()),
        Ok(o) => {
            let err = String::from_utf8_lossy(&o.stderr).trim().to_string();
            let out = String::from_utf8_lossy(&o.stdout).trim().to_string();
            Err(if err.is_empty() { out } else { err })
        }
        Err(e) => Err(format!("Git couldn't be started: {e}. It's at https://git-scm.com if it isn't installed")),
    }
}

#[allow(dead_code)]
pub fn available() -> bool {
    git(Path::new("."), &["--version"]).is_ok()
}

/// The repository root holding `path` (a file or folder), if any, in the same form as `path`.
///
/// Git's own answer (`--show-toplevel`) is the real path. When the folder was opened through a
/// symlink, a junction or a Windows 8.3 short name, that differs from the path the user opened, so
/// nothing found under it would match the folder browser's paths. Instead Git says where the folder
/// sits inside the repository (`--show-prefix`, like `notes/`), and that many parts are dropped
/// from the end of the folder's own path. `--show-toplevel` stays in the call so that it fails in
/// the same places as before, such as inside `.git`.
pub fn repo_root(path: &Path) -> Option<PathBuf> {
    let dir = if path.is_dir() { path } else { path.parent()? };
    let out = git(dir, &["rev-parse", "--show-toplevel", "--show-prefix"]).ok()?;
    let prefix = out.lines().nth(1).unwrap_or("");
    let mut root = dir.to_path_buf();
    for _ in prefix.split('/').filter(|part| !part.is_empty()) {
        if !root.pop() {
            return None;
        }
    }
    Some(root)
}

pub fn branch(root: &Path) -> Option<String> {
    git(root, &["rev-parse", "--abbrev-ref", "HEAD"]).ok().map(|s| s.trim().to_string())
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum FileState {
    Modified,
    Added,
    Untracked,
    Deleted,
    Renamed,
    Conflict,
}

impl FileState {
    pub fn letter(self) -> &'static str {
        match self {
            FileState::Modified => "M",
            FileState::Added => "A",
            FileState::Untracked => "U",
            FileState::Deleted => "D",
            FileState::Renamed => "R",
            FileState::Conflict => "!",
        }
    }
    pub fn describe(self) -> &'static str {
        match self {
            FileState::Modified => "modified",
            FileState::Added => "added",
            FileState::Untracked => "new, not tracked yet",
            FileState::Deleted => "deleted",
            FileState::Renamed => "renamed",
            FileState::Conflict => "merge conflict",
        }
    }
}

#[derive(Clone, Debug)]
pub struct Change {
    pub path: PathBuf,
    pub rel: String,
    pub state: FileState,
}

/// `git status` for the repository at `root`.
pub fn status(root: &Path) -> Result<Vec<Change>, String> {
    // Without --no-optional-locks, status takes the repository's lock to update its index, and a Git
    // command running somewhere else at that moment can fail. This one runs whenever a file changes.
    let out = git(root, &["--no-optional-locks", "status", "--porcelain=v1", "-z", "--untracked-files=all"])?;
    let mut v = Vec::new();
    let mut parts = out.split('\0');
    while let Some(entry) = parts.next() {
        let (Some(code), Some(rel)) = (entry.get(..2), entry.get(3..)) else { continue };
        let rel = rel.to_string();
        // a renamed or copied file's old name comes next, whichever of the two letters says so
        if code.contains(['R', 'C']) {
            parts.next();
        }
        let state = match code {
            "??" => FileState::Untracked,
            c if c.contains('U') || c == "AA" || c == "DD" => FileState::Conflict,
            c if c.contains('R') => FileState::Renamed,
            c if c.contains('D') => FileState::Deleted,
            c if c.starts_with('A') || c.contains('C') => FileState::Added,
            _ => FileState::Modified,
        };
        v.push(Change { path: root.join(&rel), rel, state });
    }
    Ok(v)
}

/// Cached status for the folder browser: file path → state.
#[derive(Default)]
pub struct StatusCache {
    pub root: Option<PathBuf>,
    pub branch: Option<String>,
    pub files: HashMap<PathBuf, FileState>,
    pub for_folder: Option<PathBuf>,
}

impl StatusCache {
    pub fn refresh(&mut self, folder: Option<&Path>) {
        self.files.clear();
        self.for_folder = folder.map(|p| p.to_path_buf());
        self.root = folder.and_then(repo_root);
        self.branch = self.root.as_deref().and_then(branch);
        if let Some(root) = &self.root {
            if let Ok(list) = status(root) {
                for c in list {
                    self.files.insert(normalize(&c.path), c.state);
                }
            }
        }
    }

    pub fn state_of(&self, p: &Path) -> Option<FileState> {
        self.files.get(&normalize(p)).copied()
    }

    /// True when any changed file lies under this folder.
    pub fn folder_changed(&self, dir: &Path) -> bool {
        let d = normalize(dir);
        self.files.keys().any(|k| k.starts_with(&d))
    }
}

/// A form of `p` for comparing it with other paths to the same file. Windows and macOS ignore
/// case by default, so there it's lowercased (and on Windows `\` becomes `/`). On Linux
/// `Notes.md` and `notes.md` are two different files and `\` is an ordinary character in a
/// name, so the path is kept as it is.
pub fn normalize(p: &Path) -> PathBuf {
    normalize_with(p, cfg!(windows), cfg!(any(windows, target_os = "macos")))
}

fn normalize_with(p: &Path, backslash_is_separator: bool, ignore_case: bool) -> PathBuf {
    if !backslash_is_separator && !ignore_case {
        return p.to_path_buf();
    }
    let mut s = p.to_string_lossy().into_owned();
    if backslash_is_separator {
        s = s.replace('\\', "/");
    }
    if ignore_case {
        s = s.to_lowercase();
    }
    PathBuf::from(s)
}

/// Text of a file as of the last commit, and the diff of the working copy against it.
pub fn diff(root: &Path, file: &Path) -> Result<String, String> {
    let rel = file.strip_prefix(root).map_err(|_| "This file is outside the repository".to_string())?;
    // Git wants `/` between folders. Only on Windows is `\` a separator; elsewhere it can be part
    // of a file name, so it's passed on as it is.
    let mut rel = rel.to_string_lossy().into_owned();
    if cfg!(windows) {
        rel = rel.replace('\\', "/");
    }
    let tracked = git(root, &["ls-files", "--error-unmatch", &rel]).is_ok();
    if !tracked {
        return Err("This file hasn't been committed yet".into());
    }
    let d = git(root, &["diff", "HEAD", "--", &rel])?;
    Ok(if d.trim().is_empty() { "Nothing has changed since the last commit.".into() } else { d })
}

pub fn undo_changes(root: &Path, rel: &str, state: FileState) -> Result<String, String> {
    if state == FileState::Untracked {
        return Err("This file hasn't been committed yet, so there's no older version to go back to".into());
    }
    git(root, &["restore", "--staged", "--worktree", "--source=HEAD", "--", rel]).map(|_| format!("{rel} is back to the last commit"))
}

pub fn init(dir: &Path) -> Result<String, String> {
    if dir.join(".git").exists() {
        return Err("There's a repository in this folder already".into());
    }
    git(dir, &["init"]).map(|_| format!("Made a repository in {}", dir.display()))
}

pub fn new_branch(root: &Path, name: &str) -> Result<String, String> {
    git(root, &["checkout", "-b", name.trim()]).map(|_| format!("Now on the new branch {}", name.trim()))
}

pub fn add_remote(root: &Path, url: &str) -> Result<String, String> {
    git(root, &["remote", "add", "origin", url.trim()]).map(|_| format!("Connected to {}", url.trim()))
}

/// Work that may take a while (network); runs on a background thread.
pub enum Job {
    Commit { root: PathBuf, files: Vec<String>, message: String, push: bool },
    Pull { root: PathBuf },
    Push { root: PathBuf },
    Clone { url: String, into: PathBuf },
}

pub fn spawn(job: Job) -> Receiver<Result<String, String>> {
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        let r = run_job(job);
        let _ = tx.send(r);
    });
    rx
}

fn run_job(job: Job) -> Result<String, String> {
    match job {
        Job::Commit { root, files, message, push } => {
            if message.trim().is_empty() {
                return Err("Write a commit message first".into());
            }
            if files.is_empty() {
                return Err("Tick the files to commit first".into());
            }
            let mut args = vec!["add", "-A", "--"];
            args.extend(files.iter().map(|s| s.as_str()));
            git(&root, &args).map_err(|e| format!("Couldn't add the files to the commit: {e}"))?;
            let mut cargs = vec!["commit", "-m", message.as_str(), "--"];
            cargs.extend(files.iter().map(|s| s.as_str()));
            git(&root, &cargs).map_err(|e| {
                if e.contains("user.email") || e.contains("user.name") || e.contains("identity") {
                    "Git needs your name and email before the first commit".to_string()
                } else {
                    format!("The commit failed: {e}")
                }
            })?;
            if push {
                git(&root, &["push", "origin", "HEAD"]).map_err(|e| format!("Committed, but not pushed: {e}"))?;
                Ok("Committed and pushed".into())
            } else {
                Ok("Committed".into())
            }
        }
        Job::Pull { root } => git(&root, &["pull"]).map(|_| "Pulled the latest changes".into()).map_err(|e| format!("The pull failed: {e}")),
        Job::Push { root } => git(&root, &["push", "origin", "HEAD"]).map(|_| "Pushed".into()).map_err(|e| format!("The push failed: {e}")),
        Job::Clone { url, into } => {
            if url.trim().is_empty() {
                return Err("Enter the repository's address first".into());
            }
            let parent = into.parent().map(|p| p.to_path_buf()).unwrap_or_else(|| into.clone());
            let _ = std::fs::create_dir_all(&parent);
            let target = into.to_string_lossy().to_string();
            git(&parent, &["clone", url.trim(), &target]).map(|_| format!("Cloned into {}", into.display()))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_util::{link_folder, unlink_folder};

    #[test]
    fn status_in_a_new_repo() {
        if !available() {
            return;
        }
        let dir = std::env::temp_dir().join(format!("pyroxene-git-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        init(&dir).unwrap();
        std::fs::write(dir.join("a.md"), "# hi\n").unwrap();
        let st = status(&dir).unwrap();
        assert_eq!(st.len(), 1);
        assert_eq!(st[0].state, FileState::Untracked);
        let root = repo_root(&dir.join("a.md")).unwrap();
        assert_eq!(normalize(&root), normalize(&dir));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The badges refresh whenever a file changes, so asking for them must not take the repository's
    /// lock: a Git command running in a terminal at that moment would fail.
    #[test]
    fn asking_for_the_status_leaves_the_index_alone() {
        if !available() {
            return;
        }
        let dir = std::env::temp_dir().join(format!("pyroxene-git-locks-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        init(&dir).unwrap();
        let file = dir.join("a.md");
        std::fs::write(&file, "text\n").unwrap();
        git(&dir, &["add", "a.md"]).unwrap();
        // the same text with another time: status would note the new time in the index
        let earlier = std::time::SystemTime::now() - std::time::Duration::from_secs(3600);
        std::fs::File::options().write(true).open(&file).unwrap().set_modified(earlier).unwrap();
        let index = dir.join(".git").join("index");
        let before = std::fs::read(&index).unwrap();
        assert_eq!(status(&dir).unwrap().len(), 1);
        assert_eq!(std::fs::read(&index).unwrap(), before);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The case from TODO.md: a folder opened through a link still gets its badges and diffs.
    #[test]
    fn a_folder_opened_through_a_link_keeps_its_git_status() {
        if !available() {
            return;
        }
        let base = std::env::temp_dir().join(format!("pyroxene-git-link-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let real = base.join("real");
        std::fs::create_dir_all(real.join("notes")).unwrap();
        init(&real).unwrap();
        let who = ["-c", "user.name=Pyroxene", "-c", "user.email=test@example.invalid", "-c", "commit.gpgsign=false"];
        std::fs::write(real.join("notes").join("a.md"), "first\n").unwrap();
        git(&real, &["add", "."]).unwrap();
        git(&real, &[&who[..], &["commit", "-q", "-m", "first"]].concat()).unwrap();
        std::fs::write(real.join("notes").join("a.md"), "first\nsecond\n").unwrap();
        std::fs::write(real.join("notes").join("b.md"), "new\n").unwrap();
        let link = base.join("link");
        if !link_folder(&real, &link) {
            let _ = std::fs::remove_dir_all(&base);
            return;
        }
        let (a, b) = (link.join("notes").join("a.md"), link.join("notes").join("b.md"));

        // the root comes back the way it was reached, asked from the top or from a subfolder
        let roots = (repo_root(&link), repo_root(&a));
        let mut cache = StatusCache::default();
        cache.refresh(Some(&link));
        let states = (cache.state_of(&a), cache.state_of(&b), cache.folder_changed(&link.join("notes")));
        // Diff (and Undo Changes) cut the root off the file's path
        let diff = roots.1.as_deref().map(|root| diff(root, &a));

        // remove the link first, so nothing is deleted through it
        unlink_folder(&link);
        let _ = std::fs::remove_dir_all(&base);

        assert_eq!(roots, (Some(link.clone()), Some(link.clone())));
        assert_eq!(states, (Some(FileState::Modified), Some(FileState::Untracked), true));
        let diff = diff.unwrap().unwrap();
        assert!(diff.contains("+second"), "{diff}");
    }

    #[test]
    fn windows_paths_match_whatever_their_case_and_slashes() {
        let a = normalize_with(Path::new(r"C:\Notes\Todo.md"), true, true);
        assert_eq!(a, normalize_with(Path::new("c:/notes/todo.md"), true, true));
        assert_eq!(a.as_os_str(), "c:/notes/todo.md");
    }

    #[test]
    fn linux_paths_keep_their_case() {
        let upper = normalize_with(Path::new("/home/adam/Notes.md"), false, false);
        let lower = normalize_with(Path::new("/home/adam/notes.md"), false, false);
        assert_ne!(upper, lower);
        assert_eq!(upper, PathBuf::from("/home/adam/Notes.md"));
    }

    #[test]
    fn linux_paths_keep_backslashes_in_names() {
        // On Linux a backslash is an ordinary character in a file name, not a separator.
        // Compared as strings, because a Windows PathBuf would treat `\` and `/` as the same.
        let p = Path::new(r"/home/adam/a\b.md");
        assert_eq!(normalize_with(p, false, false).as_os_str(), r"/home/adam/a\b.md");
        assert_ne!(normalize_with(p, false, false).as_os_str(), "/home/adam/a/b.md");
    }

    /// Where `\` can be part of a file name (Linux, macOS), Diff must pass it to Git as it is,
    /// not as a folder separator. Windows can't make such a file, so the test isn't built there.
    #[cfg(not(windows))]
    #[test]
    fn diff_of_a_file_with_a_backslash_in_its_name() {
        if !available() {
            return;
        }
        let dir = std::env::temp_dir().join(format!("pyroxene-git-backslash-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        init(&dir).unwrap();
        let file = dir.join(r"a\b.md");
        let who = ["-c", "user.name=Pyroxene", "-c", "user.email=test@example.invalid", "-c", "commit.gpgsign=false"];
        std::fs::write(&file, "first\n").unwrap();
        git(&dir, &["add", "."]).unwrap();
        git(&dir, &[&who[..], &["commit", "-q", "-m", "first"]].concat()).unwrap();
        std::fs::write(&file, "first\nsecond\n").unwrap();

        let d = diff(&dir, &file);
        let _ = std::fs::remove_dir_all(&dir);
        let d = d.unwrap();
        assert!(d.contains("+second"), "{d}");
    }

    /// A file name is a name, not a pattern: Git would read `a[b].md` as one that matches
    /// `ab.md` too. Diff, Undo Changes and Commit on `a[b].md` must leave the changed `ab.md`
    /// alone. (`[` and `]` are allowed in names on every system, unlike `*`.)
    #[test]
    fn a_file_name_is_never_read_as_a_pattern() {
        if !available() {
            return;
        }
        let dir = std::env::temp_dir().join(format!("pyroxene-git-literal-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        init(&dir).unwrap();
        // run_job's commit can't be given `-c` settings, so the repository gets its own name and
        // email (a test machine may have none) and doesn't sign
        for (key, value) in [("user.name", "Pyroxene"), ("user.email", "test@example.invalid"), ("commit.gpgsign", "false")] {
            git(&dir, &["config", key, value]).unwrap();
        }
        let (named, other) = (dir.join("a[b].md"), dir.join("ab.md"));
        std::fs::write(&named, "first\n").unwrap();
        std::fs::write(&other, "first\n").unwrap();
        git(&dir, &["add", "."]).unwrap();
        git(&dir, &["commit", "-q", "-m", "first"]).unwrap();
        std::fs::write(&named, "first\nchanged\n").unwrap();
        std::fs::write(&other, "first\nother\n").unwrap();

        let d = diff(&dir, &named);
        let undone = undo_changes(&dir, "a[b].md", FileState::Modified);
        let other_after_undo = std::fs::read_to_string(&other).unwrap();

        // commit only `a[b].md` (changed again): `ab.md` must stay uncommitted
        std::fs::write(&named, "first\nagain\n").unwrap();
        let commit = Job::Commit {
            root: dir.clone(),
            files: vec!["a[b].md".into()],
            message: "only a[b].md".into(),
            push: false,
        };
        let committed = run_job(commit);
        let in_commit = git(&dir, &["show", "--name-only", "--format=", "HEAD"]);
        let _ = std::fs::remove_dir_all(&dir);

        let d = d.unwrap();
        assert!(d.contains("+changed"), "{d}");
        assert!(!d.contains("ab.md"), "{d}");
        undone.unwrap();
        assert_eq!(other_after_undo, "first\nother\n");
        committed.unwrap();
        assert_eq!(in_commit.unwrap().trim(), "a[b].md");
    }

    #[test]
    fn macos_paths_ignore_case_but_keep_backslashes() {
        let a = normalize_with(Path::new(r"/Users/adam/Notes/a\b.md"), false, true);
        assert_eq!(a.as_os_str(), r"/users/adam/notes/a\b.md");
    }

    /// A repository in a temporary folder with these files committed, and a way to run Git in it.
    fn repo(name: &str, files: &[(&str, &str)]) -> (PathBuf, impl Fn(&[&str]) -> Result<String, String>) {
        let dir = std::env::temp_dir().join(format!("pyroxene-git-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        init(&dir).unwrap();
        let at = dir.clone();
        // the user's own settings may sign commits, change line endings, or look for renames differently
        let run = move |args: &[&str]| git(&at, args);
        for (key, value) in [
            ("user.name", "Pyroxene"), ("user.email", "test@example.invalid"), ("commit.gpgsign", "false"), ("core.autocrlf", "false"), ("status.renames", "true"),
        ] {
            run(&["config", key, value]).unwrap();
        }
        for (file, text) in files {
            std::fs::write(dir.join(file), text).unwrap();
        }
        run(&["add", "-A"]).unwrap();
        run(&["commit", "-q", "-m", "first"]).unwrap();
        (dir, run)
    }

    /// The files `status` lists, by name.
    fn states(dir: &Path) -> Vec<(String, FileState)> {
        let mut out: Vec<_> = status(dir).unwrap().into_iter().map(|c| (c.rel, c.state)).collect();
        out.sort_by(|a, b| a.0.cmp(&b.0));
        out
    }

    /// Git gives a renamed or copied file's old name after the new one. It isn't a change of its own, and
    /// as one it would be cut in the middle of a character here.
    #[test]
    fn status_of_a_renamed_or_copied_file_is_one_change() {
        if !available() {
            return;
        }
        let text = "a line\n".repeat(30);
        let (dir, run) = repo("renamed", &[("日記.md", &text), ("b.md", "b\n")]);
        let state = |name: &str, state| (name.to_string(), state);
        std::fs::rename(dir.join("日記.md"), dir.join("a new.md")).unwrap();
        // not staged: Git only knows about the new file
        run(&["add", "-N", "a new.md"]).unwrap();
        assert_eq!(states(&dir), [state("a new.md", FileState::Renamed)]);
        run(&["add", "-A"]).unwrap();
        std::fs::write(dir.join("b.md"), "changed\n").unwrap();
        assert_eq!(states(&dir), [state("a new.md", FileState::Renamed), state("b.md", FileState::Modified)]);

        run(&["add", "-A"]).unwrap();
        run(&["commit", "-q", "-m", "second"]).unwrap();
        run(&["config", "status.renames", "copies"]).unwrap();
        std::fs::write(dir.join("copy.md"), &text).unwrap();
        std::fs::write(dir.join("a new.md"), format!("{text}more\n")).unwrap();
        run(&["add", "-A"]).unwrap();
        assert_eq!(states(&dir), [state("a new.md", FileState::Modified), state("copy.md", FileState::Added)]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A merge conflict, whether both sides changed the file, both added it, or one deleted it.
    #[test]
    fn status_shows_merge_conflicts() {
        if !available() {
            return;
        }
        let (dir, run) = repo("conflict", &[("a.md", "one\n"), ("gone.md", "one\n"), ("same.md", "one\n")]);
        let commit = |message: &str| {
            run(&["add", "-A"]).unwrap();
            run(&["commit", "-q", "-m", message]).unwrap();
        };
        run(&["checkout", "-q", "-b", "other"]).unwrap();
        std::fs::write(dir.join("a.md"), "theirs\n").unwrap();
        std::fs::write(dir.join("both.md"), "theirs\n").unwrap();
        std::fs::write(dir.join("fine.md"), "theirs\n").unwrap();
        std::fs::remove_file(dir.join("gone.md")).unwrap();
        commit("theirs");
        run(&["checkout", "-q", "-"]).unwrap();
        std::fs::write(dir.join("a.md"), "ours\n").unwrap();
        std::fs::write(dir.join("both.md"), "ours\n").unwrap();
        std::fs::write(dir.join("gone.md"), "ours\n").unwrap();
        commit("ours");
        assert!(run(&["merge", "other"]).is_err(), "the merge stops at the conflicts");
        let want = [("a.md", FileState::Conflict), ("both.md", FileState::Conflict), ("fine.md", FileState::Added), ("gone.md", FileState::Conflict)];
        assert_eq!(states(&dir), want.map(|(name, state)| (name.to_string(), state)));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// On a file system where `Notes.md` and `notes.md` are different files (Linux), the
    /// status badges must keep them apart. Skips itself where case is ignored.
    #[test]
    fn status_keeps_files_that_differ_only_in_case_apart() {
        if !available() {
            return;
        }
        let dir = std::env::temp_dir().join(format!("pyroxene-git-case-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("notes.md"), "one\n").unwrap();
        std::fs::write(dir.join("Notes.md"), "two\n").unwrap();
        let case_sensitive = std::fs::read_dir(&dir).unwrap().count() == 2;
        if !case_sensitive {
            let _ = std::fs::remove_dir_all(&dir);
            return;
        }
        std::fs::remove_file(dir.join("Notes.md")).unwrap();
        init(&dir).unwrap();
        // commit.gpgsign=false: the user's own settings may sign commits, which needs a key
        let who = ["-c", "user.name=Pyroxene", "-c", "user.email=test@example.invalid", "-c", "commit.gpgsign=false"];
        git(&dir, &["add", "notes.md"]).unwrap();
        git(&dir, &[&who[..], &["commit", "-q", "-m", "first"]].concat()).unwrap();
        std::fs::write(dir.join("notes.md"), "one, changed\n").unwrap();
        std::fs::write(dir.join("Notes.md"), "two\n").unwrap();

        let mut cache = StatusCache::default();
        cache.refresh(Some(&dir));
        let states = (cache.state_of(&dir.join("notes.md")), cache.state_of(&dir.join("Notes.md")));
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(states, (Some(FileState::Modified), Some(FileState::Untracked)));
    }
}
