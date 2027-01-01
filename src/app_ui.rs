//! The main toolbar (main menu, folder and branch widgets, command search, window commands), the
//! editor's formatting toolbar, the tool strip on the left, and the sidebar island (folder browser,
//! outline, search). The look follows JetBrains' "Islands": rounded panels on a darker frame, line
//! icons, and no boxes around things that aren't fields.

use crate::app::*;
use crate::code_colours::Language;
use crate::file_icons;
use crate::folder;
use crate::fonts::bold;
use crate::git;
use crate::markup::MarkupAction;
use crate::preview;
use crate::theme::{self, Chrome};
use crate::ui_icons;
use egui::{Align, Align2, Color32, Context, FontId, Id, Key, Layout, Rect, RichText, Sense, Stroke, Ui, Vec2};
use std::path::Path;

/// How big a file or folder icon is in the folder browser, in points.
const ICON_SIZE: f32 = 16.0;

/// An icon at rest is a little dimmer than text; hovered or turned on, it's as bright.
pub(crate) fn icon_color(c: &Chrome, lit: bool) -> Color32 {
    if lit { c.text } else { c.text.gamma_multiply(0.72) }
}

/// A frameless icon button, `icon` points square with 6 points of room around it: a rounded fill
/// when hovered, and the focus colour behind it when it's turned `on`.
pub(crate) fn icon_button(ui: &mut Ui, icons: &mut ui_icons::Textures, c: &Chrome, name: &'static str, icon: f32, on: bool, tip: &str) -> egui::Response {
    let (r, resp) = ui.allocate_exact_size(Vec2::splat(icon + 12.0), Sense::click());
    let x = theme::chrome_extra(c.dark);
    if on {
        ui.painter().rect_filled(r, 6.0, x.focus.gamma_multiply(0.45));
    } else if resp.hovered() {
        ui.painter().rect_filled(r, 6.0, x.hover);
    }
    icons.paint(ui, name, r.center(), icon, icon_color(c, on || resp.hovered()));
    resp.on_hover_text(tip)
}

/// A rounded, frameless button for the main toolbar's widgets: an optional badge (a coloured square
/// with letters) or icon, the text, and a chevron to say it opens a menu.
fn pill(ui: &mut Ui, icons: &mut ui_icons::Textures, c: &Chrome, badge: Option<&str>, icon: Option<&'static str>, text: &str, strong: bool) -> egui::Response {
    let x = theme::chrome_extra(c.dark);
    let font = if strong { FontId::new(13.5, bold()) } else { FontId::proportional(13.5) };
    let galley = ui.fonts_mut(|f| f.layout_no_wrap(text.to_string(), font, c.text));
    let lead = if badge.is_some() { 26.0 } else if icon.is_some() { 22.0 } else { 0.0 };
    let w = 8.0 + lead + galley.size().x + 6.0 + 12.0 + 8.0;
    let (r, resp) = ui.allocate_exact_size(Vec2::new(w, 28.0), Sense::click());
    if resp.hovered() || egui::Popup::is_id_open(ui.ctx(), egui::Popup::default_response_id(&resp)) {
        ui.painter().rect_filled(r, 6.0, x.hover);
    }
    let mut at = r.left() + 8.0;
    if let Some(b) = badge {
        let sq = Rect::from_min_size(egui::pos2(at, r.center().y - 10.0), Vec2::splat(20.0));
        ui.painter().rect_filled(sq, 5.0, x.focus);
        ui.painter().text(sq.center(), Align2::CENTER_CENTER, b, FontId::new(10.5, bold()), Color32::WHITE);
    } else if let Some(name) = icon {
        icons.paint(ui, name, egui::pos2(at + 8.0, r.center().y), 16.0, icon_color(c, true));
    }
    at += lead;
    ui.painter().galley(egui::pos2(at, r.center().y - galley.size().y / 2.0), galley, c.text);
    icons.paint(ui, "chevron-down", egui::pos2(r.right() - 14.0, r.center().y), 12.0, icon_color(c, false));
    resp
}

/// Two letters for a folder's badge, the way JetBrains shows a project: the first letters of its
/// first two words ("Tool Shed" → "TS"), or its first two letters ("pyroxene" → "PY").
pub(crate) fn initials(name: &str) -> String {
    let words: Vec<&str> = name.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
    let letters: String = match words.as_slice() {
        [] => "?".into(),
        [one] => one.chars().take(2).collect(),
        [a, b, ..] => a.chars().take(1).chain(b.chars().take(1)).collect(),
    };
    letters.to_uppercase()
}

/// A folder's own name, for the main toolbar and the breadcrumbs. A path such as "." or "/" has
/// none, so then it's the name of the folder it stands for, or failing that the path itself.
pub(crate) fn folder_name(p: &Path) -> String {
    let named = p.file_name().map(|n| n.to_string_lossy().into_owned());
    named.or_else(|| std::fs::canonicalize(p).ok()?.file_name().map(|n| n.to_string_lossy().into_owned())).unwrap_or_else(|| p.display().to_string())
}

/// The menu items that make something in `dir`.
fn new_items(ui: &mut Ui, q: &mut Vec<Cmd>, dir: &Path) {
    if ui.button("New Note").clicked() {
        q.push(Cmd::NewNote(Some(dir.to_path_buf())));
        ui.close();
    }
    if ui.button("New Folder").clicked() {
        q.push(Cmd::NewFolder(Some(dir.to_path_buf())));
        ui.close();
    }
}

/// A thin upright line between groups of buttons.
fn divider(ui: &mut Ui, c: &Chrome) {
    ui.add_space(3.0);
    let (r, _) = ui.allocate_exact_size(Vec2::new(1.0, 18.0), Sense::hover());
    ui.painter().rect_filled(r, 0.0, c.island_border);
    ui.add_space(3.0);
}

/// Fills an island: the rounded panel the sidebar or the editor sits in.
pub(crate) fn island_fill(ui: &Ui, rect: Rect, fill: Color32) {
    ui.painter().rect_filled(rect, theme::ISLAND_RADIUS, fill);
}

/// Rounds the island's corners off over whatever its content drew there, then draws its hairline
/// edge. Content such as the preview paints square backgrounds, so the corners are cut afterwards: a
/// wide stroke in the frame's colour, clipped to the island, whose inner edge is the rounded corner.
pub(crate) fn island_edge(ui: &Ui, rect: Rect, c: &Chrome) {
    let r = theme::ISLAND_RADIUS as f32;
    let w = 8.0; // wide enough to reach the square corner: r + w >= r * sqrt(2)
    let p = ui.painter().with_clip_rect(rect);
    p.rect_stroke(rect.expand(w / 2.0), r + w / 2.0, Stroke::new(w, c.frame), egui::StrokeKind::Middle);
    p.rect_stroke(rect, r, Stroke::new(1.0_f32, c.island_border), egui::StrokeKind::Inside);
}

impl App {
    /// The bar across the top: the main menu, the folder and the Git branch on the left; command
    /// search and the window's commands on the right.
    pub(crate) fn main_toolbar(&mut self, ui: &mut Ui, ctx: &Context) {
        let c = self.chrome();
        ui.horizontal_centered(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            let r = icon_button(ui, &mut self.ui_icons, &c, "menu", 16.0, false, "Main menu");
            egui::Popup::menu(&r).show(|ui| self.main_menu(ui));
            ui.add_space(4.0);

            // the folder, as JetBrains shows the project
            let folder_name = self.s.folder.as_deref().map(folder_name);
            let label = folder_name.clone().unwrap_or_else(|| "Open Folder".into());
            let badge = folder_name.as_deref().map(initials);
            let r = pill(ui, &mut self.ui_icons, &c, badge.as_deref(), badge.is_none().then_some("folder-open"), &label, true);
            let r = match &self.s.folder {
                Some(p) => r.on_hover_text(p.display().to_string()),
                None => r.on_hover_text("Open a folder of notes"),
            };
            let recent = self.s.recent_folders.clone();
            egui::Popup::menu(&r).width(280.0).show(|ui| {
                if ui.button("Open Folder...").clicked() {
                    self.queue.push(Cmd::OpenFolder);
                }
                if ui.button("New Document").clicked() {
                    self.queue.push(Cmd::New);
                }
                if !recent.is_empty() {
                    ui.separator();
                    ui.label(RichText::new("Recent folders").size(12.0).color(c.text_dim));
                    for p in recent.iter().take(10) {
                        let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| p.display().to_string());
                        if ui.button(name).on_hover_text(p.display().to_string()).clicked() {
                            self.queue.push(Cmd::SetFolder(p.clone()));
                        }
                    }
                }
            });

            // the Git branch, with everything Git can do
            let in_repo = self.git.root.is_some();
            let branch = self.git.branch.clone().unwrap_or_else(|| if in_repo { "Git".into() } else { "Version control".into() });
            let changed = self.git.files.len();
            let r = pill(ui, &mut self.ui_icons, &c, None, Some("git-branch"), &branch, false);
            let r = if changed > 0 { r.on_hover_text(format!("{changed} changed file{}", if changed == 1 { "" } else { "s" })) } else { r };
            egui::Popup::menu(&r).width(260.0).show(|ui| {
                let mut item = |ui: &mut Ui, label: &str, key: &str, cmd: Cmd| {
                    if ui.add(egui::Button::new(label).shortcut_text(key)).clicked() {
                        self.queue.push(cmd);
                    }
                };
                if in_repo {
                    item(ui, "Commit...", "Alt+G", Cmd::GitCommit);
                    item(ui, "Pull", "", Cmd::GitPull);
                    item(ui, "Push", "", Cmd::GitPush);
                    ui.separator();
                    item(ui, "Show Changes Since Last Commit", "", Cmd::GitDiff(None));
                    item(ui, "Undo Changes...", "", Cmd::GitUndo(None));
                    ui.separator();
                    item(ui, "New Branch...", "", Cmd::GitBranch);
                    item(ui, "Add Remote...", "", Cmd::GitRemote);
                } else {
                    item(ui, "Create Git Repository Here", "", Cmd::GitInit);
                }
                item(ui, "Clone Repository...", "", Cmd::GitClone);
            });

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                self.window_commands(ui);
                ui.add_space(8.0);
                self.palette_box(ui, ctx);
            });
        });
    }

    /// Everything the old menu bar held, as one menu behind the main toolbar's ☰ button.
    fn main_menu(&mut self, ui: &mut Ui) {
        let q = &mut self.queue;
        let s = &self.s;
        let in_repo = self.git.root.is_some();
        ui.set_min_width(180.0);
        let item = |ui: &mut Ui, q: &mut Vec<Cmd>, label: &str, key: &str, cmd: Cmd| {
            if ui.add(egui::Button::new(label).shortcut_text(key)).clicked() {
                q.push(cmd);
                ui.close();
            }
        };
        ui.menu_button("File", |ui| {
            ui.set_min_width(230.0);
            item(ui, q, "New", "Ctrl+N", Cmd::New);
            item(ui, q, "New from Typst Template...", "", Cmd::NewFromTemplate);
            if s.folder.is_some() {
                item(ui, q, "New Note in Folder", "", Cmd::NewNote(None));
                item(ui, q, "New Note from Template...", "Ctrl+Shift+N", Cmd::NoteFromTemplate(String::new()));
                item(ui, q, "New Note Template...", "", Cmd::NewNoteTemplate);
                item(ui, q, "New Folder", "", Cmd::NewFolder(None));
            }
            item(ui, q, "Open...", "Ctrl+O", Cmd::Open);
            item(ui, q, "Open Folder...", "", Cmd::OpenFolder);
            item(ui, q, "Go to File...", "Ctrl+P", Cmd::QuickOpen);
            ui.menu_button("Recent Files", |ui| {
                if s.recent_files.is_empty() {
                    ui.label(RichText::new("No recent files").italics());
                }
                for p in s.recent_files.iter().take(12) {
                    if ui.button(p.display().to_string()).clicked() {
                        q.push(Cmd::OpenPath(p.clone()));
                        ui.close();
                    }
                }
            });
            ui.separator();
            item(ui, q, "Save", "Ctrl+S", Cmd::Save);
            item(ui, q, "Save As...", "Ctrl+Shift+S", Cmd::SaveAs);
            item(ui, q, "Save All", "Alt+Shift+S", Cmd::SaveAll);
            item(ui, q, "Rename...", "F2", Cmd::RenamePath(None));
            item(ui, q, "Delete...", "", Cmd::DeletePath(None));
            item(ui, q, "Save As HTML...", "", Cmd::SaveHtml);
            item(ui, q, "Export to Typst...", "", Cmd::ExportTypst);
            item(ui, q, "Import Typst Template...", "", Cmd::ImportTypstTemplate);
            ui.separator();
            item(ui, q, "Commit to Git...", "Alt+G", Cmd::GitCommit);
            ui.separator();
            item(ui, q, "Close Document", "Ctrl+W", Cmd::Close);
            item(ui, q, "Close All Documents", "", Cmd::CloseAll);
            ui.separator();
            item(ui, q, "Settings...", "", Cmd::Settings);
            item(ui, q, "Exit", "Alt+F4", Cmd::Exit);
        });
        ui.menu_button("Edit", |ui| {
            ui.set_min_width(250.0);
            item(ui, q, "Undo", "Ctrl+Z", Cmd::Undo);
            item(ui, q, "Redo", "Ctrl+Y", Cmd::Redo);
            ui.separator();
            item(ui, q, "Cut", "Ctrl+X", Cmd::Cut);
            item(ui, q, "Copy", "Ctrl+C", Cmd::Copy);
            item(ui, q, "Copy as HTML", "Ctrl+Shift+C", Cmd::CopyHtml);
            item(ui, q, "Select All", "Ctrl+A", Cmd::SelectAll);
            ui.separator();
            item(ui, q, "Find...", "Ctrl+F", Cmd::Find);
            item(ui, q, "Replace...", "Ctrl+H", Cmd::Replace);
            item(ui, q, "Find Next", "F3", Cmd::FindNext);
            item(ui, q, "Search Notes...", "Ctrl+Shift+F", Cmd::Search);
            item(ui, q, "Go to Line...", "Ctrl+G", Cmd::GotoLine);
            ui.separator();
            item(ui, q, "Remove Markdown Formatting", "Ctrl+Shift+Z", Cmd::RemoveFormatting);
            item(ui, q, "Delete Line", "Shift+Del", Cmd::DeleteLine);
        });
        ui.menu_button("Tools", |ui| {
            ui.set_min_width(240.0);
            item(ui, q, "Insert Table...", "", Cmd::Table);
            item(ui, q, "Insert Code Block...", "Alt+C", Cmd::Code);
            item(ui, q, "Insert Link...", "Ctrl+K", Cmd::Link);
            item(ui, q, "Insert Image...", "Alt+I", Cmd::Image);
            item(ui, q, "Paste Image", "", Cmd::PasteImage);
            ui.separator();
            ui.menu_button("Change Case", |ui| {
                item(ui, q, "UPPER CASE", "", Cmd::Markup(MarkupAction::UpperCase));
                item(ui, q, "lower case", "", Cmd::Markup(MarkupAction::LowerCase));
                item(ui, q, "Proper Case", "", Cmd::Markup(MarkupAction::ProperCase));
            });
            item(ui, q, "HTML Encode", "", Cmd::Markup(MarkupAction::HtmlEncode));
            item(ui, q, "URL Encode", "", Cmd::Markup(MarkupAction::UrlEncode));
            ui.separator();
            ui.menu_button("Git", |ui| {
                ui.set_min_width(260.0);
                item(ui, q, "Commit to Git...", "Alt+G", Cmd::GitCommit);
                item(ui, q, "Pull", "", Cmd::GitPull);
                item(ui, q, "Push", "", Cmd::GitPush);
                ui.separator();
                item(ui, q, "Show Changes Since Last Commit", "", Cmd::GitDiff(None));
                item(ui, q, "Undo Changes in Git...", "", Cmd::GitUndo(None));
                ui.separator();
                if !in_repo {
                    item(ui, q, "Create Git Repository Here", "", Cmd::GitInit);
                }
                item(ui, q, "Clone a Repository...", "", Cmd::GitClone);
                item(ui, q, "Connect to a Remote...", "", Cmd::GitRemote);
                item(ui, q, "New Git Branch...", "", Cmd::GitBranch);
            });
            ui.separator();
            item(ui, q, "Settings...", "", Cmd::Settings);
        });
        ui.menu_button("View", |ui| {
            ui.set_min_width(250.0);
            item(ui, q, if s.show_preview { "Hide Preview" } else { "Show Preview" }, "F12", Cmd::TogglePreview);
            item(ui, q, "Open Preview in Browser", "Shift+F12", Cmd::ExternalPreview);
            item(ui, q, if s.show_sidebar { "Hide Sidebar" } else { "Show Sidebar" }, "Ctrl+Shift+B", Cmd::ToggleSidebar);
            item(ui, q, "Show Backlinks", "", Cmd::Backlinks);
            item(ui, q, if s.word_wrap { "Turn Off Word Wrap" } else { "Turn On Word Wrap" }, "Alt+Z", Cmd::ToggleWrap);
            item(ui, q, if s.line_numbers { "Hide Line Numbers" } else { "Show Line Numbers" }, "", Cmd::ToggleLineNumbers);
            ui.separator();
            item(ui, q, "Presentation Mode", "F11", Cmd::Presentation);
            item(ui, q, "Distraction Free Mode", "Alt+Shift+Enter", Cmd::DistractionFree);
            item(ui, q, "Preview Only", "Ctrl+F11", Cmd::PreviewZoom);
            ui.separator();
            item(ui, q, "Zoom In", "Ctrl+=", Cmd::ZoomIn);
            item(ui, q, "Zoom Out", "Ctrl+-", Cmd::ZoomOut);
            item(ui, q, "Reset Zoom", "Ctrl+0", Cmd::ZoomReset);
            ui.separator();
            item(ui, q, if s.dark { "Switch to Dagr (Light) Theme" } else { "Switch to Nótt (Dark) Theme" }, "", Cmd::ToggleTheme);
            item(ui, q, "Command Palette", "Ctrl+Shift+P", Cmd::Palette);
        });
        ui.menu_button("Window", |ui| {
            ui.set_min_width(220.0);
            item(ui, q, "Next Document", "Ctrl+Tab", Cmd::NextTab);
            item(ui, q, "Previous Document", "Ctrl+Shift+Tab", Cmd::PrevTab);
            item(ui, q, "Close All", "", Cmd::CloseAll);
            item(ui, q, "Close All But This", "", Cmd::CloseOthers);
            ui.separator();
            ui.menu_button("Window Size", |ui| {
                for (w, h) in [(1024.0, 768.0), (1280.0, 800.0), (1366.0, 768.0), (1600.0, 900.0), (1920.0, 1080.0)] {
                    if ui.button(format!("{w} × {h}")).clicked() {
                        q.push(Cmd::WindowSize(w, h));
                        ui.close();
                    }
                }
            });
        });
        ui.menu_button("Help", |ui| {
            ui.set_min_width(200.0);
            item(ui, q, "Markdown Basics", "", Cmd::Sample);
            item(ui, q, "Keyboard Shortcuts", "", Cmd::Shortcuts);
            ui.separator();
            item(ui, q, "About", "", Cmd::About);
        });
    }

    /// The main toolbar's right end (laid out right to left): settings, the view modes, the
    /// preview, the theme, and spell checking.
    fn window_commands(&mut self, ui: &mut Ui) {
        let c = self.chrome();
        let a = theme::accents(c.dark);
        let without_preview = self.without_preview();
        let icons = &mut self.ui_icons;
        let q = &mut self.queue;
        let s = &self.s;
        ui.spacing_mut().item_spacing.x = 2.0;
        if icon_button(ui, icons, &c, "settings", 16.0, false, "Settings").clicked() {
            q.push(Cmd::Settings);
        }
        divider(ui, &c);
        // the preview's buttons are greyed out for code and plain text, but a view that's on can be left
        let previews = !without_preview;
        let mut view_button = |ui: &mut Ui, name: &'static str, on: bool, works: bool, tip: &str| {
            ui.add_enabled_ui(works, |ui| icon_button(ui, icons, &c, name, 16.0, on, tip)).inner.on_disabled_hover_text(crate::app_cmd::NO_PREVIEW).clicked()
        };
        if view_button(ui, "eye", self.preview_only, previews || self.preview_only, "Preview only (Ctrl+F11)") {
            q.push(Cmd::PreviewZoom);
        }
        if view_button(ui, "presentation", self.presentation, previews || self.presentation, "Presentation mode (F11)") {
            q.push(Cmd::Presentation);
        }
        if view_button(ui, "maximize", false, true, "Distraction free mode (Alt+Shift+Enter)") {
            q.push(Cmd::DistractionFree);
        }
        if view_button(ui, "globe", false, previews, "Open preview in browser (Shift+F12)") {
            q.push(Cmd::ExternalPreview);
        }
        if view_button(ui, "columns-2", s.show_preview && previews, previews, "Show the preview beside the editor (F12)") {
            q.push(Cmd::TogglePreview);
        }
        divider(ui, &c);
        let (icon, tip) = if s.dark { ("moon", "Nótt (dark). Switch to Dagr (light)") } else { ("sun", "Dagr (light). Switch to Nótt (dark)") };
        if icon_button(ui, icons, &c, icon, 16.0, false, tip).clicked() {
            q.push(Cmd::ToggleTheme);
        }

        // spell checking: the icon turns it on or off; the language opens its menu
        let langs = self.speller.languages();
        let lang = s.dictionary.clone();
        let (spell_on, grammar_on, rules_off) = (s.spell_check, s.check_grammar, s.rules_off.clone());
        let galley = ui.fonts_mut(|f| f.layout_no_wrap(lang.clone(), FontId::proportional(13.0), c.text));
        let (r, resp) = ui.allocate_exact_size(Vec2::new(galley.size().x + 16.0, 28.0), Sense::click());
        if resp.hovered() {
            ui.painter().rect_filled(r, 6.0, theme::chrome_extra(c.dark).hover);
        }
        let col = if spell_on { icon_color(&c, resp.hovered()) } else { c.text_dim };
        ui.painter().galley(egui::pos2(r.left() + 8.0, r.center().y - galley.size().y / 2.0), galley, col);
        let resp = resp.on_hover_text("Spell check language and rules");
        egui::Popup::menu(&resp).width(220.0).show(|ui| {
            let mut on = spell_on;
            if ui.checkbox(&mut on, "Check spelling").clicked() {
                q.push(Cmd::ToggleSpell);
            }
            let mut grammar = grammar_on;
            if ui.add_enabled(spell_on, egui::Checkbox::new(&mut grammar, "Check grammar")).clicked() {
                q.push(Cmd::ToggleGrammar);
            }
            if !rules_off.is_empty() {
                ui.separator();
                ui.label(RichText::new("Rules turned off").family(bold()));
                for rule in &rules_off {
                    if ui.button(format!("Turn on \"{}\"", crate::spell::rule_name(rule))).clicked() {
                        q.push(Cmd::RuleOn(rule.clone()));
                        ui.close();
                    }
                }
            }
            ui.separator();
            for l in &langs {
                if ui.selectable_label(*l == lang, l).clicked() {
                    q.push(Cmd::SetLanguage(l.clone()));
                    ui.close();
                }
            }
        });
        let tip = if spell_on { "Spell checking is on. Click to turn it off" } else { "Spell checking is off. Click to turn it on" };
        let spell_col = if spell_on { a.green } else { c.text_dim };
        let (r, resp) = ui.allocate_exact_size(Vec2::splat(28.0), Sense::click());
        if resp.hovered() {
            ui.painter().rect_filled(r, 6.0, theme::chrome_extra(c.dark).hover);
        }
        icons.paint(ui, "spell-check", r.center(), 16.0, spell_col);
        if resp.on_hover_text(tip).clicked() {
            q.push(Cmd::ToggleSpell);
        }
    }

    /// The command search: a rounded field with a magnifier in it, and the matching commands below.
    pub(crate) fn palette_box(&mut self, ui: &mut Ui, ctx: &Context) {
        let c = self.chrome();
        let id = Id::new("palette");
        let resp = ui.add(
            egui::TextEdit::singleline(&mut self.palette)
                .id(id)
                .hint_text(RichText::new("Search commands").color(c.text_dim))
                .desired_width(230.0)
                .margin(egui::Margin { left: 28, right: 8, top: 5, bottom: 5 })
                .background_color(c.island),
        );
        self.ui_icons.paint(ui, "search", egui::pos2(resp.rect.left() + 15.0, resp.rect.center().y), 14.0, c.text_dim);
        let resp = resp.on_hover_text("Search commands (Ctrl+Shift+P)");
        // egui takes the focus from a one-line field when Enter is pressed in it
        let enter = resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
        if resp.has_focus() || enter {
            let matches = palette_rows(&self.palette, &self.saved.list);
            let mut chosen = None;
            egui::Area::new(Id::new("palette_popup"))
                .order(egui::Order::Foreground)
                .fixed_pos(resp.rect.left_bottom() + Vec2::new(-90.0, 4.0))
                .show(ctx, |ui| {
                    egui::Frame::popup(ui.style()).show(ui, |ui| {
                        ui.set_width(320.0);
                        for (name, keys, cmd) in &matches {
                            let r = ui.add(egui::Button::new(name).shortcut_text(*keys).frame_when_inactive(false).truncate().min_size(Vec2::new(310.0, 26.0)));
                            if r.is_pointer_button_down_on() || r.clicked() {
                                chosen = Some(cmd.clone());
                            }
                        }
                        if matches.is_empty() {
                            ui.label(RichText::new("No matching command").italics());
                        }
                    });
                });
            if enter {
                chosen = matches.first().map(|(.., cmd)| cmd.clone());
            }
            if let Some(cmd) = chosen {
                self.palette.clear();
                ctx.memory_mut(|m| m.surrender_focus(id));
                self.queue.push(cmd);
            }
        }
        if resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Escape)) {
            self.palette.clear();
        }
    }

    /// The formatting toolbar at the top of the editor island, under the tabs.
    pub(crate) fn editor_toolbar(&mut self, ui: &mut Ui) {
        let c = self.chrome();
        let icons = &mut self.ui_icons;
        let q = &mut self.queue;
        ui.horizontal_centered(|ui| {
            ui.spacing_mut().item_spacing.x = 1.0;
            let mut btn = |ui: &mut Ui, name: &'static str, tip: &str, cmd: Cmd| {
                if icon_button(ui, icons, &c, name, 16.0, false, tip).clicked() {
                    q.push(cmd);
                }
            };
            for (n, name) in [(1u8, "heading-1"), (2, "heading-2"), (3, "heading-3"), (4, "heading-4"), (5, "heading-5")] {
                btn(ui, name, &format!("Heading {n} (Ctrl+{n})"), Cmd::Markup(MarkupAction::Heading(n)));
            }
            divider(ui, &c);
            btn(ui, "letter-b", "Bold (Ctrl+B)", Cmd::Markup(MarkupAction::Bold));
            btn(ui, "italic", "Italic (Ctrl+I)", Cmd::Markup(MarkupAction::Italic));
            btn(ui, "strikethrough", "Strikethrough", Cmd::Markup(MarkupAction::Strikethrough));
            btn(ui, "a-arrow-down", "Small text", Cmd::Markup(MarkupAction::Small));
            btn(ui, "code", "Inline code (Ctrl+`)", Cmd::Markup(MarkupAction::InlineCode));
            divider(ui, &c);
            btn(ui, "quote", "Quote (Ctrl+Q)", Cmd::Markup(MarkupAction::Quote));
            btn(ui, "list", "Bullet list (Ctrl+L)", Cmd::Markup(MarkupAction::BulletList));
            btn(ui, "list-ordered", "Numbered list (Ctrl+Shift+L)", Cmd::Markup(MarkupAction::NumberedList));
            btn(ui, "list-checks", "Checkbox list (Ctrl+Alt+L)", Cmd::Markup(MarkupAction::CheckList));
            btn(ui, "table", "Insert table", Cmd::Table);
            divider(ui, &c);
            btn(ui, "link", "Insert link (Ctrl+K)", Cmd::Link);
            btn(ui, "image", "Insert image (Alt+I)", Cmd::Image);
            btn(ui, "square-code", "Insert code block (Alt+C)", Cmd::Code);
            btn(ui, "video", "Insert video link", Cmd::InsertText("[![Video](https://img.youtube.com/vi/VIDEO_ID/0.jpg)](https://www.youtube.com/watch?v=VIDEO_ID)".into()));
            let more = icon_button(ui, icons, &c, "ellipsis", 16.0, false, "More formatting");
            egui::Popup::menu(&more).width(220.0).show(|ui| {
                for (label, cmd) in [
                    ("Underline", Cmd::Markup(MarkupAction::Underline)),
                    ("Highlight (mark)", Cmd::Markup(MarkupAction::Mark)),
                    ("Subscript", Cmd::Markup(MarkupAction::Subscript)),
                    ("Superscript", Cmd::Markup(MarkupAction::Superscript)),
                    ("Heading 6", Cmd::Markup(MarkupAction::Heading(6))),
                    ("Horizontal Rule", Cmd::Markup(MarkupAction::HorizontalRule)),
                    ("Page Break", Cmd::Markup(MarkupAction::PageBreak)),
                    ("Non-breaking Space", Cmd::Markup(MarkupAction::NonBreakingSpace)),
                    ("Non-breaking Hyphen", Cmd::Markup(MarkupAction::NonBreakingHyphen)),
                    ("Mermaid Diagram", Cmd::Markup(MarkupAction::Mermaid)),
                    ("Callout", Cmd::Markup(MarkupAction::Callout)),
                    ("Link (no dialog)", Cmd::Markup(MarkupAction::QuickLink)),
                    ("Image (no dialog)", Cmd::Markup(MarkupAction::QuickImage)),
                ] {
                    if ui.button(label).clicked() {
                        q.push(cmd);
                    }
                }
            });
        });
    }

    // ---------- tool strip and sidebar ----------

    /// The narrow strip of tool buttons on the left edge, on the frame: one per sidebar tool, with
    /// Git's commit at the bottom. Clicking the open tool's button hides the sidebar, as in JetBrains.
    pub(crate) fn tool_strip(&mut self, ui: &mut Ui) {
        let c = self.chrome();
        ui.with_layout(Layout::top_down(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.y = 4.0;
            for (name, side, tip) in [
                ("folder", SideTop::Files, "Files"),
                ("list-tree", SideTop::Outline, "Outline"),
                ("search", SideTop::Search, "Search notes (Ctrl+Shift+F)"),
                ("link", SideTop::Backlinks, "Backlinks: the notes that link to this one, and what it links to"),
            ] {
                let on = self.s.show_sidebar && self.side_top == side;
                if icon_button(ui, &mut self.ui_icons, &c, name, 18.0, on, tip).clicked() {
                    if on {
                        self.s.show_sidebar = false;
                    } else {
                        self.side_top = side;
                        self.s.show_sidebar = true;
                    }
                }
            }
            ui.with_layout(Layout::bottom_up(Align::Center), |ui| {
                ui.add_space(2.0);
                if icon_button(ui, &mut self.ui_icons, &c, "git-commit-horizontal", 18.0, false, "Commit to Git (Alt+G)").clicked() {
                    self.queue.push(Cmd::GitCommit);
                }
            });
        });
    }

    /// The sidebar island, holding the chosen tool.
    pub(crate) fn sidebar(&mut self, ui: &mut Ui) {
        let c = self.chrome();
        let rect = ui.max_rect();
        island_fill(ui, rect, c.island);
        let inner = rect.shrink2(Vec2::new(6.0, 6.0));
        let mut cui = ui.new_child(egui::UiBuilder::new().max_rect(inner).layout(Layout::top_down(Align::Min)));
        cui.set_clip_rect(inner);
        match self.side_top {
            SideTop::Files => self.files_panel(&mut cui),
            SideTop::Outline => self.outline_panel(&mut cui),
            SideTop::Search => self.search_panel(&mut cui),
            SideTop::Backlinks => self.backlinks_panel(&mut cui),
        }
        island_edge(ui, rect, &c);
        // The content is drawn in a child, which the panel doesn't see. Without claiming the whole
        // island here the panel shrinks to nothing each frame and can't be resized.
        ui.expand_to_include_rect(rect);
    }

    /// The tool's title in bold, with its actions as small icons on the right. Returns the actions
    /// clicked this frame.
    pub(crate) fn panel_header(&mut self, ui: &mut Ui, title: &str) -> Vec<&'static str> {
        let c = self.chrome();
        let mut clicked = Vec::new();
        let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 28.0), Sense::hover());
        let mut hui = ui.new_child(egui::UiBuilder::new().max_rect(r.shrink2(Vec2::new(4.0, 0.0))).layout(Layout::left_to_right(Align::Center)));
        hui.spacing_mut().item_spacing.x = 0.0;
        hui.label(RichText::new(title).size(14.0).family(bold()).color(c.text));
        let show_all = self.s.show_hidden;
        let saved = self.saved.with_query(&self.search.query).map(|s| format!("Saved as \"{}\"", s.name));
        let can_move = self.found_can_move();
        let icons = &mut self.ui_icons;
        hui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let mut b = |ui: &mut Ui, name: &'static str, tip: &str, act: &'static str, on: bool| {
                if icon_button(ui, icons, &c, name, 14.0, on, tip).clicked() {
                    clicked.push(act);
                }
            };
            b(ui, "panel-left-close", "Hide the sidebar", "close", false);
            if title == "Search" {
                b(ui, "bookmark", saved.as_deref().unwrap_or("Save this search"), "save", saved.is_some());
                if can_move {
                    b(ui, "folder-input", "Move these notes to another folder", "move", false);
                }
            }
            if title == "Files" {
                b(ui, if show_all { "eye" } else { "eye-off" }, "Show hidden files", "showall", show_all);
                b(ui, "locate", "Show the active document in the folder", "track", false);
                b(ui, "refresh-cw", "Refresh folder and Git status", "refresh", false);
                b(ui, "rotate-ccw-clock", "Back to the folder before this one", "recent", false);
                b(ui, "plus", "New note in this folder", "new", false);
            }
        });
        ui.add_space(4.0);
        clicked
    }

    fn files_panel(&mut self, ui: &mut Ui) {
        let c = self.chrome();
        for act in self.panel_header(ui, "Files") {
            match act {
                "close" => self.s.show_sidebar = false,
                "refresh" => self.queue.push(Cmd::GitRefresh),
                "track" => self.queue.push(Cmd::TrackDocument),
                "showall" => self.queue.push(Cmd::ToggleShowAll),
                "new" => self.queue.push(Cmd::NewNote(None)),
                "recent" => {
                    if let Some(p) = self.s.recent_folders.get(1).cloned() {
                        self.queue.push(Cmd::SetFolder(p));
                    }
                }
                _ => {}
            }
        }
        let Some(root) = self.s.folder.clone() else {
            ui.add_space(24.0);
            ui.vertical_centered(|ui| {
                ui.label(RichText::new("No folder open").color(c.text_dim));
                ui.add_space(8.0);
                if ui.button("Open Folder...").clicked() {
                    self.queue.push(Cmd::OpenFolder);
                }
            });
            return;
        };
        let resp = ui.add(
            egui::TextEdit::singleline(&mut self.file_search)
                .id(Id::new("file_search"))
                .hint_text(RichText::new("Search file names").color(c.text_dim))
                .desired_width(ui.available_width())
                .margin(egui::Margin { left: 28, right: 8, top: 4, bottom: 4 })
                .background_color(c.frame),
        );
        self.ui_icons.paint(ui, "search", egui::pos2(resp.rect.left() + 15.0, resp.rect.center().y), 14.0, c.text_dim);
        ui.add_space(6.0);
        let active_path = self.active.and_then(|i| self.docs[i].path.clone());
        egui::ScrollArea::vertical().id_salt("files_scroll").auto_shrink([false, false]).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            if !self.file_search.trim().is_empty() {
                let found = self.folders.search(&root, self.file_search.trim());
                if found.is_empty() {
                    ui.label(RichText::new("  No matching files").italics().color(c.text_dim));
                }
                for e in found {
                    let rel = e.path.strip_prefix(&root).map(|p| p.display().to_string()).unwrap_or(e.name.clone());
                    let resp = self.file_row(ui, 0, &e.path, &e.name, false, false, active_path.as_deref() == Some(&e.path));
                    if resp.clone().on_hover_text(rel).clicked() {
                        self.queue.push(Cmd::OpenPath(e.path.clone()));
                    }
                    self.file_menu(&resp, &e.path, false);
                }
            } else {
                self.tree(ui, &root, 0, active_path.as_deref());
                self.folders.reveal = None;
                // the room under the tree belongs to the open folder. A point less than there is, because
                // egui rounds sizes up, and a tree that's any taller than its panel gets a scrollbar.
                let size = Vec2::new(ui.available_width(), (ui.available_height() - 1.0).max(24.0));
                let (_, resp) = ui.allocate_exact_size(size, Sense::click());
                resp.context_menu(|ui| new_items(ui, &mut self.queue, &root));
                self.drop_target(ui, &resp, &root);
                let view = ui.clip_rect();
                if self.folders.drop_on.as_ref() == Some(&root) {
                    let edge = Stroke::new(1.0_f32, theme::chrome_extra(c.dark).focus);
                    ui.painter().rect_stroke(view, 6.0, edge, egui::StrokeKind::Inside);
                }
                // dragging near the top or bottom scrolls
                if egui::DragAndDrop::has_payload_of_type::<folder::Dragged>(ui.ctx()) {
                    if let Some(p) = ui.input(|i| i.pointer.latest_pos()).filter(|p| view.contains(*p)) {
                        let by = if p.y < view.top() + 20.0 { 5.0 } else if p.y > view.bottom() - 20.0 { -5.0 } else { 0.0 };
                        if by != 0.0 {
                            ui.scroll_with_delta(Vec2::new(0.0, by));
                            ui.ctx().request_repaint();
                        }
                    }
                }
            }
        });
        // a name whose field is gone (its folder was closed or removed) can't be finished
        match &mut self.folders.naming {
            Some(n) if n.drawn => n.drawn = false,
            n => {
                if let Some(from) = n.take().filter(|n| !n.focused).and_then(|n| n.from) {
                    self.set_status(format!("{} isn't shown in the folder browser, so it can't be renamed there", folder::name_of(&from)), true);
                }
            }
        }
        self.show_dragged(ui, &root);
    }

    /// Marks where the row being dragged would go, with its name at the pointer.
    fn show_dragged(&mut self, ui: &Ui, root: &Path) {
        let next = self.folders.drop_next.take();
        if next != self.folders.drop_on {
            self.folders.drop_on = next;
            ui.ctx().request_repaint();
        }
        let Some(dragged) = egui::DragAndDrop::payload::<folder::Dragged>(ui.ctx()) else { return };
        let Some(at) = ui.input(|i| i.pointer.latest_pos()) else { return };
        let c = self.chrome();
        let name = folder::name_of(&dragged.0);
        let text = match &self.folders.drop_on {
            Some(dir) if dir == root => format!("Move {name} to {}", folder_name(root)),
            Some(dir) => format!("Move {name} to {}", folder::name_of(dir)),
            None => name,
        };
        let p = ui.ctx().layer_painter(egui::LayerId::new(egui::Order::Tooltip, Id::new("dragged_row")));
        let galley = p.layout_no_wrap(text, FontId::proportional(13.0), c.text);
        let r = Rect::from_min_size(at + Vec2::new(14.0, 10.0), galley.size() + Vec2::new(16.0, 8.0));
        p.rect(r, 6.0, c.frame, Stroke::new(1.0_f32, c.island_border), egui::StrokeKind::Inside);
        p.galley(r.min + Vec2::new(8.0, 4.0), galley, c.text);
    }

    /// Lets the row being dragged be dropped on `resp`, to go into `dir`.
    fn drop_target(&mut self, ui: &Ui, resp: &egui::Response, dir: &Path) {
        if !resp.contains_pointer() {
            return;
        }
        let Some(dragged) = egui::DragAndDrop::payload::<folder::Dragged>(ui.ctx()) else { return };
        if !folder::can_move(&dragged.0, dir) {
            return;
        }
        if ui.input(|i| i.pointer.any_released()) {
            egui::DragAndDrop::clear_payload(ui.ctx());
            self.queue.push(Cmd::MovePath { from: dragged.0.clone(), dir: dir.to_path_buf() });
        } else {
            self.folders.drop_next = Some(dir.to_path_buf());
        }
    }

    /// The field for a name: for a new note or folder it's the first row of the folder it will be in, and
    /// for a rename it takes the place of the row. Enter confirms it. Escape, or clicking anywhere else,
    /// drops it.
    fn name_field(&mut self, ui: &mut Ui, depth: usize, mut n: folder::Naming) {
        let c = self.chrome();
        n.drawn = true;
        let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 26.0), Sense::hover());
        let px = r.left() + 6.0 + depth as f32 * 16.0;
        let icon = if n.folder { file_icons::for_folder(&n.result()) } else { file_icons::for_file(&n.result()) };
        self.row_icon(ui, egui::pos2(px + 14.0, r.center().y), icon, false);
        let field = Rect::from_min_max(egui::pos2(px + 34.0, r.top() + 1.0), egui::pos2(r.right() - 2.0, r.bottom() - 1.0));
        let resp = ui.put(
            field,
            egui::TextEdit::singleline(&mut n.name)
                .id(Id::new("new_name"))
                .hint_text(RichText::new(if n.folder { "Folder name" } else { "Note name" }).color(c.text_dim))
                .font(FontId::proportional(13.5))
                .margin(egui::Margin::symmetric(4, 3))
                .background_color(c.frame),
        );
        if resp.changed() {
            n.problem = None;
        }
        if let Some(why) = &n.problem {
            ui.horizontal(|ui| {
                ui.add_space(px + 34.0 - r.left());
                ui.add(egui::Label::new(RichText::new(why).size(12.0).color(c.error_red)).wrap());
            });
        }
        if !n.focused {
            n.focused = true;
            if n.problem.is_none() {
                // a rename starts with the name selected, but not a file's ending
                let part = if n.folder { Some(n.name.as_str()) } else { Path::new(&n.name).file_stem().and_then(|s| s.to_str()) };
                set_sel(ui.ctx(), resp.id, (0, part.unwrap_or("").chars().count()));
            }
            resp.request_focus();
            resp.scroll_to_me(None);
        } else if resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) && !n.name.trim().is_empty() {
            if n.from.as_deref().is_some_and(|f| folder::name_of(f) == n.name) {
                self.focus_editor = true;
                return; // the same name again
            }
            let (dir, name) = (n.dir.clone(), n.name.clone());
            self.queue.push(match &n.from {
                Some(from) => Cmd::Rename { from: from.clone(), name: n.result() },
                None if n.folder => Cmd::CreateFolder { dir, name },
                None => Cmd::CreateNote { dir, name },
            });
        } else if !ui.memory(|m| m.has_focus(resp.id)) {
            // not `resp.has_focus()`, which is also false while another window is in front
            return;
        }
        self.folders.naming = Some(n);
    }

    /// A row's icon, drawn for this screen's pixels and placed on whole pixels so it stays sharp. `at`
    /// is the middle of its left edge.
    pub(crate) fn row_icon(&mut self, ui: &Ui, at: egui::Pos2, icon: &'static str, open: bool) {
        let ppp = ui.ctx().pixels_per_point();
        let snap = |v: f32| (v * ppp).round() / ppp;
        let at = egui::pos2(snap(at.x), snap(at.y - ICON_SIZE / 2.0));
        let light = !self.chrome().dark;
        if let Some(tex) = self.file_icons.get(ui.ctx(), icon, open, light, (ICON_SIZE * ppp).round() as u32) {
            let uv = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
            ui.painter().image(tex.id(), egui::Rect::from_min_size(at, Vec2::splat(ICON_SIZE)), uv, egui::Color32::WHITE);
        }
    }

    /// One row of the folder browser: the open/closed arrow for a folder, its icon, the name
    /// (coloured by its Git state) and that state's letter on the right.
    #[allow(clippy::too_many_arguments)]
    fn file_row(&mut self, ui: &mut Ui, depth: usize, path: &Path, name: &str, is_dir: bool, open: bool, active: bool) -> egui::Response {
        let c = self.chrome();
        let a = theme::accents(c.dark);
        let x = theme::chrome_extra(c.dark);
        // on a touch screen, dragging a finger over the rows scrolls
        let sense = if ui.input(|i| i.has_touch_screen()) { Sense::click() } else { Sense::click_and_drag() };
        let (r, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 24.0), sense);
        if active {
            ui.painter().rect_filled(r, 6.0, x.focus.gamma_multiply(0.45));
        } else if resp.hovered() {
            ui.painter().rect_filled(r, 6.0, x.hover);
        }
        if is_dir && self.folders.drop_on.as_deref() == Some(path) {
            ui.painter().rect_stroke(r, 6.0, Stroke::new(1.0_f32, x.focus), egui::StrokeKind::Inside);
        }
        let px = r.left() + 6.0 + depth as f32 * 16.0;
        if is_dir {
            let chevron = if open { "chevron-down" } else { "chevron-right" };
            self.ui_icons.paint(ui, chevron, egui::pos2(px + 4.0, r.center().y), 12.0, c.text_dim);
        }
        let icon = if is_dir { file_icons::for_folder(name) } else { file_icons::for_file(name) };
        self.row_icon(ui, egui::pos2(px + 14.0, r.center().y), icon, is_dir && open);
        // Git state colours the name and adds a letter on the right
        let state = if is_dir { None } else { self.git.state_of(path) };
        let name_color = match state {
            Some(git::FileState::Modified) | Some(git::FileState::Renamed) => a.orange,
            Some(git::FileState::Added) | Some(git::FileState::Untracked) => a.green,
            Some(git::FileState::Deleted) | Some(git::FileState::Conflict) => a.red,
            None if is_dir && self.git.folder_changed(path) => a.orange,
            None => c.text,
        };
        ui.painter().text(egui::pos2(px + 36.0, r.center().y), Align2::LEFT_CENTER, name, FontId::proportional(13.5), name_color);
        if let Some(st) = state {
            ui.painter().text(egui::pos2(r.right() - 10.0, r.center().y), Align2::RIGHT_CENTER, st.letter(), FontId::proportional(11.5), name_color);
            return resp.on_hover_text(format!("Git: {}", st.describe()));
        }
        resp
    }

    fn file_menu(&mut self, resp: &egui::Response, path: &Path, is_dir: bool) {
        let q = &mut self.queue;
        let path = path.to_path_buf();
        let in_repo = self.git.root.is_some();
        let changed = self.git.state_of(&path).is_some();
        resp.context_menu(|ui| {
            if !is_dir {
                if ui.button("Open").clicked() {
                    q.push(Cmd::OpenPath(path.clone()));
                    ui.close();
                }
            } else if ui.button("Open this folder").clicked() {
                q.push(Cmd::SetFolder(path.clone()));
                ui.close();
            }
            ui.separator();
            new_items(ui, q, if is_dir { &path } else { path.parent().unwrap_or(&path) });
            ui.separator();
            if ui.button("Rename...").clicked() {
                q.push(Cmd::RenamePath(Some(path.clone())));
                ui.close();
            }
            if ui.button("Delete...").clicked() {
                q.push(Cmd::DeletePath(Some(path.clone())));
                ui.close();
            }
            if ui.button(crate::folder::SHOW_IN_FILES).clicked() {
                q.push(Cmd::ShowInFiles(path.clone()));
                ui.close();
            }
            if in_repo {
                ui.separator();
                if ui.button("Commit to Git...").clicked() {
                    q.push(Cmd::GitCommit);
                    ui.close();
                }
                if !is_dir && changed {
                    if ui.button("Show Changes Since Last Commit").clicked() {
                        q.push(Cmd::GitDiff(Some(path.clone())));
                        ui.close();
                    }
                    if ui.button("Undo Changes in Git...").clicked() {
                        q.push(Cmd::GitUndo(Some(path.clone())));
                        ui.close();
                    }
                }
            }
        });
    }

    fn tree(&mut self, ui: &mut Ui, dir: &Path, depth: usize, active: Option<&Path>) {
        if depth > 12 {
            return;
        }
        if let Some(n) = self.folders.naming.take_if(|n| n.from.is_none() && n.dir == dir) {
            self.name_field(ui, depth, n);
        }
        let entries = self.folders.entries(dir, self.s.show_hidden).to_vec();
        for e in entries {
            let open = self.folders.expanded.contains(&e.path);
            if let Some(n) = self.folders.naming.take_if(|n| n.from.as_ref() == Some(&e.path)) {
                self.name_field(ui, depth, n);
                if e.is_dir && open {
                    self.tree(ui, &e.path, depth + 1, active);
                }
                continue;
            }
            let resp = self.file_row(ui, depth, &e.path, &e.name, e.is_dir, open, active == Some(e.path.as_path()));
            if self.folders.reveal.as_ref() == Some(&e.path) {
                resp.scroll_to_me(None);
            }
            if resp.clicked() {
                if e.is_dir {
                    if open {
                        self.folders.expanded.remove(&e.path);
                    } else {
                        self.folders.expanded.insert(e.path.clone());
                    }
                } else if folder::is_text_file(&e.path) {
                    self.queue.push(Cmd::OpenPath(e.path.clone()));
                } else {
                    self.queue.push(Cmd::OpenOutside(e.path.clone()));
                }
            }
            self.file_menu(&resp, &e.path, e.is_dir);
            if resp.drag_started_by(egui::PointerButton::Primary) {
                egui::DragAndDrop::set_payload(ui.ctx(), folder::Dragged(e.path.clone()));
            }
            self.drop_target(ui, &resp, if e.is_dir { &e.path } else { dir });
            if e.is_dir && open {
                self.tree(ui, &e.path, depth + 1, active);
            }
        }
    }

    fn outline_panel(&mut self, ui: &mut Ui) {
        let c = self.chrome();
        let a = theme::accents(c.dark);
        if self.panel_header(ui, "Outline").contains(&"close") {
            self.s.show_sidebar = false;
        }
        ui.add_space(4.0);
        let Some(i) = self.active else {
            ui.label(RichText::new("  Open a document to see its outline").italics().color(c.text_dim));
            return;
        };
        let Some(items) = preview::outline(&self.docs[i].text, Language::of(self.docs[i].path.as_deref())) else {
            ui.label(RichText::new("  This kind of file has no headings").italics().color(c.text_dim));
            return;
        };
        egui::ScrollArea::vertical().id_salt("outline_scroll").auto_shrink([false, false]).show(ui, |ui| {
            if items.is_empty() {
                ui.label(RichText::new("  No headings yet").italics().color(c.text_dim));
            }
            for (level, text, line) in items {
                ui.horizontal(|ui| {
                    ui.add_space(6.0 + (level as f32 - 1.0) * 14.0);
                    let col = if level == 1 { a.purple } else { c.text };
                    let t = RichText::new(text).size(if level == 1 { 14.0 } else { 13.0 }).color(col);
                    if ui.add(egui::Button::new(t).frame_when_inactive(false)).clicked() {
                        self.queue.push(Cmd::GotoLineNumber(line));
                    }
                });
            }
        });
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use crate::app::*;
    use crate::settings::Settings;
    use egui::{Context, RawInput, Shape};

    /// Every row of the folder browser gets the icon for its name, and that icon is drawn.
    #[test]
    fn the_folder_browser_draws_each_rows_icon() {
        let dir = std::env::temp_dir().join(format!("pyroxene-test-icons-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join(".github")).unwrap();
        std::fs::create_dir_all(dir.join("1-Projects")).unwrap();
        std::fs::write(dir.join("2026-12-08.md"), "# today\n").unwrap();
        std::fs::write(dir.join("Paint DOE matrix v2.xlsx"), "").unwrap();
        let mut app = App::with_settings(Settings { folder: Some(dir.clone()), ..Default::default() }, None);
        app.folders.expanded.insert(dir.join("1-Projects"));
        app.s.show_hidden = true; // so ".github" is listed
        let ctx = Context::default();
        crate::setup_fonts(&ctx);
        let input = RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(320.0, 800.0))), ..Default::default() };
        let out = ctx.run_ui(input, |ui| app.sidebar(ui));
        let _ = std::fs::remove_dir_all(&dir);

        let made = app.file_icons.made();
        let icons: Vec<_> = made.iter().map(|(icon, open, _)| (*icon, *open)).collect();
        assert_eq!(icons, [("folder-github", false), ("folder-project", true), ("markdown", false), ("table", false)]);
        let drawn: Vec<_> = out
            .shapes
            .iter()
            .filter_map(|c| match &c.shape {
                Shape::Mesh(m) => Some(m.texture_id),
                _ => None,
            })
            .collect();
        for (icon, _, id) in made {
            assert!(drawn.contains(&id), "{icon} wasn't drawn");
        }
    }

    /// An app with a folder open that holds `files`, and the window to try it in.
    pub(crate) struct Window {
        pub(crate) app: App,
        pub(crate) ctx: Context,
        pub(crate) dir: std::path::PathBuf,
        pub(crate) size: egui::Vec2,
        /// The keys held down, such as Ctrl
        pub(crate) held: egui::Modifiers,
    }

    impl Window {
        pub(crate) fn with(name: &str, files: &[&str]) -> Self {
            let dir = std::env::temp_dir().join(format!("pyroxene-window-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            for f in files {
                let f = dir.join(f);
                std::fs::create_dir_all(f.parent().unwrap()).unwrap();
                std::fs::write(f, "text\n").unwrap();
            }
            let s = Settings { folder: Some(dir.clone()), show_sidebar: true, spell_check: false, ..Default::default() };
            let ctx = Context::default();
            crate::setup_fonts(&ctx);
            let mut w = Window { app: App::with_settings(s, None), ctx, dir, size: egui::vec2(1200.0, 800.0), held: Default::default() };
            w.frame(vec![]);
            w
        }

        /// A whole frame, the way eframe runs it. Returns the texts drawn, and where.
        pub(crate) fn frame(&mut self, events: Vec<egui::Event>) -> Vec<(String, egui::Rect)> {
            self.frame_in(true, events)
        }

        /// The same, with the window in front (`focused`) or behind another program's.
        pub(crate) fn frame_in(&mut self, focused: bool, events: Vec<egui::Event>) -> Vec<(String, egui::Rect)> {
            let shapes = self.shapes(focused, events);
            let seen = |c: &egui::epaint::ClippedShape| match &c.shape {
                Shape::Text(t) if c.clip_rect.contains(t.visual_bounding_rect().center()) => Some((t.galley.text().to_string(), t.visual_bounding_rect())),
                _ => None,
            };
            shapes.iter().filter_map(seen).collect()
        }

        pub(crate) fn shapes(&mut self, focused: bool, events: Vec<egui::Event>) -> Vec<egui::epaint::ClippedShape> {
            self.run(focused, events).shapes
        }

        /// A whole frame, for what it asks of the system, such as opening an address.
        pub(crate) fn output(&mut self, events: Vec<egui::Event>) -> egui::PlatformOutput {
            self.run(true, events).platform_output
        }

        fn run(&mut self, focused: bool, events: Vec<egui::Event>) -> egui::FullOutput {
            use eframe::App as _;
            let input = RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, self.size)), events, focused, modifiers: self.held, ..Default::default() };
            let mut frame = eframe::Frame::_new_kittest();
            self.ctx.run_ui(input, |ui| {
                self.app.logic(&ui.ctx().clone(), &mut frame);
                self.app.ui(ui, &mut frame);
            })
        }

        pub(crate) fn key(&mut self, key: egui::Key) -> Vec<(String, egui::Rect)> {
            let press = |pressed| egui::Event::Key { key, physical_key: None, pressed, repeat: false, modifiers: Default::default() };
            self.frame(vec![press(true), press(false)])
        }

        pub(crate) fn typed(&mut self, text: &str) {
            self.frame(vec![egui::Event::Text(text.into())]);
        }

        pub(crate) fn click(&mut self, pos: egui::Pos2, button: egui::PointerButton) -> Vec<(String, egui::Rect)> {
            let press = |pressed| egui::Event::PointerButton { pos, button, pressed, modifiers: Default::default() };
            self.frame(vec![egui::Event::PointerMoved(pos)]);
            self.frame(vec![press(true)]);
            self.frame(vec![press(false)]);
            self.frame(vec![]);
            self.frame(vec![])
        }

        pub(crate) fn at(texts: &[(String, egui::Rect)], text: &str) -> egui::Pos2 {
            texts.iter().find(|(t, _)| t == text).unwrap_or_else(|| panic!("no {text:?} in {texts:?}")).1.center()
        }
    }

    impl Drop for Window {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    /// A tree that fits has nothing to scroll, whatever fraction of a point the panel's height ends on.
    #[test]
    fn a_short_tree_has_no_scrollbar() {
        let mut w = Window::with("short-tree", &["a.md", "b.md"]);
        for tenths in 0..10 {
            w.size = egui::vec2(1200.0, 800.0 + tenths as f32 / 10.0);
            w.frame(vec![]);
            w.frame(vec![egui::Event::PointerMoved(egui::pos2(150.0, 500.0))]);
            let shapes = w.shapes(true, vec![]);
            let bar = shapes.iter().find(|c| match &c.shape {
                Shape::Rect(r) => r.rect.width() <= 12.0 && r.rect.height() > 100.0 && (100.0..400.0).contains(&r.rect.left()),
                _ => false,
            });
            assert!(bar.is_none(), "{:?}: {bar:?}", w.size);
        }
    }

    /// Hidden files that were shown are still shown the next time Pyroxene starts.
    #[test]
    fn showing_hidden_files_is_remembered() {
        let mut w = Window::with("hidden-remembered", &[".github/ci.md", "a.md"]);
        let file = w.dir.join("settings.json");
        w.app.settings_file = Some(file.clone());
        let listed = |w: &mut Window| w.frame(vec![]).iter().any(|(t, _)| t == ".github");
        assert!(!listed(&mut w));
        w.app.queue.push(Cmd::ToggleShowAll);
        w.frame(vec![]);
        assert!(listed(&mut w));
        w.app.autosave_settings(None);

        let saved: Settings = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
        w.app = App::with_settings(saved, None);
        w.frame(vec![]);
        assert!(listed(&mut w), "after a restart");

        w.app.queue.push(Cmd::ToggleShowAll);
        w.frame(vec![]);
        assert!(!listed(&mut w));
    }

    /// "Restore defaults" replaces every setting at once, and the tree goes along with it.
    #[test]
    fn restoring_the_defaults_hides_hidden_files_again() {
        let mut w = Window::with("hidden-defaults", &[".github/ci.md", "a.md"]);
        w.app.s.show_hidden = true;
        w.app.dialog = Some(crate::app::Dialog::Settings);
        // the dialog needs two frames to find its size and its place
        w.frame(vec![]);
        w.frame(vec![]);
        let drawn = w.frame(vec![]);
        Window::at(&drawn, ".github");
        let drawn = w.click(Window::at(&drawn, "Restore defaults"), egui::PointerButton::Primary);
        assert!(!w.app.s.show_hidden);
        Window::at(&drawn, "a.md");
        assert!(!drawn.iter().any(|(t, _)| t == ".github"), "{drawn:?}");
    }

    /// The name is typed in the tree, in the folder that was asked for. Enter makes the note and opens
    /// it, ready to type in, without the Enter ending up in it.
    #[test]
    fn a_new_note_is_named_in_the_tree_and_opened() {
        let mut w = Window::with("new-note", &["Equipment/Oven/log.md", "a.md"]);
        let dir = w.dir.join("Equipment").join("Oven");
        w.app.s.show_sidebar = false;
        w.app.distraction = true;
        w.app.file_search = "a".into();
        w.app.queue.push(Cmd::NewNote(Some(dir.clone())));
        w.frame(vec![]);
        w.frame(vec![]);
        let drawn = w.frame(vec![]);
        assert!(Window::at(&drawn, "Note name").y < Window::at(&drawn, "log.md").y);
        w.typed("Cure drift");
        w.key(egui::Key::Enter);
        let drawn = w.frame(vec![]);
        Window::at(&drawn, "Cure drift.md");
        assert!(w.app.folders.naming.is_none());
        assert_eq!(std::fs::read(dir.join("Cure drift.md")).unwrap(), b"");
        let d = &w.app.docs[w.app.active.unwrap()];
        assert_eq!((d.title.as_str(), d.text.as_str(), d.dirty), ("Cure drift.md", "", false));
        w.typed("Hello");
        assert_eq!(w.app.docs[w.app.active.unwrap()].text, "Hello");
    }

    /// A refused name stays in its field, with the reason under it, and can be changed.
    #[test]
    fn a_refused_name_can_be_changed() {
        let mut w = Window::with("refused-name", &["a.md"]);
        w.app.queue.push(Cmd::NewNote(None));
        w.frame(vec![]);
        w.frame(vec![]);
        w.typed("a");
        w.key(egui::Key::Enter);
        w.frame(vec![]);
        let drawn = w.frame(vec![]);
        Window::at(&drawn, "a.md is already here");
        assert!(w.app.docs.is_empty());
        w.typed("b");
        assert!(w.app.folders.naming.as_ref().unwrap().problem.is_none());
        w.key(egui::Key::Enter);
        assert!(w.dir.join("ab.md").is_file());
        assert_eq!(std::fs::read(w.dir.join("a.md")).unwrap(), b"text\n");
    }

    /// Escape, an empty name, a click somewhere else and closing its folder all drop the name.
    /// Switching to another window doesn't.
    #[test]
    fn a_name_that_isnt_confirmed_makes_nothing() {
        let mut w = Window::with("dropped-name", &["Oven/log.md", "a.md"]);
        for way in 0..4 {
            w.app.queue.push(Cmd::NewFolder(Some(w.dir.join("Oven"))));
            w.frame(vec![]);
            w.frame(vec![]);
            if way != 1 {
                w.typed("Drafts");
            }
            w.frame_in(false, vec![egui::Event::WindowFocused(false)]);
            w.frame_in(false, vec![]);
            let drawn = w.frame(vec![egui::Event::WindowFocused(true)]);
            assert!(w.app.folders.naming.is_some());
            match way {
                0 => drop(w.key(egui::Key::Escape)),
                1 => drop(w.key(egui::Key::Enter)),
                2 => drop(w.click(egui::pos2(800.0, 500.0), egui::PointerButton::Primary)),
                _ => drop(w.click(Window::at(&drawn, "Oven"), egui::PointerButton::Primary)),
            }
            w.frame(vec![]);
            assert!(w.app.folders.naming.is_none(), "way {way}");
        }
        assert_eq!(std::fs::read_dir(w.dir.join("Oven")).unwrap().count(), 1);

        // Escape drops only the name, and leaves the find bar for the next one
        w.app.find = Some(Default::default());
        w.app.queue.push(Cmd::NewNote(None));
        w.frame(vec![]);
        w.frame(vec![]);
        w.key(egui::Key::Escape);
        assert!(w.app.folders.naming.is_none() && w.app.find.is_some());
        w.key(egui::Key::Escape);
        assert!(w.app.find.is_none());

        // the folder it was for is gone
        w.app.queue.push(Cmd::NewNote(Some(w.dir.join("Oven"))));
        w.frame(vec![]);
        w.frame(vec![]);
        std::fs::remove_dir_all(w.dir.join("Oven")).unwrap();
        w.app.folders.refresh();
        w.frame(vec![]);
        assert!(w.app.folders.naming.is_none());
    }

    /// The menu under the tree is for the open folder, and a file's is for the folder it's in.
    #[test]
    fn the_folder_browsers_menus_make_things_where_they_were_opened() {
        let mut w = Window::with("new-menus", &["Oven/log.md", "a.md"]);
        let drawn = w.click(egui::pos2(200.0, 600.0), egui::PointerButton::Secondary);
        w.click(Window::at(&drawn, "New Folder"), egui::PointerButton::Primary);
        w.typed("Drafts");
        w.key(egui::Key::Enter);
        assert!(w.dir.join("Drafts").is_dir());

        w.app.folders.expanded.insert(w.dir.join("Oven"));
        w.frame(vec![]);
        let drawn = w.frame(vec![]);
        let drawn = w.click(Window::at(&drawn, "log.md"), egui::PointerButton::Secondary);
        w.click(Window::at(&drawn, "New Note"), egui::PointerButton::Primary);
        w.typed("b");
        w.key(egui::Key::Enter);
        assert!(w.dir.join("Oven").join("b.md").is_file());
    }

    /// The menu has the system's own name for it, and hands over the file or folder that was clicked, not
    /// an address: a web browser would open that.
    #[test]
    fn the_folder_browsers_menu_shows_a_file_in_the_file_manager() {
        let mut w = Window::with("show", &["Oven/log.md", "a.md"]);
        // the path comes back as the error, which goes in the status bar
        w.app.show_in_files = |p| Err(p.display().to_string());
        let name = match std::env::consts::OS {
            "windows" => "Show in Explorer",
            "macos" => "Reveal in Finder",
            _ => "Show in Files",
        };
        for item in ["a.md", "Oven"] {
            let drawn = w.frame(vec![]);
            let drawn = w.click(Window::at(&drawn, item), egui::PointerButton::Secondary);
            w.click(Window::at(&drawn, name), egui::PointerButton::Primary);
            assert_eq!((w.app.status.as_str(), w.app.status_err), (w.dir.join(item).to_str().unwrap(), true));
        }
    }

    /// A click on a file Pyroxene can't edit opens a document in its own program, and only shows anything
    /// else, which the system might run.
    #[test]
    fn a_click_opens_a_document_but_never_a_program() {
        let mut w = Window::with("outside", &["photo.png", "setup.exe", "a.md"]);
        w.app.open_outside = |p| Err(format!("open {}", p.display()));
        w.app.show_in_files = |p| Err(format!("show {}", p.display()));
        for (name, done) in [("photo.png", "open"), ("setup.exe", "show")] {
            let drawn = w.frame(vec![]);
            w.click(Window::at(&drawn, name), egui::PointerButton::Primary);
            assert_eq!(w.app.status, format!("{done} {}", w.dir.join(name).display()));
        }
        assert!(w.app.docs.is_empty());
    }

    /// egui paints selected text in one colour, which has to be readable on the selection: in a note, in
    /// every editor theme, and in the window's fields. 4.5 is the contrast WCAG asks of text.
    #[test]
    fn selected_text_can_be_read() {
        let light = |c: egui::Color32| {
            let [r, g, b, _] = egui::Rgba::from(c).to_array();
            0.2126 * r + 0.7152 * g + 0.0722 * b + 0.05
        };
        let contrast = |a, b| (light(a) / light(b)).max(light(b) / light(a));
        let mut w = Window::with("selected", &["a.md"]);
        w.app.open_path(&w.dir.join("a.md"));
        for dark in [true, false] {
            w.app.s.dark = dark;
            w.frame(vec![]);
            let s = w.ctx.global_style().visuals.selection;
            assert!(contrast(s.bg_fill, s.stroke.color) >= 4.5, "fields, dark {dark}: {}", contrast(s.bg_fill, s.stroke.color));
            for et in crate::theme::EDITOR_THEMES {
                w.app.s.editor_theme = et.name.into();
                w.app.queue.push(Cmd::SelectAll);
                w.frame(vec![]);
                // the colours the note's only word is drawn with
                let shapes = w.shapes(true, vec![]);
                let galley = shapes.iter().find_map(|c| match &c.shape {
                    Shape::Text(t) if t.galley.text() == "text\n" => Some(&t.galley),
                    _ => None,
                });
                let row = &galley.unwrap().rows[0];
                let drawn: std::collections::HashSet<_> = row.visuals.mesh.vertices[row.visuals.glyph_vertex_range.clone()].iter().map(|v| v.color).collect();
                assert_eq!(drawn, [et.fg].into(), "{}", et.name);
                assert!(contrast(et.fg, et.selection) >= 4.5, "{}", et.name);
            }
        }
    }

    /// F2 renames the active document's file in the tree, with the name selected but not its ending. The
    /// tab keeps its unsaved text, and typing goes on in it.
    #[test]
    fn f2_renames_the_active_documents_file() {
        let mut w = Window::with("rename", &["Oven/log.md", "a.md"]);
        w.app.open_path(&w.dir.join("Oven").join("log.md"));
        w.frame(vec![]);
        w.typed("unsaved ");
        assert!(w.app.docs[0].dirty);
        let text = w.app.docs[0].text.clone();
        w.app.s.typst_template = Some(w.dir.join("Oven").join("t").join("template.json"));

        // Escape and the same name change nothing
        for key in [egui::Key::Escape, egui::Key::Enter] {
            w.key(egui::Key::F2);
            w.frame(vec![]);
            w.frame(vec![]);
            assert_eq!(w.app.folders.naming.as_ref().unwrap().name, "log.md");
            w.key(key);
            assert!(w.app.folders.naming.is_none());
        }

        w.key(egui::Key::F2);
        w.frame(vec![]);
        w.typed("Cure drift");
        assert_eq!(w.app.folders.naming.as_ref().unwrap().name, "Cure drift.md");
        w.key(egui::Key::Enter);
        w.frame(vec![]);
        let new = w.dir.join("Oven").join("Cure drift.md");
        assert_eq!(std::fs::read(&new).unwrap(), b"text\n");
        assert!(!w.dir.join("Oven").join("log.md").exists());
        let d = &w.app.docs[0];
        assert_eq!((d.path.as_ref(), d.title.as_str(), d.text.as_str(), d.dirty), (Some(&new), "Cure drift.md", text.as_str(), true));
        assert_eq!(w.app.s.recent_files, std::slice::from_ref(&new));
        w.typed("more ");
        assert_eq!(w.app.docs[0].text.len(), text.len() + 5);
        // and it saves to the new file without asking
        assert!(w.app.save_doc(0, false));
        assert!(std::fs::read_to_string(&new).unwrap().contains("more"));
        assert!(!w.dir.join("Oven").join("log.md").exists());

        // a folder's whole name is selected, and what's in it follows
        w.app.queue.push(Cmd::RenamePath(Some(w.dir.join("Oven"))));
        w.frame(vec![]);
        w.frame(vec![]);
        w.typed("Cure oven");
        w.key(egui::Key::Enter);
        w.frame(vec![]);
        let dir = w.dir.join("Cure oven");
        assert_eq!(w.app.docs[0].path, Some(dir.join("Cure drift.md")));
        assert_eq!(w.app.s.typst_template, Some(dir.join("t").join("template.json")));
        assert_eq!(w.app.folders.expanded, [dir].into());
    }

    /// F2 says why when there's nothing in the tree to rename.
    #[test]
    fn f2_says_why_it_cant_rename() {
        let mut w = Window::with("rename-not", &[".hidden/a.md", "b.md"]);
        let outside = w.dir.with_extension("outside.md");
        std::fs::write(&outside, "").unwrap();
        for (path, why) in [(None, "Save the document"), (Some(outside.clone()), "open folder"), (Some(w.dir.join(".hidden").join("a.md")), "isn't shown")] {
            match path {
                Some(p) => w.app.open_path(&p),
                None => w.app.new_doc(String::new(), None),
            }
            w.app.status.clear();
            w.key(egui::Key::F2);
            w.frame(vec![]);
            w.frame(vec![]);
            assert!(w.app.status.contains(why) && w.app.status_err, "{}", w.app.status);
            assert!(w.app.folders.naming.is_none());
        }
        let _ = std::fs::remove_file(outside);
    }

    /// Dropping a row on a folder, or on a file in it, moves it there. Under the tree is the open folder.
    /// A drop where it can't go does nothing.
    #[test]
    fn a_row_is_moved_by_dragging_it() {
        let mut w = Window::with("drag", &["Oven/log.md", "Washer/x.md", "a.md"]);
        w.app.open_path(&w.dir.join("a.md"));
        w.app.folders.expanded.insert(w.dir.join("Oven"));
        let root = w.dir.clone();
        let drag = |w: &mut Window, from: &str, to: Option<&str>| {
            w.frame(vec![]);
            let drawn: Vec<_> = w.frame(vec![]).into_iter().filter(|(_, r)| r.left() < 300.0).collect();
            let from = Window::at(&drawn, from);
            let to = to.map_or(egui::pos2(200.0, 600.0), |t| Window::at(&drawn, t));
            let button = |pos, pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
            w.frame(vec![egui::Event::PointerMoved(from)]);
            w.frame(vec![button(from, true)]);
            w.frame(vec![egui::Event::PointerMoved(from + egui::vec2(12.0, 0.0))]);
            w.frame(vec![egui::Event::PointerMoved(to)]);
            let drawn = w.frame(vec![]);
            w.frame(vec![button(to, false)]);
            w.frame(vec![]);
            assert!(w.app.folders.drop_on.is_none());
            drawn.into_iter().map(|(t, _)| t).filter(|t| t.starts_with("Move ")).collect::<Vec<_>>()
        };

        assert_eq!(drag(&mut w, "a.md", Some("log.md")), ["Move a.md to Oven"]);
        assert!(root.join("Oven").join("a.md").is_file() && !root.join("a.md").exists());
        assert_eq!(w.app.docs[0].path, Some(root.join("Oven").join("a.md")));
        assert_eq!(w.app.docs.len(), 1);

        // onto itself, and where it already is
        assert!(drag(&mut w, "Oven", Some("log.md")).is_empty());
        assert!(drag(&mut w, "a.md", Some("Oven")).is_empty());
        assert!(root.join("Oven").join("a.md").is_file());

        drag(&mut w, "Oven", Some("Washer"));
        assert_eq!(w.app.docs[0].path, Some(root.join("Washer").join("Oven").join("a.md")));
        w.app.folders.expanded.insert(root.join("Washer"));
        drag(&mut w, "Oven", None);
        assert!(root.join("Oven").join("a.md").is_file() && !root.join("Washer").join("Oven").exists());

        // a file of that name is there already
        std::fs::write(root.join("a.md"), "other").unwrap();
        w.app.folders.refresh();
        w.app.run(&w.ctx.clone(), Cmd::MovePath { from: root.join("Oven").join("a.md"), dir: root.clone() });
        assert!(w.app.status_err && w.app.status.contains("already"), "{}", w.app.status);
        assert_eq!(std::fs::read(root.join("a.md")).unwrap(), b"other");
    }

    /// A stand-in for the Recycle Bin: what's deleted gets another ending.
    fn fake_trash(p: &std::path::Path) -> Result<(), String> {
        std::fs::rename(p, p.with_extension("trashed")).map_err(|e| e.to_string())
    }

    /// Deleting from the right-click menu asks first. Cancel leaves everything. Delete closes the tab, and
    /// nothing keeps the old path.
    #[test]
    fn deleting_a_file_asks_first_and_closes_its_tab() {
        let mut w = Window::with("delete", &["a.md", "b.md"]);
        w.app.trash = fake_trash;
        let a = w.dir.join("a.md");
        w.app.open_path(&a);
        w.app.open_path(&w.dir.join("b.md"));
        w.app.run(&w.ctx.clone(), Cmd::ActivateDoc(w.app.docs[0].id));
        for button in ["Cancel", "Delete"] {
            let drawn = w.frame(vec![]);
            let row = drawn.iter().find(|(t, r)| t == "a.md" && r.left() < 300.0).unwrap().1.center();
            let drawn = w.click(row, egui::PointerButton::Secondary);
            let drawn = w.click(Window::at(&drawn, "Delete..."), egui::PointerButton::Primary);
            assert!(a.exists() && w.app.docs.len() == 2);
            Window::at(&drawn, &format!("Move \"a.md\" to the {}?", crate::folder::TRASH));
            // the button is under the window's title, which says Delete too
            let at = drawn.iter().filter(|(t, _)| t == button).map(|(_, r)| r.center()).max_by(|a, b| a.y.total_cmp(&b.y)).unwrap();
            w.click(at, egui::PointerButton::Primary);
            assert!(w.app.dialog.is_none());
            assert_eq!(a.exists(), button == "Cancel");
        }
        assert_eq!(std::fs::read(w.dir.join("a.trashed")).unwrap(), b"text\n");
        assert_eq!(w.app.docs.iter().map(|d| d.title.as_str()).collect::<Vec<_>>(), ["b.md"]);
        assert_eq!((w.app.active, w.app.s.recent_files.as_slice()), (Some(0), std::slice::from_ref(&w.dir.join("b.md"))));
    }

    /// Unsaved text isn't dropped without being asked about, for every tab in a deleted folder.
    #[test]
    fn deleting_a_folder_with_unsaved_tabs_offers_to_save() {
        for (button, saved) in [("Cancel", false), ("Save and Delete", true), ("Delete Without Saving", false)] {
            let mut w = Window::with("delete-unsaved", &["Oven/a.md", "Oven/Deep/b.md", "Oven 2/c.md"]);
            w.app.trash = fake_trash;
            let oven = w.dir.join("Oven");
            for f in ["Oven/a.md", "Oven/Deep/b.md", "Oven 2/c.md"] {
                w.app.open_path(&w.dir.join(f));
            }
            w.app.docs[1].text = "new\n".into();
            w.app.docs[1].dirty = true;
            w.app.folders.expanded.insert(oven.clone());
            w.app.queue.push(Cmd::DeletePath(Some(oven.clone())));
            w.frame(vec![]);
            w.frame(vec![]);
            let drawn = w.frame(vec![]);
            Window::at(&drawn, &format!("Move the folder \"Oven\" and the 2 files in it to the {}?", crate::folder::TRASH));
            Window::at(&drawn, "\"b.md\" has changes that aren't saved.");
            w.click(Window::at(&drawn, button), egui::PointerButton::Primary);
            if button == "Cancel" {
                assert!(oven.is_dir() && w.app.docs.len() == 3 && w.app.docs[1].dirty);
                continue;
            }
            let text = std::fs::read_to_string(w.dir.join("Oven.trashed").join("Deep").join("b.md")).unwrap();
            assert_eq!(text, if saved { "new\n" } else { "text\n" });
            assert_eq!(w.app.docs.iter().map(|d| d.title.as_str()).collect::<Vec<_>>(), ["c.md"]);
            assert!(!w.app.folders.expanded.contains(&oven));
        }
    }

    /// If the system can't delete it, or the text can't be saved first, the file and its tab stay.
    #[test]
    fn a_delete_that_fails_keeps_the_file_and_the_tab() {
        let mut w = Window::with("delete-fails", &["a.md"]);
        let a = w.dir.join("a.md");
        w.app.open_path(&a);
        w.app.docs[0].text = "mine".into();
        w.app.docs[0].dirty = true;
        w.app.trash = |_| Err("the Recycle Bin is not available on this drive".into());
        w.app.delete_path(&a, false);
        assert!(matches!(&w.app.dialog, Some(Dialog::Info(_, why)) if why.contains("not available on this drive")));
        assert!(a.exists() && w.app.docs[0].dirty && w.app.docs[0].text == "mine");

        // another program changed it: saving asks, so nothing is deleted yet
        w.app.dialog = None;
        w.app.trash = fake_trash;
        std::fs::write(&a, "from somewhere else").unwrap();
        w.app.delete_path(&a, true);
        assert!(matches!(w.app.dialog, Some(Dialog::ChangedOnDisk(_))));
        assert_eq!(std::fs::read(&a).unwrap(), b"from somewhere else");
        assert_eq!(w.app.docs[0].text, "mine");

        // the open folder, and a document without a file
        w.app.dialog = None;
        w.app.run(&w.ctx.clone(), Cmd::DeletePath(Some(w.dir.clone())));
        w.app.new_doc("x".into(), None);
        w.app.run(&w.ctx.clone(), Cmd::DeletePath(None));
        assert!(w.app.dialog.is_none() && w.app.status_err);
    }

    /// "Show the active document in the folder" scrolls to it, even with a file name search on.
    #[test]
    fn the_active_document_is_scrolled_to() {
        let files: Vec<String> = (0..80).map(|i| format!("note {i:02}.md")).collect();
        let mut w = Window::with("track", &files.iter().map(String::as_str).collect::<Vec<_>>());
        let row = |drawn: &[(String, egui::Rect)]| drawn.iter().any(|(t, r)| t == "note 79.md" && r.left() < 300.0);
        w.app.open_path(&w.dir.join("note 79.md"));
        w.app.file_search = "note 0".into();
        w.frame(vec![]);
        assert!(!row(&w.frame(vec![])));
        w.app.queue.push(Cmd::TrackDocument);
        let mut drawn = vec![];
        for _ in 0..40 {
            drawn = w.frame(vec![]);
        }
        assert!(row(&drawn));
    }

    #[test]
    fn a_folders_badge_takes_two_letters() {
        for (name, badge) in [("pyroxene", "PY"), ("Tool Shed", "TS"), ("1-Projects", "1P"), ("my_notes_2026", "MN"), ("x", "X"), ("", "?"), ("Ölfass", "ÖL")] {
            assert_eq!(super::initials(name), badge, "{name:?}");
        }
    }

    #[test]
    fn a_folder_given_as_dot_is_named_for_the_folder_it_stands_for() {
        let here = std::env::current_dir().unwrap();
        assert_eq!(super::folder_name(std::path::Path::new(".")), here.file_name().unwrap().to_string_lossy());
        assert_eq!(super::folder_name(std::path::Path::new("/home/notes")), "notes");
    }

    #[test]
    fn breadcrumbs_run_from_the_folder_to_the_file() {
        let s = Settings { folder: Some(std::path::PathBuf::from("/work/notes")), ..Default::default() };
        let mut app = App::with_settings(s, None);
        assert_eq!(app.breadcrumbs(), ["notes"], "with nothing open, just the folder");
        app.new_doc("x".into(), Some(std::path::PathBuf::from("/work/notes/2026/december/plan.md")));
        assert_eq!(app.breadcrumbs(), ["notes", "2026", "december", "plan.md"]);
        app.new_doc("y".into(), Some(std::path::PathBuf::from("/elsewhere/other.md")));
        assert_eq!(app.breadcrumbs(), [app.docs[1].title.clone()], "a file outside the folder is just its title");
    }

    #[test]
    fn enter_runs_the_first_command_found() {
        let mut w = Window::with("palette-enter", &["plan.md"]);
        w.app.s.show_sidebar = false;
        w.frame(vec![]);
        w.app.queue.push(Cmd::Palette);
        w.frame(vec![]);
        w.frame(vec![]);
        w.typed("Toggle Sidebar");
        let drawn = w.frame(vec![]);
        Window::at(&drawn, "Toggle Sidebar");
        w.key(egui::Key::Enter);
        w.frame(vec![]);
        w.frame(vec![]);
        assert!(w.app.s.show_sidebar, "Enter ran nothing; the field still says {:?}", w.app.palette);
    }
}
