//! The sidebar's Search tab (Ctrl+Shift+F): the query, and the notes and lines it finds. What a query
//! means and how the notes are read is `search.rs`.

use crate::app::*;
use crate::file_icons;
use crate::links::Outgoing;
use crate::search::{parse, with_folder, Found, Hit, Job, Place, Results, Searcher, Tab};
use crate::theme;
use egui::text::{LayoutJob, TextFormat, TextWrapping};
use egui::{Align2, Color32, Context, FontId, Id, RichText, Sense, Ui, Vec2};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::PathBuf;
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
                let tab = |d: &Doc| Tab { id: d.id, path: d.path.clone(), title: d.title.clone(), text: d.text.clone() };
                let job = Job { root: self.s.folder.clone(), hidden: self.s.show_hidden, query, tabs: self.docs.iter().map(tab).collect() };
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
        if self.panel_header(ui, "Search").contains(&"close") {
            self.s.show_sidebar = false;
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
        if self.search.query.trim().is_empty() {
            return self.search_examples(ui);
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

    fn search_examples(&mut self, ui: &mut Ui) {
        let c = self.chrome();
        egui::ScrollArea::vertical().id_salt("search_examples").show(ui, |ui| {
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
    if r.bad_fields > 0 {
        text += &format!(". The front matter of {} has a mistake in it, so its fields weren't searched", count(r.bad_fields, "note"));
    }
    if r.unread > 0 {
        text += &format!(". {} couldn't be read", count(r.unread, "file"));
    }
    text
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
}
