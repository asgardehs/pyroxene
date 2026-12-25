//! Supporting notes (FEATURES.md 2c): the notes a document lists under `supporting-notes` become a
//! companion document in the same template, compiled first and attached to the main PDF, the way
//! `md2typ.py` supplied a paper's research notes. Without the key, notes stay in Pyroxene.
//!
//! The key is a list of notes, relative to the note's folder:
//! ```yaml
//! supporting-notes: [research/Grid.md, research/Costs.md]
//! ```
//! or a map, whose other keys replace the main note's fields on the companion's cover, plus an
//! `intro` in Markdown before the first note:
//! ```yaml
//! supporting-notes:
//!   notes: [research/Grid.md, research/Costs.md]
//!   subtitle: Working notes behind the paper
//!   intro: These are the working notes behind the paper.
//! ```
//! The companion inherits the main note's fields, with the title "Supporting Notes". Each note is a
//! section headed by its title (its front matter `title`, else its first heading, else its file
//! name), after a small line giving its date and file. The note's own first heading becomes that
//! section, so its `##` headings sit right under it, as `==`.

use std::path::{Path, PathBuf};

use yaml_rust2::Yaml;

use super::export::{folder_prefix, leading_title};
use super::front_matter::{self, scalar_text};
use super::writer::{self, esc, str_lit, TypstOptions};

pub const KEY: &str = "supporting-notes";

/// The companion's title, unless the map form gives one.
pub const TITLE: &str = "Supporting Notes";

#[derive(Debug)]
pub struct Supporting {
    /// The notes: as written in the front matter, and as full paths.
    pub notes: Vec<(String, PathBuf)>,
    /// Fields that replace the main note's on the companion's cover (the map form).
    pub fields: Vec<(String, Yaml)>,
    /// Markdown before the first note.
    pub intro: Option<String>,
}

impl Supporting {
    /// The folders the notes are in, which Typst's root has to take in for their images.
    pub fn folders(&self) -> Vec<PathBuf> {
        let mut out: Vec<PathBuf> = Vec::new();
        for (_, p) in &self.notes {
            if let Some(d) = p.parent().map(Path::to_path_buf) {
                if !out.contains(&d) {
                    out.push(d);
                }
            }
        }
        out
    }
}

fn note_list(v: &Yaml, dir: &Path) -> Result<Vec<(String, PathBuf)>, String> {
    let Yaml::Array(items) = v else { return Err(format!("{KEY} takes a list of notes.")) };
    items
        .iter()
        .map(|i| scalar_text(i).map(|s| (s.clone(), dir.join(&s))).ok_or_else(|| format!("{KEY} lists notes by their file names.")))
        .collect()
}

/// The notes a note lists, as they're written. Nothing is read from the disk, and a mistake in the front
/// matter is left for the export to report.
pub fn listed(md: &str) -> Vec<String> {
    let read = front_matter::read(md).and_then(|f| read(&f, Path::new("")));
    read.ok().flatten().map(|s| s.notes.into_iter().map(|(written, _)| written).collect()).unwrap_or_default()
}

/// The `supporting-notes` key of a note in the folder `dir`, if it has one.
pub fn read(fields: &[(String, Yaml)], dir: &Path) -> Result<Option<Supporting>, String> {
    let Some((_, v)) = fields.iter().find(|(k, _)| k == KEY) else { return Ok(None) };
    let s = match v {
        Yaml::Hash(h) => {
            let mut s = Supporting { notes: Vec::new(), fields: Vec::new(), intro: None };
            let mut has_notes = false;
            for (k, v) in h {
                match scalar_text(k).as_deref() {
                    Some("notes") => {
                        s.notes = note_list(v, dir)?;
                        has_notes = true;
                    }
                    Some("intro") => s.intro = scalar_text(v),
                    Some(k) => s.fields.push((k.to_string(), v.clone())),
                    None => {}
                }
            }
            if !has_notes {
                return Err(format!("{KEY} needs a list of notes under notes:"));
            }
            s
        }
        list => Supporting { notes: note_list(list, dir)?, fields: Vec::new(), intro: None },
    };
    Ok(Some(s))
}

/// Where the companion goes: next to the note, as `<note> - Supporting Notes`. The export gives
/// it its `.typ` and `.pdf` endings.
pub fn companion_of(note: &Path) -> PathBuf {
    let stem = note.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    note.with_file_name(format!("{stem} - {TITLE}.md"))
}

/// The companion's body: the intro, then one section per note. `dir` is the main note's folder,
/// where the companion is written.
pub fn body(s: &Supporting, dir: &Path, options: &TypstOptions) -> Result<String, String> {
    let mut out = String::new();
    if let Some(intro) = &s.intro {
        out.push_str(&writer::to_typst(intro, options));
        out.push('\n');
    }
    for (written, path) in &s.notes {
        let md = std::fs::read_to_string(path).map_err(|e| format!("Couldn't read the supporting note {written}: {e}"))?;
        let fields = front_matter::read(&md).map_err(|e| format!("{written}: {e}"))?;
        let field = |k: &str| fields.iter().find(|(n, _)| n == k).and_then(|(_, v)| scalar_text(v));
        let (h1, before, after) = leading_title(&md);
        let stem = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        let title = field("title").or(h1.clone()).unwrap_or(stem);
        // the section heading takes the place of the note's own first heading
        let text = if h1.is_some() { format!("{before}{after}") } else { preview_body(&md) };
        let note_dir = path.parent().unwrap_or(dir);
        // the note's own `#` heading is the section, so its `##` headings sit right under it as
        // `==`, the way md2typ.py's output did: no shift beyond the main note's
        let opts = TypstOptions {
            page_break_before: Vec::new(),
            image_dir: folder_prefix(dir, note_dir),
            ..options.clone()
        };
        let dated = field("date").map(|d| format!("Note dated {} · ", esc(&d))).unwrap_or_default();
        out.push_str(&format!(
            "#pagebreak(weak: true)\n= {}\n#text(size: 0.85em)[{dated}Source: #raw({})]\n\n",
            esc(&title),
            str_lit(written)
        ));
        out.push_str(&writer::to_typst(&text, &opts));
        out.push('\n');
    }
    Ok(out)
}

fn preview_body(md: &str) -> String {
    crate::preview::strip_front_matter(md).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fm(md: &str) -> Vec<(String, Yaml)> {
        front_matter::read(md).unwrap()
    }

    #[test]
    fn the_key_is_a_list_or_a_map() {
        let dir = Path::new("/notes");
        assert!(read(&fm("---\ntitle: T\n---\n"), dir).unwrap().is_none(), "without the key, notes stay in Pyroxene");
        let s = read(&fm("---\nsupporting-notes: [research/a.md, b.md]\n---\n"), dir).unwrap().unwrap();
        assert_eq!(s.notes, [("research/a.md".to_string(), dir.join("research/a.md")), ("b.md".to_string(), dir.join("b.md"))]);
        assert_eq!(s.folders(), [dir.join("research"), dir.to_path_buf()]);
        let s = read(&fm("---\nsupporting-notes:\n  notes: [a.md]\n  subtitle: Behind it\n  intro: The *notes*.\n---\n"), dir)
            .unwrap()
            .unwrap();
        assert_eq!((s.notes.len(), s.fields.len(), s.intro.as_deref()), (1, 1, Some("The *notes*.")));
        assert_eq!(s.fields[0].0, "subtitle");
    }

    #[test]
    fn a_key_that_cant_be_used_is_explained() {
        let err = |md: &str| read(&fm(md), Path::new("/n")).unwrap_err();
        assert!(err("---\nsupporting-notes: a.md\n---\n").contains("a list of notes"));
        assert!(err("---\nsupporting-notes:\n  intro: x\n---\n").contains("under notes:"));
        assert!(err("---\nsupporting-notes: [{a: b}]\n---\n").contains("file names"));
    }

    #[test]
    fn the_companion_sits_next_to_the_note() {
        assert_eq!(companion_of(Path::new("/n/Paper.md")), Path::new("/n/Paper - Supporting Notes.md"));
    }

    #[test]
    fn each_note_is_a_section_with_its_headings_under_it() {
        let dir = std::env::temp_dir().join(format!("pyroxene-supporting-body-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("research")).unwrap();
        std::fs::write(dir.join("research").join("Grid.md"), "---\ndate: 2026-10-20\n---\n# Regional Grid\n\nText.\n\n## Rates\n\n![Map](figs/map.svg)\n").unwrap();
        std::fs::write(dir.join("Costs.md"), "---\ntitle: Building Costs\n---\nNo heading here.\n").unwrap();
        std::fs::write(dir.join("plain.md"), "Just text.\n").unwrap();
        let s = Supporting {
            notes: ["research/Grid.md", "Costs.md", "plain.md"].iter().map(|n| (n.to_string(), dir.join(n))).collect(),
            fields: Vec::new(),
            intro: Some("Read *these*.".into()),
        };
        let typ = body(&s, &dir, &TypstOptions::default());
        let missing = body(&Supporting { notes: vec![("gone.md".into(), dir.join("gone.md"))], fields: Vec::new(), intro: None }, &dir, &TypstOptions::default());
        let _ = std::fs::remove_dir_all(&dir);
        let typ = typ.unwrap();
        assert!(typ.starts_with("Read #emph[these]"), "{typ}");
        assert!(typ.contains("= Regional Grid\n#text(size: 0.85em)[Note dated 2026-10-20 · Source: #raw(\"research/Grid.md\")]"), "{typ}");
        assert!(!typ.contains("= Regional Grid\n\n"), "the note's own heading isn't repeated: {typ}");
        assert!(typ.contains("\n== Rates\n"), "its headings sit under its section: {typ}");
        assert!(typ.contains("image(\"research/figs/map.svg\""), "images keep their way home: {typ}");
        assert!(typ.contains("= Building Costs\n#text(size: 0.85em)[Source: #raw(\"Costs.md\")]"), "{typ}");
        assert!(typ.contains("= plain\n"), "a note without a title takes its file name: {typ}");
        assert!(missing.unwrap_err().contains("Couldn't read the supporting note gone.md"));
    }
}
