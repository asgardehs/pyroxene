//! Updating links after a file or folder was renamed or moved (FEATURES.md 4b).
//!
//! `plan` compares where every link in the folder led before with where it leads now. Any that would lead
//! somewhere else gets a new text: links to what was renamed, a moved note's own links, and a name that now
//! means another note. A link that led nowhere before is left alone.
//!
//! `rewrite` changes only the characters of the link's target. After each change it reads the note again,
//! and keeps the change only if that link, and no other, is now what it should be.

use crate::folder::is_markdown;
use crate::links::{back, forward, note_links, relative, Link, NoteLink, Notes, Source};
use pulldown_cmark::Parser;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, TryRecvError};
use std::sync::Arc;

/// Renames and moves, oldest first: from where, to where.
pub type Moves = Vec<(PathBuf, PathBuf)>;

/// What changes in one note.
#[derive(Clone, Debug, PartialEq)]
pub struct Rewrite {
    pub path: PathBuf,
    /// Each different link: what it says, and what it has to say. None if that can't be written.
    pub changes: Vec<(Link, Option<Link>)>,
    /// How many links can be changed
    pub can: usize,
    /// The links that can't, one for each place
    pub cant: Vec<Link>,
}

impl Rewrite {
    fn of(&self, link: &Link) -> Option<&Option<Link>> {
        self.changes.iter().find(|(l, _)| l == link).map(|(_, new)| new)
    }

    /// The note's text with its links changed, how many were, and those that couldn't be. The text can be
    /// newer than the plan.
    pub fn apply(&self, md: &str, link_fields: &[String]) -> (String, usize, Vec<Link>) {
        rewrite(md, link_fields, |l| self.of(l).cloned())
    }
}

/// The notes in the open folder with links that have to change, in the order of their paths. `tabs` are
/// notes with unsaved text, which counts instead of what's in the file.
pub fn plan(root: &Path, moves: &Moves, tabs: Vec<(PathBuf, String)>, known: Option<&Notes>, link_fields: &[String], stop: &AtomicBool) -> Vec<Rewrite> {
    let mut after = Notes::list(root, stop);
    after.read_sources(known, link_fields, stop);
    for (path, text) in &tabs {
        after.set_source(path.clone(), Source::of(text, link_fields));
    }
    let before = after.before(moves);
    let mut out = Vec::new();
    for (path, source) in after.sources() {
        if stop.load(Ordering::Relaxed) {
            break;
        }
        let was = back(path, moves);
        let mut r = Rewrite { path: path.clone(), changes: Vec::new(), can: 0, cant: Vec::new() };
        for l in &source.links {
            if r.of(&l.link).is_none() {
                if let Some(new) = new_text(&before, &after, moves, &l.link, &was, path) {
                    r.changes.push((l.link.clone(), new));
                }
            }
        }
        if r.changes.is_empty() {
            continue;
        }
        // tried out, because not every name can be written in every kind of link
        let tab = tabs.iter().find(|(p, _)| p == path).map(|(_, text)| text.clone());
        let Some(text) = tab.or_else(|| std::fs::read_to_string(path).ok()) else { continue };
        (_, r.can, r.cant) = r.apply(&text, link_fields);
        if r.can > 0 || !r.cant.is_empty() {
            out.push(r);
        }
    }
    out.sort_by(|a, b| a.path.cmp(&b.path));
    out
}

/// What a link has to say to lead where it did. None if it still does, or never led anywhere. `Some(None)`
/// if nothing that can be written leads there.
fn new_text(before: &Notes, after: &Notes, moves: &Moves, link: &Link, was: &Path, now: &Path) -> Option<Option<Link>> {
    let (file, heading) = before.lead(link, Some(was))?;
    let goal = Some((forward(&file, moves), heading));
    if after.lead(link, Some(now)) == goal {
        return None;
    }
    let file = &goal.as_ref()?.0;
    let options = match link {
        Link::Note(old) => names(before, old, was, now, file, after.root()).into_iter().map(Link::Note).collect(),
        Link::Url(old) => address(old, now, file).map(Link::Url).into_iter().collect::<Vec<_>>(),
    };
    Some(options.into_iter().find(|l| after.lead(l, Some(now)) == goal))
}

/// The ways to write a file in a wikilink or a link field, the most like `old` first: a name stays a name,
/// and a path stays a path from the same place.
fn names(before: &Notes, old: &str, was: &Path, now: &Path, file: &Path, root: Option<&Path>) -> Vec<String> {
    // a file can have a # in its name
    let cut = if before.resolve(old, Some(was)).is_some() { old.len() } else { old.find('#').unwrap_or(old.len()) };
    let (note, heading) = (old[..cut].trim(), &old[cut..]);
    let slashed = note.replace('\\', "/");
    let name = file.file_name().map(|n| n.to_string_lossy().into_owned());
    let from_root = root.and_then(|r| relative(r, file)).filter(|p| !p.starts_with(".."));
    let whole = from_root.as_ref().map(|p| format!("/{p}"));
    let here = now.parent().and_then(|d| relative(d, file)).map(|p| if slashed.starts_with("./") && !p.starts_with("..") { format!("./{p}") } else { p });
    let was_here = was.parent().is_some_and(|d| before.in_dir(d, &slashed).is_some());
    let order = if !slashed.contains('/') {
        [name, from_root, whole, here]
    } else if slashed.starts_with('/') {
        [whole, from_root, here, None]
    } else if was_here {
        [here, from_root, whole, None]
    } else {
        [from_root, whole, here, None]
    };
    let keep_ending = is_markdown(Path::new(note)) || !is_markdown(file);
    let bare = |p: &String| p.rsplit_once('.').map(|(p, _)| p.to_string());
    let all: Vec<String> = order.into_iter().flatten().collect();
    let short = all.iter().filter(|_| !keep_ending).filter_map(bare);
    short.chain(all.iter().cloned()).map(|p| p + heading).collect()
}

/// The address of a file in `[text](address)`: the way there from the folder of the note `now`, written the
/// way the `old` address was.
pub fn address(old: &str, now: &Path, file: &Path) -> Option<String> {
    let path = relative(now.parent()?, file)?;
    let mut out = if old.starts_with("./") && !path.starts_with("..") { "./".to_string() } else { String::new() };
    for c in path.chars() {
        match c {
            // written as <my file.md>, these can stay
            ' ' | '(' | ')' if old.contains(' ') => out.push(c),
            ' ' | '%' | '#' | '?' | '(' | ')' | '<' | '>' | '\\' => out.push_str(&format!("%{:02X}", c as u32)),
            c => out.push(c),
        }
    }
    out.push_str(old.find('#').map_or("", |i| &old[i..]));
    Some(out)
}

/// Changes a note's links to what `want` says, and nothing else. `want` gives None for a link that stays,
/// and `Some(None)` for one that should change but can't. Also says how many changed, and which couldn't.
fn rewrite(md: &str, link_fields: &[String], want: impl Fn(&Link) -> Option<Option<Link>>) -> (String, usize, Vec<Link>) {
    let bom = if md.starts_with('\u{feff}') { "\u{feff}" } else { "" };
    let mut text = md[bom.len()..].to_string();
    let mut links = note_links(&text, link_fields);
    let wanted: Vec<_> = links.iter().map(|l| want(&l.link)).collect();
    for (i, w) in wanted.iter().enumerate() {
        let Some(Some(new)) = w else { continue };
        // a reference's address is shared, so it may be right already
        if links[i].link == *new {
            continue;
        }
        let right = |now: &[NoteLink]| {
            let same = |(j, l): (usize, &NoteLink)| l.link == links[j].link || matches!(&wanted[j], Some(Some(n)) if *n == l.link);
            now.len() == links.len() && now[i].link == *new && now.iter().enumerate().all(same)
        };
        let done = places(&text, &links[i], new.text()).into_iter().find_map(|(range, with)| {
            let mut t = text.clone();
            t.replace_range(range, &with);
            let now = note_links(&t, link_fields);
            right(&now).then_some((t, now))
        });
        if let Some(done) = done {
            (text, links) = done;
        }
    }
    let should = links.iter().zip(&wanted).filter_map(|(l, w)| Some((&l.link, w.as_ref()?)));
    let (done, not): (Vec<_>, Vec<_>) = should.partition(|(link, new)| new.as_ref() == Some(link));
    (format!("{bom}{text}"), done.len(), not.into_iter().map(|(l, _)| l.clone()).collect())
}

/// Where a link's target could be in the text, and what to write there. `rewrite` takes the first that
/// turns out right.
fn places(md: &str, l: &NoteLink, new: &str) -> Vec<(Range<usize>, String)> {
    let front = md.len() - crate::preview::strip_front_matter(md).len();
    let (start, old) = (l.range.start, l.link.text());
    if start < front {
        // the name can be in a comment before the entry. The new one may need quotes, or its own doubled.
        let forms = [new.to_string(), format!("\"{new}\""), new.replace('\'', "''")];
        let found = md[start..front].match_indices(old).map(|(i, _)| start + i..start + i + old.len());
        return found.flat_map(|r| forms.clone().map(|f| (r.clone(), f))).collect();
    }
    let raw = &md[l.range.clone()];
    if let Link::Note(_) = l.link {
        let Some(open) = raw.find("[[").map(|i| i + 2) else { return Vec::new() };
        let len = raw[open..].find(['|', ']']).unwrap_or(raw.len() - open);
        // in a table the bar is written \|
        let target = raw[open..open + len].strip_suffix('\\').unwrap_or(&raw[open..open + len]);
        return vec![(start + open..start + open + target.len(), new.to_string())];
    }
    // the last `](`, because the text of a link can hold an image
    let mut out: Vec<_> = raw.rmatch_indices("](").map(|(i, _)| address_at(md, start + i + 2)).collect();
    // `[text][name]`: the address is where the name is defined
    let parser = Parser::new_ext(&md[front..], crate::preview::options());
    let mut defs: Vec<_> = parser.reference_definitions().iter().filter(|(_, d)| *d.dest == *old).map(|(_, d)| d.span.start + front).collect();
    defs.sort();
    out.extend(defs.into_iter().filter_map(|s| Some(address_at(md, s + md[s..].find("]:")? + 2))));
    out.into_iter().map(|r| (r, new.to_string())).collect()
}

/// The address that starts at `at`, after any spaces: up to a space or the closing `)`, or inside `<...>`.
fn address_at(md: &str, at: usize) -> Range<usize> {
    let at = md.len() - md[at..].trim_start().len();
    let angle = md[at..].starts_with('<');
    let at = at + usize::from(angle);
    let (mut depth, mut escaped) = (0, false);
    for (i, c) in md[at..].char_indices() {
        match c {
            _ if escaped => escaped = false,
            '\\' => escaped = true,
            '>' if angle => return at..at + i,
            _ if angle => {}
            '(' => depth += 1,
            ')' if depth == 0 => return at..at + i,
            ')' => depth -= 1,
            c if c.is_whitespace() => return at..at + i,
            _ => {}
        }
    }
    at..md.len()
}

/// Makes the plan on a thread of its own.
#[derive(Default)]
pub struct Relinker {
    /// The renames and moves whose links weren't dealt with yet. A second one before the first is answered
    /// needs a plan for both.
    pub moves: Moves,
    job: Option<(PathBuf, Receiver<Vec<Rewrite>>, Arc<AtomicBool>)>,
}

impl Relinker {
    pub fn start(&mut self, root: PathBuf, tabs: Vec<(PathBuf, String)>, known: Option<Arc<Notes>>, link_fields: Vec<String>, wake: impl FnOnce() + Send + 'static) {
        self.stop();
        let (out, job) = channel();
        let stop = Arc::new(AtomicBool::new(false));
        self.job = Some((root.clone(), job, stop.clone()));
        let moves = self.moves.clone();
        std::thread::spawn(move || {
            let _ = out.send(plan(&root, &moves, tabs, known.as_deref(), &link_fields, &stop));
            wake();
        });
    }

    pub fn busy(&self) -> bool {
        self.job.is_some()
    }

    fn stop(&mut self) {
        if let Some((_, _, stop)) = self.job.take() {
            stop.store(true, Ordering::Relaxed);
        }
    }

    /// Forgets the renames: they were answered, or another folder is open.
    pub fn clear(&mut self) {
        self.stop();
        self.moves.clear();
    }

    /// The plan, once it's ready. One for a folder that isn't open any more is dropped.
    pub fn poll(&mut self, folder: Option<&Path>) -> Option<Vec<Rewrite>> {
        let (root, job, _) = self.job.as_ref()?;
        if Some(root.as_path()) != folder {
            self.clear();
            return None;
        }
        match job.try_recv() {
            Ok(plan) => {
                self.job = None;
                Some(plan)
            }
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => {
                self.clear();
                None
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fields() -> Vec<String> {
        vec!["related".into()]
    }

    /// A folder of notes, a rename or move in it, and what the notes say after.
    struct Case {
        dir: PathBuf,
        moves: Moves,
    }

    impl Case {
        fn new(name: &str, files: &[(&str, &str)]) -> Self {
            let dir = std::env::temp_dir().join(format!("pyroxene-relink-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            for (f, text) in files {
                let f = joined(&dir, f);
                std::fs::create_dir_all(f.parent().unwrap()).unwrap();
                std::fs::write(f, text).unwrap();
            }
            Case { dir, moves: Vec::new() }
        }

        fn go(&mut self, from: &str, to: &str) {
            let (from, to) = (joined(&self.dir, from), joined(&self.dir, to));
            std::fs::create_dir_all(to.parent().unwrap()).unwrap();
            std::fs::rename(&from, &to).unwrap();
            self.moves.push((from, to));
        }

        fn plan(&self) -> Vec<Rewrite> {
            plan(&self.dir, &self.moves, Vec::new(), None, &fields(), &AtomicBool::new(false))
        }

        /// Applies the plan and gives each changed note's new text, and how many links couldn't be changed.
        fn after(&self) -> Vec<(String, String, usize)> {
            let stop = AtomicBool::new(false);
            let now = Notes::list(&self.dir, &stop);
            let before = now.before(&self.moves);
            let one = |r: &Rewrite| {
                let old = std::fs::read_to_string(&r.path).unwrap();
                let (text, changed, cant) = r.apply(&old, &fields());
                // what the question said is what happens
                assert_eq!((changed, &cant), (r.can, &r.cant));
                let cant = cant.len();
                // every link leads where it did, but for those that couldn't be written
                let was = back(&r.path, &self.moves);
                let (old, new) = (note_links(&old, &fields()), note_links(&text, &fields()));
                assert_eq!(old.len(), new.len());
                let same = |(a, b): &(&NoteLink, &NoteLink)| {
                    let goal = before.lead(&a.link, Some(&was)).map(|(f, h)| (forward(&f, &self.moves), h));
                    goal.is_none() || now.lead(&b.link, Some(&r.path)) == goal
                };
                assert_eq!(old.iter().zip(&new).filter(|p| !same(p)).count(), cant);
                (relative(&self.dir, &r.path).unwrap(), text, cant)
            };
            self.plan().iter().map(one).collect()
        }
    }

    impl Drop for Case {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    fn joined(dir: &Path, path: &str) -> PathBuf {
        path.split('/').fold(dir.to_path_buf(), |d, p| d.join(p))
    }

    fn row(name: &str, text: &str) -> (String, String, usize) {
        (name.into(), text.into(), 0)
    }

    #[test]
    fn a_renamed_notes_links_follow_it_and_nothing_else_changes() {
        let text = "\u{feff}---\r\n# about Cure Oven\r\nrelated:\r\n  # Cure Oven first\r\n  - Cure Oven   # why\r\n  - 'Oven/Cure Oven.md'\r\n  - \"[[cure oven#Part|the oven]]\"\r\n---\r\n\
            Cure Oven: [[Cure Oven]], [[ Cure  Oven#Part|it]], `[[Cure Oven]]`, [[Gone]], [[Other]]\r\n\r\n\
            |a|\r\n|-|\r\n|[[Cure Oven\\|x]]|\r\n\r\n\
            [Cure Oven](Oven/Cure%20Oven.md#part \"Cure Oven\") [x](<./Oven/Cure Oven.md>) [![p](p.png)](Oven/Cure%20Oven.md) [r][ref] [ref]\r\n\r\n\
            [ref]: Oven/Cure%20Oven.md 'x'\r\n";
        let mut c = Case::new("rename", &[("a.md", text), ("Other.md", "x"), ("p.png", ""), ("Oven/Cure Oven.md", "[[Cure Oven#Part]] [[#Part]]\n"), ("b.md", "[[Other]]")]);
        c.go("Oven/Cure Oven.md", "Oven/Oven 2 (new).md");
        let want = "\u{feff}---\r\n# about Cure Oven\r\nrelated:\r\n  # Cure Oven first\r\n  - Oven 2 (new)   # why\r\n  - 'Oven/Oven 2 (new).md'\r\n  - \"[[Oven 2 (new)#Part|the oven]]\"\r\n---\r\n\
            Cure Oven: [[Oven 2 (new)]], [[Oven 2 (new)#Part|it]], `[[Cure Oven]]`, [[Gone]], [[Other]]\r\n\r\n\
            |a|\r\n|-|\r\n|[[Oven 2 (new)\\|x]]|\r\n\r\n\
            [Cure Oven](Oven/Oven%202%20%28new%29.md#part \"Cure Oven\") [x](<./Oven/Oven 2 (new).md>) [![p](p.png)](Oven/Oven%202%20%28new%29.md) [r][ref] [ref]\r\n\r\n\
            [ref]: Oven/Oven%202%20%28new%29.md 'x'\r\n";
        assert_eq!(c.after(), [row("Oven/Oven 2 (new).md", "[[Oven 2 (new)#Part]] [[#Part]]\n"), row("a.md", want)]);
    }

    /// A name still leads to a note that moved. Paths to it, and its own paths, don't.
    #[test]
    fn a_moved_note_keeps_its_own_links() {
        let mut c = Case::new(
            "move",
            &[
                ("log.md", "[[Costs]] [c](research/Costs.md) ![](img/p.png) [[research/Costs]] [web](https://a.b/c.md)\n"),
                ("research/Costs.md", "[l](../log.md)\n"),
                ("img/p.png", ""),
                ("b.md", "[[log]] [l](log.md) [[/log]] [[./log]]\n"),
            ],
        );
        c.go("log.md", "1 Projects/Oven/log.md");
        assert_eq!(
            c.after(),
            [
                row("1 Projects/Oven/log.md", "[[Costs]] [c](../../research/Costs.md) ![](../../img/p.png) [[research/Costs]] [web](https://a.b/c.md)\n"),
                row("b.md", "[[log]] [l](1%20Projects/Oven/log.md) [[/1 Projects/Oven/log]] [[./1 Projects/Oven/log]]\n"),
                row("research/Costs.md", "[l](../1%20Projects/Oven/log.md)\n"),
            ]
        );
    }

    #[test]
    fn a_moved_folder_takes_its_links_along() {
        let mut c = Case::new("folder", &[("Oven/a.md", "[b](b.md) [[b]] [c](../c.md)\n"), ("Oven/b.md", "x"), ("c.md", "[a](Oven/a.md) ![](Oven/fig/p.svg)\n"), ("Oven/fig/p.svg", "")]);
        c.go("Oven", "Equipment/Oven 2");
        assert_eq!(c.after(), [row("Equipment/Oven 2/a.md", "[b](b.md) [[b]] [c](../../c.md)\n"), row("c.md", "[a](Equipment/Oven%202/a.md) ![](Equipment/Oven%202/fig/p.svg)\n")]);
    }

    /// `[[log]]` is the closest note called that, so a new "log" can take over another's links.
    #[test]
    fn a_name_that_means_another_note_now_becomes_a_path() {
        let mut c = Case::new("same", &[("x/log.md", ""), ("y/new.md", ""), ("y/a.md", "---\nrelated: [log]\n---\n[[log#Part]] [[new]]\n")]);
        c.go("y/new.md", "y/log.md");
        assert_eq!(c.after(), [row("y/a.md", "---\nrelated: [x/log]\n---\n[[x/log#Part]] [[log]]\n")]);
    }

    /// Two renames before the question is answered, and one that's undone.
    #[test]
    fn several_moves_make_one_plan() {
        let mut c = Case::new("twice", &[("a.md", ""), ("b.md", "[[a]] [a](a.md)\n"), ("c.md", "[[b]]\n")]);
        c.go("a.md", "new.md");
        c.go("new.md", "sub/new 2.md");
        // another note takes the old name
        c.go("c.md", "a.md");
        assert_eq!(c.after(), [row("b.md", "[[new 2]] [a](sub/new%202.md)\n")]);
        let mut c = Case::new("undone", &[("a.md", ""), ("b.md", "[[a]] [a](a.md)\n")]);
        c.go("a.md", "x.md");
        c.go("x.md", "a.md");
        assert_eq!(c.plan(), []);
    }

    /// A new name that YAML or Markdown reads in another way is quoted, or the link is left and counted.
    #[test]
    fn a_name_that_cant_be_written_is_left_alone() {
        let text = "---\nrelated: [Costs, 'Costs']\n---\n[[Costs]] [c](Costs.md)\n";
        let mut c = Case::new("odd", &[("Costs.md", ""), ("a.md", text)]);
        c.go("Costs.md", "Bob's, 2.md");
        assert_eq!(c.after(), [row("a.md", "---\nrelated: [\"Bob's, 2\", 'Bob''s, 2']\n---\n[[Bob's, 2]] [c](Bob's,%202.md)\n")]);
        let mut c = Case::new("odder", &[("Costs.md", ""), ("a.md", "[[Costs]] [c](Costs.md)\n")]);
        c.go("Costs.md", "a]] b.md");
        assert_eq!((c.plan()[0].can, c.plan()[0].cant.as_slice()), (1, [Link::Note("Costs".into())].as_slice()));
        assert_eq!(c.after(), [("a.md".into(), "[[Costs]] [c](a]]%20b.md)\n".into(), 1)]);
    }

    /// Unsaved text counts, and a note that changed since the plan still gets only its links changed.
    #[test]
    fn a_plan_is_for_the_text_as_it_is() {
        let mut c = Case::new("tabs", &[("a.md", ""), ("b.md", "[[a]]\n"), ("c.md", "nothing\n")]);
        c.go("a.md", "z.md");
        let tabs = vec![(c.dir.join("b.md"), "gone\n".to_string()), (c.dir.join("c.md"), "[[a]] [[a]]\n".to_string())];
        let plan = plan(&c.dir, &c.moves, tabs, None, &fields(), &AtomicBool::new(false));
        assert_eq!(plan.iter().map(|r| (r.path.clone(), r.can)).collect::<Vec<_>>(), [(c.dir.join("c.md"), 2)]);
        assert_eq!(plan[0].apply("typed [[b]] and [[a]]\n", &fields()), ("typed [[b]] and [[z]]\n".into(), 1, vec![]));
    }
}
