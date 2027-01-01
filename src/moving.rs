//! Moving the notes a search found (FEATURES.md 15b): finding all of them, and which can go into a folder.
//! Nothing here moves a file. `app_dialogs.rs` asks, and `App::move_notes` in `app_search.rs` does it.

use crate::app_search::{count, unsearched};
use crate::search::{run, Job, Place};
use crate::switcher::walk;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, TryRecvError};
use std::sync::Arc;

/// The most folders offered for what's typed.
const MOST_FOLDERS: usize = 8;

/// A note that was found.
#[derive(Clone, Debug, PartialEq)]
pub struct Note {
    pub path: PathBuf,
    pub name: String,
    /// The folder it's in, from the open folder down
    pub folder: String,
    pub ticked: bool,
    /// Why it isn't ticked until someone does
    pub doubt: Option<&'static str>,
}

/// Why a note can't go into the folder that's chosen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Stays {
    /// It's in there already
    Here,
    /// The folder has a file with its name
    Taken,
    /// Another ticked note has the same name
    Twice,
}

/// What the thread found.
#[derive(Debug, Default)]
pub struct Gathered {
    pub notes: Vec<Note>,
    /// Every folder in the open one, from there down
    pub folders: Vec<String>,
    /// What isn't in the list, and why
    pub remarks: Vec<String>,
}

/// A move that's being asked about.
pub struct Moving {
    root: PathBuf,
    pub query: String,
    job: Option<Receiver<Gathered>>,
    stop: Arc<AtomicBool>,
    pub found: Gathered,
    /// The folder as it's typed
    pub into: String,
    /// The names in the folder that was looked in last, in lower case
    there: Option<(PathBuf, HashSet<String>)>,
}

impl Drop for Moving {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

/// Runs the search for every note it finds. The Search tab's own results stop at a number of rows.
fn gather(job: &Job, stop: &AtomicBool) -> Gathered {
    let mut out = Gathered::default();
    let results = run(job, stop);
    let mut elsewhere = 0;
    for f in &results.found {
        let Place::File(path) = &f.place else {
            elsewhere += 1;
            continue;
        };
        let doubt = if results.unsure.contains(&f.place) {
            Some("its front matter has a mistake in it")
        } else if crate::folder::is_typst(path) {
            Some("a Typst file, and paths in it aren't updated")
        } else {
            None
        };
        out.notes.push(Note { path: path.clone(), name: f.name.clone(), folder: f.folder.clone(), ticked: doubt.is_none(), doubt });
    }
    if elsewhere > 0 {
        out.remarks.push(format!("{} found that isn't one of this folder's notes", count(elsewhere, "open document")));
    }
    out.remarks.extend(unsearched(&results));
    if let Some(root) = &job.root {
        walk(root, (root.clone(), String::new()), job.hidden, stop, &mut |e| {
            if e.is_dir {
                out.folders.push(if e.folder.is_empty() { e.name.to_string() } else { format!("{}/{}", e.folder, e.name) });
            }
            true
        });
    }
    out.folders.sort_by_cached_key(|f| (f.matches('/').count(), f.to_lowercase()));
    out
}

impl Moving {
    fn new(root: PathBuf, query: String, job: Option<Receiver<Gathered>>, found: Gathered) -> Self {
        Moving { root, query, job, stop: Arc::new(AtomicBool::new(false)), found, into: String::new(), there: None }
    }

    /// Starts looking for the notes. `wake` is called from the thread when it's done.
    pub fn start(root: PathBuf, query: String, job: Job, wake: impl FnOnce() + Send + 'static) -> Self {
        let (out, found) = channel();
        let moving = Moving::new(root, query, Some(found), Gathered::default());
        let stopped = moving.stop.clone();
        std::thread::spawn(move || {
            let _ = out.send(gather(&job, &stopped));
            wake();
        });
        moving
    }

    /// Takes in what was found. True while it's still looking.
    pub fn busy(&mut self) -> bool {
        match self.job.as_ref().map(Receiver::try_recv) {
            Some(Ok(found)) => self.found = found,
            Some(Err(TryRecvError::Empty)) => return true,
            Some(Err(TryRecvError::Disconnected)) | None => {}
        }
        self.job = None;
        false
    }

    fn written(&self) -> String {
        self.into.trim().replace('\\', "/").trim_matches('/').to_lowercase()
    }

    /// The folder that's typed, if there is one. `/` is the open folder itself.
    pub fn target(&self) -> Option<PathBuf> {
        let written = self.written();
        if written.is_empty() {
            return (!self.into.trim().is_empty()).then(|| self.root.clone());
        }
        // on Linux "Oven" and "oven" can be two folders
        let exact = self.into.trim().replace('\\', "/");
        let same = |f: &&String| f.to_lowercase() == written;
        let folder = self.found.folders.iter().find(|f| **f == exact.trim_matches('/')).or(self.found.folders.iter().find(same))?;
        Some(folder.split('/').fold(self.root.clone(), |dir, part| dir.join(part)))
    }

    /// The folders with what's typed in their path, those whose own name starts with it first.
    pub fn choices(&self) -> Vec<String> {
        let written = self.written();
        let mut fit: Vec<_> = self.found.folders.iter().filter(|f| f.to_lowercase().contains(&written)).collect();
        fit.sort_by_key(|f| !f.rsplit('/').next().unwrap_or(f).to_lowercase().starts_with(&written));
        fit.into_iter().take(MOST_FOLDERS).cloned().collect()
    }

    /// For each note, why it can't go into the chosen folder. None if it can, or no folder is chosen yet. Upper
    /// and lower case are the same on every system, because a project is shared through Git.
    pub fn stays(&mut self) -> Vec<Option<Stays>> {
        let Some(dir) = self.target() else { return vec![None; self.found.notes.len()] };
        if self.there.as_ref().is_none_or(|(d, _)| *d != dir) {
            let names = std::fs::read_dir(&dir).into_iter().flatten().flatten().map(|e| e.file_name().to_string_lossy().to_lowercase());
            self.there = Some((dir.clone(), names.collect()));
        }
        let taken = self.there.as_ref().map(|(_, names)| names);
        let mut going = HashSet::new();
        let stays = |n: &Note| {
            let name = n.name.to_lowercase();
            if n.path.parent() == Some(&dir) {
                Some(Stays::Here)
            } else if taken.is_some_and(|t| t.contains(&name)) {
                Some(Stays::Taken)
            } else if going.contains(&name) {
                Some(Stays::Twice)
            } else {
                if n.ticked {
                    going.insert(name);
                }
                None
            }
        };
        self.found.notes.iter().map(stays).collect()
    }

    /// The notes that are ticked and can go.
    pub fn going(&self, stays: &[Option<Stays>]) -> Vec<PathBuf> {
        self.found.notes.iter().zip(stays).filter(|(n, s)| n.ticked && s.is_none()).map(|(n, _)| n.path.clone()).collect()
    }

    #[cfg(test)]
    pub fn example(root: &Path, notes: &[&str], folders: &[&str]) -> Self {
        let note = |path: &&str| {
            let (folder, name) = path.rsplit_once('/').unwrap_or(("", path));
            Note { path: path.split('/').fold(root.to_path_buf(), |d, p| d.join(p)), name: name.into(), folder: folder.into(), ticked: true, doubt: None }
        };
        let found = Gathered { notes: notes.iter().map(note).collect(), folders: folders.iter().map(|f| f.to_string()).collect(), remarks: Vec::new() };
        Moving::new(root.into(), "type:task".into(), None, found)
    }
}

/// Notes that were moved, so they can be moved back.
pub struct Moved {
    /// The folder that was open
    pub root: PathBuf,
    pub query: String,
    /// From where, to where
    pub files: Vec<(PathBuf, PathBuf)>,
}

impl Moved {
    /// A file or folder was renamed or moved since.
    pub fn follow(&mut self, new: impl Fn(&Path) -> Option<PathBuf>) {
        for p in self.files.iter_mut().flat_map(|(from, to)| [from, to]) {
            if let Some(n) = new(p) {
                *p = n;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::search::parse;

    fn folder(name: &str, files: &[(&str, &str)]) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("pyroxene-moving-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        for (f, text) in files {
            let f = dir.join(f);
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            std::fs::write(f, text).unwrap();
        }
        dir
    }

    fn all(dir: &Path, query: &str) -> Gathered {
        let job = Job { root: Some(dir.into()), hidden: false, query: parse(query).unwrap().unwrap(), tabs: Vec::new(), every: true };
        gather(&job, &AtomicBool::new(false))
    }

    /// The list in the sidebar stops at 500 rows, and a move that stopped there would do part of the work.
    #[test]
    fn every_note_is_found_however_many_there_are() {
        let names: Vec<String> = (0..620).map(|n| format!("Tasks/{n}.md")).collect();
        let files: Vec<(&str, &str)> = names.iter().map(|n| (n.as_str(), "oven\noven\noven\n")).collect();
        let dir = folder("many", &files);
        let found = all(&dir, "oven");
        assert_eq!((found.notes.len(), found.folders, found.remarks), (620, vec!["Tasks".to_string()], vec![]));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// `NOT` is true of a note whose fields can't be read, so it may be there for no reason.
    #[test]
    fn a_note_that_may_not_belong_isnt_ticked() {
        let dir = folder("doubt", &[("a.md", "---\nstatus: done\n---\n"), ("b.md", "---\nstatus: [open\n---\n"), ("c.md", "---\nstatus: open\n---\n"), ("d.typ", "x")]);
        let found = all(&dir, "WHERE NOT status = open");
        let notes: Vec<_> = found.notes.iter().map(|n| (n.name.as_str(), n.ticked, n.doubt.is_some())).collect();
        assert_eq!(notes, [("a.md", true, false), ("b.md", false, true), ("d.typ", false, true)]);
        assert_eq!(found.remarks.len(), 1, "{:?}", found.remarks);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn what_cant_go_into_a_folder_stays() {
        let dir = folder("stays", &[("Tasks/a.md", ""), ("Tasks/Closed/b.md", ""), ("Old/a.md", ""), ("Old/B.md", "")]);
        let mut m = Moving::example(&dir, &["Old/a.md", "Old/B.md", "Tasks/a.md", "Tasks/Closed/b.md"], &["Old", "Tasks", "Tasks/Closed"]);
        assert_eq!(m.stays(), [None; 4], "no folder is chosen yet");
        m.into = "tasks\\closed/".into();
        assert_eq!(m.target(), Some(dir.join("Tasks").join("Closed")));
        assert_eq!(m.stays(), [None, Some(Stays::Taken), Some(Stays::Twice), Some(Stays::Here)]);
        let stays = m.stays();
        assert_eq!(m.going(&stays), [dir.join("Old").join("a.md")]);
        // without the first one there's room for the other
        m.found.notes[0].ticked = false;
        let stays = m.stays();
        assert_eq!(m.going(&stays), [dir.join("Tasks").join("a.md")]);
        m.into = "/".into();
        assert_eq!(m.target(), Some(dir.clone()));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_folder_is_found_by_part_of_its_name() {
        let mut m = Moving::example(Path::new("/notes"), &[], &["Archive", "Enclosed", "Tasks", "Tasks/Closed"]);
        m.into = "clo".into();
        assert_eq!((m.target(), m.choices()), (None, vec!["Tasks/Closed".to_string(), "Enclosed".into()]));
        // never out of the open folder
        for out in ["..", "Tasks/..", "../other", "/etc", "C:\\"] {
            m.into = out.into();
            assert_eq!(m.target(), None, "{out}");
        }
    }
}
