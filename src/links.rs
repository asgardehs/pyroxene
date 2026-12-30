//! Links between notes (FEATURES.md 4 and 9e): `[[wikilinks]]` in the text, and front matter fields
//! such as `related` that list notes. Which file a name means is decided in one place,
//! `Notes::resolve`, so both mean the same everywhere.
//!
//! pulldown-cmark finds the wikilinks. `events` is its parser with what we need on top, and everything
//! that reads a note (the preview, HTML, Typst) goes through it.

use crate::app::DiskStamp;
use crate::folder::{followed, is_markdown, name_of};
use crate::images::is_image;
use crate::publish::front_matter;
use crate::publish::writer::percent_decode;
use crate::search::{shown_line, Found, Hit, Place};
use crate::switcher::{title_in, walk};
use pulldown_cmark::{Event, LinkType, Parser, Tag, TagEnd};
use std::collections::HashMap;
use std::ops::Range;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, TryRecvError};
use std::sync::Arc;
use yaml_rust2::Yaml;

/// More files than this aren't listed: someone opened a whole home folder.
const MOST_FILES: usize = 50_000;

/// What a link in a note leads to, as it's written.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Link {
    /// `[text](address)`: a web address, or a path from the note's folder
    Url(String),
    /// `[[Note#Heading]]`, or a name in a link field
    Note(String),
}

impl Link {
    pub fn text(&self) -> &str {
        match self {
            Link::Url(s) | Link::Note(s) => s,
        }
    }
}

/// Whether a link is for the web browser or the mail program, not for a file.
pub fn on_web(link: &Link) -> bool {
    let Link::Url(url) = link else { return false };
    let url = url.to_lowercase();
    ["http:", "https:", "mailto:"].iter().any(|s| url.starts_with(s))
}

/// The note and the heading of `Note#Heading`. Either can be empty: `#Heading` is in the same note.
pub fn parts(target: &str) -> (&str, &str) {
    // `Note#Part#Section` is the section
    let note = target.split('#').next().unwrap_or(target);
    let heading = target[note.len()..].rsplit('#').next().unwrap_or("");
    (note.trim(), heading.trim())
}

/// The text shown for a link that has no `|alias`: the note's name, or the heading in the same note.
fn shown(target: &str) -> &str {
    match parts(target) {
        ("", heading) => heading,
        (note, _) => note,
    }
}

/// A note's Markdown, piece by piece, with its wikilinks ready to use:
/// - one without an alias has the note's name as its text, not `Note#Heading`;
/// - in a table the bar is written `\|`, and that `\` isn't part of the name;
/// - `![[Note]]` is a link, because notes aren't shown inside notes. `![[photo.png]]` stays an image.
pub fn events(md: &str) -> impl Iterator<Item = (Event<'_>, Range<usize>)> {
    // the text to put in place of an unnamed link's own
    let mut label: Option<String> = None;
    // for each open image, whether it became a link
    let mut images: Vec<bool> = Vec::new();
    Parser::new_ext(md, crate::preview::options()).into_offset_iter().map(move |(ev, range)| {
        let mut tidy = |url: &str, piped: bool| {
            let url = if piped { url.strip_suffix('\\').unwrap_or(url) } else { url };
            // a name can go on over a line break
            let url = url.split_whitespace().collect::<Vec<_>>().join(" ");
            label = (!piped).then(|| shown(&url).to_string());
            url
        };
        let ev = match ev {
            Event::Start(Tag::Link { link_type: link_type @ LinkType::WikiLink { has_pothole }, dest_url, title, id }) => {
                Event::Start(Tag::Link { link_type, dest_url: tidy(&dest_url, has_pothole).into(), title, id })
            }
            Event::Start(Tag::Image { link_type: link_type @ LinkType::WikiLink { has_pothole }, dest_url, title, id }) => {
                let dest_url = tidy(&dest_url, has_pothole);
                images.push(!is_image(Path::new(&*dest_url)));
                if is_image(Path::new(&*dest_url)) {
                    Event::Start(Tag::Image { link_type, dest_url: dest_url.into(), title, id })
                } else {
                    Event::Start(Tag::Link { link_type, dest_url: dest_url.into(), title, id })
                }
            }
            Event::Start(tag @ Tag::Image { .. }) => {
                images.push(false);
                Event::Start(tag)
            }
            Event::End(TagEnd::Image) if images.pop() == Some(true) => Event::End(TagEnd::Link),
            Event::Text(t) => Event::Text(label.take().map_or(t, Into::into)),
            ev => ev,
        };
        (ev, range)
    })
}

/// The wikilinks in a note, as they're written.
pub fn wikilinks(md: &str) -> Vec<String> {
    let link = |(ev, _)| match ev {
        Event::Start(Tag::Link { link_type: LinkType::WikiLink { .. }, dest_url, .. } | Tag::Image { link_type: LinkType::WikiLink { .. }, dest_url, .. }) => {
            Some(dest_url.to_string())
        }
        _ => None,
    };
    events(crate::preview::strip_front_matter(md)).filter_map(link).collect()
}

/// The links in one front matter field.
#[derive(Debug, PartialEq)]
pub struct Field {
    pub name: String,
    /// The text to show, and where it leads
    pub links: Vec<(String, Link)>,
}

/// The front matter fields named in `fields` that this note has, with their links. Front matter that
/// can't be read has none.
pub fn fields(md: &str, fields: &[String]) -> Vec<Field> {
    if fields.is_empty() {
        return Vec::new();
    }
    let front = front_matter::read(md).unwrap_or_default();
    let of = |name: &String| {
        let (name, value) = front.iter().find(|(k, _)| k.eq_ignore_ascii_case(name))?;
        let links: Vec<_> = entries(value).iter().filter_map(|e| field_link(e)).collect();
        (!links.is_empty()).then(|| Field { name: name.clone(), links })
    };
    fields.iter().filter_map(of).collect()
}

/// A field's entries: one value, or a list. YAML reads `[[Cure Oven]]` as a list in a list.
fn entries(v: &Yaml) -> Vec<String> {
    match v {
        Yaml::Array(items) => items.iter().flat_map(entries).collect(),
        one => front_matter::scalar_text(one).into_iter().collect(),
    }
}

/// An entry is a note's name or path. Obsidian's `"[[Note|alias]]"` is taken too.
fn field_link(entry: &str) -> Option<(String, Link)> {
    let entry = entry.trim();
    let inner = entry.strip_prefix("[[").and_then(|e| e.strip_suffix("]]")).unwrap_or(entry);
    let (target, alias) = inner.split_once('|').unwrap_or((inner, ""));
    let (target, alias) = (target.trim(), alias.trim());
    if target.is_empty() {
        return None;
    }
    if target.starts_with("https://") || target.starts_with("http://") {
        return Some((target.into(), Link::Url(target.into())));
    }
    // a path is shown as the note's name
    let name = shown(target).rsplit(['/', '\\']).next().unwrap_or(target);
    let name = if is_markdown(Path::new(name)) { name.rsplit_once('.').map_or(name, |(n, _)| n) } else { name };
    Some((if alias.is_empty() { name } else { alias }.into(), Link::Note(target.into())))
}

/// A link in a note, and where it is.
#[derive(Debug, PartialEq)]
pub struct NoteLink {
    pub link: Link,
    /// The whole link in the text, in bytes and after a BOM. A field's entry can be empty: see `note_links`.
    pub range: Range<usize>,
    pub hit: Hit,
}

/// What a note has to say about links: its own, and the title to show for it.
#[derive(Debug, Default)]
pub struct Source {
    /// The file this was read from, to know when it has changed
    stamp: Option<DiskStamp>,
    title: Option<String>,
    pub links: Vec<NoteLink>,
}

impl Source {
    pub fn of(md: &str, link_fields: &[String]) -> Self {
        Source { stamp: None, title: title_in(md), links: note_links(md, link_fields) }
    }
}

/// Where a link in a note leads, as far as anyone knows without clicking it
#[derive(Clone, Debug, PartialEq)]
pub enum Lead {
    File(PathBuf),
    Folder(PathBuf),
    Missing,
    /// For the web browser or the mail program
    Web,
    /// It wasn't looked for: it's on another computer (`on_network`), or an address of another kind
    Unknown,
}

/// Something a note links to, once for all the links to it.
#[derive(Clone, Debug)]
pub struct Outgoing {
    pub lead: Lead,
    /// The first link to it
    pub link: Link,
    /// Where the links are, one for each line
    pub hits: Vec<Hit>,
}

/// Every link in a note that can lead to a file: first those in its link fields, then those in the text.
/// The line shown for a field's link is `related: Cure Oven`, whatever way the list is written.
pub fn note_links(md: &str, link_fields: &[String]) -> Vec<NoteLink> {
    let md = md.strip_prefix('\u{feff}').unwrap_or(md);
    let mut starts = vec![0];
    starts.extend(md.match_indices('\n').map(|(i, _)| i + 1));
    // the line that `range` starts on, and the characters it has there
    let place = |range: Range<usize>| {
        let n = starts.partition_point(|&s| s <= range.start) - 1;
        let line = md[starts[n]..].lines().next().unwrap_or("");
        let end = range.end.min(starts[n] + line.len()).max(range.start);
        let col = md[starts[n]..range.start].chars().count();
        (n + 1, line, col..col + md[range.start..end].chars().count())
    };
    let front = md.len() - crate::preview::strip_front_matter(md).len();
    let mut out = Vec::new();
    for field in fields(md, link_fields) {
        let key = |l: &str| l.split_once(':').is_some_and(|(k, _)| k.trim_matches(['"', '\'', ' ']).eq_ignore_ascii_case(&field.name));
        let line = (0..starts.len()).find(|&n| starts[n] < front && key(md[starts[n]..].lines().next().unwrap_or("")));
        // after the field's name, which can hold the note's
        let mut at = line.map_or(0, |n| starts[n] + md[starts[n]..].find(':').map_or(0, |c| c + 1));
        for (_, link) in field.links {
            let target = link.text();
            // each entry is after the one before it. One that's written in another way (`"a\u00e9"`) is only
            // known to be in this field.
            let found = md[at..front].find(target).map(|i| at + i..at + i + target.len());
            if let Some(f) = &found {
                at = f.end;
            }
            let range = found.unwrap_or(at..at);
            let (line, _, chars) = place(range.clone());
            let text = format!("{}: {target}", field.name);
            let marks = std::iter::once(text.len() - target.len()..text.len()).collect();
            out.push(NoteLink { hit: Hit { line, col: chars.start, len: chars.len(), text, marks }, link, range });
        }
    }
    for (ev, range) in events(&md[front..]) {
        let Event::Start(Tag::Link { link_type, dest_url, .. } | Tag::Image { link_type, dest_url, .. }) = ev else { continue };
        let link = match link_type {
            LinkType::WikiLink { .. } => Link::Note(dest_url.to_string()),
            // `<me@example.com>`
            LinkType::Email => Link::Url(format!("mailto:{dest_url}")),
            _ => Link::Url(dest_url.to_string()),
        };
        let range = range.start + front..range.end + front;
        let (line, text, chars) = place(range.clone());
        out.push(NoteLink { link, range, hit: shown_line(line, text, std::iter::once(chars).collect()) });
    }
    out
}

/// Whether a heading is the one a link names. Only letters and digits count, so `#night-shift` finds
/// "Night *shift*".
pub fn same_heading(a: &str, b: &str) -> bool {
    let key = |s: &str| s.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect::<String>();
    let a = key(a);
    !a.is_empty() && a == key(b)
}

/// The files a link can lead to by name, and the links between the notes.
#[derive(Clone, Debug, Default)]
pub struct Notes {
    /// The open folder
    root: Option<PathBuf>,
    /// By name in lower case: a note's without its ending, and every file's with it
    names: HashMap<String, Vec<PathBuf>>,
    /// Each note's own links
    sources: HashMap<PathBuf, Arc<Source>>,
    /// The notes that link to a file, each with the lines it does that on
    backlinks: HashMap<PathBuf, Vec<Found>>,
    /// The links have been read, not only the names
    pub linked: bool,
    /// What has been renamed or moved on disk since the time this list is for (`before`)
    moved: Vec<(PathBuf, PathBuf)>,
}

impl Notes {
    /// Lists the folder's files.
    pub fn list(root: &Path, stop: &AtomicBool) -> Self {
        let mut notes = Notes { root: Some(root.to_path_buf()), ..Default::default() };
        let mut left = MOST_FILES;
        walk(root, (root.to_path_buf(), String::new()), false, stop, &mut |e| {
            if !e.is_dir {
                notes.add(e.name, e.path);
                left -= 1;
            }
            left > 0
        });
        notes
    }

    /// Reads every note's links. One that hasn't changed since `before` isn't read again.
    fn read_links(&mut self, before: Option<&Notes>, link_fields: &[String], stop: &AtomicBool) {
        self.read_sources(before, link_fields, stop);
        // a new or missing file can change where any link leads, so this is always done for all of them
        let mut backlinks: HashMap<PathBuf, Vec<Found>> = HashMap::new();
        for (path, source) in &self.sources {
            if stop.load(Ordering::Relaxed) {
                return;
            }
            for (target, found) in self.leads_to(path, source) {
                backlinks.entry(target).or_default().push(found);
            }
        }
        backlinks.values_mut().for_each(|f| in_order(f));
        self.backlinks = backlinks;
        self.linked = true;
    }

    /// Every note with its links, for `read_links`.
    pub fn read_sources(&mut self, before: Option<&Notes>, link_fields: &[String], stop: &AtomicBool) {
        // a note is under two names, with its ending and without
        let mut notes: Vec<PathBuf> = self.names.values().flatten().filter(|p| is_markdown(p)).cloned().collect();
        notes.sort();
        notes.dedup();
        for path in notes {
            if stop.load(Ordering::Relaxed) {
                return;
            }
            // looked at before reading, so a change in between is noticed the next time
            let stamp = DiskStamp::of(&path);
            let known = before.and_then(|b| b.sources.get(&path)).filter(|s| stamp.is_some() && s.stamp == stamp);
            let source = match known {
                Some(s) => s.clone(),
                None => match std::fs::read_to_string(&path) {
                    Ok(md) => Arc::new(Source { stamp, ..Source::of(&md, link_fields) }),
                    Err(_) => continue,
                },
            };
            self.sources.insert(path, source);
        }
    }

    pub fn sources(&self) -> impl Iterator<Item = (&PathBuf, &Arc<Source>)> {
        self.sources.iter()
    }

    /// Puts unsaved text in place of what's in a note's file.
    pub fn set_source(&mut self, path: PathBuf, source: Source) {
        if self.sources.contains_key(&path) {
            self.sources.insert(path, Arc::new(source));
        }
    }

    /// The same files where they were before these renames and moves, oldest first. The links aren't kept.
    pub fn before(&self, moved: &[(PathBuf, PathBuf)]) -> Notes {
        let mut out = Notes { root: self.root.clone(), moved: moved.to_vec(), ..Default::default() };
        let mut paths: Vec<&PathBuf> = self.names.values().flatten().collect();
        paths.sort();
        paths.dedup();
        for p in paths {
            let p = back(p, moved);
            out.add(&name_of(&p), p);
        }
        out
    }

    pub fn root(&self) -> Option<&Path> {
        self.root.as_deref()
    }

    /// Whether there's a file here, or was at the time this list is for.
    fn is_file(&self, path: &Path) -> bool {
        let now = forward(path, &self.moved);
        (self.moved.is_empty() || back(&now, &self.moved) == path) && now.is_file()
    }

    /// The file and heading a link leads to.
    pub fn lead(&self, link: &Link, from: Option<&Path>) -> Option<(PathBuf, String)> {
        match link {
            Link::Url(url) => self.find_url(url, from),
            Link::Note(name) => self.find(name, from),
        }
    }

    /// The files that the note at `path` links to, each with the lines it does that on.
    fn leads_to(&self, path: &Path, source: &Source) -> HashMap<PathBuf, Found> {
        let mut out: HashMap<PathBuf, Found> = HashMap::new();
        for l in &source.links {
            let Some((target, _)) = self.lead(&l.link, Some(path)).filter(|(t, _)| t != path) else { continue };
            let found = out.entry(target).or_insert_with(|| {
                let dir = path.parent().unwrap_or(path);
                let folder = self.root.as_ref().and_then(|r| dir.strip_prefix(r).ok()).unwrap_or(dir);
                let folder = folder.to_string_lossy().replace('\\', "/");
                Found { place: Place::File(path.to_path_buf()), name: name_of(path), title: source.title.clone(), folder, hits: Vec::new() }
            });
            // two links on one line are one row
            if found.hits.last().is_none_or(|h| h.line != l.hit.line) {
                found.hits.push(l.hit.clone());
            }
        }
        out
    }

    /// What the note `from` links to, in the order it does. Links to the note itself are left out.
    pub fn outgoing(&self, from: Option<&Path>, links: &[NoteLink]) -> Vec<Outgoing> {
        let mut out: Vec<Outgoing> = Vec::new();
        for l in links {
            let lead = self.lead_or_why(&l.link, from);
            let text = l.link.text();
            if text.starts_with('#') || text.is_empty() || matches!(&lead, Lead::File(p) if Some(p.as_path()) == from) {
                continue;
            }
            // a missing note is the same one whatever heading was meant
            let same = |o: &&mut Outgoing| {
                o.lead == lead && (matches!(lead, Lead::File(_) | Lead::Folder(_)) || o.link == l.link || lead == Lead::Missing && parts(o.link.text()).0 == parts(text).0)
            };
            match out.iter_mut().find(same) {
                Some(o) if o.hits.last().is_some_and(|h| h.line == l.hit.line) => {}
                Some(o) => o.hits.push(l.hit.clone()),
                None => out.push(Outgoing { lead, link: l.link.clone(), hits: vec![l.hit.clone()] }),
            }
        }
        out
    }

    fn lead_or_why(&self, link: &Link, from: Option<&Path>) -> Lead {
        if on_web(link) {
            return Lead::Web;
        }
        if let Some((path, _)) = self.lead(link, from) {
            return Lead::File(path);
        }
        let Link::Url(url) = link else {
            return if on_network(link.text()) { Lead::Unknown } else { Lead::Missing };
        };
        let path = percent_decode(url);
        let dir = from.and_then(Path::parent).or(self.root.as_deref());
        match dir {
            Some(dir) if !url.contains(':') && !url.starts_with('/') && !on_network(&path) => {
                // `lead` only knows files, but a folder can be opened too
                let whole = joined(dir, parts(&path).0);
                if whole.is_dir() { Lead::Folder(whole) } else { Lead::Missing }
            }
            _ => Lead::Unknown,
        }
    }

    /// The notes that link to a file, in folder order. `edited` are notes with unsaved text: that counts,
    /// not what's in the file.
    pub fn backlinks(&self, target: &Path, edited: &[(PathBuf, Source)]) -> Vec<Found> {
        let saved = self.backlinks.get(target).into_iter().flatten();
        let is_edited = |f: &&Found| edited.iter().any(|(p, _)| f.place == Place::File(p.clone()));
        let mut found: Vec<Found> = saved.filter(|f| !is_edited(f)).cloned().collect();
        found.extend(edited.iter().filter_map(|(p, s)| self.leads_to(p, s).remove(target)));
        in_order(&mut found);
        found
    }

    fn add(&mut self, name: &str, path: PathBuf) {
        if is_markdown(&path) {
            if let Some((stem, _)) = name.rsplit_once('.') {
                self.names.entry(stem.to_lowercase()).or_default().push(path.clone());
            }
        }
        self.names.entry(name.to_lowercase()).or_default().push(path);
    }

    /// The file a link means, in the note `from`.
    /// - With a `/` in it, or `.md` at its end, it's a path: from the note's folder, or else from the
    ///   open folder. The `.md` can be left out.
    /// - Otherwise it's a name, whatever folder it's in. If several files have it, it's the closest one
    ///   to the note.
    ///
    /// Upper and lower case don't matter.
    pub fn resolve(&self, entry: &str, from: Option<&Path>) -> Option<PathBuf> {
        let entry = entry.trim().replace('\\', "/");
        let name = entry.rsplit('/').next().filter(|n| !n.is_empty())?;
        let here = from.and_then(Path::parent);
        let same_name = |name: &str| self.names.get(&name.to_lowercase()).map(Vec::as_slice).unwrap_or_default();
        if entry.contains('/') || is_markdown(Path::new(&entry)) {
            // `/Oven/log` starts at the open folder
            let dirs = if entry.starts_with('/') { [None, self.root.as_deref()] } else { [here, self.root.as_deref()] };
            for dir in dirs.into_iter().flatten() {
                if let Some(found) = self.in_dir(dir, &entry) {
                    return Some(found);
                }
            }
            if entry.contains('/') {
                return None;
            }
        }
        let far = |p: &PathBuf| (!is_markdown(p), here.map_or(0, |h| steps(h, p.parent().unwrap_or(p))), p.components().count(), p.clone());
        // a note from outside the open folder can still name the ones beside it
        let beside = || [format!("{name}.md"), name.to_string()].into_iter().filter_map(|n| Some(here?.join(n))).find(|p| self.is_file(p));
        same_name(name).iter().min_by_key(|p| far(p)).cloned().or_else(beside)
    }

    /// The file a path with `/` means from `dir`. Its `.md` can be left out.
    pub fn in_dir(&self, dir: &Path, path: &str) -> Option<PathBuf> {
        let path = joined(dir, path);
        let mut with_md = path.clone().into_os_string();
        with_md.push(".md");
        self.at(&path).or_else(|| self.at(Path::new(&with_md)))
    }

    /// The file at this path, as it's spelled on disk if it's in the open folder.
    fn at(&self, path: &Path) -> Option<PathBuf> {
        self.listed(path).or_else(|| self.is_file(path).then(|| path.to_path_buf()))
    }

    /// The file at this path, if it's one of the open folder's. The disk isn't touched.
    fn listed(&self, path: &Path) -> Option<PathBuf> {
        let same_name = self.names.get(&name_of(path).to_lowercase()).map(Vec::as_slice).unwrap_or_default();
        // part by part, because Windows takes both / and \
        let lower = |p: &Path| p.components().map(|c| c.as_os_str().to_string_lossy().to_lowercase()).collect::<Vec<_>>();
        let exact = same_name.iter().find(|f| *f == path);
        let found = exact.or_else(|| {
            let wanted = lower(path);
            same_name.iter().find(|f| lower(f) == wanted)
        });
        found.cloned()
    }

    /// The file and heading that the address in `[text](address)` leads to. None for a web address, and
    /// for a heading in the same note.
    fn find_url(&self, url: &str, from: Option<&Path>) -> Option<(PathBuf, String)> {
        if url.is_empty() || url.starts_with(['#', '/']) || url.contains(':') {
            return None;
        }
        let url = percent_decode(url);
        let dir = from.and_then(Path::parent).or(self.root.as_deref())?;
        let at = |p: &str| if on_network(p) { self.listed(&joined(dir, p)) } else { self.at(&joined(dir, p)) };
        if let Some(whole) = at(&url) {
            return Some((whole, String::new()));
        }
        let (file, heading) = parts(&url);
        Some((at(file)?, heading.to_string()))
    }

    /// The file and heading a `Note#Heading` leads to. `#Heading` alone is in the note itself.
    pub fn find(&self, target: &str, from: Option<&Path>) -> Option<(PathBuf, String)> {
        // a file can have a # in its name
        if let Some(whole) = self.resolve(target, from) {
            return Some((whole, String::new()));
        }
        let (note, heading) = parts(target);
        let file = if note.is_empty() { from?.to_path_buf() } else { self.resolve(note, from)? };
        Some((file, heading.to_string()))
    }

    /// A wikilink's address in HTML: the way from the note's folder to the file. None if there's no such
    /// file, or it's the note itself, because the HTML has no anchors for its headings.
    pub fn href(&self, target: &str, from: Option<&Path>) -> Option<String> {
        let (file, _) = self.find(target, from)?;
        if Some(file.as_path()) == from {
            return None;
        }
        let path = relative(from?.parent()?, &file)?;
        // the characters that mean something else in an address
        Some(path.replace('%', "%25").replace('#', "%23").replace('?', "%3F"))
    }
}

/// Where a path is after these renames and moves, oldest first.
pub fn forward(path: &Path, moved: &[(PathBuf, PathBuf)]) -> PathBuf {
    moved.iter().fold(path.to_path_buf(), |p, (from, to)| followed(&p, from, to).unwrap_or(p))
}

/// Where a path was before them.
pub fn back(path: &Path, moved: &[(PathBuf, PathBuf)]) -> PathBuf {
    moved.iter().rev().fold(path.to_path_buf(), |p, (from, to)| followed(&p, to, from).unwrap_or(p))
}

/// Sorts results by folder, then by name.
fn in_order(found: &mut [Found]) {
    found.sort_by_cached_key(|f| (f.folder.to_lowercase(), f.name.to_lowercase()));
}

/// `dir` and a path with `/`, with `.` and `..` worked out as text.
fn joined(dir: &Path, path: &str) -> PathBuf {
    let mut out = dir.to_path_buf();
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                out.pop();
            }
            part => out.push(part),
        }
    }
    out
}

/// Whether a path written in a note can lead to another computer on Windows (`\\server\share`). Just
/// looking whether such a file is there signs in to that computer, and a note can come from anyone, so
/// it's never done without a click. It's the same on every system, because notes are shared between them.
pub fn on_network(path: &str) -> bool {
    let slash = |c| c == '/' || c == '\\';
    // `joined` adds a path part by part, and a part like this takes the place of what came before it
    path.strip_prefix(slash).is_some_and(|p| p.starts_with(slash)) || path.split('/').any(|p| p.starts_with(r"\\"))
}

/// The computer and share of a path that starts with them, as `server\share` in lower case. None for any
/// other path, and for one that could be read in two ways, such as one with a second address inside.
pub fn share(path: &str) -> Option<String> {
    let path = path.replace('/', r"\").to_lowercase();
    let rest = path.strip_prefix(r"\\")?;
    let mut parts = rest.split('\\');
    let (server, share) = (parts.next()?, parts.next()?);
    // `\\?\` and `\\.\` start another kind of path, with the computer further on
    let plain = !server.is_empty() && !share.is_empty() && !matches!(server, "?" | ".") && !rest.contains(r"\\");
    plain.then(|| format!(r"{server}\{share}"))
}

/// How many folders two paths have in common at their start.
fn common(a: &[Component], b: &[Component]) -> usize {
    a.iter().zip(b).take_while(|(a, b)| a == b).count()
}

/// How many folders up and down it is from one folder to another.
fn steps(a: &Path, b: &Path) -> usize {
    let (a, b): (Vec<_>, Vec<_>) = (a.components().collect(), b.components().collect());
    a.len() + b.len() - 2 * common(&a, &b)
}

/// The way from a folder to a file, with `/`. None from one Windows drive to another.
pub fn relative(dir: &Path, file: &Path) -> Option<String> {
    let (a, b): (Vec<_>, Vec<_>) = (dir.components().collect(), file.components().collect());
    let same = common(&a, &b);
    if same == 0 {
        return None;
    }
    let up = std::iter::repeat_n("..".to_string(), a.len() - same);
    Some(up.chain(b[same..].iter().map(|c| c.as_os_str().to_string_lossy().into_owned())).collect::<Vec<_>>().join("/"))
}

/// Keeps the open folder's `Notes`, and reads them again on a thread of its own when files change.
#[derive(Default)]
pub struct Index {
    /// None until the folder's files are listed. Their links come a little later (`Notes::linked`).
    pub notes: Option<Arc<Notes>>,
    /// Goes up with every new list
    pub version: u64,
    /// What was read last
    read: Option<Wanted>,
    job: Option<(Receiver<Notes>, Arc<AtomicBool>)>,
}

/// What an `Index` is asked for.
#[derive(Clone, PartialEq)]
pub struct Wanted {
    pub folder: Option<PathBuf>,
    /// Another number each time the folder's files may have changed
    pub change: u64,
    /// The front matter fields that hold links
    pub fields: Vec<String>,
}

impl Index {
    /// Takes in what's ready, and starts reading if `wanted` isn't what was read last. `wake` is called
    /// from the thread each time there's something new.
    pub fn poll(&mut self, wanted: Wanted, wake: impl Fn() + Send + 'static) {
        while let Some((job, _)) = &self.job {
            match job.try_recv() {
                Ok(notes) => {
                    self.notes = Some(Arc::new(notes));
                    self.version += 1;
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => self.job = None,
            }
        }
        let same_folder = self.read.as_ref().is_some_and(|r| r.folder == wanted.folder);
        // a reading that's under way is finished first, so changes that never stop can't hold it up
        if same_folder && (self.job.is_some() || self.read.as_ref() == Some(&wanted)) {
            return;
        }
        if !same_folder {
            self.stop();
            self.notes = None;
            self.version += 1;
        }
        let same_fields = self.read.as_ref().is_some_and(|r| r.fields == wanted.fields);
        self.read = Some(wanted.clone());
        let Some(root) = wanted.folder else {
            self.notes = Some(Arc::default());
            return;
        };
        let (shown, before) = (self.notes.is_some(), self.notes.clone().filter(|_| same_fields));
        let (out, job) = channel();
        let stop = Arc::new(AtomicBool::new(false));
        self.job = Some((job, stop.clone()));
        std::thread::spawn(move || {
            let mut notes = Notes::list(&root, &stop);
            if !shown {
                // links can be followed while the notes are still being read
                let _ = out.send(notes.clone());
                wake();
            }
            notes.read_links(before.as_deref(), &wanted.fields, &stop);
            let _ = out.send(notes);
            drop(out);
            wake();
        });
    }

    fn stop(&mut self) {
        if let Some((_, stop)) = self.job.take() {
            stop.store(true, Ordering::Relaxed);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The links in some Markdown: their text and where they lead. An image has `!` before it.
    fn links(md: &str) -> Vec<(String, String)> {
        let mut out: Vec<(String, String)> = Vec::new();
        let mut open = false;
        for (ev, _) in events(md) {
            match ev {
                Event::Start(Tag::Link { dest_url, .. }) => {
                    out.push((String::new(), dest_url.to_string()));
                    open = true;
                }
                Event::Start(Tag::Image { dest_url, .. }) => {
                    out.push(("!".into(), dest_url.to_string()));
                    open = true;
                }
                Event::End(TagEnd::Link | TagEnd::Image) => open = false,
                Event::Text(t) if open => out.last_mut().unwrap().0.push_str(&t),
                _ => {}
            }
        }
        out
    }

    #[test]
    fn wikilinks_in_every_form() {
        for (md, text, target) in [
            ("[[Cure Oven]]", "Cure Oven", "Cure Oven"),
            ("[[Cure Oven|the *hot* one]]", "the hot one", "Cure Oven"),
            ("[[Cure Oven#Night shift]]", "Cure Oven", "Cure Oven#Night shift"),
            ("[[#Night shift]]", "Night shift", "#Night shift"),
            ("[[a_b_c *d*]]", "a_b_c *d*", "a_b_c *d*"),
            ("[[Cure\nOven]]", "Cure Oven", "Cure Oven"),
            ("| a |\n|---|\n| [[Cure Oven\\|oven]] |", "oven", "Cure Oven"),
            ("![[photo.PNG]]", "!photo.PNG", "photo.PNG"),
            ("![[Cure Oven#Part]]", "Cure Oven", "Cure Oven#Part"),
            ("[text](a.md)", "text", "a.md"),
            ("![alt](a.png)", "!alt", "a.png"),
        ] {
            assert_eq!(links(md), [(text.to_string(), target.to_string())], "{md:?}");
        }
        for md in ["`[[code]]`", "```\n[[code]]\n```", "[[open", "\\[[no]]", "[[]]"] {
            assert_eq!(links(md), [], "{md:?}");
        }
        // a link that was an image ends as a link, and the image inside it as an image
        let two = events("![[Note|![x](y.png)]] ![z](w.png)");
        let ends: Vec<_> = two.filter_map(|(e, _)| if let Event::End(t @ (TagEnd::Link | TagEnd::Image)) = e { Some(t) } else { None }).collect();
        assert_eq!(ends, [TagEnd::Image, TagEnd::Link, TagEnd::Image]);
        assert_eq!(wikilinks("---\na: \"[[no]]\"\n---\n[[a]] [b](c) ![[d.png]]"), ["a", "d.png"]);
    }

    /// Each thing once, in the note's order. What wasn't looked for isn't called missing.
    #[test]
    fn a_notes_own_links_and_where_they_lead() {
        let dir = std::env::temp_dir().join(format!("pyroxene-outgoing-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("Oven")).unwrap();
        for f in ["Oven/Cure Oven.md", "a.md", "b c.md", "r.pdf"] {
            std::fs::write(dir.join(f), "x\n").unwrap();
        }
        let notes = Notes::list(&dir, &AtomicBool::new(false));
        let md = "---\nrelated: [Cure Oven, Gone]\n---\n[[cure oven#Part]] [[Cure Oven]]\n[x](Oven/Cure%20Oven.md#two)\n[y](b%20c.md) [z](gone.md#one) [z](gone.md)\n\
            [[Gone#Part]] [[a]] [[#Here]] [h](#here)\n[f](Oven) [f](Oven/) ![](r.pdf)\n<https://example.invalid> [e](https://example.invalid) <me@example.invalid>\n\
            [n](%5C%5Cserver%5Cshare%5Cx.md) [t](tel:123) [r](/etc/x)\n";
        let from = dir.join("a.md");
        let got: Vec<_> = notes.outgoing(Some(&from), &note_links(md, &["related".into()])).into_iter().map(|o| {
            let lead = match &o.lead {
                Lead::File(p) => format!("file {}", name_of(p)),
                Lead::Folder(p) => format!("folder {}", name_of(p)),
                other => format!("{other:?}"),
            };
            (lead, o.link.text().to_string(), o.hits.iter().map(|h| h.line).collect::<Vec<_>>())
        }).collect();
        let want: [(&str, &str, &[usize]); 11] = [
            ("file Cure Oven.md", "Cure Oven", &[2, 4, 5]),
            ("Missing", "Gone", &[2, 7]),
            ("file b c.md", "b%20c.md", &[6]),
            ("Missing", "gone.md#one", &[6]),
            ("folder Oven", "Oven", &[8]),
            ("file r.pdf", "r.pdf", &[8]),
            ("Web", "https://example.invalid", &[9]),
            ("Web", "mailto:me@example.invalid", &[9]),
            ("Unknown", "%5C%5Cserver%5Cshare%5Cx.md", &[10]),
            ("Unknown", "tel:123", &[10]),
            ("Unknown", "/etc/x", &[10]),
        ];
        assert_eq!(got, want.map(|(lead, link, lines)| (lead.to_string(), link.to_string(), lines.to_vec())));
        // a new note has no folder of its own, but names still work
        let new = notes.outgoing(None, &note_links("[[Cure Oven]]", &[]));
        assert!(matches!(&new[..], [Outgoing { lead: Lead::File(_), .. }]), "{new:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn link_fields_take_names_paths_and_obsidians_way() {
        let of = |yaml: &str| {
            let mut f = fields(&format!("---\n{yaml}\n---\n"), &["related".into()]);
            f.pop().map(|f| f.links).unwrap_or_default()
        };
        let note = |text: &str, to: &str| (text.to_string(), Link::Note(to.to_string()));
        assert_eq!(of("related: Cure Oven"), [note("Cure Oven", "Cure Oven")]);
        assert_eq!(of("Related: [Cure Oven, research/Costs.md]"), [note("Cure Oven", "Cure Oven"), note("Costs", "research/Costs.md")]);
        assert_eq!(of("related:\n  - \"[[Cure Oven]]\"\n  - \"[[Costs|the costs]]\"\n"), [note("Cure Oven", "Cure Oven"), note("the costs", "Costs")]);
        assert_eq!(of("related: [[Cure Oven]]"), [note("Cure Oven", "Cure Oven")]);
        assert_eq!(of("related: https://a.b/c"), [("https://a.b/c".to_string(), Link::Url("https://a.b/c".into()))]);
        assert_eq!(of("related: 2026"), [note("2026", "2026")]);
        for none in ["related:", "related: []", "related: \"\"", "other: x", "related: [broken"] {
            assert_eq!(of(none), [], "{none}");
        }
    }

    fn notes(files: &[&str]) -> Notes {
        let mut n = Notes { root: Some("/v".into()), ..Default::default() };
        for f in files {
            n.add(f.rsplit('/').next().unwrap(), Path::new("/v").join(f));
        }
        n
    }

    #[test]
    fn a_link_finds_its_file() {
        let n = notes(&["Cure Oven.md", "research/Costs.md", "research/Rev 1.2.md", "log.md", "Oven/log.md", "Oven/Old/log.md", "Washer/log.md", "img/photo.png", "report.typ", "C# notes.md"]);
        let from = |entry: &str, from: &str| {
            let found = n.resolve(entry, Some(&Path::new("/v").join(from)));
            found.map(|p| p.strip_prefix("/v").unwrap().to_string_lossy().replace('\\', "/"))
        };
        for (entry, note, want) in [
            ("cure oven", "research/Costs.md", Some("Cure Oven.md")),
            ("Costs", "log.md", Some("research/Costs.md")),
            ("Rev 1.2", "log.md", Some("research/Rev 1.2.md")),
            ("photo.png", "log.md", Some("img/photo.png")),
            ("report.typ", "log.md", Some("report.typ")),
            ("photo", "log.md", None),
            ("Nothing", "log.md", None),
            ("", "log.md", None),
            // several have the name: the closest one
            ("log", "Oven/a.md", Some("Oven/log.md")),
            ("log", "Oven/Old/a.md", Some("Oven/Old/log.md")),
            ("log", "Washer/Old/a.md", Some("Washer/log.md")),
            ("log", "a.md", Some("log.md")),
            // paths: from the note, then from the open folder
            ("Old/log", "Oven/a.md", Some("Oven/Old/log.md")),
            ("oven/LOG.md", "Washer/a.md", Some("Oven/log.md")),
            ("../Washer/log.md", "Oven/a.md", Some("Washer/log.md")),
            ("/log", "Oven/a.md", Some("log.md")),
            ("log.md", "Oven/a.md", Some("Oven/log.md")),
            ("Costs.md", "Oven/a.md", Some("research/Costs.md")),
            ("Old/Costs", "Oven/a.md", None),
        ] {
            assert_eq!(from(entry, note).as_deref(), want, "{entry} in {note}");
        }
        // a note that isn't saved yet has no folder
        assert_eq!(n.resolve("Costs", None), Some("/v/research/Costs.md".into()));
    }

    #[test]
    fn a_target_has_a_heading() {
        assert_eq!(parts("Note#Part"), ("Note", "Part"));
        assert_eq!(parts("Note#Part#Section"), ("Note", "Section"));
        assert_eq!(parts("#Part"), ("", "Part"));
        assert_eq!(parts("Note"), ("Note", ""));
        let n = notes(&["Note.md", "C# notes.md"]);
        let me = Path::new("/v/me.md");
        assert_eq!(n.find("note#Part", Some(me)), Some(("/v/Note.md".into(), "Part".into())));
        assert_eq!(n.find("#Part", Some(me)), Some((me.into(), "Part".into())));
        assert_eq!(n.find("C# notes", Some(me)), Some(("/v/C# notes.md".into(), String::new())));
        assert!(same_heading("Night *shift*", "night-shift") && same_heading("4 °C", "4 c"));
        assert!(!same_heading("Night shift", "Night") && !same_heading("—", "*"));
    }

    #[test]
    fn html_addresses_go_from_the_notes_folder() {
        let n = notes(&["Oven/log.md", "Costs 100%.md", "C# notes.md"]);
        let href = |t: &str| n.href(t, Some(Path::new("/v/Oven/Old/a.md")));
        assert_eq!(href("log#Part").as_deref(), Some("../log.md"));
        assert_eq!(href("Costs 100%").as_deref(), Some("../../Costs 100%25.md"));
        assert_eq!(href("C# notes").as_deref(), Some("../../C%23 notes.md"));
        assert_eq!((href("gone"), href("#Part")), (None, None));
        assert_eq!(n.href("log", None), None);
    }

    #[test]
    fn addresses_on_another_computer_are_noticed() {
        for yes in [r"\\server\share\x.md", "//server/share/x.md", r"\/server/share/x.md", r"/\server\share\x.md", r"a/\\server\share\x.md", r"C:/\\server\x.md"] {
            assert!(on_network(yes), "{yes}");
        }
        for yes in [r"\\?\UNC\server\share\x.md", r"\\.\UNC\server\share\x.md", r"\\/server/share/x.md"] {
            assert!(on_network(yes), "{yes}");
        }
        for no in ["", "/", "a.md", "../a.md", "/a.md", "a//b.md", r"a\b.md", r"\a.md", "C:/a.md", r"C:\a.md", "é/ü.md"] {
            assert!(!on_network(no), "{no}");
        }
    }

    #[test]
    fn the_share_of_an_address_is_never_a_guess() {
        for same in [r"\\Server\Share\x.md", "//server/share/a/../x.md", r"\/server/share", r"\\server\share\"] {
            assert_eq!(share(same).as_deref(), Some(r"server\share"), "{same}");
        }
        for no in [
            r"\\evil\share\\server\share\x.md", r"\\server\share/\\evil\share\x.md", r"a/\\server\share\x.md", r"\\?\UNC\server\share\x.md",
            r"\\.\UNC\server\share", r"\\\server\share", r"\\server", r"\\server\", "a.md", "/a/b.md", r"C:\a\b.md", "",
        ] {
            assert_eq!(share(no), None, "{no}");
        }
    }

    /// Working out where a link leads mustn't open anything on another computer: nobody clicked it, and
    /// Windows signs in there.
    #[test]
    fn a_link_to_another_computer_isnt_looked_for() {
        let dir = std::env::temp_dir().join(format!("pyroxene-links-network-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let (share, address) = crate::test_util::network_folder(&dir);
        std::fs::create_dir_all(dir.join("a")).unwrap();
        std::fs::write(share.join("x.md"), "x").unwrap();
        std::fs::write(dir.join("a").join("y.md"), "x").unwrap();
        // the same from a folder in between, where Windows takes the address all the same
        if cfg!(not(windows)) {
            std::fs::create_dir_all(dir.join("a").join(&address)).unwrap();
            std::fs::write(dir.join("a").join(&address).join("x.md"), "x").unwrap();
        }
        let (n, from) = (notes(&[]), dir.join("note.md"));
        let lead = |url: String| n.lead(&Link::Url(url), Some(&from));
        assert!(lead("a/y.md".into()).is_some());
        for plain in [format!("{address}/x.md"), format!("a/{address}/x.md"), format!("{address}/x.md#Part")] {
            assert_eq!(lead(plain.clone()), None);
            assert_eq!(lead(plain.replace('\\', "%5C")), None);
        }
        let _ = std::fs::remove_dir_all(&dir);

        // a file that's in the open folder's list is known without looking for it
        let there = joined(&dir, &format!("{address}/x.md"));
        let mut n = Notes::default();
        n.add("x.md", there.clone());
        assert_eq!(n.lead(&Link::Url(format!("{address}/x.md")), Some(&from)), Some((there, String::new())));
    }

    /// Files on disk: what Git ignores isn't found by name, but a path to it works, and so does a note
    /// from outside the folder.
    #[test]
    fn the_index_follows_the_folder() {
        let dir = std::env::temp_dir().join(format!("pyroxene-links-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let write = |f: &str| {
            let f = dir.join(f);
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            std::fs::write(f, "x").unwrap();
        };
        for f in ["v/a.md", "v/out/made.md", "else/b.md", "else/c.md"] {
            write(f);
        }
        std::fs::write(dir.join("v/.gitignore"), "out/\n").unwrap();
        let root = dir.join("v");
        let mut index = Index::default();
        let wait = |index: &mut Index, change| {
            let start = std::time::Instant::now();
            let wanted = || Wanted { folder: Some(root.clone()), change, fields: vec!["related".into()] };
            index.poll(wanted(), || {});
            while index.job.is_some() {
                assert!(start.elapsed().as_secs() < 30);
                std::thread::sleep(std::time::Duration::from_millis(2));
                index.poll(wanted(), || {});
            }
            index.notes.clone().unwrap()
        };
        let n = wait(&mut index, 1);
        let a = root.join("a.md");
        assert_eq!(n.resolve("a", None), Some(a.clone()));
        assert_eq!(n.resolve("made", Some(&a)), None);
        assert_eq!(n.resolve("out/made", Some(&a)), Some(root.join("out").join("made.md")));
        assert_eq!(n.resolve("c", Some(&dir.join("else").join("b.md"))), Some(dir.join("else").join("c.md")));
        write("v/new.md");
        let version = index.version;
        assert_eq!(wait(&mut index, 1).resolve("new", None), None, "nothing said the files changed");
        assert_eq!(wait(&mut index, 2).resolve("new", None), Some(root.join("new.md")));
        assert!(index.version > version);
        index.poll(Wanted { folder: None, change: 2, fields: vec![] }, || {});
        assert_eq!(index.notes.as_ref().unwrap().resolve("a", None), None, "no folder is open");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_notes_links_know_their_place() {
        let md = "\u{feff}---\r\ntitle: x\r\nRelated:\r\n  - Cure Oven\r\n  - \"[[Costs|the costs]]\"\r\n---\r\n\r\n4 °C in [[Cure Oven|it]] and [b](c%20d.md)\r\n![[photo.png]] `[[no]]`\r\n";
        let got: Vec<_> = note_links(md, &["related".into()]).into_iter().map(|l| (l.link.text().to_string(), l.hit.line, l.hit.col, l.hit.len, l.hit.text)).collect();
        let want = [
            ("Cure Oven", 4, 4, 9, "Related: Cure Oven"),
            ("Costs", 5, 7, 5, "Related: Costs"),
            ("Cure Oven", 8, 8, 16, "4 °C in [[Cure Oven|it]] and [b](c%20d.md)"),
            ("c%20d.md", 8, 29, 13, "… [[Cure Oven|it]] and [b](c%20d.md)"),
            ("photo.png", 9, 0, 14, "![[photo.png]] `[[no]]`"),
        ];
        for (g, w) in got.iter().zip(&want) {
            assert_eq!((g.0.as_str(), g.1, g.2, g.3), (w.0, w.1, w.2, w.3));
        }
        assert_eq!(got.len(), want.len());
        assert_eq!((got[0].4.as_str(), got[2].4.as_str()), (want[0].4, want[2].4));
        // the same name twice, on one line
        let twice = note_links("---\nrelated: [a, b, a]\n---\n", &["related".into()]);
        assert_eq!(twice.iter().map(|l| (l.hit.line, l.hit.col)).collect::<Vec<_>>(), [(2, 10), (2, 13), (2, 16)]);
        // YAML can write a name in a way that isn't found again
        let odd = note_links("---\nrelated: \"caf\\u00e9\"\n---\n", &["related".into()]);
        assert_eq!((odd[0].link.text(), odd[0].hit.line, odd[0].hit.len), ("café", 2, 0));
        // a link over a line break is marked to the end of its first line
        let long = note_links("see [[Cure\nOven]]\n", &[]);
        assert_eq!((long[0].hit.line, long[0].hit.col, long[0].hit.len), (1, 4, 6));
    }

    /// Links of every kind, read from disk, and read again when one note changes.
    #[test]
    fn backlinks_follow_the_notes() {
        let dir = std::env::temp_dir().join(format!("pyroxene-backlinks-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let write = |f: &str, text: &str| {
            let f = dir.join(f);
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            std::fs::write(f, text).unwrap();
        };
        write("Oven/Cure Oven.md", "# Cure Oven\n[[Cure Oven]] itself, and [[#Part]]\n");
        write("b.md", "---\ntitle: Note B\nrelated: [Cure Oven]\n---\ntext\n\n[[cure oven#Part|x]] and [[Cure Oven]] again\n");
        write("A.md", "[the oven](Oven/Cure%20Oven.md#part)\n[web](https://a.b/Cure%20Oven.md) [[Gone]]\n");
        write("Oven/c.md", "![[Cure Oven]]\n`[[Cure Oven]]`\n![](../img/photo.png)\n");
        write("img/photo.png", "x");
        let stop = AtomicBool::new(false);
        let fields = ["related".to_string()];
        let read = |before: Option<&Notes>| {
            let mut n = Notes::list(&dir, &stop);
            n.read_links(before, &fields, &stop);
            n
        };
        let rows = |n: &Notes, target: &str, edited: &[(PathBuf, Source)]| -> Vec<(String, Vec<usize>)> {
            let found = n.backlinks(&dir.join(target), edited);
            found.iter().map(|f| (format!("{}/{}", f.folder, f.name), f.hits.iter().map(|h| h.line).collect())).collect()
        };
        let row = |name: &str, lines: &[usize]| (name.to_string(), lines.to_vec());
        let n = read(None);
        let oven = "Oven/Cure Oven.md";
        assert_eq!(rows(&n, oven, &[]), [row("/A.md", &[1]), row("/b.md", &[3, 7]), row("Oven/c.md", &[1])]);
        assert_eq!(rows(&n, "img/photo.png", &[]), [row("Oven/c.md", &[3])]);
        assert_eq!(rows(&n, "b.md", &[]), []);
        assert_eq!(n.backlinks(&dir.join(oven), &[])[1].title.as_deref(), Some("Note B"));

        // unsaved text counts instead of the file
        let edited = [(dir.join("A.md"), Source::of("no more\n", &fields)), (dir.join("Oven/Cure Oven.md"), Source::of("[[b]]", &fields))];
        assert_eq!(rows(&n, oven, &edited), [row("/b.md", &[3, 7]), row("Oven/c.md", &[1])]);
        assert_eq!(rows(&n, "b.md", &edited), [row("Oven/Cure Oven.md", &[1])]);

        // one note changes and a closer "Cure Oven" appears: only what changed is read again
        write("b.md", "nothing here now\n");
        write("Cure Oven.md", "x");
        let again = read(Some(&n));
        assert!(Arc::ptr_eq(&n.sources[&dir.join("A.md")], &again.sources[&dir.join("A.md")]));
        assert!(!Arc::ptr_eq(&n.sources[&dir.join("b.md")], &again.sources[&dir.join("b.md")]));
        assert_eq!(rows(&again, oven, &[]), [row("/A.md", &[1]), row("Oven/c.md", &[1])]);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
