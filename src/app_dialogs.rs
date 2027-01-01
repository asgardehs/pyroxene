//! The dialog windows.

use crate::app::*;
use crate::app_cmd::MOST_COUNTED;
use crate::app_search::count;
use crate::folder;
use crate::fonts::bold;
use crate::git;
use crate::markup::{self, Edit};
use crate::moving::{Moving, Stays};
use crate::note_templates::{Form, Listed as NoteTemplateRow};
use crate::publish::import::{Entry, Suggestion};
use crate::publish::library::{Listed, Place};
use crate::recovery::{ago, Found, OnDisk};
use crate::relink::Rewrite;
use crate::saved::{self, Saved};
use crate::settings::Settings;
use crate::theme;
use egui::{Align, Align2, Context, Layout, Margin, RichText, Vec2, ViewportCommand};
use std::path::{Path, PathBuf};

type EditFn = Box<dyn FnOnce(&str, (usize, usize)) -> Option<Edit>>;

/// The copyright, the right to share it and the lack of a warranty: GPL section 5(d)'s
/// "Appropriate Legal Notices", shown in the About dialog. The licence is linked next to it.
const LEGAL_NOTICE: &str = "Copyright © 2026 Adam Bick. Pyroxene is free software: you can share and change it under \
the GNU General Public License. It comes with ABSOLUTELY NO WARRANTY.";

/// The additional permission in LICENSING.md, in a sentence.
const EXPORT_NOTICE: &str = "Documents you export are yours: what Pyroxene writes into them can be used under any terms.";

/// What a dialog asks for after it's drawn for one frame.
struct Outcome {
    /// Keep the dialog open. `false` closes it.
    keep: bool,
    /// Commands to queue.
    cmds: Vec<Cmd>,
    /// A change to make to the active document.
    edit: Option<EditFn>,
}

impl Outcome {
    fn keep(keep: bool) -> Self {
        Outcome { keep, cmds: Vec::new(), edit: None }
    }
}

/// A fixed-size window in the middle of the screen, the frame most dialogs use.
fn window(title: &str) -> egui::Window<'static> {
    egui::Window::new(title).collapsible(false).resizable(false).anchor(Align2::CENTER_CENTER, Vec2::ZERO).min_width(380.0)
}

/// A path with the characters that can't be seen written out, because they can make it look like another.
fn plainly(path: &str) -> String {
    let hidden = |c: char| c.is_control() || matches!(c, '\u{ad}' | '\u{61c}' | '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}');
    path.chars().map(|c| if hidden(c) { c.escape_unicode().to_string() } else { c.to_string() }).collect()
}

/// Enter (without Shift) confirms a dialog.
/// The Typst templates to pick from.
fn template_rows(ui: &mut egui::Ui, list: &[Listed], pick: &mut usize) {
    for (i, t) in list.iter().enumerate() {
        let place = t.json.as_ref().map_or("Comes with Pyroxene, for notes and reports".into(), |j| j.display().to_string());
        ui.radio_value(pick, i, format!("{}   ({})", t.name, t.place.label())).on_hover_text(place);
    }
}

fn enter_pressed(ctx: &Context) -> bool {
    ctx.input(|i| i.key_pressed(egui::Key::Enter) && !i.modifiers.shift)
}

impl App {
    /// Draws the open dialog, if any, and applies what it asks for. Each kind of dialog has
    /// its own method below.
    pub(crate) fn dialogs(&mut self, ctx: &Context) {
        let Some(mut dialog) = self.dialog.take() else { return };
        let o = match &mut dialog {
            Dialog::Link { text, url } => self.link_dialog(ctx, text, url),
            Dialog::Image { alt, url } => self.image_dialog(ctx, alt, url),
            Dialog::Code { lang } => self.code_dialog(ctx, lang),
            Dialog::Table { rows, cols } => self.table_dialog(ctx, rows, cols),
            Dialog::GotoLine(text) => self.goto_line_dialog(ctx, text),
            Dialog::SaveSearch { name, query, old } => self.save_search_dialog(ctx, name, query, old.as_deref()),
            Dialog::DeleteSearch(name) => self.delete_search_dialog(ctx, name),
            Dialog::MoveNotes(moving) => self.move_notes_dialog(ctx, moving),
            Dialog::Settings => self.settings_dialog(ctx),
            Dialog::Shortcuts => self.shortcuts_dialog(ctx),
            Dialog::About => self.about_dialog(ctx),
            Dialog::Info(title, msg) => self.info_dialog(ctx, title, msg),
            Dialog::ConfirmClose(id) => self.confirm_close_dialog(ctx, *id),
            Dialog::ChangedOnDisk(id) => self.changed_on_disk_dialog(ctx, *id),
            Dialog::SaveAsUtf8 { doc, over } => self.save_as_utf8_dialog(ctx, *doc, *over),
            Dialog::ConfirmExit => self.confirm_exit_dialog(ctx),
            Dialog::ConfirmDelete { path, files } => self.confirm_delete_dialog(ctx, path, *files),
            Dialog::OtherComputer { paths, then } => self.other_computer_dialog(ctx, paths, then),
            Dialog::UpdateLinks(plan) => self.update_links_dialog(ctx, plan),
            Dialog::Recover { found, sure } => self.recover_dialog(ctx, found, sure),
            Dialog::GitCommit { root, files, message, merge } => self.git_commit_dialog(ctx, root, files, message, *merge),
            Dialog::GitClone { url, path } => self.git_clone_dialog(ctx, url, path),
            Dialog::GitRemote(url) => self.git_remote_dialog(ctx, url),
            Dialog::GitBranch(name) => self.git_branch_dialog(ctx, name),
            Dialog::Diff { title, text } => self.diff_dialog(ctx, title, text),
            Dialog::ConfirmUndo { root, rel, state } => self.confirm_undo_dialog(ctx, root, rel, *state),
            Dialog::TemplateEntry { dir, package, entries, pick } => self.template_entry_dialog(ctx, dir, package, entries, pick),
            Dialog::TemplateCalls { dir, package, entry, suggestions } => self.template_calls_dialog(ctx, dir, package, entry, suggestions),
            Dialog::ChooseTemplate { list, pick, export_after } => self.choose_template_dialog(ctx, list, pick, *export_after),
            Dialog::NewFromTemplate { list, pick } => self.new_from_template_dialog(ctx, list, pick),
            Dialog::PickNoteTemplate { list, pick, title } => self.pick_note_template_dialog(ctx, list, pick, title),
            Dialog::NewNoteTemplate { name, place, problem } => self.new_note_template_dialog(ctx, name, place, problem),
            Dialog::NewNote(form) => self.new_note_dialog(ctx, form),
        };
        if let Some(f) = o.edit {
            self.edit_active(ctx, f);
        }
        if o.keep && self.dialog.is_none() {
            self.dialog = Some(dialog);
        }
        self.queue.extend(o.cmds);
        if !o.keep {
            ctx.request_repaint();
        }
    }

    fn link_dialog(&mut self, ctx: &Context, text: &mut String, url: &mut String) -> Outcome {
        let enter = enter_pressed(ctx);
        let mut keep = true;
        let mut edit: Option<EditFn> = None;
        window("Insert Link").show(ctx, |ui| {
            egui::Grid::new("lnk").num_columns(2).spacing([10.0, 8.0]).show(ui, |ui| {
                ui.label("Link text");
                ui.add(egui::TextEdit::singleline(text).desired_width(280.0));
                ui.end_row();
                ui.label("Address");
                let r = ui.add(egui::TextEdit::singleline(url).hint_text("https://").desired_width(280.0));
                if ui.memory(|m| m.focused().is_none()) {
                    r.request_focus();
                }
                ui.end_row();
            });
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if ui.button("Insert").clicked() || enter {
                    let u = url.clone();
                    let t = if text.is_empty() { u.clone() } else { text.clone() };
                    edit = Some(Box::new(move |s, sel| Some(markup::link(s, sel, &t, &u))));
                    keep = false;
                }
                if ui.button("Cancel").clicked() {
                    keep = false;
                }
            });
        });
        Outcome { edit, ..Outcome::keep(keep) }
    }

    fn image_dialog(&mut self, ctx: &Context, alt: &mut String, url: &mut String) -> Outcome {
        let enter = enter_pressed(ctx);
        let mut keep = true;
        let mut edit: Option<EditFn> = None;
        let base = self.active.and_then(|i| self.docs[i].path.as_ref().and_then(|p| p.parent().map(|d| d.to_path_buf())));
        window("Insert Image").show(ctx, |ui| {
            egui::Grid::new("img").num_columns(2).spacing([10.0, 8.0]).show(ui, |ui| {
                ui.label("Image file or address");
                ui.horizontal(|ui| {
                    ui.add(egui::TextEdit::singleline(url).desired_width(200.0));
                    if ui.button("Browse...").clicked() {
                        if let Some(p) = rfd::FileDialog::new().add_filter("Images", &["png", "jpg", "jpeg", "gif", "svg", "webp"]).pick_file() {
                            let rel = base.as_ref().and_then(|b| p.strip_prefix(b).ok().map(|r| r.to_path_buf())).unwrap_or(p.clone());
                            *url = rel.display().to_string().replace('\\', "/");
                        }
                    }
                });
                ui.end_row();
                ui.label("Description (alt text)");
                ui.add(egui::TextEdit::singleline(alt).desired_width(280.0));
                ui.end_row();
            });
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if ui.button("Insert").clicked() || enter {
                    let (al, u) = (alt.clone(), url.clone());
                    edit = Some(Box::new(move |s, sel| Some(markup::image(s, sel, &al, &u))));
                    keep = false;
                }
                if ui.button("Cancel").clicked() {
                    keep = false;
                }
            });
        });
        Outcome { edit, ..Outcome::keep(keep) }
    }

    fn code_dialog(&mut self, ctx: &Context, lang: &mut String) -> Outcome {
        let enter = enter_pressed(ctx);
        let mut keep = true;
        let mut edit: Option<EditFn> = None;
        window("Insert Code Block").show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label("Language");
                egui::ComboBox::from_id_salt("code_lang").selected_text(if lang.is_empty() { "(none)" } else { lang.as_str() }).show_ui(ui, |ui| {
                    for l in ["", "markdown", "html", "css", "javascript", "typescript", "json", "csharp", "rust", "python", "powershell", "bash", "sql", "xml", "yaml", "go", "java", "cpp", "text"] {
                        ui.selectable_value(lang, l.to_string(), if l.is_empty() { "(none)" } else { l });
                    }
                });
            });
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if ui.button("Insert").clicked() || enter {
                    let l = lang.clone();
                    edit = Some(Box::new(move |s, sel| Some(markup::code_block(s, sel, &l))));
                    keep = false;
                }
                if ui.button("Cancel").clicked() {
                    keep = false;
                }
            });
        });
        Outcome { edit, ..Outcome::keep(keep) }
    }

    fn table_dialog(&mut self, ctx: &Context, rows: &mut usize, cols: &mut usize) -> Outcome {
        let enter = enter_pressed(ctx);
        let mut keep = true;
        let mut edit: Option<EditFn> = None;
        window("Insert Table").show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label("Columns");
                ui.add(egui::DragValue::new(cols).range(1..=12));
                ui.label("Rows");
                ui.add(egui::DragValue::new(rows).range(1..=50));
            });
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if ui.button("Insert").clicked() || enter {
                    let (r, k) = (*rows, *cols);
                    edit = Some(Box::new(move |s, sel| Some(markup::table(s, sel, r, k))));
                    keep = false;
                }
                if ui.button("Cancel").clicked() {
                    keep = false;
                }
            });
        });
        Outcome { edit, ..Outcome::keep(keep) }
    }

    fn goto_line_dialog(&mut self, ctx: &Context, text: &mut String) -> Outcome {
        let enter = enter_pressed(ctx);
        let mut keep = true;
        let mut out: Vec<Cmd> = Vec::new();
        window("Go to Line").show(ctx, |ui| {
            let r = ui.add(egui::TextEdit::singleline(text).hint_text("Line number").desired_width(200.0));
            if ui.memory(|m| m.focused().is_none()) {
                r.request_focus();
            }
            ui.horizontal(|ui| {
                if ui.button("Go").clicked() || enter {
                    if let Ok(n) = text.trim().parse::<usize>() {
                        out.push(Cmd::GotoLineNumber(n));
                    }
                    keep = false;
                }
                if ui.button("Cancel").clicked() {
                    keep = false;
                }
            });
        });
        Outcome { cmds: out, ..Outcome::keep(keep) }
    }

    fn save_search_dialog(&mut self, ctx: &Context, name: &mut String, query: &str, old: Option<&str>) -> Outcome {
        let c = self.chrome();
        let enter = enter_pressed(ctx);
        let mut o = Outcome::keep(true);
        let (title, save) = if old.is_some() { ("Rename Search", "Rename") } else { ("Save Search", "Save") };
        window(title).show(ctx, |ui| {
            ui.set_width(400.0);
            let r = ui.add(egui::TextEdit::singleline(name).hint_text("Name").desired_width(f32::INFINITY));
            if ui.memory(|m| m.focused().is_none()) {
                r.request_focus();
            }
            ui.add_space(4.0);
            ui.add(egui::Label::new(RichText::new(query).monospace().size(12.0)).wrap());
            if let Some(file) = &self.saved.file {
                let inside = self.s.folder.as_ref().and_then(|f| file.strip_prefix(f).ok()).unwrap_or(file);
                ui.add(egui::Label::new(RichText::new(format!("Kept in {}", inside.display())).size(12.0).color(c.text_dim)).wrap());
            }
            let name = saved::one_line(name);
            // a search that would be lost. Its own name in other letters is fine.
            let over = self.saved.named(&name).filter(|s| old != Some(s.name.as_str()) && s.query != query);
            if let Some(s) = over {
                ui.add_space(4.0);
                ui.add(egui::Label::new(format!("\"{}\" is there already, and this replaces it:", s.name)).wrap());
                ui.add(egui::Label::new(RichText::new(&s.query).monospace().size(12.0)).wrap());
            }
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                let clicked = ui.add_enabled(!name.is_empty(), egui::Button::new(if over.is_some() { "Replace" } else { save })).clicked();
                // Enter never replaces another search
                if clicked || (enter && !name.is_empty() && over.is_none()) {
                    o.cmds.push(Cmd::KeepSearch { old: old.map(String::from), search: Saved { name, query: query.into() } });
                    o.keep = false;
                }
                if ui.button("Cancel").clicked() {
                    o.keep = false;
                }
            });
        });
        o
    }

    fn delete_search_dialog(&mut self, ctx: &Context, name: &str) -> Outcome {
        let mut o = Outcome::keep(true);
        window("Delete Search").show(ctx, |ui| {
            ui.add(egui::Label::new(format!("Delete the saved search \"{name}\"? The notes it finds stay as they are.")).wrap());
            if let Some(s) = self.saved.named(name) {
                ui.add(egui::Label::new(RichText::new(&s.query).monospace().size(12.0)).wrap());
            }
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if ui.button("Delete").clicked() {
                    o.cmds.push(Cmd::ForgetSearch(name.into()));
                    o.keep = false;
                }
                if ui.button("Cancel").clicked() {
                    o.keep = false;
                }
            });
        });
        o
    }

    /// Every note that would move, before any does. Enter only picks a folder.
    fn move_notes_dialog(&mut self, ctx: &Context, m: &mut Moving) -> Outcome {
        let c = self.chrome();
        let small = |text: &str| RichText::new(text).size(12.0).color(c.text_dim);
        let enter = enter_pressed(ctx);
        let mut o = Outcome::keep(true);
        let busy = m.busy();
        window("Move Notes").show(ctx, |ui| {
            ui.set_width(540.0);
            ui.add(egui::Label::new(RichText::new(&m.query).monospace().size(12.0)).wrap());
            ui.add_space(6.0);
            if busy || m.found.notes.is_empty() {
                ui.label(if busy { "Looking for every note..." } else { "It finds no notes in this folder." });
                m.found.remarks.iter().for_each(|r| drop(ui.add(egui::Label::new(small(r)).wrap())));
                ui.add_space(6.0);
                if ui.button(if busy { "Cancel" } else { "Close" }).clicked() {
                    o.keep = false;
                }
                return;
            }
            let r = ui.add(egui::TextEdit::singleline(&mut m.into).hint_text("Move to: part of a folder's name, or / for the open folder").desired_width(f32::INFINITY));
            if ui.memory(|m| m.focused().is_none()) {
                r.request_focus();
            }
            if m.target().is_none() {
                let choices = m.choices();
                if choices.is_empty() {
                    ui.label(small("There's no folder like that. A new one can be made in the folder browser."));
                }
                let picked = choices.iter().find(|f| ui.selectable_label(false, f.as_str()).clicked()).or(choices.first().filter(|_| enter && !m.into.trim().is_empty()));
                if let Some(f) = picked {
                    m.into = f.clone();
                }
            }
            let target = m.target();
            let stays = m.stays();
            let here = stays.iter().filter(|s| **s == Some(Stays::Here)).count();
            let rows: Vec<usize> = (0..stays.len()).filter(|i| stays[*i] != Some(Stays::Here)).collect();
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                for (button, on) in [("All", true), ("None", false)] {
                    if ui.small_button(button).clicked() {
                        rows.iter().for_each(|i| m.found.notes[*i].ticked = on);
                    }
                }
                if here > 0 {
                    ui.label(small(&format!("{} in this folder already", count(here, "note"))));
                }
            });
            // as tall as egui makes a row with a tick in it, or the end of a long list is cut off
            let row = ui.spacing().interact_size.y;
            egui::ScrollArea::vertical().max_height(300.0).auto_shrink([false, true]).show_rows(ui, row, rows.len(), |ui, seen| {
                for i in &rows[seen] {
                    let n = &mut m.found.notes[*i];
                    ui.horizontal(|ui| {
                        let why = match stays[*i] {
                            Some(Stays::Taken) => Some("the folder has a file with this name"),
                            Some(_) => Some("another note here has the same name"),
                            None => None,
                        };
                        let mut off = false;
                        let tick = if why.is_some() { &mut off } else { &mut n.ticked };
                        ui.add_enabled(why.is_none(), egui::Checkbox::new(tick, n.name.as_str()));
                        if let Some(why) = why {
                            ui.label(RichText::new(why).size(12.0).color(c.error_red));
                        } else if let Some(doubt) = n.doubt {
                            ui.label(RichText::new(doubt).size(12.0).color(c.error_red));
                        }
                        ui.add(egui::Label::new(small(&n.folder)).truncate());
                    });
                }
            });
            m.found.remarks.iter().for_each(|r| drop(ui.add(egui::Label::new(small(r)).wrap())));
            ui.add_space(6.0);
            let files = m.going(&stays);
            ui.horizontal(|ui| {
                let into = target.as_deref().map(folder::name_of);
                let label = match &into {
                    Some(into) => format!("Move {} to {into}", count(files.len(), "Note")),
                    None => format!("Move {}", count(files.len(), "Note")),
                };
                if ui.add_enabled(target.is_some() && !files.is_empty(), egui::Button::new(label)).clicked() {
                    if let Some(dir) = target {
                        o.cmds.push(Cmd::MoveNotes { files, dir });
                        o.keep = false;
                    }
                }
                if ui.button("Cancel").clicked() {
                    o.keep = false;
                }
            });
        });
        o
    }

    fn settings_dialog(&mut self, ctx: &Context) -> Outcome {
        let mut keep = true;
        let mut out: Vec<Cmd> = Vec::new();
        let mut reset = false;
        let (version, why) = self.update.says(&self.s);
        window("Settings").show(ctx, |ui| {
            let s = &mut self.s;
            egui::Grid::new("set").num_columns(2).spacing([16.0, 8.0]).show(ui, |ui| {
                ui.label("Window theme");
                ui.horizontal(|ui| {
                    if ui.selectable_label(s.dark, "Nótt (dark)").clicked() && !s.dark {
                        out.push(Cmd::ToggleTheme);
                    }
                    if ui.selectable_label(!s.dark, "Dagr (light)").clicked() && s.dark {
                        out.push(Cmd::ToggleTheme);
                    }
                });
                ui.end_row();
                ui.label("Editor font size");
                ui.add(egui::DragValue::new(&mut s.editor_font_size).range(8.0..=40.0));
                ui.end_row();
                ui.label("Line height");
                ui.add(egui::DragValue::new(&mut s.line_height).range(1.0..=2.5).speed(0.05));
                ui.end_row();
                ui.label("Tab size");
                ui.add(egui::DragValue::new(&mut s.tab_size).range(1..=8));
                ui.end_row();
                ui.label("Centered text width");
                ui.add(egui::DragValue::new(&mut s.centered_max_width).range(400.0..=3000.0));
                ui.end_row();
                ui.label("Italic symbol");
                ui.horizontal(|ui| {
                    ui.selectable_value(&mut s.italic_symbol, "*".to_string(), "*");
                    ui.selectable_value(&mut s.italic_symbol, "_".to_string(), "_");
                });
                ui.end_row();
                ui.label("List symbol");
                ui.horizontal(|ui| {
                    for sym in ["*", "-", "+"] {
                        ui.selectable_value(&mut s.list_symbol, sym.to_string(), sym);
                    }
                });
                ui.end_row();
                ui.label("Front matter fields with links");
                link_fields(ui, &mut s.link_fields);
                ui.end_row();
                ui.label("Folder for pasted images");
                ui.add(egui::TextEdit::singleline(&mut s.image_folder).hint_text("beside the note"));
                ui.end_row();
                ui.label("Folder for saved searches");
                ui.horizontal(|ui| {
                    ui.add(egui::TextEdit::singleline(&mut s.searches_folder).hint_text(saved::FOLDER).desired_width(200.0))
                        .on_hover_text("A folder in the project, or a full path to share the searches between projects. Searches saved before stay where they are.");
                    if ui.button("Browse...").clicked() {
                        let start = s.folder.clone().unwrap_or_default();
                        if let Some(p) = rfd::FileDialog::new().set_directory(start).pick_folder() {
                            s.searches_folder = saved::setting_for(&p, s.folder.as_deref());
                        }
                    }
                });
                ui.end_row();
                ui.label("");
                ui.checkbox(&mut s.word_wrap, "Wrap long lines");
                ui.end_row();
                ui.label("");
                ui.checkbox(&mut s.line_numbers, "Show line numbers");
                ui.end_row();
                ui.label("");
                ui.checkbox(&mut s.highlight_active_line, "Highlight the current line");
                ui.end_row();
                ui.label("");
                ui.checkbox(&mut s.list_auto_completion, "Continue lists when pressing Enter");
                ui.end_row();
                ui.label("");
                ui.checkbox(&mut s.soft_breaks_as_hard, "Single line breaks show as line breaks in the preview");
                ui.end_row();
                ui.label("");
                ui.vertical(|ui| {
                    ui.checkbox(&mut s.check_version, "Check for a new version once a day")
                        .on_hover_text("Asks github.com which release is the latest. Nothing is downloaded or installed.");
                    if !version.is_empty() {
                        let label = ui.label(RichText::new(version).size(12.0).weak());
                        if let Some(why) = why {
                            label.on_hover_text(why);
                        }
                    }
                });
                ui.end_row();
            });
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui.button("Close").clicked() {
                    keep = false;
                }
                if ui.button("Restore defaults").clicked() {
                    reset = true;
                }
            });
        });
        if reset {
            let keep_lists = (self.s.recent_files.clone(), self.s.recent_folders.clone(), self.s.folder.clone());
            self.s = Settings::default();
            (self.s.recent_files, self.s.recent_folders, self.s.folder) = keep_lists;
            self.visuals_for = None;
        }
        Outcome { cmds: out, ..Outcome::keep(keep) }
    }

    fn shortcuts_dialog(&mut self, ctx: &Context) -> Outcome {
        let mut keep = true;
        window("Keyboard Shortcuts").show(ctx, |ui| {
            egui::ScrollArea::vertical().max_height(480.0).show(ui, |ui| {
                egui::Grid::new("keys").striped(true).num_columns(2).spacing([24.0, 4.0]).show(ui, |ui| {
                    for e in PALETTE.iter().filter(|e| !e.keys.is_empty()) {
                        ui.label(e.name);
                        ui.label(RichText::new(e.keys).monospace());
                        ui.end_row();
                    }
                    for (n, k) in [("Soft line break", "Shift+Enter"), ("Indent / outdent", "Tab / Shift+Tab"), ("Next tab", "Ctrl+Tab"), ("Delete line", "Shift+Del"), ("Open the link under the mouse", "Ctrl+Click")] {
                        ui.label(n);
                        ui.label(RichText::new(k).monospace());
                        ui.end_row();
                    }
                });
            });
            if ui.button("Close").clicked() {
                keep = false;
            }
        });
        Outcome::keep(keep)
    }

    fn about_dialog(&mut self, ctx: &Context) -> Outcome {
        let c = self.chrome();
        let a = theme::accents(c.dark);
        let mut keep = true;
        let mut cmds = Vec::new();
        let icon = crate::app_main::logo_texture(ctx, &mut self.logos, "icon");
        window("About Pyroxene").show(ctx, |ui| {
            ui.horizontal(|ui| {
                if let Some(t) = &icon {
                    ui.add(egui::Image::new((t.id(), Vec2::splat(64.0))));
                }
                ui.vertical(|ui| {
                    ui.label(RichText::new("Pyroxene").size(26.0).family(bold()).color(a.green));
                    ui.label(format!("Version {}", env!("CARGO_PKG_VERSION")));
                });
            });
            ui.add_space(6.0);
            ui.label("A Markdown editor with live preview, formatting shortcuts, spell checking, a folder browser and Git.");
            ui.label("Colours: the Nótt & Dagr theme.");
            ui.label(RichText::new("Icons: Font Awesome Free by Fonticons, Inc. (CC BY 4.0, fonts under SIL OFL 1.1).").size(12.0).color(c.text_dim));
            ui.label(RichText::new("File icons: Material Icon Theme by Material Extensions (MIT).").size(12.0).color(c.text_dim));
            ui.label(RichText::new("Toolbar icons: Lucide by Lucide Icons and Contributors (ISC).").size(12.0).color(c.text_dim));
            ui.add_space(6.0);
            // the notices GPL section 5(d) asks an interactive program to show (LICENSING.md)
            ui.label(LEGAL_NOTICE);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                ui.label("Licence:");
                ui.hyperlink_to("GNU GPL version 3 or later", "https://www.gnu.org/licenses/gpl-3.0.html");
            });
            ui.label(RichText::new(EXPORT_NOTICE).size(12.0).color(c.text_dim));
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                if ui.button("Close").clicked() {
                    keep = false;
                }
                if ui.button("Third-party licences").on_hover_text("Everything Pyroxene is built from, in your browser").clicked() {
                    cmds.push(Cmd::ThirdPartyLicences);
                }
            });
        });
        Outcome { keep, cmds, edit: None }
    }

    fn info_dialog(&mut self, ctx: &Context, title: &str, msg: &str) -> Outcome {
        let enter = enter_pressed(ctx);
        let mut keep = true;
        window(title).show(ctx, |ui| {
            ui.add(egui::Label::new(msg).wrap());
            ui.add_space(6.0);
            if ui.button("OK").clicked() || enter {
                keep = false;
            }
        });
        Outcome::keep(keep)
    }

    fn confirm_close_dialog(&mut self, ctx: &Context, id: u64) -> Outcome {
        let mut keep = true;
        let Some(name) = self.doc_index(id).map(|i| self.docs[i].title.clone()) else {
            // the document was closed some other way while the dialog was open
            return Outcome::keep(false);
        };
        let mut choice = 0;
        window("Unsaved changes").show(ctx, |ui| {
            ui.label(format!("\"{name}\" has changes that aren't saved."));
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if ui.button("Save").clicked() {
                    choice = 1;
                }
                if ui.button("Don't Save").clicked() {
                    choice = 2;
                }
                if ui.button("Cancel").clicked() {
                    choice = 3;
                }
            });
        });
        match choice {
            1 => {
                keep = false;
                self.confirm_close(id, true);
            }
            2 => {
                keep = false;
                self.confirm_close(id, false);
            }
            3 => keep = false,
            _ => {}
        }
        Outcome::keep(keep)
    }

    fn save_as_utf8_dialog(&mut self, ctx: &Context, id: u64, over: bool) -> Outcome {
        let mut keep = true;
        let Some((name, not_utf8)) = self.doc_index(id).and_then(|i| Some((self.docs[i].title.clone(), self.docs[i].not_utf8?))) else {
            return Outcome::keep(false);
        };
        let why = match not_utf8 {
            NotUtf8::Other(_) => format!(
                "\"{name}\" is in an older encoding, {}. Pyroxene saves files as UTF-8, which today's programs expect.\n\nFirst check \
                that letters such as \u{e9} look right in the tab. If they don't, the file is in some other encoding, and saving would \
                keep the wrong letters.",
                not_utf8.name()
            ),
            NotUtf8::Damaged => format!(
                "Some bytes in \"{name}\" aren't text. They're shown as \u{fffd}, and saving would replace them with that for good."
            ),
        };
        let mut save = false;
        window("Save as UTF-8?").show(ctx, |ui| {
            ui.add(egui::Label::new(why).wrap());
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                save = ui.button("Save as UTF-8").clicked();
                keep = !save && !ui.button("Cancel").clicked();
            });
        });
        if save {
            self.save_as_utf8(id, over);
        }
        Outcome::keep(keep)
    }

    fn changed_on_disk_dialog(&mut self, ctx: &Context, id: u64) -> Outcome {
        let mut keep = true;
        let Some(name) = self.doc_index(id).map(|i| self.docs[i].title.clone()) else {
            return Outcome::keep(false);
        };
        let mut choice = 0;
        window("File changed on disk").show(ctx, |ui| {
            ui.add(egui::Label::new(format!(
                "\"{name}\" was changed outside Pyroxene (for example by a Git pull) after you opened it, and this tab has changes that are not saved."
            )).wrap());
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if ui.button("Save Mine Over It").clicked() {
                    choice = 1;
                }
                if ui.button("Discard Mine and Reload").clicked() {
                    choice = 2;
                }
                if ui.button("Cancel").clicked() {
                    choice = 3;
                }
            });
        });
        match choice {
            1 => {
                keep = false;
                self.resolve_changed_on_disk(id, true);
            }
            2 => {
                keep = false;
                self.resolve_changed_on_disk(id, false);
            }
            3 => keep = false,
            _ => {}
        }
        Outcome::keep(keep)
    }

    fn confirm_exit_dialog(&mut self, ctx: &Context) -> Outcome {
        let mut keep = true;
        let names: Vec<String> = self.docs.iter().filter(|d| d.dirty).map(|d| d.title.clone()).collect();
        let mut choice = 0;
        window("Unsaved changes").show(ctx, |ui| {
            ui.label("These documents have changes that aren't saved:");
            for n in &names {
                ui.label(format!("  • {n}"));
            }
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if ui.button("Save All and Exit").clicked() {
                    choice = 1;
                }
                if ui.button("Exit Without Saving").clicked() {
                    choice = 2;
                }
                if ui.button("Cancel").clicked() {
                    choice = 3;
                }
            });
        });
        match choice {
            1 => {
                keep = false;
                let mut ok = true;
                for i in 0..self.docs.len() {
                    if self.docs[i].dirty && !self.save_doc(i, false) {
                        ok = false;
                    }
                }
                if ok {
                    self.exit_ok = true;
                    ctx.send_viewport_cmd(ViewportCommand::Close);
                }
            }
            2 => {
                keep = false;
                self.exit_ok = true;
                ctx.send_viewport_cmd(ViewportCommand::Close);
            }
            3 => keep = false,
            _ => {}
        }
        Outcome::keep(keep)
    }

    /// Unsaved text left by a crash, each with Restore and Discard. Closing the dialog any other way
    /// leaves the rest where it is, to be offered at the next start.
    fn recover_dialog(&mut self, ctx: &Context, found: &mut Vec<Found>, sure: &mut Option<usize>) -> Outcome {
        let c = self.chrome();
        let now = std::time::SystemTime::now();
        let mut keep = true;
        let mut restore: Vec<usize> = Vec::new();
        let mut discard = None;
        window("Recover unsaved text").show(ctx, |ui| {
            ui.set_width(520.0);
            ui.label("Pyroxene closed before this text was saved. Restored text opens in a tab, and your files stay as they are until you save.");
            ui.add_space(8.0);
            egui::ScrollArea::vertical().max_height(360.0).show(ui, |ui| {
                for (n, f) in found.iter().enumerate() {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(&f.meta.title).family(bold()));
                        ui.label(RichText::new(ago(f.written, now)).color(c.text_dim));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let really = *sure == Some(n);
                            let label = if really { RichText::new("Delete for Good?").color(c.error_red) } else { RichText::new("Discard") };
                            if ui.button(label).clicked() {
                                if really {
                                    discard = Some(n);
                                } else {
                                    *sure = Some(n);
                                }
                            }
                            if ui.button("Restore").clicked() {
                                restore.push(n);
                            }
                        });
                    });
                    if let Some(p) = &f.meta.path {
                        ui.add(egui::Label::new(RichText::new(p.display().to_string()).color(c.text_dim)).truncate());
                    }
                    ui.add(egui::Label::new(f.first_line()).truncate());
                    match f.on_disk {
                        OnDisk::NeverSaved => drop(ui.label(RichText::new("Never saved to a file").color(c.text_dim))),
                        OnDisk::Changed => drop(ui.label(RichText::new("The file has changed since. Saving will ask first").color(c.error_red))),
                        OnDisk::Missing => drop(ui.label(RichText::new("The file is no longer there. Saving puts it back").color(c.error_red))),
                        OnDisk::Same => {}
                    }
                    ui.add_space(8.0);
                }
            });
            ui.horizontal(|ui| {
                if found.len() > 1 && ui.button("Restore All").clicked() {
                    restore = (0..found.len()).collect();
                }
                if ui.button("Decide Later").clicked() {
                    keep = false;
                    self.set_status("Kept the unsaved text. Pyroxene will ask again the next time it starts", false);
                }
            });
        });
        for n in &restore {
            self.restore_copy(&found[*n]);
        }
        if let Some(n) = discard {
            self.recovery.forget(&found[n]);
        }
        if !restore.is_empty() || discard.is_some() {
            let mut n = 0;
            found.retain(|_| {
                n += 1;
                !restore.contains(&(n - 1)) && discard != Some(n - 1)
            });
            *sure = None;
        }
        Outcome::keep(keep && !found.is_empty())
    }

    fn git_commit_dialog(&mut self, ctx: &Context, root: &Path, files: &mut [(git::Change, bool)], message: &mut String, merge: bool) -> Outcome {
        let c = self.chrome();
        let a = theme::accents(c.dark);
        let mut keep = true;
        let mut out: Vec<Cmd> = Vec::new();
        let mut action = 0;
        let branch = self.git.branch.clone().unwrap_or_default();
        egui::Window::new("Commit to Git")
            .collapsible(false)
            .resizable(true)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .default_width(560.0)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(root.display().to_string()).family(bold()));
                    if !branch.is_empty() {
                        ui.label(RichText::new(format!("⎇ {branch}")).color(a.green));
                    }
                });
                ui.add_space(4.0);
                if merge {
                    ui.label(RichText::new("This commit finishes the merge.").family(bold()));
                    ui.label("Every file the merge changed is part of it. Files marked ! were changed on both sides, and go in as they are now.");
                    ui.add_space(4.0);
                }
                ui.label("Commit message");
                let r = ui.add(egui::TextEdit::multiline(message).desired_rows(3).desired_width(f32::INFINITY).hint_text("Describe what changed"));
                if ui.memory(|m| m.focused().is_none()) {
                    r.request_focus();
                }
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Files to commit").family(bold()));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.small_button("None").clicked() {
                            files.iter_mut().for_each(|f| f.1 = merge && f.0.staged);
                        }
                        if ui.small_button("All").clicked() {
                            files.iter_mut().for_each(|f| f.1 = true);
                        }
                    });
                });
                egui::Frame::new().stroke(egui::Stroke::new(1.0_f32, c.border)).inner_margin(Margin::same(4)).show(ui, |ui| {
                    egui::ScrollArea::vertical().max_height(220.0).auto_shrink([false, true]).show(ui, |ui| {
                        for (ch, on) in files.iter_mut() {
                            ui.horizontal(|ui| {
                                ui.add_enabled(!(merge && ch.staged), egui::Checkbox::without_text(on));
                                let col = match ch.state {
                                    git::FileState::Modified | git::FileState::Renamed => a.orange,
                                    git::FileState::Added | git::FileState::Untracked => a.green,
                                    _ => a.red,
                                };
                                ui.label(RichText::new(ch.state.letter()).monospace().color(col));
                                ui.label(&ch.rel).on_hover_text(ch.state.describe());
                            });
                        }
                    });
                });
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui.button(RichText::new("Commit").family(bold())).clicked() {
                        action = 1;
                    }
                    if ui.button("Commit and Push").clicked() {
                        action = 2;
                    }
                    // Git doesn't pull in the middle of a merge
                    if !merge && ui.button("Pull").on_hover_text("Get changes from the remote first").clicked() {
                        action = 3;
                    }
                    if ui.button("Cancel").clicked() {
                        action = 4;
                    }
                });
            });
        match action {
            1 | 2 => {
                let picked: Vec<String> = files.iter().filter(|(_, on)| *on).map(|(c, _)| c.rel.clone()).collect();
                if message.trim().is_empty() {
                    self.set_status("Write a commit message first", true);
                } else if picked.is_empty() && !merge {
                    self.set_status("Tick the files to commit first", true);
                } else {
                    keep = false;
                    self.git_commit(root.to_path_buf(), picked, message.clone(), action == 2);
                }
            }
            3 => {
                keep = false;
                out.push(Cmd::GitPull);
            }
            4 => keep = false,
            _ => {}
        }
        Outcome { cmds: out, ..Outcome::keep(keep) }
    }

    fn git_clone_dialog(&mut self, ctx: &Context, url: &mut String, path: &mut String) -> Outcome {
        let c = self.chrome();
        let enter = enter_pressed(ctx);
        let mut keep = true;
        let mut go = false;
        window("Clone a Repository").show(ctx, |ui| {
            egui::Grid::new("clone").num_columns(2).spacing([10.0, 8.0]).show(ui, |ui| {
                ui.label("Repository URL");
                ui.add(egui::TextEdit::singleline(url).hint_text("https://github.com/owner/repo.git").desired_width(300.0));
                ui.end_row();
                ui.label("Clone into");
                ui.horizontal(|ui| {
                    ui.add(egui::TextEdit::singleline(path).desired_width(220.0));
                    if ui.button("Browse...").clicked() {
                        if let Some(p) = rfd::FileDialog::new().pick_folder() {
                            *path = p.display().to_string();
                        }
                    }
                });
                ui.end_row();
            });
            ui.label(RichText::new("The repository gets a folder of its own in here.").size(12.0).color(c.text_dim));
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if ui.button("Clone").clicked() || enter {
                    go = true;
                }
                if ui.button("Cancel").clicked() {
                    keep = false;
                }
            });
        });
        if go {
            if url.trim().is_empty() {
                self.set_status("Enter the repository's address first", true);
            } else if path.trim().is_empty() {
                self.set_status("Choose a folder to put it in first", true);
            } else {
                keep = false;
                let name = url.trim().trim_end_matches('/').rsplit('/').next().unwrap_or("repo").trim_end_matches(".git").to_string();
                let into = PathBuf::from(path.trim()).join(name);
                self.git_clone(url.clone(), into);
            }
        }
        Outcome::keep(keep)
    }

    fn git_remote_dialog(&mut self, ctx: &Context, url: &mut String) -> Outcome {
        let enter = enter_pressed(ctx);
        let mut keep = true;
        let mut go = false;
        window("Connect to a Remote").show(ctx, |ui| {
            ui.label("The address to push to and pull from. Git will call it origin.");
            ui.add(egui::TextEdit::singleline(url).hint_text("https://github.com/owner/repo.git").desired_width(340.0));
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if ui.button("Add").clicked() || enter {
                    go = true;
                }
                if ui.button("Cancel").clicked() {
                    keep = false;
                }
            });
        });
        if go {
            keep = false;
            if let Some(root) = self.git.root.clone() {
                let r = git::add_remote(&root, url);
                self.git_simple(r);
            }
        }
        Outcome::keep(keep)
    }

    fn git_branch_dialog(&mut self, ctx: &Context, name: &mut String) -> Outcome {
        let enter = enter_pressed(ctx);
        let mut keep = true;
        let mut go = false;
        window("New Git Branch").show(ctx, |ui| {
            ui.label("What should the new branch be called?");
            ui.add(egui::TextEdit::singleline(name).desired_width(300.0));
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if ui.button("Create").clicked() || enter {
                    go = true;
                }
                if ui.button("Cancel").clicked() {
                    keep = false;
                }
            });
        });
        if go && !name.trim().is_empty() {
            keep = false;
            if let Some(root) = self.git.root.clone() {
                let r = git::new_branch(&root, name);
                self.git_simple(r);
            }
        }
        Outcome::keep(keep)
    }

    fn template_entry_dialog(&mut self, ctx: &Context, dir: &Path, package: &Option<String>, entries: &[Entry], pick: &mut usize) -> Outcome {
        let enter = enter_pressed(ctx);
        let mut keep = true;
        let mut go = false;
        let name = dir.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        window("Import Typst Template").show(ctx, |ui| {
            ui.label(format!("{name} has no example document to show which function starts a document. Pick the one that does:"));
            ui.add_space(6.0);
            for (i, e) in entries.iter().enumerate() {
                let fields = e.function.fields.len();
                ui.radio_value(pick, i, format!("{}   ({fields} fields, in {})", e.function.name, e.file));
            }
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if ui.button("Import").clicked() || enter {
                    go = true;
                }
                if ui.button("Cancel").clicked() {
                    keep = false;
                }
            });
        });
        let mut cmds = Vec::new();
        if go {
            if let Some(entry) = entries.get(*pick) {
                keep = false;
                cmds.push(Cmd::UseTypstEntry { dir: dir.to_path_buf(), package: package.clone(), entry: entry.clone() });
            }
        }
        Outcome { keep, cmds, edit: None }
    }

    fn choose_template_dialog(&mut self, ctx: &Context, list: &[Listed], pick: &mut usize, export_after: bool) -> Outcome {
        let enter = enter_pressed(ctx);
        let mut keep = true;
        let mut cmds = Vec::new();
        window("Choose Typst Template").show(ctx, |ui| {
            ui.label("Export to Typst uses this template, unless a note names its own with template: in its front matter.");
            ui.add_space(6.0);
            template_rows(ui, list, pick);
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                let can_use = !list.is_empty();
                if ui.add_enabled(can_use, egui::Button::new("Use")).clicked() || (enter && can_use) {
                    if let Some(t) = list.get(*pick) {
                        cmds.push(Cmd::SetTypstTemplate { json: t.json.clone(), export_after });
                        keep = false;
                    }
                }
                if ui.button("Browse...").clicked() {
                    cmds.push(Cmd::BrowseTypstTemplate { export_after });
                    keep = false;
                }
                if ui.button("Cancel").clicked() {
                    keep = false;
                }
            });
        });
        Outcome { keep, cmds, edit: None }
    }

    fn new_from_template_dialog(&mut self, ctx: &Context, list: &[Listed], pick: &mut usize) -> Outcome {
        let enter = enter_pressed(ctx);
        let mut keep = true;
        let mut cmds = Vec::new();
        window("New Document from Typst Template").show(ctx, |ui| {
            ui.label("The new document's front matter lists the template's fields, filled in from its example or its defaults.");
            ui.add_space(6.0);
            template_rows(ui, list, pick);
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                let can_create = !list.is_empty();
                if ui.add_enabled(can_create, egui::Button::new("Create")).clicked() || (enter && can_create) {
                    if let Some(t) = list.get(*pick) {
                        cmds.push(Cmd::CreateFromTemplate { name: t.name.clone(), json: t.json.clone() });
                        keep = false;
                    }
                }
                if ui.button("Cancel").clicked() {
                    keep = false;
                }
            });
        });
        Outcome { keep, cmds, edit: None }
    }

    fn pick_note_template_dialog(&mut self, ctx: &Context, list: &[NoteTemplateRow], pick: &mut usize, title: &str) -> Outcome {
        let c = self.chrome();
        let red = theme::accents(c.dark).red;
        let mut keep = true;
        let mut cmds = Vec::new();
        let mut chosen = enter_pressed(ctx).then_some(*pick);
        // the ones with a mistake in them are stepped over
        let step = |from: usize, by: usize| (1..=list.len()).map(|n| (from + n * by) % list.len()).find(|&i| list[i].template.is_ok()).unwrap_or(from);
        if !list.is_empty() {
            for (key, by) in [(egui::Key::ArrowDown, 1), (egui::Key::ArrowUp, list.len() - 1)] {
                while take_key(ctx, false, false, false, key) {
                    *pick = step(*pick, by);
                }
            }
        }
        window("New Note from Template").show(ctx, |ui| {
            ui.set_width(420.0);
            ui.visuals_mut().selection.bg_fill = theme::chrome_extra(c.dark).focus.gamma_multiply(0.45);
            if list.is_empty() {
                ui.label("There are no note templates yet. A new one works as it is, and shows how to change it.");
            }
            egui::ScrollArea::vertical().max_height(420.0).show(ui, |ui| {
                for (i, t) in list.iter().enumerate() {
                    ui.horizontal(|ui| {
                        let ok = t.template.is_ok();
                        let row = |ui: &mut egui::Ui| ui.selectable_label(i == *pick && ok, format!("{}   ({})", t.name, t.place.label()));
                        if ui.add_enabled_ui(ok, row).inner.on_hover_text(t.path.display().to_string()).clicked() {
                            chosen = Some(i);
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.add_space(12.0);
                            if ui.button("Edit").on_hover_text("Open the template").clicked() {
                                cmds.push(Cmd::OpenPath(t.path.clone()));
                                keep = false;
                            }
                        });
                    });
                    if let Err(e) = &t.template {
                        ui.indent(i, |ui| ui.add(egui::Label::new(RichText::new(e).size(12.0).color(red)).wrap()));
                    }
                }
            });
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if !list.is_empty() && ui.add_enabled(list.iter().any(|t| t.template.is_ok()), egui::Button::new("Next")).clicked() {
                    chosen = Some(*pick);
                }
                if ui.button("New Template...").clicked() {
                    cmds.push(Cmd::NewNoteTemplate);
                    keep = false;
                }
                if ui.button("Cancel").clicked() {
                    keep = false;
                }
            });
        });
        if let Some(Ok(t)) = chosen.filter(|_| keep).and_then(|i| list.get(i)).map(|t| &t.template) {
            cmds.push(Cmd::UseNoteTemplate { template: Box::new(t.clone()), title: title.into() });
            keep = false;
        }
        Outcome { keep, cmds, edit: None }
    }

    fn new_note_template_dialog(&mut self, ctx: &Context, name: &mut String, place: &mut Place, problem: &mut Option<String>) -> Outcome {
        let red = theme::accents(self.chrome().dark).red;
        let enter = enter_pressed(ctx);
        let mut keep = true;
        let mut cmds = Vec::new();
        let places = [(Place::Project, "This folder, shared with its notes"), (Place::Own, "Every folder, only for me")];
        window("New Note Template").show(ctx, |ui| {
            egui::Grid::new("note_template").num_columns(2).spacing([10.0, 8.0]).show(ui, |ui| {
                ui.label("Name");
                let r = ui.add(egui::TextEdit::singleline(name).hint_text("Meeting").desired_width(280.0));
                if ui.memory(|m| m.focused().is_none()) {
                    r.request_focus();
                }
                if r.changed() {
                    *problem = None;
                }
                ui.end_row();
                ui.label("For");
                ui.vertical(|ui| {
                    for (p, label) in places {
                        if let Some(dir) = self.note_template_dir(p) {
                            if ui.radio_value(place, p, label).on_hover_text(dir.display().to_string()).changed() {
                                *problem = None;
                            }
                        }
                    }
                });
                ui.end_row();
            });
            if let Some(e) = problem {
                ui.add(egui::Label::new(RichText::new(e.as_str()).size(12.5).color(red)).wrap());
            }
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                let can = !name.trim().is_empty();
                if ui.add_enabled(can, egui::Button::new("Create")).clicked() || enter && can {
                    cmds.push(Cmd::CreateNoteTemplate { name: name.clone(), place: *place });
                    keep = false;
                }
                if ui.button("Cancel").clicked() {
                    keep = false;
                }
            });
        });
        Outcome { keep, cmds, edit: None }
    }

    fn new_note_dialog(&mut self, ctx: &Context, form: &mut Form) -> Outcome {
        const LABEL: f32 = 120.0;
        const FIELD: f32 = 340.0;
        let c = self.chrome();
        let red = theme::accents(c.dark).red;
        let enter = enter_pressed(ctx);
        let mut keep = true;
        let mut go = false;
        window(&format!("New {}", form.name())).id(egui::Id::new("new_note")).show(ctx, |ui| {
            ui.set_width(LABEL + FIELD + 20.0);
            let mut changed = false;
            egui::ScrollArea::vertical().max_height(480.0).show(ui, |ui| {
                let mut first = true;
                for (q, answer) in form.questions() {
                    ui.horizontal_top(|ui| {
                        ui.allocate_ui_with_layout(Vec2::new(LABEL, ui.spacing().interact_size.y), Layout::left_to_right(Align::Center), |ui| {
                            ui.set_min_width(LABEL);
                            ui.add(egui::Label::new(q.label()).truncate());
                        });
                        if q.choices.is_empty() {
                            let r = ui.add(egui::TextEdit::singleline(answer).id_salt(&q.name).hint_text(q.hint.as_str()).desired_width(FIELD));
                            if first && ui.memory(|m| m.focused().is_none()) {
                                r.request_focus();
                            }
                            first = false;
                            changed |= r.changed();
                        } else {
                            ui.allocate_ui_with_layout(Vec2::new(FIELD, 0.0), Layout::left_to_right(Align::Center).with_main_wrap(true), |ui| {
                                for choice in &q.choices {
                                    changed |= ui.radio_value(answer, choice.clone(), choice).changed();
                                }
                            });
                        }
                    });
                    ui.add_space(2.0);
                }
            });
            if changed {
                form.problem = None;
            }
            ui.add_space(6.0);
            // the whole note is worked out here too, so an answer it can't hold shows before it's made
            let ready = form.target().and_then(|t| form.text().map(|_| t));
            let line = match (&form.problem, &ready) {
                _ if form.needs_title() => RichText::new("Type a title").color(c.text_dim),
                (Some(e), _) | (None, Err(e)) => RichText::new(e).color(red),
                (None, Ok(target)) => RichText::new(format!("Saves as {target}")).color(c.text_dim),
            };
            ui.add(egui::Label::new(line.size(12.5)).wrap());
            ui.add_space(6.0);
            let can = ready.is_ok() && !form.needs_title();
            ui.horizontal(|ui| {
                let clicked = ui.add_enabled(can, egui::Button::new("Create")).clicked();
                go = can && (clicked || enter);
                if ui.button("Cancel").clicked() {
                    keep = false;
                }
            });
        });
        let go = go && keep;
        Outcome { keep: keep && !go, cmds: go.then(|| Cmd::CreateNoteFromTemplate(Box::new(form.clone()))).into_iter().collect(), edit: None }
    }

    fn template_calls_dialog(
        &mut self,
        ctx: &Context,
        dir: &Path,
        package: &Option<String>,
        entry: &Entry,
        suggestions: &mut [Suggestion],
    ) -> Outcome {
        let enter = enter_pressed(ctx);
        let mut keep = true;
        let mut go = false;
        window("Import Typst Template").show(ctx, |ui| {
            ui.label(format!("{} has its own versions of these. Untick any the export shouldn't use:", entry.function.name));
            ui.add_space(6.0);
            for s in suggestions.iter_mut() {
                let what = match &s.kind {
                    Some(kind) => format!("{kind} callouts"),
                    None => "tables".to_string(),
                };
                ui.checkbox(&mut s.accept, format!("Use {} for {what}", s.function));
            }
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if ui.button("Save").clicked() || enter {
                    go = true;
                }
                if ui.button("Cancel").clicked() {
                    keep = false;
                }
            });
        });
        let mut cmds = Vec::new();
        if go {
            keep = false;
            cmds.push(Cmd::SaveTypstTemplate {
                dir: dir.to_path_buf(),
                package: package.clone(),
                entry: entry.clone(),
                calls: suggestions.to_vec(),
            });
        }
        Outcome { keep, cmds, edit: None }
    }

    fn diff_dialog(&mut self, ctx: &Context, title: &str, text: &str) -> Outcome {
        let c = self.chrome();
        let a = theme::accents(c.dark);
        let mut keep = true;
        egui::Window::new(title)
            .collapsible(false)
            .resizable(true)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .default_size(Vec2::new(720.0, 520.0))
            .show(ctx, |ui| {
                egui::ScrollArea::both().max_height(460.0).auto_shrink([false, false]).show(ui, |ui| {
                    for line in text.lines() {
                        let col = if line.starts_with("+++") || line.starts_with("---") || line.starts_with("diff ") || line.starts_with("index ") {
                            c.text_dim
                        } else if line.starts_with('+') {
                            a.green
                        } else if line.starts_with('-') {
                            a.red
                        } else if line.starts_with("@@") {
                            a.purple
                        } else {
                            c.text
                        };
                        ui.label(RichText::new(line).monospace().color(col));
                    }
                });
                if ui.button("Close").clicked() {
                    keep = false;
                }
            });
        Outcome::keep(keep)
    }

    fn confirm_delete_dialog(&mut self, ctx: &Context, path: &Path, files: Option<usize>) -> Outcome {
        let name = folder::name_of(path);
        let unsaved: Vec<String> =
            self.tabs_in(path).into_iter().filter_map(|id| self.doc_index(id)).filter(|i| self.docs[*i].dirty).map(|i| format!("\"{}\"", self.docs[i].title)).collect();
        let what = match files {
            None => format!("Move \"{name}\" to the {}?", folder::TRASH),
            Some(0) => format!("Move the empty folder \"{name}\" to the {}?", folder::TRASH),
            Some(1) => format!("Move the folder \"{name}\" and the file in it to the {}?", folder::TRASH),
            Some(n) if n >= MOST_COUNTED => format!("Move the folder \"{name}\" and everything in it, {MOST_COUNTED} files or more, to the {}?", folder::TRASH),
            Some(n) => format!("Move the folder \"{name}\" and the {n} files in it to the {}?", folder::TRASH),
        };
        let mut choice = 0;
        window("Delete").show(ctx, |ui| {
            ui.add(egui::Label::new(what).wrap());
            if !unsaved.is_empty() {
                let has = if unsaved.len() == 1 { "has" } else { "have" };
                ui.add_space(4.0);
                ui.add(egui::Label::new(format!("{} {has} changes that aren't saved.", unsaved.join(", "))).wrap());
            }
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if unsaved.is_empty() {
                    if ui.button("Delete").clicked() {
                        choice = 1;
                    }
                } else {
                    if ui.button("Save and Delete").clicked() {
                        choice = 2;
                    }
                    if ui.button("Delete Without Saving").clicked() {
                        choice = 1;
                    }
                }
                if ui.button("Cancel").clicked() {
                    choice = 3;
                }
            });
        });
        if choice == 1 || choice == 2 {
            self.delete_path(path, choice == 2);
        }
        Outcome::keep(choice == 0)
    }

    /// The notes whose links would change, before any of them does. Enter doesn't answer it, because it
    /// comes up a moment after the rename, when someone may be typing again.
    fn update_links_dialog(&mut self, ctx: &Context, plan: &[Rewrite]) -> Outcome {
        const MOST_NOTES: usize = 200;
        const MOST_LINKS: usize = 3;
        let c = self.chrome();
        let (can, cant) = (plan.iter().any(|r| r.can > 0), plan.iter().any(|r| !r.cant.is_empty()));
        let links = count(plan.iter().map(|r| r.can + r.cant.len()).sum(), "link");
        let mut choice = 0;
        window("Update Links").show(ctx, |ui| {
            ui.set_width(520.0);
            ui.label(self.moved_in_words());
            let need = format!("{links} in {} no longer lead to the same file.", count(plan.len(), "note"));
            let offer = match (can, cant) {
                (true, false) => " Pyroxene can change them in these notes:",
                (true, true) => " Pyroxene can change them, but for those in red:",
                (false, _) => "",
            };
            ui.add(egui::Label::new(need + offer).wrap());
            ui.add_space(8.0);
            egui::ScrollArea::vertical().max_height(360.0).show(ui, |ui| {
                for r in plan.iter().take(MOST_NOTES) {
                    let folder = r.path.parent().and_then(|d| d.strip_prefix(self.s.folder.as_ref()?).ok()).map(|d| d.to_string_lossy().replace('\\', "/"));
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(folder::name_of(&r.path)).family(bold()));
                        ui.label(RichText::new(folder.unwrap_or_default()).color(c.text_dim));
                        ui.label(RichText::new(count(r.can + r.cant.len(), "link")).color(c.text_dim));
                        if self.docs.iter().any(|d| d.dirty && d.path.as_ref() == Some(&r.path)) {
                            ui.label(RichText::new("not saved, so only its tab changes").color(c.text_dim));
                        }
                    });
                    for (old, new) in r.changes.iter().take(MOST_LINKS) {
                        let line = match new.as_ref().filter(|_| !r.cant.contains(old)) {
                            Some(new) => RichText::new(format!("{} → {}", old.text(), new.text())),
                            None => RichText::new(format!("{} stays as it is: the new name can't be written in this link", old.text())).color(c.error_red),
                        };
                        ui.add(egui::Label::new(line).truncate());
                    }
                    if r.changes.len() > MOST_LINKS {
                        ui.label(RichText::new(format!("and {} more", r.changes.len() - MOST_LINKS)).color(c.text_dim));
                    }
                    ui.add_space(6.0);
                }
                if plan.len() > MOST_NOTES {
                    ui.label(RichText::new(format!("and {}", count(plan.len() - MOST_NOTES, "more note"))).color(c.text_dim));
                }
            });
            if can && cant {
                ui.label(RichText::new("The links in red need changing by hand.").color(c.text_dim));
            }
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if can && ui.button("Update Links").clicked() {
                    choice = 1;
                }
                if ui.button(if can { "Leave Them" } else { "Close" }).clicked() {
                    choice = 2;
                }
            });
        });
        match choice {
            0 => {}
            1 => self.update_moved_links(plan),
            _ => self.relinker.clear(),
        }
        Outcome::keep(choice == 0)
    }

    /// Enter doesn't say yes here: the addresses are there to be read.
    fn other_computer_dialog(&mut self, ctx: &Context, paths: &[String], then: &Cmd) -> Outcome {
        let mut o = Outcome::keep(true);
        let export = matches!(then, Cmd::ExportTypst);
        let what = match (export, paths.len()) {
            (true, 1) => "This note lists a supporting note on another computer:",
            (true, _) => "This note lists supporting notes on another computer:",
            (false, _) => "This link leads to another computer:",
        };
        window("Another Computer").show(ctx, |ui| {
            ui.label(what);
            ui.add_space(4.0);
            egui::ScrollArea::vertical().max_height(200.0).show(ui, |ui| {
                for p in paths {
                    ui.add(egui::Label::new(RichText::new(plainly(p)).monospace()).wrap());
                }
            });
            ui.add_space(4.0);
            ui.add(egui::Label::new("Windows may sign in there with your account. Only go on if you know this computer.").wrap());
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if ui.button(if export { "Export" } else { "Open" }).clicked() {
                    o.keep = false;
                    o.cmds.push(Cmd::OnOtherComputer { paths: paths.to_vec(), then: Box::new(then.clone()) });
                }
                if ui.button("Cancel").clicked() {
                    o.keep = false;
                }
            });
        });
        o
    }

    fn confirm_undo_dialog(&mut self, ctx: &Context, root: &Path, rel: &str, state: git::FileState) -> Outcome {
        let c = self.chrome();
        let mut keep = true;
        let mut choice = 0;
        window("Undo Changes in Git").show(ctx, |ui| {
            ui.label(format!("Put {rel} back to how it was at the last commit?"));
            ui.label(RichText::new("What was changed since then is lost, and this can't be undone.").color(c.error_red));
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if ui.button("Undo Changes").clicked() {
                    choice = 1;
                }
                if ui.button("Cancel").clicked() {
                    choice = 2;
                }
            });
        });
        match choice {
            1 => {
                keep = false;
                self.git_undo(root, rel, state);
            }
            2 => keep = false,
            _ => {}
        }
        Outcome::keep(keep)
    }
}

/// The link fields as one line, with commas between them. While it's being typed in, the text itself is
/// kept, or the comma before the next name would vanish.
fn link_fields(ui: &mut egui::Ui, fields: &mut Vec<String>) {
    let id = egui::Id::new("link_fields");
    let typed: Option<String> = ui.data(|d| d.get_temp(id));
    let mut text = typed.unwrap_or_else(|| fields.join(", "));
    let resp = ui.add(egui::TextEdit::singleline(&mut text).id(id).hint_text("related"));
    if resp.changed() {
        *fields = text.split(',').map(|f| f.trim().to_string()).filter(|f| !f.is_empty()).collect();
    }
    // asked before `data_mut`, which holds the lock that this needs too
    let typing = resp.has_focus();
    ui.data_mut(|d| {
        if typing {
            d.insert_temp(id, text);
        } else {
            d.remove::<String>(id);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app_ui::tests::Window;
    use crate::links::Link;
    use crate::note_templates::{Given, Template};
    use crate::settings::Settings;

    /// One frame of the dialogs, with these input events.
    fn frame(app: &mut App, ctx: &Context, events: Vec<egui::Event>) {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1200.0, 900.0))),
            events,
            ..Default::default()
        };
        let _ = ctx.run_ui(input, |ui| app.dialogs(ui.ctx()));
    }

    /// A context with the app's fonts, which some dialogs use (the "bold" family).
    fn context() -> Context {
        let ctx = Context::default();
        crate::setup_fonts(&ctx);
        ctx
    }

    fn template_entry(name: &str) -> Entry {
        let function = crate::publish::import::Function {
            name: name.into(),
            fields: vec!["title".into()],
            takes_any: false,
            sets_up_page: true,
            positional: 1,
        };
        Entry { file: "t.typ".into(), function, example: None }
    }

    #[test]
    fn template_entry_dialog_saves_the_picked_function() {
        let (mut app, _) = app_with_a_doc();
        let ctx = context();
        let dir = std::env::temp_dir();
        let entries = vec![template_entry("one"), template_entry("two")];
        app.dialog = Some(Dialog::TemplateEntry { dir: dir.clone(), package: None, entries, pick: 1 });
        frame(&mut app, &ctx, vec![]);
        frame(&mut app, &ctx, vec![enter()]);
        assert!(app.dialog.is_none());
        match app.queue.as_slice() {
            [Cmd::UseTypstEntry { dir: d, package: None, entry }] => assert_eq!((d, entry.function.name.as_str()), (&dir, "two")),
            other => panic!("{other:?}"),
        }
    }

    fn listed(name: &str, place: Place) -> Listed {
        Listed { name: name.into(), json: Some(std::env::temp_dir().join(name).join("template.json")), place }
    }

    #[test]
    fn choose_template_dialog_uses_the_picked_one_and_can_export_after() {
        let (mut app, _) = app_with_a_doc();
        let ctx = context();
        let list = vec![listed("dagr", Place::Project), listed("policy", Place::Own)];
        app.dialog = Some(Dialog::ChooseTemplate { list, pick: 1, export_after: true });
        frame(&mut app, &ctx, vec![]);
        frame(&mut app, &ctx, vec![enter()]);
        assert!(app.dialog.is_none());
        match app.queue.as_slice() {
            [Cmd::SetTypstTemplate { json, export_after: true }] => assert_eq!(json, &listed("policy", Place::Own).json),
            other => panic!("{other:?}"),
        }
        // with nothing to choose from, Enter does nothing
        let (mut app, _) = app_with_a_doc();
        app.dialog = Some(Dialog::ChooseTemplate { list: Vec::new(), pick: 0, export_after: false });
        frame(&mut app, &ctx, vec![]);
        frame(&mut app, &ctx, vec![enter()]);
        assert!(app.dialog.is_some() && app.queue.is_empty());
    }

    #[test]
    fn new_from_template_dialog_creates_from_the_picked_one() {
        let (mut app, _) = app_with_a_doc();
        let ctx = context();
        let list = vec![listed("dagr", Place::Project), listed("policy", Place::Own)];
        app.dialog = Some(Dialog::NewFromTemplate { list, pick: 1 });
        frame(&mut app, &ctx, vec![]);
        frame(&mut app, &ctx, vec![enter()]);
        assert!(app.dialog.is_none());
        match app.queue.as_slice() {
            [Cmd::CreateFromTemplate { name, json }] => assert_eq!((name.as_str(), json), ("policy", &listed("policy", Place::Own).json)),
            other => panic!("{other:?}"),
        }
        // with nothing to choose from, Enter does nothing
        let (mut app, _) = app_with_a_doc();
        app.dialog = Some(Dialog::NewFromTemplate { list: Vec::new(), pick: 0 });
        frame(&mut app, &ctx, vec![]);
        frame(&mut app, &ctx, vec![enter()]);
        assert!(app.dialog.is_some() && app.queue.is_empty());
    }

    const TASK: &str = "---\npyroxene:\n  name: Task\n  folder: Tasks\n  ask:\n    status: [todo, doing, done]\n    owner: { hint: Who }\n---\n\
                        ---\nstatus: {{ status }}\nowner: {{ owner }}\n---\n\n# {{ title }}\n\n{{ cursor }}\n\n## Log\n";

    fn note_template(name: &str, text: &str) -> NoteTemplateRow {
        NoteTemplateRow { name: name.into(), path: std::env::temp_dir().join(name), place: Place::Project, template: Template::parse(name, text) }
    }

    /// A window with these note templates in its folder.
    fn with_templates(name: &str, templates: &[(&str, &str)]) -> Window {
        let mut w = Window::with(name, &["plan.md"]);
        let dir = crate::note_templates::project_dir(&w.dir);
        std::fs::create_dir_all(&dir).unwrap();
        for (file, text) in templates {
            std::fs::write(dir.join(file), text).unwrap();
        }
        w.frame(vec![]);
        w
    }

    fn ctrl_shift_n(w: &mut Window) -> Vec<(String, egui::Rect)> {
        let modifiers = egui::Modifiers { ctrl: true, command: true, shift: true, ..Default::default() };
        w.frame(vec![egui::Event::Key { key: egui::Key::N, physical_key: None, pressed: true, repeat: false, modifiers }]);
        w.frame(vec![]);
        w.frame(vec![])
    }

    /// With the keyboard alone: pick a template, type the title, and go on typing in the note.
    #[test]
    fn a_new_note_from_a_template_is_ready_to_type_in() {
        let mut w = with_templates("template-new", &[("a.md.j2", "{{ x"), ("task.md.j2", TASK), ("day.md.j2", "day\n")]);
        let drawn = ctrl_shift_n(&mut w);
        // the one with a mistake says what it is, and can't be picked
        assert!(drawn.iter().any(|(t, _)| t.starts_with("Line 1: ")), "{drawn:?}");
        assert!(matches!(w.app.dialog, Some(Dialog::PickNoteTemplate { pick: 1, .. })));
        for (key, want) in [(egui::Key::ArrowDown, 2), (egui::Key::ArrowDown, 1), (egui::Key::ArrowUp, 2)] {
            w.key(key);
            assert!(matches!(w.app.dialog, Some(Dialog::PickNoteTemplate { pick, .. }) if pick == want));
        }
        w.key(egui::Key::Enter);
        w.frame(vec![]);
        let drawn = w.frame(vec![]);
        Window::at(&drawn, "Type a title");
        // Enter does nothing until there is one
        w.key(egui::Key::Enter);
        w.frame(vec![]);
        assert!(matches!(w.app.dialog, Some(Dialog::NewNote(_))));
        w.typed("Oven drift");
        w.frame(vec![]);
        let drawn = w.frame(vec![]);
        Window::at(&drawn, "Saves as Tasks/Oven drift.md");
        w.click(Window::at(&drawn, "doing"), egui::PointerButton::Primary);
        assert!(w.app.dialog.is_some());
        w.key(egui::Key::Enter);
        w.frame(vec![]);
        w.frame(vec![]);
        assert!(w.app.dialog.is_none());
        w.typed("now");
        let d = &w.app.docs[w.app.active.unwrap()];
        assert_eq!(d.path, Some(w.dir.join("Tasks").join("Oven drift.md")));
        assert_eq!(d.text, "---\nstatus: doing\nowner:\n---\n\n# Oven drift\n\nnow\n\n## Log\n");
        assert_eq!(std::fs::read_to_string(d.path.as_ref().unwrap()).unwrap(), d.text.replace("now", ""));
    }

    /// With a document open, its editor kept the keyboard: a dialog's text went into the document.
    #[test]
    fn a_dialog_takes_the_keyboard_and_gives_it_back() {
        let mut w = with_templates("dialog-keys", &[("task.md.j2", TASK), ("day.md.j2", "day\n")]);
        w.app.open_path(&w.dir.join("plan.md"));
        w.frame(vec![]);
        w.typed("a");
        assert_eq!(w.app.docs[0].text.replace('a', ""), "text\n");
        let before = w.app.docs[0].text.clone();
        assert!(before.contains('a'), "the editor has the keyboard");
        // Go to Line, then Escape
        w.app.queue.push(Cmd::GotoLine);
        w.frame(vec![]);
        w.frame(vec![]);
        w.typed("7");
        assert!(matches!(&w.app.dialog, Some(Dialog::GotoLine(t)) if t == "7"));
        w.key(egui::Key::Escape);
        w.frame(vec![]);
        assert_eq!((w.app.dialog.is_none(), &w.app.docs[0].text), (true, &before));
        w.typed("b");
        assert!(w.app.docs[0].text.contains('b'), "it's back in the editor");
        // the whole way to a new note, with the other one left alone
        let before = w.app.docs[0].text.clone();
        ctrl_shift_n(&mut w);
        w.key(egui::Key::ArrowDown);
        w.key(egui::Key::Enter);
        w.frame(vec![]);
        w.frame(vec![]);
        w.typed("Oven");
        w.key(egui::Key::Enter);
        w.frame(vec![]);
        w.frame(vec![]);
        w.typed("now");
        assert_eq!(w.app.docs[0].text, before);
        assert_eq!((w.app.docs[1].title.as_str(), w.app.docs[1].text.contains("now")), ("Oven.md", true));
    }

    /// The questions come back, with the answers, when the note can't be made.
    #[test]
    fn a_note_that_cant_be_made_keeps_its_answers() {
        let mut w = with_templates("template-cant", &[("task.md.j2", TASK)]);
        std::fs::write(w.dir.join("Tasks"), "a file where the folder should be").unwrap();
        ctrl_shift_n(&mut w);
        // the only template, so there's nothing to pick
        assert!(matches!(w.app.dialog, Some(Dialog::NewNote(_))));
        w.typed("Oven");
        w.key(egui::Key::Enter);
        w.frame(vec![]);
        let drawn = w.frame(vec![]);
        assert!(drawn.iter().any(|(t, _)| t.starts_with("Couldn't make the folder")), "{drawn:?}");
        Window::at(&drawn, "Oven");
        std::fs::remove_file(w.dir.join("Tasks")).unwrap();
        w.key(egui::Key::Enter);
        w.frame(vec![]);
        assert!(w.app.dialog.is_none() && w.dir.join("Tasks").join("Oven.md").is_file());
        // Escape leaves without making anything
        ctrl_shift_n(&mut w);
        w.typed("Other");
        w.key(egui::Key::Escape);
        w.frame(vec![]);
        assert!(w.app.dialog.is_none() && !w.dir.join("Tasks").join("Other.md").exists());
    }

    /// From an empty list to a note made with a template of one's own, and then changing that template.
    #[test]
    fn a_template_can_be_added_and_changed() {
        let mut w = Window::with("template-add", &["plan.md"]);
        let own = w.dir.join("own");
        w.app.own_templates = Some(own.clone());
        let drawn = ctrl_shift_n(&mut w);
        w.click(Window::at(&drawn, "New Template..."), egui::PointerButton::Primary);
        w.typed("Visit");
        w.key(egui::Key::Enter);
        w.frame(vec![]);
        let file = crate::note_templates::project_dir(&w.dir).join("Visit.md.j2");
        let active = |w: &Window| w.app.docs[w.app.active.unwrap()].path.clone();
        assert_eq!((w.app.dialog.is_none(), active(&w)), (true, Some(file.clone())));
        ctrl_shift_n(&mut w);
        assert!(matches!(&w.app.dialog, Some(Dialog::NewNote(f)) if f.name() == "Visit"));
        w.key(egui::Key::Escape);
        // the same name again: it says so, and it can be made for every folder instead
        w.app.queue.push(Cmd::NewNoteTemplate);
        w.frame(vec![]);
        w.frame(vec![]);
        w.typed("Visit");
        w.key(egui::Key::Enter);
        w.frame(vec![]);
        let drawn = w.frame(vec![]);
        assert!(drawn.iter().any(|(t, _)| t.starts_with("There's already a template")), "{drawn:?}");
        w.click(Window::at(&drawn, "Every folder, only for me"), egui::PointerButton::Primary);
        w.key(egui::Key::Enter);
        w.frame(vec![]);
        assert_eq!(active(&w), Some(own.join("notes").join("Visit.md.j2")));
        // Edit opens a template, also one with a mistake in it
        std::fs::write(&file, "{{ x").unwrap();
        w.app.docs.clear();
        w.app.active = None;
        let drawn = ctrl_shift_n(&mut w);
        w.click(Window::at(&drawn, "Edit"), egui::PointerButton::Primary);
        assert_eq!((w.app.dialog.is_none(), active(&w)), (true, Some(file)));
    }

    fn suggestion(kind: &str, function: &str) -> Suggestion {
        Suggestion { call: "callout".into(), kind: Some(kind.into()), function: function.into(), accept: true }
    }

    #[test]
    fn template_calls_dialog_saves_only_the_ticked_suggestions() {
        let (mut app, _) = app_with_a_doc();
        let ctx = context();
        let mut suggestions = vec![suggestion("warning", "t-warning"), suggestion("tip", "t-tip")];
        suggestions[1].accept = false;
        app.dialog = Some(Dialog::TemplateCalls { dir: std::env::temp_dir(), package: None, entry: template_entry("doc"), suggestions });
        frame(&mut app, &ctx, vec![]);
        frame(&mut app, &ctx, vec![enter()]);
        assert!(app.dialog.is_none());
        match app.queue.as_slice() {
            [Cmd::SaveTypstTemplate { calls, .. }] => {
                assert_eq!(calls.iter().map(|s| (s.function.as_str(), s.accept)).collect::<Vec<_>>(), [("t-warning", true), ("t-tip", false)])
            }
            other => panic!("{other:?}"),
        }
    }

    fn enter() -> egui::Event {
        egui::Event::Key { key: egui::Key::Enter, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() }
    }

    /// An app with one document, "notes", that has unsaved changes. Returns its id.
    fn app_with_a_doc() -> (App, u64) {
        let mut app = App::with_settings(Settings::default(), None);
        app.new_doc("notes\n".into(), None);
        let d = app.docs.last_mut().unwrap();
        d.title = "notes".into();
        d.dirty = true;
        let id = d.id;
        (app, id)
    }

    #[test]
    fn hidden_characters_in_an_address_are_written_out() {
        assert_eq!(plainly("\\\\server\\é b\u{202e}dm.x\n"), "\\\\server\\é b\\u{202e}dm.x\\u{a}");
    }

    /// Finishing a merge in the window: first it says what to fix, then the merge's own files can't be left out.
    #[test]
    fn a_merge_is_finished_in_the_commit_dialog() {
        if !git::available() {
            return;
        }
        let (dir, _) = git::tests::stopped_merge("merge-dialog");
        let mut w = Window::with("merge-dialog", &["x.md"]);
        w.app.s.folder = Some(dir.clone());
        w.app.queue.push(Cmd::GitCommit);
        w.frame(vec![]);
        assert!(matches!(&w.app.dialog, Some(Dialog::Info(_, text)) if text.contains("oven.md")));

        w.app.dialog = None;
        std::fs::write(dir.join("oven.md"), "195 °C\n").unwrap();
        w.app.queue.push(Cmd::GitCommit);
        w.frame(vec![]);
        let drawn = w.frame(vec![]);
        assert!(!drawn.iter().any(|(t, _)| t == "Pull"), "Git can't pull in a merge");
        let ticked = |w: &Window| match &w.app.dialog {
            Some(Dialog::GitCommit { files, message, merge: true, .. }) => {
                assert_eq!(message, "Merge branch 'other'");
                let mut names: Vec<_> = files.iter().filter(|(_, on)| *on).map(|(c, _)| c.rel.clone()).collect();
                names.sort();
                names
            }
            _ => panic!("no commit dialog"),
        };
        assert_eq!(ticked(&w), ["added.md", "old.md", "oven.md"]);
        w.click(Window::at(&drawn, "All"), egui::PointerButton::Primary);
        assert_eq!(ticked(&w).len(), 5);
        w.click(Window::at(&drawn, "None"), egui::PointerButton::Primary);
        assert_eq!(ticked(&w), ["added.md", "old.md", "oven.md"]);

        w.click(Window::at(&drawn, "Commit"), egui::PointerButton::Primary);
        let began = std::time::Instant::now();
        while git::merging(&dir).is_some() && began.elapsed().as_secs() < 20 {
            std::thread::sleep(std::time::Duration::from_millis(20));
            w.frame(vec![]);
        }
        assert_eq!(git::merging(&dir), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// One of every kind of dialog.
    fn every_dialog(doc: u64) -> Vec<Dialog> {
        let root = std::env::temp_dir();
        let change = git::Change { path: root.join("a.md"), rel: "a.md".into(), state: git::FileState::Modified, staged: false, unstaged: true };
        let all = vec![
            Dialog::Link { text: String::new(), url: String::new() },
            Dialog::Image { alt: String::new(), url: String::new() },
            Dialog::Code { lang: String::new() },
            Dialog::Table { rows: 3, cols: 3 },
            Dialog::GotoLine(String::new()),
            Dialog::SaveSearch { name: String::new(), query: "oven".into(), old: None },
            Dialog::SaveSearch { name: "Ovens".into(), query: "oven".into(), old: Some("Ovens".into()) },
            Dialog::DeleteSearch("Ovens".into()),
            Dialog::MoveNotes(Box::new(Moving::example(&root, &["Tasks/a.md", "b.md"], &["Tasks"]))),
            Dialog::MoveNotes(Box::new(Moving::example(&root, &[], &[]))),
            Dialog::Settings,
            Dialog::Shortcuts,
            Dialog::About,
            Dialog::Info("Title".into(), "Message".into()),
            Dialog::ConfirmClose(doc),
            Dialog::ChangedOnDisk(doc),
            Dialog::SaveAsUtf8 { doc, over: false },
            Dialog::ConfirmExit,
            Dialog::ConfirmDelete { path: root.join("a.md"), files: None },
            Dialog::ConfirmDelete { path: root.join("Notes"), files: Some(3) },
            Dialog::OtherComputer { paths: vec![r"\\server\share\x.md".into()], then: Box::new(Cmd::ExportTypst) },
            Dialog::UpdateLinks(vec![Rewrite {
                path: root.join("a.md"),
                changes: vec![(Link::Note("b".into()), Some(Link::Note("c".into()))), (Link::Url("b.md".into()), None)],
                can: 1,
                cant: vec![Link::Url("b.md".into())],
            }]),
            Dialog::Recover { found: vec![Found::example("notes.md"), Found::example("todo.md")], sure: Some(1) },
            Dialog::GitCommit { root: root.clone(), files: vec![(change.clone(), true)], message: String::new(), merge: false },
            Dialog::GitCommit { root: root.clone(), files: vec![(git::Change { staged: true, ..change }, true)], message: "Merge".into(), merge: true },
            Dialog::GitClone { url: String::new(), path: String::new() },
            Dialog::GitRemote(String::new()),
            Dialog::GitBranch(String::new()),
            Dialog::Diff { title: "Diff".into(), text: "@@ -1 +1 @@\n-old\n+new\n".into() },
            Dialog::ConfirmUndo { root: root.clone(), rel: "a.md".into(), state: git::FileState::Modified },
            Dialog::TemplateEntry { dir: root.clone(), package: None, entries: vec![template_entry("one"), template_entry("two")], pick: 0 },
            Dialog::TemplateCalls { dir: root.clone(), package: None, entry: template_entry("doc"), suggestions: vec![suggestion("warning", "t-warning")] },
            Dialog::ChooseTemplate { list: vec![listed("dagr", Place::Project), listed("policy", Place::Linked)], pick: 0, export_after: false },
            Dialog::ChooseTemplate { list: Vec::new(), pick: 0, export_after: true },
            Dialog::NewFromTemplate { list: vec![listed("dagr", Place::Project)], pick: 0 },
            Dialog::NewFromTemplate { list: Vec::new(), pick: 0 },
            Dialog::PickNoteTemplate { list: vec![note_template("Task", TASK), note_template("Broken", "{{ x")], pick: 0, title: String::new() },
            Dialog::PickNoteTemplate { list: Vec::new(), pick: 0, title: String::new() },
            Dialog::NewNoteTemplate { name: String::new(), place: Place::Project, problem: Some("Already here".into()) },
            Dialog::NewNote(Box::new(Form::new(note_template("Task", TASK).template.unwrap(), Given::now(None), root.clone(), root.clone(), "Oven"))),
        ];
        // Doesn't compile if a kind of dialog is added but not listed here. Add it above too.
        for d in &all {
            match d {
                Dialog::Link { .. } | Dialog::Image { .. } | Dialog::Code { .. } | Dialog::Table { .. } | Dialog::GotoLine(_)
                | Dialog::SaveSearch { .. } | Dialog::DeleteSearch(_) | Dialog::MoveNotes(_) | Dialog::Settings | Dialog::Shortcuts | Dialog::About | Dialog::Info(..) | Dialog::ConfirmClose(_)
                | Dialog::ChangedOnDisk(_) | Dialog::SaveAsUtf8 { .. } | Dialog::ConfirmExit | Dialog::ConfirmDelete { .. } | Dialog::OtherComputer { .. } | Dialog::UpdateLinks(_) | Dialog::Recover { .. } | Dialog::GitCommit { .. } | Dialog::GitClone { .. }
                | Dialog::GitRemote(_) | Dialog::GitBranch(_) | Dialog::Diff { .. } | Dialog::ConfirmUndo { .. }
                | Dialog::TemplateEntry { .. } | Dialog::TemplateCalls { .. } | Dialog::ChooseTemplate { .. }
                | Dialog::NewFromTemplate { .. } | Dialog::PickNoteTemplate { .. } | Dialog::NewNoteTemplate { .. } | Dialog::NewNote(_) => {}
            }
        }
        all
    }

    /// The About dialog shows the copyright, the no-warranty notice and the licence (GPL section
    /// 5(d)), and says exported documents are yours (LICENSING.md's additional permission).
    #[test]
    fn about_shows_the_licence_notices() {
        let mut app = App::with_settings(Settings::default(), None);
        app.dialog = Some(Dialog::About);
        let ctx = context();
        let input = || egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1200.0, 900.0))), ..Default::default() };
        // the window sizes itself on the first frame and is drawn on the next
        let _ = ctx.run_ui(input(), |ui| app.dialogs(ui.ctx()));
        let out = ctx.run_ui(input(), |ui| app.dialogs(ui.ctx()));
        let shown: Vec<String> = out
            .shapes
            .iter()
            .filter_map(|c| match &c.shape {
                egui::Shape::Text(t) => Some(t.galley.text().to_string()),
                _ => None,
            })
            .collect();
        for wanted in [LEGAL_NOTICE, "GNU GPL version 3 or later", EXPORT_NOTICE, "File icons: Material Icon Theme by Material Extensions (MIT).",
            "Toolbar icons: Lucide by Lucide Icons and Contributors (ISC).",
        ] {
            assert!(shown.iter().any(|s| s == wanted), "{wanted:?} isn't shown; shown: {shown:?}");
        }
        assert!(LEGAL_NOTICE.contains("Copyright") && LEGAL_NOTICE.contains("NO WARRANTY"));
    }

    #[test]
    fn about_opens_the_third_party_licences() {
        let (mut app, _) = app_with_a_doc();
        let ctx = context();
        app.dialog = Some(Dialog::About);
        frame(&mut app, &ctx, vec![]);
        let out = ctx.run_ui(egui::RawInput::default(), |ui| app.dialogs(ui.ctx()));
        let button = out.shapes.iter().find_map(|c| match &c.shape {
            egui::Shape::Text(t) if t.galley.text() == "Third-party licences" => Some(t.visual_bounding_rect().center()),
            _ => None,
        });
        let pos = button.expect("the button is shown");
        let press = |pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
        frame(&mut app, &ctx, vec![egui::Event::PointerMoved(pos)]);
        frame(&mut app, &ctx, vec![press(true)]);
        frame(&mut app, &ctx, vec![press(false)]);
        assert!(matches!(app.queue.as_slice(), [Cmd::ThirdPartyLicences]));
        assert!(matches!(app.dialog, Some(Dialog::About)), "About stays open");
    }

    #[test]
    fn every_dialog_draws_and_stays_open_until_answered() {
        let (_, doc) = app_with_a_doc();
        for dialog in every_dialog(doc) {
            let (mut app, _) = app_with_a_doc();
            let ctx = context();
            let kind = std::mem::discriminant(&dialog);
            app.docs[0].not_utf8 = matches!(dialog, Dialog::SaveAsUtf8 { .. }).then_some(NotUtf8::Damaged);
            app.dialog = Some(dialog);
            for _ in 0..3 {
                frame(&mut app, &ctx, vec![]);
            }
            let still = app.dialog.as_ref().map(std::mem::discriminant);
            assert_eq!(still, Some(kind), "a dialog closed or changed without any input");
            assert!(app.queue.is_empty(), "a dialog queued a command without any input");
            assert_eq!(app.docs.len(), 1);
            assert_eq!(app.docs[0].text, "notes\n");
        }
    }

    #[test]
    fn enter_in_go_to_line_queues_the_line() {
        let (mut app, _) = app_with_a_doc();
        let ctx = context();
        app.dialog = Some(Dialog::GotoLine("12".into()));
        frame(&mut app, &ctx, vec![]);
        frame(&mut app, &ctx, vec![enter()]);
        assert!(app.dialog.is_none());
        assert!(matches!(app.queue.as_slice(), [Cmd::GotoLineNumber(12)]));
    }

    #[test]
    fn enter_in_insert_link_edits_the_document() {
        let (mut app, _) = app_with_a_doc();
        let ctx = context();
        app.dialog = Some(Dialog::Link { text: "docs".into(), url: "https://example.com".into() });
        frame(&mut app, &ctx, vec![]);
        frame(&mut app, &ctx, vec![enter()]);
        assert!(app.dialog.is_none());
        assert!(app.docs[0].text.contains("[docs](https://example.com)"), "{:?}", app.docs[0].text);
    }

    #[test]
    fn a_dialog_for_a_closed_document_closes_itself() {
        let (mut app, doc) = app_with_a_doc();
        let ctx = context();
        for dialog in [Dialog::ConfirmClose(doc + 1000), Dialog::ChangedOnDisk(doc + 1000), Dialog::SaveAsUtf8 { doc: doc + 1000, over: false }] {
            app.dialog = Some(dialog);
            frame(&mut app, &ctx, vec![]);
            assert!(app.dialog.is_none());
            assert_eq!(app.docs.len(), 1);
        }
    }

    /// Cancel leaves the file alone, and "Save as UTF-8" converts it. The status bar says which it is.
    #[test]
    fn a_file_in_an_old_encoding_is_converted_from_the_dialog() {
        use crate::app_ui::tests::Window;
        let mut w = Window::with("old-encoding", &["old.md"]);
        let file = w.dir.join("old.md");
        std::fs::write(&file, b"caf\xe9\n").unwrap();
        w.app.open_path(&file);
        for (button, bytes, encoding) in [("Cancel", &b"caf\xe9\n"[..], "Windows-1252"), ("Save as UTF-8", "caf\u{e9}\n".as_bytes(), "UTF-8")] {
            w.app.queue.push(Cmd::Save);
            for _ in 0..3 {
                w.frame(vec![]);
            }
            let drawn = w.frame(vec![]);
            Window::at(&drawn, "Windows-1252");
            let drawn = w.click(Window::at(&drawn, button), egui::PointerButton::Primary);
            assert!(w.app.dialog.is_none(), "{button}");
            assert_eq!(std::fs::read(&file).unwrap(), bytes, "{button}");
            Window::at(&drawn, encoding);
        }
    }

    /// The list of notes to move only draws the rows in view, so their height has to be right.
    #[test]
    fn a_long_list_of_notes_can_be_scrolled_to_its_end() {
        let mut w = Window::with("move-long", &["a.md"]);
        let names: Vec<String> = (0..400).map(|n| format!("note {n}.md")).collect();
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        w.app.dialog = Some(Dialog::MoveNotes(Box::new(Moving::example(&w.dir, &names, &["Done"]))));
        w.frame(vec![]);
        w.frame(vec![]);
        let drawn = w.frame(vec![]);
        let (one, two) = (Window::at(&drawn, "note 1.md"), Window::at(&drawn, "note 2.md"));
        let row = w.ctx.global_style().spacing.interact_size.y + w.ctx.global_style().spacing.item_spacing.y;
        assert!((two.y - one.y - row).abs() < 0.6, "{} isn't {row}", two.y - one.y);
        w.frame(vec![egui::Event::PointerMoved(one)]);
        let wheel = egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: egui::vec2(0.0, -50_000.0), phase: egui::TouchPhase::Move, modifiers: Default::default() };
        w.frame(vec![wheel]);
        for _ in 0..60 {
            w.frame(vec![]);
        }
        Window::at(&w.frame(vec![]), "note 399.md");
    }

    /// The comma stays while the next name is typed.
    #[test]
    fn link_fields_are_typed_with_commas() {
        let mut w = crate::app_ui::tests::Window::with("link-fields", &["a.md"]);
        w.app.dialog = Some(Dialog::Settings);
        w.frame(vec![]);
        w.frame(vec![]);
        let id = egui::Id::new("link_fields");
        w.ctx.memory_mut(|m| m.request_focus(id));
        crate::app::set_sel(&w.ctx, id, (7, 7));
        w.frame(vec![]);
        for t in [",", " ", "s", "o", "urce"] {
            w.typed(t);
        }
        assert_eq!(w.app.s.link_fields, ["related", "source"]);
    }
}
