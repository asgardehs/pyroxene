//! The installed fonts the window draws its text with. `setup_fonts` in main.rs turns them into
//! egui's font families; whatever isn't found falls back to egui's built-in fonts.
//!
//! - Windows: Segoe UI and Consolas, with Segoe UI Symbol and Segoe UI Emoji as fallbacks, from
//!   the Windows fonts folder.
//! - Linux: the desktop's own sans-serif and monospace fonts, as fontconfig (`fc-match`) chooses
//!   them, so Pyroxene follows the font settings. Then whichever of the common symbol fonts
//!   (`SYMBOL_FONTS`) are installed, as Segoe UI Symbol is on Windows: Noto Sans has no ✓ or →.
//!   egui draws every glyph in one colour, so a colour emoji font (Noto Color Emoji) would draw
//!   nothing; the monochrome Noto Emoji is used if it's there, and egui's own emoji otherwise.
//! - macOS: the same code as Linux, but a Mac has no fontconfig unless Homebrew put it there, so
//!   it usually finds nothing and egui's fonts are used. Its own fonts come after 1.0
//!   (FEATURES.md V1.6).

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// The interface's bold font, as a family to give a `FontId` or `RichText`. egui has no bold of its
/// own, so `setup_fonts` registers one under this name.
pub fn bold() -> egui::FontFamily {
    egui::FontFamily::Name("bold".into())
}

/// One font face: a file's bytes and which face in it to use (a `.ttc` file holds several).
pub struct Face {
    pub bytes: Vec<u8>,
    pub index: u32,
}

/// The faces found for each role. `None` means use the fallback: regular for bold, then egui's.
#[derive(Default)]
pub struct Faces {
    pub ui: Option<Face>,
    pub ui_bold: Option<Face>,
    pub mono: Option<Face>,
    pub mono_bold: Option<Face>,
    /// Tried after egui's own fonts, for characters none of the above have.
    pub fallbacks: Vec<Face>,
}

/// The system's faces, found and read once per run (tests set up fonts many times).
pub fn system() -> &'static Faces {
    static FACES: OnceLock<Faces> = OnceLock::new();
    FACES.get_or_init(find)
}

fn read(path: &Path, index: u32) -> Option<Face> {
    std::fs::read(path).ok().map(|bytes| Face { bytes, index })
}

#[cfg(windows)]
fn find() -> Faces {
    let windir = std::env::var("WINDIR").unwrap_or_else(|_| "C:\\Windows".into());
    let load = |name: &str| read(&PathBuf::from(&windir).join("Fonts").join(name), 0);
    Faces {
        ui: load("segoeui.ttf"),
        ui_bold: load("segoeuib.ttf"),
        mono: load("consola.ttf"),
        mono_bold: load("consolab.ttf"),
        fallbacks: ["seguisym.ttf", "seguiemj.ttf"].into_iter().filter_map(load).collect(),
    }
}

#[cfg(unix)]
fn find() -> Faces {
    // all the questions at once: one fc-match after another took about 140 ms before the window
    // could draw, side by side about 20 ms
    let roles = ["sans-serif", "sans-serif:bold", "monospace", "monospace:bold"];
    let mut answers = fc_match_all(roles.iter().chain(SYMBOL_FONTS).copied()).into_iter();
    let mut next = || answers.next().flatten();
    let (ui, ui_bold, mono, mono_bold) = (next(), next(), next(), next());
    // a bold that's the same face as the regular (a variable font) would draw regular: leave it out
    let same = |a: &Option<FcMatch>, b: &Option<FcMatch>| matches!((a, b), (Some(a), Some(b)) if (&a.0, a.1) == (&b.0, b.1));
    let ui_bold = if same(&ui, &ui_bold) { None } else { ui_bold };
    let mono_bold = if same(&mono, &mono_bold) { None } else { mono_bold };
    let load = |f: Option<FcMatch>| f.and_then(|(path, index, _)| read(&path, index));
    // fc-match always answers, with a substitute if the family isn't installed: keep exact matches
    let symbols = SYMBOL_FONTS.iter().filter_map(|family| {
        let (path, index, families) = next()?;
        families.iter().any(|f| f.eq_ignore_ascii_case(family)).then(|| read(&path, index))?
    });
    let fallbacks = symbols.collect();
    Faces { ui: load(ui), ui_bold: load(ui_bold), mono: load(mono), mono_bold: load(mono_bold), fallbacks }
}

/// Fonts with the symbols notes use (✓ ☐ → ★ •) that the usual UI fonts lack, best first. Each
/// is used only if it's installed. Noto's are on most desktops, DejaVu Sans on Debian and Ubuntu,
/// Symbola covers almost everything, and Noto Emoji is the monochrome one.
#[cfg(unix)]
const SYMBOL_FONTS: &[&str] = &["Noto Sans Symbols 2", "Noto Sans Math", "Noto Sans Symbols", "DejaVu Sans", "Symbola", "Noto Emoji"];

/// A font fontconfig picked: its file, the face in that file, and the family's names.
#[cfg(unix)]
type FcMatch = (PathBuf, u32, Vec<String>);

/// What fontconfig picks for each pattern, in the same order: None where `fc-match` isn't
/// installed or picks a file egui can't draw. The fc-match programs run side by side.
#[cfg(unix)]
fn fc_match_all<'a>(patterns: impl Iterator<Item = &'a str>) -> Vec<Option<FcMatch>> {
    use std::process::{Command, Stdio};
    let format = "%{file}\t%{index}\t%{family}";
    let started: Vec<_> = patterns
        .map(|p| Command::new("fc-match").args(["--format", format, p]).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().ok())
        .collect();
    started
        .into_iter()
        .map(|child| {
            let out = child?.wait_with_output().ok()?;
            out.status.success().then(|| parse_fc_match(&String::from_utf8_lossy(&out.stdout)))?
        })
        .collect()
}

/// Reads `fc-match --format '%{file}\t%{index}\t%{family}'`: the file, the face in it, and the
/// family's names (a font can list several, separated by commas). Only outline fonts (TrueType
/// and OpenType) are kept; fontconfig can also pick bitmap or Type 1 files, which egui can't draw.
#[cfg(unix)]
fn parse_fc_match(out: &str) -> Option<FcMatch> {
    let mut fields = out.trim_end_matches('\n').split('\t');
    let (file, index, family) = (fields.next()?, fields.next()?, fields.next()?);
    let path = PathBuf::from(file);
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    if !matches!(ext.as_str(), "ttf" | "otf" | "ttc" | "otc") {
        return None;
    }
    let families = family.split(',').map(|f| f.trim().to_string()).filter(|f| !f.is_empty()).collect();
    Some((path, index.trim().parse().ok()?, families))
}

// The tests are for fontconfig, so on Windows there's nothing to test.
#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn reads_fc_match_output() {
        let out = "/usr/share/fonts/google-noto/NotoSans-Regular.ttf\t0\tNoto Sans";
        let want = (PathBuf::from("/usr/share/fonts/google-noto/NotoSans-Regular.ttf"), 0, vec!["Noto Sans".to_string()]);
        assert_eq!(parse_fc_match(out), Some(want));
        // a face inside a collection, a file name with a space, and a family with two names
        let out = "/usr/share/fonts/opentype/noto/NotoSansCJK Regular.ttc\t2\tNoto Sans CJK JP,Noto Sans CJK JP Regular\n";
        let (path, index, families) = parse_fc_match(out).unwrap();
        assert_eq!((path, index), (PathBuf::from("/usr/share/fonts/opentype/noto/NotoSansCJK Regular.ttc"), 2));
        assert_eq!(families, ["Noto Sans CJK JP", "Noto Sans CJK JP Regular"]);
    }

    #[test]
    fn skips_fonts_egui_cannot_draw() {
        assert_eq!(parse_fc_match("/usr/share/fonts/misc/6x13.pcf.gz\t0\tFixed"), None);
        assert_eq!(parse_fc_match("/usr/share/fonts/type1/n019003l.pfb\t0\tNimbus Sans"), None);
        assert_eq!(parse_fc_match(""), None);
        assert_eq!(parse_fc_match("/usr/share/fonts/a.ttf\t0"), None);
    }

    /// Where fontconfig is installed (every Linux desktop, and CI's Ubuntu runner), the window
    /// gets real fonts, not egui's built-in ones. Skips itself without `fc-match`.
    #[cfg(target_os = "linux")]
    #[test]
    fn linux_finds_the_desktops_fonts() {
        if std::process::Command::new("fc-match").arg("--version").output().is_err() {
            return;
        }
        let faces = system();
        assert!(faces.ui.is_some(), "no sans-serif font found");
        assert!(faces.mono.is_some(), "no monospace font found");
    }
}
