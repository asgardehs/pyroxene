//! The check for a new version (FEATURES.md V1.7). It's off until turned on in Settings, and then asks
//! GitHub once a day which release is the latest. The status bar says so if it's newer than this one.
//! Nothing is downloaded or installed.

use crate::settings::Settings;
use std::fmt;
use std::sync::mpsc::{channel, Receiver, TryRecvError};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

const RELEASES: &str = "https://github.com/asgardehs/pyroxene/releases";

/// Seconds from one check to the next, and after one that failed.
const DAY: u64 = 24 * 60 * 60;
const HOUR: u64 = 60 * 60;

/// A released version, `1.2.3`. Its tag is `v1.2.3`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version(u32, u32, u32);

impl Version {
    /// Reads `1.2.3` or `v1.2.3`. Anything else, such as `1.2.3-beta`, isn't a release.
    pub fn read(text: &str) -> Option<Self> {
        let mut parts = text.strip_prefix('v').unwrap_or(text).split('.').map(|p| {
            // parse would also take "+1"
            p.bytes().all(|b| b.is_ascii_digit()).then(|| p.parse().ok()).flatten()
        });
        let version = Version(parts.next()??, parts.next()??, parts.next()??);
        parts.next().is_none().then_some(version)
    }

    /// The version that's running.
    pub fn this() -> Option<Self> {
        Self::read(env!("CARGO_PKG_VERSION"))
    }

    /// Its page on GitHub.
    pub fn page(self) -> String {
        format!("{RELEASES}/tag/v{self}")
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{}.{}.{}", self.0, self.1, self.2)
    }
}

/// The latest release, None if there isn't one yet, or why it couldn't be found out.
type Answer = Result<Option<Version>, String>;
/// Finds out the latest release. Tests have their own.
pub type Ask = Arc<dyn Fn() -> Answer + Send + Sync>;

/// Asks GitHub. Its address for the latest release sends you on to that release's page, whose address
/// ends in the tag, so the answer is in the first reply and no page is read.
pub fn github() -> Ask {
    Arc::new(|| {
        let reply = crate::web::agent(0).get(format!("{RELEASES}/latest")).call().map_err(|e| e.to_string())?;
        let to = reply.headers().get("location").and_then(|l| l.to_str().ok()).unwrap_or_default();
        latest(to)
    })
}

/// The release in the address GitHub sends you on to. With no release yet, that's the list of them.
fn latest(to: &str) -> Answer {
    let unknown = || format!("GitHub's answer wasn't understood: {to:?}");
    match to.strip_prefix(RELEASES).ok_or_else(unknown)? {
        "" => Ok(None),
        rest => rest.strip_prefix("/tag/").and_then(Version::read).map(Some).ok_or_else(unknown),
    }
}

/// The time, in seconds since 1970.
pub fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// Asks once a day while the setting is on.
#[derive(Default)]
pub struct Check {
    /// None in tests and screenshot mode, which stay off the network
    pub ask: Option<Ask>,
    /// Where the answer to the question being asked comes
    answer: Option<Receiver<Answer>>,
    /// When the last question failed, and why
    failed: Option<(u64, String)>,
}

impl Check {
    /// Called every frame: asks when it's time, on a thread, and keeps the answer in the settings, so
    /// the next start knows it without asking.
    pub fn poll(&mut self, s: &mut Settings, now: u64, ctx: &egui::Context) {
        if !s.check_version {
            (self.answer, self.failed) = (None, None);
            return;
        }
        if let Some(answer) = &self.answer {
            let answer = match answer.try_recv() {
                Err(TryRecvError::Empty) => return,
                Err(TryRecvError::Disconnected) => Err("The check stopped".into()),
                Ok(answer) => answer,
            };
            self.answer = None;
            match answer {
                Ok(newest) => {
                    s.version_checked = now;
                    s.newest_version = newest.map(|v| v.to_string()).unwrap_or_default();
                    self.failed = None;
                }
                Err(why) => self.failed = Some((now, why)),
            }
            return;
        }
        // a time still to come means the clock was changed
        let waited = |since: u64, long: u64| since > now || now - since >= long;
        let due = waited(s.version_checked, DAY) && self.failed.as_ref().is_none_or(|(at, _)| waited(*at, HOUR));
        if let (true, Some(ask)) = (due, self.ask.clone()) {
            let (tx, rx) = channel();
            self.answer = Some(rx);
            let ctx = ctx.clone();
            std::thread::spawn(move || {
                let _ = tx.send(ask());
                ctx.request_repaint();
            });
        }
    }

    /// How it stands, for Settings, and the reason if it failed.
    pub fn says(&self, s: &Settings) -> (String, Option<&str>) {
        match &self.failed {
            _ if !s.check_version => (String::new(), None),
            _ if self.answer.is_some() => ("Checking...".into(), None),
            Some((_, why)) => ("GitHub couldn't be reached. The next try is in an hour.".into(), Some(why)),
            None => (newer(s).map_or("There's no newer version.".into(), |v| format!("Pyroxene {v} is out.")), None),
        }
    }
}

/// The latest release, if the check is on and it's newer than this version.
pub fn newer(s: &Settings) -> Option<Version> {
    Version::read(&s.newest_version).filter(|v| s.check_version && Version::this().is_some_and(|this| *v > this))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::sync::Mutex;

    /// Answers with these, the last first, and counts how often it's asked.
    pub(crate) fn answers(list: Vec<Answer>) -> (Ask, Arc<Mutex<usize>>) {
        let (list, asked) = (Mutex::new(list), Arc::new(Mutex::new(0)));
        let count = asked.clone();
        let ask = Arc::new(move || {
            *count.lock().unwrap() += 1;
            list.lock().unwrap().pop().unwrap_or(Err("asked too often".into()))
        });
        (ask, asked)
    }

    /// Polls until nothing is being asked.
    fn settle(c: &mut Check, s: &mut Settings, now: u64) {
        let start = std::time::Instant::now();
        loop {
            c.poll(s, now, &egui::Context::default());
            if c.answer.is_none() {
                return;
            }
            assert!(start.elapsed().as_secs() < 20, "no answer came");
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
    }

    fn on() -> Settings {
        Settings { check_version: true, ..Default::default() }
    }

    #[test]
    fn versions_are_compared_as_numbers() {
        let v = |t: &str| Version::read(t).unwrap();
        assert_eq!(v("v1.2.3"), v("1.2.3"));
        assert!(v("1.10.0") > v("1.9.9") && v("2.0.0") > v("1.99.99") && v("1.0.1") > v("1.0.0"));
        for not in ["", "v", "1.2", "1.2.3.4", "1.2.3-beta", "1.+2.3", "1..3", "nightly", "1.2.99999999999"] {
            assert_eq!(Version::read(not), None, "{not:?}");
        }
        assert_eq!(v("1.2.3").page(), "https://github.com/asgardehs/pyroxene/releases/tag/v1.2.3");
        // without it, nobody would hear of a newer one
        assert!(Version::this().is_some(), "this version isn't written as 1.2.3");
    }

    #[test]
    fn the_latest_release_is_in_the_address() {
        assert_eq!(latest("https://github.com/asgardehs/pyroxene/releases/tag/v1.4.0"), Ok(Version::read("1.4.0")));
        assert_eq!(latest("https://github.com/asgardehs/pyroxene/releases"), Ok(None));
        for odd in ["", "https://github.com/login", "https://github.com/asgardehs/pyroxene/releases/tag/nightly", "https://example.com/releases/tag/v9.0.0"] {
            assert!(latest(odd).is_err(), "{odd:?}");
        }
    }

    #[test]
    fn nothing_is_asked_until_its_turned_on() {
        let (ask, asked) = answers(vec![Ok(None)]);
        let mut c = Check { ask: Some(ask), ..Default::default() };
        let mut s = Settings::default();
        assert!(!s.check_version, "it's off to begin with");
        settle(&mut c, &mut s, 10 * DAY);
        assert_eq!((*asked.lock().unwrap(), c.says(&s)), (0, (String::new(), None)));
        s.check_version = true;
        settle(&mut c, &mut s, 10 * DAY);
        assert_eq!((*asked.lock().unwrap(), s.version_checked), (1, 10 * DAY));
        assert_eq!(c.says(&s).0, "There's no newer version.");
    }

    #[test]
    fn it_asks_once_a_day_and_an_hour_after_a_failure() {
        let v = |t| Ok(Version::read(t));
        let (ask, asked) = answers(vec![v("100.0.1"), v("100.0.0"), Err("offline".into())]);
        let mut c = Check { ask: Some(ask), ..Default::default() };
        let (mut s, start) = (on(), 10 * DAY);
        let at = |c: &mut Check, s: &mut Settings, now| {
            settle(c, s, now);
            *asked.lock().unwrap()
        };
        assert_eq!(at(&mut c, &mut s, start), 1);
        assert_eq!((c.says(&s).1, s.version_checked, newer(&s)), (Some("offline"), 0, None));
        assert_eq!(at(&mut c, &mut s, start + HOUR - 1), 1);
        assert_eq!(at(&mut c, &mut s, start + HOUR), 2);
        assert_eq!((c.says(&s), newer(&s)), (("Pyroxene 100.0.0 is out.".into(), None), Version::read("100.0.0")));
        assert_eq!(at(&mut c, &mut s, start + HOUR + DAY - 1), 2);
        // a new start knows what the last one found, and keeps to the same day
        let mut c = Check { ask: c.ask, ..Default::default() };
        assert_eq!(at(&mut c, &mut s, start + HOUR + DAY - 1), 2);
        assert_eq!(at(&mut c, &mut s, start + HOUR + DAY), 3);
        assert_eq!(newer(&s), Version::read("100.0.1"));
        // turned off, it isn't mentioned any more
        s.check_version = false;
        assert_eq!(newer(&s), None);
    }

    #[test]
    fn a_clock_set_back_doesnt_stop_the_checks() {
        let (ask, asked) = answers(vec![Ok(None)]);
        let mut c = Check { ask: Some(ask), ..Default::default() };
        let mut s = Settings { version_checked: 500 * DAY, ..on() };
        settle(&mut c, &mut s, 10 * DAY);
        assert_eq!((*asked.lock().unwrap(), s.version_checked), (1, 10 * DAY));
    }

    #[test]
    fn this_version_and_older_ones_arent_news() {
        for (newest, news) in [(env!("CARGO_PKG_VERSION"), false), ("0.0.1", false), ("", false), ("nonsense", false), ("100.0.0", true)] {
            assert_eq!(newer(&Settings { newest_version: newest.into(), ..on() }).is_some(), news, "{newest:?}");
        }
    }

    /// The real GitHub, over the network, so it only runs by name:
    /// `cargo test github_says_which_release_is_the_latest -- --ignored`.
    #[test]
    #[ignore = "uses the network"]
    fn github_says_which_release_is_the_latest() {
        println!("{:?}", github()().unwrap());
    }

    /// Turned on in Settings, the answer shows there and in the status bar, where a click opens the
    /// release's page. Off, nothing is asked or shown.
    #[test]
    fn a_newer_version_is_in_the_status_bar() {
        use crate::app::Dialog;
        use crate::app_ui::tests::Window;
        let (ask, asked) = answers(vec![Ok(Version::read("100.2.0"))]);
        let mut w = Window::with("newer-version", &["notes/Watering trial.md"]);
        w.app.update.ask = Some(ask);
        let news = |texts: &[(String, egui::Rect)]| texts.iter().any(|(t, _)| t == "Pyroxene 100.2.0 is out");
        w.app.dialog = Some(Dialog::Settings);
        w.frame(vec![]);
        let texts = w.frame(vec![]);
        assert!(!news(&texts) && *asked.lock().unwrap() == 0);

        let mut texts = w.click(Window::at(&texts, "Check for a new version once a day"), egui::PointerButton::Primary);
        assert!(w.app.s.check_version);
        let start = std::time::Instant::now();
        while !news(&texts) {
            assert!(start.elapsed().as_secs() < 20, "{texts:?}");
            texts = w.frame(vec![]);
        }
        let texts = w.frame(vec![]);
        Window::at(&texts, "Pyroxene 100.2.0 is out.");
        assert_eq!(*asked.lock().unwrap(), 1);

        w.app.dialog = None;
        w.frame(vec![]);
        let pos = Window::at(&w.frame(vec![]), "Pyroxene 100.2.0 is out");
        let press = |pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        let mut opened = Vec::new();
        for events in [vec![egui::Event::PointerMoved(pos)], vec![press(true)], vec![press(false)], vec![], vec![]] {
            opened.extend(w.output(events).commands.into_iter().filter_map(|c| match c {
                egui::OutputCommand::OpenUrl(u) => Some(u.url),
                _ => None,
            }));
        }
        assert_eq!(opened, ["https://github.com/asgardehs/pyroxene/releases/tag/v100.2.0"]);

        // however narrow the window, it isn't drawn over the file's name, and doesn't push anything else there
        w.app.open_path(&w.dir.join("notes").join("Watering trial.md"));
        w.app.status = "Ready".into();
        for width in (640..1300).step_by(20) {
            w.size.x = width as f32;
            w.frame(vec![]);
            let texts = w.frame(vec![]);
            let bar: Vec<_> = texts.iter().filter(|(_, r)| r.top() > w.size.y - 28.0).collect();
            let name = bar.iter().find(|(t, _)| t == "Watering trial.md").expect("the file's name is in the status bar").1;
            for (text, r) in bar.iter().filter(|(t, _)| ["Pyroxene 100.2.0 is out", "UTF-8", "LF", "1:1"].contains(&t.as_str())) {
                assert!(r.left() >= name.right(), "{text:?} is over the name at {width}");
            }
            assert!(width < 1100 || news(&texts), "there's room for it at {width}");
        }
    }
}
