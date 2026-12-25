//! The document preview's compiler (FEATURES.md 2d). One thread compiles and renders, so typing
//! never waits for Typst.
//!
//! The pane sends a [`Job`] whenever the text or the size it wants changes. When several are
//! waiting, only the newest is compiled: the older ones would be thrown away anyway. The thread
//! keeps one [`DocWorld`] per tab, so Typst reuses the work that a change didn't touch, and it
//! renders only the pages the pane doesn't already show.
//!
//! The files the last compile read from disk (the template, included files, figures) are watched:
//! when one changes, the last job is compiled again and answered under the same id, so the pane
//! takes it as if it had asked.

use super::packages::Server;
use super::world::{render, DocWorld, Problem};
use crate::app::DiskStamp;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::time::Duration;

/// How often, while no job comes, the files the last compile read are checked for changes.
const WATCH_EVERY: Duration = Duration::from_millis(700);

/// A compile the pane asks for.
#[derive(Clone)]
pub struct Job {
    /// Which request this is. The answer carries it back, so the pane can tell an old answer from
    /// the one it's waiting for.
    pub id: u64,
    /// The tab's `Doc::id`.
    pub doc: u64,
    /// The folder Typst reads from, and where the main file would be on disk (see [`DocWorld::new`]).
    pub root: PathBuf,
    pub main: PathBuf,
    pub fonts: Option<PathBuf>,
    pub text: String,
    /// Pixels to a point.
    pub scale: f32,
    /// The keys of the pages the pane already has as pictures. Those aren't rendered again.
    pub shown: Vec<u128>,
    /// Where to download the packages that aren't on this computer, when someone asked for that. Only
    /// for this compile: the next one doesn't download anything.
    pub download: Option<Server>,
}

/// A page as pixels: premultiplied RGBA, as `egui::ColorImage::from_rgba_premultiplied` takes it.
impl Job {
    /// Takes over a download from the job this one replaces: someone clicked for it, and only the text or
    /// the size has changed since.
    fn keep_download(&mut self, replaced: Option<Job>) {
        if self.download.is_none() {
            self.download = replaced.filter(|j| j.doc == self.doc).and_then(|j| j.download);
        }
    }
}

pub struct Image {
    pub width: usize,
    pub height: usize,
    pub rgba: Vec<u8>,
}

/// One page of a compiled document.
pub struct PageOut {
    /// Width and height, in points.
    pub size: (f32, f32),
    /// Names the page as drawn at this scale: the same key means the same pixels.
    pub key: u128,
    /// None when the pane already has this page (its key was in `Job::shown`).
    pub image: Option<Image>,
}

/// The answer to a [`Job`].
pub struct Done {
    pub id: u64,
    pub doc: u64,
    /// The pages, or why there are none.
    pub result: Result<Vec<PageOut>, Vec<Problem>>,
    pub warnings: Vec<Problem>,
    /// A package is missing, and downloading it could help.
    pub wants_download: bool,
}

enum Msg {
    Compile(Job),
    /// The tab closed: drop its world.
    Forget(u64),
}

/// The compiling thread. It stops when this is dropped.
pub struct Live {
    tx: Sender<Msg>,
    rx: Receiver<Done>,
}

impl Live {
    /// Starts the thread. `wake` is called after each answer, so the window draws it.
    pub fn start(wake: impl Fn() + Send + 'static) -> Self {
        let (tx, jobs) = channel::<Msg>();
        let (answers, rx) = channel::<Done>();
        std::thread::spawn(move || {
            let mut worlds: HashMap<u64, Slot> = HashMap::new();
            let mut watched: Option<Watched> = None;
            loop {
                let job = match jobs.recv_timeout(WATCH_EVERY) {
                    Ok(first) => {
                        // take everything waiting, and compile only the newest job
                        let mut newest = None;
                        for msg in std::iter::once(first).chain(jobs.try_iter()) {
                            match msg {
                                Msg::Compile(mut job) => {
                                    job.keep_download(newest.take());
                                    newest = Some(job);
                                }
                                Msg::Forget(doc) => {
                                    worlds.remove(&doc);
                                    newest = newest.filter(|j: &Job| j.doc != doc);
                                    watched = watched.filter(|w| w.job.doc != doc);
                                }
                            }
                        }
                        match newest {
                            Some(job) => job,
                            None => continue,
                        }
                    }
                    Err(RecvTimeoutError::Timeout) => match watched.take() {
                        Some(w) if w.changed() => w.job,
                        w => {
                            watched = w;
                            continue;
                        }
                    },
                    Err(RecvTimeoutError::Disconnected) => break,
                };
                let (done, read) = run(&mut worlds, &job);
                // the next compile counts on the pictures this answer leaves the pane with
                let shown = match &done.result {
                    Ok(pages) => pages.iter().map(|p| p.key).collect(),
                    Err(_) => job.shown.clone(),
                };
                watched = Some(Watched { job: Job { shown, download: None, ..job }, stamps: read.into_iter().map(|p| (DiskStamp::of(&p), p)).collect() });
                if answers.send(done).is_err() {
                    break;
                }
                wake();
            }
        });
        Live { tx, rx }
    }

    pub fn compile(&self, job: Job) {
        let _ = self.tx.send(Msg::Compile(job));
    }

    pub fn forget(&self, doc: u64) {
        let _ = self.tx.send(Msg::Forget(doc));
    }

    /// The next answer, if one has come.
    pub fn try_recv(&self) -> Option<Done> {
        self.rx.try_recv().ok()
    }
}

/// The last job, and the files it read from disk as they were then.
struct Watched {
    job: Job,
    stamps: Vec<(Option<DiskStamp>, PathBuf)>,
}

impl Watched {
    /// Whether a file the job read has changed, appeared or gone since.
    fn changed(&self) -> bool {
        self.stamps.iter().any(|(stamp, path)| DiskStamp::of(path) != *stamp)
    }
}

/// A tab's world, and the paths it was made for.
struct Slot {
    root: PathBuf,
    main: PathBuf,
    fonts: Option<PathBuf>,
    world: DocWorld,
}

/// Compiles a job. Also gives the files the compile read from disk.
fn run(worlds: &mut HashMap<u64, Slot>, job: &Job) -> (Done, Vec<PathBuf>) {
    let done = |result, warnings| Done { id: job.id, doc: job.doc, result, warnings, wants_download: false };
    let fits = |s: &Slot| s.root == job.root && s.main == job.main && s.fonts == job.fonts;
    // a tab saved under a new name, or moved, gets a new world
    if !worlds.get(&job.doc).is_some_and(fits) {
        match DocWorld::new(&job.root, &job.main, String::new(), job.fonts.as_deref()) {
            Ok(world) => {
                worlds.insert(job.doc, Slot { root: job.root.clone(), main: job.main.clone(), fonts: job.fonts.clone(), world });
            }
            Err(message) => {
                worlds.remove(&job.doc);
                return (done(Err(vec![Problem { message, file: None, line: None, hints: Vec::new() }]), Vec::new()), Vec::new());
            }
        }
    }
    let slot = worlds.get_mut(&job.doc).expect("made above");
    slot.world.set_text(job.text.clone());
    slot.world.download_from(job.download.clone());
    let result = slot.world.compile();
    let read = slot.world.read_from_disk();
    let done = match result {
        Ok(c) => {
            let shown: HashSet<u128> = job.shown.iter().copied().collect();
            let pages = c
                .document
                .pages()
                .iter()
                .map(|page| {
                    let key = typst::utils::hash128(&(page, job.scale.to_bits()));
                    let image = (!shown.contains(&key)).then(|| {
                        let (width, height, rgba) = render(page, job.scale);
                        Image { width, height, rgba }
                    });
                    let size = page.frame.size();
                    PageOut { size: (size.x.to_pt() as f32, size.y.to_pt() as f32), key, image }
                })
                .collect();
            done(Ok(pages), c.warnings)
        }
        Err(problems) => {
            let wants_download = slot.world.wants_download(&problems);
            Done { wants_download, ..done(Err(problems), Vec::new()) }
        }
    };
    (done, read)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::publish::export::tests::temp_folder;
    use std::time::Duration;

    fn job(id: u64, dir: &std::path::Path, text: &str, shown: Vec<u128>) -> Job {
        Job { id, doc: 1, root: dir.into(), main: dir.join("main.typ"), fonts: None, text: text.into(), scale: 0.5, shown, download: None }
    }

    /// A click on Download counts even when the next edit's job replaces it, but not for another tab.
    #[test]
    fn a_download_survives_a_newer_job() {
        let dir = std::env::temp_dir();
        let shelf = std::sync::Arc::default();
        let clicked = Job { download: Some(crate::publish::packages::tests::server(&shelf, &dir)), ..job(1, &dir, "", Vec::new()) };
        let mut newer = job(2, &dir, "a", Vec::new());
        newer.keep_download(Some(clicked.clone()));
        assert!(newer.download.is_some());
        let mut other = Job { doc: 2, ..job(3, &dir, "b", Vec::new()) };
        other.keep_download(Some(clicked));
        assert!(other.download.is_none());
    }

    fn answer(live: &Live) -> Done {
        live.rx.recv_timeout(Duration::from_secs(60)).expect("an answer")
    }

    fn pages(d: Done) -> Vec<PageOut> {
        match d.result {
            Ok(p) => p,
            Err(e) => panic!("{e:?}"),
        }
    }

    const TWO_PAGES: &str = "#set page(width: 100pt, height: 80pt)\nOne\n#pagebreak()\nTwo";

    #[test]
    fn pages_already_shown_arent_rendered_again() {
        let dir = temp_folder("live-shown").canonicalize().unwrap();
        let live = Live::start(|| {});
        live.compile(job(1, &dir, TWO_PAGES, Vec::new()));
        let first = pages(answer(&live));
        assert_eq!(first.len(), 2);
        assert!(first.iter().all(|p| p.image.is_some()), "nothing shown yet: every page is rendered");
        assert_eq!(first[0].size, (100.0, 80.0));
        let img = first[0].image.as_ref().unwrap();
        assert_eq!((img.width, img.height, img.rgba.len()), (50, 40, 50 * 40 * 4), "half a pixel to the point");

        // change only the second page: the first comes back without pixels
        let keys: Vec<u128> = first.iter().map(|p| p.key).collect();
        live.compile(job(2, &dir, &TWO_PAGES.replace("Two", "Changed"), keys.clone()));
        let second = pages(answer(&live));
        assert_eq!(second[0].key, keys[0]);
        assert!(second[0].image.is_none(), "the unchanged page isn't rendered again");
        assert_ne!(second[1].key, keys[1]);
        assert!(second[1].image.is_some(), "the changed page is");

        // the same pages at another scale are new pictures
        let mut bigger = job(3, &dir, TWO_PAGES, keys.clone());
        bigger.scale = 1.0;
        live.compile(bigger);
        assert!(pages(answer(&live)).iter().all(|p| p.image.is_some() && !keys.contains(&p.key)));
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Jobs that pile up while one compiles are dropped, all but the newest.
    #[test]
    fn only_the_newest_waiting_job_is_compiled() {
        let dir = temp_folder("live-newest").canonicalize().unwrap();
        let live = Live::start(|| {});
        // a slow first job, so the others queue up behind it
        live.compile(job(1, &dir, "#for i in range(400) [Line #i #parbreak()]", Vec::new()));
        for id in 2..=5 {
            live.compile(job(id, &dir, &format!("Job {id}"), Vec::new()));
        }
        // the thread may pick up the first job alone, or find all five waiting
        let mut ids = vec![answer(&live).id];
        while let Ok(d) = live.rx.recv_timeout(Duration::from_secs(5)) {
            ids.push(d.id);
        }
        assert_eq!(ids.last(), Some(&5), "the newest job is always answered");
        assert!(ids.len() < 5, "waiting jobs were skipped: {ids:?}");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn errors_come_back_instead_of_pages() {
        let dir = temp_folder("live-errors").canonicalize().unwrap();
        let live = Live::start(|| {});
        live.compile(job(1, &dir, "#let x = (", Vec::new()));
        let d = answer(&live);
        let e = d.result.err().expect("an error");
        assert_eq!(e[0].line, Some(1));
        // a main file outside the root is an error too, not a panic on the thread
        let mut outside = job(2, &dir, "Text", Vec::new());
        outside.main = std::env::temp_dir().canonicalize().unwrap().join("elsewhere.typ");
        live.compile(outside);
        assert!(answer(&live).result.err().unwrap()[0].message.contains("isn't inside"));
        // and the thread still works afterwards
        live.compile(job(3, &dir, "Text", Vec::new()));
        assert_eq!(pages(answer(&live)).len(), 1);
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Changing a file the document reads brings new pages, answered under the last job's id,
    /// without the pane asking. Only the page that changed is drawn again.
    #[test]
    fn a_changed_file_on_disk_is_compiled_again() {
        let dir = temp_folder("live-watch").canonicalize().unwrap();
        std::fs::write(dir.join("part.typ"), "Part").unwrap();
        let live = Live::start(|| {});
        live.compile(job(7, &dir, &format!("{TWO_PAGES}\n#include \"part.typ\""), Vec::new()));
        let first = pages(answer(&live));
        assert!(live.rx.recv_timeout(WATCH_EVERY * 3).is_err(), "nothing changed, so nothing more comes");

        std::fs::write(dir.join("part.typ"), "Part, changed").unwrap();
        let d = answer(&live);
        assert_eq!(d.id, 7, "answered as the last job");
        let second = pages(d);
        assert_eq!(second[0].key, first[0].key);
        assert!(second[0].image.is_none(), "the first page is the same, and isn't drawn again");
        assert!(second[1].image.is_some(), "the page with the included file is");
        let _ = std::fs::remove_dir_all(dir);
    }

    /// A missing figure stops the compile; adding it brings the pages.
    #[test]
    fn adding_a_missing_file_is_noticed() {
        let dir = temp_folder("live-missing").canonicalize().unwrap();
        let live = Live::start(|| {});
        live.compile(job(1, &dir, "#include \"later.typ\"", Vec::new()));
        assert!(answer(&live).result.is_err());
        std::fs::write(dir.join("later.typ"), "Here now").unwrap();
        assert_eq!(pages(answer(&live)).len(), 1);
        let _ = std::fs::remove_dir_all(dir);
    }

    /// A closed tab's files aren't watched any more.
    #[test]
    fn a_forgotten_tab_isnt_watched() {
        let dir = temp_folder("live-forget").canonicalize().unwrap();
        std::fs::write(dir.join("part.typ"), "Part").unwrap();
        let live = Live::start(|| {});
        live.compile(job(1, &dir, "#include \"part.typ\"", Vec::new()));
        let _ = answer(&live);
        live.forget(1);
        std::thread::sleep(WATCH_EVERY);
        std::fs::write(dir.join("part.typ"), "Part, changed").unwrap();
        assert!(live.rx.recv_timeout(WATCH_EVERY * 3).is_err());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn each_answer_wakes_the_window() {
        let dir = temp_folder("live-wake").canonicalize().unwrap();
        let (tx, woken) = channel();
        let live = Live::start(move || {
            let _ = tx.send(());
        });
        live.compile(job(1, &dir, "Text", Vec::new()));
        let _ = answer(&live);
        assert!(woken.recv_timeout(Duration::from_secs(5)).is_ok());
        let _ = std::fs::remove_dir_all(dir);
    }
}
