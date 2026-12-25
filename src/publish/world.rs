//! Compiles Typst inside Pyroxene, for the document preview (FEATURES.md 2d).
//!
//! The main file is held in memory: the Typst an export would write for a note, or a `.typ` file as
//! it is in the editor, unsaved changes included. Nothing is written to disk. Every other file is
//! read from disk under the root, the way `typst compile --root` reads it. Fonts are found in the
//! same order as the `typst` program uses: the template's `fonts/` folder, then the system's, then
//! Typst's own. So the pages match what Export to Typst makes. Packages (`@preview/...`) come from
//! the folders where the `typst` program and Tinymist keep them. One that isn't there is only
//! downloaded when someone asked for that (`packages.rs`).

use super::packages::{Packages, Server};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use typst::diag::{FileError, FileResult, SourceDiagnostic, Warned};
use typst::foundations::{Bytes, Datetime, Duration};
use typst::syntax::{FileId, RootedPath, Source, VirtualPath, VirtualRoot};
use typst::text::{Font, FontBook, FontInfo};
use typst::utils::LazyHash;
use typst::{Library, LibraryExt, World, WorldExt};
use typst_kit::datetime::Time;
use typst_kit::files::{FileLoader, FileStore, FsRoot};
use typst_kit::fonts::{FontPath, FontStore};
use typst_layout::{Page, PagedDocument};

/// Something Typst reported: its message, and the file and line it points to, when it does.
#[derive(Clone, Debug, PartialEq)]
pub struct Problem {
    pub message: String,
    /// The file as Typst names it, from the root (`/notes/paper.typ`), or a package's name and file.
    pub file: Option<String>,
    /// Counted from 1.
    pub line: Option<usize>,
    pub hints: Vec<String>,
}

impl std::fmt::Display for Problem {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match (&self.file, self.line) {
            (Some(file), Some(line)) => write!(f, "{file}:{line}: ")?,
            (Some(file), None) => write!(f, "{file}: ")?,
            _ => {}
        }
        write!(f, "{}", self.message)?;
        for h in &self.hints {
            write!(f, "\nhint: {h}")?;
        }
        Ok(())
    }
}

/// A compiled document and the warnings that came with it.
pub struct Compiled {
    pub document: PagedDocument,
    pub warnings: Vec<Problem>,
}

/// Gives Typst its files: the main one from memory, the rest from disk under the root, and
/// packages from the package folders.
struct Loader {
    root: FsRoot,
    main: FileId,
    text: String,
    packages: Packages,
}

impl FileLoader for Loader {
    fn load(&self, id: FileId) -> FileResult<Bytes> {
        if id == self.main {
            return Ok(Bytes::from_string(self.text.clone()));
        }
        match id.root() {
            VirtualRoot::Project => self.root.load(id.vpath()),
            VirtualRoot::Package(spec) => {
                let root = self.packages.obtain(spec).map_err(|why| FileError::Other(Some(why.into())))?;
                root.load(id.vpath())
            }
        }
    }
}

/// The system's fonts, found once: looking for them takes a while, and they don't change while
/// Pyroxene runs.
fn system_fonts() -> &'static [(PathBuf, u32, FontInfo)] {
    static FONTS: OnceLock<Vec<(PathBuf, u32, FontInfo)>> = OnceLock::new();
    FONTS.get_or_init(|| typst_kit::fonts::system().map(|(p, info)| (p.path, p.index, info)).collect())
}

/// Typst's own fonts, built into Pyroxene.
fn embedded_fonts() -> &'static [(Font, FontInfo)] {
    static FONTS: OnceLock<Vec<(Font, FontInfo)>> = OnceLock::new();
    FONTS.get_or_init(|| typst_kit::fonts::embedded().collect())
}

/// One document being previewed. Keep it between compiles: Typst then reuses the work that the
/// last change didn't touch.
pub struct DocWorld {
    library: LazyHash<Library>,
    fonts: FontStore,
    files: FileStore<Loader>,
    main: FileId,
    time: Time,
}

impl DocWorld {
    /// `main` is where the main file would be on disk, which sets where its relative paths start.
    /// It has to be inside `root`. Both are used as given, so pass the real paths (`Plan::root` is
    /// one).
    pub fn new(root: &Path, main: &Path, text: String, fonts_dir: Option<&Path>) -> Result<Self, String> {
        let vpath = VirtualPath::virtualize(root, main)
            .map_err(|_| format!("{} isn't inside the folder Typst reads from, {}.", main.display(), root.display()))?;
        let id = RootedPath::new(VirtualRoot::Project, vpath).intern();
        let mut fonts = FontStore::new();
        if let Some(dir) = fonts_dir {
            fonts.extend(typst_kit::fonts::scan(dir));
        }
        for (path, index, info) in system_fonts() {
            fonts.push((FontPath { path: path.clone(), index: *index }, info.clone()));
        }
        fonts.extend(embedded_fonts().iter().cloned());
        Ok(Self {
            library: LazyHash::new(Library::default()),
            fonts,
            files: FileStore::new(Loader { root: FsRoot::new(root.to_path_buf()), main: id, text, packages: Packages::new() }),
            main: id,
            time: Time::system(),
        })
    }

    /// Replaces the main file's text, for the next compile.
    pub fn set_text(&mut self, text: String) {
        self.files.loader_mut().text = text;
    }

    /// Lets the next compiles download the packages they need, or stops that with None.
    pub fn download_from(&mut self, server: Option<Server>) {
        self.files.loader_mut().packages.download_from(server);
    }

    /// Whether these problems, from the last compile, are about a package that a download could bring.
    pub fn wants_download(&mut self, problems: &[Problem]) -> bool {
        let messages: Vec<String> = problems.iter().map(|p| p.message.clone()).collect();
        self.files.loader_mut().packages.wanted_by(&messages)
    }

    /// Compiles the document. Files on disk are read again, so a figure that changed since the last
    /// compile shows its new version.
    pub fn compile(&mut self) -> Result<Compiled, Vec<Problem>> {
        self.files.reset();
        self.time.reset();
        let Warned { output, warnings } = typst::compile::<PagedDocument>(&*self);
        let result = match output {
            Ok(document) => Ok(Compiled { document, warnings: self.problems(&warnings) }),
            Err(errors) => {
                let mut problems = self.problems(&errors);
                let packages = &self.files.loader_mut().packages;
                for p in &mut problems {
                    // Typst calls it a file that failed to load, which says less than the reason inside
                    let inner = p.message.strip_prefix("failed to load file (").and_then(|m| m.strip_suffix(')'));
                    if let Some(why) = inner.filter(|m| packages.explains(m)) {
                        p.message = why.to_string();
                    }
                }
                Err(problems)
            }
        };
        // drop cached work no compile has used lately, as the `typst` program does, so memory stays bounded
        typst::comemo::evict(10);
        result
    }

    /// Compiles the document to a PDF dated now, as the `typst` program makes it.
    pub fn pdf(&mut self) -> Result<Vec<u8>, Vec<Problem>> {
        let c = self.compile()?;
        let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
        let options = typst_pdf::PdfOptions { timestamp: utc(secs).map(typst_pdf::Timestamp::new_utc), ..Default::default() };
        typst_pdf::pdf(&c.document, &options).map_err(|e| self.problems(&e))
    }

    /// The files on disk the last compile read, or tried to (a missing figure counts, so that adding
    /// it can be noticed). Not the main file, which is held in memory.
    pub fn read_from_disk(&mut self) -> Vec<PathBuf> {
        let main = self.main;
        let (loader, ids) = self.files.dependencies();
        ids.filter(|id| *id != main && matches!(id.root(), VirtualRoot::Project))
            .filter_map(|id| loader.root.resolve(id.vpath()).ok())
            .collect()
    }

    fn problems(&self, list: &[SourceDiagnostic]) -> Vec<Problem> {
        list.iter()
            .map(|d| {
                let id = d.span.id();
                let line = id.and_then(|id| {
                    let start = self.range(d.span)?.start;
                    Some(self.source(id).ok()?.lines().byte_to_line(start)? + 1)
                });
                let file = id.map(|id| match id.root() {
                    VirtualRoot::Package(spec) => format!("{spec}{}", id.vpath().get_with_slash()),
                    VirtualRoot::Project => id.vpath().get_with_slash().to_string(),
                });
                Problem { message: d.message.to_string(), file, line, hints: d.hints.iter().map(|h| h.v.to_string()).collect() }
            })
            .collect()
    }
}

impl World for DocWorld {
    fn library(&self) -> &LazyHash<Library> {
        &self.library
    }

    fn book(&self) -> &LazyHash<FontBook> {
        self.fonts.book()
    }

    fn main(&self) -> FileId {
        self.main
    }

    fn source(&self, id: FileId) -> FileResult<Source> {
        self.files.source(id)
    }

    fn file(&self, id: FileId) -> FileResult<Bytes> {
        self.files.file(id)
    }

    fn font(&self, index: usize) -> Option<Font> {
        self.fonts.font(index)
    }

    fn today(&self, offset: Option<Duration>) -> Option<Datetime> {
        self.time.today(offset)
    }
}

/// The date and time, in UTC, so many seconds after 1970 began.
fn utc(secs: u64) -> Option<Datetime> {
    let (days, rest) = (secs / 86_400, secs % 86_400);
    // days to a date in the proleptic Gregorian calendar (Howard Hinnant's civil_from_days)
    let z = days as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    let (h, m, s) = (rest / 3_600, rest % 3_600 / 60, rest % 60);
    Datetime::from_ymd_hms(year.try_into().ok()?, month as u8, day as u8, h as u8, m as u8, s as u8)
}

/// A page as pixels, `scale` pixels to a point: its width, its height and its premultiplied RGBA
/// bytes, which is what `egui::ColorImage::from_rgba_premultiplied` takes.
pub fn render(page: &Page, scale: f32) -> (usize, usize, Vec<u8>) {
    let opts = typst_render::RenderOptions { pixel_per_pt: typst::utils::Scalar::new(f64::from(scale)), render_bleed: false };
    let pixmap = typst_render::render(page, &opts);
    (pixmap.width() as usize, pixmap.height() as usize, pixmap.take())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::publish::export::{self, tests::{copy_template, sample_with, temp_folder, typst_installed, BUILT_IN_NOTES, SAMPLE, TEMPLATES}, Template};
    use std::process::Command;

    /// A world for `text` as `main.typ` in a new temp folder, which is the root.
    fn world(name: &str, text: &str) -> (DocWorld, PathBuf) {
        let dir = temp_folder(&format!("world-{name}")).canonicalize().unwrap();
        let w = DocWorld::new(&dir, &dir.join("main.typ"), text.into(), None).unwrap();
        (w, dir)
    }

    fn pages(w: &mut DocWorld) -> usize {
        match w.compile() {
            Ok(c) => c.document.pages().len(),
            Err(e) => panic!("{e:?}"),
        }
    }

    #[test]
    fn the_main_file_comes_from_memory() {
        let (mut w, dir) = world("memory", "One page");
        assert_eq!(pages(&mut w), 1);
        assert!(!dir.join("main.typ").exists(), "nothing is written to disk");
        // a change to the text shows in the next compile
        w.set_text("One\n#pagebreak()\nTwo\n#pagebreak()\nThree".into());
        assert_eq!(pages(&mut w), 3);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn errors_say_where_they_are() {
        let (mut w, dir) = world("errors", "Fine\n\n#let x = (\n");
        let e = w.compile().err().expect("an unclosed bracket");
        assert_eq!(e[0].file.as_deref(), Some("/main.typ"), "{e:?}");
        assert_eq!(e[0].line, Some(3), "{e:?}");
        assert!(e[0].to_string().starts_with("/main.typ:3: "), "{}", e[0]);
        // an unknown name comes with a hint
        w.set_text("#undefined-thing".into());
        let e = w.compile().err().expect("an unknown name");
        assert!(e[0].message.contains("undefined-thing"), "{e:?}");
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Warnings come back with the pages: an unknown font doesn't stop the document.
    #[test]
    fn warnings_come_with_the_pages() {
        let (mut w, dir) = world("warnings", "#set text(font: \"No Such Font Pyroxene\")\nText");
        let c = w.compile().unwrap();
        assert_eq!(c.document.pages().len(), 1);
        assert!(c.warnings.iter().any(|p| p.message.contains("no such font pyroxene") && p.line == Some(1)), "{:?}", c.warnings);
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Files other than the main one come from disk, under the root only, and are read again on
    /// every compile.
    #[test]
    fn other_files_come_from_disk() {
        let (mut w, dir) = world("disk", "#include \"part.typ\"");
        std::fs::write(dir.join("part.typ"), "First").unwrap();
        assert_eq!(pages(&mut w), 1);
        std::fs::write(dir.join("part.typ"), "First\n#pagebreak()\nSecond").unwrap();
        assert_eq!(pages(&mut w), 2, "the changed file is read again");

        w.set_text("#image(\"missing.png\")".into());
        let e = w.compile().err().expect("a missing image");
        assert!(e[0].message.contains("not found") || e[0].message.contains("missing.png"), "{e:?}");

        w.set_text("#include \"../outside.typ\"".into());
        assert!(w.compile().is_err(), "a file outside the root can't be read");
        let _ = std::fs::remove_dir_all(dir);
    }

    /// The files read from disk, for watching: included files and figures, missing ones too, but
    /// not the main file.
    #[test]
    fn the_files_read_from_disk_are_listed() {
        let (mut w, dir) = world("read", "#include \"part.typ\"\n#image(\"missing.png\")");
        std::fs::write(dir.join("part.typ"), "Part").unwrap();
        assert!(w.compile().is_err(), "the image is missing");
        let mut read = w.read_from_disk();
        read.sort();
        assert_eq!(read, [dir.join("missing.png"), dir.join("part.typ")]);
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Packages come from the package folders, in the `typst` program's order; one that isn't
    /// there says so.
    #[test]
    fn packages_come_from_the_package_folders() {
        let (mut w, dir) = world("packages", "#import \"@preview/pyx-example:0.1.0\": greet\n#greet()");
        let (data, cache) = (dir.join("data"), dir.join("cache"));
        w.files.loader_mut().packages = Packages::in_folders(vec![(data.clone(), None), (cache.clone(), Some("preview"))]);
        let e = w.compile().err().expect("no such package yet");
        assert!(e.iter().any(|p| p.to_string().contains("isn't on this computer")), "{e:?}");

        let package = |folder: &Path, namespace: &str, text: &str| {
            let p = folder.join(namespace).join("pyx-example").join("0.1.0");
            std::fs::create_dir_all(&p).unwrap();
            std::fs::write(p.join("typst.toml"), "[package]\nname = \"pyx-example\"\nversion = \"0.1.0\"\nentrypoint = \"lib.typ\"\n").unwrap();
            std::fs::write(p.join("lib.typ"), text).unwrap();
        };
        // a downloaded package, in the cache
        package(&cache, "preview", "#let greet() = [One page]");
        assert_eq!(pages(&mut w), 1);
        // a local one in the data folder comes first
        package(&data, "preview", "#let greet() = [One #pagebreak() Two]");
        assert_eq!(pages(&mut w), 2);
        // the cache only serves @preview
        package(&cache, "local", "#let greet() = [Cached]");
        w.set_text("#import \"@local/pyx-example:0.1.0\": greet\n#greet()".into());
        assert!(w.compile().is_err());
        let _ = std::fs::remove_dir_all(dir);
    }

    /// A template imported from a package in the `typst` program's cache previews from that cache,
    /// as export's `arkheion_compiles_from_the_typst_package_cache` compiles it with the program.
    /// Skips itself where the package hasn't been downloaded.
    #[test]
    fn a_template_from_the_package_cache_previews() {
        let Some(pkg) = dirs::cache_dir().map(|d| d.join("typst").join("packages").join("preview").join("arkheion").join("0.1.2")) else { return };
        if !pkg.is_dir() {
            return;
        }
        let found = crate::publish::import::find(&pkg).unwrap();
        let json = crate::publish::import::template_json(&found.entries[0], found.package.as_deref(), &[]);
        let dir = temp_folder("world-arkheion").canonicalize().unwrap();
        std::fs::write(dir.join("template.json"), json).unwrap();
        std::fs::create_dir_all(dir.join("figures")).unwrap();
        std::fs::write(dir.join("figures").join("fig.svg"), r#"<svg xmlns="http://www.w3.org/2000/svg" width="20" height="8"/>"#).unwrap();
        let tpl = Template::load(&dir.join("template.json")).unwrap();
        let out = export::preview_output(&dir.join("Sample note.md"), SAMPLE, &tpl).unwrap();
        assert!(out.typ.contains("@preview/arkheion"), "the generated file imports the package");
        let mut w = DocWorld::new(&out.plan.root, &out.plan.main_path(), out.typ, out.plan.fonts.as_deref()).unwrap();
        assert!(pages(&mut w) > 0);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn the_main_file_has_to_be_inside_the_root() {
        let dir = temp_folder("world-outside").canonicalize().unwrap();
        let other = std::env::temp_dir().canonicalize().unwrap().join("elsewhere.typ");
        let err = DocWorld::new(&dir, &other, String::new(), None).err().unwrap();
        assert!(err.contains("isn't inside"), "{err}");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn seconds_become_the_utc_date_and_time() {
        assert_eq!(utc(0), Datetime::from_ymd_hms(1970, 1, 1, 0, 0, 0));
        assert_eq!(utc(951_782_400 + 3_661), Datetime::from_ymd_hms(2000, 2, 29, 1, 1, 1), "a leap day");
        assert_eq!(utc(1_798_761_599), Datetime::from_ymd_hms(2026, 12, 31, 23, 59, 59));
    }

    #[test]
    fn documents_become_pdfs() {
        let (mut w, dir) = world("pdf", "One\n#pagebreak()\nTwo");
        let pdf = w.pdf().unwrap();
        assert!(pdf.starts_with(b"%PDF-") && pdf.trim_ascii_end().ends_with(b"%%EOF"));
        w.set_text("#let x = (".into());
        assert_eq!(w.pdf().unwrap_err()[0].line, Some(1), "errors as the preview gives them");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn pages_render_to_pixels() {
        let (mut w, dir) = world("render", "#set page(width: 100pt, height: 50pt, fill: white)\n#rect(fill: black, width: 100%, height: 100%)");
        let doc = w.compile().unwrap().document;
        let (width, height, rgba) = render(&doc.pages()[0], 2.0);
        assert_eq!((width, height), (200, 100), "two pixels to the point");
        assert_eq!(rgba.len(), width * height * 4);
        let centre = (50 * width + 100) * 4;
        assert_eq!(&rgba[centre..centre + 4], &[0, 0, 0, 255], "the black rectangle");
        let _ = std::fs::remove_dir_all(dir);
    }

    /// The built-in template looks the same on every computer, because Typst carries the fonts it names.
    #[test]
    fn the_built_in_template_only_uses_typsts_own_fonts() {
        let t = Template::open(None).unwrap();
        let src = t.read(&t.file).unwrap();
        let named: Vec<&str> = src.split("font: \"").skip(1).filter_map(|s| s.split('"').next()).collect();
        assert!(named.len() >= 2, "{named:?}");
        for font in named {
            assert!(embedded_fonts().iter().any(|(_, info)| info.family == font), "{font}");
        }
    }

    /// Templates compile inside Pyroxene to the same pages, pixel for pixel, as the
    /// `typst` program makes from the same Typst. That part skips itself without Typst installed;
    /// compiling inside Pyroxene doesn't need it.
    #[test]
    fn the_test_templates_preview_as_they_export() {
        let mut cases: Vec<(&str, bool, String)> = TEMPLATES.iter().map(|t| (*t, false, SAMPLE.to_string())).collect();
        cases.extend(BUILT_IN_NOTES.iter().map(|(name, front)| (*name, true, sample_with(front))));
        for (t, built_in, md) in cases {
            let dir = temp_folder(&format!("world-{t}-{built_in}"));
            if !built_in {
                // a copy next to the note, as in export's `the_test_templates_compile`
                copy_template(t, &dir.join("template"));
            }
            std::fs::create_dir_all(dir.join("figures")).unwrap();
            std::fs::write(dir.join("figures").join("fig.svg"), r#"<svg xmlns="http://www.w3.org/2000/svg" width="20" height="8"/>"#).unwrap();
            let note = dir.join("Sample note.md");
            let json = dir.join("template").join("template.json");
            let tpl = Template::open((!built_in).then_some(json.as_path())).unwrap();
            let (outs, _) = export::outputs(&note, &md, &tpl).unwrap();
            let out = outs.last().unwrap();
            let mut w = DocWorld::new(&out.plan.root, &out.plan.main_path(), out.typ.clone(), out.plan.fonts.as_deref()).unwrap();
            let doc = match w.compile() {
                Ok(c) => {
                    // such as a font that wasn't found in the template's `fonts/` folder
                    assert!(c.warnings.is_empty(), "{t}: {:?}", c.warnings);
                    c.document
                }
                Err(e) => panic!("{t}: {}", e.iter().map(ToString::to_string).collect::<Vec<_>>().join("\n")),
            };
            assert!(!doc.pages().is_empty(), "{t}");

            if typst_installed() {
                std::fs::write(&out.plan.typ, &out.typ).unwrap();
                let pngs = dir.join("png");
                std::fs::create_dir_all(&pngs).unwrap();
                let mut cmd = Command::new("typst");
                cmd.arg("compile").arg("--root").arg(&out.plan.root).arg("--ppi").arg("36");
                if let Some(f) = &out.plan.fonts {
                    cmd.arg("--font-path").arg(f);
                }
                let o = cmd.arg(&out.plan.typ).arg(pngs.join("{p}.png")).output().unwrap();
                assert!(o.status.success(), "{t}: {}", String::from_utf8_lossy(&o.stderr));
                let cli_pages = std::fs::read_dir(&pngs).unwrap().count();
                assert_eq!(doc.pages().len(), cli_pages, "{t}: the same number of pages");
                for (i, page) in doc.pages().iter().enumerate() {
                    let (width, height, rgba) = render(page, 0.5);
                    let cli = image::open(pngs.join(format!("{}.png", i + 1))).unwrap().to_rgba8();
                    assert_eq!((width as u32, height as u32), cli.dimensions(), "{t} page {}", i + 1);
                    assert!(rgba == cli.into_raw(), "{t} page {} differs from the typst program's", i + 1);
                }
            }
            let _ = std::fs::remove_dir_all(&dir);
        }
    }
}
