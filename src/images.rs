//! Images pasted or dropped into a note (FEATURES.md V1.4). A pasted picture is saved as a PNG in a
//! folder beside the note (`Settings::image_folder`), named after the note and the time. An image file
//! is copied there, unless it's already in the project: then it's linked where it is. Nothing here
//! ever replaces a file.
//!
//! `PasteKey` notices a paste that egui says nothing about, because there was no text to paste.

use crate::folder::check_name;
use egui::{Event, Key, Modifiers};
use image::{DynamicImage, RgbaImage};
use std::fs::File;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

/// What the clipboard holds that can go into a note as an image.
pub enum Pasted {
    /// A picture, such as a screenshot
    Picture(RgbaImage),
    /// Image files copied in a file manager
    Files(Vec<PathBuf>),
}

/// The images on the clipboard, if it holds any.
pub fn clipboard() -> Result<Option<Pasted>, String> {
    let failed = |e: arboard::Error| format!("Couldn't read the clipboard: {e}");
    let mut c = arboard::Clipboard::new().map_err(failed)?;
    // Files first: some systems put a picture of the file's icon beside it. A failure here only means
    // that there are no files.
    let files: Vec<PathBuf> = c.get().file_list().unwrap_or_default().into_iter().filter(|p| is_image(p)).collect();
    if !files.is_empty() {
        return Ok(Some(Pasted::Files(files)));
    }
    match c.get_image() {
        Ok(i) => Ok(RgbaImage::from_raw(i.width as u32, i.height as u32, i.bytes.into_owned()).map(Pasted::Picture)),
        Err(arboard::Error::ContentNotAvailable) => Ok(None),
        Err(e) => Err(failed(e)),
    }
}

/// An image, going by its file name.
pub fn is_image(p: &Path) -> bool {
    let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "gif" | "svg" | "webp" | "bmp" | "avif")
}

/// Whether pasted text is only the paths of image files, which is how some file managers put copied
/// files on the clipboard.
fn names_images(text: &str) -> bool {
    let full = |l: &str| l.starts_with("file://") || Path::new(l).is_absolute();
    let mut lines = text.lines().map(str::trim).filter(|l| !l.is_empty()).peekable();
    lines.peek().is_some() && lines.all(|l| full(l) && is_image(Path::new(l)))
}

/// How long after Ctrl was let go the V may follow, in seconds.
const LET_GO: f64 = 1.0;

/// Notices when a paste key was pressed and there was no text on the clipboard. egui takes the key press
/// and then says nothing, so all that's left to see is the key coming up without ever going down.
#[derive(Default)]
pub struct PasteKey {
    /// egui told of the key going down, or of the text it pasted
    seen: bool,
    /// When Ctrl (or Cmd) was last held, in egui's time
    ctrl: Option<f64>,
}

/// A paste that may be of images. The clipboard says whether it is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Paste {
    /// There was no text to paste
    NoText,
    /// The text is the paths of image files
    Paths,
}

impl PasteKey {
    /// To be called with every frame's events.
    pub fn read(&mut self, events: &[Event], held: Modifiers, time: f64) -> Option<Paste> {
        let mut found = None;
        for e in events {
            match e {
                Event::Paste(text) => {
                    self.seen = true;
                    if names_images(text) {
                        found = Some(Paste::Paths);
                    }
                }
                Event::Key { key: Key::V | Key::Paste | Key::Insert, pressed: true, .. } => self.seen = true,
                Event::Key { key, pressed: false, modifiers, .. } if matches!(key, Key::V | Key::Paste | Key::Insert) => {
                    let ctrl = modifiers.command || self.ctrl.is_some_and(|t| time - t < LET_GO);
                    let paste = match key {
                        Key::V => ctrl,
                        Key::Paste => true,
                        // Shift+Insert, which egui takes as a paste only on Windows
                        _ => cfg!(windows) && modifiers.shift,
                    };
                    if !std::mem::take(&mut self.seen) && paste {
                        found = Some(Paste::NoText);
                    }
                }
                _ => {}
            }
        }
        if held.command {
            self.ctrl = Some(time);
        }
        found
    }
}

/// Where a note's images go.
pub struct Place<'a> {
    pub note: &'a Path,
    /// The open folder
    pub folder: Option<&'a Path>,
    /// The folder for images, from the note's own (`Settings::image_folder`). Empty for the note's own.
    pub images: &'a str,
}

impl Place<'_> {
    fn note_dir(&self) -> &Path {
        self.note.parent().unwrap_or(Path::new(""))
    }

    /// Saves a pasted picture, and gives its address for the note.
    pub fn save(&self, picture: RgbaImage, now: chrono::NaiveDateTime) -> Result<String, String> {
        let note = self.note.file_stem().unwrap_or_default().to_string_lossy();
        let day = now.format("%Y-%m-%d").to_string();
        // a daily note has the date in its name already
        let name = if note.starts_with(&day) { note.into_owned() } else { format!("{day} {note}") };
        let mut png = io::Cursor::new(Vec::new());
        // a screenshot has nothing to see through, and is smaller without saying so for every pixel
        let picture = if picture.pixels().all(|p| p[3] == 255) { DynamicImage::from(picture).into_rgb8().into() } else { DynamicImage::from(picture) };
        picture.write_to(&mut png, image::ImageFormat::Png).map_err(|e| format!("Couldn't save the image: {e}"))?;
        self.write(&format!("{name} {}", now.format("%H%M")), "png", |f| f.write_all(png.get_ref()))
    }

    /// Gives an image file's address for the note. A file from outside the project is copied first.
    pub fn add(&self, file: &Path) -> Result<String, String> {
        if let Some(address) = self.inside(file) {
            return Ok(address);
        }
        let part = |p: Option<&std::ffi::OsStr>| p.unwrap_or_default().to_string_lossy().into_owned();
        let mut from = File::open(file).map_err(|e| format!("Couldn't read {}: {e}", file.display()))?;
        self.write(&part(file.file_stem()), &part(file.extension()), |to| io::copy(&mut from, to).map(drop))
    }

    /// The address of a file that's in the project already: the open folder, if the note is in it too, or
    /// else the note's own folder.
    fn inside(&self, file: &Path) -> Option<String> {
        let project = self.folder.filter(|f| self.note.starts_with(f)).unwrap_or(self.note_dir());
        // the real paths, because a dropped file's can be written another way (through a link, or in
        // other letter case)
        let real = |p: &Path| std::fs::canonicalize(p).ok();
        let rest = real(file)?.strip_prefix(real(project)?).ok()?.to_path_buf();
        self.address(&project.join(rest))
    }

    fn address(&self, file: &Path) -> Option<String> {
        crate::relink::address("", self.note, file)
    }

    /// Writes a new file in the images folder, numbered if the name is taken, and gives its address.
    fn write(&self, name: &str, ext: &str, write: impl FnOnce(&mut File) -> io::Result<()>) -> Result<String, String> {
        let mut dir = self.note_dir().to_path_buf();
        for part in self.images.split(['/', '\\']).map(str::trim).filter(|p| !p.is_empty() && *p != ".") {
            check_name(part).map_err(|e| format!("The folder for images in Settings can't be used: {e}"))?;
            dir.push(part);
        }
        std::fs::create_dir_all(&dir).map_err(|e| format!("Couldn't make the folder {}: {e}", dir.display()))?;
        // a name that's fine on Linux may not be on Windows, where the project may go next
        let name: String = name.chars().map(|c| if c.is_control() || "<>:\"/\\|?*".contains(c) { '-' } else { c }).collect();
        for n in 1..10_000 {
            let path = dir.join(if n == 1 { format!("{name}.{ext}") } else { format!("{name} {n}.{ext}") });
            let failed = |e: io::Error| format!("Couldn't write {}: {e}", path.display());
            let mut f = match File::create_new(&path) {
                Ok(f) => f,
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(failed(e)),
            };
            if let Err(e) = write(&mut f) {
                drop(f);
                // made just now, and not whole
                let _ = std::fs::remove_file(&path);
                return Err(failed(e));
            }
            return self.address(&path).ok_or_else(|| format!("No link can lead to {}", path.display()));
        }
        Err(format!("There are too many images named {name}"))
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A new empty folder.
    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("pyroxene-images-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    pub(crate) fn picture() -> RgbaImage {
        RgbaImage::from_pixel(4, 3, image::Rgba([200, 30, 30, 255]))
    }

    fn at(time: &str) -> chrono::NaiveDateTime {
        chrono::NaiveDateTime::parse_from_str(time, "%Y-%m-%d %H:%M").unwrap()
    }

    #[test]
    fn a_picture_is_named_after_the_note_and_the_time() {
        let dir = temp("name");
        let save = |note: &str, images: &str| Place { note: &dir.join(note), folder: None, images }.save(picture(), at("2026-12-09 14:32"));
        assert_eq!(save("Cure oven drift.md", "assets").unwrap(), "assets/2026-12-09%20Cure%20oven%20drift%201432.png");
        let saved = image::open(dir.join("assets/2026-12-09 Cure oven drift 1432.png")).unwrap();
        assert_eq!(saved.color(), image::ColorType::Rgb8, "nothing to see through");
        assert_eq!(saved.to_rgba8(), picture());
        // a second one in the same minute doesn't replace it
        assert_eq!(save("Cure oven drift.md", "assets").unwrap(), "assets/2026-12-09%20Cure%20oven%20drift%201432%202.png");
        assert_eq!(save("2026-12-09.md", "assets").unwrap(), "assets/2026-12-09%201432.png", "the date once");
        assert_eq!(save("a.md", "").unwrap(), "2026-12-09%20a%201432.png", "beside the note");
        assert_eq!(save("a.md", "./img\\new/").unwrap(), "img/new/2026-12-09%20a%201432.png");
        for bad in ["../up", "a:b", "C:\\pics"] {
            assert!(save("a.md", bad).unwrap_err().starts_with("The folder for images in Settings can't be used"), "{bad}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn see_through_pictures_stay_so() {
        let dir = temp("alpha");
        let mut p = picture();
        p.get_pixel_mut(0, 0)[3] = 10;
        Place { note: &dir.join("a.md"), folder: None, images: "" }.save(p.clone(), at("2026-12-09 14:32")).unwrap();
        assert_eq!(image::open(dir.join("2026-12-09 a 1432.png")).unwrap().to_rgba8(), p);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_file_is_copied_only_from_outside_the_project() {
        let dir = temp("add");
        for f in ["project/notes/a.md", "project/photos/oven (1).jpg", "elsewhere/oven #2.jpg"] {
            let f = dir.join(f);
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            std::fs::write(&f, f.file_name().unwrap().as_encoded_bytes()).unwrap();
        }
        let project = dir.join("project");
        let note = project.join("notes/a.md");
        let place = Place { note: &note, folder: Some(&project), images: "assets" };
        assert_eq!(place.add(&project.join("photos/oven (1).jpg")).unwrap(), "../photos/oven%20%281%29.jpg");
        assert!(!project.join("notes/assets").exists(), "nothing copied");
        let other = dir.join("elsewhere/oven #2.jpg");
        assert_eq!(place.add(&other).unwrap(), "assets/oven%20%232.jpg");
        assert_eq!(place.add(&other).unwrap(), "assets/oven%20%232%202.jpg");
        assert_eq!(std::fs::read(project.join("notes/assets/oven #2 2.jpg")).unwrap(), b"oven #2.jpg");
        assert!(other.exists(), "copied, not moved");

        // with another folder open, the project is the note's own folder
        let place = Place { note: &note, folder: Some(&dir.join("elsewhere")), images: "assets" };
        assert_eq!(place.add(&project.join("photos/oven (1).jpg")).unwrap(), "assets/oven%20%281%29.jpg");
        assert!(place.add(&dir.join("gone.png")).unwrap_err().starts_with("Couldn't read"));

        // a file reached through a link is still in the project
        let link = dir.join("link");
        if crate::test_util::link_folder(&project, &link) {
            let place = Place { note: &note, folder: Some(&project), images: "assets" };
            assert_eq!(place.add(&link.join("photos/oven (1).jpg")).unwrap(), "../photos/oven%20%281%29.jpg");
            crate::test_util::unlink_folder(&link);
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_paste_without_text_is_noticed() {
        let key = |key, pressed, modifiers| Event::Key { key, physical_key: None, pressed, repeat: false, modifiers };
        let (ctrl, none) = (Modifiers::COMMAND, Modifiers::NONE);
        let mut k = PasteKey::default();
        // typing a v, then pasting text
        assert_eq!(k.read(&[key(Key::V, true, none), Event::Text("v".into()), key(Key::V, false, none)], none, 0.0), None);
        assert_eq!(k.read(&[Event::Paste("text".into())], ctrl, 10.0), None);
        assert_eq!(k.read(&[key(Key::V, false, ctrl)], ctrl, 10.1), None);
        // no text: only the key coming up
        assert_eq!(k.read(&[], ctrl, 20.0), None);
        assert_eq!(k.read(&[key(Key::V, false, ctrl)], ctrl, 20.1), Some(Paste::NoText));
        assert_eq!(k.read(&[], none, 20.2), None, "once");
        // Ctrl let go just before the V
        assert_eq!(k.read(&[key(Key::V, false, none)], none, 20.5), Some(Paste::NoText));
        // a V that was held while the window came to the front
        assert_eq!(k.read(&[key(Key::V, false, none)], none, 30.0), None);
    }

    #[test]
    fn copied_files_may_come_as_their_paths() {
        let root = if cfg!(windows) { "C:\\" } else { "/" };
        assert!(names_images(&format!("{root}a b.png\n{root}c.JPG\n")));
        assert!(names_images("file:///home/a%20b.png"));
        for text in ["", "\n", "a.png", "/notes/a.md", "https://a.b/c.png", &format!("{root}a.png is it")] {
            assert!(!names_images(text), "{text:?}");
        }
    }
}
