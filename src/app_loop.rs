//! The main loop: `impl eframe::App for App`. Each frame, eframe calls `logic` and then, while the
//! window can be seen, `ui`. `logic` handles dropped files, the close button, Git polling, spelling,
//! keys and the recovery copies; `ui` lays out the panels, then runs the dialogs and any queued
//! commands. `on_exit` saves the settings and clears the recovery copies.

use crate::app::*;
use crate::theme;
use egui::{Align, Context, Layout, Margin, Ui, ViewportCommand};
use std::path::PathBuf;

impl eframe::App for App {
    /// Runs on every frame, even while the window is minimized and `ui` doesn't run. That is why
    /// the close guard is here: eframe closes the window unless this frame cancels it, so closing a
    /// minimized window from the taskbar must still stop for unsaved changes. Nothing here draws.
    fn logic(&mut self, ctx: &Context, _frame: &mut eframe::Frame) {
        self.apply_visuals(ctx);

        let dropped: Vec<PathBuf> = ctx.input(|i| i.raw.dropped_files.iter().filter_map(|f| f.path.clone()).collect());
        if !dropped.is_empty() {
            self.drop_files(dropped);
        }

        if ctx.input(|i| i.viewport().close_requested()) && !self.exit_ok && self.shot.is_none() && self.docs.iter().any(|d| d.dirty) {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            self.dialog = Some(Dialog::ConfirmExit);
        }

        self.poll_git(ctx);
        self.poll_watcher(ctx);
        self.poll_switcher(ctx, false);
        self.poll_saved();
        self.poll_search(ctx);
        self.poll_links(ctx);
        self.poll_moved_links();
        self.poll_typst(ctx);
        self.poll_pages(ctx);
        self.update.poll(&mut self.s, crate::update::now(), ctx);
        self.update_spelling(ctx);
        self.handle_keys(ctx);
        self.update_recovery(ctx);

        let title = match self.active {
            Some(i) => format!("{}{} - Pyroxene", self.docs[i].title, if self.docs[i].dirty { " *" } else { "" }),
            None => "Pyroxene".to_string(),
        };
        if title != self.title_for {
            ctx.send_viewport_cmd(ViewportCommand::Title(title.clone()));
            self.title_for = title;
        }
    }

    /// The window is laid out the way JetBrains' "Islands" look does it: a darker frame holding
    /// the main toolbar along the top, the tool strip down the left and the status bar along the
    /// bottom, with the sidebar and the editor as rounded islands between them.
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let ctx = &ui.ctx().clone();
        let c = self.chrome();
        let gap = theme::ISLAND_GAP;

        let chrome_visible = !self.distraction;
        if chrome_visible {
            egui::Panel::top("main_toolbar")
                .exact_size(40.0)
                .frame(egui::Frame::new().fill(c.frame).inner_margin(Margin { left: 8, right: 8, top: 0, bottom: 0 }))
                .show_separator_line(false)
                .show_inside(ui, |ui| self.main_toolbar(ui, ctx));
            egui::Panel::bottom("status")
                .exact_size(28.0)
                .frame(egui::Frame::new().fill(c.frame).inner_margin(Margin { left: 12, right: 8, top: 0, bottom: 0 }))
                .show_separator_line(false)
                .show_inside(ui, |ui| self.status_bar(ui, ctx));
            if !self.presentation {
                egui::Panel::left("tool_strip")
                    .exact_size(44.0)
                    .resizable(false)
                    .frame(egui::Frame::new().fill(c.frame).inner_margin(Margin { left: 0, right: 0, top: 2, bottom: 6 }))
                    .show_separator_line(false)
                    .show_inside(ui, |ui| self.tool_strip(ui));
            }
        }

        if self.s.show_sidebar && !self.presentation && chrome_visible {
            let resp = egui::Panel::left("sidebar")
                .resizable(true)
                .default_size(self.s.sidebar_width)
                .size_range(212.0..=520.0)
                .frame(egui::Frame::new().fill(c.frame).inner_margin(Margin { left: 0, right: 0, top: 0, bottom: gap as i8 }))
                .show_separator_line(false)
                .show_inside(ui, |ui| self.sidebar(ui));
            self.s.sidebar_width = resp.response.rect.width();
        }

        self.drain(ctx);

        let et = theme::editor_theme(&self.s.editor_theme);
        let (fill, margin) = if chrome_visible {
            // the gap from the sidebar island; with no sidebar the tool strip's own width is room enough
            let left = if self.presentation || self.s.show_sidebar { gap } else { 0.0 };
            (c.frame, Margin { left: left as i8, right: gap as i8, top: 0, bottom: gap as i8 })
        } else {
            (c.main_bg, Margin::ZERO)
        };
        egui::CentralPanel::default().frame(egui::Frame::new().fill(fill).inner_margin(margin)).show_inside(ui, |ui| {
            if !chrome_visible {
                self.editor_area(ui, false);
                return;
            }
            let rect = ui.max_rect();
            crate::app_ui::island_fill(ui, rect, if self.active.is_some() { et.bg } else { c.island });
            let inner = rect.shrink(1.0);
            let mut iui = ui.new_child(egui::UiBuilder::new().max_rect(inner).layout(Layout::top_down(Align::Min)));
            iui.set_clip_rect(inner);
            self.editor_area(&mut iui, true);
            crate::app_ui::island_edge(ui, rect, &c);
        });

        self.switcher(ctx);
        self.dialogs(ctx);
        if !self.queue.is_empty() {
            self.drain(ctx);
            ctx.request_repaint();
        }

        self.screenshot_step(ctx);
        if let Some(wait) = self.autosave_settings(Some(std::time::Instant::now())) {
            ctx.request_repaint_after(wait);
        }
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.autosave_settings(None);
        // unsaved text that nobody chose to drop stays for the next start; there's no window left to
        // show an error in
        let _ = self.recovery.finish(&self.docs, self.exit_ok);
    }
}

impl App {
    /// The editor island's content: the tabs and formatting toolbar along its top, then the editor
    /// and the preview side by side. Without `chrome` (distraction free) it's the editor alone.
    fn editor_area(&mut self, ui: &mut Ui, chrome: bool) {
        let c = self.chrome();
        let Some(i) = self.active.filter(|i| *i < self.docs.len()) else {
            self.active = None;
            self.start_page(ui);
            return;
        };
        // code and plain text have no preview, so the editor takes its place
        let previews = crate::app_pages::has_preview(&self.docs[i]);
        let preview_alone = previews && (self.presentation || self.preview_only);
        if chrome && !self.presentation {
            egui::Panel::top("tabs")
                .frame(egui::Frame::new().fill(c.island).inner_margin(Margin { left: 6, right: 6, top: 6, bottom: 2 }))
                .show_separator_line(false)
                .show_inside(ui, |ui| self.tabs(ui));
            if !preview_alone {
                egui::Panel::top("editor_toolbar")
                    .exact_size(34.0)
                    .frame(egui::Frame::new().fill(c.island).inner_margin(Margin { left: 6, right: 6, top: 0, bottom: 0 }))
                    .show_separator_line(true)
                    .show_inside(ui, |ui| self.editor_toolbar(ui));
            }
            if self.find.is_some() {
                egui::Panel::top("findbar")
                    .frame(egui::Frame::new().fill(c.island).inner_margin(Margin::symmetric(8, 4)))
                    .show_inside(ui, |ui| {
                        let ctx = ui.ctx().clone();
                        self.find_bar(ui, &ctx)
                    });
            }
        }
        if preview_alone {
            self.preview(ui, i);
            return;
        }
        if self.s.show_preview && previews && chrome && !self.presentation {
            let w = ui.available_width();
            egui::Panel::right("preview_panel")
                .resizable(true)
                .default_size(w / 2.0)
                .size_range(150.0..=(w - 150.0).max(160.0))
                .frame(egui::Frame::new())
                .show_inside(ui, |ui| self.preview(ui, i));
        }
        egui::CentralPanel::default().frame(egui::Frame::new()).show_inside(ui, |ui| self.editor(ui, i));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Settings;
    use eframe::App as _;
    use egui::{RawInput, ViewportEvent, ViewportId};

    /// One frame the way eframe runs it while the window is minimized: `logic` only, no `ui`.
    /// The close button has been pressed. Returns whether the frame cancelled the close.
    fn close_while_minimized(app: &mut App) -> bool {
        let ctx = Context::default();
        crate::setup_fonts(&ctx);
        let mut frame = eframe::Frame::_new_kittest();
        let mut input = RawInput::default();
        input.viewports.entry(ViewportId::ROOT).or_default().events.push(ViewportEvent::Close);
        let out = ctx.run_ui(input, |ui| app.logic(ui.ctx(), &mut frame));
        out.viewport_output[&ViewportId::ROOT].commands.contains(&ViewportCommand::CancelClose)
    }

    /// eframe 0.34 skips `ui` while the window is minimized and closes it unless that frame sends
    /// CancelClose, so closing from the taskbar must still stop for unsaved changes.
    #[test]
    fn closing_a_minimized_window_with_unsaved_changes_asks_first() {
        let mut app = App::with_settings(Settings::default(), None);
        app.new_doc("notes\n".into(), None);
        app.docs.last_mut().unwrap().dirty = true;
        assert!(close_while_minimized(&mut app), "the close wasn't cancelled");
        assert!(matches!(app.dialog, Some(Dialog::ConfirmExit)));
    }

    #[test]
    fn closing_a_minimized_window_with_nothing_unsaved_just_closes() {
        let mut app = App::with_settings(Settings::default(), None);
        app.new_doc("notes\n".into(), None);
        assert!(!close_while_minimized(&mut app));
        assert!(app.dialog.is_none());
    }

    /// Unsaved text must be copied while the window is minimized too, and a pause in typing brings no
    /// events, so `logic` has to ask for the frame that writes the copy. Closing for good clears it.
    #[test]
    fn unsaved_text_is_copied_for_recovery_without_any_input() {
        let root = std::env::temp_dir().join(format!("pyroxene-loop-recovery-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let entries = || std::fs::read_dir(&root).map_or(0, |d| d.count());
        let mut app = App::with_settings(Settings::default(), None);
        app.s.spell_check = false;
        app.recovery.root = Some(root.clone());
        app.new_doc("notes\n".into(), None);
        app.docs[0].dirty = true;
        let ctx = Context::default();
        crate::setup_fonts(&ctx);
        let mut frame = eframe::Frame::_new_kittest();
        let start = std::time::Instant::now();
        while entries() == 0 {
            assert!(start.elapsed().as_secs() < 30, "no copy was made");
            let out = ctx.run_ui(RawInput::default(), |ui| app.logic(ui.ctx(), &mut frame));
            let wait = out.viewport_output[&ViewportId::ROOT].repaint_delay;
            assert!(entries() > 0 || wait <= std::time::Duration::from_secs(2), "nothing would wake the window: {wait:?}");
            std::thread::sleep(wait.min(std::time::Duration::from_millis(200)));
        }
        app.exit_ok = true;
        app.on_exit(None);
        assert_eq!(entries(), 0);
        let _ = std::fs::remove_dir_all(&root);
    }

    /// Notes and Typst files have a preview. Code and plain text don't, in any view, and the preview's
    /// commands leave the settings alone there.
    #[test]
    fn code_files_have_no_preview() {
        let mut app = App::with_settings(Settings { show_preview: true, spell_check: false, ..Settings::default() }, None);
        app.new_doc("# note\n".into(), None);
        let ctx = Context::default();
        crate::setup_fonts(&ctx);
        // whether a frame draws the Markdown preview, and whether it draws the editor
        let drawn = |app: &mut App, path: Option<&str>| {
            app.docs[0].path = path.map(PathBuf::from);
            app.pv_cache = None;
            app.hl_cache = None;
            let input = RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1200.0, 800.0))), ..Default::default() };
            let _ = ctx.run_ui(input, |ui| app.ui(ui, &mut eframe::Frame::_new_kittest()));
            (app.pv_cache.is_some(), app.hl_cache.is_some())
        };
        for path in ["a.py", "a.toml", "a.yml", "a.txt", "README"] {
            assert_eq!(drawn(&mut app, Some(path)), (false, true), "{path}");
        }
        assert_eq!(drawn(&mut app, None), (true, true));
        assert_eq!(drawn(&mut app, Some("a.md")), (true, true));

        // a view that shows only the preview shows the editor for code
        app.preview_only = true;
        assert_eq!(drawn(&mut app, Some("a.md")), (true, false));
        assert_eq!(drawn(&mut app, Some("a.py")), (false, true));
        app.preview_only = false;
        app.presentation = true;
        assert_eq!(drawn(&mut app, Some("a.md")), (true, false));
        assert_eq!(drawn(&mut app, Some("a.py")), (false, true));

        // on a code file, a view can be left but not started
        let ctx = Context::default();
        app.run(&ctx, Cmd::Presentation);
        assert!(!app.presentation);
        for cmd in [Cmd::Presentation, Cmd::PreviewZoom, Cmd::TogglePreview, Cmd::ExternalPreview] {
            app.status.clear();
            app.run(&ctx, cmd);
            assert!(!app.presentation && !app.preview_only && app.s.show_preview);
            assert!(app.status.contains("preview"), "{}", app.status);
        }
        app.docs[0].path = Some("a.md".into());
        app.run(&ctx, Cmd::TogglePreview);
        assert!(!app.s.show_preview);
    }

    /// Drags the sidebar's right edge `by` points to the right, a frame at a time the way a person
    /// would, and returns the sidebar's width afterwards.
    fn drag_sidebar_edge(app: &mut App, by: f32) -> f32 {
        let ctx = Context::default();
        crate::setup_fonts(&ctx);
        let mut frame = eframe::Frame::_new_kittest();
        // the edge: the tool strip, then the sidebar
        let edge = egui::pos2(44.0 + app.s.sidebar_width, 300.0);
        let steps: Vec<Vec<egui::Event>> = vec![
            vec![],
            vec![egui::Event::PointerMoved(edge)],
            vec![egui::Event::PointerButton { pos: edge, button: egui::PointerButton::Primary, pressed: true, modifiers: Default::default() }],
            vec![egui::Event::PointerMoved(edge + egui::vec2(by / 2.0, 0.0))],
            vec![egui::Event::PointerMoved(edge + egui::vec2(by, 0.0))],
            vec![egui::Event::PointerButton { pos: edge + egui::vec2(by, 0.0), button: egui::PointerButton::Primary, pressed: false, modifiers: Default::default() }],
            vec![],
        ];
        for events in steps {
            let input = RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1200.0, 800.0))), events, ..Default::default() };
            let _ = ctx.run_ui(input, |ui| app.ui(ui, &mut frame));
        }
        app.s.sidebar_width
    }

    /// The sidebar island used to claim no room of its own, so its panel forgot its width and a
    /// drag on its edge moved the header's buttons instead of resizing it.
    #[test]
    fn dragging_the_sidebars_edge_resizes_it() {
        let mut app = App::with_settings(Settings::default(), None);
        app.s.show_sidebar = true;
        let before = app.s.sidebar_width;
        let after = drag_sidebar_edge(&mut app, 80.0);
        assert!((after - (before + 80.0)).abs() < 2.0, "the sidebar went from {before} to {after}, not {}", before + 80.0);
    }
}
