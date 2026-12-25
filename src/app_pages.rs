//! The preview pane's pages: a document as it will print (FEATURES.md 2d). A `.typ` file always
//! shows its pages; a Markdown note shows them in its template when its tab's switch is on.
//!
//! The compile runs on `publish::live`'s thread. This side asks for it when the text or the pane's
//! size changes, turns the answers into textures and draws them. When a compile fails, the last
//! pages that worked stay, under a strip with the errors.

use crate::app::*;
use crate::folder;
use crate::publish::live::{Done, Job, Live};
use crate::publish::world::Problem;
use crate::publish::{self, export::Template};
use egui::{Align, Color32, Context, CursorIcon, Layout, Rect, RichText, Sense, Ui, Vec2};
use std::collections::HashSet;
use std::path::{Path, PathBuf};

/// Space around the pages and between them, in points of the screen.
const PAGE_MARGIN: f32 = 16.0;
/// How far the pictures' scale may drift from the one wanted before they're rendered again.
const SCALE_SLACK: f32 = 0.05;
/// The width assumed before the first compile says how wide the pages are: A4, in points.
const FIRST_GUESS_WIDTH: f32 = 595.0;
/// At most this many errors are listed; the rest are counted.
const MAX_ERRORS: usize = 6;

/// The preview's compiling thread, started the first time a Typst file is previewed, and what the
/// pane shows.
#[derive(Default)]
pub(crate) struct Pages {
    pub(crate) live: Option<Live>,
    pub(crate) view: Option<PagesView>,
    /// The last request's id. Ids never repeat, so an answer can't be taken for a later request's.
    jobs: u64,
    /// The tabs that have a world on the thread, so it can drop them once the tab closes.
    docs: HashSet<u64>,
}

/// A page as the pane shows it.
pub(crate) struct ShownPage {
    /// In points.
    pub(crate) size: Vec2,
    pub(crate) key: u128,
    pub(crate) tex: egui::TextureHandle,
}

/// What the pane shows for one tab. Switching tabs starts a new one.
pub(crate) struct PagesView {
    pub(crate) doc: u64,
    /// What the newest request asked for: a hash of the text and of what picks the paths and the
    /// template, and the scale.
    asked: Option<(u64, f32)>,
    /// The note names no template, and none is chosen for every export.
    pub(crate) no_template: bool,
    /// The main file as Typst names it in its problems, when clicking one should go to its line:
    /// only for a `.typ` file, whose lines are the editor's.
    main_name: Option<String>,
    /// The newest request's id. Only its answer is used: the textures then match its `shown`.
    request: u64,
    pub(crate) waiting: bool,
    pub(crate) pages: Vec<ShownPage>,
    pub(crate) errors: Vec<Problem>,
    pub(crate) warnings: Vec<Problem>,
    /// The last compile stopped at a package that a download could bring.
    pub(crate) wants_download: bool,
    /// Download was clicked, and the next request hasn't gone out yet.
    download: bool,
    /// The newest request, or one it replaced, is downloading packages.
    pub(crate) downloading: bool,
}

/// The folder Typst reads from for a `.typ` file, and the file itself, both as real paths. The
/// folder is the one open in the sidebar when the file is inside it, so `#import
/// "../template/..."` works; otherwise it's the file's own folder, as the `typst` program does.
pub(crate) fn typ_paths(file: &Path, folder: Option<&Path>) -> Result<(PathBuf, PathBuf), String> {
    let main = file.canonicalize().map_err(|e| format!("Can't read {}: {e}", file.display()))?;
    let own = main.parent().map(Path::to_path_buf).ok_or_else(|| format!("{} has no folder", file.display()))?;
    let root = folder.and_then(|f| f.canonicalize().ok()).filter(|f| main.starts_with(f)).unwrap_or(own);
    Ok((root, main))
}

/// Whether a tab has the "Markdown | Pages" switch: a Markdown note, saved or not. A `.typ` file
/// always shows its pages, and other files have no preview.
pub(crate) fn has_pages_switch(d: &Doc) -> bool {
    d.path.as_deref().is_none_or(folder::is_markdown)
}

/// Whether a tab has a preview at all: notes and Typst files do. Any other file is code or plain
/// text, and Markdown's rules would turn its `#` comments into headings.
pub(crate) fn has_preview(d: &Doc) -> bool {
    has_pages_switch(d) || shows_pages(d)
}

/// Whether the preview shows a tab's pages.
pub(crate) fn shows_pages(d: &Doc) -> bool {
    d.path.as_deref().is_some_and(folder::is_typst) || (d.pages && has_pages_switch(d))
}

/// What a compile is given.
struct Prepared {
    root: PathBuf,
    main: PathBuf,
    fonts: Option<PathBuf>,
    text: String,
    main_name: Option<String>,
}

/// Why there's nothing to compile.
enum Stop {
    NoTemplate,
    Problem(String),
}

/// Points to screen points: the widest page fills the pane's width, times the preview zoom.
fn fit(pane_width: f32, widest: f32, zoom: u32) -> f32 {
    (pane_width - 2.0 * PAGE_MARGIN).max(50.0) / widest.max(1.0) * zoom as f32 / 100.0
}

/// The main file as Typst names it in its problems (`/notes/paper.typ`).
fn typst_name(root: &Path, main: &Path) -> Option<String> {
    let rel = main.strip_prefix(root).ok()?;
    Some(rel.components().fold(String::new(), |s, c| format!("{s}/{}", c.as_os_str().to_string_lossy())))
}

impl App {
    /// The pages in the preview pane, for a tab that `shows_pages`.
    pub(crate) fn pages_pane(&mut self, ui: &mut Ui, i: usize) {
        self.sync_preview = None;
        let c = self.chrome();
        let d = &self.docs[i];
        let doc = d.id;
        let bg = c.sidebar_strip;
        if d.path.is_none() {
            // the Typst needs the note's folder for its relative paths
            egui::Frame::new().fill(bg).show(ui, |ui| {
                ui.set_min_size(ui.available_size());
                message(ui, "Save the note to see its pages", c.text_dim);
            });
            return;
        }
        let s = &self.s;
        let what = format!("{:?}|{:?}|{:?}|{:?}", d.path, s.folder, s.typst_template, s.typst_templates);
        let text_key = hash_str(&d.text, &what);
        if self.pages.view.as_ref().is_none_or(|v| v.doc != doc) {
            self.pages.view = Some(PagesView {
                doc,
                asked: None,
                no_template: false,
                main_name: None,
                request: 0,
                waiting: false,
                pages: Vec::new(),
                errors: Vec::new(),
                warnings: Vec::new(),
                wants_download: false,
                download: false,
                downloading: false,
            });
        }

        egui::Frame::new().fill(bg).show(ui, |ui| {
            ui.set_min_size(ui.available_size());
            let v = self.pages.view.as_ref().expect("made above");

            // ask for a compile when the text or the wanted scale has changed
            let widest = v.pages.iter().map(|p| p.size.x).fold(0.0, f32::max);
            let widest = if widest > 0.0 { widest } else { FIRST_GUESS_WIDTH };
            let fit = fit(ui.available_width(), widest, self.s.preview_zoom);
            let scale = (fit * ui.ctx().pixels_per_point()).clamp(0.1, 8.0);
            let want_scale = v.asked.is_none_or(|(_, s)| (scale / s - 1.0).abs() > SCALE_SLACK);
            let want_text = v.asked.is_none_or(|(k, _)| k != text_key);
            if want_text && v.asked.is_some() {
                // as the Markdown preview does, wait for a pause in typing
                let wait = crate::app_cmd::PREVIEW_REFRESH_MS;
                let since = self.last_edit.elapsed().as_millis();
                if since < wait {
                    ui.ctx().request_repaint_after(std::time::Duration::from_millis((wait - since) as u64 + 5));
                } else {
                    self.ask_for_pages(ui.ctx(), i, text_key, scale);
                }
            } else if want_text || want_scale {
                self.ask_for_pages(ui.ctx(), i, text_key, scale);
            }

            if self.pages.view.as_ref().is_some_and(|v| v.no_template) {
                message(ui, "The Typst template chosen for exports isn't there any more. Choose another to see the note's pages.", c.text_dim);
                ui.vertical_centered(|ui| {
                    if ui.button("Choose a template").clicked() {
                        self.queue.push(Cmd::ChooseTypstTemplate);
                    }
                });
                return;
            }
            let v = self.pages.view.as_ref().expect("made above");
            if !v.errors.is_empty() {
                if let Some(line) = error_strip(ui, &v.errors, v.main_name.as_deref(), c.error_red, c.text) {
                    self.queue.push(Cmd::GotoLineNumber(line));
                }
                ui.add_space(4.0);
                if v.downloading {
                    ui.horizontal(|ui| {
                        ui.add_space(10.0);
                        ui.label(RichText::new("Downloading…").size(13.5).color(c.text_dim));
                    });
                } else if v.wants_download {
                    ui.horizontal(|ui| {
                        ui.add_space(10.0);
                        let tip = "Gets the packages this document needs from packages.typst.org, and keeps them for next time";
                        if ui.button("Download").on_hover_text(tip).clicked() {
                            self.queue.push(Cmd::DownloadPackages(doc));
                        }
                    });
                }
            }
            let v = self.pages.view.as_ref().expect("made above");
            if v.pages.is_empty() {
                if v.waiting {
                    message(ui, "Compiling…", c.text_dim);
                }
                return;
            }
            let shadow = Color32::from_black_alpha(if c.dark { 110 } else { 60 });
            egui::ScrollArea::both().id_salt(("pages_scroll", doc)).auto_shrink([false, false]).show(ui, |ui| {
                let content_w = (widest * fit + 2.0 * PAGE_MARGIN).max(ui.available_width());
                ui.set_min_width(content_w);
                ui.add_space(PAGE_MARGIN);
                for p in &v.pages {
                    let size = p.size * fit;
                    let (row, _) = ui.allocate_exact_size(Vec2::new(content_w, size.y), Sense::hover());
                    let rect = Rect::from_center_size(row.center(), size);
                    if ui.is_rect_visible(rect) {
                        ui.painter().rect_filled(rect.translate(Vec2::splat(2.0)), 1.0, shadow);
                        ui.painter().image(p.tex.id(), rect, Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), Color32::WHITE);
                    }
                    ui.add_space(PAGE_MARGIN);
                }
            });
        });
    }

    /// What to compile for a tab: a `.typ` file as it is in the editor, or a note as Typst in its
    /// template, without its supporting notes.
    fn prepare(&self, i: usize) -> Result<Prepared, Stop> {
        let d = &self.docs[i];
        let path = d.path.as_deref().ok_or_else(|| Stop::Problem("Save the note to see its pages".into()))?;
        if folder::is_typst(path) {
            let (root, main) = typ_paths(path, self.s.folder.as_deref()).map_err(Stop::Problem)?;
            let main_name = typst_name(&root, &main);
            return Ok(Prepared { root, main, fonts: None, text: d.text.clone(), main_name });
        }
        let json = match self.note_template(&d.text) {
            NoteTemplate::Found(p) => p,
            NoteTemplate::ChosenIsGone => return Err(Stop::NoTemplate),
            NoteTemplate::Problem(e) => return Err(Stop::Problem(e)),
        };
        let note = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
        let out = Template::open(json.as_deref()).and_then(|t| publish::export::preview_output(&note, &d.text, &t)).map_err(Stop::Problem)?;
        Ok(Prepared { root: out.plan.root.clone(), main: out.plan.main_path(), fonts: out.plan.fonts, text: out.typ, main_name: None })
    }

    fn ask_for_pages(&mut self, ctx: &Context, i: usize, text_key: u64, scale: f32) {
        let prepared = self.prepare(i);
        let doc = self.docs[i].id;
        self.pages.jobs += 1;
        let live = self.pages.live.get_or_insert_with(|| {
            let ctx = ctx.clone();
            Live::start(move || ctx.request_repaint())
        });
        let v = self.pages.view.as_mut().expect("asked from the pane");
        // an answer to an earlier request no longer counts
        v.request = self.pages.jobs;
        v.asked = Some((text_key, scale));
        v.no_template = false;
        v.waiting = false;
        let download = std::mem::take(&mut v.download);
        match prepared {
            Ok(p) => {
                live.compile(Job {
                    id: self.pages.jobs,
                    doc,
                    root: p.root,
                    main: p.main,
                    fonts: p.fonts,
                    text: p.text,
                    scale,
                    shown: v.pages.iter().map(|p| p.key).collect(),
                    download: self.packages.clone().filter(|_| download),
                });
                self.pages.docs.insert(doc);
                v.main_name = p.main_name;
                v.waiting = true;
                v.downloading |= download;
            }
            Err(Stop::NoTemplate) => v.no_template = true,
            // like a failed compile: the last pages stay, under the problem
            Err(Stop::Problem(message)) => {
                v.errors = vec![Problem { message, file: None, line: None, hints: Vec::new() }];
                (v.wants_download, v.downloading) = (false, false);
            }
        }
    }

    /// Compiles the document's pages again, this time downloading the packages it needs.
    pub(crate) fn download_packages(&mut self, doc: u64) {
        if let Some(v) = self.pages.view.as_mut().filter(|v| v.doc == doc) {
            v.download = true;
            v.asked = None;
        }
    }

    /// Takes the compiling thread's answers, once a frame, and lets go of closed tabs' worlds.
    pub(crate) fn poll_pages(&mut self, ctx: &Context) {
        let Some(live) = &self.pages.live else { return };
        let open: HashSet<u64> = self.docs.iter().map(|d| d.id).collect();
        self.pages.docs.retain(|d| {
            let keep = open.contains(d);
            if !keep {
                live.forget(*d);
            }
            keep
        });
        let answers: Vec<Done> = std::iter::from_fn(|| live.try_recv()).collect();
        for done in answers {
            self.take_pages(ctx, done);
        }
    }

    fn take_pages(&mut self, ctx: &Context, done: Done) {
        let Some(v) = self.pages.view.as_mut().filter(|v| v.doc == done.doc && v.request == done.id) else { return };
        v.waiting = false;
        v.downloading = false;
        v.wants_download = done.wants_download;
        let outs = match done.result {
            Ok(outs) => outs,
            Err(problems) => {
                // keep the last pages that worked
                v.errors = problems;
                v.warnings.clear();
                return;
            }
        };
        let old = std::mem::take(&mut v.pages);
        let mut pages = Vec::with_capacity(outs.len());
        for o in outs {
            let tex = match o.image {
                Some(img) => {
                    let image = egui::ColorImage::from_rgba_premultiplied([img.width, img.height], &img.rgba);
                    ctx.load_texture(format!("page-{:x}", o.key), image, egui::TextureOptions::LINEAR)
                }
                None => match old.iter().find(|p| p.key == o.key) {
                    Some(p) => p.tex.clone(),
                    None => {
                        // shouldn't happen: the answer counted on a picture the pane doesn't have
                        v.pages = old;
                        v.asked = None;
                        return;
                    }
                },
            };
            pages.push(ShownPage { size: Vec2::new(o.size.0, o.size.1), key: o.key, tex });
        }
        v.pages = pages;
        v.errors.clear();
        v.warnings = done.warnings;
    }

    /// The warnings of the pages the active tab shows, for the status bar.
    pub(crate) fn page_warnings(&self) -> &[Problem] {
        let active = self.active.and_then(|i| self.docs.get(i)).filter(|d| shows_pages(d)).map(|d| d.id);
        match &self.pages.view {
            Some(v) if Some(v.doc) == active => &v.warnings,
            _ => &[],
        }
    }

    /// The "Markdown | Pages" switch at the top of a note's preview.
    pub(crate) fn pages_switch(&mut self, ui: &mut Ui, i: usize) {
        let c = self.chrome();
        let on = self.docs[i].pages;
        // on the background of what's below it, so the switch doesn't sit on a band of its own
        // and in that background's colours: the preview theme's, or the dark pages backdrop's
        let pt = crate::theme::preview_theme(&self.s.preview_theme);
        let (bg, text, dim, edge, dark) = if on { (c.sidebar_strip, c.text, c.text_dim, c.island_border, c.dark) } else { (pt.bg, pt.text, pt.quote_text, pt.border, pt.dark) };
        let x = crate::theme::chrome_extra(dark);
        egui::Frame::new().fill(bg).inner_margin(egui::Margin { left: 8, right: 8, top: 6, bottom: 2 }).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.allocate_ui_with_layout(egui::vec2(ui.available_width(), 28.0), Layout::right_to_left(Align::Center), |ui| {
                // a segmented control: two halves in one rounded outline, the chosen one filled
                egui::Frame::new().stroke(egui::Stroke::new(1.0_f32, edge)).corner_radius(7).inner_margin(2).show(ui, |ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    let seg = |ui: &mut Ui, label: &str, chosen: bool| {
                        let galley = ui.fonts_mut(|f| f.layout_no_wrap(label.to_string(), egui::FontId::proportional(12.5), text));
                        let (r, resp) = ui.allocate_exact_size(egui::vec2(galley.size().x + 18.0, 22.0), egui::Sense::click());
                        if chosen {
                            ui.painter().rect_filled(r, 5.0, x.focus.gamma_multiply(0.45));
                        } else if resp.hovered() {
                            ui.painter().rect_filled(r, 5.0, x.hover);
                        }
                        let col = if chosen || resp.hovered() { text } else { dim };
                        ui.painter().galley(egui::pos2(r.left() + 9.0, r.center().y - galley.size().y / 2.0), galley, col);
                        resp
                    };
                    let pages = seg(ui, "Pages", on).on_hover_text("The note as it will print, in its Typst template");
                    let markdown = seg(ui, "Markdown", !on);
                    if (pages.clicked() && !on) || (markdown.clicked() && on) {
                        self.queue.push(Cmd::TogglePages);
                    }
                });
            });
        });
    }
}

fn message(ui: &mut Ui, text: &str, color: Color32) {
    ui.add_space(40.0);
    ui.vertical_centered(|ui| ui.label(RichText::new(text).size(15.0).color(color)));
}

/// Lists the errors above the pages. Returns the line to go to when an error in the main file was
/// clicked.
fn error_strip(ui: &mut Ui, errors: &[Problem], main_name: Option<&str>, red: Color32, text: Color32) -> Option<usize> {
    let mut go = None;
    egui::Frame::new().fill(red.gamma_multiply(0.18)).inner_margin(egui::Margin::symmetric(10, 8)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        for p in errors.iter().take(MAX_ERRORS) {
            let line = p.line.filter(|_| p.file.is_some() && p.file.as_deref() == main_name);
            let resp = ui.add(egui::Label::new(RichText::new(p.to_string()).size(13.5).color(text)).sense(Sense::click()));
            if let Some(n) = line {
                if resp.on_hover_cursor(CursorIcon::PointingHand).on_hover_text("Go to this line").clicked() {
                    go = Some(n);
                }
            }
        }
        if errors.len() > MAX_ERRORS {
            ui.label(RichText::new(format!("and {} more", errors.len() - MAX_ERRORS)).size(13.0).color(text));
        }
    });
    go
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::publish::export::tests::temp_folder;
    use crate::settings::Settings;
    use egui::RawInput;

    #[test]
    fn a_typ_file_reads_from_the_sidebar_folder_when_inside_it() {
        let dir = temp_folder("pages-root").canonicalize().unwrap();
        std::fs::create_dir_all(dir.join("notes")).unwrap();
        let file = dir.join("notes").join("paper.typ");
        std::fs::write(&file, "").unwrap();
        assert_eq!(typ_paths(&file, Some(&dir)).unwrap(), (dir.clone(), file.clone()));
        // no folder open, or a folder that doesn't hold the file: the file's own folder
        assert_eq!(typ_paths(&file, None).unwrap().0, dir.join("notes"));
        let other = temp_folder("pages-root-other").canonicalize().unwrap();
        assert_eq!(typ_paths(&file, Some(&other)).unwrap().0, dir.join("notes"));
        assert_eq!(typst_name(&dir, &file).as_deref(), Some("/notes/paper.typ"));
        assert!(typ_paths(&dir.join("gone.typ"), None).unwrap_err().contains("gone.typ"));
        let _ = std::fs::remove_dir_all(dir);
        let _ = std::fs::remove_dir_all(other);
    }

    #[test]
    fn the_widest_page_fills_the_pane() {
        assert_eq!(fit(2.0 * PAGE_MARGIN + 500.0, 500.0, 100), 1.0);
        assert_eq!(fit(2.0 * PAGE_MARGIN + 500.0, 250.0, 100), 2.0);
        assert_eq!(fit(2.0 * PAGE_MARGIN + 500.0, 500.0, 150), 1.5);
    }

    /// A `.typ` tab with the preview pane open, in a new folder.
    fn typ_app(name: &str, text: &str) -> (App, Context, PathBuf) {
        let dir = temp_folder(name).canonicalize().unwrap();
        let file = dir.join("doc.typ");
        std::fs::write(&file, text).unwrap();
        let mut app = App::with_settings(Settings { show_preview: true, ..Settings::default() }, None);
        let ctx = Context::default();
        crate::setup_fonts(&ctx);
        app.open_path(&file);
        (app, ctx, dir)
    }

    /// One frame of the main loop's part for the preview: the answers, the queued commands, then
    /// the pane for the active tab, in a 1200 x 800 window.
    fn frame(app: &mut App, ctx: &Context) {
        let input = RawInput { screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(1200.0, 800.0))), ..Default::default() };
        let _ = ctx.run_ui(input, |ui| {
            app.poll_pages(ui.ctx());
            app.drain(ui.ctx());
            if let Some(i) = app.active {
                egui::CentralPanel::default().frame(egui::Frame::NONE).show_inside(ui, |ui| app.preview(ui, i));
            }
        });
    }

    /// Draws frames until `done` holds, or panics after a minute.
    fn until(app: &mut App, ctx: &Context, what: &str, done: impl Fn(&App) -> bool) {
        let start = std::time::Instant::now();
        while !done(app) {
            assert!(start.elapsed().as_secs() < 60, "timed out waiting for {what}");
            frame(app, ctx);
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
    }

    fn view(app: &App) -> &PagesView {
        app.pages.view.as_ref().expect("the pane is showing pages")
    }

    #[test]
    fn a_typ_file_shows_its_pages_and_keeps_them_through_an_error() {
        let (mut app, ctx, dir) = typ_app("pages-pane", "One\n#pagebreak()\nTwo");
        until(&mut app, &ctx, "two pages", |a| a.pages.view.as_ref().is_some_and(|v| v.pages.len() == 2));
        assert!(view(&app).errors.is_empty());

        // a broken edit keeps the pages, and lists the error with its line
        app.docs[0].text = "One\n#pagebreak()\n#let x = (".into();
        app.last_edit -= std::time::Duration::from_secs(1);
        until(&mut app, &ctx, "the error", |a| !view(a).errors.is_empty());
        assert_eq!(view(&app).pages.len(), 2, "the last good pages stay");
        assert_eq!(view(&app).errors[0].line, Some(3));
        assert_eq!(view(&app).errors[0].file.as_deref(), Some("/doc.typ"));

        // fixing it brings new pages, and the error goes
        app.docs[0].text = "Only one page".into();
        app.last_edit -= std::time::Duration::from_secs(1);
        until(&mut app, &ctx, "one page", |a| view(a).pages.len() == 1);
        assert!(view(&app).errors.is_empty());
        let _ = std::fs::remove_dir_all(dir);
    }

    /// A missing package waits for a click on Download. That one click also gets the packages it needs
    /// itself, and offline it says so and can be tried again.
    #[test]
    fn a_click_downloads_the_packages_a_document_needs() {
        use crate::publish::packages::tests::{server, Shelf};
        use std::sync::atomic::Ordering;
        let (mut app, ctx, dir) = typ_app("pages-packages", "#import \"@preview/pyx-outer:0.1.0\": two\n#two");
        let shelf = std::sync::Arc::new(Shelf::default());
        shelf.package("pyx-outer", "#import \"@preview/pyx-inner:0.1.0\": next\n#let two = [One #next Two]");
        shelf.package("pyx-inner", "#let next = pagebreak()");
        shelf.offline.store(true, Ordering::SeqCst);
        app.packages = Some(server(&shelf, &dir.join("cache")));

        until(&mut app, &ctx, "the missing package", |a| a.pages.view.as_ref().is_some_and(|v| v.wants_download));
        assert_eq!(view(&app).errors[0].message, "@preview/pyx-outer:0.1.0 isn't on this computer.");
        assert_eq!(view(&app).errors[0].line, Some(1));
        assert_eq!(shelf.asked.load(Ordering::SeqCst), 0, "nothing is downloaded without a click");

        let doc = app.docs[0].id;
        app.queue.push(Cmd::DownloadPackages(doc));
        until(&mut app, &ctx, "the download to start", |a| view(a).downloading);
        until(&mut app, &ctx, "the download to fail", |a| !view(a).downloading);
        assert!(view(&app).errors[0].message.contains("Check that you're online"), "{:?}", view(&app).errors);
        assert!(view(&app).wants_download, "it can be tried again");

        shelf.offline.store(false, Ordering::SeqCst);
        app.queue.push(Cmd::DownloadPackages(doc));
        until(&mut app, &ctx, "two pages", |a| view(a).pages.len() == 2);
        assert!(view(&app).errors.is_empty() && !view(&app).wants_download);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn warnings_are_kept_for_the_status_bar() {
        let (mut app, ctx, dir) = typ_app("pages-warnings", "#set text(font: \"No Such Font Pyroxene\")\nText");
        until(&mut app, &ctx, "the pages", |a| a.pages.view.as_ref().is_some_and(|v| !v.pages.is_empty()));
        assert_eq!(app.page_warnings().len(), 1, "{:?}", app.page_warnings());
        let _ = std::fs::remove_dir_all(dir);
    }

    /// A Markdown tab keeps the Markdown preview: no compile is asked for.
    #[test]
    fn a_markdown_file_keeps_the_markdown_preview() {
        let dir = temp_folder("pages-md").canonicalize().unwrap();
        let file = dir.join("note.md");
        std::fs::write(&file, "# Note").unwrap();
        let mut app = App::with_settings(Settings { show_preview: true, ..Settings::default() }, None);
        let ctx = Context::default();
        crate::setup_fonts(&ctx);
        app.open_path(&file);
        frame(&mut app, &ctx);
        frame(&mut app, &ctx);
        assert!(app.pages.live.is_none() && app.pages.view.is_none());
        assert!(app.pv_cache.is_some(), "the Markdown preview was drawn");
        let _ = std::fs::remove_dir_all(dir);
    }

    /// A note in a new folder, its tab active with the pages switch on. With `template`, the
    /// `report` template sits next to it and is the one chosen for every export.
    fn note_app(name: &str, text: &str, template: bool) -> (App, Context, PathBuf) {
        let dir = temp_folder(name).canonicalize().unwrap();
        let mut s = Settings { show_preview: true, ..Settings::default() };
        if template {
            crate::publish::export::tests::copy_template("report", &dir.join("template"));
            s.typst_template = Some(dir.join("template").join("template.json"));
        }
        let note = dir.join("note.md");
        std::fs::write(&note, text).unwrap();
        let mut app = App::with_settings(s, None);
        let ctx = Context::default();
        crate::setup_fonts(&ctx);
        app.open_path(&note);
        app.queue.push(Cmd::TogglePages);
        (app, ctx, dir)
    }

    const NOTE: &str = "---\ntitle: Switch test\n---\n\nA paragraph.\n\n## Part\n\nMore text.\n";

    #[test]
    fn a_note_shows_its_pages_in_its_template() {
        let (mut app, ctx, dir) = note_app("pages-note", NOTE, true);
        until(&mut app, &ctx, "the note's pages", |a| a.pages.view.as_ref().is_some_and(|v| !v.pages.is_empty() || !v.errors.is_empty()));
        assert!(view(&app).errors.is_empty(), "{:?}", view(&app).errors);
        assert!(view(&app).main_name.is_none(), "errors in the generated Typst don't go to a line of the note");
        assert!(!dir.join("note.typ").exists(), "the preview writes nothing");

        // switching back gives the Markdown preview again
        app.queue.push(Cmd::TogglePages);
        app.pv_cache = None;
        frame(&mut app, &ctx);
        frame(&mut app, &ctx);
        assert!(!app.docs[0].pages);
        assert!(app.pv_cache.is_some(), "the Markdown preview was drawn");
        let _ = std::fs::remove_dir_all(dir);
    }

    /// The export attaches the supporting notes' PDF, which the preview leaves out: it may not
    /// exist yet, and would stop the compile.
    #[test]
    fn a_note_with_supporting_notes_previews_alone() {
        let text = format!("---\ntitle: Main\n{}:\n  - other.md\n---\n\nMain text.\n", crate::publish::supporting::KEY);
        let (mut app, ctx, dir) = note_app("pages-supporting", &text, true);
        std::fs::write(dir.join("other.md"), "# Other\n\nSupporting text.\n").unwrap();
        until(&mut app, &ctx, "the note's pages", |a| a.pages.view.as_ref().is_some_and(|v| !v.pages.is_empty() || !v.errors.is_empty()));
        assert!(view(&app).errors.is_empty(), "{:?}", view(&app).errors);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_note_shows_its_pages_in_the_built_in_template() {
        let (mut app, ctx, dir) = note_app("pages-built-in", NOTE, false);
        until(&mut app, &ctx, "the note's pages", |a| a.pages.view.as_ref().is_some_and(|v| !v.pages.is_empty() || !v.errors.is_empty()));
        assert!(!view(&app).no_template && view(&app).errors.is_empty(), "{:?}", view(&app).errors);
        assert_eq!(view(&app).pages.len(), 1, "a note has no cover");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_note_whose_template_has_gone_offers_to_choose_one() {
        let (mut app, ctx, dir) = note_app("pages-no-template", NOTE, false);
        app.s.typst_template = Some(dir.join("gone").join("template.json"));
        frame(&mut app, &ctx);
        frame(&mut app, &ctx);
        assert!(view(&app).no_template);
        assert!(app.pages.docs.is_empty(), "nothing was compiled");
        // a template named in the front matter that can't be found is listed as a problem
        app.docs[0].text = "---\ntemplate: no-such-template\n---\n\nText".into();
        app.last_edit -= std::time::Duration::from_secs(1);
        frame(&mut app, &ctx);
        assert!(!view(&app).no_template);
        assert!(view(&app).errors[0].message.contains("no-such-template"), "{:?}", view(&app).errors);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn an_unsaved_note_asks_to_be_saved() {
        let mut app = App::with_settings(Settings { show_preview: true, ..Settings::default() }, None);
        let ctx = Context::default();
        crate::setup_fonts(&ctx);
        app.new_doc(NOTE.into(), None);
        app.queue.push(Cmd::TogglePages);
        frame(&mut app, &ctx);
        frame(&mut app, &ctx);
        assert!(app.docs[0].pages, "an unsaved note has the switch");
        assert!(app.pages.live.is_none() && app.pages.view.is_none(), "nothing to compile without the note's folder");
    }

    /// The switch belongs to the tab: another note keeps the Markdown preview, and a `.typ` file or
    /// a text file has no switch.
    #[test]
    fn the_switch_is_per_tab() {
        let (mut app, ctx, dir) = note_app("pages-per-tab", NOTE, false);
        frame(&mut app, &ctx);
        assert!(app.docs[0].pages);
        for name in ["second.md", "doc.typ", "list.txt"] {
            std::fs::write(dir.join(name), "Text").unwrap();
            app.open_path(&dir.join(name));
            app.queue.push(Cmd::TogglePages);
            frame(&mut app, &ctx);
        }
        let pages: Vec<bool> = app.docs.iter().map(|d| d.pages).collect();
        assert_eq!(pages, [true, true, false, false], "only notes switch");
        let shows: Vec<bool> = app.docs.iter().map(shows_pages).collect();
        assert_eq!(shows, [true, true, true, false]);
        // turning it off on one tab leaves the other on
        app.queue.push(Cmd::ActivateDoc(app.docs[1].id));
        app.queue.push(Cmd::TogglePages);
        frame(&mut app, &ctx);
        assert!(app.docs[0].pages && !app.docs[1].pages);
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Turning the pages on shows the preview pane, where they are.
    #[test]
    fn turning_the_pages_on_shows_the_preview() {
        let mut app = App::with_settings(Settings { show_preview: false, ..Settings::default() }, None);
        let ctx = Context::default();
        app.new_doc(NOTE.into(), None);
        app.run(&ctx, Cmd::TogglePages);
        assert!(app.s.show_preview && app.docs[0].pages);
        app.run(&ctx, Cmd::TogglePages);
        assert!(app.s.show_preview && !app.docs[0].pages, "turning them off leaves the pane open");
    }

    /// Closing a tab drops its world on the thread.
    #[test]
    fn closing_the_tab_forgets_its_world() {
        let (mut app, ctx, dir) = typ_app("pages-close", "Text");
        until(&mut app, &ctx, "the pages", |a| a.pages.view.as_ref().is_some_and(|v| !v.pages.is_empty()));
        assert_eq!(app.pages.docs.len(), 1);
        let id = app.docs[0].id;
        app.queue.push(Cmd::CloseDoc(id));
        frame(&mut app, &ctx);
        frame(&mut app, &ctx);
        assert!(app.pages.docs.is_empty());
        let _ = std::fs::remove_dir_all(dir);
    }
}
