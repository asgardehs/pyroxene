#![cfg_attr(not(test), windows_subsystem = "windows")]

mod app;
mod app_cmd;
mod app_dialogs;
mod app_links;
mod app_loop;
mod app_main;
mod app_pages;
mod app_search;
mod app_switcher;
mod app_ui;
mod callout;
mod code_colours;
mod file_icons;
mod folder;
mod fonts;
mod git;
mod gutter;
mod highlight;
mod images;
mod links;
mod markup;
mod moving;
mod note_templates;
mod notices;
mod pictures;
mod preview;
mod prose;
mod publish;
mod recovery;
mod relink;
mod saved;
mod search;
mod settings;
mod spell;
mod switcher;
#[cfg(test)]
mod test_util;
mod theme;
mod ui_icons;
mod update;
mod watch;
mod web;

use std::ffi::OsString;
use std::path::PathBuf;

pub struct Args {
    pub screenshot: Option<PathBuf>,
    pub files: Vec<PathBuf>,
}

/// Reads the command line, without the program's own name. The arguments are `OsString`s because a
/// file name doesn't have to be Unicode, and `std::env::args` panics on one that isn't.
fn parse_args(mut it: impl Iterator<Item = OsString>) -> Args {
    let mut screenshot = None;
    let mut files = Vec::new();
    while let Some(a) = it.next() {
        if a == "--screenshot" {
            screenshot = it.next().map(PathBuf::from);
        } else if !a.as_encoded_bytes().starts_with(b"--") {
            files.push(PathBuf::from(a));
        }
    }
    Args { screenshot, files }
}

fn setup_fonts(ctx: &egui::Context) {
    use egui::{FontData, FontDefinitions, FontFamily};
    use std::sync::Arc;
    let mut fonts = FontDefinitions::default();

    let defaults_prop = fonts.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    let defaults_mono = fonts.families.get(&FontFamily::Monospace).cloned().unwrap_or_default();

    let mut prop = Vec::new();
    let mut bold = Vec::new();
    let mut mono = Vec::new();
    let mut mono_bold = Vec::new();
    let mut fallbacks = Vec::new();

    // the system's own fonts (fonts.rs): Segoe UI and Consolas on Windows, the desktop's on Linux
    let system = fonts::system();
    let roles = [
        ("ui", system.ui.as_ref(), &mut prop),
        ("ui-bold", system.ui_bold.as_ref(), &mut bold),
        ("mono", system.mono.as_ref(), &mut mono),
        ("mono-bold", system.mono_bold.as_ref(), &mut mono_bold),
    ];
    let fallback_faces = system.fallbacks.iter().enumerate().map(|(i, f)| (format!("fallback-{i}"), f));
    let mut add = |key: String, face: &'static fonts::Face, list: &mut Vec<String>| {
        let data = FontData { index: face.index, ..FontData::from_static(&face.bytes) };
        fonts.font_data.insert(key.clone(), Arc::new(data));
        list.push(key);
    };
    for (key, face, list) in roles {
        if let Some(face) = face {
            add(key.to_string(), face, list);
        }
    }
    for (key, face) in fallback_faces {
        add(key, face, &mut fallbacks);
    }
    let build = |first: &[String], defaults: &[String]| -> Vec<String> {
        let mut v: Vec<String> = first.to_vec();
        v.extend(defaults.iter().cloned());
        v.extend(fallbacks.iter().cloned());
        v
    };
    let prop_list = build(&prop, &defaults_prop);
    let bold_list = build(if bold.is_empty() { &prop } else { &bold }, &defaults_prop);
    let mono_list = build(&mono, &defaults_mono);
    let mono_bold_list = build(if mono_bold.is_empty() { &mono } else { &mono_bold }, &defaults_mono);
    fonts.families.insert(FontFamily::Proportional, prop_list);
    fonts.families.insert(fonts::bold(), bold_list);
    fonts.families.insert(FontFamily::Monospace, mono_list);
    fonts.families.insert(FontFamily::Name("mono-bold".into()), mono_bold_list);
    // Font Awesome Free, for the icons on callouts
    for (key, bytes) in [
        ("fa-solid", &include_bytes!("../assets/fonts/fa-solid-900.ttf")[..]),
        ("fa-regular", &include_bytes!("../assets/fonts/fa-regular-400.ttf")[..]),
        ("fa-brands", &include_bytes!("../assets/fonts/fa-brands-400.ttf")[..]),
    ] {
        fonts.font_data.insert(key.into(), Arc::new(FontData::from_static(bytes)));
    }
    let mut fa = vec!["fa-solid".to_string(), "fa-regular".to_string(), "fa-brands".to_string()];
    fa.extend(prop.iter().cloned());
    fa.extend(defaults_prop.iter().cloned());
    fonts.families.insert(FontFamily::Name("fa".into()), fa);
    ctx.set_fonts(fonts);
}

/// What to tell someone when the window can't open. Windows shows nothing else: the program has no
/// console there, so the error `main` returns is never seen.
fn start_error_text(err: &eframe::Error) -> String {
    let opengl = "Pyroxene draws its window with OpenGL 2.0 or newer, and couldn't get it on this computer.\n\n\
        Installing the latest driver for the graphics card may help. Virtual machines and remote \
        desktops don't always offer OpenGL.";
    match err {
        eframe::Error::OpenGL(e) => format!("{opengl}\n\nDetails: {e}"),
        eframe::Error::Glutin(e) => format!("{opengl}\n\nDetails: {e}"),
        // without the template of settings it was looking for, which is long and only for programmers
        eframe::Error::NoGlutinConfigs(_, e) => format!("{opengl}\n\nDetails: {e}"),
        _ => format!("Pyroxene couldn't open its window.\n\nDetails: {err}"),
    }
}

fn main() -> eframe::Result<()> {
    let args = parse_args(std::env::args_os().skip(1));
    let shot = args.screenshot.is_some();

    let mut viewport = egui::ViewportBuilder::default()
        .with_title("Pyroxene")
        // On Wayland the desktop matches a window to its launcher entry by this id, so it must be the
        // name of assets/linux/pyroxene.desktop. X11 does the same with the program's name. Other
        // systems ignore it.
        .with_app_id("pyroxene")
        .with_inner_size([1018.0, 1070.0])
        .with_min_inner_size([640.0, 420.0]);
    if let Ok(icon) = eframe::icon_data::from_png_bytes(include_bytes!("../assets/brand/pyroxene-icon-256.png")) {
        viewport = viewport.with_icon(std::sync::Arc::new(icon));
    }
    if shot {
        viewport = viewport.with_active(false);
        #[cfg(windows)]
        {
            viewport = viewport.with_window_level(egui::WindowLevel::AlwaysOnBottom);
        }
    }

    let mut options = eframe::NativeOptions { viewport, ..Default::default() };
    if shot {
        options.run_and_return = true;
        // keep the screenshot window from taking focus from whatever you're working in
        #[cfg(target_os = "macos")]
        {
            options.event_loop_builder = Some(Box::new(|b| {
                use winit::platform::macos::EventLoopBuilderExtMacOS;
                b.with_activate_ignoring_other_apps(false);
            }));
        }
    }

    let result = eframe::run_native(
        "Pyroxene",
        options,
        Box::new(move |cc| {
            setup_fonts(&cc.egui_ctx);
            Ok(Box::new(app::App::new(cc, args)))
        }),
    );
    // Screenshot mode runs in scripts, where a message box would wait for someone to close it.
    if let (Err(err), false) = (&result, shot) {
        rfd::MessageDialog::new()
            .set_level(rfd::MessageLevel::Error)
            .set_title("Pyroxene can't start")
            .set_description(start_error_text(err))
            .show();
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_opengl_is_explained_in_plain_words() {
        // the error a computer with only Windows' own OpenGL 1.1 gives
        let err = eframe::Error::OpenGL("egui_glow requires opengl 2.0+. ".to_owned().into());
        let text = start_error_text(&err);
        assert!(text.contains("OpenGL 2.0 or newer"), "{text}");
        assert!(text.contains("driver"), "{text}");
        assert!(text.contains("egui_glow requires opengl 2.0+"), "the details are kept: {text}");
    }

    #[test]
    fn another_start_error_doesnt_blame_opengl() {
        let text = start_error_text(&eframe::Error::AppCreation("no room".into()));
        assert!(text.contains("no room"), "{text}");
        assert!(!text.contains("OpenGL"), "{text}");
    }

    #[test]
    fn a_file_name_that_isnt_unicode_is_taken_from_the_command_line() {
        #[cfg(unix)]
        let odd: OsString = std::os::unix::ffi::OsStringExt::from_vec(b"caf\xe9.md".to_vec());
        #[cfg(windows)]
        let odd: OsString = std::os::windows::ffi::OsStringExt::from_wide(&[0x63, 0xD800, 0x2E, 0x6D, 0x64]);
        let line = ["notes.md".into(), "--unknown".into(), odd.clone(), "--screenshot".into(), "now.png".into(), "-dash.md".into()];
        let args = parse_args(line.into_iter());
        assert_eq!(args.files, [PathBuf::from("notes.md"), PathBuf::from(odd), PathBuf::from("-dash.md")]);
        assert_eq!(args.screenshot, Some(PathBuf::from("now.png")));
    }
}
