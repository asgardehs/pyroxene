//! The quick switcher (Ctrl+P): a field over the window with the files that match what's typed in it.
//! What matches, and in which order, is `switcher.rs`.

use crate::app::*;
use crate::file_icons;
use crate::folder;
use crate::switcher::{rank, Source};
use crate::theme;
use egui::text::{LayoutJob, TextWrapping};
use egui::{Align2, Color32, Context, FontId, Id, Key, RichText, Sense, Ui, Vec2};
use std::path::PathBuf;

/// No more rows than this: by then, typing another letter is quicker than scrolling.
const MOST_ROWS: usize = 50;
const ROW: f32 = 28.0;

/// The switcher while it's open.
#[derive(Default)]
pub(crate) struct Switcher {
    query: String,
    /// The rows: indices into the finder's files
    hits: Vec<usize>,
    /// The row after them makes a note with this name
    create: Option<String>,
    /// There are note templates, so the last row makes that note from one
    templates: bool,
    /// The row Enter takes
    pick: usize,
    /// The file on that row, to find it again in a new list
    picked: Option<PathBuf>,
    /// Enter came before there was anything to open
    enter: bool,
    /// The query and list the rows are for
    rows_for: Option<(String, u64, bool)>,
    /// The field has been given the keyboard
    focused: bool,
    /// Bring the picked row into view
    scroll: bool,
}

impl Switcher {
    fn rows(&self) -> usize {
        self.hits.len() + if self.create.is_some() { 1 + usize::from(self.templates) } else { 0 }
    }

    /// Moves the pick, from the last row on to the first and back.
    fn step(&mut self, by: isize) {
        if self.rows() > 0 {
            self.pick = (self.pick as isize + by).rem_euclid(self.rows() as isize) as usize;
            self.scroll = true;
        }
    }
}

impl App {
    /// Opens the switcher, or closes it when it's open.
    pub(crate) fn toggle_switcher(&mut self, ctx: &Context) {
        if self.switcher.is_some() {
            return self.close_switcher();
        }
        let templates = self.s.folder.is_some() && !self.note_templates().is_empty();
        self.switcher = Some(Switcher { templates, ..Default::default() });
        self.list_files(ctx);
    }

    /// Closes the switcher, and typing goes on in the document.
    pub(crate) fn close_switcher(&mut self) {
        self.switcher = None;
        self.finder.stop();
        self.focus_editor = true;
    }

    fn list_files(&mut self, ctx: &Context) {
        let ctx = ctx.clone();
        self.finder.start(self.switcher_source(), &self.s.recent_files, move || ctx.request_repaint());
    }

    fn switcher_source(&self) -> Source {
        Source { folder: self.s.folder.clone(), hidden: self.folders.show_hidden }
    }

    /// Keeps the list up to date while the switcher is open. `changed`: files in the folder changed.
    pub(crate) fn poll_switcher(&mut self, ctx: &Context, changed: bool) {
        if self.switcher.is_none() {
            return;
        }
        if self.dialog.is_some() {
            // it needs the keyboard, and may be about the document
            self.switcher = None;
            return self.finder.stop();
        }
        if self.finder.poll() || changed && self.finder.changed() || !self.finder.is_of(&self.switcher_source()) {
            self.list_files(ctx);
        }
    }

    /// Works out the rows again if the query or the list is another one.
    fn update_rows(&mut self, sw: &mut Switcher) {
        let now = (sw.query.clone(), self.finder.version, self.finder.busy());
        if sw.rows_for.as_ref() == Some(&now) {
            return;
        }
        let same_query = sw.rows_for.as_ref().is_some_and(|(q, ..)| *q == sw.query);
        let files = &self.finder.list.files;
        let current = self.active.and_then(|i| self.docs[i].path.as_deref());
        sw.hits = rank(&sw.query, files, &self.s.recent_files, current);
        sw.hits.truncate(MOST_ROWS);
        // only once the folder has been read is it certain that the note isn't there
        let name = folder::note_name(&sw.query);
        let free = |root: &PathBuf| std::fs::symlink_metadata(root.join(&name)).is_err();
        let can = !sw.query.trim().is_empty() && !self.finder.busy() && folder::check_name(&name).is_ok();
        sw.create = (can && self.s.folder.as_ref().is_some_and(free)).then_some(name);
        if !same_query {
            (sw.pick, sw.enter, sw.scroll) = (0, false, true);
        } else if sw.pick > 0 {
            // someone moved down to a file, and the new list may have it on another row
            let there = sw.hits.iter().position(|&i| Some(&files[i].path) == sw.picked.as_ref());
            sw.pick = there.unwrap_or(sw.pick).min(sw.rows().saturating_sub(1));
        }
        sw.rows_for = Some(now);
    }

    /// Draws the switcher, if it's open, and does what was chosen in it.
    pub(crate) fn switcher(&mut self, ctx: &Context) {
        let Some(mut sw) = self.switcher.take() else { return };
        let c = self.chrome();
        let id = Id::new("switcher");
        let screen = ctx.content_rect();
        let width = 600.0_f32.min(screen.width() - 32.0);
        // before the field sees them: it would move its cursor, or give the keyboard away
        for (shift, key, by) in [(false, Key::ArrowUp, -1), (false, Key::ArrowDown, 1), (true, Key::Tab, -1), (false, Key::Tab, 1)] {
            while take_key(ctx, false, shift, false, key) {
                sw.step(by);
            }
        }
        let mut chosen = None;
        let area = egui::Area::new(Id::new("switcher_popup"))
            .order(egui::Order::Foreground)
            .fixed_pos(egui::pos2(screen.center().x - width / 2.0, screen.top() + 48.0))
            .show(ctx, |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    ui.set_width(width - 14.0);
                    let field = egui::TextEdit::singleline(&mut sw.query)
                        .id(id)
                        .hint_text(RichText::new("Go to file").color(c.text_dim))
                        .desired_width(f32::INFINITY)
                        .margin(egui::Margin { left: 30, right: 8, top: 7, bottom: 7 })
                        .background_color(c.frame)
                        .lock_focus(true)
                        .return_key(None);
                    let field = ui.add(field);
                    self.ui_icons.paint(ui, "search", egui::pos2(field.rect.left() + 16.0, field.rect.center().y), 14.0, c.text_dim);
                    self.update_rows(&mut sw);
                    if take_key(ctx, false, false, false, Key::Enter) {
                        sw.enter = true;
                    }
                    if sw.enter && sw.rows() > 0 {
                        chosen = Some(sw.pick);
                    }
                    sw.enter &= self.finder.busy();
                    ui.add_space(4.0);
                    let height = (12.0 * ROW).min(screen.height() - 160.0).max(ROW);
                    // egui keeps the popup's last size, and without `min_scrolled_height` a list that was short
                    // stays short
                    egui::ScrollArea::vertical().max_height(height).min_scrolled_height(height).auto_shrink([false, true]).show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        for row in 0..sw.rows() {
                            let resp = self.switcher_row(ui, &sw, row);
                            if resp.clicked() {
                                chosen = Some(row);
                            }
                            if sw.scroll && row == sw.pick {
                                resp.scroll_to_me(None);
                            }
                        }
                        sw.scroll = false;
                    });
                    if let Some(note) = self.switcher_note(&sw) {
                        ui.add_space(2.0);
                        ui.label(RichText::new(note).size(12.0).color(c.text_dim));
                    }
                });
            });
        if let Some(row) = chosen {
            match (sw.hits.get(row), sw.create, self.s.folder.clone()) {
                (Some(&i), ..) => self.queue.push(Cmd::OpenPath(self.finder.list.files[i].path.clone())),
                (None, Some(name), Some(dir)) if row == sw.hits.len() => self.queue.push(Cmd::CreateNote { dir, name }),
                (None, Some(name), _) => {
                    self.queue.push(Cmd::NoteFromTemplate(name.strip_suffix(".md").unwrap_or(&name).to_string()));
                }
                _ => {}
            }
            return self.close_switcher();
        }
        // the window going behind another one doesn't count as losing the keyboard
        if !ctx.memory(|m| m.has_focus(id)) {
            let inside = ctx.input(|i| i.pointer.latest_pos()).is_some_and(|p| area.response.rect.contains(p));
            if sw.focused && !inside {
                // a click somewhere else: the keyboard is already where it should be
                return self.finder.stop();
            }
            ctx.memory_mut(|m| m.request_focus(id));
            sw.focused = true;
        }
        sw.picked = sw.hits.get(sw.pick).map(|&i| self.finder.list.files[i].path.clone());
        self.switcher = Some(sw);
    }

    /// What to say under the rows.
    fn switcher_note(&self, sw: &Switcher) -> Option<String> {
        if self.finder.list.files.is_empty() && self.finder.busy() {
            Some("Reading the folder...".into())
        } else if sw.rows() == 0 {
            Some(if sw.query.trim().is_empty() { "No files yet" } else { "No matching file" }.into())
        } else if self.finder.list.cut {
            Some(format!("The folder has more than {} files, so some aren't listed", self.finder.list.files.len()))
        } else if self.s.folder.is_none() {
            Some("No folder is open, so these are the files you opened lately".into())
        } else {
            None
        }
    }

    /// One row: a file's icon, name and title, and its folder on the right.
    fn switcher_row(&mut self, ui: &mut Ui, sw: &Switcher, row: usize) -> egui::Response {
        let c = self.chrome();
        let x = theme::chrome_extra(c.dark);
        let (r, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), ROW), Sense::click());
        if row == sw.pick {
            ui.painter().rect_filled(r, 6.0, x.focus.gamma_multiply(0.45));
        } else if resp.hovered() {
            ui.painter().rect_filled(r, 6.0, x.hover);
        }
        // the dim colour is hard to read on the picked row
        let dim = if row == sw.pick { c.text } else { c.text_dim };
        let mid = r.center().y;
        let (mut left, mut right) = (r.left() + 34.0, r.right() - 10.0);
        // draws text cut off at `most`, on the row's middle line, and returns how wide it came out
        let put = |ui: &Ui, x: f32, align: Align2, text: &str, size: f32, color: Color32, most: f32| {
            let mut job = LayoutJob::simple_singleline(text.into(), FontId::proportional(size), color);
            job.wrap = TextWrapping::truncate_at_width(most.max(0.0));
            let galley = ui.painter().layout_job(job);
            let at = align.anchor_size(egui::pos2(x, mid), galley.size());
            let w = galley.size().x;
            ui.painter().galley(at.min, galley, color);
            w
        };
        let Some(&i) = sw.hits.get(row) else {
            let name = sw.create.as_deref().unwrap_or_default();
            self.ui_icons.paint(ui, "plus", egui::pos2(r.left() + 16.0, mid), 14.0, dim);
            let how = if row == sw.hits.len() { "" } else { " from a template..." };
            let name = if how.is_empty() { name } else { name.strip_suffix(".md").unwrap_or(name) };
            put(ui, left, Align2::LEFT_CENTER, &format!("New note \"{name}\"{how}"), 13.5, c.text, right - left);
            return resp;
        };
        self.row_icon(ui, egui::pos2(r.left() + 8.0, mid), file_icons::for_file(&self.finder.list.files[i].name), false);
        let f = &self.finder.list.files[i];
        right -= put(ui, right, Align2::RIGHT_CENTER, &f.folder, 12.0, dim, (right - left) * 0.4) + 12.0;
        left += put(ui, left, Align2::LEFT_CENTER, &f.name, 13.5, c.text, right - left) + 10.0;
        if let Some(title) = &f.title {
            put(ui, left, Align2::LEFT_CENTER, title, 12.5, dim, right - left);
        }
        resp
    }
}

#[cfg(test)]
mod tests {
    use crate::app::*;
    use crate::app_ui::tests::Window;
    use egui::{Event, Key, Modifiers, Rect};

    type Texts = Vec<(String, Rect)>;

    fn ctrl(w: &mut Window, key: Key) -> Texts {
        let modifiers = Modifiers { ctrl: true, command: true, ..Default::default() };
        w.frame(vec![Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers }]);
        w.frame(vec![])
    }

    /// Opens the switcher with its keys and waits until the folder has been read.
    fn open(w: &mut Window) -> Texts {
        ctrl(w, Key::P);
        assert!(w.app.switcher.is_some());
        wait(w)
    }

    fn wait(w: &mut Window) -> Texts {
        let start = std::time::Instant::now();
        while w.app.finder.busy() {
            assert!(start.elapsed().as_secs() < 30, "the folder wasn't read");
            std::thread::sleep(std::time::Duration::from_millis(2));
            w.frame(vec![]);
        }
        w.frame(vec![])
    }

    /// The rows' names, from top to bottom.
    fn rows(w: &mut Window) -> Vec<String> {
        w.frame(vec![]);
        let sw = w.app.switcher.as_ref().unwrap();
        let files = &w.app.finder.list.files;
        sw.hits.iter().map(|&i| files[i].name.clone()).chain(sw.create.iter().map(|n| format!("new {n}"))).collect()
    }

    fn active(w: &Window) -> (String, String) {
        let d = &w.app.docs[w.app.active.unwrap()];
        (d.title.clone(), d.text.clone())
    }

    #[test]
    fn typing_part_of_a_name_and_enter_opens_the_note() {
        let mut w = Window::with("switch-open", &["Equipment/Cure Oven.md", "plan.md", "washer.md"]);
        w.app.s.show_sidebar = false;
        w.app.distraction = true;
        open(&mut w);
        w.typed("cov");
        let drawn = w.frame(vec![]);
        Window::at(&drawn, "Cure Oven.md");
        Window::at(&drawn, "Equipment");
        w.key(Key::Enter);
        w.frame(vec![]);
        assert!(w.app.switcher.is_none());
        // typing goes on in the note, and neither the Enter nor the query got into it
        w.typed("!");
        let (title, text) = active(&w);
        assert_eq!((title.as_str(), text.replace('!', "")), ("Cure Oven.md", "text\n".into()));
        assert!(text.contains('!'));
    }

    /// The last row takes what was typed on to the template's questions.
    #[test]
    fn a_new_note_can_come_from_a_template() {
        let mut w = Window::with("switch-template", &["plan.md", "templates/notes/task.md.j2"]);
        std::fs::write(w.dir.join("templates/notes/task.md.j2"), "{{ title }}\n").unwrap();
        w.app.s.show_sidebar = false;
        open(&mut w);
        w.typed("Oven drift");
        let drawn = wait(&mut w);
        Window::at(&drawn, "New note \"Oven drift.md\"");
        Window::at(&drawn, "New note \"Oven drift\" from a template...");
        w.key(Key::ArrowUp);
        w.key(Key::Enter);
        w.frame(vec![]);
        let drawn = w.frame(vec![]);
        Window::at(&drawn, "Saves as Oven drift.md");
        assert!(w.app.switcher.is_none() && !w.dir.join("Oven drift.md").exists());
        w.key(Key::Enter);
        w.frame(vec![]);
        assert_eq!(active(&w), ("Oven drift.md".into(), "Oven drift\n".into()));
    }

    /// Twelve rows fit in the window, also when the list was empty or short a moment ago.
    #[test]
    fn the_list_grows_with_its_rows() {
        let names: Vec<String> = (10..30).map(|n| format!("note {n}.md")).collect();
        let mut w = Window::with("switch-rows", &names.iter().map(String::as_str).collect::<Vec<_>>());
        w.app.s.show_sidebar = false;
        let whole = |drawn: Texts| drawn.iter().filter(|(t, _)| t.starts_with("note ")).count();
        let drawn = open(&mut w);
        assert_eq!(whole(drawn), 12);
        w.typed("15");
        let drawn = w.frame(vec![]);
        assert_eq!(whole(drawn), 1);
        w.key(Key::Backspace);
        w.key(Key::Backspace);
        let drawn = w.frame(vec![]);
        assert_eq!(whole(drawn), 12);
    }

    /// Ctrl+P and Enter goes back to the note before this one, also when both are open.
    #[test]
    fn enter_alone_goes_back_to_the_last_note() {
        let mut w = Window::with("switch-back", &["a.md", "b.md", "c.md"]);
        for f in ["a.md", "b.md", "c.md", "a.md", "b.md"] {
            let p = w.dir.join(f);
            w.app.open_path(&p);
        }
        for (rows_now, then) in [(["a.md", "c.md", "b.md"], "a.md"), (["b.md", "c.md", "a.md"], "b.md")] {
            open(&mut w);
            assert_eq!(rows(&mut w), rows_now);
            w.key(Key::Enter);
            w.frame(vec![]);
            assert_eq!(active(&w).0, then);
        }
        assert_eq!(w.app.docs.len(), 3);
    }

    #[test]
    fn the_arrows_and_tab_move_the_pick_and_a_click_opens_a_row() {
        let mut w = Window::with("switch-keys", &["a.md", "b.md", "c.md"]);
        open(&mut w);
        let pick = |w: &Window| w.app.switcher.as_ref().unwrap().pick;
        for (key, at) in [(Key::ArrowDown, 1), (Key::Tab, 2), (Key::ArrowDown, 0), (Key::ArrowUp, 2)] {
            w.key(key);
            assert_eq!(pick(&w), at, "{key:?}");
        }
        w.typed("b");
        w.frame(vec![]);
        assert_eq!(pick(&w), 0);
        w.key(Key::Backspace);
        let drawn = w.frame(vec![]);
        // the folder browser lists it too, further left
        let row = drawn.iter().filter(|(t, _)| t == "c.md").map(|(_, r)| r.center()).max_by(|a, b| a.x.total_cmp(&b.x)).unwrap();
        w.click(row, egui::PointerButton::Primary);
        assert_eq!(active(&w).0, "c.md");
        assert!(w.app.switcher.is_none());
    }

    /// The last row makes the note, and is the only one when nothing matches. It isn't offered for a name
    /// that's taken or that no file can have.
    #[test]
    fn a_name_that_isnt_there_can_be_made() {
        let mut w = Window::with("switch-new", &["Cure Oven.md"]);
        open(&mut w);
        for (typed, listed) in [("cure", &["Cure Oven.md", "new cure.md"][..]), (" oven", &["Cure Oven.md"]), ("?", &[]), ("", &[])] {
            if typed == " oven" {
                // the very name, in the letters it has on disk
                w.app.switcher.as_mut().unwrap().query = "Cure Oven".into();
            } else {
                w.typed(typed);
            }
            assert_eq!(rows(&mut w), listed, "{typed:?}");
        }
        w.key(Key::Enter);
        assert!(w.app.switcher.is_some() && w.app.docs.is_empty(), "nothing to open");
        w.app.switcher.as_mut().unwrap().query = "Night shift".into();
        let drawn = w.frame(vec![]);
        Window::at(&drawn, "New note \"Night shift.md\"");
        w.key(Key::Enter);
        w.frame(vec![]);
        w.typed("Hi");
        assert_eq!(active(&w), ("Night shift.md".into(), "Hi".into()));
        assert_eq!(std::fs::read(w.dir.join("Night shift.md")).unwrap(), b"");
    }

    /// Escape, the same keys again, a click somewhere else and a dialog close it. Another window in
    /// front doesn't.
    #[test]
    fn it_closes_without_opening_anything() {
        let mut w = Window::with("switch-close", &["a.md", "b.md"]);
        let p = w.dir.join("a.md");
        w.app.open_path(&p);
        for way in 0..4 {
            open(&mut w);
            w.typed("b");
            w.frame_in(false, vec![Event::WindowFocused(false)]);
            w.frame_in(false, vec![]);
            w.frame(vec![Event::WindowFocused(true)]);
            assert!(w.app.switcher.is_some());
            match way {
                0 => drop(w.key(Key::Escape)),
                1 => drop(ctrl(&mut w, Key::P)),
                2 => drop(w.click(egui::pos2(900.0, 700.0), egui::PointerButton::Primary)),
                _ => {
                    w.app.dialog = Some(Dialog::About);
                    w.frame(vec![]);
                    w.app.dialog = None;
                }
            }
            w.frame(vec![]);
            assert!(w.app.switcher.is_none(), "way {way}");
            assert_eq!((w.app.docs.len(), active(&w).1.as_str()), (1, "text\n"), "way {way}");
        }
    }

    /// Ctrl+B is Bold in the editor. With the switcher over it, the note must not change unseen.
    #[test]
    fn the_notes_own_keys_do_nothing_behind_it() {
        let mut w = Window::with("switch-bold", &["a.md"]);
        let p = w.dir.join("a.md");
        w.app.open_path(&p);
        w.frame(vec![]);
        open(&mut w);
        ctrl(&mut w, Key::B);
        assert_eq!(active(&w).1, "text\n");
        w.key(Key::Escape);
        ctrl(&mut w, Key::B);
        assert_ne!(active(&w).1, "text\n");
    }

    /// Files that come and go while it's open are noticed, and the pick stays on its file.
    #[test]
    fn a_changed_folder_is_read_again() {
        let mut w = Window::with("switch-changed", &["b.md", "c.md"]);
        open(&mut w);
        w.key(Key::ArrowDown);
        std::fs::write(w.dir.join("a.md"), "---\ntitle: New\n---\n").unwrap();
        let ctx = w.ctx.clone();
        w.app.poll_switcher(&ctx, true);
        let drawn = wait(&mut w);
        assert_eq!(rows(&mut w), ["a.md", "b.md", "c.md"]);
        Window::at(&drawn, "New");
        assert_eq!(w.app.switcher.as_ref().unwrap().pick, 2);
    }

    /// Without a folder it lists the files opened lately, and can't make one.
    #[test]
    fn without_a_folder_it_lists_recent_files() {
        let mut w = Window::with("switch-recent", &["a.md", "b.md"]);
        w.app.s.folder = None;
        w.app.s.recent_files = vec![w.dir.join("b.md"), w.dir.join("gone.md"), w.dir.join("a.md")];
        open(&mut w);
        assert_eq!(rows(&mut w), ["b.md", "a.md"]);
        w.typed("a.m");
        assert_eq!(rows(&mut w), ["a.md"]);
    }
}
