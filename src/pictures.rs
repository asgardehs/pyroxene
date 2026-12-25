//! The pictures that the preview shows for a note's images (FEATURES.md V1.4). A thread of its own reads
//! the files, so a big photo never holds up typing, and makes each picture the size it's drawn at, so a
//! note full of photos doesn't fill the graphics memory.
//!
//! The preview says which pictures it drew and how wide (`preview::Ctx::wanted`), and `Pictures::update`
//! asks the thread for what's missing. A picture's size comes first, for all of a note's images, so the
//! text below doesn't jump while scrolling. The picture itself is only read when it's nearly in view.

use crate::app::DiskStamp;
use crate::links::{self, Link, Notes};
use crate::publish::writer::percent_decode;
use egui::{ColorImage, Context, TextureHandle, TextureOptions, Vec2};
use image::{DynamicImage, ImageDecoder, ImageReader};
use pulldown_cmark::{Event, LinkType, Tag};
use resvg::{tiny_skia, usvg};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;

/// The pictures that aren't in view are dropped when all of them take more than this, in bytes.
const MOST_BYTES: usize = 256 << 20;

/// The image files in a note, by the link as it's written. A web image isn't one: nothing is downloaded.
/// `folder` is for a note that isn't a file yet.
pub fn files(md: &str, note: Option<&Path>, folder: Option<&Path>, notes: Option<&Notes>) -> HashMap<Link, PathBuf> {
    let base = note.and_then(Path::parent).or(folder);
    let file = |(ev, _)| {
        let Event::Start(Tag::Image { link_type, dest_url, .. }) = ev else { return None };
        Some(match link_type {
            LinkType::WikiLink { .. } => (Link::Note(dest_url.to_string()), notes?.find(&dest_url, note)?.0),
            _ => (Link::Url(dest_url.to_string()), base?.join(local(&dest_url)?)),
        })
    };
    links::events(crate::preview::strip_front_matter(md)).filter_map(file).collect()
}

/// The path in an image's address. None if it isn't one that may be opened without asking.
fn local(url: &str) -> Option<String> {
    let path = percent_decode(url);
    // `https:`, `data:` and so on. One letter is a Windows drive.
    let scheme = path.split_once(':').is_some_and(|(s, _)| s.len() > 1 && s.chars().all(|c| c.is_ascii_alphanumeric()));
    (!path.is_empty() && !scheme && !links::on_network(&path)).then_some(path)
}

/// One image file, as far as it has been read.
#[derive(Clone, Default)]
pub struct Picture {
    /// Its own size, in the preview's points at 100% zoom. None until it's read.
    pub size: Option<Vec2>,
    pub texture: Option<TextureHandle>,
    /// Why it can't be shown
    pub problem: Option<String>,
    /// Drawn from shapes (SVG), so it's sharp at any size
    vector: bool,
    stamp: Option<DiskStamp>,
    /// The width the texture was asked for in, in pixels. 0 before there is one.
    px: u32,
    /// The thread is reading it
    pending: bool,
    /// What `update`'s `changes` was when the file was last looked at
    checked: Option<u64>,
    /// The last `update` that wanted it
    used: u64,
}

struct Job {
    path: PathBuf,
    /// How wide to make the picture, or 0 for only its size
    px: u32,
    /// The file as it was read last, if the picture is `px` wide already
    known: Option<DiskStamp>,
}

struct Done {
    path: PathBuf,
    px: u32,
    stamp: Option<DiskStamp>,
    /// None when the file is still as `known`
    read: Option<Result<Read, String>>,
}

struct Read {
    size: Vec2,
    vector: bool,
    texture: Option<TextureHandle>,
}

/// The pictures of the notes shown lately.
#[derive(Default)]
pub struct Pictures {
    pub made: Arc<HashMap<PathBuf, Picture>>,
    thread: Option<(Sender<Job>, Receiver<Done>)>,
    updates: u64,
}

impl Pictures {
    /// Takes in what the thread has read, and asks it for more: the size of each of the note's `files`,
    /// and the pictures `wanted`, with their widths in pixels. `changes` is another number each time the
    /// files may have changed.
    pub fn update<'a>(&mut self, ctx: &Context, files: impl Iterator<Item = &'a PathBuf>, wanted: Vec<(PathBuf, u32)>, changes: u64) {
        self.updates += 1;
        let mut done: Vec<Done> = self.thread.iter().flat_map(|(_, rx)| rx.try_iter()).collect();
        let files: HashSet<&PathBuf> = files.collect();
        if done.is_empty() && wanted.is_empty() && files.iter().all(|f| self.made.get(*f).is_some_and(|p| p.checked == Some(changes))) {
            return;
        }
        let made = Arc::make_mut(&mut self.made);
        for d in done.drain(..) {
            let Some(p) = made.get_mut(&d.path) else { continue };
            p.pending = false;
            p.stamp = d.stamp;
            match d.read {
                None => {}
                Some(Ok(r)) => *p = Picture { size: Some(r.size), texture: r.texture, problem: None, vector: r.vector, px: d.px, ..p.clone() },
                Some(Err(e)) => *p = Picture { size: None, texture: None, problem: Some(e), px: 0, ..p.clone() },
            }
        }

        let (tx, _) = self.thread.get_or_insert_with(|| start(ctx.clone()));
        let ask = |path: &PathBuf, p: &mut Picture, px: u32, known: Option<DiskStamp>| {
            p.pending = tx.send(Job { path: path.clone(), px, known }).is_ok();
        };
        for path in files {
            let p = made.entry(path.clone()).or_default();
            if !p.pending && p.checked != Some(changes) {
                p.checked = Some(changes);
                ask(path, p, p.px, p.stamp);
            }
        }
        let most = ctx.input(|i| i.max_texture_side) as f32;
        for (path, px) in wanted {
            let Some(p) = made.get_mut(&path) else { continue };
            p.used = self.updates;
            let Some(size) = p.size else { continue };
            // no wider than the picture is, nor than the graphics card takes, either way up
            let own = if p.vector { f32::INFINITY } else { size.x };
            let px = (px as f32).min(own).min(most).min(most * size.x / size.y).max(1.0) as u32;
            if !p.pending && p.px != px {
                ask(&path, p, px, None);
            }
        }

        let bytes = |p: &Picture| p.texture.as_ref().map_or(0, TextureHandle::byte_size);
        let mut total: usize = made.values().map(bytes).sum();
        if total > MOST_BYTES {
            let mut unseen: Vec<_> = made.values_mut().filter(|p| p.texture.is_some() && p.used < self.updates).collect();
            unseen.sort_by_key(|p| p.used);
            for p in unseen {
                if total <= MOST_BYTES {
                    break;
                }
                total -= bytes(p);
                (p.texture, p.px) = (None, 0);
            }
        }
    }
}

/// The thread that reads the files, until its `Pictures` is gone.
fn start(ctx: Context) -> (Sender<Job>, Receiver<Done>) {
    let (jobs, rx) = channel::<Job>();
    let (tx, done) = channel();
    std::thread::spawn(move || {
        let mut fonts = None;
        for Job { path, px, known } in rx {
            let stamp = DiskStamp::of(&path);
            let read = (stamp.is_none() || stamp != known).then(|| {
                // a broken file may trip up what reads it, and that mustn't stop every picture after it
                let read = || read(&ctx, &path, px, &mut fonts);
                std::panic::catch_unwind(std::panic::AssertUnwindSafe(read)).unwrap_or_else(|_| Err("The image can't be read".into()))
            });
            if tx.send(Done { path, px, stamp, read }).is_err() {
                return;
            }
            ctx.request_repaint();
        }
    });
    (jobs, done)
}

type Fonts = Option<Arc<usvg::fontdb::Database>>;

/// Reads an image file: its size, and the picture `px` wide unless that's 0.
fn read(ctx: &Context, path: &Path, px: u32, fonts: &mut Fonts) -> Result<Read, String> {
    if !path.is_file() {
        return Err(format!("There's no file {}", path.display()));
    }
    let vector = path.extension().is_some_and(|e| e.eq_ignore_ascii_case("svg"));
    let (size, picture) = if vector { read_svg(path, px, fonts)? } else { read_pixels(path, px).map_err(|e| format!("The image can't be read: {e}"))? };
    let texture = picture.map(|p| ctx.load_texture(path.display().to_string(), p, TextureOptions::LINEAR));
    Ok(Read { size, vector, texture })
}

fn read_pixels(path: &Path, px: u32) -> image::ImageResult<(Vec2, Option<ColorImage>)> {
    let mut decoder = ImageReader::open(path)?.with_guessed_format()?.into_decoder()?;
    decoder.set_limits(image::Limits::default())?;
    // a phone saves a photo as the sensor saw it, and says which way up it goes
    let turn = decoder.orientation()?;
    let (w, h) = decoder.dimensions();
    let mut size = Vec2::new(w as f32, h as f32);
    use image::metadata::Orientation::{Rotate270, Rotate270FlipH, Rotate90, Rotate90FlipH};
    if matches!(turn, Rotate90 | Rotate270 | Rotate90FlipH | Rotate270FlipH) {
        size = size.yx();
    }
    if px == 0 {
        return Ok((size, None));
    }
    let mut p = DynamicImage::from_decoder(decoder)?;
    p.apply_orientation(turn);
    let mut p = p.into_rgba8();
    // before it's made smaller, or the colour of what can't be seen gets into the edges
    for c in p.pixels_mut().filter(|c| c[3] < 255) {
        let a = u16::from(c[3]);
        for i in 0..3 {
            c[i] = ((u16::from(c[i]) * a + 127) / 255) as u8;
        }
    }
    if px < p.width() {
        let height = (size.y * px as f32 / size.x).round().max(1.0) as u32;
        p = image::imageops::resize(&p, px, height, image::imageops::FilterType::CatmullRom);
    }
    Ok((size, Some(ColorImage::from_rgba_premultiplied([p.width() as usize, p.height() as usize], &p))))
}

/// The system's fonts, for the text in an SVG. Text whose own font isn't installed is drawn in the serif
/// one, and left out if there's none: Linux seldom has the Times New Roman and Arial that `fontdb` counts on.
/// The window's own fonts take their place.
fn find_fonts() -> usvg::fontdb::Database {
    use usvg::fontdb::{Database, Family, Query, Source};
    let mut db = Database::new();
    db.load_system_fonts();
    let ours = crate::fonts::system();
    let mut own = |face: &'static Option<crate::fonts::Face>| {
        let face = face.as_ref()?;
        let id = *db.load_font_source(Source::Binary(Arc::new(face.bytes.as_slice()))).get(face.index as usize)?;
        Some(db.face(id)?.families.first()?.0.clone())
    };
    let (ui, mono) = (own(&ours.ui), own(&ours.mono));
    let missing = |db: &Database, family| db.query(&Query { families: &[family], ..Query::default() }).is_none();
    if let Some(ui) = ui {
        if missing(&db, Family::Serif) {
            db.set_serif_family(ui.as_str());
        }
        if missing(&db, Family::SansSerif) {
            db.set_sans_serif_family(ui);
        }
    }
    if let Some(mono) = mono.filter(|_| missing(&db, Family::Monospace)) {
        db.set_monospace_family(mono);
    }
    db
}

fn read_svg(path: &Path, px: u32, fonts: &mut Fonts) -> Result<(Vec2, Option<ColorImage>), String> {
    let failed = |e: String| format!("The image can't be read: {e}");
    let svg = std::fs::read(path).map_err(|e| failed(e.to_string()))?;
    let mut opt = usvg::Options::default();
    // files that it names aren't opened (see `local`). Pictures inside it are shown.
    opt.image_href_resolver.resolve_string = Box::new(|_, _| None);
    if svg.windows(5).any(|w| w == b"<text") {
        // finding the system's fonts takes a moment, so only for a picture with words in it
        opt.fontdb = fonts.get_or_insert_with(|| Arc::new(find_fonts())).clone();
    }
    let tree = usvg::Tree::from_data(&svg, &opt).map_err(|e| failed(e.to_string()))?;
    let size = Vec2::new(tree.size().width(), tree.size().height());
    if px == 0 {
        return Ok((size, None));
    }
    let scale = px as f32 / size.x;
    let height = (size.y * scale).round().max(1.0) as u32;
    let mut p = tiny_skia::Pixmap::new(px, height).ok_or_else(|| failed("it's too big".into()))?;
    resvg::render(&tree, tiny_skia::Transform::from_scale(scale, scale), &mut p.as_mut());
    Ok((size, Some(ColorImage::from_rgba_premultiplied([px as usize, height as usize], p.data()))))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app_ui::tests::Window;
    use egui::Rect;
    use image::{Rgb, RgbImage, Rgba, RgbaImage};

    const SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="40" height="20"><rect width="40" height="20" fill="#f00"/></svg>"##;

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("pyroxene-pictures-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn only_files_that_may_be_opened_unasked_are_images() {
        let md = "---\nx: ![](no.png)\n---\n![](a%20b.png) ![x](../c.jpg) ![](https://a.b/c.png) ![](data:image/png;base64,AA) ![](//server/x.png) \
                  ![](%5C%5Cserver/x.png) ![](/\\server/x.png) ![](file:///c.png) ![[wiki.png]] [not](d.png) `![](e.png)`";
        let dir = if cfg!(windows) { Path::new("C:\\notes\\oven") } else { Path::new("/notes/oven") };
        let got = files(md, Some(&dir.join("a.md")), None, None);
        let want = [("a%20b.png", dir.join("a b.png")), ("../c.jpg", dir.join("../c.jpg"))];
        assert_eq!(got, want.into_iter().map(|(l, p)| (Link::Url(l.into()), p)).collect());
        // a new note's images are found from the open folder, if there is one
        assert_eq!(files("![](a.png)", None, Some(dir), None).into_values().collect::<Vec<_>>(), [dir.join("a.png")]);
        assert!(files("![](a.png)", None, None, None).is_empty());
        assert_eq!(local("C:/pics/a.png").as_deref(), Some("C:/pics/a.png"), "a drive isn't a scheme");
        assert_eq!(local("/pics/a.png").as_deref(), Some("/pics/a.png"));
    }

    #[test]
    fn pictures_are_read_at_the_size_theyre_drawn() {
        let dir = temp("read");
        // half see-through: white where it can't be seen, which mustn't show
        RgbaImage::from_fn(80, 40, |x, _| if x % 2 == 0 { Rgba([200, 0, 0, 255]) } else { Rgba([255, 255, 255, 0]) }).save(dir.join("a.png")).unwrap();
        let (size, none) = read_pixels(&dir.join("a.png"), 0).unwrap();
        assert_eq!((size, none.is_none()), (Vec2::new(80.0, 40.0), true));
        let small = read_pixels(&dir.join("a.png"), 20).unwrap().1.unwrap();
        assert_eq!(small.size, [20, 10]);
        let middle = small.pixels[5 * 20 + 10];
        assert!(middle.g() == 0 && (120..136).contains(&middle.a()), "{middle:?}");

        std::fs::write(dir.join("a.svg"), SVG).unwrap();
        let (size, big) = read_svg(&dir.join("a.svg"), 400, &mut None).unwrap();
        let big = big.unwrap();
        assert_eq!((size, big.size, big.pixels[0]), (Vec2::new(40.0, 20.0), [400, 200], egui::Color32::RED));

        std::fs::write(dir.join("b.png"), "text").unwrap();
        for f in ["b.png", "gone.png", ""] {
            assert!(read(&Context::default(), &dir.join(f), 10, &mut None).is_err(), "{f:?}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn text_in_an_svg_is_drawn_whatever_its_font() {
        let dir = temp("text");
        let mut fonts = None;
        let mut dark = |font: &str| {
            let svg = format!("<svg xmlns='http://www.w3.org/2000/svg' width='60' height='30'><text x='2' y='24' font-size='24' font-family='{font}'>Hm</text></svg>");
            std::fs::write(dir.join("a.svg"), svg).unwrap();
            let p = read_svg(&dir.join("a.svg"), 60, &mut fonts).unwrap().1.unwrap();
            p.pixels.iter().filter(|p| p.a() > 128).count()
        };
        let drawn = ["No Such Font", "sans-serif", "serif", "monospace", "Arial, sans-serif"].map(&mut dark);
        let _ = std::fs::remove_dir_all(&dir);
        if crate::fonts::system().ui.is_some() {
            assert!(drawn.iter().all(|n| *n > 50), "{drawn:?}");
        }
    }

    /// A phone's photo: the pixels lie on their side, and the file says to turn them.
    #[test]
    fn a_photo_is_shown_the_right_way_up() {
        let dir = temp("turn");
        let mut jpeg = std::io::Cursor::new(Vec::new());
        // red on the left, which is the bottom once it's turned a quarter to the left (8)
        RgbImage::from_fn(64, 32, |x, _| if x < 32 { Rgb([250, 0, 0]) } else { Rgb([0, 0, 250]) }).write_to(&mut jpeg, image::ImageFormat::Jpeg).unwrap();
        let exif = b"Exif\0\0MM\0\x2a\0\0\0\x08\0\x01\x01\x12\0\x03\0\0\0\x01\0\x08\0\0\0\0\0\0";
        let mut bytes = jpeg.into_inner();
        let segment = [&[0xff, 0xe1, 0, exif.len() as u8 + 2][..], exif].concat();
        bytes.splice(2..2, segment);
        std::fs::write(dir.join("a.jpg"), bytes).unwrap();
        assert_eq!(read_pixels(&dir.join("a.jpg"), 0).unwrap().0, Vec2::new(32.0, 64.0));
        let p = read_pixels(&dir.join("a.jpg"), 32).unwrap().1.unwrap();
        assert_eq!(p.size, [32, 64]);
        let (top, bottom) = (p.pixels[4 * 32 + 16], p.pixels[60 * 32 + 16]);
        assert!(top.b() > 200 && bottom.r() > 200, "{top:?} {bottom:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn show(name: &str, md: &str) -> Window {
        let mut w = Window::with(name, &["a.md", "pics/deep.png"]);
        std::fs::write(w.dir.join("a.md"), md).unwrap();
        w.app.s.show_preview = true;
        // letters and pictures are this many pixels to a point, so the sizes below are easy to follow
        w.ctx.set_pixels_per_point(1.0);
        w
    }

    /// Draws frames until `done`. Gives the texts, and where the pictures of the note are.
    fn until(w: &mut Window, done: impl Fn(&Window) -> bool) -> (Vec<(String, Rect)>, Vec<Rect>) {
        let start = std::time::Instant::now();
        while !done(w) {
            assert!(start.elapsed().as_secs() < 30, "nothing came");
            std::thread::sleep(std::time::Duration::from_millis(2));
            w.frame(vec![]);
        }
        let texts = w.frame(vec![]);
        let made: Vec<_> = w.app.pictures.made.values().filter_map(|p| Some(p.texture.as_ref()?.id())).collect();
        let shapes = w.shapes(true, vec![]);
        let place = |c: &egui::epaint::ClippedShape| match &c.shape {
            egui::Shape::Rect(r) if made.contains(&r.fill_texture_id()) => Some(r.rect),
            egui::Shape::Mesh(m) if made.contains(&m.texture_id) => Some(m.calc_bounds()),
            _ => None,
        };
        (texts, shapes.iter().filter_map(place).collect())
    }

    fn all_read(w: &Window) -> bool {
        let made = &w.app.pictures.made;
        !w.app.pv_links.images.is_empty() && w.app.pv_links.images.values().all(|p| made.get(p).is_some_and(|p| !p.pending && (p.texture.is_some() || p.problem.is_some())))
    }

    #[test]
    fn the_preview_shows_a_notes_images() {
        let mut w = show("pictures", "before ![Red](red.png) after\n\n![[deep.png]]\n\n![Gone](gone.png)\n\n![Web](https://a.b/c.png)\n\n|a|\n|-|\n|![](wide.svg)|\n");
        RgbImage::from_pixel(50, 30, Rgb([250, 0, 0])).save(w.dir.join("red.png")).unwrap();
        RgbImage::from_pixel(3000, 1000, Rgb([0, 250, 0])).save(w.dir.join("pics/deep.png")).unwrap();
        std::fs::write(w.dir.join("wide.svg"), SVG.replace("40", "4000")).unwrap();
        w.app.open_path(&w.dir.join("a.md"));
        let (texts, places) = until(&mut w, |w| all_read(w) && w.app.pv_links.images.len() == 4);
        let sizes: Vec<_> = places.iter().map(|r| (r.width().round(), r.height().round())).collect();
        let [red, (wide, high), table] = sizes[..] else { panic!("{sizes:?}") };
        assert_eq!(red, (50.0, 30.0), "its own size");
        assert!(wide < 600.0 && (wide / high - 3.0).abs() < 0.05, "as wide as there's room for: {wide} by {high}");
        assert_eq!(table.0, 320.0);
        // the text before and after it is above and below
        assert!(Window::at(&texts, "before").y < places[0].top() && Window::at(&texts, "after").y > places[0].bottom());
        // what can't be shown keeps its description
        assert!(texts.iter().any(|(t, _)| t == "🖼 Gone") && texts.iter().any(|(t, _)| t == "🖼 Web"), "{texts:?}");
        let deep = &w.app.pictures.made[&w.dir.join("pics").join("deep.png")];
        assert_eq!(deep.texture.as_ref().unwrap().size()[0] as f32, wide, "no bigger than it's drawn");

        // a chart that a script draws again, and an image that turns up
        RgbImage::from_pixel(60, 60, Rgb([0, 0, 250])).save(w.dir.join("red.png")).unwrap();
        RgbImage::from_pixel(20, 20, Rgb([0, 0, 250])).save(w.dir.join("gone.png")).unwrap();
        w.app.folders.refresh();
        let gone = w.dir.join("gone.png");
        let (_, places) = until(&mut w, |w| all_read(w) && w.app.pictures.made[&gone].texture.is_some());
        let sizes: Vec<_> = places.iter().map(|r| r.width().round()).collect();
        assert_eq!((sizes[0], sizes[2]), (60.0, 20.0));
        let _ = std::fs::remove_dir_all(&w.dir);
    }

    #[test]
    fn a_picture_in_a_link_leads_where_the_link_does() {
        let mut w = show("picture-link", "[![Red](red.png)](b.md)\n");
        RgbImage::from_pixel(50, 30, Rgb([250, 0, 0])).save(w.dir.join("red.png")).unwrap();
        std::fs::write(w.dir.join("b.md"), "b\n").unwrap();
        w.app.open_path(&w.dir.join("a.md"));
        let (_, places) = until(&mut w, all_read);
        w.click(places[0].center(), egui::PointerButton::Primary);
        assert_eq!(w.app.docs[w.app.active.unwrap()].title, "b.md");
        let _ = std::fs::remove_dir_all(&w.dir);
    }

    /// Only the pictures near the part of the note that's in view are read, but the size of every one is.
    #[test]
    fn pictures_far_below_wait_until_theyre_near() {
        let md: String = (0..12).map(|n| format!("![]({n}.png)\n\n")).collect();
        let mut w = show("picture-far", &md);
        for n in 0..12 {
            RgbImage::from_pixel(400, 700, Rgb([n, 0, 0])).save(w.dir.join(format!("{n}.png"))).unwrap();
        }
        w.app.open_path(&w.dir.join("a.md"));
        let (first, last) = (w.dir.join("0.png"), w.dir.join("11.png"));
        let made = |w: &Window, p: &Path| w.app.pictures.made.get(p).is_some_and(|p| p.texture.is_some());
        until(&mut w, |w| made(w, &first) && w.app.pictures.made.values().all(|p| p.size.is_some() && !p.pending));
        assert!(!made(&w, &last));
        w.app.sync_preview = Some(1.0);
        until(&mut w, |w| made(w, &last));
        let _ = std::fs::remove_dir_all(&w.dir);
    }
}
