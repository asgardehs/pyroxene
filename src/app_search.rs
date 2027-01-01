//! The sidebar's Search tab (Ctrl+Shift+F): the query, and the notes and lines it finds. What a query
//! means and how the notes are read is `search.rs`.

use crate::app::*;
use crate::file_icons;
use crate::links::Outgoing;
use crate::moving::{Moved, Moving};
use crate::saved::{self, Saved};
use crate::search::{parse, with_folder, Found, Hit, Job, Place, Results, Searcher, Tab};
use crate::theme;
use egui::text::{LayoutJob, TextFormat, TextWrapping};
use egui::{Align2, Color32, Context, FontId, Id, RichText, Sense, Ui, Vec2};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::time::Duration;

const ROW: f32 = 23.0;
/// While someone is writing in a note, the search waits this long for a pause.
pub(crate) const PAUSE: Duration = Duration::from_millis(400);

/// Shown while there's nothing in the field: what can be typed, and what it does.
const EXAMPLES: &[(&str, &str)] = &[
    ("cure oven", "Notes with both words"),
    ("\"night shift\"", "Notes with this phrase"),
    ("type:task status:open", "Front matter fields"),
    ("oven FROM Equipment", "Only in this folder"),
    ("WHERE title LIKE '%oven%'", "% is any text, _ any character"),
    ("WHERE type = task AND NOT status = done", "AND, OR, NOT and brackets"),
    ("WHERE date >= 2026-12-01", "Also =, !=, <, <= and >"),
];

/// What the last search was for. If any of it is different now, it's run again.
#[derive(Clone, Debug, PartialEq)]
struct Asked {
    query: String,
    folder: Option<PathBuf>,
    hidden: bool,
    /// The open documents' names and texts
    tabs: u64,
}

#[derive(Default)]
pub(crate) struct Search {
    pub(crate) query: String,
    searcher: Searcher,
    asked: Option<Asked>,
    /// What's wrong with the query as it's written
    wrong: Option<String>,
    /// Files in the folder changed since the last search began
    pub(crate) changed: bool,
    /// Give the field the keyboard, with its text selected (true) or the cursor at its end
    focus: Option<bool>,
    /// The saved search that was run last, for when it's changed and saved again
    ran: Option<String>,
    /// The notes that were moved last, for "Move Them Back"
    pub(crate) moved: Option<Moved>,
}

impl App {
    pub(crate) fn side_shows(&self, tab: SideTop) -> bool {
        self.side_top == tab && self.s.show_sidebar && !self.presentation && !self.distraction
    }

    /// Shows one of the sidebar's tabs.
    pub(crate) fn show_side(&mut self, tab: SideTop) {
        // these views have no sidebar
        self.presentation = false;
        self.distraction = false;
        self.s.show_sidebar = true;
        self.side_top = tab;
    }

    /// `Cmd::Search`
    pub(crate) fn show_search(&mut self) {
        self.show_side(SideTop::Search);
        self.switcher = None;
        self.finder.stop();
        self.focus_editor = false;
        self.search.focus = Some(true);
    }

    /// Reads the saved searches again when their file may have changed, or is another one now.
    pub(crate) fn poll_saved(&mut self) {
        // the folder may be half typed
        if matches!(self.dialog, Some(Dialog::Settings)) {
            return;
        }
        let file = saved::file(&self.s.searches_folder, self.s.folder.as_deref());
        let moved = file != self.saved.file;
        if !moved && !self.saved.stale {
            return;
        }
        let (before, left) = (self.saved.file.take(), self.saved.list.len());
        self.saved.read(file);
        // another place was chosen in the settings: without a word, the searches would seem to be gone
        if let (true, Some(old), Some(new)) = (moved && left > 0 && self.saved.project == self.s.folder, before, &self.saved.file) {
            let (old, new) = (old.display(), new.display());
            self.set_status(format!("Saved searches are now kept in {new}. {} stayed in {old}", if left == 1 { "1 search".into() } else { format!("{left} searches") }), false);
        }
        self.saved.project = self.s.folder.clone();
    }

    /// `Cmd::RunSavedSearch`
    pub(crate) fn run_saved_search(&mut self, name: &str) {
        let Some(s) = self.saved.named(name).cloned() else {
            return self.set_status(format!("There's no saved search \"{name}\" any more"), true);
        };
        self.show_search();
        self.search.query = s.query;
        self.search.focus = Some(false);
        self.search.ran = Some(s.name);
    }

    /// `Cmd::SaveSearch`
    pub(crate) fn ask_search_name(&mut self, ctx: &Context) {
        let query = saved::one_line(&self.search.query);
        if query.is_empty() {
            self.show_search();
            return self.set_status("Type a search first, then save it", false);
        }
        if let Err(why) = parse(&query) {
            return self.set_status(format!("This search can't be saved yet. {why}"), true);
        }
        if self.saved.file.is_none() {
            return self.set_status("Open a folder first", true);
        }
        if let Some(why) = self.saved.problem.clone() {
            return self.set_status(why, true);
        }
        let ran = self.search.ran.as_ref().and_then(|name| self.saved.named(name));
        let name = self.saved.with_query(&query).or(ran).map(|s| s.name.clone()).unwrap_or_default();
        self.name_search(ctx, name, query, None);
    }

    /// Opens the dialog for a search's name, which takes the keyboard. If the search field kept it, the name
    /// would be typed into the search.
    pub(crate) fn name_search(&mut self, ctx: &Context, name: String, query: String, old: Option<String>) {
        self.free_keys(ctx);
        self.dialog = Some(Dialog::SaveSearch { name, query, old });
    }

    /// Takes the keyboard from the search field, for a dialog with a field of its own.
    fn free_keys(&mut self, ctx: &Context) {
        ctx.memory_mut(|m| m.focused().into_iter().for_each(|id| m.surrender_focus(id)));
        self.search.focus = None;
    }

    /// Whether the search found a note in the open folder.
    pub(crate) fn found_can_move(&self) -> bool {
        let found = self.search.searcher.results.as_ref().map(|r| r.found.as_slice()).unwrap_or_default();
        self.s.folder.is_some() && found.iter().any(|f| matches!(f.place, Place::File(_)))
    }

    /// What the search reads: the open folder, and the open documents as they are in the editor.
    fn search_job(&self, query: crate::search::Query, every: bool) -> Job {
        let tab = |d: &Doc| Tab { id: d.id, path: d.path.clone(), title: d.title.clone(), text: d.text.clone() };
        Job { root: self.s.folder.clone(), hidden: self.s.show_hidden, query, tabs: self.docs.iter().map(tab).collect(), every }
    }

    /// `Cmd::MoveFound`
    pub(crate) fn ask_where_to_move(&mut self, ctx: &Context) {
        let Some(root) = self.s.folder.clone() else {
            return self.set_status("Open a folder first", true);
        };
        match parse(&self.search.query) {
            Ok(Some(query)) => {
                let job = self.search_job(query, true);
                let wake = ctx.clone();
                let moving = Moving::start(root, saved::one_line(&self.search.query), job, move || wake.request_repaint());
                self.free_keys(ctx);
                self.dialog = Some(Dialog::MoveNotes(Box::new(moving)));
            }
            Ok(None) => {
                self.show_search();
                self.set_status("Search for the notes first, then move them", false);
            }
            Err(why) => self.set_status(format!("This search can't be used yet. {why}"), true),
        }
    }

    /// Moves files, each into the folder beside it. Returns the moves that were made, and why others weren't.
    /// Everything that knew a file by its old path follows it, and the links are looked at once, for all of them.
    fn move_files(&mut self, ctx: &Context, files: Vec<(PathBuf, PathBuf)>) -> (Vec<(PathBuf, PathBuf)>, Vec<String>) {
        let (mut done, mut failed) = (Vec::new(), Vec::new());
        for (from, dir) in files {
            match crate::folder::move_into(&from, &dir) {
                Ok(to) => {
                    self.follow(&from, &to);
                    done.push((from, to));
                }
                Err(why) => failed.push(why),
            }
        }
        self.folders.naming = None;
        self.folders.refresh();
        self.search.changed = true;
        let folder = self.s.folder.clone();
        self.git.refresh(folder.as_deref());
        if !done.is_empty() {
            self.find_moved_links(ctx, &done);
        }
        (done, failed)
    }

    /// Says what was moved, and what wasn't.
    fn say_moved(&mut self, said: String, failed: &[String]) {
        self.set_status(said, !failed.is_empty());
        if !failed.is_empty() {
            self.dialog = Some(Dialog::Info("Move Notes".into(), format!("{} couldn't be moved:\n\n{}", count(failed.len(), "note"), failed.join("\n"))));
        }
    }

    /// `Cmd::MoveNotes`
    pub(crate) fn move_notes(&mut self, ctx: &Context, files: Vec<PathBuf>, dir: &Path) {
        // another folder may have been opened behind the dialog
        let Some(root) = self.s.folder.clone().filter(|root| dir.starts_with(root)) else {
            return self.set_status("Those notes aren't in the open folder, so they weren't moved", true);
        };
        let (done, failed) = self.move_files(ctx, files.into_iter().map(|f| (f, dir.to_path_buf())).collect());
        self.say_moved(format!("Moved {} to {}", count(done.len(), "note"), crate::folder::name_of(dir)), &failed);
        if !done.is_empty() {
            self.search.moved = Some(Moved { root, query: self.search.query.clone(), files: done });
        }
    }

    /// `Cmd::MoveNotesBack`. Those that can't go back can be tried again.
    pub(crate) fn move_notes_back(&mut self, ctx: &Context) {
        let here = |m: &mut Moved| Some(&m.root) == self.s.folder.as_ref() && !m.files.is_empty();
        let Some(mut moved) = self.search.moved.take_if(here) else {
            return self.set_status("There are no moved notes to move back in this folder", false);
        };
        let back = moved.files.iter().filter_map(|(from, to)| Some((to.clone(), from.parent()?.to_path_buf()))).collect();
        let (done, failed) = self.move_files(ctx, back);
        self.say_moved(format!("Moved {} back", count(done.len(), "note")), &failed);
        moved.files.retain(|(_, to)| !done.iter().any(|(from, _)| from == to));
        self.search.moved = Some(moved).filter(|m| !m.files.is_empty());
    }

    /// `Cmd::KeepSearch`
    pub(crate) fn keep_search(&mut self, old: Option<String>, search: Saved) {
        let name = search.name.clone();
        if self.change_saved(old.as_deref(), Some(search)) {
            if old.is_none() || self.search.ran == old {
                self.search.ran = Some(name.clone());
            }
            self.set_status(format!("Saved the search \"{name}\""), false);
        }
    }

    /// `Cmd::ForgetSearch`
    pub(crate) fn forget_search(&mut self, name: &str) {
        if self.change_saved(Some(name), None) {
            self.set_status(format!("Deleted the saved search \"{name}\""), false);
        }
    }

    /// Changes the file, and says so if that didn't work.
    fn change_saved(&mut self, old: Option<&str>, new: Option<Saved>) -> bool {
        let Some(file) = self.saved.file.clone() else { return false };
        let done = saved::change(&file, old, new);
        self.saved.read(Some(file));
        if let Err(why) = &done {
            self.set_status(why, true);
        }
        done.is_ok()
    }

    /// Takes in what a search found, and starts one if there's something new to search for. Only while
    /// the Search tab can be seen.
    pub(crate) fn poll_search(&mut self, ctx: &Context) {
        if !self.side_shows(SideTop::Search) {
            // it's run again when the tab is back
            self.search.changed = true;
            return self.search.searcher.stop();
        }
        self.search.searcher.poll();
        let mut hasher = DefaultHasher::new();
        for d in &self.docs {
            (d.id, &d.path, &d.title, &d.text).hash(&mut hasher);
        }
        let now = Asked { query: self.search.query.clone(), folder: self.s.folder.clone(), hidden: self.s.show_hidden, tabs: hasher.finish() };
        let asked = self.search.asked.as_ref();
        if asked == Some(&now) && !self.search.changed {
            return;
        }
        // the same search over changed notes: the one that's running is finished first, so changes that
        // never stop can't keep its results from appearing
        if asked.is_some_and(|a| Asked { tabs: now.tabs, ..a.clone() } == now) {
            if self.search.searcher.busy() {
                return;
            }
            let since = self.last_edit.elapsed();
            if since < PAUSE {
                return ctx.request_repaint_after(PAUSE - since);
            }
        }
        if asked.is_some_and(|a| a.folder != now.folder) {
            self.search.searcher.results = None;
        }
        self.search.asked = Some(now);
        self.search.changed = false;
        self.search.wrong = None;
        match parse(&self.search.query) {
            Ok(Some(query)) => {
                let job = self.search_job(query, false);
                let ctx = ctx.clone();
                self.search.searcher.start(job, move || ctx.request_repaint());
            }
            nothing => {
                self.search.searcher.stop();
                self.search.searcher.results = None;
                self.search.wrong = nothing.err();
            }
        }
    }

    /// `Cmd::OpenResult`
    pub(crate) fn open_result(&mut self, ctx: &Context, place: Place, hit: Option<Hit>) {
        match place {
            Place::Tab(id) => self.active = self.docs.iter().position(|d| d.id == id).or(self.active),
            Place::File(ref p) => self.open_path(p),
        }
        // the file may be gone, or the tab closed
        let there = |d: &&Doc| match &place {
            Place::Tab(id) => d.id == *id,
            Place::File(p) => d.path.as_ref() == Some(&full_path(p)),
        };
        let Some(d) = self.active.and_then(|i| self.docs.get(i)).filter(there) else { return };
        self.focus_editor = true;
        if let Some(h) = hit {
            // the line may be shorter by now
            let start = crate::markup::line_start(&d.text, h.line);
            let len = d.text.lines().nth(h.line - 1).map_or(0, |l| l.chars().count());
            let from = start + h.col.min(len);
            set_sel(ctx, d.editor_id(), (from, start + (h.col + h.len).min(len)));
            self.scroll_to = Some(from);
        }
    }

    pub(crate) fn search_panel(&mut self, ui: &mut Ui) {
        for act in self.panel_header(ui, "Search") {
            match act {
                "save" => self.queue.push(Cmd::SaveSearch),
                "move" => self.queue.push(Cmd::MoveFound),
                _ => self.s.show_sidebar = false,
            }
        }
        let c = self.chrome();
        let id = Id::new("search_notes");
        // a long query goes on to the next line, because the sidebar is narrow
        let field = egui::TextEdit::multiline(&mut self.search.query)
            .id(id)
            .hint_text(RichText::new("Search notes").color(c.text_dim))
            .desired_width(ui.available_width())
            .desired_rows(1)
            .return_key(None)
            .margin(egui::Margin { left: 28, right: 8, top: 4, bottom: 4 })
            .background_color(c.frame);
        let field = ui.add(field);
        self.ui_icons.paint(ui, "search", egui::pos2(field.rect.left() + 15.0, field.rect.top() + 12.0), 14.0, c.text_dim);
        if let Some(select) = self.search.focus.take() {
            let end = self.search.query.chars().count();
            set_sel(ui.ctx(), id, (if select { 0 } else { end }, end));
            field.request_focus();
        }
        ui.add_space(4.0);
        // while it's still the search they were found with
        let moved = self.search.moved.as_ref().filter(|m| m.query == self.search.query && Some(&m.root) == self.s.folder.as_ref());
        if let Some((_, to)) = moved.and_then(|m| m.files.first()) {
            let n = moved.map_or(0, |m| m.files.len());
            let into = to.parent().map(crate::folder::name_of).unwrap_or_default();
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(format!("Moved {} to {into}", count(n, "note"))).size(12.0).color(c.text_dim));
                if ui.small_button(if n == 1 { "Move It Back" } else { "Move Them Back" }).clicked() {
                    self.queue.push(Cmd::MoveNotesBack);
                }
            });
            ui.add_space(4.0);
        }
        if self.search.query.trim().is_empty() {
            self.search.ran = None;
            return self.saved_and_examples(ui);
        }
        if let Some(note) = &self.search.wrong {
            ui.label(RichText::new(note).size(12.0).color(c.text_dim));
            return;
        }
        let Some(results) = self.search.searcher.results.take() else {
            if self.search.searcher.busy() {
                ui.label(RichText::new("Searching...").size(12.0).color(c.text_dim));
            }
            return;
        };
        ui.label(RichText::new(summary(&results, &self.search.query)).size(12.0).color(c.text_dim));
        for f in &results.folders {
            let (r, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), ROW), Sense::click());
            self.row_back(ui, r, &resp);
            self.row_icon(ui, egui::pos2(r.left() + 4.0, r.center().y), file_icons::for_folder(f.rsplit('/').next().unwrap_or(f)), false);
            put(ui, r, 28.0, Align2::LEFT_CENTER, LayoutJob::simple_singleline(f.clone(), FontId::proportional(13.0), c.text), r.width() - 32.0);
            if resp.clicked() {
                self.search.query = with_folder(&self.search.query, f);
                self.search.focus = Some(false);
            }
        }
        self.result_rows(ui, &results.found, Vec::new());
        self.search.searcher.results = Some(results);
    }

    /// What's there before a search is typed: the saved ones, then what can be typed.
    fn saved_and_examples(&mut self, ui: &mut Ui) {
        let c = self.chrome();
        egui::ScrollArea::vertical().id_salt("search_examples").show(ui, |ui| {
            if let Some(why) = &self.saved.problem {
                ui.add(egui::Label::new(RichText::new(why).size(12.0).color(c.error_red)).wrap());
                ui.add_space(6.0);
            }
            for s in self.saved.list.clone() {
                let (r, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), ROW), Sense::click());
                self.row_back(ui, r, &resp);
                self.ui_icons.paint(ui, "bookmark", egui::pos2(r.left() + 13.0, r.center().y), 14.0, c.text_dim);
                put(ui, r, 28.0, Align2::LEFT_CENTER, plain(&s.name, 13.0, c.text), r.width() - 32.0);
                let resp = resp.on_hover_text(format!("{}\n{}", s.name, s.query));
                if resp.clicked() {
                    self.queue.push(Cmd::RunSavedSearch(s.name.clone()));
                }
                resp.context_menu(|ui| {
                    if ui.button("Rename...").clicked() {
                        self.queue.push(Cmd::RenameSearch(s.name.clone()));
                        ui.close();
                    }
                    if ui.button("Delete...").clicked() {
                        self.queue.push(Cmd::DeleteSearch(s.name.clone()));
                        ui.close();
                    }
                });
            }
            if !self.saved.list.is_empty() {
                ui.add_space(8.0);
            }
            for (query, what) in EXAMPLES {
                ui.add_space(6.0);
                ui.label(RichText::new(*query).monospace().size(12.0).color(c.text));
                ui.label(RichText::new(*what).size(12.0).color(c.text_dim));
            }
        });
    }

    /// The notes that were found, each with its lines under it, and `more` rows after them.
    pub(crate) fn result_rows(&mut self, ui: &mut Ui, found: &[Found], more: Vec<Row>) {
        let c = self.chrome();
        let found = found.iter().flat_map(|f| std::iter::once(Row::Found(f, None)).chain(f.hits.iter().map(move |h| Row::Found(f, Some(h)))));
        let rows: Vec<Row> = found.chain(more).collect();
        ui.spacing_mut().item_spacing.y = 0.0;
        egui::ScrollArea::vertical().id_salt(("results", self.side_top as u8)).auto_shrink([false, false]).show_rows(ui, ROW, rows.len(), |ui, seen| {
            for row in &rows[seen] {
                let sense = if matches!(row, Row::Heading(_)) { Sense::hover() } else { Sense::click() };
                let (r, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), ROW), sense);
                let right = r.width() - 6.0;
                let (f, hit) = match row {
                    Row::Heading(text) => {
                        put(ui, r, 0.0, Align2::LEFT_CENTER, plain(text, 12.0, c.text_dim), right);
                        continue;
                    }
                    Row::Out(doc, o) => {
                        self.row_back(ui, r, &resp);
                        self.outgoing_row(ui, r, resp, *doc, o);
                        continue;
                    }
                    Row::Found(f, hit) => (*f, *hit),
                };
                self.row_back(ui, r, &resp);
                let resp = match hit {
                    None => {
                        self.row_icon(ui, egui::pos2(r.left() + 4.0, r.center().y), file_icons::for_file(&f.name), false);
                        let name = 28.0 + put(ui, r, 28.0, Align2::LEFT_CENTER, plain(&f.name, 13.0, c.text), right - 28.0) + 8.0;
                        let more = f.title.as_ref().filter(|t| !f.name.starts_with(t.as_str())).unwrap_or(&f.folder);
                        put(ui, r, name, Align2::LEFT_CENTER, plain(more, 12.0, c.text_dim), right - name);
                        let path = if f.folder.is_empty() { f.name.clone() } else { format!("{}/{}", f.folder, f.name) };
                        resp.on_hover_text(f.title.iter().fold(path, |p, t| format!("{p}\n{t}")))
                    }
                    Some(h) => {
                        put(ui, r, 36.0, Align2::RIGHT_CENTER, plain(&h.line.to_string(), 11.5, c.text_dim), 36.0);
                        put(ui, r, 44.0, Align2::LEFT_CENTER, marked(h, &c), right - 44.0);
                        resp
                    }
                };
                if resp.clicked() {
                    self.queue.push(Cmd::OpenResult { place: f.place.clone(), hit: hit.cloned() });
                }
            }
        });
    }

    fn row_back(&self, ui: &Ui, r: egui::Rect, resp: &egui::Response) {
        if resp.hovered() {
            ui.painter().rect_filled(r, 6.0, theme::chrome_extra(self.s.dark).hover);
        }
    }
}

/// A row of a list in the sidebar.
pub(crate) enum Row<'a> {
    /// A note that was found, or one of its lines
    Found(&'a Found, Option<&'a Hit>),
    Heading(String),
    /// Something the document with this `Doc::id` links to
    Out(u64, &'a Outgoing),
}

pub(crate) fn plain(text: &str, size: f32, color: Color32) -> LayoutJob {
    LayoutJob::simple_singleline(text.into(), FontId::proportional(size), color)
}

/// A line with its matches marked.
fn marked(h: &Hit, c: &theme::Chrome) -> LayoutJob {
    let plain = TextFormat::simple(FontId::proportional(12.5), c.text);
    let mark = TextFormat { background: theme::chrome_extra(c.dark).focus.gamma_multiply(0.45), ..plain.clone() };
    let mut job = LayoutJob::default();
    let mut at = 0;
    for m in &h.marks {
        job.append(&h.text[at..m.start], 0.0, plain.clone());
        job.append(&h.text[m.clone()], 0.0, mark.clone());
        at = m.end;
    }
    job.append(&h.text[at..], 0.0, plain);
    job
}

/// Draws text on a row's middle line, `x` from its left edge and cut off at `most`. Returns its width.
pub(crate) fn put(ui: &Ui, row: egui::Rect, x: f32, align: Align2, mut job: LayoutJob, most: f32) -> f32 {
    job.wrap = TextWrapping::truncate_at_width(most.max(0.0));
    let galley = ui.painter().layout_job(job);
    let at = align.anchor_size(egui::pos2(row.left() + x, row.center().y), galley.size());
    let width = galley.size().x;
    ui.painter().galley(at.min, galley, Color32::PLACEHOLDER);
    width
}

pub(crate) fn count(n: usize, one: &str) -> String {
    if n == 1 {
        format!("1 {one}")
    } else {
        format!("{n} {one}s")
    }
}

/// What the search came to, in words.
fn summary(r: &Results, query: &str) -> String {
    if let Some(problem) = &r.problem {
        return problem.clone();
    }
    let lines: usize = r.found.iter().map(|f| f.hits.len()).sum();
    let notes = count(r.found.len(), "note");
    let mut text = match (r.found.len(), lines) {
        (0, _) => "Nothing found".to_string(),
        (_, 0) => notes,
        _ => format!("{} in {notes}", count(lines, "line")),
    };
    if r.cut {
        text = format!("The first {text}. There are more");
    }
    let small = |w: &str| matches!(w, "from" | "where" | "From" | "Where");
    if r.found.is_empty() && query.split_whitespace().any(small) {
        text += ". To search with FROM and WHERE, write them in capitals";
    }
    for more in unsearched(r) {
        text += &format!(". {more}");
    }
    text
}

/// What a search couldn't look at, a sentence for each kind.
pub(crate) fn unsearched(r: &Results) -> Vec<String> {
    let mut out = Vec::new();
    if r.bad_fields > 0 {
        out.push(format!("The front matter of {} has a mistake in it, so its fields weren't searched", count(r.bad_fields, "note")));
    }
    if r.unread > 0 {
        out.push(format!("{} couldn't be read", count(r.unread, "file")));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app_ui::tests::Window;
    use egui::{Event, Key, Modifiers, PointerButton, Rect};

    type Texts = Vec<(String, Rect)>;

    /// Opens the tab with its keys.
    fn open(w: &mut Window) {
        let modifiers = Modifiers { ctrl: true, shift: true, command: true, ..Default::default() };
        w.frame(vec![Event::Key { key: Key::F, physical_key: None, pressed: true, repeat: false, modifiers }]);
        w.frame(vec![]);
    }

    /// Draws frames until the search is done.
    fn wait(w: &mut Window) -> Texts {
        let start = std::time::Instant::now();
        w.frame(vec![]);
        while w.app.search.searcher.busy() {
            assert!(start.elapsed().as_secs() < 30, "the search didn't end");
            std::thread::sleep(Duration::from_millis(2));
            w.frame(vec![]);
        }
        w.frame(vec![])
    }

    fn has(texts: &Texts, text: &str) -> bool {
        texts.iter().any(|(t, _)| t == text)
    }

    fn selected(w: &Window) -> (String, String) {
        let d = &w.app.docs[w.app.active.unwrap()];
        let (a, b) = get_sel(&w.ctx, d.editor_id(), usize::MAX);
        (d.title.clone(), d.text.chars().skip(a).take(b - a).collect())
    }

    #[test]
    fn a_result_opens_its_note_with_the_match_selected() {
        let mut w = Window::with("search-open", &["Equipment/Oven/log.md", "a.md"]);
        std::fs::write(w.dir.join("Equipment/Oven/log.md"), "---\ntype: observation\n---\n\n  4 °C over: the Cure oven drifted\n").unwrap();
        w.app.s.show_sidebar = false;
        w.app.distraction = true;
        open(&mut w);
        let drawn = w.frame(vec![]);
        assert!(has(&drawn, "WHERE title LIKE '%oven%'"), "an empty field shows what can be typed");
        w.typed("cure type:observation");
        let drawn = wait(&mut w);
        assert!(has(&drawn, "1 line in 1 note") && has(&drawn, "log.md"));
        let at = Window::at(&drawn, "4 °C over: the Cure oven drifted");
        w.click(at, PointerButton::Primary);
        assert_eq!(selected(&w), ("log.md".into(), "Cure".into()));
        // the keys again: the old query is selected, so typing starts a new one
        open(&mut w);
        w.typed("nowhere from here");
        assert_eq!(w.app.search.query, "nowhere from here");
        let drawn = wait(&mut w);
        assert!(has(&drawn, "Nothing found. To search with FROM and WHERE, write them in capitals"));
    }

    #[test]
    fn a_folder_is_chosen_from_those_offered() {
        let mut w = Window::with("search-from", &["1 Projects/Tool Shed/log.md", "a.md"]);
        open(&mut w);
        w.typed("text FROM too");
        let drawn = wait(&mut w);
        assert!(has(&drawn, "There's no folder \"too\""));
        w.click(Window::at(&drawn, "1 Projects/Tool Shed"), PointerButton::Primary);
        // the cursor is after it, to go on typing
        w.typed(" WHERE file = log");
        assert_eq!(w.app.search.query, "text FROM 1 Projects/Tool Shed WHERE file = log");
        let drawn = wait(&mut w);
        assert!(has(&drawn, "1 line in 1 note") && has(&drawn, "log.md"));
        w.typed(" AND");
        let drawn = wait(&mut w);
        assert!(drawn.iter().any(|(t, _)| t.starts_with("A condition goes here")) && !has(&drawn, "log.md"));
    }

    /// Unsaved text is searched, and an untitled document opens by its tab.
    #[test]
    fn what_is_typed_and_what_changes_on_disk_is_found() {
        let mut w = Window::with("search-live", &["a.md"]);
        w.app.new_doc("first\n\nthe washer leaks\n".into(), None);
        w.app.new_doc("second\n".into(), None);
        open(&mut w);
        w.typed("washer");
        let drawn = wait(&mut w);
        assert!(has(&drawn, "1 line in 1 note"));
        w.click(Window::at(&drawn, "the washer leaks"), PointerButton::Primary);
        assert_eq!(selected(&w), ("Untitled".into(), "washer".into()));
        // the results follow the text, once typing stops
        w.app.docs[1].text.push_str("a washer\n");
        w.app.last_edit = std::time::Instant::now();
        w.frame(vec![]);
        assert!(!w.app.search.searcher.busy());
        w.app.last_edit -= PAUSE;
        assert!(has(&wait(&mut w), "2 lines in 2 notes"));
        // another program writes a file
        std::fs::write(w.dir.join("a.md"), "washer\n").unwrap();
        w.app.search.changed = true;
        assert!(has(&wait(&mut w), "3 lines in 3 notes"));
    }

    /// A result can be out of date. Then nothing may happen to the note that's open.
    #[test]
    fn a_result_that_is_gone_leaves_the_open_note_alone() {
        let mut w = Window::with("search-gone", &["a.md"]);
        w.app.new_doc("one two\n".into(), None);
        let id = w.app.docs[0].editor_id();
        set_sel(&w.ctx, id, (1, 1));
        let hit = Hit { line: 1, col: 4, len: 30, text: String::new(), marks: Vec::new() };
        for place in [Place::File(w.dir.join("gone.md")), Place::Tab(99)] {
            w.app.queue.push(Cmd::OpenResult { place, hit: Some(hit.clone()) });
            w.frame(vec![]);
            assert_eq!(get_sel(&w.ctx, id, 99), (1, 1));
        }
        // the line got shorter
        w.app.queue.push(Cmd::OpenResult { place: Place::Tab(w.app.docs[0].id), hit: Some(hit) });
        w.frame(vec![]);
        assert_eq!(selected(&w).1, "two");
    }

    const DATELESS: &str = "FROM Tasks WHERE status = 'closed' AND NOT closed LIKE '____-__-__'";

    fn on_disk(file: &std::path::Path) -> Vec<(String, String)> {
        let text = std::fs::read_to_string(file).unwrap_or("{}".into());
        serde_json::from_str::<std::collections::BTreeMap<String, String>>(&text).unwrap().into_iter().collect()
    }

    fn pair(name: &str, query: &str) -> (String, String) {
        (name.into(), query.into())
    }

    /// Answers the dialog that asks for a name, with Enter.
    fn save_as(w: &mut Window, query: &str, name: &str) {
        w.app.show_search();
        w.app.search.query = query.into();
        w.app.queue.push(Cmd::SaveSearch);
        for _ in 0..3 {
            w.frame(vec![]);
        }
        let Some(Dialog::SaveSearch { name: field, .. }) = &mut w.app.dialog else { panic!("no dialog: {}", w.app.status) };
        *field = name.into();
        w.key(Key::Enter);
        w.frame(vec![]);
    }

    /// From the button to the file, and back from the list and from the command search.
    #[test]
    fn a_search_is_saved_and_run_again() {
        let mut w = Window::with("saved-run", &["Tasks/done.md", "Tasks/dated.md", "a.md"]);
        std::fs::write(w.dir.join("Tasks/done.md"), "---\nstatus: closed\nclosed:\n---\n").unwrap();
        std::fs::write(w.dir.join("Tasks/dated.md"), "---\nstatus: closed\nclosed: 2026-12-30\n---\n").unwrap();
        open(&mut w);
        w.typed(DATELESS);
        wait(&mut w);
        let icon = w.app.ui_icons.get(&w.ctx.clone(), "bookmark", 14).unwrap().id();
        let shapes = w.shapes(true, vec![]);
        let button = shapes.iter().find(|c| c.shape.texture_id() == icon).expect("the button is drawn").shape.visual_bounding_rect().center();
        w.click(button, PointerButton::Primary);
        w.typed("Closed without a date");
        let drawn = w.frame(vec![]);
        assert!(has(&drawn, DATELESS), "the dialog shows what is saved");
        w.click(Window::at(&drawn, "Save"), PointerButton::Primary);
        assert_eq!(on_disk(&w.dir.join(".pyroxene/searches.json")), [pair("Closed without a date", DATELESS)]);

        // it's listed while the field is empty
        w.app.search.query.clear();
        w.frame(vec![]);
        let drawn = w.frame(vec![]);
        w.click(Window::at(&drawn, "Closed without a date"), PointerButton::Primary);
        assert_eq!(w.app.search.query, DATELESS);
        let drawn = wait(&mut w);
        assert!(has(&drawn, "1 note") && has(&drawn, "done.md") && !has(&drawn, "dated.md"));

        // and found in the command search, from another tab
        w.app.search.query.clear();
        w.app.show_side(SideTop::Files);
        w.app.queue.push(Cmd::Palette);
        w.frame(vec![]);
        w.frame(vec![]);
        w.typed("without a date");
        let drawn = w.frame(vec![]);
        Window::at(&drawn, "Search: Closed without a date");
        w.key(Key::Enter);
        assert!(has(&wait(&mut w), "done.md"));
    }

    #[test]
    fn a_saved_search_is_replaced_renamed_and_deleted_only_when_asked() {
        let mut w = Window::with("saved-change", &["a.md"]);
        let file = w.dir.join(".pyroxene/searches.json");
        save_as(&mut w, "oven", "Ovens");
        save_as(&mut w, "paint", "Paint");
        assert_eq!(on_disk(&file), [pair("Ovens", "oven"), pair("Paint", "paint")]);

        // Enter doesn't lose the old search, the button that says so does
        save_as(&mut w, "cure oven", "ovens");
        assert!(w.app.dialog.is_some());
        assert_eq!(on_disk(&file), [pair("Ovens", "oven"), pair("Paint", "paint")]);
        let drawn = w.frame(vec![]);
        w.click(Window::at(&drawn, "Replace"), PointerButton::Primary);
        assert_eq!(on_disk(&file), [pair("Paint", "paint"), pair("ovens", "cure oven")]);

        // one that was run and changed is offered under its name
        w.app.queue.push(Cmd::RunSavedSearch("Paint".into()));
        w.frame(vec![]);
        w.frame(vec![]);
        w.typed(" FROM Shop");
        w.app.queue.push(Cmd::SaveSearch);
        w.frame(vec![]);
        assert!(matches!(&w.app.dialog, Some(Dialog::SaveSearch { name, query, old: None }) if name == "Paint" && query == "paint FROM Shop"));
        w.app.dialog = None;

        w.app.queue.push(Cmd::RenameSearch("Paint".into()));
        for _ in 0..3 {
            w.frame(vec![]);
        }
        w.typed(" shop");
        w.key(Key::Enter);
        w.frame(vec![]);
        assert_eq!(on_disk(&file), [pair("Paint shop", "paint"), pair("ovens", "cure oven")]);

        for (button, left) in [("Cancel", 2), ("Delete", 1)] {
            w.app.queue.push(Cmd::DeleteSearch("Paint shop".into()));
            for _ in 0..3 {
                w.frame(vec![]);
            }
            let drawn = w.frame(vec![]);
            w.click(Window::at(&drawn, button), PointerButton::Primary);
            assert!(w.app.dialog.is_none());
            assert_eq!(on_disk(&file).len(), left, "{button}");
        }
        // it can still be in the command search of a frame ago
        w.app.queue.push(Cmd::RunSavedSearch("Paint shop".into()));
        w.frame(vec![]);
        assert!(w.app.status_err);
    }

    /// The settings can name another folder. The searches from before stay where they were, and that's said.
    #[test]
    fn saved_searches_can_be_kept_somewhere_else() {
        let mut w = Window::with("saved-place", &["Project/a.md", "Other/b.md"]);
        let (project, other, shared) = (w.dir.join("Project"), w.dir.join("Other"), w.dir.join("Shared"));
        w.app.s.folder = Some(project.clone());
        w.frame(vec![]);
        save_as(&mut w, "oven", "Ovens");
        // nothing is read or said while the folder is being typed
        w.app.dialog = Some(Dialog::Settings);
        w.app.s.searches_folder = shared.display().to_string();
        w.frame(vec![]);
        assert_eq!(w.app.saved.list.len(), 1);
        w.app.dialog = None;
        w.frame(vec![]);
        assert!(w.app.saved.list.is_empty());
        assert!(w.app.status.contains("1 search stayed in") && w.app.status.contains(".pyroxene"), "{}", w.app.status);
        save_as(&mut w, "paint", "Paint");
        assert_eq!(on_disk(&shared.join("searches.json")), [pair("Paint", "paint")]);
        assert_eq!(on_disk(&project.join(".pyroxene/searches.json")), [pair("Ovens", "oven")]);

        // a full path is the same in the next project, and another folder is no reason for the message
        w.app.status.clear();
        w.app.s.folder = Some(other.clone());
        w.frame(vec![]);
        assert_eq!(w.app.saved.named("paint").map(|s| s.query.as_str()), Some("paint"));
        w.app.s.searches_folder = "Meta".into();
        w.frame(vec![]);
        save_as(&mut w, "b", "B");
        assert_eq!(on_disk(&other.join("Meta/searches.json")), [pair("B", "b")]);
        w.app.status.clear();
        w.app.s.folder = Some(project);
        w.frame(vec![]);
        assert!(w.app.saved.list.is_empty() && w.app.status.is_empty(), "{}", w.app.status);
    }

    /// A file with a Git conflict in it says so, and is left alone. Put right by another program, it's read again.
    #[test]
    fn a_broken_file_of_searches_is_shown_and_kept() {
        let mut w = Window::with("saved-broken", &["a.md"]);
        let file = w.dir.join(".pyroxene/searches.json");
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, "{\n<<<<<<< HEAD\n").unwrap();
        w.app.saved.stale = true;
        open(&mut w);
        let drawn = w.frame(vec![]);
        assert!(drawn.iter().any(|(t, _)| t.contains("has a mistake in it")), "{drawn:?}");
        w.typed("oven");
        w.app.queue.push(Cmd::SaveSearch);
        w.frame(vec![]);
        assert!(w.app.dialog.is_none() && w.app.status_err);
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "{\n<<<<<<< HEAD\n");
        std::fs::write(&file, "{\"Theirs\": \"theirs\"}").unwrap();
        w.app.saved.stale = true;
        w.frame(vec![]);
        assert!(w.app.saved.problem.is_none() && w.app.saved.named("Theirs").is_some());
    }

    /// A search can't be saved before there is one, while it's wrong, or with nowhere to keep it.
    #[test]
    fn what_cant_be_saved_says_why() {
        let mut w = Window::with("saved-not", &["a.md"]);
        for (query, folder, why) in [("  ", true, "Type a search first"), ("WHERE status", true, "can't be saved yet"), ("oven", false, "Open a folder first")] {
            w.app.s.folder = folder.then(|| w.dir.clone());
            w.app.search.query = query.into();
            w.app.queue.push(Cmd::SaveSearch);
            w.frame(vec![]);
            assert!(w.app.dialog.is_none() && w.app.status.contains(why), "{query}: {}", w.app.status);
        }
    }

    /// Draws frames until a text is there.
    fn until(w: &mut Window, text: &str) -> Texts {
        let start = std::time::Instant::now();
        loop {
            w.frame(vec![]);
            let drawn = w.frame(vec![]);
            if has(&drawn, text) {
                return drawn;
            }
            assert!(start.elapsed().as_secs() < 30, "no {text:?} in {drawn:?}");
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    /// The button called `text` in the row with `other`: a dialog's title can say the same.
    fn beside(drawn: &Texts, text: &str, other: &str) -> egui::Pos2 {
        let y = Window::at(drawn, other).y;
        drawn.iter().find(|(t, r)| t == text && (r.center().y - y).abs() < 10.0).expect(text).1.center()
    }

    fn write(w: &Window, files: &[(&str, &str)]) {
        for (f, text) in files {
            std::fs::write(w.dir.join(f), text).unwrap();
        }
    }

    /// From the button to the files, with their links, and all the way back.
    #[test]
    fn found_notes_are_moved_and_moved_back() {
        let names = ["Tasks/Closed/old.md", "Tasks/done.md", "Tasks/old.md", "Tasks/open.md", "Tasks/shut.md", "index.md"];
        let mut w = Window::with("move-found", &names);
        let closed = "---\nstatus: closed\n---\n";
        let index = "[d](Tasks/done.md) and [s](Tasks/shut.md)\n";
        write(&w, &[("Tasks/Closed/old.md", closed), ("Tasks/old.md", closed), ("Tasks/open.md", "---\nstatus: open\n---\n"), ("index.md", index)]);
        write(&w, &[("Tasks/done.md", &format!("{closed}[i](../index.md)\n")), ("Tasks/shut.md", closed)]);
        // a tab with unsaved text goes along
        let shut = w.dir.join("Tasks").join("shut.md");
        w.app.open_path(&shut);
        w.app.docs[0].text.push_str("typed\n");
        w.app.docs[0].dirty = true;
        open(&mut w);
        w.typed("FROM Tasks WHERE status = closed");
        wait(&mut w);
        let icon = w.app.ui_icons.get(&w.ctx.clone(), "folder-input", 14).unwrap().id();
        let shapes = w.shapes(true, vec![]);
        let button = shapes.iter().find(|c| c.shape.texture_id() == icon).expect("the button is drawn").shape.visual_bounding_rect().center();
        w.click(button, PointerButton::Primary);
        let drawn = until(&mut w, "done.md");
        assert!(has(&drawn, "Move 4 Notes"));
        // nothing can move before there's a folder, and Enter only picks that
        w.click(Window::at(&drawn, "Move 4 Notes"), PointerButton::Primary);
        assert!(w.app.dialog.is_some());
        let Some(Dialog::MoveNotes(m)) = &mut w.app.dialog else { panic!() };
        m.into = "clos".into();
        w.key(Key::Enter);
        let drawn = until(&mut w, "Move 2 Notes to Closed");
        assert!(has(&drawn, "1 note in this folder already") && has(&drawn, "the folder has a file with this name"));
        assert!(w.dir.join("Tasks/done.md").exists());
        w.click(Window::at(&drawn, "Move 2 Notes to Closed"), PointerButton::Primary);

        let there = |w: &Window| names.map(|n| w.dir.join(n).exists());
        assert_eq!(there(&w), [true, false, true, true, false, true]);
        assert_eq!(std::fs::read_to_string(w.dir.join("Tasks/Closed/old.md")).unwrap(), closed);
        let d = &w.app.docs[0];
        assert!(d.dirty && d.text.ends_with("typed\n") && d.path == Some(w.dir.join("Tasks").join("Closed").join("shut.md")), "{:?}", d.path);
        // the links are asked about once, for both
        let drawn = until(&mut w, "Leave Them");
        w.click(beside(&drawn, "Update Links", "Leave Them"), PointerButton::Primary);
        assert!(w.app.dialog.is_none(), "answered");
        let read = |w: &Window, f: &str| std::fs::read_to_string(w.dir.join(f)).unwrap();
        assert_eq!(read(&w, "index.md"), "[d](Tasks/Closed/done.md) and [s](Tasks/Closed/shut.md)\n");
        assert_eq!(read(&w, "Tasks/Closed/done.md"), format!("{closed}[i](../../index.md)\n"));

        // moving them again does nothing: they're there
        w.app.queue.push(Cmd::MoveFound);
        until(&mut w, "done.md");
        let Some(Dialog::MoveNotes(m)) = &mut w.app.dialog else { panic!() };
        m.into = "Tasks/Closed".into();
        until(&mut w, "Move 0 Notes to Closed");
        w.app.dialog = None;

        let drawn = until(&mut w, "Move Them Back");
        w.click(Window::at(&drawn, "Move Them Back"), PointerButton::Primary);
        assert_eq!(there(&w), [true; 6]);
        assert_eq!(w.app.docs[0].path, Some(shut));
        let drawn = until(&mut w, "Leave Them");
        w.click(beside(&drawn, "Update Links", "Leave Them"), PointerButton::Primary);
        assert!(w.app.dialog.is_none(), "answered");
        assert_eq!(read(&w, "index.md"), index);
        assert_eq!(read(&w, "Tasks/done.md"), format!("{closed}[i](../index.md)\n"));
        assert!(!has(&w.frame(vec![]), "Move Them Back"));
    }

    /// What was renamed or deleted since, and a place that's taken by now.
    #[test]
    fn notes_go_back_as_far_as_they_can() {
        let mut w = Window::with("move-back", &["a.md", "b.md", "c.md", "d.md", "Done/x.md"]);
        let at = |w: &Window, f: &str| w.dir.join(f);
        let done = at(&w, "Done");
        let files = ["a.md", "b.md", "c.md", "d.md"].map(|f| at(&w, f)).to_vec();
        w.app.queue.push(Cmd::MoveNotes { files, dir: done.clone() });
        w.frame(vec![]);
        assert_eq!(w.app.status, "Moved 4 notes to Done");
        w.app.queue.push(Cmd::Rename { from: done.join("a.md"), name: "a2.md".into() });
        w.frame(vec![]);
        w.app.trash = |p| std::fs::remove_file(p).map_err(|e| e.to_string());
        w.app.delete_path(&done.join("b.md"), false);
        std::fs::write(at(&w, "c.md"), "new\n").unwrap();
        w.app.queue.push(Cmd::MoveNotesBack);
        w.frame(vec![]);
        assert_eq!(w.app.status, "Moved 2 notes back");
        assert!(matches!(&w.app.dialog, Some(Dialog::Info(_, why)) if why.contains("1 note couldn't be moved") && why.contains("c.md is already there")));
        assert!(at(&w, "a2.md").exists() && at(&w, "d.md").exists() && done.join("c.md").exists());
        assert_eq!(std::fs::read_to_string(at(&w, "c.md")).unwrap(), "new\n");
        // the one that stayed can be tried again
        w.app.dialog = None;
        std::fs::remove_file(at(&w, "c.md")).unwrap();
        w.app.queue.push(Cmd::MoveNotesBack);
        w.frame(vec![]);
        assert!(w.app.dialog.is_none() && at(&w, "c.md").exists() && w.app.search.moved.is_none());
    }

    #[test]
    fn notes_arent_moved_once_another_folder_is_open() {
        let mut w = Window::with("move-elsewhere", &["One/a.md", "One/Sub/x.md", "Two/b.md"]);
        let (one, two) = (w.dir.join("One"), w.dir.join("Two"));
        w.app.s.folder = Some(two);
        w.app.queue.push(Cmd::MoveNotes { files: vec![one.join("a.md")], dir: one.join("Sub") });
        w.frame(vec![]);
        assert!(one.join("a.md").exists() && w.app.status_err);
        w.app.queue.push(Cmd::MoveNotesBack);
        w.frame(vec![]);
        assert!(w.app.status.contains("no moved notes"));
    }
}
