//! Commands, keyboard shortcuts, files and Git actions.

use crate::app::*;
use crate::code_colours::Language;
use crate::folder::{is_markdown, FolderBrowser, Naming};
use crate::git;
use crate::images::{self, Paste, Pasted};
use crate::markup::{self, Edit, MarkupAction, MarkupConfig};
use crate::note_templates::{self, Listed};
use crate::preview;
use crate::publish::{self, library::Place};
use crate::settings::Settings;
use crate::theme::{self, Chrome};
use crate::watch::{News, Watcher};
use crate::Args;
use egui::{Context, CornerRadius, Event, FontId, Id, Key, Margin, Stroke, Vec2, ViewportCommand};
use std::path::{Path, PathBuf};
use std::time::Instant;

/// How long typing must pause before the spelling is checked, and before the preview follows. A preview of
/// a very long document waits longer, because each one takes a moment.
pub(crate) const SPELLCHECK_DELAY_MS: u128 = 250;
pub(crate) const PREVIEW_REFRESH_MS: u128 = 300;
/// How long settings must stay changed before they're saved (dragging the sidebar changes them every frame).
pub(crate) const SETTINGS_SAVE_DELAY: std::time::Duration = std::time::Duration::from_secs(1);
pub(crate) const PREVIEW_REFRESH_SLOW_MS: u128 = 1000;
pub(crate) const PREVIEW_SLOW_LINES: usize = 10_000;

/// The files in a folder that's about to be deleted are counted this far.
pub(crate) const MOST_COUNTED: usize = 1000;

/// Why the preview's commands do nothing on a code or plain text file.
pub(crate) const NO_PREVIEW: &str = "Only Markdown and Typst files have a preview";

fn open_in_browser(ctx: &Context, file: &Path) {
    ctx.open_url(egui::OpenUrl::new_tab(file_address(file)));
}

/// A file's address for the web browser, with what means something else in an address (`#`, `?`, `%`)
/// escaped. A folder's ends in `/`, so what's in it can be added.
fn file_address(path: &Path) -> String {
    let whole = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
    let url = if whole.is_dir() { url::Url::from_directory_path(&whole) } else { url::Url::from_file_path(&whole) };
    url.map_or_else(|()| format!("file:///{}", whole.display()), String::from)
}

/// Shortcuts that work with or without an open document, as (Ctrl, Shift, Alt, key, command).
/// Most specific first. The palette's `keys` text must agree with these and `DOC_KEYS`: the test
/// `palette_shortcut_text_matches_the_real_keys` checks it.
pub(crate) const GLOBAL_KEYS: &[(bool, bool, bool, Key, Cmd)] = &[
    (true, true, false, Key::P, Cmd::Palette),
    (true, false, false, Key::P, Cmd::QuickOpen),
    (true, true, false, Key::S, Cmd::SaveAs),
    (false, true, true, Key::S, Cmd::SaveAll),
    (true, false, false, Key::S, Cmd::Save),
    (true, true, false, Key::N, Cmd::NoteFromTemplate(String::new())),
    (true, false, false, Key::N, Cmd::New),
    (true, false, false, Key::O, Cmd::Open),
    (true, false, false, Key::W, Cmd::Close),
    (true, false, false, Key::F4, Cmd::Close),
    (true, true, false, Key::B, Cmd::ToggleSidebar),
    (false, true, false, Key::F12, Cmd::ExternalPreview),
    (false, false, false, Key::F12, Cmd::TogglePreview),
    (true, false, false, Key::F11, Cmd::PreviewZoom),
    (false, false, false, Key::F11, Cmd::Presentation),
    (false, true, true, Key::Enter, Cmd::DistractionFree),
    (true, true, false, Key::Tab, Cmd::PrevTab),
    (true, false, false, Key::Tab, Cmd::NextTab),
    (true, false, false, Key::Equals, Cmd::ZoomIn),
    (true, false, false, Key::Plus, Cmd::ZoomIn),
    (true, true, false, Key::Equals, Cmd::ZoomIn),
    (true, true, false, Key::Plus, Cmd::ZoomIn),
    (true, false, false, Key::Minus, Cmd::ZoomOut),
    (true, false, false, Key::Num0, Cmd::ZoomReset),
    (false, false, true, Key::Z, Cmd::ToggleWrap),
    (true, true, false, Key::F, Cmd::Search),
    (true, false, false, Key::F, Cmd::Find),
    (true, false, false, Key::H, Cmd::Replace),
    (false, true, false, Key::F3, Cmd::FindPrev),
    (false, false, false, Key::F3, Cmd::FindNext),
    (true, false, false, Key::G, Cmd::GotoLine),
    (false, false, true, Key::G, Cmd::GitCommit),
];

/// Shortcuts that need an open document, in the same form as `GLOBAL_KEYS`.
pub(crate) const DOC_KEYS: &[(bool, bool, bool, Key, Cmd)] = &[
    (true, true, false, Key::K, Cmd::Markup(MarkupAction::QuickLink)),
    (true, false, false, Key::K, Cmd::Link),
    (true, true, false, Key::L, Cmd::Markup(MarkupAction::NumberedList)),
    (true, false, true, Key::L, Cmd::Markup(MarkupAction::CheckList)),
    (true, false, false, Key::L, Cmd::Markup(MarkupAction::BulletList)),
    (true, false, false, Key::B, Cmd::Markup(MarkupAction::Bold)),
    (true, false, false, Key::I, Cmd::Markup(MarkupAction::Italic)),
    (true, false, false, Key::Q, Cmd::Markup(MarkupAction::Quote)),
    (true, false, false, Key::Backtick, Cmd::Markup(MarkupAction::InlineCode)),
    (false, true, true, Key::I, Cmd::Markup(MarkupAction::QuickImage)),
    (false, false, true, Key::I, Cmd::Image),
    (false, false, true, Key::C, Cmd::Code),
    (true, false, false, Key::Num1, Cmd::Markup(MarkupAction::Heading(1))),
    (true, false, false, Key::Num2, Cmd::Markup(MarkupAction::Heading(2))),
    (true, false, false, Key::Num3, Cmd::Markup(MarkupAction::Heading(3))),
    (true, false, false, Key::Num4, Cmd::Markup(MarkupAction::Heading(4))),
    (true, false, false, Key::Num5, Cmd::Markup(MarkupAction::Heading(5))),
    (true, true, false, Key::Z, Cmd::RemoveFormatting),
    (true, true, false, Key::C, Cmd::CopyHtml),
    (false, true, false, Key::Delete, Cmd::DeleteLine),
    (false, false, false, Key::F2, Cmd::RenamePath(None)),
];

impl App {
    pub fn new(cc: &eframe::CreationContext, args: Args) -> Self {
        let shot = args.screenshot.clone();
        let s = if shot.is_some() { Settings::default() } else { Settings::load() };
        cc.egui_ctx.options_mut(|o| o.zoom_with_keyboard = false);
        let mut app = App::with_settings(s, shot);
        if app.shot.is_none() {
            app.settings_file = crate::settings::path();
            app.trash = crate::folder::to_trash;
            app.show_in_files = crate::folder::show_in_files;
            app.open_outside = crate::folder::open_outside;
            app.clipboard = crate::images::clipboard;
            app.own_templates = publish::library::own_dir();
            app.packages = publish::packages::Server::typst();
            app.update.ask = Some(crate::update::github());
            app.own_words = dirs::data_dir().map(|d| d.join("Pyroxene").join("dictionary.txt"));
        }
        // a language Harper doesn't have (an older Pyroxene could save any Windows language) becomes en-US
        let lang = app.s.dictionary.clone();
        app.speller.set_language(&lang);
        app.s.dictionary = app.speller.lang.clone();
        if app.shot.is_none() {
            let reopen = app.s.open_files.clone();
            for p in reopen {
                if p.exists() {
                    app.open_path(&p);
                }
            }
            let folder = app.s.folder.clone();
            app.git.refresh(folder.as_deref());
        }
        for f in args.files {
            app.open_path(&f);
        }
        // after the tabs are back, so restored text goes into the tab its file already has
        if app.shot.is_none() {
            app.watch_folder = true;
            app.recovery.root = crate::recovery::own_dir();
            app.offer_recovery();
        }
        app
    }

    /// Asks about unsaved text left by a crash, if there is any.
    pub(crate) fn offer_recovery(&mut self) {
        let found = self.recovery.find();
        if !found.is_empty() {
            self.dialog = Some(Dialog::Recover { found, sure: None });
        }
    }

    /// Opens recovered text in a tab, with unsaved changes: the file on disk isn't touched, and if it
    /// changed since, saving asks first. The old copy goes only once this run has its own.
    pub(crate) fn restore_copy(&mut self, f: &crate::recovery::Found) {
        let same_file = |d: &Doc| d.path.as_ref().and_then(|p| std::path::absolute(p).ok()) == f.meta.path;
        // the file's own tab, unless that has unsaved changes too: then a second tab, and both are kept
        let open = self.docs.iter().position(|d| f.meta.path.is_some() && !d.dirty && same_file(d));
        match open {
            Some(i) => self.active = Some(i),
            None => self.new_doc(String::new(), f.meta.path.clone()),
        }
        let Some(i) = self.active else { return };
        let d = &mut self.docs[i];
        d.text = f.text.clone();
        d.crlf = f.meta.crlf;
        // the copy is UTF-8, but saving it goes over the file
        d.not_utf8 = d.path.as_deref().and_then(|p| read_text(p).ok()).and_then(|(_, not_utf8)| not_utf8);
        d.dirty = true;
        // with no record of the file, treat whatever is there as changed, so saving asks
        d.disk = f.meta.disk.or(Some(DiskStamp { modified: std::time::SystemTime::UNIX_EPOCH, len: 0 }));
        let title = d.title.clone();
        match self.recovery.copy(&self.docs[i], Instant::now()) {
            Ok(()) => {
                self.recovery.forget(f);
                self.set_status(format!("Restored {title}. It isn't saved yet"), false);
            }
            Err(e) => self.set_status(format!("Restored {title}, but couldn't keep a recovery copy: {e}"), true),
        }
    }

    /// Keeps the recovery copies in step with the tabs, and comes back when the next one is due.
    pub(crate) fn update_recovery(&mut self, ctx: &Context) {
        match self.recovery.update(&self.docs, Instant::now()) {
            Ok(Some(wait)) => ctx.request_repaint_after(wait),
            Ok(None) => {}
            Err(e) => self.set_status(format!("Couldn't keep a recovery copy of unsaved text: {e}"), true),
        }
    }

    /// An app with no documents open, without a window. `new` builds on this; tests use it directly.
    pub(crate) fn with_settings(s: Settings, shot: Option<PathBuf>) -> Self {
        let settings_saved = s.to_json().unwrap_or_default();
        App {
            s,
            docs: Vec::new(),
            active: None,
            next_id: 1,
            untitled: 0,
            queue: Vec::new(),
            dialog: None,
            find: None,
            status: "Ready".into(),
            status_err: false,
            status_at: Instant::now(),
            palette: String::new(),
            switcher: None,
            finder: Default::default(),
            side_top: SideTop::Files,
            search: Default::default(),
            saved: Default::default(),
            file_search: String::new(),
            folders: FolderBrowser::default(),
            file_icons: Default::default(),
            ui_icons: Default::default(),
            hl_cache: None,
            code_colours: Default::default(),
            pv_cache: None,
            pv_links: Default::default(),
            pictures: Default::default(),
            links: Default::default(),
            backlinks: Default::default(),
            outgoing: Default::default(),
            relinker: Default::default(),
            presentation: false,
            distraction: false,
            scroll_to: None,
            editor_frac: 0.0,
            sync_preview: None,
            preview_max: 0.0,
            shot,
            frames: 0,
            shot_done: false,
            visuals_for: None,
            title_for: String::new(),
            exit_ok: false,
            focus_editor: false,
            dialog_took_keys: false,
            git: git::StatusCache::default(),
            git_job: None,
            git_checked: Instant::now(),
            typst_job: None,
            typst_opens: None,
            own_templates: None,
            packages: None,
            update: Default::default(),
            speller: crate::spell::Speller::new("en-US"),
            spell_cache: None,
            spell_findings: Vec::new(),
            spell_sent: None,
            own_words: None,
            trash: |_| Err("nothing is deleted in tests and screenshot mode".into()),
            show_in_files: |_| Err("no other program is opened in tests and screenshot mode".into()),
            open_outside: |_| Err("no other program is opened in tests and screenshot mode".into()),
            network_ok: Vec::new(),
            clipboard: || Ok(None),
            paste_key: Default::default(),
            watcher: None,
            watch_folder: false,
            recovery: Default::default(),
            last_edit: Instant::now(),
            finding_menu: None,
            link_menu: None,
            editor_links: Default::default(),
            logos: Default::default(),
            preview_only: false,
            pv_doc: None,
            pages: Default::default(),
            settings_file: None,
            settings_saved,
            settings_changed: None,
        }
    }

    /// Saves the settings once they've changed and stayed that way for a moment (or right
    /// away with `now: None`, on exit), so a crash loses at most about a second of changes.
    /// The open tabs are saved too, to reopen them next time. Returns how long until it
    /// should be called again, if a save is waiting.
    pub(crate) fn autosave_settings(&mut self, now: Option<Instant>) -> Option<std::time::Duration> {
        let file = self.settings_file.clone()?;
        self.s.open_files = self.docs.iter().filter_map(|d| d.path.clone()).collect();
        let json = match self.s.to_json() {
            Ok(json) => json,
            Err(e) => {
                // keep the file as it is: a bad one would lose every setting at the next start
                self.set_status(format!("Could not save settings: {e}"), true);
                return now.map(|_| SETTINGS_SAVE_DELAY);
            }
        };
        if json == self.settings_saved {
            self.settings_changed = None;
            return None;
        }
        if let Some(now) = now {
            let since = *self.settings_changed.get_or_insert(now);
            let waited = now.saturating_duration_since(since);
            if waited < SETTINGS_SAVE_DELAY {
                return Some(SETTINGS_SAVE_DELAY - waited);
            }
        }
        match Settings::write_json(&file, &json) {
            Ok(()) => {
                self.settings_saved = json;
                self.settings_changed = None;
                None
            }
            Err(e) => {
                self.set_status(format!("Could not save settings: {e}"), true);
                // try again later rather than on every frame
                self.settings_changed = now;
                now.map(|_| SETTINGS_SAVE_DELAY)
            }
        }
    }

    /// Where the document with this `Doc::id` is in the tab list right now, if it's still open.
    pub(crate) fn doc_index(&self, id: u64) -> Option<usize> {
        self.docs.iter().position(|d| d.id == id)
    }

    pub(crate) fn chrome(&self) -> Chrome {
        theme::chrome(self.s.dark)
    }

    pub(crate) fn set_status(&mut self, msg: impl Into<String>, err: bool) {
        self.status = msg.into();
        self.status_err = err;
        self.status_at = Instant::now();
    }

    /// Whether the open document is a kind that has no preview (code or plain text).
    pub(crate) fn without_preview(&self) -> bool {
        self.active.and_then(|i| self.docs.get(i)).is_some_and(|d| !crate::app_pages::has_preview(d))
    }

    pub(crate) fn markup_cfg(&self) -> MarkupConfig {
        MarkupConfig {
            italic_symbol: self.s.italic_symbol.clone(),
            list_symbol: self.s.list_symbol.clone(),
            tab: " ".repeat(self.s.tab_size.max(1)),
        }
    }

    pub(crate) fn new_doc(&mut self, text: String, path: Option<PathBuf>) {
        let title = match &path {
            Some(p) => p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default(),
            None => {
                self.untitled += 1;
                if self.untitled == 1 {
                    "Untitled".to_string()
                } else {
                    format!("Untitled {}", self.untitled)
                }
            }
        };
        let crlf = text.contains("\r\n");
        let text = if crlf { text.replace("\r\n", "\n") } else { text };
        let disk = path.as_deref().and_then(DiskStamp::of);
        self.docs.push(Doc { path, title, text, dirty: false, id: self.next_id, crlf, not_utf8: None, disk, pages: false });
        self.next_id += 1;
        self.active = Some(self.docs.len() - 1);
        self.focus_editor = true;
    }

    pub(crate) fn open_path(&mut self, p: &Path) {
        let p = &full_path(p);
        if p.is_dir() {
            self.queue.push(Cmd::SetFolder(p.to_path_buf()));
            return;
        }
        if let Some(i) = self.docs.iter().position(|d| d.path.as_deref() == Some(p)) {
            self.active = Some(i);
            self.s.add_recent_file(p.to_path_buf());
            return;
        }
        match read_text(p) {
            Ok((text, not_utf8)) => {
                self.new_doc(text, Some(p.to_path_buf()));
                if let Some(d) = self.docs.last_mut() {
                    d.not_utf8 = not_utf8;
                }
                self.s.add_recent_file(p.to_path_buf());
                self.set_status(format!("Opened {}", p.display()), false);
            }
            Err(e) => self.set_status(format!("Couldn't open {}: {e}", p.display()), true),
        }
    }

    pub(crate) fn save_doc(&mut self, i: usize, save_as: bool) -> bool {
        let need_path = save_as || self.docs[i].path.is_none();
        let was = self.docs[i].path.clone();
        if need_path {
            let d = &self.docs[i];
            let mut dlg = rfd::FileDialog::new()
                .add_filter("Markdown", &["md", "markdown"])
                .add_filter("All files", &["*"])
                .set_file_name(if d.path.is_none() { format!("{}.md", d.title) } else { d.title.clone() });
            if let Some(dir) = d.path.as_ref().and_then(|p| p.parent()).or(self.s.folder.as_deref()) {
                dlg = dlg.set_directory(dir);
            }
            match dlg.save_file() {
                Some(p) => {
                    self.docs[i].title = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                    self.docs[i].path = Some(p);
                }
                None => return false,
            }
        }
        // a path that was just chosen is meant to be replaced, so only check the old one
        if !need_path && self.changed_on_disk(i) {
            if !self.docs[i].dirty {
                // nothing of ours to keep: writing would only undo the other change
                let ok = self.reload_doc(i);
                if ok {
                    self.set_status(format!("{} changed on disk and was reloaded", self.docs[i].title), false);
                }
                return ok;
            }
            self.active = Some(i);
            self.dialog = Some(Dialog::ChangedOnDisk(self.docs[i].id));
            self.set_status(format!("{} changed on disk, so it was not saved", self.docs[i].title), true);
            return false;
        }
        // saved under another name, the old file stays as it is
        if self.docs[i].path == was && self.asks_about_utf8(i, false) {
            return false;
        }
        self.write_doc(i)
    }

    /// Asks before a file that isn't UTF-8 is written as UTF-8. Returns whether it asked.
    fn asks_about_utf8(&mut self, i: usize, over: bool) -> bool {
        let d = &self.docs[i];
        if d.not_utf8.is_none() {
            return false;
        }
        let (doc, msg) = (d.id, format!("{} isn't in UTF-8, so it was not saved yet", d.title));
        self.active = Some(i);
        self.dialog = Some(Dialog::SaveAsUtf8 { doc, over });
        self.set_status(msg, true);
        true
    }

    /// "Save as UTF-8" in `Dialog::SaveAsUtf8`. Does nothing if the document was closed.
    pub(crate) fn save_as_utf8(&mut self, doc: u64, over: bool) {
        let Some(i) = self.doc_index(doc) else { return };
        let not_utf8 = self.docs[i].not_utf8.take();
        let saved = if over { self.write_doc(i) } else { self.save_doc(i, false) };
        if !saved {
            self.docs[i].not_utf8 = not_utf8;
        }
    }

    /// True if the document's file is no longer the one this tab last read or wrote.
    /// A file that has been deleted doesn't count: saving just puts it back.
    pub(crate) fn changed_on_disk(&self, i: usize) -> bool {
        let d = &self.docs[i];
        match (&d.path, d.disk) {
            (Some(p), Some(known)) => DiskStamp::of(p).is_some_and(|now| now != known),
            _ => false,
        }
    }

    /// Writes the document to its path without asking anything.
    pub(crate) fn write_doc(&mut self, i: usize) -> bool {
        let d = &self.docs[i];
        let Some(path) = d.path.clone() else { return false };
        let out = if d.crlf { d.text.replace('\n', "\r\n") } else { d.text.clone() };
        match write_atomic(&path, out.as_bytes()) {
            Ok(()) => {
                self.docs[i].dirty = false;
                self.docs[i].not_utf8 = None;
                self.docs[i].disk = DiskStamp::of(&path);
                self.s.add_recent_file(path.clone());
                self.folders.refresh();
                let folder = self.s.folder.clone();
                self.git.refresh(folder.as_deref());
                self.set_status(format!("Saved {}", path.display()), false);
                true
            }
            Err(e) => {
                self.set_status(format!("Couldn't save: {e}"), true);
                false
            }
        }
    }

    /// Replaces the document's text with its file on disk, dropping unsaved changes.
    pub(crate) fn reload_doc(&mut self, i: usize) -> bool {
        let Some(path) = self.docs[i].path.clone() else { return false };
        match read_text(&path) {
            Ok((text, not_utf8)) => {
                let d = &mut self.docs[i];
                d.not_utf8 = not_utf8;
                d.crlf = text.contains("\r\n");
                d.text = if d.crlf { text.replace("\r\n", "\n") } else { text };
                d.dirty = false;
                d.disk = DiskStamp::of(&path);
                true
            }
            Err(e) => {
                self.set_status(format!("Could not reload {}: {e}", path.display()), true);
                false
            }
        }
    }

    /// Reloads tabs whose file changed on disk (after a Git pull, or another program
    /// saved it). Tabs with unsaved changes are left alone; saving them asks first.
    pub(crate) fn reload_changed_docs(&mut self) {
        let mut reloaded = Vec::new();
        for i in 0..self.docs.len() {
            if !self.docs[i].dirty && self.changed_on_disk(i) && self.reload_doc(i) {
                reloaded.push(self.docs[i].title.clone());
            }
        }
        if !reloaded.is_empty() {
            self.set_status(format!("Reloaded from disk: {}", reloaded.join(", ")), false);
        }
    }

    /// Answers the "changed on disk" dialog for the document with this `Doc::id`:
    /// `overwrite` saves this tab over the file; otherwise the file is reloaded and the
    /// tab's unsaved changes are dropped. Does nothing if the document was closed.
    pub(crate) fn resolve_changed_on_disk(&mut self, id: u64, overwrite: bool) {
        let Some(i) = self.doc_index(id) else { return };
        if overwrite {
            if !self.asks_about_utf8(i, true) {
                self.write_doc(i);
            }
        } else if self.reload_doc(i) {
            self.set_status(format!("Reloaded {} from disk", self.docs[i].title), false);
        }
    }

    pub(crate) fn close_doc(&mut self, i: usize, force: bool) {
        if i >= self.docs.len() {
            return;
        }
        if self.docs[i].dirty && !force {
            self.active = Some(i);
            self.dialog = Some(Dialog::ConfirmClose(self.docs[i].id));
            return;
        }
        let was = self.active.unwrap_or(0);
        self.docs.remove(i);
        self.active = if self.docs.is_empty() {
            None
        } else if i < was {
            Some(was - 1)
        } else {
            Some(was.min(self.docs.len() - 1))
        };
    }

    /// Answers the "Unsaved changes" dialog for the document with this `Doc::id`:
    /// saves it first if `save` is set, then closes it. If saving fails or is cancelled,
    /// the document stays open. Does nothing if the document was already closed.
    pub(crate) fn confirm_close(&mut self, id: u64, save: bool) {
        let Some(i) = self.doc_index(id) else { return };
        if save && !self.save_doc(i, false) {
            return;
        }
        self.close_doc(i, true);
    }

    /// Applies an edit function to the active document at its current selection.
    pub(crate) fn edit_active(&mut self, ctx: &Context, f: impl FnOnce(&str, (usize, usize)) -> Option<Edit>) {
        let Some(i) = self.active else {
            self.set_status("Open or create a document first", true);
            return;
        };
        let d = &mut self.docs[i];
        let id = d.editor_id();
        let len = markup::char_count(&d.text);
        let sel = get_sel(ctx, id, len);
        if let Some(e) = f(&d.text, sel) {
            d.text = e.text;
            d.dirty = true;
            set_sel(ctx, id, e.sel);
            self.scroll_to = Some(e.sel.1);
            self.focus_editor = true;
        }
    }

    /// Puts the image on the clipboard into the active note.
    fn paste_image(&mut self, ctx: &Context) {
        match (self.clipboard)() {
            Ok(Some(p)) => self.add_images(ctx, p),
            Ok(None) => self.set_status("There's no image on the clipboard", false),
            Err(e) => self.set_status(e, true),
        }
    }

    /// Saves images beside the active note, unless they're in the project already, and links to them at
    /// the cursor.
    fn add_images(&mut self, ctx: &Context, from: Pasted) {
        let Some(d) = self.active.map(|i| &self.docs[i]) else {
            self.set_status("Open the note that the image should go into first", true);
            return;
        };
        let Some(note) = &d.path else {
            self.set_status("Save the note first, so there's a folder for the image to go beside it", true);
            return;
        };
        if !is_markdown(note) {
            self.set_status("Images can only be put into Markdown notes", true);
            return;
        }
        let place = images::Place { note, folder: self.s.folder.as_deref(), images: &self.s.image_folder };
        let mut added = Vec::new();
        let mut problem = None;
        match from {
            Pasted::Picture(p) => match place.save(p, chrono::Local::now().naive_local()) {
                Ok(a) => added.push(a),
                Err(e) => problem = Some(e),
            },
            Pasted::Files(files) => {
                for f in files {
                    match place.add(&f) {
                        Ok(a) => added.push(a),
                        Err(e) => problem = Some(e),
                    }
                }
            }
        }
        if !added.is_empty() {
            self.edit_active(ctx, |text, sel| Some(markup::images(text, sel, &added)));
            self.folders.refresh();
            let folder = self.s.folder.clone();
            self.git.refresh(folder.as_deref());
        }
        match problem {
            Some(e) => self.set_status(e, true),
            None if added.len() == 1 => self.set_status("Added the image", false),
            None => self.set_status(format!("Added {} images", added.len()), false),
        }
    }

    /// Whether images can go into the active document: a Markdown note, or a new one that isn't saved
    /// yet, which gets told to be.
    fn takes_images(&self) -> bool {
        self.active.is_some_and(|i| self.docs[i].path.as_deref().is_none_or(is_markdown))
    }

    /// Files dropped on the window: images go into the active note, and anything else opens. Where in the
    /// window they were dropped, winit doesn't say.
    pub(crate) fn drop_files(&mut self, files: Vec<PathBuf>) {
        let into_note = self.dialog.is_none() && self.takes_images();
        let (images, others): (Vec<_>, Vec<_>) = files.into_iter().partition(|p| into_note && images::is_image(p));
        if !images.is_empty() {
            self.queue.push(Cmd::AddImages(images));
        }
        for p in others {
            self.open_path(&p);
        }
    }

    pub(crate) fn active_selection(&self, ctx: &Context) -> String {
        match self.active {
            Some(i) => {
                let d = &self.docs[i];
                let sel = get_sel(ctx, d.editor_id(), markup::char_count(&d.text));
                markup::selected(&d.text, sel)
            }
            None => String::new(),
        }
    }

    /// The Git repository for the active document, else for the open folder.
    fn git_root(&self) -> Option<PathBuf> {
        self.active
            .and_then(|i| self.docs[i].path.clone())
            .and_then(|p| git::repo_root(&p))
            .or_else(|| self.s.folder.as_deref().and_then(git::repo_root))
    }

    /// Asks for a template's `template.json` and remembers it.
    /// The templates to choose from: the project's, Pyroxene's own, then linked ones.
    pub(crate) fn template_list(&self) -> Vec<publish::library::Listed> {
        publish::library::list(self.s.folder.as_deref(), self.own_templates.as_deref(), &self.s.typst_templates)
    }

    /// The list, and which one in it every export uses.
    fn templates_and_pick(&self) -> (Vec<publish::library::Listed>, usize) {
        let list = self.template_list();
        let pick = list.iter().position(|t| t.json == self.s.typst_template).unwrap_or(0);
        (list, pick)
    }

    /// Opens Choose Typst Template with the current template picked.
    fn choose_typst_template(&mut self, export_after: bool) {
        let (list, pick) = self.templates_and_pick();
        self.dialog = Some(Dialog::ChooseTemplate { list, pick, export_after });
    }

    /// Export with this template from now on. One outside the template folders is linked, so it
    /// stays in the list.
    fn use_template(&mut self, json: PathBuf) {
        let (project, own) = (self.s.folder.as_deref(), self.own_templates.as_deref());
        if !publish::library::in_a_template_folder(&json, project, own) && !self.s.typst_templates.contains(&json) {
            self.s.typst_templates.push(json.clone());
        }
        self.s.typst_template = Some(json);
    }

    /// Import Typst Template, once the folder is chosen. A template that has its own
    /// `template.json` (shipped with it, or edited by hand) is used as it is.
    pub(crate) fn import_typst_template(&mut self, dir: PathBuf) {
        let json = publish::import::json_path(&dir);
        let already = |app: &mut App, json: PathBuf| match publish::export::Template::load(&json) {
            Ok(t) => {
                app.use_template(json);
                app.set_status(format!("{} already has a template.json, so Export to Typst uses it as it is", t.entry), false);
            }
            Err(e) => app.dialog = Some(Dialog::Info("Import Typst Template".into(), e)),
        };
        if json.is_file() {
            return already(self, json);
        }
        match publish::import::find(&dir) {
            // a package imported before has its template.json in Pyroxene's own folder
            Ok(found) if found.package.is_some() => {
                let json = publish::library::json_for(&dir, found.package.as_deref(), self.own_templates.as_deref());
                match json.filter(|j| j.is_file()) {
                    Some(j) => already(self, j),
                    None => self.ask_for_entry(dir, found),
                }
            }
            Ok(found) => self.ask_for_entry(dir, found),
            Err(e) => {
                self.set_status(e.lines().next().unwrap_or("Import failed").to_string(), true);
                self.dialog = Some(Dialog::Info("Import Typst Template".into(), e));
            }
        }
    }

    /// Goes on with the entry function, or asks which one it is when there are several.
    fn ask_for_entry(&mut self, dir: PathBuf, mut found: publish::import::Found) {
        match found.entries.len() {
            1 => {
                let entry = found.entries.remove(0);
                self.queue.push(Cmd::UseTypstEntry { dir, package: found.package, entry });
            }
            _ => self.dialog = Some(Dialog::TemplateEntry { dir, package: found.package, entries: found.entries, pick: 0 }),
        }
    }

    /// The template a note is published with: the note's own `template:` first, then the one
    /// chosen for every export. Export to Typst and the pages preview both go by this.
    pub(crate) fn note_template(&self, text: &str) -> NoteTemplate {
        let fields = match publish::front_matter::read(text) {
            Ok(f) => f,
            Err(e) => return NoteTemplate::Problem(e),
        };
        // the note's own `template:` first, then the one chosen for every export
        let named = fields.iter().find(|(k, _)| k == "template").and_then(|(_, v)| publish::front_matter::scalar_text(v));
        match named {
            Some(name) => {
                let (project, own) = (self.s.folder.as_deref(), self.own_templates.as_deref());
                match publish::library::find(&name, project, own, &self.s.typst_templates) {
                    Some(t) => NoteTemplate::Found(t.json),
                    None => NoteTemplate::Problem(format!(
                        "The note asks for the template \"{name}\", and there's no template by that name. \
                         Import it, or put it in a templates folder."
                    )),
                }
            }
            // changing to another look without a word would be a surprise, so a missing one is asked about
            None => match &self.s.typst_template {
                Some(p) if !p.is_file() => NoteTemplate::ChosenIsGone,
                chosen => NoteTemplate::Found(chosen.clone()),
            },
        }
    }

    /// Export to Typst: writes `<note>.typ` next to the note and compiles it in the background.
    fn export_typst(&mut self) {
        let Some(i) = self.active else { return };
        if self.typst_job.is_some() {
            self.set_status("An export is still running", true);
            return;
        }
        let Some(note) = self.docs[i].path.clone() else {
            self.set_status("Save the note first, so the export has a folder to go in", true);
            return;
        };
        let tpl = match self.note_template(&self.docs[i].text) {
            NoteTemplate::Found(p) => p,
            NoteTemplate::Problem(e) => {
                self.set_status(e.clone(), true);
                self.dialog = Some(Dialog::Info("Export to Typst".into(), e));
                return;
            }
            NoteTemplate::ChosenIsGone => {
                self.set_status("The Typst template chosen for exports isn't there any more, so choose another", true);
                return self.choose_typst_template(true);
            }
        };
        let listed = publish::supporting::listed(&self.docs[i].text);
        if self.ask_other_computer(Some(&note), listed, Cmd::ExportTypst) {
            return;
        }
        let r = publish::export::Template::open(tpl.as_deref()).and_then(|t| {
            let note = std::path::absolute(&note).unwrap_or(note.clone());
            let (outputs, skipped) = publish::export::outputs(&note, &self.docs[i].text, &t)?;
            // nothing is written unless every file may be
            for o in &outputs {
                publish::export::check_targets(&o.plan)?;
            }
            for o in &outputs {
                write_atomic(&o.plan.typ, o.typ.as_bytes()).map_err(|e| format!("Couldn't write {}: {e}", o.plan.typ.display()))?;
            }
            Ok((outputs.into_iter().map(|o| o.plan).collect::<Vec<_>>(), skipped, t.entry))
        });
        match r {
            Ok((plans, skipped, entry)) => {
                let main = plans.last().map(|p| p.typ.display().to_string()).unwrap_or_default();
                let mut msg = format!("Compiling {main} with Typst");
                if plans.len() > 1 {
                    msg.push_str(", after its supporting notes");
                }
                if !skipped.is_empty() {
                    msg.push_str(&format!(" (front matter {entry} doesn't take: {})", skipped.join(", ")));
                }
                self.set_status(msg, false);
                self.typst_job = Some(("Export to Typst".into(), publish::export::spawn(plans, self.packages.clone())));
            }
            Err(e) => {
                self.set_status(e.lines().next().unwrap_or("Export failed").to_string(), true);
                self.dialog = Some(Dialog::Info("Export to Typst".into(), e));
            }
        }
    }

    pub(crate) fn poll_typst(&mut self, ctx: &Context) {
        let Some((title, rx)) = &self.typst_job else { return };
        match rx.try_recv() {
            Ok(r) => {
                let title = title.clone();
                self.typst_job = None;
                let opens = self.typst_opens.take();
                match r {
                    Ok(msg) => {
                        self.set_status(msg, false);
                        if let Some(file) = opens {
                            open_in_browser(ctx, &file);
                        }
                    }
                    Err(e) => {
                        self.set_status(e.lines().next().unwrap_or("Typst failed").to_string(), true);
                        self.dialog = Some(Dialog::Info(title, e));
                    }
                }
                self.folders.refresh();
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => ctx.request_repaint_after(std::time::Duration::from_millis(200)),
            Err(_) => {
                self.typst_job = None;
                self.typst_opens = None;
            }
        }
    }

    /// Opens the document in the browser: a Typst file as its PDF, once that's made, and a note as HTML.
    /// Both go in the system's temporary folder, so nothing is left next to the document.
    fn external_preview(&mut self, ctx: &Context) {
        let Some(d) = self.active.map(|i| &self.docs[i]) else { return };
        let out = |ext: &str| std::env::temp_dir().join(format!("pyroxene-preview-{}.{ext}", d.id));
        if let Some(path) = d.path.as_deref().filter(|p| crate::folder::is_typst(p)) {
            if self.typst_job.is_some() {
                return self.set_status("Typst is still busy with the last command", true);
            }
            match crate::app_pages::typ_paths(path, self.s.folder.as_deref()) {
                Ok((root, main)) => {
                    let pdf = out("pdf");
                    let job = publish::export::spawn_preview(path.to_path_buf(), root, main, d.text.clone(), pdf.clone(), self.packages.clone());
                    self.typst_job = Some(("Open Preview in Browser".into(), job));
                    self.typst_opens = Some(pdf);
                    self.set_status("Making the PDF...", false);
                }
                Err(e) => self.set_status(e, true),
            }
            return;
        }
        let links = self.hrefs(self.active);
        let html = preview::to_html_page(&d.title, &d.text, self.s.soft_breaks_as_hard, &links, theme::preview_theme(&self.s.preview_theme));
        // relative images and links resolve next to the document when possible
        let dir = d.path.as_ref().and_then(|p| p.parent().map(|x| x.to_path_buf())).unwrap_or_else(std::env::temp_dir);
        let html = html.replacen("<head>", &format!("<head>\n<base href=\"{}\">", file_address(&dir).replace('&', "&amp;")), 1);
        let out = out("html");
        match std::fs::write(&out, html) {
            Ok(()) => open_in_browser(ctx, &out),
            Err(e) => self.set_status(format!("Couldn't write the preview: {e}"), true),
        }
    }

    /// The page is in the program, so it's there even when only the program file was copied somewhere.
    fn third_party_licences(&mut self, ctx: &Context) {
        let out = std::env::temp_dir().join("pyroxene-third-party-licences.html");
        match std::fs::write(&out, crate::notices::PAGE) {
            Ok(()) => open_in_browser(ctx, &out),
            Err(e) => self.set_status(format!("Couldn't write the licences page: {e}"), true),
        }
    }

    fn start_git_job(&mut self, label: &str, job: git::Job) {
        if self.git_job.is_some() {
            self.set_status("Git is still busy with the last command", true);
            return;
        }
        self.set_status(format!("{label}..."), false);
        self.git_job = Some((label.to_string(), git::spawn(job)));
    }

    pub(crate) fn poll_git(&mut self, ctx: &Context) {
        if let Some((_, rx)) = &self.git_job {
            match rx.try_recv() {
                Ok(r) => {
                    self.git_job = None;
                    match r {
                        Ok(msg) => self.set_status(msg, false),
                        Err(e) => {
                            self.set_status(e.lines().next().unwrap_or("Git failed").to_string(), true);
                            self.dialog = Some(Dialog::Info("Git".into(), e));
                        }
                    }
                    self.folders.refresh();
                    let folder = self.s.folder.clone();
                    self.git.refresh(folder.as_deref());
                    // a pull rewrites files under open tabs
                    self.reload_changed_docs();
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => ctx.request_repaint_after(std::time::Duration::from_millis(200)),
                Err(_) => self.git_job = None,
            }
        }
        // keep the folder browser's Git marks fresh
        if self.shot.is_none() && self.git_checked.elapsed().as_secs() >= 10 {
            self.git_checked = Instant::now();
            let folder = self.s.folder.clone();
            self.git.refresh(folder.as_deref());
            self.reload_changed_docs();
            // they may be kept outside the folder, where nothing is watched
            self.saved.stale = true;
        }
    }

    /// Watches the folder that's open now, and shows what changed in it: the files tree, the Git badges
    /// and open tabs. `poll_git` still looks every 10 s, for tabs from elsewhere, changes in `.git`
    /// (a commit made in a terminal), and folders that can't be watched.
    pub(crate) fn poll_watcher(&mut self, ctx: &Context) {
        if !self.watch_folder {
            return;
        }
        if self.watcher.as_ref().map(|w| &w.folder) != self.s.folder.as_ref() {
            let ctx = ctx.clone();
            self.watcher = self.s.folder.clone().map(|f| Watcher::start(f, move || ctx.request_repaint()));
        }
        let news: Vec<News> = self.watcher.iter().flat_map(|w| w.news.try_iter()).collect();
        if news.contains(&News::Changed) {
            self.folders.refresh();
            self.git_checked = Instant::now();
            let folder = self.s.folder.clone();
            self.git.refresh(folder.as_deref());
            self.reload_changed_docs();
            self.poll_switcher(ctx, true);
            self.search.changed = true;
            self.saved.stale = true;
        }
        for n in news {
            if let News::Stopped(why) = n {
                self.set_status(format!("New files won't show up by themselves, because this folder can't be watched: {why}. Use Refresh"), true);
            }
        }
    }

    /// Shows the folder browser's tree with `dir` open in it.
    fn show_in_tree(&mut self, dir: Option<&Path>) {
        self.s.show_sidebar = true;
        self.side_top = SideTop::Files;
        self.file_search.clear();
        let Some(root) = self.s.folder.clone() else { return };
        for d in dir.into_iter().flat_map(Path::ancestors).take_while(|d| d.starts_with(&root) && *d != root) {
            self.folders.expanded.insert(d.to_path_buf());
        }
    }

    /// Asks for a new note's or folder's name, in a field in the tree.
    fn ask_name(&mut self, dir: Option<PathBuf>, folder: bool) {
        let Some(dir) = dir.or_else(|| self.s.folder.clone()) else {
            return self.set_status("Open a folder first", true);
        };
        self.type_name(Naming::new(dir, folder));
    }

    pub(crate) fn note_templates(&self) -> Vec<note_templates::Listed> {
        note_templates::list(self.s.folder.as_deref(), self.own_templates.as_deref())
    }

    /// Asks which template a new note is made from. A single one needs no asking.
    fn pick_note_template(&mut self, title: String) {
        if self.s.folder.is_none() {
            return self.set_status("Open a folder first", true);
        }
        let mut list = self.note_templates();
        match list.as_mut_slice() {
            [Listed { template: Ok(t), .. }] => self.use_note_template(t.clone(), &title),
            _ => {
                let pick = list.iter().position(|t| t.template.is_ok()).unwrap_or(0);
                self.dialog = Some(Dialog::PickNoteTemplate { list, pick, title });
            }
        }
    }

    /// Asks for what the template needs.
    fn use_note_template(&mut self, template: note_templates::Template, title: &str) {
        let Some(root) = self.s.folder.clone() else { return self.set_status("Open a folder first", true) };
        let open = self.active.map(|i| &self.docs[i]);
        let note = open.and_then(|d| Some((d.path.as_deref()?, d.text.as_str()))).filter(|(p, _)| crate::folder::is_markdown(p));
        let beside = note.and_then(|(p, _)| p.parent()).filter(|d| d.starts_with(&root)).unwrap_or(&root).to_path_buf();
        let form = note_templates::Form::new(template, note_templates::Given::now(note), root, beside, title);
        self.dialog = Some(Dialog::NewNote(Box::new(form)));
    }

    /// Makes the note and opens it, ready to type in. If it can't be made, the questions come back with the
    /// answers still in them.
    fn create_from_note_template(&mut self, ctx: &Context, mut form: Box<note_templates::Form>) {
        match form.create() {
            Ok((path, cursor)) => {
                self.after_create(Ok(path.clone()));
                self.open_path(&path);
                let Some(d) = self.active.map(|i| &self.docs[i]).filter(|d| d.path.as_ref() == Some(&full_path(&path))) else { return };
                set_sel(ctx, d.editor_id(), (cursor, cursor));
                self.scroll_to = Some(cursor);
                self.focus_editor = true;
            }
            Err(e) => {
                form.problem = Some(e);
                self.dialog = Some(Dialog::NewNote(form));
            }
        }
    }

    /// The folders a new note template can go in: the open folder's, then Pyroxene's own.
    pub(crate) fn note_template_dir(&self, place: Place) -> Option<PathBuf> {
        match place {
            Place::Project => self.s.folder.as_deref().map(note_templates::project_dir),
            _ => self.own_templates.as_ref().map(|o| o.join("notes")),
        }
    }

    fn new_note_template(&mut self) {
        match [Place::Project, Place::Own].into_iter().find(|p| self.note_template_dir(*p).is_some()) {
            Some(place) => self.dialog = Some(Dialog::NewNoteTemplate { name: String::new(), place, problem: None }),
            None => self.set_status("Open a folder first", true),
        }
    }

    /// Makes the template and opens it, to be written. If it can't be made, the dialog comes back.
    fn create_note_template(&mut self, name: String, place: Place) {
        let Some(dir) = self.note_template_dir(place) else { return };
        match note_templates::create_template(&dir, &name) {
            Ok(path) => {
                if place == Place::Project {
                    self.after_create(Ok(path.clone()));
                }
                self.open_path(&path);
                self.set_status("Change the template and save it. New Note from Template lists it already", false);
            }
            Err(e) => self.dialog = Some(Dialog::NewNoteTemplate { name, place, problem: Some(e) }),
        }
    }

    /// Asks for a file's or folder's new name, in a field where its row is.
    fn ask_new_name(&mut self, path: Option<PathBuf>) {
        let Some(path) = path.or_else(|| self.active.and_then(|i| self.docs[i].path.clone())) else {
            return self.set_status("Save the document before renaming it", true);
        };
        if !self.s.folder.as_ref().is_some_and(|f| path.starts_with(f) && path != *f) {
            return self.set_status("Only files in the open folder can be renamed", true);
        }
        self.type_name(Naming::rename(path));
    }

    fn type_name(&mut self, naming: Naming) {
        // these views have no sidebar to type the name in
        self.presentation = false;
        self.distraction = false;
        self.show_in_tree(Some(&naming.dir));
        self.focus_editor = false;
        self.folders.naming = Some(naming);
    }

    /// After a file or folder was renamed or moved, or couldn't be: everything that knew it by its old
    /// path follows it.
    fn after_move(&mut self, ctx: &Context, from: &Path, moved: Result<PathBuf, String>) {
        let Some(to) = self.after_create(moved).filter(|to| to != from) else { return };
        self.follow(from, &to);
        self.find_moved_links(ctx, &[(from.to_path_buf(), to.clone())]);
        let name = crate::folder::name_of;
        let what = if from.parent() == to.parent() {
            self.focus_editor = true;
            format!("Renamed {} to {}", name(from), name(&to))
        } else {
            // the tree stays where it is, so several files can be moved one after another
            self.folders.reveal = None;
            format!("Moved {} to {}", name(from), to.parent().map(name).unwrap_or_default())
        };
        self.set_status(what, false);
    }

    fn ask_delete(&mut self, path: Option<PathBuf>) {
        let Some(path) = path.or_else(|| self.active.and_then(|i| self.docs[i].path.clone())) else {
            return self.set_status("This document isn't saved, so there's no file to delete", true);
        };
        if self.s.folder.as_ref().is_some_and(|f| f.starts_with(&path)) {
            return self.set_status("The open folder can't be deleted from inside it", true);
        }
        match std::fs::symlink_metadata(&path) {
            Ok(m) => {
                let files = m.is_dir().then(|| crate::folder::count_files(&path, MOST_COUNTED));
                self.dialog = Some(Dialog::ConfirmDelete { path, files });
            }
            Err(e) => {
                self.set_status(format!("Couldn't delete {}: {e}", crate::folder::name_of(&path)), true);
                self.folders.refresh();
            }
        }
    }

    /// The open tabs whose file is `path` or in it, by `Doc::id`.
    pub(crate) fn tabs_in(&self, path: &Path) -> Vec<u64> {
        let inside = |d: &&Doc| d.path.as_deref().is_some_and(|p| crate::folder::followed(p, path, path).is_some());
        self.docs.iter().filter(inside).map(|d| d.id).collect()
    }

    /// Moves a file or folder to the Recycle Bin or Trash and closes its tabs. With `save`, unsaved text is
    /// saved first, so the copy there has it. If anything fails, the file and its tabs stay.
    pub(crate) fn delete_path(&mut self, path: &Path, save: bool) {
        let tabs = self.tabs_in(path);
        if save {
            for id in &tabs {
                let Some(i) = self.doc_index(*id).filter(|i| self.docs[*i].dirty) else { continue };
                // the file may have changed on disk, and then saving asks
                if !self.save_doc(i, false) {
                    return;
                }
            }
        }
        let name = crate::folder::name_of(path);
        let done = (self.trash)(path);
        self.folders.refresh();
        let folder = self.s.folder.clone();
        self.git.refresh(folder.as_deref());
        if let Err(why) = done {
            self.set_status(format!("Couldn't delete {name}"), true);
            self.dialog = Some(Dialog::Info("Delete".into(), format!("{name} couldn't be moved to the {}.\n\n{why}", crate::folder::TRASH)));
            return;
        }
        for id in tabs {
            if let Some(i) = self.doc_index(id) {
                self.close_doc(i, true);
            }
        }
        let gone = |p: &Path| crate::folder::followed(p, path, path).is_some();
        self.s.recent_files.retain(|p| !gone(p));
        self.s.recent_folders.retain(|p| !gone(p));
        self.s.typst_templates.retain(|p| !gone(p));
        self.s.typst_template.take_if(|p| gone(p));
        self.folders.expanded.retain(|p| !gone(p));
        if let Some(moved) = &mut self.search.moved {
            moved.files.retain(|(_, to)| !gone(to));
        }
        self.set_status(format!("Moved {name} to the {}", crate::folder::TRASH), false);
    }

    /// `from` has become `to`: the open tabs, the settings and the tree's open folders that are `from` or
    /// something in it get their new paths. A tab keeps its unsaved text and its undo history.
    pub(crate) fn follow(&mut self, from: &Path, to: &Path) {
        let new = |p: &Path| crate::folder::followed(p, from, to);
        for d in &mut self.docs {
            if let Some(p) = d.path.as_deref().and_then(new) {
                d.title = crate::folder::name_of(&p);
                d.path = Some(p);
            }
        }
        let s = &mut self.s;
        let lists = [&mut s.recent_files, &mut s.recent_folders, &mut s.typst_templates];
        for p in lists.into_iter().flatten().chain(&mut s.typst_template) {
            if let Some(n) = new(p) {
                *p = n;
            }
        }
        self.folders.expanded = std::mem::take(&mut self.folders.expanded).into_iter().map(|p| new(&p).unwrap_or(p)).collect();
        if let Some(moved) = &mut self.search.moved {
            moved.follow(new);
        }
    }

    /// Shows what was made, renamed or moved in the tree. If it couldn't be, the reason goes under the
    /// name, which can then be changed.
    fn after_create(&mut self, made: Result<PathBuf, String>) -> Option<PathBuf> {
        match made {
            Ok(p) => {
                self.folders.naming = None;
                self.folders.refresh();
                self.folders.reveal = Some(p.clone());
                let folder = self.s.folder.clone();
                self.git.refresh(folder.as_deref());
                Some(p)
            }
            Err(e) => {
                match &mut self.folders.naming {
                    Some(n) => {
                        n.problem = Some(e);
                        n.focused = false;
                    }
                    None => self.set_status(e, true),
                }
                None
            }
        }
    }

    pub(crate) fn run(&mut self, ctx: &Context, cmd: Cmd) {
        let cfg = self.markup_cfg();
        match cmd {
            Cmd::New => self.new_doc(String::new(), None),
            Cmd::NewNote(dir) => self.ask_name(dir, false),
            Cmd::NewFolder(dir) => self.ask_name(dir, true),
            Cmd::CreateNote { dir, name } => {
                let made = crate::folder::create_note(&dir, &name);
                if let Some(p) = self.after_create(made) {
                    self.open_path(&p);
                }
            }
            Cmd::CreateFolder { dir, name } => {
                let made = crate::folder::create_folder(&dir, &name);
                if let Some(p) = self.after_create(made) {
                    self.set_status(format!("Made the folder {}", p.display()), false);
                }
            }
            Cmd::NoteFromTemplate(title) => self.pick_note_template(title),
            Cmd::UseNoteTemplate { template, title } => self.use_note_template(*template, &title),
            Cmd::CreateNoteFromTemplate(form) => self.create_from_note_template(ctx, form),
            Cmd::NewNoteTemplate => self.new_note_template(),
            Cmd::CreateNoteTemplate { name, place } => self.create_note_template(name, place),
            Cmd::RenamePath(p) => self.ask_new_name(p),
            Cmd::DeletePath(p) => self.ask_delete(p),
            Cmd::OpenOutside(p) => {
                let name = crate::folder::name_of(&p);
                let (done, msg) = if crate::folder::is_document(&p) {
                    ((self.open_outside)(&p), format!("Opened {name} in its own program"))
                } else {
                    ((self.show_in_files)(&p), format!("{name} may be a program, so it wasn't opened, only shown in its folder"))
                };
                match done {
                    Ok(()) => self.set_status(msg, false),
                    Err(why) => self.set_status(why, true),
                }
            }
            Cmd::ShowInFiles(p) => {
                if let Err(why) = (self.show_in_files)(&p) {
                    self.set_status(why, true);
                }
            }
            Cmd::Rename { from, name } => {
                let to = crate::folder::rename(&from, &name);
                self.after_move(ctx, &from, to);
            }
            Cmd::MovePath { from, dir } => {
                let to = crate::folder::move_into(&from, &dir);
                self.after_move(ctx, &from, to);
            }
            Cmd::Open => {
                let mut dlg = rfd::FileDialog::new()
                    .add_filter("Markdown", &["md", "markdown", "mdown", "mkd", "mkdn"])
                    .add_filter("Typst", &["typ"])
                    .add_filter("Text", &["txt", "html", "json"])
                    .add_filter("All files", &["*"]);
                if let Some(dir) = &self.s.folder {
                    dlg = dlg.set_directory(dir);
                }
                if let Some(files) = dlg.pick_files() {
                    for f in files {
                        self.open_path(&f);
                    }
                }
            }
            Cmd::OpenPath(p) => self.open_path(&p),
            Cmd::OpenFolder => {
                if let Some(p) = rfd::FileDialog::new().pick_folder() {
                    self.run(ctx, Cmd::SetFolder(p));
                }
            }
            Cmd::SetFolder(p) => {
                self.s.add_recent_folder(p.clone());
                self.s.folder = Some(p);
                self.s.show_sidebar = true;
                self.side_top = SideTop::Files;
                self.folders.naming = None;
                self.folders.refresh();
                let folder = self.s.folder.clone();
                self.git.refresh(folder.as_deref());
            }
            Cmd::Save => {
                if let Some(i) = self.active {
                    self.save_doc(i, false);
                }
            }
            Cmd::SaveAs => {
                if let Some(i) = self.active {
                    self.save_doc(i, true);
                }
            }
            Cmd::SaveAll => {
                for i in 0..self.docs.len() {
                    if self.docs[i].dirty {
                        self.save_doc(i, false);
                    }
                }
            }
            Cmd::SaveHtml => {
                if let Some(i) = self.active {
                    let d = &self.docs[i];
                    let stem = d.path.as_ref().and_then(|p| p.file_stem()).map(|s| s.to_string_lossy().to_string()).unwrap_or(d.title.clone());
                    let links = self.hrefs(self.active);
                    let html = preview::to_html_page(&stem, &d.text, self.s.soft_breaks_as_hard, &links, theme::preview_theme(&self.s.preview_theme));
                    if let Some(p) = rfd::FileDialog::new().add_filter("HTML", &["html", "htm"]).set_file_name(format!("{stem}.html")).save_file() {
                        match write_atomic(&p, html.as_bytes()) {
                            Ok(()) => self.set_status(format!("Saved {}", p.display()), false),
                            Err(e) => self.set_status(format!("Couldn't save HTML: {e}"), true),
                        }
                    }
                }
            }
            Cmd::ExportTypst => self.export_typst(),
            Cmd::ChooseTypstTemplate => self.choose_typst_template(false),
            Cmd::BrowseTypstTemplate { export_after } => {
                let mut dialog = rfd::FileDialog::new().set_title("Choose a Typst template").add_filter("Typst template", &["json"]);
                if let Some(dir) = self.s.typst_template.as_deref().and_then(Path::parent) {
                    dialog = dialog.set_directory(dir);
                }
                if let Some(json) = dialog.pick_file() {
                    match publish::export::Template::load(&json) {
                        Ok(_) => self.queue.push(Cmd::SetTypstTemplate { json: Some(json), export_after }),
                        Err(e) => self.dialog = Some(Dialog::Info("Choose Typst Template".into(), e)),
                    }
                }
            }
            Cmd::SetTypstTemplate { json, export_after } => {
                let name = json.as_deref().map_or(publish::library::BUILT_IN.into(), publish::library::name_of);
                match json {
                    Some(json) => self.use_template(json),
                    None => self.s.typst_template = None,
                }
                self.set_status(format!("Export to Typst uses {name} from now on"), false);
                if export_after {
                    self.queue.push(Cmd::ExportTypst);
                }
            }
            Cmd::ImportTypstTemplate => {
                if let Some(dir) = rfd::FileDialog::new().set_title("Choose the template's folder").pick_folder() {
                    self.import_typst_template(dir);
                }
            }
            Cmd::UseTypstEntry { dir, package, entry } => {
                let offered = publish::import::offered(&dir, &entry.file);
                let suggestions = publish::import::suggest(&offered, &entry.function.name);
                if suggestions.is_empty() {
                    self.queue.push(Cmd::SaveTypstTemplate { dir, package, entry, calls: Vec::new() });
                } else {
                    self.dialog = Some(Dialog::TemplateCalls { dir, package, entry, suggestions });
                }
            }
            Cmd::SaveTypstTemplate { dir, package, entry, calls } => {
                let Some(path) = publish::library::json_for(&dir, package.as_deref(), self.own_templates.as_deref()) else {
                    self.set_status("There's no data folder to keep the package's template.json in", true);
                    return;
                };
                let json = publish::import::template_json(&entry, package.as_deref(), &calls);
                let made = path.parent().map_or(Ok(()), std::fs::create_dir_all);
                match made.and_then(|()| write_atomic(&path, json.as_bytes())) {
                    Ok(()) => {
                        self.use_template(path.clone());
                        let n = entry.function.fields.len();
                        let name = entry.function.name;
                        let imported = format!("Imported {name}, which takes {n} fields. Export to Typst uses it now");
                        if self.typst_job.is_some() {
                            self.set_status(format!("{imported}. An export is running, so it wasn't test compiled"), false);
                            return;
                        }
                        // a test compile, so a template that won't work says so straight away
                        self.set_status(format!("{imported}. Compiling a test document with it"), false);
                        let (tx, rx) = std::sync::mpsc::channel();
                        let server = self.packages.clone();
                        std::thread::spawn(move || {
                            let _ = tx.send(match publish::import::test_compile(&path, server) {
                                Ok(pages) => Ok(format!("{imported}. A test document came to {pages} page{}", if pages == 1 { "" } else { "s" })),
                                Err(e) => Err(format!("{name} was imported, but a test document doesn't compile with it:\n\n{e}")),
                            });
                        });
                        self.typst_job = Some(("Import Typst Template".into(), rx));
                    }
                    Err(e) => self.set_status(format!("Couldn't write {}: {e}", path.display()), true),
                }
            }
            Cmd::NewFromTemplate => {
                let (list, pick) = self.templates_and_pick();
                self.dialog = Some(Dialog::NewFromTemplate { list, pick });
            }
            Cmd::CreateFromTemplate { name, json } => match publish::export::Template::open(json.as_deref()) {
                Ok(t) => {
                    self.new_doc(publish::starter::new_document(&t, &name), None);
                    self.set_status(format!("A new document for {name}. Save it before exporting it"), false);
                }
                Err(e) => self.dialog = Some(Dialog::Info("New Document from Typst Template".into(), e)),
            },
            Cmd::Close => {
                if let Some(i) = self.active {
                    self.close_doc(i, false)
                }
            }
            Cmd::CloseDoc(id) => {
                if let Some(i) = self.doc_index(id) {
                    self.close_doc(i, false)
                }
            }
            Cmd::CloseAll => {
                for i in (0..self.docs.len()).rev() {
                    if !self.docs[i].dirty {
                        self.close_doc(i, true);
                    }
                }
                if !self.docs.is_empty() {
                    self.set_status("Unsaved documents were kept open", true);
                }
            }
            Cmd::CloseOthers => {
                if let Some(a) = self.active {
                    let keep = self.docs[a].id;
                    self.docs.retain(|d| d.id == keep || d.dirty);
                    self.active = self.docs.iter().position(|d| d.id == keep);
                }
            }
            Cmd::ActivateDoc(id) => {
                if let Some(i) = self.doc_index(id) {
                    self.active = Some(i);
                    self.focus_editor = true;
                }
            }
            Cmd::NextTab | Cmd::PrevTab => {
                if let Some(a) = self.active {
                    let n = self.docs.len();
                    self.active = Some(if matches!(cmd, Cmd::NextTab) { (a + 1) % n } else { (a + n - 1) % n });
                    self.focus_editor = true;
                }
            }
            Cmd::Markup(action) => self.edit_active(ctx, |t, s| markup::apply(action, t, s, &cfg)),
            Cmd::Link => {
                if self.active.is_some() {
                    let sel = self.active_selection(ctx);
                    let url = if sel.starts_with("http") { sel.clone() } else { String::new() };
                    self.dialog = Some(Dialog::Link { text: sel, url });
                }
            }
            Cmd::Image => {
                if self.active.is_some() {
                    let sel = self.active_selection(ctx);
                    self.dialog = Some(Dialog::Image { alt: sel, url: String::new() });
                }
            }
            Cmd::PasteImage => self.paste_image(ctx),
            Cmd::AddImages(files) => self.add_images(ctx, Pasted::Files(files)),
            Cmd::Code => {
                if self.active.is_some() {
                    self.dialog = Some(Dialog::Code { lang: String::new() })
                }
            }
            Cmd::Table => {
                if self.active.is_some() {
                    self.dialog = Some(Dialog::Table { rows: 3, cols: 3 })
                }
            }
            Cmd::InsertText(e) => self.edit_active(ctx, |t, s| Some(markup::insert_text(t, s, &e))),
            Cmd::Indent => self.edit_active(ctx, |t, s| Some(markup::indent(t, s, &cfg.tab))),
            Cmd::Outdent => self.edit_active(ctx, |t, s| Some(markup::outdent(t, s, &cfg.tab))),
            Cmd::SoftBreak => self.edit_active(ctx, |t, s| markup::apply(MarkupAction::SoftBreak, t, s, &cfg)),
            Cmd::RemoveFormatting => self.edit_active(ctx, markup::remove_formatting),
            Cmd::DeleteLine => self.edit_active(ctx, |t, s| Some(markup::delete_line(t, s))),
            Cmd::CopyHtml => {
                let sel = self.active_selection(ctx);
                let src = if sel.is_empty() { self.active.map(|i| self.docs[i].text.clone()).unwrap_or_default() } else { sel };
                ctx.copy_text(preview::to_html_fragment(&src, self.s.soft_breaks_as_hard, &self.hrefs(self.active)));
                self.set_status("Copied as HTML", false);
            }
            Cmd::Undo | Cmd::Redo => {
                if let Some(i) = self.active {
                    let d = &mut self.docs[i];
                    let id = d.editor_id();
                    if let Some(mut st) = egui::TextEdit::load_state(ctx, id) {
                        let mut undoer = st.undoer();
                        let cur = (st.cursor.char_range().unwrap_or_default(), d.text.clone());
                        let r = if matches!(cmd, Cmd::Undo) { undoer.undo(&cur).cloned() } else { undoer.redo(&cur).cloned() };
                        if let Some((range, text)) = r {
                            d.text = text;
                            d.dirty = true;
                            st.cursor.set_char_range(Some(range));
                        }
                        st.set_undoer(undoer);
                        st.store(ctx, id);
                    }
                    self.focus_editor = true;
                }
            }
            Cmd::Cut | Cmd::Copy => {
                let sel = self.active_selection(ctx);
                if !sel.is_empty() {
                    ctx.copy_text(sel);
                    if matches!(cmd, Cmd::Cut) {
                        self.edit_active(ctx, |t, s| Some(markup::insert_text(t, s, "")));
                    }
                }
            }
            Cmd::SelectAll => {
                if let Some(i) = self.active {
                    let d = &self.docs[i];
                    set_sel(ctx, d.editor_id(), (0, markup::char_count(&d.text)));
                    self.focus_editor = true;
                }
            }
            Cmd::Find | Cmd::Replace => {
                let sel = self.active_selection(ctx);
                let f = self.find.get_or_insert_with(FindState::default);
                if !sel.is_empty() && !sel.contains('\n') {
                    f.query = sel;
                }
                f.show_replace = matches!(cmd, Cmd::Replace) || f.show_replace;
                f.focus = true;
            }
            Cmd::FindNext | Cmd::FindPrev => self.find_step(ctx, matches!(cmd, Cmd::FindPrev)),
            Cmd::GotoLine => {
                if self.active.is_some() {
                    self.dialog = Some(Dialog::GotoLine(String::new()))
                }
            }
            Cmd::GotoLineNumber(n) => {
                if let Some(i) = self.active {
                    let d = &self.docs[i];
                    let c = markup::line_start(&d.text, n);
                    set_sel(ctx, d.editor_id(), (c, c));
                    self.scroll_to = Some(c);
                    self.focus_editor = true;
                }
            }
            Cmd::FollowLink { doc, link } => self.follow_link(ctx, doc, &link),
            Cmd::OnOtherComputer { paths, then } => {
                self.network_ok = paths;
                self.run(ctx, *then);
                self.network_ok.clear();
            }
            Cmd::Search => self.show_search(),
            Cmd::RunSavedSearch(name) => self.run_saved_search(&name),
            Cmd::SaveSearch => self.ask_search_name(ctx),
            Cmd::RenameSearch(name) => {
                if let Some(s) = self.saved.named(&name).cloned() {
                    self.name_search(ctx, s.name.clone(), s.query, Some(s.name));
                }
            }
            Cmd::KeepSearch { old, search } => self.keep_search(old, search),
            Cmd::DeleteSearch(name) => self.dialog = Some(Dialog::DeleteSearch(name)),
            Cmd::ForgetSearch(name) => self.forget_search(&name),
            Cmd::MoveFound => self.ask_where_to_move(ctx),
            Cmd::MoveNotes { files, dir } => self.move_notes(ctx, files, &dir),
            Cmd::MoveNotesBack => self.move_notes_back(ctx),
            Cmd::Backlinks => self.show_side(SideTop::Backlinks),
            Cmd::OpenResult { place, hit } => self.open_result(ctx, place, hit),
            // these have nothing to show for code and plain text; a view that's already on can be left
            Cmd::TogglePreview | Cmd::ExternalPreview if self.without_preview() => self.set_status(NO_PREVIEW, false),
            Cmd::Presentation if !self.presentation && self.without_preview() => self.set_status(NO_PREVIEW, false),
            Cmd::PreviewZoom if !self.preview_only && self.without_preview() => self.set_status(NO_PREVIEW, false),
            Cmd::TogglePreview => self.s.show_preview = !self.s.show_preview,
            Cmd::DownloadPackages(doc) => self.download_packages(doc),
            Cmd::TogglePages => {
                if let Some(d) = self.active.and_then(|i| self.docs.get_mut(i)).filter(|d| crate::app_pages::has_pages_switch(d)) {
                    d.pages = !d.pages;
                    // the pages are seen in the preview, so turning them on shows it
                    if d.pages {
                        self.s.show_preview = true;
                    }
                }
            }
            Cmd::ToggleSidebar => self.s.show_sidebar = !self.s.show_sidebar,
            Cmd::ToggleWrap => {
                self.s.word_wrap = !self.s.word_wrap;
                self.set_status(if self.s.word_wrap { "Word wrap on" } else { "Word wrap off" }, false);
            }
            Cmd::ToggleLineNumbers => {
                self.s.line_numbers = !self.s.line_numbers;
                self.set_status(if self.s.line_numbers { "Line numbers on" } else { "Line numbers off" }, false);
            }
            Cmd::ZoomIn => self.s.editor_zoom = (self.s.editor_zoom + 10).min(300),
            Cmd::ZoomOut => self.s.editor_zoom = self.s.editor_zoom.saturating_sub(10).max(50),
            Cmd::ZoomReset => self.s.editor_zoom = 100,
            Cmd::Presentation => {
                self.presentation = !self.presentation;
                self.distraction = false;
            }
            Cmd::DistractionFree => {
                self.distraction = !self.distraction;
                self.presentation = false;
            }
            Cmd::ToggleTheme => {
                self.s.dark = !self.s.dark;
                // keep the editor and preview themes in step with the window theme
                let pair = |name: &str, dark: bool| -> Option<&'static str> {
                    match (name, dark) {
                        ("Dagr", true) => Some("Nótt"),
                        ("Nótt", false) => Some("Dagr"),
                        ("Github", true) => Some("Github Dark"),
                        ("Github Dark", false) => Some("Github"),
                        _ => None,
                    }
                };
                if let Some(n) = pair(&self.s.preview_theme, self.s.dark) {
                    self.s.preview_theme = n.into();
                }
                if let Some(n) = pair(&self.s.editor_theme, self.s.dark) {
                    self.s.editor_theme = n.into();
                } else if theme::editor_theme(&self.s.editor_theme).dark != self.s.dark {
                    self.s.editor_theme = if self.s.dark { "Nótt".into() } else { "Dagr".into() };
                }
            }
            Cmd::Settings => self.dialog = Some(Dialog::Settings),
            Cmd::Shortcuts => self.dialog = Some(Dialog::Shortcuts),
            Cmd::About => self.dialog = Some(Dialog::About),
            Cmd::ThirdPartyLicences => self.third_party_licences(ctx),
            Cmd::OpenRelease => {
                if let Some(v) = crate::update::newer(&self.s) {
                    ctx.open_url(egui::OpenUrl::new_tab(v.page()));
                }
            }
            Cmd::Sample => self.new_doc(SAMPLE.to_string(), None),
            Cmd::Exit => ctx.send_viewport_cmd(ViewportCommand::Close),
            Cmd::QuickOpen => self.toggle_switcher(ctx),
            Cmd::Palette => ctx.memory_mut(|m| m.request_focus(Id::new("palette"))),
            Cmd::GitCommit => {
                // save first, so the commit has what the editor shows
                for i in 0..self.docs.len() {
                    if self.docs[i].dirty && self.docs[i].path.is_some() && !self.save_doc(i, false) {
                        // e.g. the file changed on disk: answer that before committing
                        return;
                    }
                }
                match self.git_root() {
                    None => self.git_not_repo(),
                    Some(root) => match (git::status(&root), git::merging(&root)) {
                        (Ok(list), Some(_)) if !git::unresolved(&list).is_empty() => {
                            self.set_status("The merge isn't ready to commit yet", true);
                            self.dialog = Some(Dialog::Info("Finish the merge".into(), git::resolve_first(&git::unresolved(&list), "commit again")));
                        }
                        // the list can be empty, when every conflict was settled the way this side had it
                        (Ok(list), Some(message)) => {
                            let files = list.into_iter().map(|c| (c.staged, c)).map(|(pick, c)| (c, pick)).collect();
                            self.dialog = Some(Dialog::GitCommit { root, files, message, merge: true });
                        }
                        (Ok(list), None) if list.is_empty() => {
                            self.set_status(format!("Nothing to commit in {}", root.display()), false)
                        }
                        (Ok(list), None) => {
                            let active = self.active.and_then(|i| self.docs[i].path.clone()).map(|p| git::normalize(&p));
                            let files = list
                                .into_iter()
                                .map(|c| {
                                    let pick = active.as_ref().map(|a| *a == git::normalize(&c.path)).unwrap_or(true);
                                    (c, pick)
                                })
                                .collect::<Vec<_>>();
                            let any = files.iter().any(|(_, p)| *p);
                            let files = if any { files } else { files.into_iter().map(|(c, _)| (c, true)).collect() };
                            self.dialog = Some(Dialog::GitCommit { root, files, message: String::new(), merge: false });
                        }
                        (Err(e), _) => self.set_status(format!("Couldn't read the changes: {e}"), true),
                    },
                }
            }
            Cmd::GitPull => match self.git_root() {
                Some(root) => self.start_git_job("Pulling", git::Job::Pull { root }),
                None => self.git_not_repo(),
            },
            Cmd::GitPush => match self.git_root() {
                Some(root) => self.start_git_job("Pushing", git::Job::Push { root }),
                None => self.git_not_repo(),
            },
            Cmd::GitInit => {
                let dir = self.s.folder.clone().or_else(|| self.active.and_then(|i| self.docs[i].path.as_ref().and_then(|p| p.parent().map(|d| d.to_path_buf()))));
                match dir {
                    Some(d) => match git::init(&d) {
                        Ok(m) => {
                            self.set_status(m, false);
                            let folder = self.s.folder.clone();
                            self.git.refresh(folder.as_deref());
                        }
                        Err(e) => self.set_status(format!("Couldn't make a repository: {e}"), true),
                    },
                    None => self.set_status("Open a folder first, then create the repository in it", true),
                }
            }
            Cmd::GitClone => {
                let base = self.s.folder.clone().or_else(dirs::document_dir).unwrap_or_default();
                self.dialog = Some(Dialog::GitClone { url: String::new(), path: base.display().to_string() });
            }
            Cmd::GitRemote => match self.git_root() {
                Some(_) => self.dialog = Some(Dialog::GitRemote(String::new())),
                None => self.git_not_repo(),
            },
            Cmd::GitBranch => match self.git_root() {
                Some(_) => self.dialog = Some(Dialog::GitBranch(String::new())),
                None => self.git_not_repo(),
            },
            Cmd::GitDiff(p) => {
                let file = p.or_else(|| self.active.and_then(|i| self.docs[i].path.clone()));
                match file.as_deref().and_then(|f| git::repo_root(f).map(|r| (r, f.to_path_buf()))) {
                    Some((root, f)) => match git::diff(&root, &f) {
                        Ok(text) => {
                            let title = format!("Changes since the last commit: {}", f.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default());
                            self.dialog = Some(Dialog::Diff { title, text });
                        }
                        Err(e) => self.set_status(e, true),
                    },
                    None => self.git_not_repo(),
                }
            }
            Cmd::GitUndo(p) => {
                let file = p.or_else(|| self.active.and_then(|i| self.docs[i].path.clone()));
                if let Some(f) = file {
                    if let Some(root) = git::repo_root(&f) {
                        let rel = f.strip_prefix(&root).map(|r| r.to_string_lossy().replace('\\', "/")).unwrap_or_default();
                        let state = self.git.state_of(&f).unwrap_or(git::FileState::Modified);
                        self.dialog = Some(Dialog::ConfirmUndo { root, rel, state });
                    } else {
                        self.git_not_repo();
                    }
                }
            }
            Cmd::GitRefresh => {
                let folder = self.s.folder.clone();
                self.git.refresh(folder.as_deref());
                self.folders.refresh();
                self.saved.stale = true;
            }
            Cmd::ReplaceRange(a, b, with) => {
                if let Some(i) = self.active {
                    let d = &self.docs[i];
                    set_sel(ctx, d.editor_id(), (a, b));
                    self.edit_active(ctx, |t, s| Some(markup::insert_text(t, s, &with)));
                }
            }
            Cmd::AddWord(w) => self.add_word(&w),
            Cmd::IgnoreFinding(rule, text) => {
                self.speller.ignore(&rule, &text);
                self.show_spelling();
            }
            Cmd::ToggleGrammar => self.s.check_grammar = !self.s.check_grammar,
            Cmd::RuleOff(rule) => {
                if !self.s.rules_off.contains(&rule) {
                    self.s.rules_off.push(rule.clone());
                }
                self.set_status(format!("Turned off \"{}\"; turn it back on from the spelling menu", crate::spell::rule_name(&rule)), false);
            }
            Cmd::RuleOn(rule) => self.s.rules_off.retain(|r| *r != rule),
            Cmd::SetLanguage(l) => {
                self.speller.set_language(&l);
                self.s.dictionary = self.speller.lang.clone();
                self.s.spell_check = true;
                self.spell_cache = None;
            }
            Cmd::ToggleSpell => {
                self.s.spell_check = !self.s.spell_check;
                self.spell_cache = None;
            }
            Cmd::WindowSize(w, h) => ctx.send_viewport_cmd(ViewportCommand::InnerSize(Vec2::new(w, h))),
            Cmd::TrackDocument => {
                // open the folder browser at the active document
                if let Some(p) = self.active.and_then(|i| self.docs[i].path.clone()) {
                    if !self.s.folder.as_ref().is_some_and(|f| p.starts_with(f)) {
                        if let Some(dir) = p.parent() {
                            self.run(ctx, Cmd::SetFolder(dir.to_path_buf()));
                        }
                    }
                    self.show_in_tree(p.parent());
                    self.folders.reveal = Some(p);
                }
            }
            Cmd::PreviewZoom => {
                self.preview_only = !self.preview_only;
                if self.preview_only {
                    self.s.show_preview = true;
                }
            }
            Cmd::ExternalPreview => self.external_preview(ctx),
            Cmd::ToggleShowAll => self.s.show_hidden = !self.s.show_hidden,
        }
    }

    /// Sends the active document to the spell checker's thread shortly after typing stops, and
    /// takes the results it sends back.
    pub(crate) fn update_spelling(&mut self, ctx: &Context) {
        let Some(i) = self.active else { return };
        if !self.s.spell_check {
            self.spell_cache = None;
            return;
        }
        // the open folder's word list (or Pyroxene's own), read again only when the folder changes
        let file = crate::spell::words_file(self.s.folder.as_deref(), self.own_words.as_deref());
        self.speller.use_words_file(file);
        self.speller.set_rules(self.s.check_grammar, &self.s.rules_off);
        let doc = self.docs[i].id;
        let language = Language::of(self.docs[i].path.as_deref());
        let key = hash_str(&self.docs[i].text, &self.speller.key_extra(language));
        if let Some(done) = self.speller.poll() {
            // only a result for this exact text (and dialect and words) is shown
            if done.doc == doc && done.key == key {
                self.spell_findings = done.findings;
                self.spell_cache = Some((key, Vec::new()));
                self.show_spelling();
            }
        }
        if self.spell_cache.as_ref().map(|(k, _)| *k) == Some(key) || self.spell_sent == Some(key) {
            return;
        }
        // not while someone is typing
        if self.last_edit.elapsed().as_millis() < SPELLCHECK_DELAY_MS && self.spell_cache.is_some() {
            ctx.request_repaint_after(std::time::Duration::from_millis(SPELLCHECK_DELAY_MS as u64 + 10));
            return;
        }
        let ctx = ctx.clone();
        self.speller.request(doc, key, self.docs[i].text.clone(), language, move || ctx.request_repaint());
        self.spell_sent = Some(key);
    }

    /// Whether the active document's spelling is still being checked.
    fn spelling_pending(&self) -> bool {
        let Some(i) = self.active else { return false };
        let key = hash_str(&self.docs[i].text, &self.speller.key_extra(Language::of(self.docs[i].path.as_deref())));
        self.s.spell_check && self.spell_cache.as_ref().map(|(k, _)| *k) != Some(key)
    }

    /// Underlines the findings for the checked text, leaving out ignored words.
    pub(crate) fn show_spelling(&mut self) {
        let (Some(i), Some((key, _))) = (self.active, &self.spell_cache) else { return };
        let shown = self.spell_findings.iter().filter(|f| self.speller.shows(f)).map(|f| (f.chars.clone(), f.kind));
        let ranges = crate::spell::chars_to_bytes(&self.docs[i].text, shown);
        self.spell_cache = Some((*key, ranges));
        self.hl_cache = None;
    }

    /// Accepts a word from now on, and saves it in the dictionary file: the open folder's
    /// `.pyroxene/dictionary.txt`, or Pyroxene's own with no folder open.
    pub(crate) fn add_word(&mut self, word: &str) {
        self.speller.add_word(word);
        self.spell_cache = None;
        let Some(file) = crate::spell::words_file(self.s.folder.as_deref(), self.own_words.as_deref()) else {
            return self.set_status(format!("Added \"{word}\" to the dictionary until Pyroxene closes"), false);
        };
        let old = match std::fs::read_to_string(&file) {
            Ok(old) => Some(old),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            // taken for an empty list, it would be written over with only this word
            Err(e) => return self.set_status(format!("Couldn't read {}, so \"{word}\" wasn't saved in it: {e}", file.display()), true),
        };
        let Some(new) = crate::spell::with_word(old.as_deref(), word) else { return };
        let saved = file.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|_| write_atomic(&file, new.as_bytes()));
        match saved {
            Ok(()) => self.set_status(format!("Added \"{word}\" to {}", file.display()), false),
            Err(e) => self.set_status(format!("Couldn't save \"{word}\" to {}: {e}", file.display()), true),
        }
    }

    /// Prepares the right-click menu for the finding at a character position, if there's one.
    pub(crate) fn prepare_finding_menu(&mut self, ch: usize) {
        let shown = self.spell_cache.is_some();
        // a click just after a word still counts, as the cursor lands there
        self.finding_menu = self.spell_findings.iter().find(|f| shown && f.chars.start <= ch && ch <= f.chars.end && self.speller.shows(f)).cloned();
    }

    fn git_not_repo(&mut self) {
        self.set_status("This isn't in a Git repository", true);
    }

    /// Finishes the Git dialogs' actions.
    pub(crate) fn git_commit(&mut self, root: PathBuf, files: Vec<String>, message: String, push: bool) {
        let label = if push { "Committing and pushing" } else { "Committing" };
        self.start_git_job(label, git::Job::Commit { root, files, message, push });
    }

    pub(crate) fn git_clone(&mut self, url: String, into: PathBuf) {
        self.start_git_job("Cloning", git::Job::Clone { url, into: into.clone() });
        self.queue.push(Cmd::SetFolder(into));
    }

    pub(crate) fn git_undo(&mut self, root: &Path, rel: &str, state: git::FileState) {
        match git::undo_changes(root, rel, state) {
            Ok(m) => {
                self.set_status(m, false);
                // reload open copies of that file
                let full = git::normalize(&root.join(rel));
                for i in 0..self.docs.len() {
                    if self.docs[i].path.as_deref().map(git::normalize) == Some(full.clone()) {
                        self.reload_doc(i);
                    }
                }
                let folder = self.s.folder.clone();
                self.git.refresh(folder.as_deref());
            }
            Err(e) => self.set_status(e, true),
        }
    }

    pub(crate) fn git_simple(&mut self, r: Result<String, String>) {
        match r {
            Ok(m) => self.set_status(m, false),
            Err(e) => self.set_status(e, true),
        }
        let folder = self.s.folder.clone();
        self.git.refresh(folder.as_deref());
    }

    pub(crate) fn find_step(&mut self, ctx: &Context, back: bool) {
        let (Some(i), Some(f)) = (self.active, self.find.as_ref()) else { return };
        let d = &self.docs[i];
        let id = d.editor_id();
        let sel = get_sel(ctx, id, markup::char_count(&d.text));
        let from = if back { sel.0 } else { sel.1 };
        let query = f.query.clone();
        match find_in(&d.text, &query, from, f.case, back) {
            Some(r) => {
                set_sel(ctx, id, r);
                self.scroll_to = Some(r.0);
                self.set_status(format!("Found \"{query}\""), false);
            }
            None => self.set_status(format!("\"{query}\" not found"), true),
        }
    }

    pub(crate) fn replace_one(&mut self, ctx: &Context) {
        let (Some(i), Some(f)) = (self.active, self.find.as_ref()) else { return };
        let (q, r, case) = (f.query.clone(), f.replace.clone(), f.case);
        let d = &self.docs[i];
        let sel = get_sel(ctx, d.editor_id(), markup::char_count(&d.text));
        let cur = markup::selected(&d.text, sel);
        let same = if case { cur == q } else { cur.to_lowercase() == q.to_lowercase() };
        if same && !q.is_empty() {
            self.edit_active(ctx, |t, s| Some(markup::insert_text(t, s, &r)));
        }
        self.find_step(ctx, false);
    }

    pub(crate) fn replace_all(&mut self, ctx: &Context) {
        let (Some(i), Some(f)) = (self.active, self.find.as_ref()) else { return };
        let (q, r, case) = (f.query.clone(), f.replace.clone(), f.case);
        if q.is_empty() {
            return;
        }
        let mut text = self.docs[i].text.clone();
        let mut count = 0;
        let mut from = 0;
        while let Some((a, b)) = find_in(&text, &q, from, case, false) {
            if a < from || count > 100_000 {
                break;
            }
            let e = markup::insert_text(&text, (a, b), &r);
            text = e.text;
            from = a + markup::char_count(&r);
            count += 1;
        }
        if count > 0 {
            let d = &mut self.docs[i];
            d.text = text;
            d.dirty = true;
            let len = markup::char_count(&d.text);
            set_sel(ctx, d.editor_id(), (len.min(from), len.min(from)));
        }
        self.set_status(format!("Replaced {count} occurrence(s)"), false);
    }

    pub(crate) fn handle_keys(&mut self, ctx: &Context) {
        let editor_focused = self.active.map(|i| ctx.memory(|m| m.has_focus(self.docs[i].editor_id()))).unwrap_or(false);
        let paste = ctx.input(|i| self.paste_key.read(&i.events, i.modifiers, i.time));
        if self.dialog.is_some() {
            // or what's typed for the dialog would go into the document behind it
            if let Some(i) = self.active.filter(|_| editor_focused) {
                ctx.memory_mut(|m| m.surrender_focus(self.docs[i].editor_id()));
                self.dialog_took_keys = true;
            }
            if take_key(ctx, false, false, false, Key::Escape) {
                self.dialog = None;
            }
            return;
        }
        self.focus_editor |= std::mem::take(&mut self.dialog_took_keys);
        let mut q = Vec::new();
        match paste.filter(|_| editor_focused && self.switcher.is_none() && self.takes_images()) {
            Some(Paste::NoText) => q.push(Cmd::PasteImage),
            Some(Paste::Paths) => {
                // unless they're only text, and then they're pasted as that
                if let Ok(Some(Pasted::Files(files))) = (self.clipboard)() {
                    ctx.input_mut(|i| i.events.retain(|e| !matches!(e, Event::Paste(_))));
                    q.push(Cmd::AddImages(files));
                }
            }
            None => {}
        }
        let k = |c, s, a, key| take_key(ctx, c, s, a, key);
        // most specific first
        for (c, s, a, key, cmd) in GLOBAL_KEYS {
            if k(*c, *s, *a, *key) {
                q.push(cmd.clone());
            }
        }
        if k(false, false, false, Key::Escape) {
            if self.switcher.is_some() {
                self.close_switcher();
            } else if self.folders.naming.take().is_some() {
                // only the name is dropped, and typing goes on in the document
                self.focus_editor = true;
            } else if self.presentation || self.distraction {
                self.presentation = false;
                self.distraction = false;
            } else if self.find.is_some() {
                self.find = None;
                self.focus_editor = true;
            }
        }
        // the document's own keys would change it behind the switcher
        if let Some(i) = self.active.filter(|_| self.switcher.is_none()) {
            for (c, s, a, key, cmd) in DOC_KEYS {
                if k(*c, *s, *a, *key) {
                    q.push(cmd.clone());
                }
            }
            if editor_focused {
                if k(false, true, false, Key::Enter) {
                    q.push(Cmd::SoftBreak);
                }
                if k(false, true, false, Key::Tab) {
                    q.push(Cmd::Outdent);
                }
                if k(false, false, false, Key::Tab) {
                    q.push(Cmd::Indent);
                }
                if self.s.list_auto_completion {
                    let pressed = ctx.input(|inp| {
                        inp.events.iter().any(|e| matches!(e, Event::Key { key: Key::Enter, pressed: true, modifiers, .. } if modifiers.is_none()))
                    });
                    if pressed {
                        let d = &self.docs[i];
                        let sel = get_sel(ctx, d.editor_id(), markup::char_count(&d.text));
                        if let Some(e) = markup::continue_list(&d.text, sel) {
                            take_key(ctx, false, false, false, Key::Enter);
                            let d = &mut self.docs[i];
                            d.text = e.text;
                            d.dirty = true;
                            set_sel(ctx, d.editor_id(), e.sel);
                            self.scroll_to = Some(e.sel.1);
                        }
                    }
                }
            }
        }
        self.queue.extend(q);
    }

    pub(crate) fn apply_visuals(&mut self, ctx: &Context) {
        if self.visuals_for == Some(self.s.dark) {
            return;
        }
        self.visuals_for = Some(self.s.dark);
        let c = self.chrome();
        let x = theme::chrome_extra(c.dark);
        let mut v = if c.dark { egui::Visuals::dark() } else { egui::Visuals::light() };
        v.panel_fill = c.main_bg;
        v.window_fill = c.island;
        v.extreme_bg_color = c.input_bg;
        v.faint_bg_color = c.sidebar_header;
        v.code_bg_color = c.input_bg;
        v.hyperlink_color = c.link;
        v.override_text_color = Some(c.text);
        v.warn_fg_color = x.warning;
        v.error_fg_color = c.error_red;
        let (selected, selected_text) = theme::field_selection(c.dark);
        v.selection.bg_fill = selected;
        // The Islands look: separators in the islands' hairline colour, buttons as soft rounded
        // fills with no outline (hover lightens them; a field takes the focus colour as its edge),
        // and rounder menus and windows with a soft shadow.
        v.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, c.island_border);
        v.widgets.noninteractive.bg_fill = c.sidebar_bg;
        v.widgets.inactive.weak_bg_fill = c.sidebar_header;
        v.widgets.inactive.bg_fill = c.sidebar_header;
        v.widgets.inactive.bg_stroke = Stroke::NONE;
        v.widgets.hovered.weak_bg_fill = x.hover;
        v.widgets.hovered.bg_fill = x.hover;
        v.widgets.hovered.bg_stroke = Stroke::NONE;
        v.widgets.active.weak_bg_fill = x.selection;
        v.widgets.active.bg_fill = x.selection;
        v.widgets.active.bg_stroke = Stroke::NONE;
        v.widgets.open.weak_bg_fill = x.hover;
        v.widgets.open.bg_stroke = Stroke::NONE;
        v.selection.stroke = Stroke::new(1.0_f32, selected_text);
        for w in [&mut v.widgets.noninteractive, &mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active, &mut v.widgets.open] {
            w.corner_radius = CornerRadius::same(6);
        }
        v.window_corner_radius = CornerRadius::same(10);
        v.menu_corner_radius = CornerRadius::same(8);
        v.window_stroke = Stroke::new(1.0_f32, c.island_border);
        v.popup_shadow = egui::Shadow { offset: [0, 4], blur: 14, spread: 0, color: egui::Color32::from_black_alpha(if c.dark { 110 } else { 40 }) };
        v.window_shadow = egui::Shadow { offset: [0, 8], blur: 28, spread: 0, color: egui::Color32::from_black_alpha(if c.dark { 130 } else { 50 }) };
        v.text_cursor.stroke = Stroke::new(2.0_f32, c.text);
        ctx.set_visuals(v);
        ctx.global_style_mut(|st| {
            use egui::TextStyle::*;
            st.text_styles.insert(Body, FontId::proportional(14.0));
            st.text_styles.insert(Button, FontId::proportional(14.0));
            st.text_styles.insert(Small, FontId::proportional(11.0));
            st.text_styles.insert(Heading, FontId::new(20.0, crate::fonts::bold()));
            st.text_styles.insert(Monospace, FontId::monospace(13.0));
            st.spacing.button_padding = Vec2::new(8.0, 4.0);
            st.spacing.menu_margin = Margin::same(6);
            st.spacing.interact_size.y = 24.0;
            st.spacing.window_margin = Margin::same(14);
        });
        ctx.send_viewport_cmd(ViewportCommand::SetTheme(if c.dark { egui::SystemTheme::Dark } else { egui::SystemTheme::Light }));
    }

    pub(crate) fn drain(&mut self, ctx: &Context) {
        let mut guard = 0;
        while !self.queue.is_empty() && guard < 50 {
            guard += 1;
            let cmds = std::mem::take(&mut self.queue);
            for c in cmds {
                self.run(ctx, c);
            }
        }
    }

    pub(crate) fn screenshot_step(&mut self, ctx: &Context) {
        let Some(path) = self.shot.clone() else { return };
        self.frames += 1;
        ctx.request_repaint();
        // a Typst file's pages and the spelling come from other threads: wait for them, but not for ever
        let compiling = self.pages.view.as_ref().is_some_and(|v| v.waiting) && self.frames < 1200;
        let spelling = self.spelling_pending() && self.frames < 1200;
        if !self.shot_done && !compiling && !spelling && self.frames >= 120 && self.frames.is_multiple_of(60) {
            ctx.send_viewport_cmd(ViewportCommand::Screenshot(Default::default()));
        }
        let image = ctx.input(|i| {
            i.events.iter().find_map(|e| match e {
                Event::Screenshot { image, .. } => Some(image.clone()),
                _ => None,
            })
        });
        if let Some(img) = image {
            if !self.shot_done {
                self.shot_done = true;
                let [w, h] = img.size;
                let mut bytes = Vec::with_capacity(w * h * 4);
                for p in &img.pixels {
                    bytes.extend_from_slice(&p.to_srgba_unmultiplied());
                }
                if let Some(dir) = path.parent() {
                    let _ = std::fs::create_dir_all(dir);
                }
                if let Some(buf) = image::RgbaImage::from_raw(w as u32, h as u32, bytes) {
                    let _ = buf.save(&path);
                }
                ctx.send_viewport_cmd(ViewportCommand::Close);
            }
        }
        if self.frames > 1200 {
            ctx.send_viewport_cmd(ViewportCommand::Close);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An app with tabs `[notes, report*, todo*]` (* = unsaved changes). Returns their ids.
    fn three_tabs() -> (App, u64, u64, u64) {
        let mut app = App::with_settings(Settings::default(), None);
        for (title, dirty) in [("notes", false), ("report", true), ("todo", true)] {
            app.new_doc(format!("# {title}\n"), None);
            let d = app.docs.last_mut().unwrap();
            d.title = title.into();
            d.dirty = dirty;
        }
        let ids: Vec<u64> = app.docs.iter().map(|d| d.id).collect();
        (app, ids[0], ids[1], ids[2])
    }

    fn titles(app: &App) -> Vec<&str> {
        app.docs.iter().map(|d| d.title.as_str()).collect()
    }

    #[test]
    fn close_dialog_closes_its_own_document_after_tabs_shift() {
        let ctx = Context::default();
        let (mut app, notes, report, todo) = three_tabs();

        app.run(&ctx, Cmd::CloseDoc(report));
        assert!(matches!(app.dialog, Some(Dialog::ConfirmClose(id)) if id == report));
        assert_eq!(titles(&app), ["notes", "report", "todo"]);

        // close another tab while the dialog is still open, so the positions shift
        app.run(&ctx, Cmd::CloseDoc(notes));
        assert_eq!(titles(&app), ["report", "todo"]);

        // "Don't Save"
        app.confirm_close(report, false);
        assert_eq!(titles(&app), ["todo"]);
        assert_eq!(app.docs[0].id, todo);
        assert!(app.docs[0].dirty, "todo's unsaved changes must survive");
        assert_eq!(app.active, Some(0));
    }

    #[test]
    fn close_dialog_does_nothing_if_its_document_is_gone() {
        let (mut app, notes, report, _) = three_tabs();
        app.close_doc(app.doc_index(report).unwrap(), true);
        app.confirm_close(report, false);
        assert_eq!(titles(&app), ["notes", "todo"]);
        app.confirm_close(notes + 1000, false);
        assert_eq!(titles(&app), ["notes", "todo"]);
    }

    #[test]
    fn activate_follows_the_document_not_the_position() {
        let ctx = Context::default();
        let (mut app, notes, _, todo) = three_tabs();
        app.run(&ctx, Cmd::CloseDoc(notes));
        app.run(&ctx, Cmd::ActivateDoc(todo));
        assert_eq!(app.active.map(|i| app.docs[i].id), Some(todo));
        // a document that's already closed leaves the active tab alone
        app.run(&ctx, Cmd::ActivateDoc(notes));
        assert_eq!(app.active.map(|i| app.docs[i].id), Some(todo));
    }

    /// A fresh empty folder for one test.
    fn temp_folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("pyroxene-test-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// Opens `file` (already on disk) and types `mine` into it without saving.
    fn open_and_edit(app: &mut App, file: &Path, mine: &str) -> usize {
        app.open_path(file);
        let i = app.active.unwrap();
        app.docs[i].text = mine.into();
        app.docs[i].dirty = true;
        i
    }

    fn on_disk(p: &Path) -> String {
        std::fs::read_to_string(p).unwrap().replace("\r\n", "\n")
    }

    #[test]
    fn save_asks_instead_of_overwriting_a_file_changed_on_disk() {
        let dir = temp_folder("changed");
        let file = dir.join("notes.md");
        std::fs::write(&file, "original\n").unwrap();
        let mut app = App::with_settings(Settings::default(), None);
        let i = open_and_edit(&mut app, &file, "mine\n");
        let id = app.docs[i].id;

        std::fs::write(&file, "theirs, from another program\n").unwrap();
        assert!(!app.save_doc(i, false), "save must not go ahead");
        assert!(matches!(app.dialog, Some(Dialog::ChangedOnDisk(d)) if d == id));
        assert_eq!(on_disk(&file), "theirs, from another program\n");
        assert!(app.docs[i].dirty, "our changes stay in the tab");

        // "Save Mine Over It"
        app.dialog = None;
        app.resolve_changed_on_disk(id, true);
        assert_eq!(on_disk(&file), "mine\n");
        assert!(!app.docs[i].dirty);

        // our own save doesn't count as a change by someone else
        app.docs[i].text = "mine again\n".into();
        app.docs[i].dirty = true;
        assert!(app.save_doc(i, false));
        assert!(app.dialog.is_none());
        assert_eq!(on_disk(&file), "mine again\n");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// How files that aren't UTF-8 are read. What can't be told apart from a program or a picture isn't opened.
    #[test]
    fn other_encodings_are_recognized() {
        let dir = temp_folder("encodings");
        let read = |bytes: &[u8]| {
            std::fs::write(dir.join("a.md"), bytes).unwrap();
            read_text(&dir.join("a.md")).ok().map(|(t, not_utf8)| (t, not_utf8.map(NotUtf8::name)))
        };
        let is = |text: &str, name| Some((text.to_string(), name));
        let utf16 = |text: &str, swap: bool| {
            let two = |u: u16| if swap { u.to_be_bytes() } else { u.to_le_bytes() };
            "\u{feff}".encode_utf16().chain(text.encode_utf16()).flat_map(two).collect::<Vec<u8>>()
        };
        assert_eq!(read(b""), is("", None));
        assert_eq!(read("caf\u{e9} \u{1f525}\n".as_bytes()), is("caf\u{e9} \u{1f525}\n", None));
        assert_eq!(read(b"\xef\xbb\xbfa\n"), is("a\n", None));
        // nothing is lost by saving this one, so it opens as it did
        assert_eq!(read(b"a\0b"), is("a\0b", None));
        assert_eq!(read(b"caf\xe9 \x96 5 \x80\r\n"), is("caf\u{e9} \u{2013} 5 \u{20ac}\r\n", Some("Windows-1252")));
        for swap in [false, true] {
            assert_eq!(read(&utf16("caf\u{e9} \u{1f525}\n", swap)), is("caf\u{e9} \u{1f525}\n", Some("UTF-16")));
        }
        // one bad byte doesn't make every other letter wrong
        assert_eq!(read(b"caf\xc3\xa9, na\xc3\xafve, \xff\n"), is("caf\u{e9}, na\u{ef}ve, \u{fffd}\n", Some("Damaged UTF-8")));
        for other in [&b"\x89PNG\r\n\x1a\n\0\0"[..], b"%PDF-1.7\n%\xe2\xe3\n", b"%PDF-1.4\nall text\n", b"\xff\xfb\x90\0\x01", b"\xff\xfe\0\xd8"] {
            assert_eq!(read(other), None, "{other:?}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The case from TODO.md: every byte that isn't UTF-8 was written back as `\u{fffd}`, even with no changes made.
    #[test]
    fn a_file_that_isnt_utf8_is_only_saved_after_asking() {
        let dir = temp_folder("latin");
        let (file, copy) = (dir.join("old.md"), dir.join("copy.md"));
        let old = b"caf\xe9\r\n";
        std::fs::write(&file, old).unwrap();
        let mut app = App::with_settings(Settings::default(), None);
        let ctx = Context::default();
        app.open_path(&file);
        let doc = app.docs[0].id;
        let asked = |app: &mut App, over: bool| {
            let dialog = app.dialog.take();
            assert!(matches!(dialog, Some(Dialog::SaveAsUtf8 { doc: d, over: o }) if (d, o) == (doc, over)), "didn't ask");
        };
        for cmd in [Cmd::Save, Cmd::SaveAll, Cmd::GitCommit] {
            app.docs[0].dirty = !matches!(cmd, Cmd::Save);
            app.run(&ctx, cmd);
            asked(&mut app, false);
            assert_eq!(std::fs::read(&file).unwrap(), old);
        }
        app.confirm_close(doc, true);
        asked(&mut app, false);
        assert_eq!((app.docs.len(), std::fs::read(&file).unwrap()), (1, old.to_vec()));

        // it changed on disk as well: that's asked first, and then this
        app.docs[0].text = "caf\u{e9} \u{2192}\n".into();
        std::fs::write(&file, b"na\xefve, longer\r\n").unwrap();
        assert!(!app.save_doc(0, false));
        assert!(matches!(app.dialog.take(), Some(Dialog::ChangedOnDisk(_))));
        app.resolve_changed_on_disk(doc, true);
        asked(&mut app, true);
        assert_eq!(std::fs::read(&file).unwrap(), b"na\xefve, longer\r\n");
        app.save_as_utf8(doc, true);
        assert_eq!(std::fs::read(&file).unwrap(), "caf\u{e9} \u{2192}\r\n".as_bytes());

        // it's UTF-8 now, until another program writes it the old way again
        assert!(app.save_doc(0, false) && app.dialog.is_none());
        std::fs::write(&file, old).unwrap();
        app.reload_changed_docs();
        assert_eq!(app.docs[0].text, "caf\u{e9}\n");
        assert!(!app.save_doc(0, false));
        asked(&mut app, false);
        // under another name there's nothing to spoil
        app.docs[0].path = Some(copy.clone());
        app.docs[0].disk = None;
        assert!(app.write_doc(0) && app.docs[0].not_utf8.is_none());
        assert_eq!((std::fs::read(&copy).unwrap(), std::fs::read(&file).unwrap()), ("caf\u{e9}\r\n".into(), old.to_vec()));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The copy of a crash is UTF-8, but the file it goes back to may not be.
    #[test]
    fn restored_text_asks_too_if_its_file_isnt_utf8() {
        let dir = temp_folder("latin-restored");
        let file = dir.join("old.md");
        std::fs::write(&file, b"caf\xe9\n").unwrap();
        let mut app = App::with_settings(Settings::default(), None);
        let mut found = crate::recovery::Found::example("old.md");
        found.meta.path = Some(file.clone());
        found.meta.disk = DiskStamp::of(&file);
        app.restore_copy(&found);
        assert!(!app.save_doc(0, false));
        assert!(matches!(app.dialog, Some(Dialog::SaveAsUtf8 { .. })));
        assert_eq!(std::fs::read(&file).unwrap(), b"caf\xe9\n");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_file_that_isnt_text_isnt_opened() {
        let dir = temp_folder("not-text");
        let file = dir.join("report.pdf");
        std::fs::write(&file, b"%PDF-1.7\n%\xe2\xe3\xcf\xd3\n").unwrap();
        let mut app = App::with_settings(Settings::default(), None);
        app.open_path(&file);
        assert!(app.docs.is_empty() && app.s.recent_files.is_empty());
        assert!(app.status_err && app.status.contains("isn't a text file"), "{}", app.status);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The list was taken for an empty one, and written over with only the new word.
    #[test]
    fn a_word_list_that_cant_be_read_is_left_alone() {
        let dir = temp_folder("latin-words");
        let file = dir.join(".pyroxene").join("dictionary.txt");
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, b"caf\xe9\nAralditebond\n").unwrap();
        let mut app = App::with_settings(Settings { folder: Some(dir.clone()), ..Default::default() }, None);
        app.add_word("Loctite");
        assert_eq!(std::fs::read(&file).unwrap(), b"caf\xe9\nAralditebond\n");
        assert!(app.status_err && app.status.contains("wasn't saved"), "{}", app.status);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn discard_mine_and_reload_takes_the_file_on_disk() {
        let dir = temp_folder("discard");
        let file = dir.join("notes.md");
        std::fs::write(&file, "original\n").unwrap();
        let mut app = App::with_settings(Settings::default(), None);
        let i = open_and_edit(&mut app, &file, "mine\n");
        std::fs::write(&file, "theirs\r\nwith CRLF\r\n").unwrap();

        app.resolve_changed_on_disk(app.docs[i].id, false);
        assert_eq!(app.docs[i].text, "theirs\nwith CRLF\n");
        assert!(app.docs[i].crlf);
        assert!(!app.docs[i].dirty);
        assert!(app.save_doc(i, false), "the tab now matches the file, so saving needs no question");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn changed_files_reload_only_in_tabs_without_unsaved_changes() {
        let dir = temp_folder("reload");
        let (clean, edited) = (dir.join("clean.md"), dir.join("edited.md"));
        std::fs::write(&clean, "old\n").unwrap();
        std::fs::write(&edited, "old\n").unwrap();
        let mut app = App::with_settings(Settings::default(), None);
        app.open_path(&clean);
        let e = open_and_edit(&mut app, &edited, "mine\n");

        std::fs::write(&clean, "new from disk\n").unwrap();
        std::fs::write(&edited, "new from disk\n").unwrap();
        app.reload_changed_docs();
        assert_eq!(app.docs[0].text, "new from disk\n");
        assert!(!app.docs[0].dirty);
        assert_eq!(app.docs[e].text, "mine\n", "unsaved changes are never thrown away silently");
        assert!(!app.save_doc(e, false), "and saving them still asks first");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn saving_a_tab_without_changes_reloads_instead_of_undoing_the_other_change() {
        let dir = temp_folder("clean-save");
        let file = dir.join("notes.md");
        std::fs::write(&file, "original\n").unwrap();
        let mut app = App::with_settings(Settings::default(), None);
        app.open_path(&file);
        std::fs::write(&file, "theirs\n").unwrap();
        assert!(app.save_doc(0, false));
        assert!(app.dialog.is_none());
        assert_eq!(on_disk(&file), "theirs\n");
        assert_eq!(app.docs[0].text, "theirs\n");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The case from TODO.md: a Git pull updates a file that's open in a tab.
    #[test]
    fn git_pull_is_not_overwritten_by_the_next_save() {
        if !git::available() {
            return;
        }
        let dir = temp_folder("pull");
        let run = |cwd: &Path, args: &[&str]| {
            let out = std::process::Command::new("git")
                .args(["-c", "user.name=Test", "-c", "user.email=test@example.com", "-c", "core.autocrlf=false"])
                // the user's own settings may sign commits, which needs a key and a passphrase
                .args(["-c", "commit.gpgsign=false"])
                .args(args)
                .current_dir(cwd)
                .output()
                .unwrap();
            assert!(out.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&out.stderr));
        };
        let (remote, ours, theirs) = (dir.join("remote.git"), dir.join("ours"), dir.join("theirs"));
        run(&dir, &["init", "--bare", "remote.git"]);
        run(&dir, &["clone", remote.to_str().unwrap(), "theirs"]);
        std::fs::write(theirs.join("notes.md"), "first\n").unwrap();
        run(&theirs, &["add", "notes.md"]);
        run(&theirs, &["commit", "-m", "first"]);
        run(&theirs, &["push", "origin", "HEAD"]);
        run(&dir, &["clone", remote.to_str().unwrap(), "ours"]);

        let mut app = App::with_settings(Settings::default(), None);
        let clean_file = ours.join("notes.md");
        app.open_path(&clean_file);

        std::fs::write(theirs.join("notes.md"), "first\nsecond, pushed by someone else\n").unwrap();
        run(&theirs, &["commit", "-am", "second"]);
        run(&theirs, &["push", "origin", "HEAD"]);
        run(&ours, &["pull"]);

        // what poll_git does when the pull finishes
        app.reload_changed_docs();
        assert_eq!(app.docs[0].text, "first\nsecond, pushed by someone else\n");
        assert!(app.save_doc(0, false));
        assert_eq!(on_disk(&clean_file), "first\nsecond, pushed by someone else\n");
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn names_in(dir: &Path) -> Vec<String> {
        let mut v: Vec<String> = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
        v.sort();
        v
    }

    #[test]
    fn write_atomic_replaces_the_file_and_leaves_no_temp_file() {
        let dir = temp_folder("atomic");
        let file = dir.join("notes.md");
        write_atomic(&file, b"new file").unwrap();
        assert_eq!(std::fs::read(&file).unwrap(), b"new file");
        std::fs::write(&file, "a much longer old version of the notes").unwrap();
        write_atomic(&file, b"short").unwrap();
        assert_eq!(std::fs::read(&file).unwrap(), b"short");
        assert_eq!(names_in(&dir), ["notes.md"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn write_atomic_leaves_the_old_file_alone_when_it_fails() {
        let dir = temp_folder("atomic-fail");
        let file = dir.join("notes.md");
        std::fs::write(&file, "old notes").unwrap();
        // block the temporary file, so writing the new copy fails like a full disk would
        std::fs::create_dir(dir.join(".notes.md.pyroxene-tmp")).unwrap();
        assert!(write_atomic(&file, b"new notes").is_err());
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "old notes");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn write_atomic_cleans_up_when_the_rename_fails() {
        let dir = temp_folder("atomic-rename");
        // a folder can't be replaced by a file, so the final rename fails
        let target = dir.join("notes.md");
        std::fs::create_dir(&target).unwrap();
        std::fs::write(target.join("inside.md"), "keep me").unwrap();
        assert!(write_atomic(&target, b"new notes").is_err());
        assert_eq!(std::fs::read_to_string(target.join("inside.md")).unwrap(), "keep me");
        assert_eq!(names_in(&dir), ["notes.md"], "no temporary file is left behind");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn saving_keeps_crlf_line_endings() {
        let dir = temp_folder("crlf");
        let file = dir.join("notes.md");
        let crlf = String::from_utf8(vec![13, 10]).unwrap();
        std::fs::write(&file, format!("one{crlf}two{crlf}")).unwrap();
        let mut app = App::with_settings(Settings::default(), None);
        app.open_path(&file);
        app.docs[0].text.push_str("three");
        app.docs[0].text.push('\n');
        app.docs[0].dirty = true;
        assert!(app.save_doc(0, false));
        assert_eq!(std::fs::read_to_string(&file).unwrap(), format!("one{crlf}two{crlf}three{crlf}"));
        assert_eq!(names_in(&dir), ["notes.md"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn saving_through_a_symbolic_link_keeps_the_link() {
        let dir = temp_folder("symlink");
        let (real, link) = (dir.join("real.md"), dir.join("link.md"));
        std::fs::write(&real, "old").unwrap();
        #[cfg(unix)]
        let made = std::os::unix::fs::symlink(&real, &link);
        #[cfg(windows)]
        let made = std::os::windows::fs::symlink_file(&real, &link);
        if made.is_err() {
            // Windows only allows symbolic links with Developer Mode or as administrator
            let _ = std::fs::remove_dir_all(&dir);
            return;
        }
        write_atomic(&link, b"new").unwrap();
        assert!(std::fs::symlink_metadata(&link).unwrap().file_type().is_symlink());
        assert_eq!(std::fs::read(&real).unwrap(), b"new");
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn saved_settings(file: &Path) -> Settings {
        serde_json::from_str(&std::fs::read_to_string(file).unwrap()).unwrap()
    }

    #[test]
    fn settings_are_saved_a_moment_after_they_change() {
        let dir = temp_folder("settings");
        let file = dir.join("Pyroxene").join("settings.json");
        let mut app = App::with_settings(Settings::default(), None);
        app.settings_file = Some(file.clone());
        let t0 = Instant::now();

        assert_eq!(app.autosave_settings(Some(t0)), None, "nothing changed, nothing to do");
        assert!(!file.exists());

        app.s.dark = false;
        assert_eq!(app.autosave_settings(Some(t0)), Some(SETTINGS_SAVE_DELAY));
        let half = SETTINGS_SAVE_DELAY / 2;
        assert_eq!(app.autosave_settings(Some(t0 + half)), Some(SETTINGS_SAVE_DELAY - half));
        assert!(!file.exists(), "waits so that dragging the sidebar doesn't write every frame");

        assert_eq!(app.autosave_settings(Some(t0 + SETTINGS_SAVE_DELAY)), None);
        assert!(!saved_settings(&file).dark);
        assert_eq!(names_in(file.parent().unwrap()), ["settings.json"], "written crash-safely");

        // once saved, an unchanged frame writes nothing
        std::fs::remove_file(&file).unwrap();
        assert_eq!(app.autosave_settings(Some(t0 + SETTINGS_SAVE_DELAY * 5)), None);
        assert!(!file.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn open_tabs_and_recent_files_are_saved_without_a_clean_exit() {
        let dir = temp_folder("settings-tabs");
        let (note, file) = (dir.join("notes.md"), dir.join("settings.json"));
        std::fs::write(&note, "notes").unwrap();
        let mut app = App::with_settings(Settings::default(), None);
        app.settings_file = Some(file.clone());

        app.open_path(&note);
        let t0 = Instant::now();
        app.autosave_settings(Some(t0));
        app.autosave_settings(Some(t0 + SETTINGS_SAVE_DELAY));
        let saved = saved_settings(&file);
        assert_eq!(saved.open_files, std::slice::from_ref(&note));
        assert_eq!(saved.recent_files, std::slice::from_ref(&note));

        // closing the tab is saved too
        app.close_doc(0, true);
        app.autosave_settings(Some(t0 + SETTINGS_SAVE_DELAY * 2));
        app.autosave_settings(Some(t0 + SETTINGS_SAVE_DELAY * 3));
        assert!(saved_settings(&file).open_files.is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// JSON can't hold a path that isn't Unicode. Opening such a file used to write an empty settings
    /// file, so the next start lost every setting. Now only that path is left out.
    #[test]
    fn a_path_that_isnt_unicode_doesnt_lose_the_settings() {
        let dir = temp_folder("settings-unicode");
        let file = dir.join("settings.json");
        let (odd, note) = (crate::test_util::non_unicode_path(), dir.join("notes.md"));
        let mut app = App::with_settings(Settings::default(), None);
        app.settings_file = Some(file.clone());
        app.s.tab_size = 2;
        for p in [&odd, &note] {
            app.new_doc("notes".into(), Some(p.clone()));
            app.s.add_recent_file(p.clone());
            app.s.add_recent_folder(p.clone());
            app.s.typst_templates.push(p.clone());
        }
        app.s.folder = Some(odd.clone());
        app.s.typst_template = Some(odd.clone());
        app.autosave_settings(None);

        let saved = saved_settings(&file);
        assert_eq!(saved.tab_size, 2);
        for list in [saved.open_files, saved.recent_files, saved.recent_folders, saved.typst_templates] {
            assert_eq!(list, std::slice::from_ref(&note));
        }
        assert_eq!((saved.folder, saved.typst_template), (None, None));
        // this session keeps using them
        assert_eq!(app.s.folder, Some(odd));
        assert_eq!(app.s.recent_files.len(), 2);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Another program's changes in the open folder show up without Refresh: the file in the tree, its
    /// Git badge, and the text of a tab that has nothing unsaved.
    #[test]
    fn changes_made_outside_pyroxene_show_up_by_themselves() {
        let dir = temp_folder("watched");
        let has_git = git::available();
        if has_git {
            git::init(&dir).unwrap();
        }
        std::fs::write(dir.join("open.md"), "old\n").unwrap();
        let ctx = Context::default();
        crate::setup_fonts(&ctx);
        // the window only draws a frame when something asks for one, so the watcher has to
        let woken = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let wake = woken.clone();
        ctx.set_request_repaint_callback(move |r| {
            if r.delay.is_zero() {
                wake.store(true, std::sync::atomic::Ordering::SeqCst);
            }
        });
        let frame = |app: &mut App| {
            let _ = ctx.run_ui(Default::default(), |ui| eframe::App::logic(app, ui.ctx(), &mut eframe::Frame::_new_kittest()));
        };
        let mut app = App::with_settings(Settings::default(), None);
        app.s.spell_check = false;
        frame(&mut app);
        assert!(app.watcher.is_none(), "tests don't watch unless they ask to");
        app.watch_folder = true;
        app.s.folder = Some(dir.clone());
        app.open_path(&dir.join("open.md"));
        let until = |app: &mut App, what: &str, done: &dyn Fn(&mut App) -> bool| {
            let start = Instant::now();
            while !done(app) {
                assert!(start.elapsed().as_secs() < 20, "timed out waiting for {what}");
                std::thread::sleep(std::time::Duration::from_millis(20));
                if woken.swap(false, std::sync::atomic::Ordering::SeqCst) {
                    frame(app);
                }
            }
        };
        let names = |app: &mut App| app.folders.entries(&dir, false).iter().map(|e| e.name.clone()).collect::<Vec<_>>();
        assert_eq!(names(&mut app), ["open.md"]);
        frame(&mut app);
        // let the news that watching has started pass, so what follows is about the changes
        for _ in 0..25 {
            std::thread::sleep(std::time::Duration::from_millis(20));
            frame(&mut app);
        }
        woken.store(false, std::sync::atomic::Ordering::SeqCst);
        assert_eq!(names(&mut app), ["open.md"]);

        std::fs::write(dir.join("made by a script.md"), "new\n").unwrap();
        std::fs::write(dir.join("open.md"), "new text\n").unwrap();
        until(&mut app, "the new file", &|a| names(a) == ["made by a script.md", "open.md"]);
        until(&mut app, "the tab's new text", &|a| a.docs[0].text == "new text\n");
        if has_git {
            until(&mut app, "the badge", &|a| a.git.state_of(&dir.join("made by a script.md")) == Some(git::FileState::Untracked));
        }

        // another folder gets a watcher of its own, and closing the folder ends it
        let other = temp_folder("watched-other");
        app.s.folder = Some(other.clone());
        frame(&mut app);
        assert_eq!(app.watcher.as_ref().map(|w| &w.folder), Some(&other));
        app.s.folder = None;
        frame(&mut app);
        assert!(app.watcher.is_none());
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_dir_all(&other);
    }

    #[test]
    fn exit_saves_settings_right_away() {
        let dir = temp_folder("settings-exit");
        let file = dir.join("settings.json");
        let mut app = App::with_settings(Settings::default(), None);
        app.settings_file = Some(file.clone());
        app.s.tab_size = 2;
        assert_eq!(app.autosave_settings(None), None);
        assert_eq!(saved_settings(&file).tab_size, 2);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn settings_are_never_written_without_a_settings_file() {
        // screenshot mode and tests: there's no settings file, so the real one is never touched
        let mut app = App::with_settings(Settings::default(), None);
        assert!(app.settings_file.is_none());
        app.s.dark = false;
        assert_eq!(app.autosave_settings(None), None);
        assert_eq!(app.autosave_settings(Some(Instant::now())), None);
    }

    /// `pyroxene notes.md` used to keep `notes.md` as the tab's path and save it that way, so a start
    /// from another folder couldn't reopen it, and opening the same file by its full path made a
    /// second tab. A link to `../notes.md` made one too. Tests run in the project's own folder.
    #[test]
    fn a_relative_path_is_opened_as_the_full_one() {
        let here = std::env::current_dir().unwrap();
        let full = here.join("Cargo.toml");
        let mut app = App::with_settings(Settings::default(), None);
        for p in [Path::new("Cargo.toml"), &full, Path::new("src/../Cargo.toml"), &here.join("src").join("..").join("Cargo.toml")] {
            app.open_path(p);
            assert_eq!(app.docs.iter().map(|d| d.path.clone().unwrap()).collect::<Vec<_>>(), std::slice::from_ref(&full), "after opening {p:?}");
        }
        assert_eq!(app.s.recent_files, [full]);

        app.open_path(Path::new("src"));
        assert!(matches!(app.queue.as_slice(), [Cmd::SetFolder(p)] if *p == here.join("src")), "{:?}", app.queue);
    }

    #[test]
    fn a_failed_settings_save_is_reported_and_tried_again_later() {
        let dir = temp_folder("settings-fail");
        // the settings folder can't be created where a file is in the way
        std::fs::write(dir.join("Pyroxene"), "a file, not a folder").unwrap();
        let mut app = App::with_settings(Settings::default(), None);
        app.settings_file = Some(dir.join("Pyroxene").join("settings.json"));
        app.s.dark = false;
        let t0 = Instant::now();
        app.autosave_settings(Some(t0));
        assert_eq!(app.autosave_settings(Some(t0 + SETTINGS_SAVE_DELAY)), Some(SETTINGS_SAVE_DELAY));
        assert!(app.status_err);
        assert!(app.status.starts_with("Could not save settings"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn import_typst_template_writes_template_json_or_asks() {
        let dir = temp_folder("import-typst");
        let ctx = Context::default();
        let mut app = App::with_settings(Settings::default(), None);

        // one entry, from the example: template.json is written and used from now on
        let one = dir.join("one");
        std::fs::create_dir_all(&one).unwrap();
        std::fs::write(one.join("t.typ"), "#let doc(title: none, toc: true, body) = body\n").unwrap();
        std::fs::write(one.join("example.typ"), "#import \"t.typ\": *\n#show: doc.with(title: \"x\")\n").unwrap();
        app.import_typst_template(one.clone());
        while !app.queue.is_empty() {
            let cmd = app.queue.remove(0);
            app.run(&ctx, cmd);
        }
        let t = crate::publish::export::Template::load(&one.join("template.json")).unwrap();
        assert_eq!((t.entry.as_str(), t.fields), ("doc", vec!["title".to_string(), "toc".to_string()]));
        assert_eq!(app.s.typst_template, Some(one.join("template.json")));
        assert!(!app.status_err, "{}", app.status);
        // then a test document is compiled with it, on a thread
        let (title, rx) = app.typst_job.take().expect("the test compile runs on a thread");
        assert_eq!(title, "Import Typst Template");
        let r = rx.recv().unwrap();
        assert!(r.as_ref().is_ok_and(|m| m.contains("A test document came to")), "{r:?}");

        // a template.json that's already there is used as it is
        std::fs::write(one.join("template.json"), r#"{"file": "t.typ", "entry": "doc", "fields": ["title"]}"#).unwrap();
        app.s.typst_template = None;
        app.import_typst_template(one.clone());
        assert!(app.queue.is_empty() && app.dialog.is_none());
        assert_eq!(app.s.typst_template, Some(one.join("template.json")));
        assert_eq!(on_disk(&one.join("template.json")), r#"{"file": "t.typ", "entry": "doc", "fields": ["title"]}"#);

        // look-alikes to offer: ask about them before saving
        let alike = dir.join("alike");
        std::fs::create_dir_all(&alike).unwrap();
        std::fs::write(alike.join("t.typ"), "#let doc(body) = { set page(); body }\n#let t-warning(body) = body\n").unwrap();
        app.import_typst_template(alike.clone());
        let cmd = app.queue.remove(0);
        app.run(&ctx, cmd);
        assert!(matches!(&app.dialog, Some(Dialog::TemplateCalls { suggestions, .. }) if suggestions.len() == 3));
        assert!(!alike.join("template.json").exists(), "nothing is saved until the answer");
        app.dialog = None;

        // no example and two candidates: ask
        let two = dir.join("two");
        std::fs::create_dir_all(&two).unwrap();
        std::fs::write(two.join("t.typ"), "#let a(x: 1, body) = { set page(); body }\n#let b(body) = { set document(); body }\n").unwrap();
        app.import_typst_template(two.clone());
        assert!(matches!(&app.dialog, Some(Dialog::TemplateEntry { entries, .. }) if entries.len() == 2));
        assert!(!two.join("template.json").exists());

        // nothing to use: say why
        app.dialog = None;
        let none = dir.join("none");
        std::fs::create_dir_all(&none).unwrap();
        app.import_typst_template(none);
        assert!(app.status_err && matches!(app.dialog, Some(Dialog::Info(..))));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Runs the queued commands, and the ones they queue, until there are none.
    fn run_queue(app: &mut App, ctx: &Context) {
        while !app.queue.is_empty() {
            let cmd = app.queue.remove(0);
            app.run(ctx, cmd);
        }
    }

    /// A template that takes a title, in its own folder.
    fn plain_template(dir: &Path) -> PathBuf {
        std::fs::create_dir_all(dir).unwrap();
        std::fs::write(dir.join("plain.typ"), "#let plain(title: none, body) = { set document(title: title); body }\n").unwrap();
        let json = dir.join("template.json");
        std::fs::write(&json, r#"{"file": "plain.typ", "entry": "plain", "fields": ["title"]}"#).unwrap();
        json
    }

    /// Reading a supporting note on another computer signs in there on Windows, and the note may be
    /// someone else's, so it's asked first. Each export asks again.
    #[test]
    fn export_asks_before_it_reads_notes_on_another_computer() {
        let dir = temp_folder("export-network");
        let (share, address) = crate::test_util::network_folder(&dir);
        std::fs::write(share.join("Costs.md"), "# Costs\n").unwrap();
        std::fs::write(dir.join("Near.md"), "# Near\n").unwrap();
        let (note, far) = (dir.join("Paper.md"), format!("{address}/Costs.md"));
        std::fs::write(&note, format!("---\nsupporting-notes: [Near.md, '{far}']\n---\n# Paper\n")).unwrap();
        let s = Settings { typst_template: Some(plain_template(&dir.join("t"))), ..Default::default() };
        let mut app = App::with_settings(s, None);
        app.open_path(&note);
        let ctx = Context::default();
        for round in 0..2 {
            app.run(&ctx, Cmd::ExportTypst);
            let Some(Dialog::OtherComputer { paths, then }) = app.dialog.take() else { panic!("{}", app.status) };
            assert_eq!(paths, std::slice::from_ref(&far));
            assert!(app.typst_job.is_none() && (round > 0 || !dir.join("Paper.typ").exists()));
            // the note changed on disk while the dialog was open: the yes isn't for the new address
            let text = std::mem::replace(&mut app.docs[0].text, "---\nsupporting-notes: ['//other/share/x.md']\n---\n".into());
            app.run(&ctx, Cmd::OnOtherComputer { paths: paths.clone(), then: then.clone() });
            assert!(matches!(app.dialog.take(), Some(Dialog::OtherComputer { paths, .. }) if paths == ["//other/share/x.md"]));
            app.docs[0].text = text;

            // it goes on to read the note; whether it can depends on the system
            app.run(&ctx, Cmd::OnOtherComputer { paths, then });
            assert!(!matches!(app.dialog.take(), Some(Dialog::OtherComputer { .. })) && app.network_ok.is_empty());
            if cfg!(not(windows)) {
                assert!(dir.join("Paper.typ").is_file() && app.typst_job.is_some(), "{}", app.status);
            }
            if let Some((_, rx)) = app.typst_job.take() {
                let _ = rx.recv();
            }
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn export_writes_the_supporting_notes_companion_too() {
        let dir = temp_folder("export-supporting");
        let ctx = Context::default();
        std::fs::write(dir.join("Costs.md"), "# Costs\n\nNumbers.\n").unwrap();
        let note = dir.join("Paper.md");
        std::fs::write(&note, "---\nsupporting-notes: [Costs.md]\n---\n# Paper\n").unwrap();
        let s = Settings { typst_template: Some(plain_template(&dir.join("t"))), ..Default::default() };
        let mut app = App::with_settings(s, None);
        app.open_path(&note);
        let companion = dir.join("Paper - Supporting Notes.typ");
        // a companion written by hand is never replaced, and then nothing at all is written
        std::fs::write(&companion, "mine").unwrap();
        app.run(&ctx, Cmd::ExportTypst);
        let refused = matches!(&app.dialog, Some(Dialog::Info(_, m)) if m.contains("written by hand"));
        let main_written = dir.join("Paper.typ").exists();
        std::fs::remove_file(&companion).unwrap();
        app.dialog = None;
        app.run(&ctx, Cmd::ExportTypst);
        let both = dir.join("Paper.typ").is_file() && companion.is_file();
        if let Some((_, rx)) = app.typst_job.take() {
            let _ = rx.recv();
        }
        let _ = std::fs::remove_dir_all(&dir);
        assert!(refused && !main_written);
        assert!(both);
    }

    #[test]
    fn front_matter_that_isnt_yaml_stops_the_export() {
        let dir = temp_folder("bad-yaml");
        let ctx = Context::default();
        let note = dir.join("note.md");
        std::fs::write(&note, "---\ntitle: [unclosed\n---\n# A\n").unwrap();
        let s = Settings { typst_template: Some(plain_template(&dir.join("t"))), ..Default::default() };
        let mut app = App::with_settings(s, None);
        app.open_path(&note);
        app.run(&ctx, Cmd::ExportTypst);
        let written = note.with_extension("typ").exists();
        let _ = std::fs::remove_dir_all(&dir);
        assert!(matches!(&app.dialog, Some(Dialog::Info(_, m)) if m.contains("isn't valid YAML")));
        assert!(!written);
    }

    #[test]
    fn a_new_document_from_a_template_names_its_template() {
        let dir = temp_folder("new-from-template");
        let ctx = Context::default();
        let s = Settings { folder: Some(dir.clone()), ..Default::default() };
        let mut app = App::with_settings(s, None);
        let json = plain_template(&dir.join("templates").join("report"));
        app.run(&ctx, Cmd::NewFromTemplate);
        let listed = match &app.dialog {
            Some(Dialog::NewFromTemplate { list, .. }) => list.iter().map(|t| t.json.clone()).collect::<Vec<_>>(),
            _ => Vec::new(),
        };
        assert_eq!(listed, [Some(json.clone()), None], "the project's, then the built-in one");
        app.dialog = None;
        app.run(&ctx, Cmd::CreateFromTemplate { name: "report".into(), json: Some(json) });
        let d = app.docs.last().unwrap();
        // no example, and the default (none) isn't something front matter can carry: a comment
        assert_eq!(d.text, "---\ntemplate: report\n# title: none\n---\n\n");
        assert!(d.path.is_none() && !d.dirty);
        // a template.json that can't be read is explained, and no document opens
        let docs = app.docs.len();
        app.run(&ctx, Cmd::CreateFromTemplate { name: "gone".into(), json: Some(dir.join("gone").join("template.json")) });
        let _ = std::fs::remove_dir_all(&dir);
        assert!(matches!(app.dialog, Some(Dialog::Info(..))));
        assert_eq!(app.docs.len(), docs);
    }

    #[test]
    fn a_note_names_its_template_and_the_rest_use_the_chosen_one() {
        let dir = temp_folder("named-template");
        let ctx = Context::default();
        let s = Settings { folder: Some(dir.clone()), ..Default::default() };
        let mut app = App::with_settings(s, None);
        let project = plain_template(&dir.join("templates").join("report"));

        // nothing chosen yet, and the note names none: the built-in one, without a question
        let note = dir.join("a.md");
        std::fs::write(&note, "# A\n").unwrap();
        app.open_path(&note);
        app.run(&ctx, Cmd::ExportTypst);
        assert!(app.dialog.is_none() && !app.status_err, "{}", app.status);
        assert!(on_disk(&dir.join("a.typ")).contains("#show: pyroxene.with(\n  title: \"A\","));
        if let Some((_, rx)) = app.typst_job.take() {
            rx.recv().unwrap().unwrap();
        }

        // the chosen one has gone: ask, then export
        app.s.typst_template = Some(dir.join("gone").join("template.json"));
        app.run(&ctx, Cmd::ExportTypst);
        assert!(app.status_err && app.status.contains("isn't there any more"), "{}", app.status);
        match &app.dialog {
            Some(Dialog::ChooseTemplate { list, export_after: true, .. }) => assert_eq!(list[0].json, Some(project.clone())),
            other => panic!("{:?}", other.as_ref().map(std::mem::discriminant)),
        }
        app.dialog = None;
        app.queue.push(Cmd::SetTypstTemplate { json: Some(project.clone()), export_after: true });
        run_queue(&mut app, &ctx);
        assert_eq!(app.s.typst_template, Some(project.clone()));
        assert!(app.s.typst_templates.is_empty(), "a project template needs no link");
        assert!(on_disk(&dir.join("a.typ")).contains("plain.typ"), "{}", app.status);
        if let Some((_, rx)) = app.typst_job.take() {
            let _ = rx.recv();
        }

        // a note that names a template uses it, whatever is chosen, and `template` isn't passed on
        let other = plain_template(&dir.join("elsewhere").join("memo"));
        app.s.typst_templates.push(other.clone());
        let named = dir.join("b.md");
        std::fs::write(&named, "---\ntemplate: Memo\n---\n# B\n").unwrap();
        app.open_path(&named);
        app.run(&ctx, Cmd::ExportTypst);
        let typ = on_disk(&dir.join("b.typ"));
        assert!(typ.contains("elsewhere/memo/plain.typ") && !typ.contains("template:"), "{typ}");
        assert_eq!(app.s.typst_template, Some(project), "naming a template doesn't change the chosen one");
        if let Some((_, rx)) = app.typst_job.take() {
            let _ = rx.recv();
        }

        // a name that isn't there is explained, and nothing is written
        let missing = dir.join("c.md");
        std::fs::write(&missing, "---\ntemplate: nowhere\n---\n# C\n").unwrap();
        app.open_path(&missing);
        app.run(&ctx, Cmd::ExportTypst);
        assert!(app.status_err && app.status.contains("\"nowhere\""), "{}", app.status);
        assert!(matches!(app.dialog, Some(Dialog::Info(..))) && !dir.join("c.typ").exists());

        // back to the built-in one, which is chosen by having no other
        app.run(&ctx, Cmd::SetTypstTemplate { json: None, export_after: false });
        assert!(app.s.typst_template.is_none() && app.status.contains("uses Pyroxene"), "{}", app.status);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A folder's name may have characters that mean something in an address. The browser still finds the
    /// page, and the images next to the note.
    #[test]
    fn a_file_address_leads_back_to_the_file() {
        let dir = temp_folder("address").join("100%25 #1 &copy; Prüfung");
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("a b#c.pdf");
        assert_eq!(url::Url::parse(&file_address(&file)).unwrap().to_file_path(), Ok(file));

        std::fs::write(dir.join("note.md"), "![](a.png)").unwrap();
        let mut app = App::with_settings(Settings::default(), None);
        app.open_path(&dir.join("note.md"));
        app.run(&Context::default(), Cmd::ExternalPreview);
        let page = std::env::temp_dir().join(format!("pyroxene-preview-{}.html", app.docs[0].id));
        let html = std::fs::read_to_string(&page).unwrap();
        let _ = std::fs::remove_file(&page);
        let base = html.split_once("<base href=\"").unwrap().1.split_once('"').unwrap().0;
        let image = url::Url::parse(&base.replace("&amp;", "&")).unwrap().join("a.png").unwrap();
        assert_eq!(image.to_file_path(), Ok(dir.join("a.png")));
        assert!(!base.contains("&copy"), "{base}");
    }

    #[test]
    fn the_licences_page_opens_in_the_browser() {
        let ctx = Context::default();
        let mut app = App::with_settings(Settings::default(), None);
        app.run(&ctx, Cmd::ThirdPartyLicences);
        let url = ctx.output(|o| o.commands.iter().find_map(|c| match c {
            egui::OutputCommand::OpenUrl(u) => Some(u.url.clone()),
            _ => None,
        }));
        let file = url::Url::parse(&url.expect("a page was opened")).unwrap().to_file_path().unwrap();
        let page = std::fs::read_to_string(&file).unwrap();
        let _ = std::fs::remove_file(&file);
        assert!(page == crate::notices::PAGE && !app.status_err);
    }

    /// Open Preview in Browser shows a Typst file as its PDF, with the text as it is in the editor, and
    /// a note as HTML. A Typst file that doesn't compile opens nothing and says why.
    #[test]
    fn the_browser_gets_a_pdf_of_a_typst_file() {
        let dir = temp_folder("browser-pdf");
        std::fs::write(dir.join("part.typ"), "Part").unwrap();
        std::fs::write(dir.join("doc.typ"), "#broken").unwrap();
        let mut app = App::with_settings(Settings::default(), None);
        app.open_path(&dir.join("doc.typ"));
        // what the browser was asked to open
        let opened = |app: &mut App, text: &str| -> Option<String> {
            let ctx = Context::default();
            app.docs[0].text = text.into();
            app.run(&ctx, Cmd::ExternalPreview);
            let start = Instant::now();
            while app.typst_job.is_some() {
                assert!(start.elapsed().as_secs() < 60, "the PDF wasn't made");
                app.poll_typst(&ctx);
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            ctx.output(|o| o.commands.iter().find_map(|c| match c {
                egui::OutputCommand::OpenUrl(u) => Some(u.url.clone()),
                _ => None,
            }))
        };
        let pdf = std::env::temp_dir().join(format!("pyroxene-preview-{}.pdf", app.docs[0].id));
        let _ = std::fs::remove_file(&pdf);
        assert_eq!(opened(&mut app, "#let x = ("), None);
        assert!(matches!(&app.dialog, Some(Dialog::Info(_, m)) if m.contains("doc.typ")), "{}", app.status);
        assert!(app.status_err && !pdf.exists() && app.typst_opens.is_none());

        let url = opened(&mut app, "= Title\n#include \"part.typ\"").expect("the PDF was opened");
        assert!(url.starts_with("file:///") && url.ends_with(".pdf"), "{url}");
        assert!(std::fs::read(&pdf).unwrap().starts_with(b"%PDF"));
        assert!(!app.status_err && !dir.join("doc.pdf").exists());
        let _ = std::fs::remove_file(&pdf);

        app.docs[0].path = Some(dir.join("note.md"));
        let url = opened(&mut app, "# Title").expect("the page was opened");
        assert!(url.ends_with(".html"), "{url}");
        let _ = std::fs::remove_file(pdf.with_extension("html"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A template that won't compile is still imported, and says why in a dialog.
    #[test]
    fn a_template_that_wont_compile_says_so_at_import() {
        let dir = temp_folder("import-broken");
        let ctx = Context::default();
        let mut app = App::with_settings(Settings::default(), None);
        std::fs::write(dir.join("t.typ"), "#let doc(title: none, body) = { set page(); no-such-thing; body }\n").unwrap();
        app.import_typst_template(dir.clone());
        run_queue(&mut app, &ctx);
        assert!(dir.join("template.json").is_file(), "imported all the same");
        let start = std::time::Instant::now();
        while app.typst_job.is_some() {
            assert!(start.elapsed().as_secs() < 60, "the test compile didn't finish");
            app.poll_typst(&ctx);
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        assert!(app.status_err, "{}", app.status);
        assert!(matches!(&app.dialog, Some(Dialog::Info(t, m)) if t == "Import Typst Template" && m.contains("doesn't compile") && m.contains("no-such-thing")));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn imports_link_outside_templates_and_keep_packages_in_my_folder() {
        let dir = temp_folder("import-library");
        let ctx = Context::default();
        let s = Settings { folder: Some(dir.join("notes")), ..Default::default() };
        let mut app = App::with_settings(s, None);
        app.own_templates = Some(dir.join("own"));

        // a template elsewhere is linked where it is, once
        let outside = plain_template(&dir.join("repo").join("memo"));
        app.import_typst_template(outside.parent().unwrap().to_path_buf());
        app.import_typst_template(outside.parent().unwrap().to_path_buf());
        assert_eq!(app.s.typst_templates, std::slice::from_ref(&outside));
        // one in the project's templates folder needs no link
        let inside = plain_template(&dir.join("notes").join("templates").join("report"));
        app.import_typst_template(inside.parent().unwrap().to_path_buf());
        assert_eq!((app.s.typst_templates.len(), app.s.typst_template.as_ref()), (1, Some(&inside)));

        // a package in Typst's folders gets its template.json in my folder, not in Typst's cache
        let pkg = dir.join("cache").join("packages").join("preview").join("tidy").join("1.0.0");
        std::fs::create_dir_all(&pkg).unwrap();
        std::fs::write(pkg.join("typst.toml"), "[package]\nname = \"tidy\"\nversion = \"1.0.0\"\nentrypoint = \"lib.typ\"\n").unwrap();
        std::fs::write(pkg.join("lib.typ"), "#let tidy(title: none, body) = { set page(); body }\n").unwrap();
        app.import_typst_template(pkg.clone());
        run_queue(&mut app, &ctx);
        let mine = dir.join("own").join("tidy").join("template.json");
        assert!(mine.is_file() && !pkg.join("template.json").exists());
        assert!(on_disk(&mine).contains("\"package\": \"@preview/tidy:1.0.0\""));
        assert_eq!(app.s.typst_template, Some(mine.clone()));
        let names: Vec<String> = app.template_list().into_iter().map(|t| t.name).collect();
        assert_eq!(names, ["report", "tidy", "memo", "Pyroxene"]);
        // importing it again uses that template.json as it is
        std::fs::write(&mine, r#"{"file": "lib.typ", "package": "@preview/tidy:1.0.0", "entry": "tidy"}"#).unwrap();
        app.import_typst_template(pkg);
        assert!(app.queue.is_empty() && app.dialog.is_none());
        assert_eq!(on_disk(&mine), r#"{"file": "lib.typ", "package": "@preview/tidy:1.0.0", "entry": "tidy"}"#);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn export_to_typst_writes_next_to_the_note_and_compiles_in_the_background() {
        let dir = temp_folder("export-typst");
        std::fs::write(dir.join("plain.typ"), "#let plain(title: none, body) = { set document(title: title); body }
").unwrap();
        std::fs::write(dir.join("template.json"), r#"{"file": "plain.typ", "entry": "plain", "fields": ["title"]}"#).unwrap();
        let note = dir.join("note.md");
        std::fs::write(&note, "# Saved
").unwrap();
        let s = Settings { typst_template: Some(dir.join("template.json")), ..Default::default() };
        let mut app = App::with_settings(s, None);
        let ctx = Context::default();

        // an unsaved note has no folder to export to
        app.new_doc("# Unsaved
".into(), None);
        app.run(&ctx, Cmd::ExportTypst);
        assert!(app.status_err && app.typst_job.is_none());

        // the text in the editor is exported, saved or not
        open_and_edit(&mut app, &note, "# Edited

Not saved yet.
");
        app.run(&ctx, Cmd::ExportTypst);
        let typ = on_disk(&dir.join("note.typ"));
        assert!(typ.contains("title: \"Edited\"") && typ.ends_with("Not saved yet.
"), "{typ}");
        assert!(!app.status_err, "{}", app.status);
        let (_, rx) = app.typst_job.take().expect("typst compile runs on a thread");
        if let Ok(Ok(msg)) = rx.recv() {
            assert!(dir.join("note.pdf").is_file(), "{msg}");
        } // otherwise Typst isn't installed, and the rest of the export is still checked

        // a .typ written by hand is left alone
        std::fs::write(dir.join("note.typ"), "// mine
").unwrap();
        app.run(&ctx, Cmd::ExportTypst);
        assert!(app.status_err && app.typst_job.is_none());
        assert!(matches!(app.dialog, Some(Dialog::Info(..))));
        assert_eq!(on_disk(&dir.join("note.typ")), "// mine
");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Runs `update_spelling` until the checker thread's result for the current text is shown.
    fn wait_for_spelling(app: &mut App, ctx: &Context) {
        let start = Instant::now();
        loop {
            app.update_spelling(ctx);
            let i = app.active.unwrap();
            let key = hash_str(&app.docs[i].text, &app.speller.key_extra(Language::of(app.docs[i].path.as_deref())));
            if app.spell_cache.as_ref().is_some_and(|(k, _)| *k == key) {
                return;
            }
            assert!(start.elapsed().as_secs() < 60, "the spell checker never answered");
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
    }

    /// Saving a note as code (or the other way round) changes what's checked, though the text stays the
    /// same.
    #[test]
    fn a_new_file_name_checks_the_text_again() {
        let ctx = Context::default();
        let mut app = App::with_settings(Settings::default(), None);
        app.new_doc("# A cmment\nnmae = 1\n".into(), None);
        for (path, want) in [(None, 2), (Some("a.py"), 1), (Some("a.md"), 2), (Some("a.toml"), 1)] {
            app.docs[0].path = path.map(PathBuf::from);
            wait_for_spelling(&mut app, &ctx);
            assert_eq!(app.spell_cache.as_ref().unwrap().1.len(), want, "{path:?}: {:?}", app.spell_findings);
        }
    }

    /// The editor's whole spelling path, without a window: the checker thread's findings become
    /// underlines and right-click suggestions, Ignore hides a word for the session, and Add to
    /// dictionary saves it in the open folder's `.pyroxene/dictionary.txt`.
    #[test]
    fn spelling_underlines_suggests_ignores_and_adds_words() {
        let dir = temp_folder("spelling");
        let ctx = Context::default();
        let mut app = App::with_settings(Settings::default(), None);
        app.s.folder = Some(dir.clone());
        let text = "Ecoat lines need a sentance.";
        app.new_doc(text.into(), None);
        wait_for_spelling(&mut app, &ctx);
        let underlined = |app: &App| -> Vec<String> {
            let text = &app.docs[app.active.unwrap()].text;
            app.spell_cache.as_ref().unwrap().1.iter().map(|(r, _)| text[r.clone()].to_string()).collect()
        };
        assert_eq!(underlined(&app), ["Ecoat", "sentance"]);

        // right-click on "sentance": its suggestions
        let at = text.find("sentance").unwrap() + 2;
        app.prepare_finding_menu(at);
        let menu = app.finding_menu.clone().unwrap();
        assert!(menu.kind == crate::spell::Kind::Spelling && menu.text == "sentance");
        assert!(menu.suggestions.iter().any(|s| s == "sentence"), "{:?}", menu.suggestions);

        // Ignore hides it at once, without checking again
        app.run(&ctx, Cmd::IgnoreFinding(menu.rule.clone(), "sentance".into()));
        assert_eq!(underlined(&app), ["Ecoat"]);
        app.prepare_finding_menu(at);
        assert!(app.finding_menu.is_none());

        // Add to dictionary saves the word next to the notes, and it's accepted from then on
        app.run(&ctx, Cmd::AddWord("Ecoat".into()));
        wait_for_spelling(&mut app, &ctx);
        let saved = std::fs::read_to_string(dir.join(".pyroxene").join("dictionary.txt"));
        assert_eq!(underlined(&app), Vec::<String>::new());

        // a new session reads the word from the folder's file
        let mut again = App::with_settings(Settings::default(), None);
        again.s.folder = Some(dir.clone());
        again.new_doc("ecoat and a wrng word".into(), None);
        wait_for_spelling(&mut again, &ctx);
        let _ = std::fs::remove_dir_all(&dir);
        assert!(saved.unwrap().lines().any(|l| l == "Ecoat"));
        assert_eq!(underlined(&again), ["wrng"]);
    }

    /// Grammar findings come with their rule: turning the rule off from the menu removes them and
    /// is saved in the settings, and grammar can be turned off as a whole.
    #[test]
    fn grammar_findings_and_turning_rules_off() {
        use crate::spell::Kind;
        let ctx = Context::default();
        let mut app = App::with_settings(Settings::default(), None);
        let text = "Their is a plan, and this this is fine.";
        app.new_doc(text.into(), None);
        wait_for_spelling(&mut app, &ctx);
        let found = |app: &App| -> Vec<(String, Kind)> {
            let text = &app.docs[app.active.unwrap()].text;
            app.spell_cache.as_ref().unwrap().1.iter().map(|(r, k)| (text[r.clone()].to_string(), *k)).collect()
        };
        assert_eq!(found(&app), [("Their".to_string(), Kind::Grammar), ("this this".to_string(), Kind::Grammar)]);

        // the menu on "this this" offers the fix for the whole finding, and its rule
        app.prepare_finding_menu(text.find("this this").unwrap() + 6);
        let menu = app.finding_menu.clone().unwrap();
        assert_eq!((menu.rule.as_str(), menu.suggestions.clone()), ("RepeatedWords", vec!["this".to_string()]));

        app.run(&ctx, Cmd::RuleOff(menu.rule.clone()));
        assert!(app.s.rules_off.contains(&"RepeatedWords".to_string()));
        wait_for_spelling(&mut app, &ctx);
        assert_eq!(found(&app), [("Their".to_string(), Kind::Grammar)]);

        app.run(&ctx, Cmd::ToggleGrammar);
        wait_for_spelling(&mut app, &ctx);
        assert_eq!(found(&app), Vec::<(String, Kind)>::new());

        // and back on
        app.run(&ctx, Cmd::ToggleGrammar);
        app.run(&ctx, Cmd::RuleOn("RepeatedWords".into()));
        wait_for_spelling(&mut app, &ctx);
        assert_eq!(found(&app).len(), 2);
    }

    /// Ctrl+V with only a picture on the clipboard: egui tells of nothing but the key coming up.
    fn ctrl_v(w: &mut crate::app_ui::tests::Window) {
        w.frame(vec![Event::Key { key: Key::V, physical_key: None, pressed: false, repeat: false, modifiers: egui::Modifiers::COMMAND }]);
        w.frame(vec![]);
    }

    /// The text of the active document, with the name a pasted picture got as `NAME`.
    fn note_text(w: &crate::app_ui::tests::Window) -> String {
        let text = w.app.docs[w.app.active.unwrap()].text.clone();
        let Ok(files) = std::fs::read_dir(w.dir.join("assets")) else { return text };
        files.fold(text, |t, f| t.replace(&f.unwrap().file_name().to_string_lossy().replace(' ', "%20"), "NAME"))
    }

    #[test]
    fn a_pasted_picture_goes_into_the_note_at_the_cursor() {
        let mut w = crate::app_ui::tests::Window::with("paste", &["a.md", "b.toml"]);
        w.app.clipboard = || Ok(Some(Pasted::Picture(crate::images::tests::picture())));
        w.app.open_path(&w.dir.join("a.md"));
        w.frame(vec![]);
        let id = w.app.docs[0].editor_id();
        // the editor doesn't have the keyboard, so the paste is someone else's
        w.ctx.memory_mut(|m| m.surrender_focus(id));
        ctrl_v(&mut w);
        assert_eq!(note_text(&w), "text\n");

        w.ctx.memory_mut(|m| m.request_focus(id));
        crate::app::set_sel(&w.ctx, id, (2, 2));
        w.frame(vec![]);
        ctrl_v(&mut w);
        assert_eq!(note_text(&w), "te![](assets/NAME)xt\n");
        assert!(w.app.docs[0].dirty);
        // typing goes on after it
        w.typed("!");
        assert_eq!(note_text(&w), "te![](assets/NAME)!xt\n");

        // not behind a dialog, nor into a file that isn't a note
        w.app.dialog = Some(Dialog::About);
        ctrl_v(&mut w);
        w.app.dialog = None;
        w.frame(vec![]);
        w.app.open_path(&w.dir.join("b.toml"));
        w.app.focus_editor = true;
        w.frame(vec![]);
        ctrl_v(&mut w);
        w.app.run(&w.ctx.clone(), Cmd::PasteImage);
        assert_eq!(note_text(&w), "text\n");
        assert_eq!(w.app.docs[0].text.matches("![](").count(), 1);
        assert_eq!(std::fs::read_dir(w.dir.join("assets")).unwrap().count(), 1);

        // a note that isn't a file yet has no folder for it
        w.app.new_doc("new".into(), None);
        w.app.focus_editor = true;
        w.frame(vec![]);
        ctrl_v(&mut w);
        assert_eq!(note_text(&w), "new");
        assert!(w.app.status.starts_with("Save the note first"), "{}", w.app.status);
        let _ = std::fs::remove_dir_all(&w.dir);
    }

    /// File managers may give a copied file's path as text too. The image goes in, not the path.
    #[test]
    fn a_copied_image_file_is_pasted_as_an_image() {
        fn photo() -> PathBuf {
            std::env::temp_dir().join(format!("pyroxene-window-paste-file-{}", std::process::id())).join("photos").join("Oven 1.png")
        }
        let mut w = crate::app_ui::tests::Window::with("paste-file", &["a.md", "photos/Oven 1.png"]);
        w.app.open_path(&w.dir.join("a.md"));
        w.app.focus_editor = true;
        w.frame(vec![]);
        w.frame(vec![]);
        let id = w.app.docs[0].editor_id();
        crate::app::set_sel(&w.ctx, id, (4, 4));
        w.frame(vec![]);
        let path = photo().display().to_string();
        // only text, however much it looks like a file
        w.frame(vec![Event::Paste(path.clone())]);
        assert_eq!(note_text(&w), format!("text{path}\n"));

        w.app.docs[0].text = "text\n".into();
        crate::app::set_sel(&w.ctx, id, (4, 4));
        w.app.clipboard = || Ok(Some(Pasted::Files(vec![photo()])));
        w.frame(vec![Event::Paste(path)]);
        assert_eq!(note_text(&w), "text![](photos/Oven%201.png)\n");
        let _ = std::fs::remove_dir_all(&w.dir);
    }

    #[test]
    fn dropped_images_go_into_the_note_and_other_files_open() {
        let mut w = crate::app_ui::tests::Window::with("drop", &["a.md", "b.md", "p.png", "q.svg"]);
        w.app.open_path(&w.dir.join("a.md"));
        w.frame(vec![]);
        let files = |names: &[&str]| -> Vec<PathBuf> { names.iter().map(|n| w.dir.join(n)).collect() };
        let (images, both) = (files(&["p.png", "q.svg"]), files(&["b.md"]));
        w.app.drop_files(images);
        w.frame(vec![]);
        assert!(w.app.docs[0].text.contains("![](p.png)\n\n![](q.svg)"), "{}", w.app.docs[0].text);
        w.app.drop_files(both);
        assert_eq!(w.app.docs.len(), 2);
        let _ = std::fs::remove_dir_all(&w.dir);
    }
}
