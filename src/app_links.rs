//! Links between notes in the window: following one, what the preview shows of them, and the sidebar's
//! Backlinks tab (what links to a note, and what it links to), and updating links after a rename. Which file a link means, and which notes link to
//! one, is `links.rs`; what a rename changes is `relink.rs`.

use crate::app::*;
use crate::app_search::{count, plain, put, Row, PAUSE};
use crate::code_colours::Language;
use crate::links::{self, Lead, Link, Outgoing, Source, Wanted};
use crate::folder::{is_document, name_of};
use crate::markup;
use crate::pictures;
use crate::preview::{self, Block, Span, Style};
use crate::publish::writer::percent_decode;
use crate::relink::Rewrite;
use crate::search::{Found, Place};
use egui::{Context, RichText, Ui};
use std::collections::{HashMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// A row's menu lists this many of the lines its links are on.
const MOST_LINES: usize = 12;

/// What a `PreviewLinks` was worked out from. If any of it is different now, it's done again.
#[derive(PartialEq)]
struct Of {
    /// The key of the text
    text: u64,
    doc: u64,
    path: Option<PathBuf>,
    folder: Option<PathBuf>,
    /// `Index::version`
    notes: u64,
    fields: Vec<String>,
}

/// What the preview shows of a note's links, besides the text.
#[derive(Default)]
pub(crate) struct PreviewLinks {
    of: Option<Of>,
    /// The front matter's link fields, a line for each
    pub(crate) rows: Vec<Block>,
    /// Links to notes that aren't there
    pub(crate) broken: Arc<HashSet<String>>,
    /// The files of the note's images
    pub(crate) images: Arc<HashMap<Link, PathBuf>>,
}

/// The links in the editor's text, for a click there. They're found when the mouse needs them, and again
/// once the text has changed.
#[derive(Default)]
pub(crate) struct EditorLinks {
    /// The key of the text and the link fields
    of: Option<u64>,
    /// Where each is in the text, in bytes
    found: Vec<(Range<usize>, Link)>,
}

impl EditorLinks {
    /// The link that character `ch` of a note is part of, and the link's first and last characters.
    pub(crate) fn at(&mut self, text: &str, fields: &[String], ch: usize) -> Option<(Range<usize>, Link)> {
        let key = hash_str(text, &fields.join("\n"));
        if self.of != Some(key) {
            // a picture or a PDF doesn't open in a tab, and a link can't start its own program yet (TODO.md)
            let opens = |l: &Link| links::on_web(l) || !is_document(Path::new(links::parts(l.text()).0));
            self.found = links::note_links(text, fields).into_iter().filter(|l| opens(&l.link)).map(|l| (l.range, l.link)).collect();
            self.of = Some(key);
        }
        let at = markup::byte_of(text, ch);
        // a picture inside a link comes after the link it's in
        let (bytes, link) = self.found.iter().find(|(r, _)| r.contains(&at))?;
        let start = markup::char_count(&text[..bytes.start]);
        Some((start..start + markup::char_count(&text[bytes.clone()]), link.clone()))
    }
}

/// What the Backlinks tab lists.
#[derive(Default)]
pub(crate) struct Backlinks {
    /// The file, the `Index::version`, and the unsaved text of other notes that this is for
    of: Option<(PathBuf, u64, u64)>,
    found: Vec<Found>,
}

/// What the Backlinks tab lists under that: where the note's own links lead.
#[derive(Default)]
pub(crate) struct OutgoingLinks {
    /// The `Doc::id`, the key of its text and the link fields, its path, and the `Index::version` that this is for
    of: Option<(u64, u64, Option<PathBuf>, u64)>,
    found: Vec<Outgoing>,
}

impl App {
    /// Keeps the list of files that links can lead to up to date.
    pub(crate) fn poll_links(&mut self, ctx: &Context) {
        let ctx = ctx.clone();
        let wanted = Wanted { folder: self.s.folder.clone(), change: self.folders.changes, fields: self.s.link_fields.clone() };
        self.links.poll(wanted, move || ctx.request_repaint());
    }

    /// Gives a wikilink's address in the HTML of document `i`.
    pub(crate) fn hrefs(&self, i: Option<usize>) -> impl Fn(&str) -> Option<String> {
        let (notes, from) = (self.links.notes.clone(), i.and_then(|i| self.docs[i].path.clone()));
        move |target| notes.as_ref()?.href(target, from.as_deref())
    }

    /// Works out `pv_links` for the preview of document `i`, if anything it depends on changed. `text`
    /// is the key of the text that's shown.
    pub(crate) fn update_preview_links(&mut self, i: usize, text: u64) {
        let d = &self.docs[i];
        let of = Of { text, doc: d.id, path: d.path.clone(), folder: self.s.folder.clone(), notes: self.links.version, fields: self.s.link_fields.clone() };
        if self.pv_links.of.as_ref() == Some(&of) {
            return;
        }
        let fields = links::fields(&d.text, &self.s.link_fields);
        let mut broken = HashSet::new();
        // until the folder has been read, nobody knows which notes are missing
        if let Some(notes) = &self.links.notes {
            let named = fields.iter().flat_map(|f| &f.links).filter_map(|(_, l)| if let Link::Note(n) = l { Some(n.clone()) } else { None });
            let from = d.path.as_deref();
            let there = |t: &String| links::parts(t).0.is_empty() || notes.find(t, from).is_some();
            broken = links::wikilinks(&d.text).into_iter().chain(named).filter(|t| !there(t)).collect();
        }
        let images = pictures::files(&d.text, d.path.as_deref(), self.s.folder.as_deref(), self.links.notes.as_deref());
        self.pv_links = PreviewLinks { of: Some(of), rows: fields.iter().map(field_row).collect(), broken: Arc::new(broken), images: Arc::new(images) };
    }

    /// Asks before `then` opens any of these `paths`, as they're written in the note `from`, that are on
    /// another computer: Windows signs in there, and a note can come from anyone and hide the address
    /// behind other text. Returns whether it asked, and then `then` waits for the answer. It doesn't ask
    /// about the share the open folder or the note is on, because that one is in use already.
    pub(crate) fn ask_other_computer(&mut self, from: Option<&Path>, paths: Vec<String>, then: Cmd) -> bool {
        let share = |p: &Path| links::share(&p.to_string_lossy());
        let ours: Vec<String> = [self.s.folder.as_deref(), from].into_iter().flatten().filter_map(share).collect();
        let known = |p: &String| self.network_ok.contains(p) || links::share(p).is_some_and(|s| ours.contains(&s));
        let far: Vec<String> = paths.into_iter().filter(|p| links::on_network(p) && !known(p)).collect();
        if far.is_empty() {
            return false;
        }
        self.dialog = Some(Dialog::OtherComputer { paths: far, then: Box::new(then) });
        true
    }

    /// `Cmd::FollowLink`: opens what a link in document `doc` leads to.
    pub(crate) fn follow_link(&mut self, ctx: &Context, doc: u64, link: &Link) {
        let Some(from) = self.docs.iter().find(|d| d.id == doc).map(|d| d.path.clone()) else { return };
        let (target, heading) = match link {
            Link::Url(url) => {
                if links::on_web(link) {
                    return ctx.open_url(egui::OpenUrl::new_tab(url));
                }
                let path = percent_decode(url);
                let again = Cmd::FollowLink { doc, link: link.clone() };
                if self.ask_other_computer(from.as_deref(), vec![path.clone()], again) {
                    return;
                }
                let base = from.as_deref().and_then(Path::parent).or(self.s.folder.as_deref());
                let whole = base.map(|b| b.join(&path)).filter(|p| p.exists());
                match (whole, links::parts(&path)) {
                    (Some(whole), _) if !path.is_empty() => (Some(whole), String::new()),
                    (_, ("", heading)) => (None, heading.to_string()),
                    (_, (file, heading)) => match base.map(|b| b.join(file)) {
                        Some(p) if p.exists() => (Some(p), heading.to_string()),
                        Some(p) => return self.set_status(format!("The link leads to a file that isn't there: {}", p.display()), true),
                        None => return self.set_status("Save the document or open a folder to follow this link", true),
                    },
                }
            }
            Link::Note(target) => {
                let Some(notes) = self.links.notes.clone() else {
                    return self.set_status("Still reading the folder. Try the link again in a moment", false);
                };
                match (links::parts(target), notes.find(target, from.as_deref())) {
                    (("", heading), None) => (None, heading.to_string()),
                    (_, Some((file, heading))) => (Some(file), heading),
                    ((note, _), None) => return self.set_status(format!("There's no note called \"{note}\""), true),
                }
            }
        };
        match target {
            Some(p) if p.is_dir() => return self.open_path(&p),
            Some(p) => {
                self.open_path(&p);
                // it may not have opened, and then the other note stays as it is
                let p = full_path(&p);
                if self.active.and_then(|i| self.docs[i].path.as_ref()) != Some(&p) {
                    return;
                }
            }
            None => self.run(ctx, Cmd::ActivateDoc(doc)),
        }
        if let Some(d) = self.active.map(|i| &self.docs[i]).filter(|_| !heading.is_empty()) {
            let headings = preview::outline(&d.text, Language::of(d.path.as_deref())).unwrap_or_default();
            match headings.iter().find(|(_, text, _)| links::same_heading(text, &heading)) {
                Some((_, _, line)) => self.run(ctx, Cmd::GotoLineNumber(*line)),
                None => self.set_status(format!("{} has no heading \"{heading}\"", d.title), true),
            }
        }
    }
}

/// The Backlinks tab.
impl App {
    pub(crate) fn backlinks_panel(&mut self, ui: &mut Ui) {
        if self.panel_header(ui, "Backlinks").contains(&"close") {
            self.s.show_sidebar = false;
        }
        let note = self.update_backlinks();
        ui.label(RichText::new(note).size(12.0).color(self.chrome().text_dim));
        self.update_outgoing(ui.ctx());
        let (found, out) = (std::mem::take(&mut self.backlinks.found), std::mem::take(&mut self.outgoing.found));
        let rows = self.outgoing_rows(&out);
        self.result_rows(ui, &found, rows);
        (self.backlinks.found, self.outgoing.found) = (found, out);
    }

    /// Works out what the active note links to, if anything it depends on changed. Its text counts as it is in the
    /// editor, saved or not.
    fn update_outgoing(&mut self, ctx: &Context) {
        let note = self.active.map(|i| &self.docs[i]).filter(|d| Language::of(d.path.as_deref()) == Language::Markdown);
        let (Some(d), Some(notes)) = (note, &self.links.notes) else {
            self.outgoing = OutgoingLinks::default();
            return;
        };
        let now = (d.id, hash_str(&d.text, &self.s.link_fields.join("\n")), d.path.clone(), self.links.version);
        if self.outgoing.of.as_ref() == Some(&now) {
            return;
        }
        // while someone is writing, the list waits for a pause
        let since = self.last_edit.elapsed();
        if since < PAUSE && self.outgoing.of.as_ref().is_some_and(|of| of.0 == d.id) {
            return ctx.request_repaint_after(PAUSE - since);
        }
        let found = notes.outgoing(d.path.as_deref(), &links::note_links(&d.text, &self.s.link_fields));
        self.outgoing = OutgoingLinks { of: Some(now), found };
    }

    /// The rows for what the active note links to: files first, then web addresses.
    fn outgoing_rows<'a>(&self, out: &'a [Outgoing]) -> Vec<Row<'a>> {
        let Some(&(doc, ..)) = self.outgoing.of.as_ref() else { return Vec::new() };
        let title = self.doc_index(doc).map_or("", |i| self.docs[i].title.as_str());
        let (web, files): (Vec<_>, Vec<_>) = out.iter().partition(|o| o.lead == Lead::Web);
        let missing = files.iter().filter(|o| o.lead == Lead::Missing).count();
        // an empty row sets the parts of the list apart
        let gap = || Row::Heading(String::new());
        let mut rows = vec![gap(), Row::Heading(match (files.len(), missing) {
            (0, _) if web.is_empty() => format!("{title} has no links"),
            (0, _) => format!("{title} links to no files"),
            (n, 0) => format!("{title} links to {}", count(n, "file")),
            (n, missing) => format!("{title} links to {}, {missing} missing", count(n, "file")),
        })];
        rows.extend(files.into_iter().map(|o| Row::Out(doc, o)));
        if !web.is_empty() {
            let n = if web.len() == 1 { "1 web address".to_string() } else { format!("{} web addresses", web.len()) };
            rows.extend([gap(), Row::Heading(n)]);
            rows.extend(web.into_iter().map(|o| Row::Out(doc, o)));
        }
        rows
    }

    /// Something the document `doc` links to. A click opens it, and the menu shows where the links are.
    pub(crate) fn outgoing_row(&mut self, ui: &mut Ui, r: egui::Rect, resp: egui::Response, doc: u64, o: &Outgoing) {
        let c = self.chrome();
        // `my%20note.md` is easier to read without the %20
        let written = &match &o.link {
            Link::Url(url) if o.lead != Lead::Web => percent_decode(url),
            other => other.text().to_string(),
        };
        let root = self.s.folder.as_deref();
        // the name, what's dimmed after it, and all of it for the tooltip
        let (name, more, whole) = match &o.lead {
            Lead::File(p) | Lead::Folder(p) => {
                let folder = p.parent().map(|d| root.and_then(|r| d.strip_prefix(r).ok()).unwrap_or(d).to_string_lossy().replace('\\', "/"));
                (name_of(p), folder.unwrap_or_default(), p.display().to_string())
            }
            Lead::Missing => (links::parts(written).0.to_string(), "isn't there".into(), format!("There's no file for {written}")),
            Lead::Web => {
                let short = ["https://", "http://", "mailto:"].iter().find_map(|s| written.strip_prefix(s)).unwrap_or(written.as_str());
                (short.trim_end_matches('/').to_string(), String::new(), written.to_string())
            }
            Lead::Unknown => (written.to_string(), "not checked".into(), format!("{written}\nPyroxene doesn't look for this one until you click it")),
        };
        let at = egui::pos2(r.left() + 4.0, r.center().y);
        match &o.lead {
            Lead::Web | Lead::Unknown => self.ui_icons.paint(ui, if o.lead == Lead::Web { "globe" } else { "link" }, at + egui::vec2(8.0, 0.0), 14.0, c.text_dim),
            Lead::Folder(_) => self.row_icon(ui, at, crate::file_icons::for_folder(&name), false),
            _ => self.row_icon(ui, at, crate::file_icons::for_file(&name), false),
        }
        let right = r.width() - 6.0;
        let color = if o.lead == Lead::Missing { c.error_red } else { c.text };
        let x = 28.0 + put(ui, r, 28.0, egui::Align2::LEFT_CENTER, plain(&name, 13.0, color), right - 28.0) + 8.0;
        put(ui, r, x, egui::Align2::LEFT_CENTER, plain(&more, 12.0, c.text_dim), right - x);
        let resp = resp.on_hover_text(whole);
        let open = match &o.lead {
            // its name is in the row, so it's the same as a click on it in the folder browser
            Lead::File(p) if !crate::folder::is_text_file(p) => Cmd::OpenOutside(p.clone()),
            _ => Cmd::FollowLink { doc, link: o.link.clone() },
        };
        if resp.clicked() {
            self.queue.push(open.clone());
        }
        let queue = &mut self.queue;
        resp.context_menu(|ui| {
            if ui.button("Open").clicked() {
                queue.push(open);
                ui.close();
            }
            for h in o.hits.iter().take(MOST_LINES) {
                let label = if o.hits.len() == 1 { "Show in Text".to_string() } else { format!("Show in Text, Line {}", h.line) };
                if ui.button(label).clicked() {
                    queue.push(Cmd::OpenResult { place: Place::Tab(doc), hit: Some(h.clone()) });
                    ui.close();
                }
            }
        });
    }

    /// Works out the active note's backlinks, if anything they depend on changed, and says in words what
    /// there is.
    fn update_backlinks(&mut self) -> String {
        let nothing = match self.active.map(|i| &self.docs[i]) {
            None => Some("Open a note to see which notes link to it"),
            Some(_) if self.s.folder.is_none() => Some("Open a folder to see which of its notes link to this one"),
            Some(d) if d.path.is_none() => Some("Save this note first, so that others can link to it"),
            Some(_) if !self.links.notes.as_ref().is_some_and(|n| n.linked) => Some("Reading the folder..."),
            Some(_) => None,
        };
        let (Some(d), Some(notes), None) = (self.active.map(|i| &self.docs[i]), self.links.notes.clone(), nothing) else {
            self.backlinks = Backlinks::default();
            return nothing.unwrap_or_default().into();
        };
        let path = d.path.clone().unwrap_or_default();
        // the note itself doesn't count, so typing in it changes nothing here
        let edited = || self.docs.iter().filter(|o| o.dirty && o.id != d.id).filter_map(|o| Some((o.path.clone()?, &o.text)));
        let mut hasher = DefaultHasher::new();
        edited().for_each(|e| e.hash(&mut hasher));
        let now = (path, self.links.version, hasher.finish());
        if self.backlinks.of.as_ref() != Some(&now) {
            let sources: Vec<_> = edited().map(|(p, text)| (p, Source::of(text, &self.s.link_fields))).collect();
            self.backlinks = Backlinks { found: notes.backlinks(&now.0, &sources), of: Some(now) };
        }
        let title = &self.docs[self.active.unwrap_or(0)].title;
        match self.backlinks.found.len() {
            0 => format!("No note links to {title}"),
            1 => format!("1 note links to {title}"),
            n => format!("{} link to {title}", count(n, "note")),
        }
    }
}

/// Updating links after a rename or move.
impl App {
    /// Looks for links that no longer lead where they did, now that `from` has become `to`.
    pub(crate) fn find_moved_links(&mut self, ctx: &Context, from: &Path, to: &Path) {
        let Some(root) = self.s.folder.clone() else { return };
        if matches!(self.dialog, Some(Dialog::UpdateLinks(_))) {
            // it's asked again, about both
            self.dialog = None;
        } else if !self.relinker.busy() {
            self.relinker.clear();
        }
        self.relinker.moves.push((from.to_path_buf(), to.to_path_buf()));
        let tabs = self.docs.iter().filter(|d| d.dirty).filter_map(|d| Some((d.path.clone()?, d.text.clone()))).collect();
        let ctx = ctx.clone();
        self.relinker.start(root, tabs, self.links.notes.clone(), self.s.link_fields.clone(), move || ctx.request_repaint());
    }

    /// Asks about the links that were found, once no other dialog is open.
    pub(crate) fn poll_moved_links(&mut self) {
        if self.dialog.is_some() {
            return;
        }
        match self.relinker.poll(self.s.folder.as_deref()) {
            Some(plan) if plan.is_empty() => self.relinker.clear(),
            Some(plan) => self.dialog = Some(Dialog::UpdateLinks(plan)),
            None => {}
        }
    }

    /// Changes the links. A note with unsaved text is changed in its tab, and stays unsaved.
    pub(crate) fn update_moved_links(&mut self, plan: &[Rewrite]) {
        self.relinker.clear();
        let (mut links, mut notes, mut left) = (0, 0, 0);
        let mut failed = Vec::new();
        for r in plan {
            let tab = self.docs.iter().position(|d| d.path.as_ref() == Some(&r.path));
            let (changed, cant) = if let Some(i) = tab.filter(|i| self.docs[*i].dirty) {
                let (text, changed, cant) = r.apply(&self.docs[i].text, &self.s.link_fields);
                self.docs[i].text = text;
                self.last_edit = std::time::Instant::now();
                (changed, cant)
            } else {
                // read again: it may have changed since the question was asked
                let done = std::fs::read_to_string(&r.path).and_then(|md| {
                    let (text, changed, cant) = r.apply(&md, &self.s.link_fields);
                    if changed > 0 {
                        write_atomic(&r.path, text.as_bytes())?;
                    }
                    Ok((changed, cant))
                });
                match done {
                    Ok(done) => {
                        if let Some(i) = tab {
                            self.reload_doc(i);
                        }
                        done
                    }
                    Err(e) => {
                        failed.push(format!("{}: {e}", r.path.display()));
                        continue;
                    }
                }
            };
            links += changed;
            notes += usize::from(changed > 0);
            left += cant.len();
        }
        self.folders.refresh();
        self.search.changed = true;
        let folder = self.s.folder.clone();
        self.git.refresh(folder.as_deref());
        let mut said = format!("Updated {} in {}", count(links, "link"), count(notes, "note"));
        if left > 0 {
            said += &format!(". {} couldn't be updated", count(left, "link"));
        }
        self.set_status(said, left > 0 || !failed.is_empty());
        if !failed.is_empty() {
            self.dialog = Some(Dialog::Info("Update Links".into(), format!("The links in these notes couldn't be updated:\n\n{}", failed.join("\n"))));
        }
    }

    /// What was renamed or moved, in words.
    pub(crate) fn moved_in_words(&self) -> String {
        match self.relinker.moves.as_slice() {
            [(from, to)] if from.parent() == to.parent() => format!("{} is now {}.", name_of(from), name_of(to)),
            [(from, to)] => format!("{} is now in {}.", name_of(from), to.parent().map(name_of).unwrap_or_default()),
            _ => "Several files were renamed or moved.".into(),
        }
    }
}

/// A link field as a line of the preview: `Related: Cure Oven · Cost Estimates`.
fn field_row(f: &links::Field) -> Block {
    let small = Style { small: true, ..Default::default() };
    let mut name = f.name.replace(['-', '_'], " ");
    if let Some(first) = name.get(..1) {
        name = first.to_uppercase() + &name[1..];
    }
    let mut spans = vec![Span { text: format!("{name}: "), style: small.clone() }];
    for (n, (text, link)) in f.links.iter().enumerate() {
        if n > 0 {
            spans.push(Span { text: " · ".into(), style: small.clone() });
        }
        spans.push(Span { text: text.clone(), style: Style { link: Some(link.clone()), ..small.clone() } });
    }
    Block::Para(spans)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app_ui::tests::Window;
    use egui::PointerButton;

    fn window(name: &str, files: &[(&str, &str)]) -> Window {
        let mut w = Window::with(name, &files.iter().map(|(f, _)| *f).collect::<Vec<_>>());
        for (f, text) in files {
            std::fs::write(w.dir.join(f), text).unwrap();
        }
        // the first frame may have read them already, and nothing watches the folder in tests
        w.app.folders.refresh();
        w
    }

    /// Draws frames until the folder's files are known.
    fn wait(w: &mut Window) -> Vec<(String, egui::Rect)> {
        let start = std::time::Instant::now();
        while w.app.links.notes.is_none() {
            assert!(start.elapsed().as_secs() < 30, "the folder wasn't read");
            std::thread::sleep(std::time::Duration::from_millis(2));
            w.frame(vec![]);
        }
        w.frame(vec![])
    }

    /// The active tab, the line its cursor is on, and the status.
    fn now(w: &Window) -> (String, String, String) {
        let d = &w.app.docs[w.app.active.unwrap()];
        let at = get_sel(&w.ctx, d.editor_id(), usize::MAX).0;
        let line = d.text.chars().take(at).filter(|c| *c == '\n').count();
        (d.title.clone(), d.text.lines().nth(line).unwrap_or("").to_string(), w.app.status.clone())
    }

    #[test]
    fn links_in_the_preview_open_their_notes() {
        let mut w = window(
            "links-preview",
            &[
                ("Oven/a.md", "---\nrelated: [Costs, Gone]\n---\n[[Cure Oven#Night shift|the oven]]\n\n[[Nowhere]]\n"),
                ("Cure Oven.md", "# Cure Oven\n\ntext\n\n## Night *shift*\n\nmore\n"),
                ("research/Costs.md", "# Costs\n"),
            ],
        );
        let a = w.dir.join("Oven").join("a.md");
        w.app.open_path(&a);
        let drawn = wait(&mut w);
        let broken = &w.app.pv_links.broken;
        assert_eq!((broken.len(), broken.contains("Gone"), broken.contains("Nowhere")), (2, true, true));
        w.click(Window::at(&drawn, "the oven"), PointerButton::Primary);
        assert_eq!((now(&w).0.as_str(), now(&w).1.as_str()), ("Cure Oven.md", "## Night *shift*"));
        // the link field, on a line of its own above the note
        w.app.open_path(&a);
        w.frame(vec![]);
        let drawn = w.frame(vec![]);
        let row = drawn.iter().find(|(t, _)| t == "Related: Costs · Gone").expect("the link field is shown").1;
        assert!(row.bottom() < Window::at(&drawn, "the oven").y);
        w.click(row.left_center() + egui::vec2(row.width() * 0.6, 0.0), PointerButton::Primary);
        assert_eq!(now(&w).0, "Costs.md");
        // the note is made, and the link isn't broken any more
        w.app.open_path(&a);
        std::fs::write(w.dir.join("Nowhere.md"), "x").unwrap();
        w.app.folders.refresh();
        let start = std::time::Instant::now();
        while w.app.pv_links.broken.contains("Nowhere") {
            assert!(start.elapsed().as_secs() < 30, "still broken");
            std::thread::sleep(std::time::Duration::from_millis(2));
            w.frame(vec![]);
        }
    }

    /// A link to another computer shows its real address first. Cancel opens nothing, Open goes on, and
    /// the next click asks again.
    #[test]
    fn a_link_to_another_computer_asks_first() {
        let mut w = window("links-network", &[("a.md", "one\n")]);
        let (share, address) = crate::test_util::network_folder(&w.dir);
        std::fs::write(share.join("far.md"), "far\n").unwrap();
        w.app.open_path(&w.dir.join("a.md"));
        wait(&mut w);
        let id = w.app.docs[0].id;
        let link = Link::Url(format!("{address}/far.md").replace('\\', "%5C"));
        for button in ["Cancel", "Open", "Cancel"] {
            w.app.run(&w.ctx.clone(), Cmd::ActivateDoc(id));
            w.app.set_status("", false);
            let tabs = w.app.docs.len();
            w.app.queue.push(Cmd::FollowLink { doc: id, link: link.clone() });
            w.frame(vec![]);
            let drawn = w.frame(vec![]);
            assert!(drawn.iter().any(|(t, _)| *t == format!("{address}/far.md")), "{drawn:?}");
            assert_eq!((w.app.docs.len(), w.app.status.as_str()), (tabs, ""));
            w.click(Window::at(&drawn, button), PointerButton::Primary);
            w.frame(vec![]);
            assert!(w.app.dialog.is_none() && w.app.network_ok.is_empty());
            if button == "Cancel" {
                assert_eq!((w.app.docs.len(), w.app.status.as_str()), (tabs, ""));
            } else if cfg!(windows) {
                // only an administrator can open this computer's own share
                assert!(w.app.docs.len() == 2 || w.app.status.starts_with("The link leads to a file that isn't there"), "{}", w.app.status);
            } else {
                assert_eq!(now(&w).0, "far.md");
            }
        }
    }

    /// Notes kept on a share link to each other without a question, but not to another share.
    #[test]
    fn the_share_the_notes_are_on_needs_no_question() {
        let mut app = App::with_settings(crate::settings::Settings::default(), None);
        let mut asks = |folder: Option<&str>, from: Option<&str>, to: &str| {
            app.s.folder = folder.map(PathBuf::from);
            app.dialog = None;
            let asked = app.ask_other_computer(from.map(Path::new), vec![to.into()], Cmd::Save);
            assert_eq!(asked, app.dialog.is_some());
            asked
        };
        let (ours, to) = (Some(r"\\server\share\notes"), r"\\Server\share\other\x.md");
        assert!(!asks(ours, None, to) && !asks(None, Some(r"\\server\share\a.md"), to));
        assert!(asks(None, None, to) && asks(Some(r"C:\notes"), Some(r"C:\notes\a.md"), to));
        assert!(asks(ours, None, r"\\server\else\x.md") && asks(ours, None, r"\\evil\share\\server\share\x.md"));
        assert!(!asks(None, None, "sub/x.md"));
    }

    #[test]
    fn a_link_that_leads_nowhere_says_so() {
        let mut w = window("links-nowhere", &[("a.md", "one\n\n# Here\n"), ("b c.md", "x\n\n## Part two\n"), ("sub/d.md", "x\n")]);
        let a = w.dir.join("a.md");
        w.app.open_path(&a);
        wait(&mut w);
        let id = w.app.docs[0].id;
        let mut follow = |link: Link| {
            let i = w.app.docs.iter().position(|d| d.id == id);
            w.app.active = i;
            w.app.set_status("", false);
            w.app.queue.push(Cmd::FollowLink { doc: id, link });
            w.frame(vec![]);
            now(&w)
        };
        let (url, note) = (|s: &str| Link::Url(s.into()), |s: &str| Link::Note(s.into()));
        let got = follow(note("Nothing#Part"));
        assert_eq!((got.0.as_str(), got.2.as_str()), ("a.md", "There's no note called \"Nothing\""));
        let got = follow(note("d#Part"));
        assert_eq!((got.0.as_str(), got.2.as_str()), ("d.md", "d.md has no heading \"Part\""));
        assert_eq!(follow(note("#here")).1, "# Here");
        // Markdown links: a heading works in them too
        assert_eq!(follow(url("#here")).1, "# Here");
        let got = follow(url("b%20c.md#part-two"));
        assert_eq!((got.0.as_str(), got.1.as_str()), ("b c.md", "## Part two"));
        assert_eq!(follow(url("sub/d.md")).0, "d.md");
        assert!(follow(url("gone.md")).2.starts_with("The link leads to a file that isn't there"));
        // the tab may be closed by now
        w.app.run(&w.ctx.clone(), Cmd::FollowLink { doc: 999, link: note("d") });
    }

    /// Where the middle of `piece` is in the editor.
    fn in_editor(w: &mut Window, piece: &str) -> egui::Pos2 {
        let text = w.app.docs[w.app.active.unwrap()].text.clone();
        let at = text.find(piece).unwrap_or_else(|| panic!("no {piece:?}")) + piece.len() / 2;
        let ch = egui::text::CCursor::new(markup::char_count(&text[..at]));
        let shapes = w.shapes(true, vec![]);
        let place = |c: &egui::epaint::ClippedShape| match &c.shape {
            egui::Shape::Text(t) if t.galley.text() == text => Some(t.pos + t.galley.pos_from_cursor(ch).center().to_vec2() + egui::vec2(2.0, 0.0)),
            _ => None,
        };
        shapes.iter().find_map(place).expect("the editor's text")
    }

    const LINKS: &str = "---\nrelated: [Costs, Gone]\n---\né [[Cure Oven#Night shift|the oven]] and [costs](research/Costs.md) `[[Costs]]`\n\n![](oven.png) [![](oven.png)](research/Costs.md) <https://example.invalid/a.png>\n\n[report](report.pdf#page=2) [[scan.PDF]]\n\nend\n";

    #[test]
    fn a_character_in_the_editor_is_part_of_its_link() {
        let fields = vec!["related".to_string()];
        let mut links = EditorLinks::default();
        let mut at = |piece: &str| {
            let ch = markup::char_count(&LINKS[..LINKS.find(piece).unwrap()]);
            links.at(LINKS, &fields, ch).map(|(chars, link)| (LINKS.chars().skip(chars.start).take(chars.len()).collect::<String>(), link.text().to_string()))
        };
        let is = |shown: &str, to: &str| Some((shown.to_string(), to.to_string()));
        assert_eq!(at("Costs, Gone"), is("Costs", "Costs"), "a link field");
        for piece in ["[[Cure", "Cure Oven#", "the oven", "]] and"] {
            assert_eq!(at(piece), is("[[Cure Oven#Night shift|the oven]]", "Cure Oven#Night shift"), "{piece}");
        }
        assert_eq!(at("costs]"), is("[costs](research/Costs.md)", "research/Costs.md"));
        assert_eq!(at("(oven.png)]"), is("[![](oven.png)](research/Costs.md)", "research/Costs.md"), "a picture that's a link");
        assert_eq!(at("https"), is("<https://example.invalid/a.png>", "https://example.invalid/a.png"));
        for piece in ["é", " and [costs", "`[[Costs", "![](oven.png) ", "report]", "scan", "end"] {
            assert_eq!(at(piece), None, "{piece}");
        }
        // after an edit the links are looked for again
        assert!(links.at("[[a]]", &fields, 1).is_some() && links.at("a", &fields, 0).is_none());
    }

    fn editing(name: &str) -> (Window, PathBuf) {
        let mut w = window(name, &[("a.md", LINKS), ("Cure Oven.md", "# Cure Oven\n\ntext\n\n## Night *shift*\n"), ("research/Costs.md", "# Costs\n")]);
        w.app.s.show_preview = false;
        let a = w.dir.join("a.md");
        w.app.open_path(&a);
        wait(&mut w);
        (w, a)
    }

    /// Ctrl+click follows a link. A plain click places the cursor in it, so that its text can be edited.
    #[test]
    fn a_link_in_the_editor_is_followed_with_ctrl() {
        let (mut w, a) = editing("links-editor");
        let cursor = |w: &mut Window, pos| w.output(vec![egui::Event::PointerMoved(pos)]).cursor_icon;
        let pos = in_editor(&mut w, "the oven");
        cursor(&mut w, pos);
        assert_eq!(cursor(&mut w, pos), egui::CursorIcon::Text);
        w.click(pos, PointerButton::Primary);
        assert_eq!(now(&w).0, "a.md");
        let sel = get_sel(&w.ctx, w.app.docs[0].editor_id(), usize::MAX).0;
        assert!(LINKS.chars().take(sel).collect::<String>().ends_with("|the "), "{sel}");

        w.held = egui::Modifiers::COMMAND;
        assert_eq!(cursor(&mut w, pos), egui::CursorIcon::PointingHand);
        w.click(pos, PointerButton::Primary);
        assert_eq!((now(&w).0.as_str(), now(&w).1.as_str()), ("Cure Oven.md", "## Night *shift*"));

        for (piece, opens) in [("costs](", "Costs.md"), ("related", "a.md"), ("Costs, ", "Costs.md"), ("`[[Costs", "a.md")] {
            w.app.open_path(&a);
            w.frame(vec![]);
            let pos = in_editor(&mut w, piece);
            w.click(pos, PointerButton::Primary);
            assert_eq!(now(&w).0, opens, "{piece}");
        }
        // beside the end of the line isn't on the link there
        w.app.open_path(&a);
        w.frame(vec![]);
        let pos = in_editor(&mut w, "a.png>") + egui::vec2(150.0, 0.0);
        assert_ne!(cursor(&mut w, pos), egui::CursorIcon::PointingHand);
        // selecting with Shift is something else
        let pos = in_editor(&mut w, "the oven");
        w.held |= egui::Modifiers::SHIFT;
        w.click(pos, PointerButton::Primary);
        assert_eq!(now(&w).0, "a.md");
    }

    /// The underline shows how far the link goes, on every row it's wrapped over.
    #[test]
    fn the_link_under_the_mouse_is_underlined_with_ctrl_held() {
        let (mut w, _) = editing("links-underline");
        w.app.s.show_sidebar = false;
        let link = crate::theme::editor_theme(&w.app.s.editor_theme).link;
        for (width, rows) in [(1200.0, 1), (330.0, 2)] {
            w.size.x = width;
            w.held = Default::default();
            for _ in 0..3 {
                w.frame(vec![]);
            }
            let pos = in_editor(&mut w, "the oven");
            let mut lines = |held| {
                w.held = held;
                w.frame(vec![egui::Event::PointerMoved(pos)]);
                let shapes = w.shapes(true, vec![]);
                shapes.iter().filter(|c| matches!(&c.shape, egui::Shape::LineSegment { stroke, .. } if stroke.color == link)).count()
            };
            assert_eq!((lines(Default::default()), lines(egui::Modifiers::COMMAND)), (0, rows), "{width} wide");
        }
    }

    #[test]
    fn the_editors_menu_opens_a_link() {
        let (mut w, _) = editing("links-menu");
        let pos = in_editor(&mut w, "end");
        let drawn = w.click(pos, PointerButton::Secondary);
        assert!(has(&drawn, "Bold") && !has(&drawn, "Open Link"), "{drawn:?}");
        // a click beside the menu closes it
        let drawn = w.click(pos + egui::vec2(500.0, 200.0), PointerButton::Primary);
        assert!(!has(&drawn, "Bold"));
        let pos = in_editor(&mut w, "costs](");
        let drawn = w.click(pos, PointerButton::Secondary);
        w.click(Window::at(&drawn, "Open Link"), PointerButton::Primary);
        assert_eq!(now(&w).0, "Costs.md");
    }

    /// Only a note has links. In a program's code, `[[a]]` is something else.
    #[test]
    fn code_has_no_links_to_follow() {
        let mut w = window("links-code", &[("a.py", "x = [[b]]\n"), ("b.md", "b\n")]);
        w.app.open_path(&w.dir.join("a.py"));
        wait(&mut w);
        let pos = in_editor(&mut w, "[[b]]");
        w.held = egui::Modifiers::COMMAND;
        w.click(pos, PointerButton::Primary);
        assert_eq!(now(&w).0, "a.py");
    }

    fn has(texts: &[(String, egui::Rect)], text: &str) -> bool {
        texts.iter().any(|(t, _)| t == text)
    }

    /// Draws frames until `text` shows.
    fn until(w: &mut Window, text: &str) -> Vec<(String, egui::Rect)> {
        let start = std::time::Instant::now();
        loop {
            let drawn = w.frame(vec![]);
            if has(&drawn, text) {
                return drawn;
            }
            assert!(start.elapsed().as_secs() < 10, "no {text:?} in {drawn:?}");
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
    }

    #[test]
    fn the_backlinks_tab_keeps_itself_up_to_date() {
        let mut w = window(
            "backlinks",
            &[
                ("Oven/Cure Oven.md", "# Cure Oven\n"),
                ("log.md", "one\n\nsee [[Cure Oven]] first\n"),
                ("plan.md", "---\ntitle: The plan\nrelated: [Cure Oven]\n---\ntext\n"),
                ("other.md", "text\n"),
            ],
        );
        let oven = w.dir.join("Oven").join("Cure Oven.md");
        w.app.s.show_sidebar = false;
        w.app.distraction = true;
        w.app.queue.push(Cmd::Backlinks);
        until(&mut w, "Open a note to see which notes link to it");
        w.app.open_path(&oven);
        let drawn = until(&mut w, "2 notes link to Cure Oven.md");
        assert!(has(&drawn, "log.md") && has(&drawn, "plan.md") && has(&drawn, "related: Cure Oven"));

        // a click opens the note with the link selected, and the tab goes on to that note's links
        w.click(Window::at(&drawn, "see [[Cure Oven]] first"), PointerButton::Primary);
        let d = &w.app.docs[w.app.active.unwrap()];
        let (a, b) = get_sel(&w.ctx, d.editor_id(), usize::MAX);
        assert_eq!((d.title.as_str(), &d.text[a..b]), ("log.md", "[[Cure Oven]]"));
        until(&mut w, "No note links to log.md");

        // unsaved text counts
        let i = w.app.active.unwrap();
        w.app.docs[i].text = "[[other]] now\n".into();
        w.app.docs[i].dirty = true;
        w.app.open_path(&oven);
        let drawn = until(&mut w, "1 note links to Cure Oven.md");
        assert!(!has(&drawn, "log.md") || !has(&drawn, "see [[Cure Oven]] first"));
        let other = w.dir.join("other.md");
        w.app.open_path(&other);
        until(&mut w, "[[other]] now");
        // and still does once it's saved
        assert!(w.app.save_doc(i, false));
        until(&mut w, "1 note links to other.md");

        // another program writes a file
        std::fs::write(w.dir.join("new.md"), "a [[other]] too\n").unwrap();
        w.app.folders.refresh();
        let drawn = until(&mut w, "2 notes link to other.md");
        assert!(has(&drawn, "a [[other]] too"));
        // the fields that hold links are a setting
        w.app.s.link_fields = vec!["see also".into()];
        w.app.open_path(&oven);
        until(&mut w, "No note links to Cure Oven.md");
    }

    /// Under the backlinks: what the open note links to, with missing notes in red and web addresses apart.
    #[test]
    fn the_backlinks_tab_lists_the_notes_own_links_too() {
        let mut w = window(
            "outgoing",
            &[
                ("a.md", "[[Cure Oven#Night shift]]\n\n[[Gone]] [f](far%20off.md) [w](https://example.invalid/page/)\n\n[[Cure Oven]] ![](oven.png)\n"),
                ("Oven/Cure Oven.md", "# Cure Oven\n\n## Night shift\n\n[[a]]\n"),
                ("oven.png", "x"),
                ("code.py", "x = [[a]]\n"),
            ],
        );
        w.app.s.show_preview = false;
        let a = w.dir.join("a.md");
        w.app.queue.push(Cmd::Backlinks);
        w.app.open_path(&a);
        let drawn = until(&mut w, "a.md links to 4 files, 2 missing");
        until(&mut w, "1 note links to a.md");
        let y = |text: &str| Window::at(&drawn, text).y;
        assert!(y("a.md links to 4 files, 2 missing") < y("Gone") && y("Gone") < y("1 web address") && y("1 web address") < y("example.invalid/page"));
        assert!(has(&drawn, "far off.md"));
        let red = w.app.chrome().error_red;
        let shapes = w.shapes(true, vec![]);
        let is_red = |text: &str| shapes.iter().any(|c| matches!(&c.shape, egui::Shape::Text(t) if t.galley.text() == text && t.galley.job.sections[0].format.color == red));
        assert!(is_red("Gone") && !is_red("Cure Oven.md") && !is_red("example.invalid/page"));

        // the menu selects a link in the text, and has one entry for each line
        let pos = |w: &mut Window, text: &str| {
            let drawn = until(w, text);
            // the note under the backlinks has the same name, so it's the last one
            drawn.iter().rfind(|(t, r)| t == text && r.left() < 340.0).unwrap().1.center()
        };
        let at = pos(&mut w, "Cure Oven.md");
        let drawn = w.click(at, PointerButton::Secondary);
        assert!(has(&drawn, "Show in Text, Line 1"));
        w.click(Window::at(&drawn, "Show in Text, Line 5"), PointerButton::Primary);
        let d = &w.app.docs[0];
        let (from, to) = get_sel(&w.ctx, d.editor_id(), usize::MAX);
        assert_eq!((from > 20, &d.text[from..to]), (true, "[[Cure Oven]]"));

        // a picture opens in its own program, as in the folder browser
        let at = pos(&mut w, "oven.png");
        w.app.open_outside = |p| if name_of(p) == "oven.png" { Ok(()) } else { Err("another file".into()) };
        w.click(at, PointerButton::Primary);
        assert_eq!((w.app.docs.len(), w.app.status.as_str()), (1, "Opened oven.png in its own program"));
        let at = pos(&mut w, "Gone");
        w.click(at, PointerButton::Primary);
        assert_eq!(now(&w).2, "There's no note called \"Gone\"");

        // a note opens at the first link's heading, and the tab goes on to that note's links
        let at = pos(&mut w, "Cure Oven.md");
        w.click(at, PointerButton::Primary);
        assert_eq!((now(&w).0.as_str(), now(&w).1.as_str()), ("Cure Oven.md", "## Night shift"));
        until(&mut w, "Cure Oven.md links to 1 file");

        // unsaved text counts, once the writing stops
        let i = w.app.active.unwrap();
        w.app.docs[i].text = "nothing\n".into();
        w.app.docs[i].dirty = true;
        w.app.last_edit = std::time::Instant::now();
        assert!(has(&w.frame(vec![]), "Cure Oven.md links to 1 file"));
        w.app.last_edit -= PAUSE;
        until(&mut w, "Cure Oven.md has no links");
        // `[[a]]` in a program is something else
        w.app.open_path(&w.dir.join("code.py"));
        let drawn = until(&mut w, "No note links to code.py");
        assert!(!drawn.iter().any(|(t, _)| t.starts_with("code.py links") || t.starts_with("code.py has")));
    }

    #[test]
    fn the_backlinks_tab_says_what_is_missing() {
        let mut w = window("backlinks-none", &[("a.md", "x\n")]);
        w.app.queue.push(Cmd::Backlinks);
        w.app.new_doc("[[a]]\n".into(), None);
        until(&mut w, "Save this note first, so that others can link to it");
        w.app.open_path(&w.dir.join("a.md"));
        w.app.s.folder = None;
        until(&mut w, "Open a folder to see which of its notes link to this one");
    }

    /// The notes the open dialog asks about.
    fn asked(w: &Window) -> Vec<String> {
        let Some(Dialog::UpdateLinks(plan)) = &w.app.dialog else { panic!("nothing is asked") };
        plan.iter().map(|r| name_of(&r.path)).collect()
    }

    /// Clicks one of the open dialog's buttons, once the dialog has settled in its place.
    fn answer(w: &mut Window, button: &str) {
        w.frame(vec![]);
        let drawn = w.frame(vec![]);
        w.click(Window::at(&drawn, button), PointerButton::Primary);
        assert!(!matches!(w.app.dialog, Some(Dialog::UpdateLinks(_))));
    }

    /// A rename from the tree, and the question about links that follows it.
    #[test]
    fn a_rename_offers_to_update_links() {
        let mut w = window(
            "relink",
            &[
                ("Cure Oven.md", "x\n"),
                ("clean.md", "---\nrelated: [Cure Oven]\n---\n[[Cure Oven]]\n"),
                ("closed.md", "\u{feff}[o](Cure%20Oven.md)\r\n"),
                ("dirty.md", "text\n"),
                ("other.md", "[[clean]]\n"),
            ],
        );
        let path = |w: &Window, f: &str| w.dir.join(f);
        let read = |w: &Window, f: &str| std::fs::read_to_string(w.dir.join(f)).unwrap();
        for f in ["clean.md", "dirty.md"] {
            let p = path(&w, f);
            w.app.open_path(&p);
        }
        w.app.docs[1].text = "[[Cure Oven#Part]]\n".into();
        w.app.docs[1].dirty = true;
        let from = path(&w, "Cure Oven.md");
        w.app.queue.push(Cmd::Rename { from, name: "Oven 1.md".into() });
        let drawn = until(&mut w, "Cure Oven.md is now Oven 1.md.");
        assert_eq!(asked(&w), ["clean.md", "closed.md", "dirty.md"]);
        assert!(has(&drawn, "Cure%20Oven.md → Oven%201.md"));
        // nothing changes until it's answered, and a second rename is asked about together with the first
        assert_eq!(read(&w, "closed.md"), "\u{feff}[o](Cure%20Oven.md)\r\n");
        let from = path(&w, "Oven 1.md");
        w.app.queue.push(Cmd::Rename { from, name: "Oven 2.md".into() });
        w.frame(vec![]);
        until(&mut w, "Several files were renamed or moved.");
        answer(&mut w, "Update Links");
        assert!(w.app.dialog.is_none());
        assert_eq!(w.app.status, "Updated 4 links in 3 notes");
        assert_eq!(read(&w, "closed.md"), "\u{feff}[o](Oven%202.md)\r\n");
        let clean = "---\nrelated: [Oven 2]\n---\n[[Oven 2]]\n";
        assert_eq!((read(&w, "clean.md").as_str(), w.app.docs[0].text.as_str(), w.app.docs[0].dirty), (clean, clean, false));
        assert!(!w.app.changed_on_disk(0));
        // unsaved text stays unsaved
        assert_eq!((read(&w, "dirty.md").as_str(), w.app.docs[1].text.as_str(), w.app.docs[1].dirty), ("text\n", "[[Oven 2#Part]]\n", true));

        // the links can be left as they are, and the next rename doesn't ask about them again
        let from = path(&w, "Oven 2.md");
        w.app.queue.push(Cmd::Rename { from, name: "Oven 3.md".into() });
        until(&mut w, "Oven 2.md is now Oven 3.md.");
        answer(&mut w, "Leave Them");
        assert_eq!(read(&w, "clean.md"), clean);
        let from = path(&w, "clean.md");
        w.app.queue.push(Cmd::Rename { from, name: "tidy.md".into() });
        until(&mut w, "clean.md is now tidy.md.");
        assert_eq!(asked(&w), ["other.md"]);
        // a note that's gone by now is said
        std::fs::remove_file(path(&w, "other.md")).unwrap();
        answer(&mut w, "Update Links");
        assert!(matches!(&w.app.dialog, Some(Dialog::Info(_, why)) if why.contains("other.md")));
    }

    #[test]
    fn a_rename_that_breaks_nothing_asks_nothing() {
        let mut w = window("relink-none", &[("a.md", "x\n"), ("b.md", "[[c]] [[gone]]\n"), ("c.md", "x\n"), ("sub/d.md", "x\n")]);
        let (a, c, sub) = (w.dir.join("a.md"), w.dir.join("c.md"), w.dir.join("sub"));
        // a name finds a note that moved, and "gone" led nowhere before
        for cmd in [Cmd::Rename { from: a, name: "gone.md".into() }, Cmd::MovePath { from: c, dir: sub }] {
            w.app.queue.push(cmd);
            w.frame(vec![]);
            let start = std::time::Instant::now();
            while w.app.relinker.busy() {
                assert!(start.elapsed().as_secs() < 10);
                std::thread::sleep(std::time::Duration::from_millis(2));
                w.frame(vec![]);
            }
            assert!(w.app.dialog.is_none() && w.app.relinker.moves.is_empty());
        }
    }
}
