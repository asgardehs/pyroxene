//! Start page, tabs, find bar, editor, preview and status bar.

use crate::app::*;
use crate::code_colours::{Language, LINES_PER_FRAME};
use crate::fonts::bold;
use crate::gutter;
use crate::highlight;
use crate::markup::{self, MarkupAction};
use crate::preview;
use crate::theme::{self, EDITOR_THEMES, PREVIEW_THEMES};
use egui::text::CCursor;
use egui::{Align, Color32, Context, FontId, Id, Key, Layout, Margin, RichText, Sense, Shape, Stroke, Ui, Vec2};

/// Room in the line-number gutter besides the digits: space on its left, and between the numbers
/// and the text's own margin.
const GUTTER_PAD: f32 = 16.0;
const GUTTER_GAP: f32 = 4.0;

/// The character under `p`, a place in the laid-out text. None beside the text, where `cursor_from_pos` would give
/// the nearest one.
fn char_under(galley: &egui::Galley, p: Vec2) -> Option<usize> {
    let mut first = 0;
    for row in &galley.rows {
        if row.rect().y_range().contains(p.y) {
            let x = p.x - row.pos.x;
            return row.glyphs.iter().position(|g| g.pos.x <= x && x < g.max_x()).map(|n| first + n);
        }
        first += row.glyphs.len() + usize::from(row.ends_with_newline);
    }
    None
}

/// Underlines these characters of the text laid out at `at`, on each row they're on.
fn underline_chars(ui: &Ui, galley: &egui::Galley, at: egui::Pos2, chars: &std::ops::Range<usize>, color: egui::Color32) {
    let mut first = 0;
    for row in &galley.rows {
        let here = |ch: usize| ch.saturating_sub(first).min(row.glyphs.len());
        if let [a, .., b] | [a @ b] = &row.glyphs[here(chars.start)..here(chars.end)] {
            let place = at.to_vec2() + row.pos.to_vec2();
            let y = place.y + a.pos.y + 2.0;
            ui.painter().hline(place.x + a.pos.x..=place.x + b.max_x(), y, Stroke::new(1.0_f32, color));
        }
        first += row.glyphs.len() + usize::from(row.ends_with_newline);
    }
}

/// Paints the line numbers left of the editor's text (FEATURES.md §7): each line's number on its
/// first row, the cursor's line in the text colour. With word wrap off the editor also scrolls
/// sideways, so the gutter stays at the left edge and the text scrolls under it.
fn draw_gutter(ui: &Ui, out: &egui::text_edit::TextEditOutput, gutter_w: f32, size: f32, lh: f32, et: &theme::EditorTheme) {
    let galley = &out.galley;
    let nums = gutter::numbers(galley.rows.iter().map(|r| r.ends_with_newline));
    let cursor_line = out.cursor_range.map(|cr| gutter::line_of_row(&nums, galley.layout_from_cursor(cr.primary).row));
    let clip = ui.clip_rect();
    let painter = ui.painter();
    // where the gutter sits when not scrolled sideways: just left of the text's 14 px margin
    let home = out.galley_pos.x - 14.0 - gutter_w;
    let left = home.max(clip.left());
    if left > home {
        painter.rect_filled(egui::Rect::from_x_y_ranges(left..=left + gutter_w, clip.y_range()), 0.0, et.bg);
    }
    let right = left + gutter_w - GUTTER_GAP;
    let first = galley.rows.partition_point(|r| out.galley_pos.y + r.rect().max.y < clip.top());
    for (row, n) in galley.rows.iter().zip(&nums).skip(first) {
        let top = out.galley_pos.y + row.rect().min.y;
        if top > clip.bottom() {
            break;
        }
        let Some(n) = n else { continue };
        let color = if Some(*n) == cursor_line { et.fg } else { et.markup };
        // laid out with the editor's own font and line height, so the number sits on the row's baseline
        let mut job = egui::text::LayoutJob::default();
        job.append(&n.to_string(), 0.0, egui::TextFormat { font_id: FontId::monospace(size), color, line_height: Some(lh), ..Default::default() });
        let g = ui.fonts_mut(|f| f.layout_job(job));
        painter.galley(egui::pos2(right - g.size().x, top), g, color);
    }
}

/// The person's own logo files, decoded once, trimmed to their visible part and kept as textures.
pub(crate) fn logo_texture(ctx: &Context, cache: &mut std::collections::HashMap<&'static str, egui::TextureHandle>, key: &'static str) -> Option<egui::TextureHandle> {
    if let Some(t) = cache.get(key) {
        return Some(t.clone());
    }
    let bytes: &[u8] = match key {
        "welcome" => include_bytes!("../assets/brand/pyroxene-logo-welcome.png"),
        "dark-text" => include_bytes!("../assets/brand/pyroxene-logo-dark-text.png"),
        _ => include_bytes!("../assets/brand/pyroxene-icon-256.png"),
    };
    let img = image::load_from_memory(bytes).ok()?.to_rgba8();
    // trim fully transparent margins
    let (w, h) = img.dimensions();
    let (mut x0, mut y0, mut x1, mut y1) = (w, h, 0, 0);
    for (x, y, p) in img.enumerate_pixels() {
        if p[3] > 16 {
            x0 = x0.min(x);
            y0 = y0.min(y);
            x1 = x1.max(x);
            y1 = y1.max(y);
        }
    }
    let img = if x1 > x0 && y1 > y0 { image::imageops::crop_imm(&img, x0, y0, x1 - x0 + 1, y1 - y0 + 1).to_image() } else { img };
    let img = if img.width() > 900 {
        let nh = img.height() * 900 / img.width();
        image::imageops::resize(&img, 900, nh, image::imageops::FilterType::Triangle)
    } else {
        img
    };
    let ci = egui::ColorImage::from_rgba_unmultiplied([img.width() as usize, img.height() as usize], img.as_raw());
    let tex = ctx.load_texture(format!("logo-{key}"), ci, egui::TextureOptions::LINEAR);
    cache.insert(key, tex.clone());
    Some(tex)
}

impl App {
    pub(crate) fn start_page(&mut self, ui: &mut Ui) {
        let c = self.chrome();
        let a = theme::accents(c.dark);
        let full = ui.max_rect();
        let uv = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
        let logo = logo_texture(ui.ctx(), &mut self.logos, if c.dark { "welcome" } else { "dark-text" });
        // faint watermark of the logo, low on the left
        if let Some(t) = &logo {
            let w = (full.width() * 0.95).min(900.0);
            let size = Vec2::new(w, w * t.size()[1] as f32 / t.size()[0] as f32);
            let r = egui::Rect::from_min_size(egui::pos2(full.left() + full.width() * 0.06, full.top() + full.height() * 0.52), size);
            ui.painter().image(t.id(), r, uv, Color32::from_white_alpha(if c.dark { 10 } else { 16 }));
        }

        let col_w = 558.0_f32.min(full.width() - 40.0);
        let block_h = 380.0;
        let top = (full.center().y - block_h / 2.0).max(full.top() + 20.0);
        let col = egui::Rect::from_min_size(egui::pos2(full.center().x - col_w / 2.0, top), Vec2::new(col_w, block_h + 220.0));
        let mut cui = ui.new_child(egui::UiBuilder::new().max_rect(col).layout(Layout::top_down(Align::Min)));
        let ui = &mut cui;
        match &logo {
            Some(t) => {
                let w = 420.0_f32.min(col_w);
                let h = w * t.size()[1] as f32 / t.size()[0] as f32;
                ui.add(egui::Image::new((t.id(), Vec2::new(w, h)))).on_hover_text("Pyroxene");
                ui.add_space(6.0);
            }
            None => {
                ui.label(RichText::new("Pyroxene").size(56.0).family(bold()).color(c.text_dim));
            }
        }
        ui.label(RichText::new("Notes that live next to your work").size(22.0).family(bold()).color(c.text));
        ui.add_space(24.0);
        let head = |ui: &mut Ui, t: &str| {
            ui.label(RichText::new(t).size(21.0).color(a.purple));
        };
        let link = |ui: &mut Ui, t: &str| -> bool { ui.add(egui::Link::new(RichText::new(t).size(14.0).underline().color(c.link))).clicked() };
        let q = &mut self.queue;
        let dark = self.s.dark;
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_width(336.0);
                ui.spacing_mut().item_spacing.y = 4.0;
                head(ui, "Start");
                let row = |ui: &mut Ui, t: &str, key: &str| -> bool {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        let r = link(ui, t);
                        if !key.is_empty() {
                            ui.label(RichText::new(format!("- {key}")).size(14.0).color(c.text));
                        }
                        r
                    })
                    .inner
                };
                if row(ui, "New Document", "ctrl-n") {
                    q.push(Cmd::New);
                }
                if row(ui, "Markdown Basics", "") {
                    q.push(Cmd::Sample);
                }
                if row(ui, "Open Document...", "ctrl-o") {
                    q.push(Cmd::Open);
                }
                if row(ui, "Toggle Folder Browser", "ctrl-shift-b") {
                    q.push(Cmd::ToggleSidebar);
                }
                if row(ui, "Clone a Repository...", "") {
                    q.push(Cmd::GitClone);
                }
            });
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 4.0;
                ui.add_space(3.0);
                head(ui, "Settings");
                if link(ui, "Configure the editor") {
                    q.push(Cmd::Settings);
                }
                if link(ui, "Keyboard shortcuts") {
                    q.push(Cmd::Shortcuts);
                }
                if link(ui, if dark { "Switch to Dagr (light) theme" } else { "Switch to Nótt (dark) theme" }) {
                    q.push(Cmd::ToggleTheme);
                }
            });
        });
        ui.add_space(20.0);
        head(ui, "Recent Files");
        for p in self.s.recent_files.iter().take(5) {
            let name = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            if link(ui, &name) {
                q.push(Cmd::OpenPath(p.clone()));
            }
        }
        ui.add_space(14.0);
        head(ui, "Recent Folders");
        for p in self.s.recent_folders.iter().take(4) {
            if link(ui, &p.display().to_string()) {
                q.push(Cmd::SetFolder(p.clone()));
            }
        }
    }

    /// The open documents as rounded tabs along the top of the editor island. The active one is
    /// filled and edged in the focus colour; a tab's close button shows on the active or hovered tab.
    pub(crate) fn tabs(&mut self, ui: &mut Ui) {
        let c = self.chrome();
        let a = theme::accents(c.dark);
        let x = theme::chrome_extra(c.dark);
        egui::ScrollArea::horizontal().id_salt("tabs_scroll").scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                for (i, d) in self.docs.iter().enumerate() {
                    let active = Some(i) == self.active;
                    let title = format!("{}{}", d.title, if d.dirty { " •" } else { "" });
                    // One click area per tab, laid out by hand, so the close button isn't covered by
                    // another widget: a click on it closes, anywhere else switches to the tab.
                    let galley = ui.fonts_mut(|f| f.layout_no_wrap(title.clone(), FontId::proportional(13.5), c.text));
                    let w = 10.0 + 16.0 + 6.0 + galley.size().x + 6.0 + 18.0 + 6.0;
                    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 30.0), Sense::click());
                    let close_rect = egui::Rect::from_center_size(egui::pos2(rect.right() - 15.0, rect.center().y), Vec2::splat(18.0));
                    let over_close = resp.hover_pos().map(|p| close_rect.contains(p)).unwrap_or(false);
                    let p = ui.painter();
                    if active {
                        p.rect_filled(rect, 7.0, x.focus.gamma_multiply(0.35));
                        p.rect_stroke(rect, 7.0, egui::Stroke::new(1.0_f32, x.focus), egui::StrokeKind::Inside);
                    } else if resp.hovered() {
                        p.rect_filled(rect, 7.0, x.hover);
                    }
                    let name = d.path.as_deref().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "untitled.md".into());
                    let ppp = ui.ctx().pixels_per_point();
                    if let Some(tex) = self.file_icons.get(ui.ctx(), crate::file_icons::for_file(&name), false, !c.dark, (16.0 * ppp).round() as u32) {
                        let snap = |v: f32| (v * ppp).round() / ppp;
                        let at = egui::pos2(snap(rect.left() + 10.0), snap(rect.center().y - 8.0));
                        let uv = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
                        p.image(tex.id(), egui::Rect::from_min_size(at, Vec2::splat(16.0)), uv, Color32::WHITE);
                    }
                    let text_col = if active || resp.hovered() { c.text } else { c.text.gamma_multiply(0.72) };
                    p.galley(egui::pos2(rect.left() + 32.0, rect.center().y - galley.size().y / 2.0), galley, text_col);
                    if active || resp.hovered() {
                        if over_close {
                            p.rect_filled(close_rect, 4.0, x.hover);
                        }
                        let x_col = if over_close { a.red } else { crate::app_ui::icon_color(&c, false) };
                        self.ui_icons.paint(ui, "x", close_rect.center(), 13.0, x_col);
                    }
                    if resp.clicked() {
                        if over_close {
                            self.queue.push(Cmd::CloseDoc(d.id));
                        } else {
                            self.queue.push(Cmd::ActivateDoc(d.id));
                        }
                    }
                    if resp.middle_clicked() {
                        self.queue.push(Cmd::CloseDoc(d.id));
                    }
                    if over_close {
                        resp.on_hover_text("Close (Ctrl+W)");
                    } else if let Some(path) = &d.path {
                        resp.on_hover_text(path.display().to_string());
                    }
                }
                if crate::app_ui::icon_button(ui, &mut self.ui_icons, &c, "plus", 14.0, false, "New document (Ctrl+N)").clicked() {
                    self.queue.push(Cmd::New);
                }
            });
        });
    }

    pub(crate) fn find_bar(&mut self, ui: &mut Ui, ctx: &Context) {
        let (mut close, mut next, mut prev, mut rep, mut rep_all) = (false, false, false, false, false);
        if let Some(f) = self.find.as_mut() {
            ui.horizontal(|ui| {
                ui.add_space(6.0);
                let r = ui.add(egui::TextEdit::singleline(&mut f.query).id(Id::new("find_query")).hint_text("Find").desired_width(200.0));
                if f.focus {
                    r.request_focus();
                    f.focus = false;
                }
                if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                    next = true;
                    r.request_focus();
                }
                if ui.button("▼").on_hover_text("Find next (F3)").clicked() {
                    next = true;
                }
                if ui.button("▲").on_hover_text("Find previous (Shift+F3)").clicked() {
                    prev = true;
                }
                ui.checkbox(&mut f.case, "Match case");
                if ui.selectable_label(f.show_replace, "Replace ▸").clicked() {
                    f.show_replace = !f.show_replace;
                }
                if f.show_replace {
                    ui.add(egui::TextEdit::singleline(&mut f.replace).hint_text("Replace with").desired_width(160.0));
                    if ui.button("Replace").clicked() {
                        rep = true;
                    }
                    if ui.button("Replace All").clicked() {
                        rep_all = true;
                    }
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.add(egui::Button::new("✖").frame_when_inactive(false)).on_hover_text("Close (Esc)").clicked() {
                        close = true;
                    }
                });
            });
        }
        if next {
            self.find_step(ctx, false);
        }
        if prev {
            self.find_step(ctx, true);
        }
        if rep {
            self.replace_one(ctx);
        }
        if rep_all {
            self.replace_all(ctx);
        }
        if close {
            self.find = None;
            self.focus_editor = true;
        }
    }

    pub(crate) fn editor(&mut self, ui: &mut Ui, i: usize) {
        let et = theme::editor_theme(&self.s.editor_theme);
        let size = self.s.editor_font_size * self.s.editor_zoom as f32 / 100.0;
        let lh = (size * self.s.line_height).round();
        let wrap = self.s.word_wrap;
        let max_w = if self.distraction { 960.0 } else { self.s.centered_max_width };
        let hl_line = self.s.highlight_active_line;
        let line_numbers = self.s.line_numbers;
        let focus = std::mem::take(&mut self.focus_editor);
        let scroll_to = self.scroll_to.take();
        let spell_on = self.s.spell_check;
        let spell_lang = self.speller.key_extra(Language::of(self.docs[i].path.as_deref()));
        let spell = if spell_on { self.spell_cache.clone() } else { None };
        // red for spelling, the accent the toolbar's icons use for grammar
        let (red, grammar_colour) = (theme::accents(et.dark).red, theme::accents(et.dark).cyan);
        let language = Language::of(self.docs[i].path.as_deref());
        let theme_key = format!("{}{}{}{language:?}{}", et.name, size, lh, spell.as_ref().map(|(k, r)| k ^ r.len() as u64).unwrap_or(0));
        let doc = &mut self.docs[i];
        let id = doc.editor_id();
        let cache = &mut self.hl_cache;
        let code_colours = &mut self.code_colours;
        let mut frac = None;
        let mut changed = false;
        let mut right_click: Option<usize> = None;
        let mut menu_cmds: Vec<Cmd> = Vec::new();
        let finding_menu = self.finding_menu.clone();
        let link_menu = &mut self.link_menu;
        let (links, link_fields) = (&mut self.editor_links, &self.s.link_fields);
        egui::Frame::new().fill(et.bg).show(ui, |ui| {
            ui.set_min_size(ui.available_size());
            let avail_w = ui.available_width();
            let side = if wrap && avail_w > max_w + 32.0 { (avail_w - max_w) / 2.0 } else { 14.0 };
            {
                let v = ui.visuals_mut();
                v.selection.bg_fill = et.selection;
                v.selection.stroke.color = et.fg; // the selected text
                v.text_cursor.stroke = Stroke::new(2.0_f32, et.cursor);
                v.extreme_bg_color = et.bg;
            }
            let sa = if wrap { egui::ScrollArea::vertical() } else { egui::ScrollArea::both() };
            let out = sa.id_salt(("ed_scroll", doc.id)).auto_shrink([false, false]).show(ui, |ui| {
                let bg_idx = ui.painter().add(Shape::Noop);
                let mut layouter = |ui: &Ui, buf: &dyn egui::TextBuffer, wrap_w: f32| {
                    let text = buf.as_str();
                    let h = hash_str(text, &theme_key);
                    let mut job = match cache {
                        Some((k, j)) if *k == h => j.clone(),
                        _ => {
                            let (mut j, done) = code_colours.job(text, language, et, size, lh, LINES_PER_FRAME);
                            // spelling and grammar, only when checked against this exact text
                            if let Some((k, ranges)) = &spell {
                                if *k == hash_str(text, &spell_lang) {
                                    let colour = |kind| if kind == crate::spell::Kind::Spelling { red } else { grammar_colour };
                                    let marks: Vec<_> = ranges.iter().map(|(r, kind)| (r.clone(), colour(*kind))).collect();
                                    highlight::underline(&mut j, &marks);
                                }
                            }
                            if done {
                                *cache = Some((h, j.clone()));
                            } else {
                                // a long file: the next frame colours more of it
                                *cache = None;
                                ui.ctx().request_repaint();
                            }
                            j
                        }
                    };
                    job.wrap.max_width = if wrap { wrap_w } else { f32::INFINITY };
                    ui.fonts_mut(|f| f.layout_job(job))
                };
                // centre a text column no wider than the configured width
                let extra = (side - 14.0).max(0.0);
                // the line numbers go left of the text's own margin, in the centring space when it's
                // wide enough, so turning them on doesn't move the text
                let gutter_w = if line_numbers {
                    let lines = doc.text.bytes().filter(|b| *b == b'\n').count() + 1;
                    let char_w = ui.fonts_mut(|f| f.glyph_width(&FontId::monospace(size), '0'));
                    gutter::digits(lines) as f32 * char_w + GUTTER_PAD
                } else {
                    0.0
                };
                let lead = extra.max(gutter_w);
                let col_w = (avail_w - lead - extra).max(100.0);
                // a short note's field fills the pane, so a click below the text goes to it. egui takes that
                // height only in rows, so the bottom margin takes what's left over. A point less than
                // there is, because egui rounds sizes up, and a scrollbar would show.
                let (top, least) = (12, 20);
                let row_h = ui.fonts_mut(|f| f.row_height(&FontId::monospace(size)));
                let room = ui.available_height() - 1.0 - top as f32;
                let rows = ((room - least as f32) / row_h).max(1.0) as usize;
                let bottom = ((room - rows as f32 * row_h) as i8).max(least);
                let te = egui::TextEdit::multiline(&mut doc.text)
                    .id(id)
                    .frame(egui::Frame::new().inner_margin(Margin { left: 14, right: 14, top, bottom }))
                    .font(FontId::monospace(size))
                    .text_color(et.fg)
                    .lock_focus(true)
                    .desired_width(if wrap { col_w } else { f32::INFINITY })
                    .desired_rows(rows)
                    .min_size(Vec2::new(col_w, 0.0))
                    .layouter(&mut layouter);
                let out = ui.horizontal_top(|ui| {
                    ui.add_space(lead);
                    te.show(ui)
                }).inner;
                if line_numbers {
                    draw_gutter(ui, &out, gutter_w, size, lh, et);
                }
                if out.response.changed() {
                    doc.dirty = true;
                    changed = true;
                }
                let mut link_at = |p: egui::Pos2| {
                    let ch = char_under(&out.galley, p - out.galley_pos).filter(|_| language == Language::Markdown)?;
                    links.at(&doc.text, link_fields, ch)
                };
                // a plain click places the cursor, so a link's text can be edited
                let held = ui.input(|i| i.modifiers.command && !i.modifiers.shift && !i.modifiers.alt);
                if let Some((chars, link)) = out.response.hover_pos().filter(|_| held).and_then(&mut link_at) {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                    underline_chars(ui, &out.galley, out.galley_pos, &chars, et.link);
                    if out.response.clicked() {
                        menu_cmds.push(Cmd::FollowLink { doc: doc.id, link });
                    }
                }
                if out.response.secondary_clicked() {
                    *link_menu = out.response.interact_pointer_pos().and_then(&mut link_at).map(|(_, link)| link);
                    if let Some(p) = out.response.interact_pointer_pos() {
                        right_click = Some(out.galley.cursor_from_pos(p - out.galley_pos).index);
                    }
                }
                out.response.context_menu(|ui| {
                    ui.set_min_width(200.0);
                    if let Some(f) = &finding_menu {
                        finding_menu_items(ui, f, &mut menu_cmds);
                    }
                    if let Some(link) = link_menu.as_ref() {
                        if ui.add(egui::Button::new("Open Link").shortcut_text("Ctrl+Click")).clicked() {
                            menu_cmds.push(Cmd::FollowLink { doc: doc.id, link: link.clone() });
                            ui.close();
                        }
                        ui.separator();
                    }
                    for (label, key, cmd) in [
                        ("Bold", "Ctrl+B", Cmd::Markup(MarkupAction::Bold)),
                        ("Italic", "Ctrl+I", Cmd::Markup(MarkupAction::Italic)),
                        ("Inline Code", "Ctrl+`", Cmd::Markup(MarkupAction::InlineCode)),
                        ("Insert Link...", "Ctrl+K", Cmd::Link),
                        ("Cut", "Ctrl+X", Cmd::Cut),
                        ("Copy", "Ctrl+C", Cmd::Copy),
                        ("Copy as HTML", "Ctrl+Shift+C", Cmd::CopyHtml),
                        ("Remove Markdown Formatting", "Ctrl+Shift+Z", Cmd::RemoveFormatting),
                    ] {
                        if ui.add(egui::Button::new(label).shortcut_text(key)).clicked() {
                            menu_cmds.push(cmd);
                            ui.close();
                        }
                    }
                });
                if focus {
                    out.response.request_focus();
                }
                if let Some(cr) = out.cursor_range {
                    let rect = out.galley.pos_from_cursor(cr.primary).translate(out.galley_pos.to_vec2());
                    if hl_line && out.response.has_focus() {
                        let full = egui::Rect::from_x_y_ranges(ui.max_rect().x_range(), rect.y_range());
                        ui.painter().set(bg_idx, Shape::rect_filled(full, 0.0, et.active_line));
                    }
                }
                if let Some(ch) = scroll_to {
                    let rect = out.galley.pos_from_cursor(CCursor::new(ch)).translate(out.galley_pos.to_vec2());
                    ui.scroll_to_rect(rect.expand(lh), Some(Align::Center));
                }
            });
            let max = (out.content_size.y - out.inner_rect.height()).max(1.0);
            frac = Some((out.state.offset.y / max).clamp(0.0, 1.0));
        });
        if let Some(f) = frac {
            if (f - self.editor_frac).abs() > 0.0005 {
                self.sync_preview = Some(f);
            }
            self.editor_frac = f;
        }
        if changed {
            self.last_edit = std::time::Instant::now();
        }
        if let Some(ch) = right_click {
            self.prepare_finding_menu(ch);
        }
        self.queue.extend(menu_cmds);
    }

    pub(crate) fn preview(&mut self, ui: &mut Ui, i: usize) {
        if crate::app_pages::has_pages_switch(&self.docs[i]) && !self.presentation {
            self.pages_switch(ui, i);
        }
        if crate::app_pages::shows_pages(&self.docs[i]) {
            return self.pages_pane(ui, i);
        }
        let pt = *theme::preview_theme(&self.s.preview_theme);
        let key = hash_str(&self.docs[i].text, if self.s.soft_breaks_as_hard { "h" } else { "s" });
        if self.pv_cache.as_ref().map(|(k, _)| *k) != Some(key) {
            // the preview follows when typing pauses
            let slow = self.docs[i].text.lines().count() > crate::app_cmd::PREVIEW_SLOW_LINES;
            let wait = if slow { crate::app_cmd::PREVIEW_REFRESH_SLOW_MS } else { crate::app_cmd::PREVIEW_REFRESH_MS };
            let since = self.last_edit.elapsed().as_millis();
            let showing_this_doc = self.pv_doc == Some(self.docs[i].id);
            if self.pv_cache.is_some() && showing_this_doc && since < wait {
                ui.ctx().request_repaint_after(std::time::Duration::from_millis((wait - since) as u64 + 5));
            } else {
                let blocks = preview::parse(&self.docs[i].text, self.s.soft_breaks_as_hard);
                self.pv_cache = Some((key, blocks));
                self.pv_doc = Some(self.docs[i].id);
            }
        }
        let size = preview::BASE_SIZE * self.s.preview_zoom as f32 / 100.0;
        let sync = self.sync_preview.take();
        let shown = self.pv_cache.as_ref().map_or(0, |(k, _)| *k);
        self.update_preview_links(i, shown);
        let mut cx = preview::Ctx {
            broken: self.pv_links.broken.clone(),
            images: self.pv_links.images.clone(),
            pictures: self.pictures.made.clone(),
            ..preview::Ctx::new(pt, size)
        };
        let rows = &self.pv_links.rows;
        let blocks = &self.pv_cache.as_ref().unwrap().1;
        let doc_id = self.docs[i].id;
        let mut max_scroll = self.preview_max;
        egui::Frame::new().fill(pt.bg).show(ui, |ui| {
            ui.set_min_size(ui.available_size());
            ui.visuals_mut().override_text_color = None;
            let mut sa = egui::ScrollArea::vertical().id_salt(("pv_scroll", doc_id)).auto_shrink([false, false]);
            if let Some(f) = sync {
                sa = sa.vertical_scroll_offset(f * max_scroll);
            }
            let out = sa.show(ui, |ui| {
                let w = ui.available_width();
                let content_w = (w - 2.0 * size * 1.5).clamp(100.0, 980.0);
                let pad = ((w - content_w) / 2.0).max(0.0);
                ui.add_space(size * 1.2);
                ui.horizontal_top(|ui| {
                    ui.add_space(pad);
                    ui.vertical(|ui| {
                        ui.set_width(content_w);
                        ui.spacing_mut().item_spacing.y = 4.0;
                        if !rows.is_empty() {
                            preview::render(ui, rows, &mut cx);
                            ui.add_space(size);
                        }
                        preview::render(ui, blocks, &mut cx);
                    });
                });
                ui.add_space(size * 3.0);
            });
            max_scroll = (out.content_size.y - out.inner_rect.height()).max(0.0);
        });
        self.preview_max = max_scroll;
        let (clicked_link, wanted) = (cx.clicked_link.take(), std::mem::take(&mut cx.wanted));
        // or the pictures would be copied to be changed
        drop(cx);
        self.pictures.update(ui.ctx(), self.pv_links.images.values(), wanted, self.folders.changes);
        if let Some(link) = clicked_link {
            self.queue.push(Cmd::FollowLink { doc: doc_id, link });
        }
    }

    /// The bar along the bottom, on the frame. On the left, where the active document is (folder ›
    /// folders › file), or the latest message while it's fresh. On the right, plain text for the
    /// cursor, line endings and encoding, and flat menus for zoom and the two themes.
    pub(crate) fn status_bar(&mut self, ui: &mut Ui, ctx: &Context) {
        let c = self.chrome();
        let x = theme::chrome_extra(c.dark);
        let busy = self.git_job.is_some() || self.typst_job.is_some();
        if self.status != "Ready" && !busy && self.status_at.elapsed().as_secs() > 6 {
            self.status = "Ready".into();
            self.status_err = false;
        }
        let dim = c.text.gamma_multiply(0.72);
        ui.horizontal_centered(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            if self.status != "Ready" || busy {
                let (r, _) = ui.allocate_exact_size(Vec2::new(12.0, 12.0), Sense::hover());
                let dot = if busy { x.warning } else if self.status_err { c.error_red } else { c.ok_green };
                ui.painter().circle_filled(r.center(), 4.0, dot);
                ui.add(egui::Label::new(RichText::new(&self.status).size(13.0).color(c.text)).truncate());
            } else {
                for (n, part) in self.breadcrumbs().iter().enumerate() {
                    if n > 0 {
                        let (r, _) = ui.allocate_exact_size(Vec2::new(12.0, 16.0), Sense::hover());
                        self.ui_icons.paint(ui, "chevron-right", r.center(), 11.0, c.text_dim);
                    }
                    ui.label(RichText::new(part).size(13.0).color(dim));
                }
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                let mut s = std::mem::take(&mut self.s);
                flat_menu(ui, &c, &format!("Preview: {}", s.preview_theme), "Preview theme", |ui| {
                    for t in PREVIEW_THEMES {
                        if ui.selectable_label(s.preview_theme == t.name, t.name).clicked() {
                            s.preview_theme = t.name.to_string();
                        }
                    }
                });
                flat_menu(ui, &c, &format!("Editor: {}", s.editor_theme), "Editor theme", |ui| {
                    for t in EDITOR_THEMES {
                        if ui.selectable_label(s.editor_theme == t.name, t.name).clicked() {
                            s.editor_theme = t.name.to_string();
                        }
                    }
                });
                let zoom = format!("{}%", s.editor_zoom);
                flat_menu(ui, &c, &zoom, "Zoom for the editor and the preview", |ui| {
                    ui.horizontal_top(|ui| {
                        for (label, value) in [("Editor", &mut s.editor_zoom), ("Preview", &mut s.preview_zoom)] {
                            ui.vertical(|ui| {
                                ui.label(RichText::new(label).size(12.0).color(c.text_dim));
                                for z in ZOOMS {
                                    ui.selectable_value(value, z, format!("{z}%"));
                                }
                            });
                        }
                    });
                });
                let warnings = self.page_warnings();
                if !warnings.is_empty() {
                    let list = warnings.iter().map(ToString::to_string).collect::<Vec<_>>().join("\n");
                    let n = warnings.len();
                    ui.label(RichText::new(format!("⚠ {n} Typst warning{}", if n == 1 { "" } else { "s" })).size(13.0).color(x.warning))
                        .on_hover_text(list);
                    ui.add_space(6.0);
                }
                // in a narrow window, what doesn't fit beside the file's name is left out
                if let Some(v) = crate::update::newer(&s).filter(|_| ui.available_width() > 150.0) {
                    let text = RichText::new(format!("Pyroxene {v} is out")).size(13.0).color(c.ok_green);
                    if ui.link(text).on_hover_text("Opens its page on GitHub").clicked() {
                        self.queue.push(Cmd::OpenRelease);
                    }
                    ui.add_space(6.0);
                }
                let plain = |ui: &mut Ui, text: String| {
                    if ui.available_width() < 70.0 {
                        return;
                    }
                    ui.add_space(6.0);
                    ui.label(RichText::new(text).size(13.0).color(dim));
                };
                let not_utf8 = self.active.and_then(|i| self.docs[i].not_utf8);
                plain(ui, not_utf8.map_or("UTF-8", NotUtf8::name).into());
                if let Some(i) = self.active {
                    let d = &self.docs[i];
                    plain(ui, if d.crlf { "CRLF" } else { "LF" }.into());
                    let sel = get_sel(ctx, d.editor_id(), markup::char_count(&d.text));
                    let (ln, col) = markup::line_col(&d.text, sel.1);
                    plain(ui, format!("{ln}:{col}"));
                    if ui.available_width() > 360.0 {
                        let words = d.text.split_whitespace().count();
                        plain(ui, format!("{words} words"));
                    }
                }
                self.s = s;
            });
        });
    }

    /// Where the active document is, for the status bar: the open folder's name, the folders
    /// between, and the file. A file outside the folder (or unsaved) is just its title.
    pub(crate) fn breadcrumbs(&self) -> Vec<String> {
        let Some(d) = self.active.and_then(|i| self.docs.get(i)) else {
            return self.s.folder.as_deref().map(|f| vec![crate::app_ui::folder_name(f)]).unwrap_or_default();
        };
        let inside = match (&self.s.folder, &d.path) {
            (Some(root), Some(path)) => path.strip_prefix(root).ok().map(|rel| (root, rel)),
            _ => None,
        };
        match inside {
            Some((root, rel)) => {
                let mut parts = vec![crate::app_ui::folder_name(root)];
                parts.extend(rel.iter().map(|p| p.to_string_lossy().into_owned()));
                parts
            }
            None => vec![d.title.clone()],
        }
    }
}

/// The zoom levels offered for the editor and the preview.
const ZOOMS: [u32; 10] = [50, 75, 90, 100, 110, 125, 150, 175, 200, 250];

/// A status bar entry that opens a menu: plain text, a rounded fill when hovered or open.
fn flat_menu(ui: &mut Ui, c: &theme::Chrome, text: &str, tip: &str, add: impl FnOnce(&mut Ui)) {
    let galley = ui.fonts_mut(|f| f.layout_no_wrap(text.to_string(), FontId::proportional(13.0), c.text));
    let (r, resp) = ui.allocate_exact_size(Vec2::new(galley.size().x + 14.0, 22.0), Sense::click());
    let open = egui::Popup::is_id_open(ui.ctx(), egui::Popup::default_response_id(&resp));
    if resp.hovered() || open {
        ui.painter().rect_filled(r, 5.0, theme::chrome_extra(c.dark).hover);
    }
    let col = if resp.hovered() || open { c.text } else { c.text.gamma_multiply(0.72) };
    ui.painter().galley(egui::pos2(r.left() + 7.0, r.center().y - galley.size().y / 2.0), galley, col);
    let resp = resp.on_hover_text(tip);
    egui::Popup::menu(&resp).show(add);
}

/// The top of the editor's right-click menu for a spelling or grammar finding: what Harper says,
/// its fixes, then Add to dictionary (spelling), Ignore, and Turn off this rule (grammar).
fn finding_menu_items(ui: &mut Ui, f: &crate::spell::Finding, cmds: &mut Vec<Cmd>) {
    use crate::spell::Kind;
    ui.set_max_width(320.0);
    ui.label(RichText::new(&f.message).small());
    if f.suggestions.is_empty() {
        ui.label(RichText::new("No suggestions").italics());
    }
    for s in &f.suggestions {
        let label = if s.trim().is_empty() { format!("Remove \"{}\"", f.text) } else { s.clone() };
        if ui.button(RichText::new(label).strong()).clicked() {
            cmds.push(Cmd::ReplaceRange(f.chars.start, f.chars.end, s.clone()));
            ui.close();
        }
    }
    ui.separator();
    if f.kind == Kind::Spelling && ui.button(format!("Add \"{}\" to dictionary", f.text)).clicked() {
        cmds.push(Cmd::AddWord(f.text.clone()));
        ui.close();
    }
    if ui.button("Ignore").clicked() {
        cmds.push(Cmd::IgnoreFinding(f.rule.clone(), f.text.clone()));
        ui.close();
    }
    if f.kind == Kind::Grammar && ui.button(format!("Turn off \"{}\"", crate::spell::rule_name(&f.rule))).clicked() {
        cmds.push(Cmd::RuleOff(f.rule.clone()));
        ui.close();
    }
    ui.separator();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Settings;

    /// One frame of the editor for the first document, filling a 900 x 600 window. Returns every
    /// piece of text painted, with where it was painted.
    fn editor_frame(app: &mut App, ctx: &Context, events: Vec<egui::Event>) -> Vec<(String, egui::Pos2)> {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900.0, 600.0))),
            events,
            ..Default::default()
        };
        let out = ctx.run_ui(input, |ui| {
            egui::CentralPanel::default().frame(egui::Frame::NONE).show_inside(ui, |ui| app.editor(ui, app.docs.len() - 1));
        });
        out.shapes
            .into_iter()
            .filter_map(|c| match c.shape {
                Shape::Text(t) => Some((t.galley.text().to_string(), t.pos)),
                _ => None,
            })
            .collect()
    }

    fn app_with(text: &str, line_numbers: bool, word_wrap: bool) -> (App, Context) {
        let s = Settings { line_numbers, word_wrap, ..Settings::default() };
        let mut app = App::with_settings(s, None);
        app.new_doc(text.into(), None);
        let ctx = Context::default();
        crate::setup_fonts(&ctx);
        (app, ctx)
    }

    fn number(painted: &[(String, egui::Pos2)], n: &str) -> Option<egui::Pos2> {
        painted.iter().find(|(t, _)| t == n).map(|(_, p)| *p)
    }

    /// Only Markdown files get Markdown's colours. The text stays the same here, so this also checks
    /// that a rename (Save As) is noticed.
    #[test]
    fn the_file_name_decides_the_colours() {
        let (mut app, ctx) = app_with("# Heading\n**bold**\n", false, true);
        let mut colours = |path: &str| {
            app.docs[0].path = Some(path.into());
            editor_frame(&mut app, &ctx, vec![]);
            let job = &app.hl_cache.as_ref().unwrap().1;
            assert_eq!(job.text, "# Heading\n**bold**\n");
            job.sections.iter().map(|s| s.format.color).collect::<Vec<_>>()
        };
        let et = theme::editor_theme(&Settings::default().editor_theme);
        assert_eq!(colours("note.md")[0], et.heading);
        assert_eq!(colours("build.py")[..2], [et.quote, et.fg], "# starts a comment, and ** is an operator");
        let typst = colours("report.typ");
        assert!(typst.contains(&et.strong) && !typst.contains(&et.heading), "# starts code, not a heading: {typst:?}");
        for plain in ["notes.txt", "README", "main.rs"] {
            assert_eq!(colours(plain), [et.fg], "{plain}");
        }
        assert_eq!(colours("note.md")[0], et.heading);
    }

    /// A click anywhere under a short note's text goes to the note, down to the window's edge, at any
    /// text size. The empty room there isn't something to scroll.
    #[test]
    fn a_click_below_the_text_types_in_the_note() {
        for size in [9.0, 14.0, 15.5, 40.0] {
            for y in [300.0, 570.0, 597.0] {
                let (mut app, ctx) = app_with("one\ntwo", false, true);
                app.s.editor_font_size = size;
                let pos = egui::pos2(450.0, y);
                let press = |pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
                let before = number(&editor_frame(&mut app, &ctx, vec![]), "one\ntwo").unwrap();
                editor_frame(&mut app, &ctx, vec![egui::Event::PointerMoved(pos)]);
                editor_frame(&mut app, &ctx, vec![press(true)]);
                editor_frame(&mut app, &ctx, vec![press(false)]);
                let wheel = egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: egui::vec2(0.0, -200.0), phase: egui::TouchPhase::Move, modifiers: Default::default() };
                editor_frame(&mut app, &ctx, vec![wheel]);
                for _ in 0..10 {
                    editor_frame(&mut app, &ctx, vec![]);
                }
                let after = number(&editor_frame(&mut app, &ctx, vec![]), "one\ntwo").unwrap();
                assert_eq!(before, after, "size {size}: the note scrolled");
                editor_frame(&mut app, &ctx, vec![egui::Event::Text("!".into())]);
                assert_eq!(app.docs[0].text, "one\ntwo!", "size {size}, a click at {y}");
            }
        }
    }

    /// The gutter shows only when the setting is on, with a number left of the text for each line.
    #[test]
    fn line_numbers_are_drawn_only_when_turned_on() {
        let (mut app, ctx) = app_with("one\ntwo\nthree", false, true);
        let painted = editor_frame(&mut app, &ctx, vec![]);
        assert!(number(&painted, "1").is_none(), "{painted:?}");

        let (mut app, ctx) = app_with("one\ntwo\nthree", true, true);
        let painted = editor_frame(&mut app, &ctx, vec![]);
        let text = number(&painted, "one\ntwo\nthree").expect("the editor's text");
        let ys: Vec<f32> = ["1", "2", "3"].iter().map(|n| number(&painted, n).unwrap_or_else(|| panic!("no {n} in {painted:?}")).y).collect();
        assert!(ys[0] < ys[1] && ys[1] < ys[2], "{ys:?}");
        assert!(number(&painted, "1").unwrap().x < text.x, "numbers are left of the text");
        assert!(number(&painted, "4").is_none());
    }

    /// A centred text column has room on its left, so turning line numbers on doesn't move it. In
    /// a narrow window the text moves right to make room.
    #[test]
    fn line_numbers_use_the_centring_space() {
        let text_x = |line_numbers: bool, column: f32| {
            let (mut app, ctx) = app_with("one", line_numbers, true);
            app.s.centered_max_width = column;
            let painted = editor_frame(&mut app, &ctx, vec![]);
            number(&painted, "one").unwrap().x
        };
        assert_eq!(text_x(true, 500.0), text_x(false, 500.0), "centred: the text stays put");
        assert!(text_x(true, 970.0) > text_x(false, 970.0), "too narrow to centre: the text makes room");
    }

    /// Without word wrap the editor scrolls sideways; the numbers stay at its left edge.
    #[test]
    fn line_numbers_stay_in_view_when_scrolled_sideways() {
        let long = format!("{}\nshort", "word ".repeat(400));
        let (mut app, ctx) = app_with(&long, true, false);
        let before = editor_frame(&mut app, &ctx, vec![]);
        let one = number(&before, "1").expect("line 1");
        let text_x = number(&before, &long).unwrap().x;
        let hover = egui::Event::PointerMoved(egui::pos2(400.0, 100.0));
        let wheel = egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: egui::vec2(-2000.0, 0.0), phase: egui::TouchPhase::Move, modifiers: Default::default() };
        let mut after = Vec::new();
        for i in 0..60 {
            let events = if i == 0 { vec![hover.clone(), wheel.clone()] } else { vec![hover.clone()] };
            after = editor_frame(&mut app, &ctx, events);
        }
        assert!(number(&after, &long).unwrap().x < text_x - 500.0, "the text scrolled: {after:?}");
        // within half a pixel: the position is reached by different sums before and after the
        // scroll, and with a font other than Consolas they differ in the last float digits
        let moved = number(&after, "1").expect("line 1 after scrolling") - one;
        assert!(moved.length() < 0.5, "the number stayed where it was, but moved {moved:?}");
    }
}
