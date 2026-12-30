//! Templates for new notes (FEATURES.md 9c): a note with blanks in it, in Jinja's syntax, which
//! `minijinja` fills in. They're the `.md.j2` files in `templates/notes/` in the open folder, then in
//! Pyroxene's own template folder. When two have the same file name, the project's wins.
//!
//! A template can start with a block for Pyroxene, which isn't part of the note:
//!
//! ```text
//! ---
//! pyroxene:
//!   name: Observation                       # in the list; else the file's name
//!   folder: 2-Notes                         # in the open folder; else beside the current note
//!   file: "{{ date }} {{ title }}"          # the note's file name; else its title
//!   ask:
//!     area: [paint, water]                  # one of these, the first unless another is picked
//!     raised: "{{ date }}"                  # text, already filled in
//!     asset: { hint: The machine's name }   # text, with a hint while it's empty
//!     due:                                  # text
//! ---
//! ```
//!
//! What Pyroxene fills in itself is in `Given`. Any other blank the template uses is asked for, in `ask`
//! or not. The cursor goes where `{{ cursor }}` is, or else in the first empty section or list item.

use crate::folder::check_name;
use crate::preview::strip_front_matter;
use crate::publish::front_matter::{self, scalar_text};
use crate::publish::library::Place;
use minijinja::syntax::SyntaxConfig;
use minijinja::value::ValueKind;
use minijinja::{Environment, Value};
use std::collections::{BTreeMap, HashSet};
use std::ops::Range;
use std::path::{Path, PathBuf};
use yaml_rust2::{Yaml, YamlLoader};

/// What a template file's name ends with.
pub const ENDING: &str = ".md.j2";

/// How much work a template may do. A real one uses a few hundred.
const FUEL: u64 = 1_000_000;

/// Stands where `{{ cursor }}` was until the note is finished. No text uses this character.
const CURSOR: char = '\u{E0F5}';

/// The blanks Pyroxene fills in itself. A template can still ask for one, with its own value as the default.
const GIVEN: [&str; 4] = ["date", "time", "note", "cursor"];

/// What a new template starts as. It works as it is, and its comments say how to write one.
const NEW: &str = include_str!("note_templates/new.md.j2");

/// Something to ask for before the note is made.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Question {
    /// The blank it fills
    pub name: String,
    /// The only answers there are, if there are any
    pub choices: Vec<String>,
    /// Shown while the answer is empty
    pub hint: String,
    /// The answer to start with. It can use what Pyroxene fills in.
    default: String,
}

impl Question {
    /// Its name as a label: `part_of` is "Part of".
    pub fn label(&self) -> String {
        let words = self.name.replace('_', " ");
        let mut letters = words.chars();
        letters.next().map(|c| c.to_uppercase().chain(letters).collect()).unwrap_or_default()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Template {
    pub name: String,
    folder: Option<String>,
    file: String,
    questions: Vec<Question>,
    body: String,
    /// The lines above `body` in the template's file, so an error can name the right one
    above: usize,
}

/// A template in the list. One with a mistake in it is listed too, with what's wrong.
#[derive(Clone, Debug)]
pub struct Listed {
    pub name: String,
    pub path: PathBuf,
    pub place: Place,
    pub template: Result<Template, String>,
}

/// The project's note templates, inside the open folder.
pub fn project_dir(folder: &Path) -> PathBuf {
    crate::publish::library::project_dir(folder).join("notes")
}

/// Makes a template called `name` in a folder of note templates, to be changed from there. One that's there
/// already is never touched.
pub fn create_template(dir: &Path, name: &str) -> Result<PathBuf, String> {
    use std::io::Write;
    let name = name.trim();
    let name = name.strip_suffix(ENDING).unwrap_or(name);
    if name.is_empty() {
        return Err("Type a name".into());
    }
    check_name(name)?;
    let path = dir.join(format!("{name}{ENDING}"));
    if std::fs::symlink_metadata(&path).is_ok() {
        return Err(format!("There's already a template in {}", crate::folder::name_of(&path)));
    }
    let make = || {
        std::fs::create_dir_all(dir)?;
        std::fs::File::create_new(&path)?.write_all(NEW.replacen("NAME", &yaml_text(name), 1).as_bytes())
    };
    make().map_err(|e| format!("Couldn't make {}: {e}", path.display()))?;
    Ok(path)
}

/// Every note template, by name. `own` is Pyroxene's own template folder.
pub fn list(project: Option<&Path>, own: Option<&Path>) -> Vec<Listed> {
    let dirs = [(project.map(project_dir), Place::Project), (own.map(|o| o.join("notes")), Place::Own)];
    let mut out: Vec<(String, Listed)> = Vec::new();
    for (dir, place) in dirs {
        for path in dir.and_then(|d| std::fs::read_dir(d).ok()).into_iter().flatten().flatten().map(|e| e.path()) {
            let file = crate::folder::name_of(&path);
            let key = file.to_lowercase();
            let Some(stem) = key.ends_with(ENDING).then(|| &file[..file.len() - ENDING.len()]) else { continue };
            if stem.is_empty() || !path.is_file() || out.iter().any(|(k, _)| *k == key) {
                continue;
            }
            let template = crate::app::read_text(&path).map_err(|e| e.to_string()).and_then(|(t, _)| Template::parse(stem, &t));
            let name = template.as_ref().map_or(stem, |t| &t.name).to_string();
            out.push((key, Listed { name, path, place, template }));
        }
    }
    out.sort_by_cached_key(|(key, t)| (t.name.to_lowercase(), key.clone()));
    out.into_iter().map(|(_, t)| t).collect()
}

impl Template {
    /// Reads a template. `stem` is its file's name without the ending.
    pub fn parse(stem: &str, text: &str) -> Result<Self, String> {
        let text = text.replace("\r\n", "\n");
        let (header, body) = split_header(&text);
        let above = header.matches('\n').count();
        let mut t = Template { name: stem.into(), folder: None, file: "{{ title }}".into(), questions: Vec::new(), body: body.into(), above };
        let mut asked = Vec::new();
        for (key, value) in read_header(header)? {
            let text = || scalar_text(&value).ok_or_else(|| format!("{key}: has to be text"));
            match key.as_str() {
                "name" => t.name = text()?,
                "folder" => t.folder = Some(text()?),
                "file" => t.file = text()?,
                "ask" => asked = questions(&value)?,
                _ => return Err(format!("\"{key}\" isn't something Pyroxene knows. It knows name, folder, file and ask.")),
            }
        }

        let env = engine();
        let folder = t.folder.clone().unwrap_or_default();
        let mut used = HashSet::new();
        for (what, source) in [("file: ", &t.file), ("folder: ", &folder)] {
            used.extend(blanks(&env, source).map_err(|e| format!("{what}{}", explain(&e, None)))?);
        }
        used.extend(blanks(&env, &t.body).map_err(|e| explain(&e, Some(above)))?);
        for q in &asked {
            let other = blanks(&env, &q.default).map_err(|e| format!("{}: {}", q.name, explain(&e, None)))?;
            if let Some(b) = other.iter().find(|b| !["date", "time", "note"].contains(&b.as_str())) {
                return Err(format!("{}: starts as {{{{ {b} }}}}, but only date, time and note are known by then", q.name));
            }
        }

        // the title first, then `ask`'s order, then the order the others come in
        asked.retain(|q| used.contains(&q.name));
        let all = format!("{}\n{folder}\n{}", t.file, t.body);
        let mut rest: Vec<&String> = used.iter().filter(|u| !GIVEN.contains(&u.as_str()) && asked.iter().all(|q| q.name != **u)).collect();
        rest.sort_by_key(|u| (first_use(&all, u), u.as_str()));
        asked.extend(rest.into_iter().map(|u| Question { name: u.clone(), ..Default::default() }));
        asked.sort_by_key(|q| q.name != "title");
        t.questions = asked;
        Ok(t)
    }
}

/// The block for Pyroxene (nothing if there is none), and the note.
fn split_header(text: &str) -> (&str, &str) {
    let rest = strip_front_matter(text);
    let block = &text[..text.len() - rest.len()];
    // by its first line, so that a mistake in it is reported and it can't end up in the note
    let first = block.lines().skip(1).find(|l| !l.trim().is_empty() && !l.starts_with('#'));
    if !first.is_some_and(|l| l.starts_with("pyroxene:")) {
        return ("", text);
    }
    text.split_at(text.len() - rest.trim_start_matches('\n').len())
}

/// What's in a template besides the note's own text, by bytes and in order: for the editor's colours and
/// the spell checker. A template that's being typed has mistakes in it, so nothing here is one.
pub struct Parts {
    /// The block for Pyroxene and the note's own front matter.
    pub front: Vec<Range<usize>>,
    /// The tags, also those in the front matter.
    pub tags: Vec<(Range<usize>, Tag)>,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Tag {
    /// `{{ title }}`
    Blank,
    /// `{% if about %}`
    Statement,
    /// `{# for whoever reads the template #}`
    Comment,
}

pub fn parts(text: &str) -> Parts {
    let (header, body) = split_header(text);
    // one left open in the block for Pyroxene doesn't reach into the note
    let mut tags = tags(header, 0);
    let in_header = tags.len();
    tags.extend(self::tags(body, header.len()));

    // the note starts below any comments, because they aren't in it
    let mut start = header.len();
    for (at, tag) in &tags[in_header..] {
        if *tag != Tag::Comment || !text[start..at.start].trim().is_empty() {
            break;
        }
        start = at.end;
    }
    start += text[start..].len() - text[start..].trim_start().len();
    let own = text[start..].len() - strip_front_matter(&text[start..]).len();
    Parts { front: [0..header.len(), start..start + own].into_iter().filter(|r| !r.is_empty()).collect(), tags }
}

/// The tags in a piece of a template that starts at byte `offset`. One that isn't closed ends with its line.
fn tags(text: &str, offset: usize) -> Vec<(Range<usize>, Tag)> {
    let mut out = Vec::new();
    let mut at = 0;
    // once a comment isn't closed, no later one is either, so the rest of the file isn't read for each of them
    let mut comments_close = true;
    while let Some(start) = text[at..].find('{').map(|i| at + i) {
        let (tag, close) = match text.as_bytes().get(start + 1) {
            Some(b'{') => (Tag::Blank, "}}"),
            Some(b'%') => (Tag::Statement, "%}"),
            Some(b'#') => (Tag::Comment, "#}"),
            _ => {
                at = start + 1;
                continue;
            }
        };
        let inside = &text[start + 2..];
        let end = if tag != Tag::Comment {
            closing(inside, close)
        } else if comments_close {
            inside.find(close)
        } else {
            None
        };
        comments_close &= tag != Tag::Comment || end.is_some();
        at = match end {
            Some(end) => start + 2 + end + close.len(),
            None => start + text[start..].find('\n').unwrap_or(text.len() - start),
        };
        out.push((offset + start..offset + at, tag));
    }
    out
}

/// Where a tag closes, which isn't inside quotes: `{{ "}}" }}`. It gives up after `LONGEST_TAG` bytes, so
/// a file full of tags that never close isn't read to its end for each of them.
fn closing(inside: &str, close: &str) -> Option<usize> {
    const LONGEST_TAG: usize = 2000;
    let mut quote = None;
    let mut chars = inside.char_indices();
    while let Some((i, c)) = chars.next().filter(|(i, _)| *i < LONGEST_TAG) {
        match quote {
            Some(_) if c == '\\' => {
                chars.next();
            }
            Some(q) if c == q => quote = None,
            Some(_) => {}
            None if inside[i..].starts_with(close) => return Some(i),
            // the next tag, so this one is still being typed
            None if ["{{", "{%", "{#"].iter().any(|open| inside[i..].starts_with(open)) => return None,
            None if c == '"' || c == '\'' => quote = Some(c),
            None => {}
        }
    }
    None
}

fn read_header(header: &str) -> Result<Vec<(String, Yaml)>, String> {
    let mut out = Vec::new();
    for (key, value) in front_matter::read(header)? {
        match value {
            _ if key != "pyroxene" => return Err(format!("\"{key}\" is in the block for Pyroxene. The note's own front matter goes in a block below it.")),
            Yaml::Hash(h) => out = h.into_iter().filter_map(|(k, v)| Some((scalar_text(&k)?, v))).collect(),
            Yaml::Null => {}
            _ => return Err("pyroxene: has to have key: value lines under it".into()),
        }
    }
    Ok(out)
}

fn questions(ask: &Yaml) -> Result<Vec<Question>, String> {
    let map = match ask {
        Yaml::Hash(h) => h,
        Yaml::Null => return Ok(Vec::new()),
        _ => return Err("ask: has to have key: value lines under it".into()),
    };
    let mut out = Vec::new();
    for (name, value) in map {
        let Some(name) = scalar_text(name) else { continue };
        let choices = |v: &Yaml| -> Result<Vec<String>, String> {
            let list: Option<Vec<String>> = v.as_vec().and_then(|v| v.iter().map(scalar_text).collect());
            list.filter(|l| !l.is_empty()).ok_or_else(|| format!("{name}: its choices have to be a list, such as [open, closed]"))
        };
        let text = |v: &Yaml| match v {
            Yaml::Null => Ok(String::new()),
            v => scalar_text(v).ok_or_else(|| format!("{name}: has to be text, or a list of choices")),
        };
        let mut q = Question { name: name.clone(), ..Default::default() };
        match value {
            Yaml::Array(_) => q.choices = choices(value)?,
            Yaml::Hash(h) => {
                for (k, v) in h {
                    match scalar_text(k).as_deref() {
                        Some("choices") => q.choices = choices(v)?,
                        Some("default") => q.default = text(v)?,
                        Some("hint") => q.hint = text(v)?,
                        k => return Err(format!("{name}: \"{}\" isn't something Pyroxene knows. It knows choices, default and hint.", k.unwrap_or_default())),
                    }
                }
            }
            v => q.default = text(v)?,
        }
        if let (Some(first), true) = (q.choices.first(), q.default.is_empty()) {
            q.default = first.clone();
        }
        out.push(q);
    }
    Ok(out)
}

fn engine() -> Environment<'static> {
    let mut env = Environment::new();
    // a line with only a {% tag %} on it leaves nothing in the note
    if let Ok(syntax) = SyntaxConfig::builder().trim_blocks(true).lstrip_blocks(true).keep_trailing_newline(true).build() {
        env.set_syntax(syntax);
    }
    env.set_fuel(Some(FUEL));
    env.add_filter("yaml", yaml);
    env.add_filter("yaml_list", |v: &Value| format!("[{}]", items(v).iter().map(|i| yaml_text(i)).collect::<Vec<_>>().join(", ")));
    env.add_filter("link", |v: &Value| items(v).iter().map(|i| format!("[[{i}]]")).collect::<Vec<_>>().join(", "));
    env
}

/// The blanks a piece of a template has.
fn blanks(env: &Environment, source: &str) -> Result<HashSet<String>, minijinja::Error> {
    let mut found = env.template_from_str(source)?.undeclared_variables(false);
    // functions such as `range` count as blanks too
    found.retain(|f| env.globals().all(|(name, _)| name != f));
    Ok(found)
}

/// Where a blank is first used, going by whole words.
fn first_use(text: &str, name: &str) -> usize {
    let word = |c: char| c.is_alphanumeric() || c == '_';
    let whole = |at: usize| !text[..at].ends_with(word) && !text[at + name.len()..].starts_with(word);
    let inside = |at: usize| text[..at].rfind(['{', '}']).is_some_and(|b| text[b..].starts_with('{'));
    text.match_indices(name).map(|(at, _)| at).find(|&at| whole(at) && inside(at)).unwrap_or(usize::MAX)
}

/// A template's mistake in words. `above` is given when its line number means something to the reader.
fn explain(e: &minijinja::Error, above: Option<usize>) -> String {
    let what = match e.detail() {
        Some(d) => d.to_string(),
        None => e.kind().to_string(),
    };
    match (above, e.line()) {
        (Some(above), Some(line)) => format!("Line {}: {what}", above + line),
        _ => what,
    }
}

/// `{{ x | yaml }}`: a value for front matter, in quotes only if it needs them. A list stays one.
fn yaml(v: &Value) -> String {
    match v.kind() {
        ValueKind::Seq => format!("[{}]", items(v).iter().map(|i| yaml_text(i)).collect::<Vec<_>>().join(", ")),
        _ => yaml_text(&v.to_string()),
    }
}

fn yaml_text(s: &str) -> String {
    let is_text = |y: Option<&Yaml>| y == Some(&Yaml::String(s.into()));
    // in a list too, where a comma or bracket matters
    let plain = || YamlLoader::load_from_str(&format!("a: {s}\nb: [{s}]\n")).is_ok_and(|d| d.first().is_some_and(|d| is_text(Some(&d["a"])) && d["b"].as_vec().is_some_and(|b| b.len() == 1 && is_text(b.first()))));
    if s.is_empty() || s.contains(CURSOR) || !s.contains('\n') && plain() {
        return s.into();
    }
    let mut out = String::from('"');
    for c in s.chars() {
        match c {
            '"' | '\\' => out.extend(['\\', c]),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out + "\""
}

/// The entries of a list, or of text with commas between them.
fn items(v: &Value) -> Vec<String> {
    let all: Vec<String> = match v.kind() {
        ValueKind::Seq => v.try_iter().map(|i| i.map(|i| i.to_string()).collect()).unwrap_or_default(),
        _ => v.to_string().split(',').map(str::to_string).collect(),
    };
    all.iter().map(|i| i.trim().to_string()).filter(|i| !i.is_empty()).collect()
}

/// What Pyroxene fills in: `{{ date }}` (2026-12-24), `{{ time }}` (14:32), and the note that was open as
/// `{{ note.title }}`, `{{ note.file }}` (its file name, which links use) and its front matter.
#[derive(Clone, Debug)]
pub struct Given {
    date: String,
    time: String,
    note: Value,
}

impl Given {
    /// `note` is the open note's file and text.
    pub fn now(note: Option<(&Path, &str)>) -> Self {
        let now = chrono::Local::now();
        Self::at(&now.format("%Y-%m-%d").to_string(), &now.format("%H:%M").to_string(), note)
    }

    fn at(date: &str, time: &str, note: Option<(&Path, &str)>) -> Self {
        let mut map = BTreeMap::new();
        if let Some((path, text)) = note {
            let file = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
            map.insert("title".to_string(), Value::from(&file));
            map.extend(front_matter::read(text).unwrap_or_default().iter().map(|(k, v)| (k.clone(), value(v))));
            map.insert("file".into(), Value::from(&file));
        }
        Given { date: date.into(), time: time.into(), note: Value::from(map) }
    }
}

/// Front matter for a template. Numbers are as they were written.
fn value(y: &Yaml) -> Value {
    match y {
        Yaml::Array(a) => a.iter().map(value).collect(),
        Yaml::Hash(h) => Value::from(h.iter().filter_map(|(k, v)| Some((scalar_text(k)?, value(v)))).collect::<BTreeMap<_, _>>()),
        Yaml::Boolean(b) => Value::from(*b),
        y => Value::from(scalar_text(y).unwrap_or_default()),
    }
}

/// A template being filled in.
#[derive(Clone, Debug)]
pub struct Form {
    template: Template,
    given: Given,
    /// The open folder
    root: PathBuf,
    /// Where the note goes if the template doesn't say
    beside: PathBuf,
    /// One for each of `questions`
    pub answers: Vec<String>,
    /// Why the note couldn't be made
    pub problem: Option<String>,
}

impl Form {
    pub fn new(template: Template, given: Given, root: PathBuf, beside: PathBuf, title: &str) -> Self {
        let mut form = Form { template, given, root, beside, answers: Vec::new(), problem: None };
        let start = |q: &Question| if q.name == "title" && !title.is_empty() { title.into() } else { form.render(&q.default).unwrap_or_default() };
        form.answers = form.template.questions.iter().map(start).collect();
        form
    }

    pub fn name(&self) -> &str {
        &self.template.name
    }

    /// The questions, each with its answer.
    pub fn questions(&mut self) -> impl Iterator<Item = (&Question, &mut String)> {
        self.template.questions.iter().zip(&mut self.answers)
    }

    fn render(&self, source: &str) -> Result<String, minijinja::Error> {
        let mut all = BTreeMap::from([
            ("date", Value::from(&self.given.date)),
            ("time", Value::from(&self.given.time)),
            ("note", self.given.note.clone()),
            ("cursor", Value::from(CURSOR.to_string())),
        ]);
        all.extend(self.template.questions.iter().zip(&self.answers).map(|(q, a)| (q.name.as_str(), Value::from(a.trim()))));
        engine().render_str(source, Value::from(all))
    }

    /// Whether the title is still to be typed.
    pub fn needs_title(&self) -> bool {
        self.template.questions.iter().zip(&self.answers).any(|(q, a)| q.name == "title" && a.trim().is_empty())
    }

    /// The folder the note goes in, and its name without the ending.
    fn place(&self) -> Result<(PathBuf, String), String> {
        let mut dir = self.beside.clone();
        if let Some(folder) = &self.template.folder {
            let folder = self.render(folder).map_err(|e| format!("folder: {}", explain(&e, None)))?;
            dir = self.root.clone();
            // `check_name` refuses "." and "..", so the note can't end up outside the open folder
            for part in folder.trim().split('/').filter(|_| !folder.trim().is_empty()) {
                if part.trim().is_empty() {
                    return Err(format!("The template's folder has to be one in the open folder, and it's \"{}\"", folder.trim()));
                }
                check_name(part.trim()).map_err(|e| format!("The folder {folder}: {e}"))?;
                dir.push(part.trim());
            }
        }
        let name = self.render(&self.template.file).map_err(|e| format!("file: {}", explain(&e, None)))?.replace(CURSOR, "");
        let name = name.trim();
        let name = name.strip_suffix(".md").unwrap_or(name);
        if name.is_empty() {
            return Err("The note has no file name yet".into());
        }
        check_name(name)?;
        Ok((dir, name.into()))
    }

    /// Where the note will be, from the open folder: `2-Notes/Oven drift 2.md`.
    pub fn target(&self) -> Result<String, String> {
        let (dir, name) = self.place()?;
        let path = free_path(&dir, &name).ok_or("There are too many notes with this name")?;
        Ok(path.strip_prefix(&self.root).unwrap_or(&path).display().to_string().replace('\\', "/"))
    }

    /// The note's text, and where the cursor goes in it (in characters).
    pub fn text(&self) -> Result<(String, usize), String> {
        finish(&self.render(&self.template.body).map_err(|e| explain(&e, Some(self.template.above)))?)
    }

    /// Makes the note. Returns its file and where the cursor goes. A file that's already there is never
    /// touched: the note gets the next free name.
    pub fn create(&self) -> Result<(PathBuf, usize), String> {
        use std::io::Write;
        let (text, cursor) = self.text()?;
        let (dir, name) = self.place()?;
        std::fs::create_dir_all(&dir).map_err(|e| format!("Couldn't make the folder {}: {e}", dir.display()))?;
        loop {
            let path = free_path(&dir, &name).ok_or("There are too many notes with this name")?;
            let failed = |e: std::io::Error| format!("Couldn't make {}: {e}", path.display());
            let mut file = match std::fs::File::create_new(&path) {
                // another program was quicker
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                made => made.map_err(failed)?,
            };
            if let Err(e) = file.write_all(text.as_bytes()) {
                drop(file);
                let _ = std::fs::remove_file(&path);
                return Err(failed(e));
            }
            return Ok((path, cursor));
        }
    }
}

/// `name.md` in `dir`, or `name 2.md` and so on if that's taken.
fn free_path(dir: &Path, name: &str) -> Option<PathBuf> {
    let numbered = |n: u32| dir.join(if n == 1 { format!("{name}.md") } else { format!("{name} {n}.md") });
    (1..10_000).map(numbered).find(|p| std::fs::symlink_metadata(p).is_err())
}

/// Tidies a filled-in note, and finds where the cursor goes.
fn finish(rendered: &str) -> Result<(String, usize), String> {
    let note = rendered.trim_start_matches('\n').trim_end();
    let body = strip_front_matter(note);
    let (front, body) = note.split_at(note.len() - body.len());
    // `due: {{ due }}` leaves a space behind when there's no answer. Below the front matter only one space
    // goes, because two are a line break, and the one after an empty list item's marker is needed.
    let one_less = |l: &str| l.strip_suffix(' ').filter(|r| !r.ends_with(' ') && !is_empty_item(r)).map_or(l.len(), str::len);
    let mut text: String = front.lines().flat_map(|l| [l.trim_end(), "\n"]).collect();
    text.extend(body.lines().flat_map(|l| [&l[..one_less(l)], "\n"]));
    let marked = text.chars().position(|c| c == CURSOR);
    text.retain(|c| c != CURSOR);
    front_matter::read(&text)?;
    let mut cursor = marked.unwrap_or_else(|| first_gap(&text));
    if marked.is_none() {
        let at = text.char_indices().nth(cursor).map_or(text.len(), |(b, _)| b);
        // `- [ ]text` isn't a checkbox, nor `-text` a list item
        if is_empty_item(text[..at].lines().last().unwrap_or_default()) && !text[..at].ends_with([' ', '\n']) {
            text.insert(at, ' ');
            cursor += 1;
        }
    }
    Ok((text, cursor))
}

/// Whether a line is a list item with nothing in it yet.
fn is_empty_item(line: &str) -> bool {
    matches!(line.trim(), "-" | "*" | "+" | "- [ ]" | "* [ ]" | "+ [ ]")
}

/// The first place that's waiting to be written in: under a heading with nothing below it, or in an empty
/// list item. Otherwise the end.
fn first_gap(text: &str) -> usize {
    let level = |l: &str| Some(l.chars().take_while(|c| *c == '#').count()).filter(|n| (1..=6).contains(n) && l[*n..].starts_with([' ', '\t']));
    let front = text.len() - strip_front_matter(text).len();
    let mut at = text[..front].chars().count();
    let lines: Vec<&str> = text[front..].split_inclusive('\n').collect();
    let mut code = false;
    for (i, line) in lines.iter().enumerate() {
        let end = at + line.chars().count();
        let bare = line.trim();
        if bare.starts_with("```") || bare.starts_with("~~~") {
            code = !code;
        } else if !code {
            if is_empty_item(line) {
                return at + line.trim_end_matches('\n').chars().count();
            }
            if let Some(this) = level(line) {
                let next = lines[i + 1..].iter().find(|l| !l.trim().is_empty());
                if next.is_none_or(|n| level(n).is_some_and(|n| n <= this)) {
                    return end;
                }
            }
        }
        at = end;
    }
    at
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_util::link_folder;

    #[test]
    fn the_parts_of_a_template_are_found() {
        let of = |text: &str| {
            let p = parts(text);
            let front: Vec<String> = p.front.iter().map(|r| text[r.clone()].to_string()).collect();
            (front, p.tags.iter().map(|(r, t)| (text[r.clone()].to_string(), *t)).collect::<Vec<_>>())
        };
        let (front, tags) = of("---\npyroxene:\n  file: \"{{ a }}\"\n---\n{# é\n---\n#}\n---\nb: {{ b }}\n---\n{%- if c -%}\n{{ \"}}\" ~ '\\'}}' }} {x} }}\n---\n");
        assert_eq!(front, ["---\npyroxene:\n  file: \"{{ a }}\"\n---\n", "---\nb: {{ b }}\n---\n"]);
        let want = [("{{ a }}", Tag::Blank), ("{# é\n---\n#}", Tag::Comment), ("{{ b }}", Tag::Blank), ("{%- if c -%}", Tag::Statement), ("{{ \"}}\" ~ '\\'}}' }}", Tag::Blank)];
        assert_eq!(tags, want.map(|(s, t)| (s.to_string(), t)));

        // without a block for Pyroxene, and with tags that aren't closed yet
        assert_eq!(of("---\na: b\n---\nText\n").0, ["---\na: b\n---\n"]);
        assert_eq!(of("Text\n---\na\n---\n").0, [""; 0]);
        let open = of("{{ a\nb {# c\n{{ d }}\n{% \"").1;
        assert_eq!(open.iter().map(|(s, _)| s.as_str()).collect::<Vec<_>>(), ["{{ a", "{# c", "{{ d }}", "{% \""]);
        for text in ["", "{", "{{", "{#", "---\n", "---\n{#", "é{{é"] {
            of(text);
        }
    }

    /// Only the tags of a file with thousands left open are read, not the whole file for each of them.
    #[test]
    fn many_open_tags_are_read_quickly() {
        for open in ["{{ '\n", "{# a\n", "{% a\n"] {
            let start = std::time::Instant::now();
            assert_eq!(parts(&open.repeat(50_000)).tags.len(), 50_000);
            assert!(start.elapsed().as_secs() < 1, "{open:?} took {:?}", start.elapsed());
        }
    }

    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("pyroxene-note-templates-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn form(template: &str, title: &str) -> Form {
        let given = Given::at("2026-12-24", "14:32", None);
        Form::new(Template::parse("test", template).unwrap(), given, "/notes".into(), "/notes/here".into(), title)
    }

    fn answer(f: &mut Form, name: &str, text: &str) {
        *f.questions().find(|(q, _)| q.name == name).unwrap_or_else(|| panic!("{name} isn't asked")).1 = text.into();
    }

    fn asked(f: &mut Form) -> Vec<(String, String)> {
        f.questions().map(|(q, a)| (q.name.clone(), a.clone())).collect()
    }

    /// The text with the cursor drawn in it.
    fn drawn(f: &Form) -> String {
        let (text, at) = f.text().unwrap();
        let at = text.char_indices().nth(at).map_or(text.len(), |(b, _)| b);
        format!("{}|{}", &text[..at], &text[at..])
    }

    const TASK: &str = "---\npyroxene:\n  name: Task\n  folder: Tasks/open\n  ask:\n    status: [todo, doing]\n    raised: \"{{ date }}\"\n    \
                        assets: { hint: Asset }\n    unused: x\n---\n\n---\ntype: task\ntitle: {{ title | yaml }}\nstatus: {{ status }}\nraised: {{ raised }}\n\
                        due: {{ due }}\nassets: {{ assets | yaml_list }}\n---\n\n{{ cursor }}\n\n## Log\n";

    #[test]
    fn a_template_asks_for_its_blanks_and_becomes_a_note() {
        let mut f = form(TASK, "");
        assert_eq!(f.name(), "Task");
        let want = [("title", ""), ("status", "todo"), ("raised", "2026-12-24"), ("assets", ""), ("due", "")];
        assert_eq!(asked(&mut f), want.map(|(a, b)| (a.to_string(), b.to_string())));
        assert!(f.needs_title());
        answer(&mut f, "title", " Fix pump ");
        assert!(!f.needs_title());
        assert_eq!(f.target().unwrap(), "Tasks/open/Fix pump.md");
        // nothing answered: no space after `due:`, and no link to nothing
        assert_eq!(drawn(&f), "---\ntype: task\ntitle: Fix pump\nstatus: todo\nraised: 2026-12-24\ndue:\nassets: []\n---\n\n|\n\n## Log\n");
        answer(&mut f, "assets", "Pump 1, Tank #3");
        answer(&mut f, "status", "doing");
        let (text, _) = f.text().unwrap();
        assert!(text.contains("assets: [Pump 1, \"Tank #3\"]\n") && text.contains("status: doing\n"), "{text}");
    }

    #[test]
    fn a_template_without_a_block_for_pyroxene_is_only_a_note() {
        let mut f = form("---\ntype: note\ntitle: {{ title }}\n---\r\n\r\nBy {{ who }} at {{ time }}", "Oven");
        assert_eq!(asked(&mut f), [("title".into(), "Oven".into()), ("who".into(), String::new())]);
        assert_eq!((f.name(), f.target().unwrap().as_str()), ("test", "here/Oven.md"));
        assert_eq!(drawn(&f), "---\ntype: note\ntitle: Oven\n---\n\nBy  at 14:32\n|");
    }

    /// The order they come in, whole words only: `area` is also part of `area_code`.
    #[test]
    fn other_blanks_are_asked_for_in_the_order_they_come() {
        let mut f = form("the zebra\n{{ zebra }} {{ area_code }}{% if mid %}{{ area }}{% endif %}{% for n in range(2) %}{{ n }}{% endfor %}\n", "");
        assert_eq!(asked(&mut f).iter().map(|(q, _)| q.as_str()).collect::<Vec<_>>(), ["title", "zebra", "area_code", "mid", "area"]);
    }

    #[test]
    fn the_open_note_can_fill_blanks() {
        let open = "---\ntitle: The pump\narea: paint\ntags: [a, b c]\nrevision: 1.0\n---\n";
        let given = Given::at("2026-12-24", "14:32", Some((Path::new("/notes/Pump 1.md"), open)));
        let t = "---\npyroxene:\n  ask:\n    area: \"{{ note.area }}\"\n---\n{{ area }} {{ note.title }} {{ note.file | link }} {{ note.tags | yaml }} {{ note.revision }} {{ note.nothing }}.\n";
        let f = Form::new(Template::parse("t", t).unwrap(), given, "/notes".into(), "/notes".into(), "x");
        assert_eq!(f.text().unwrap().0, "paint The pump [[Pump 1]] [a, b c] 1.0 .\n");
        // with no note open they're empty
        assert_eq!(form("{{ note.area }}{{ note.tags | yaml_list }}.\n", "x").text().unwrap().0, "[].\n");
    }

    #[test]
    fn yaml_quotes_only_what_needs_it() {
        for (text, want) in [
            ("Oven drift", "Oven drift"),
            ("2026-12-24", "2026-12-24"),
            ("Tank #3", "\"Tank #3\""),
            ("Oven: drift", "\"Oven: drift\""),
            ("3", "\"3\""),
            ("true", "\"true\""),
            ("a, b", "\"a, b\""),
            ("[x]", "\"[x]\""),
            ("say \"hi\" \\ bye: ", "\"say \\\"hi\\\" \\\\ bye: \""),
            ("- x", "\"- x\""),
            ("O'Brien", "O'Brien"),
            ("Prüfung", "Prüfung"),
            ("", ""),
        ] {
            let got = yaml_text(text);
            assert_eq!(got, want);
            let read = YamlLoader::load_from_str(&format!("a: {got}\nb: [x, {got}]")).unwrap();
            let back = [&read[0]["a"], &read[0]["b"][1]].map(|y| y.as_str().unwrap_or_default().to_string());
            assert!(text.is_empty() || back == [text, text], "{back:?}");
        }
    }

    #[test]
    fn the_cursor_goes_to_the_first_empty_place() {
        for (note, want) in [
            // the title has sections below it, so it isn't empty itself
            ("# T\n\n## Seen\n\n## Next\n", "# T\n\n## Seen\n|\n## Next\n"),
            ("# T\n\n## Seen\ntext\n\n## Next\n- [ ]\n- [ ]\n", "# T\n\n## Seen\ntext\n\n## Next\n- [ ] |\n- [ ]\n"),
            // typing right after the bracket wouldn't make a checkbox
            ("a\n- [ ] \n", "a\n- [ ] |\n"),
            ("a\n-", "a\n- |\n"),
            ("**By:** {{ nobody }}\nbreak  \nx {{ cursor }}", "**By:**\nbreak  \nx |\n"),
            ("# T\ntext\n", "# T\ntext\n|"),
            ("```\n# not a heading\n```\n#tag\n## Üb\n", "```\n# not a heading\n```\n#tag\n## Üb\n|"),
            // a comment in front matter isn't a heading
            ("---\n# a: b\nc: d\n---\ntext\n\n### E\n#### F\n", "---\n# a: b\nc: d\n---\ntext\n\n### E\n#### F\n|"),
            ("ü {{ cursor }}{{ cursor }}x\n", "ü |x\n"),
            ("text\n\n{{ cursor }}\n", "text\n\n|\n"),
        ] {
            assert_eq!(drawn(&form(note, "x")), want);
        }
    }

    #[test]
    fn mistakes_are_explained() {
        let wrong = |t: &str| Template::parse("t", t).unwrap_err();
        let block = |inner: &str| format!("---\npyroxene:\n{inner}\n---\ntext\n");
        // the line is the one in the file, with the block above counted
        assert!(wrong("---\npyroxene:\n  name: x\n---\n\none\n{{ two }\n").starts_with("Line 7: "), "{}", wrong("---\npyroxene:\n  name: x\n---\n\none\n{{ two }\n"));
        assert!(wrong("{{ a | nonsense }}{% if %}").starts_with("Line 1: "));
        assert!(wrong(&block("  nmae: x")).contains("\"nmae\""));
        assert!(wrong(&block("  ask: { a: { hnit: x } }")).contains("\"hnit\""));
        assert!(wrong(&block("  ask: { a: [] }")).contains("choices"));
        assert!(wrong(&block("  ask: { a: \"{{ title }}\" }")).contains("only date, time and note"));
        assert!(wrong(&block("  file: \"{{ x\"")).starts_with("file: "));
        assert!(wrong(&block("  name: [unclosed")).contains("isn't valid YAML"));
        assert!(wrong("---\npyroxene:\n  name: x\ntype: note\n---\ntext\n").contains("\"type\""));
        // these show only when the note is filled in
        assert!(form("one\n{{ title | nonsense }}\n", "x").text().unwrap_err().starts_with("Line 2: "));
        assert!(form("---\ntitle: {{ title }}\n---\n", "a: b: c").text().unwrap_err().contains("isn't valid YAML"));
    }

    /// A project's templates come with it from Git, so one that never ends must not hang the window.
    #[test]
    fn a_template_that_never_ends_is_stopped() {
        let f = form("{% for a in range(100000) %}{% for b in range(100000) %}x{% endfor %}{% endfor %}", "x");
        assert!(f.text().is_err());
    }

    #[test]
    fn a_note_stays_in_the_open_folder() {
        let target = |folder: &str, file: &str| form(&format!("---\npyroxene:\n  folder: \"{folder}\"\n  file: \"{file}\"\n---\ntext\n"), "x").target();
        assert_eq!(target("a/{{ date[:4] }}", "{{ title }}.md").unwrap(), "a/2026/x.md");
        assert_eq!(target("", "v1.2").unwrap(), "v1.2.md");
        for folder in ["../out", "a/../../out", "/etc", "a//b", "C:/x", "a\\\\b", "a/./b", "nul"] {
            assert!(target(folder, "x").is_err(), "{folder}");
        }
        for file in ["../x", "a/b", "", "  ", "x.", "con", "a:b"] {
            assert!(target("a", file).is_err(), "{file}");
        }
    }

    #[test]
    fn a_note_that_exists_is_never_replaced() {
        let dir = folder("exists");
        let given = Given::at("2026-12-24", "14:32", None);
        let f = Form::new(Template::parse("t", TASK).unwrap(), given, dir.clone(), dir.clone(), "Oven");
        let (one, cursor) = f.create().unwrap();
        assert_eq!((one.clone(), cursor), (dir.join("Tasks").join("open").join("Oven.md"), f.text().unwrap().1));
        std::fs::write(&one, "mine").unwrap();
        assert_eq!(f.target().unwrap(), "Tasks/open/Oven 2.md");
        assert_eq!(f.create().unwrap().0, one.with_file_name("Oven 2.md"));
        assert_eq!(f.create().unwrap().0, one.with_file_name("Oven 3.md"));
        assert_eq!(std::fs::read_to_string(&one).unwrap(), "mine");
        assert_eq!(std::fs::read_to_string(one.with_file_name("Oven 3.md")).unwrap(), f.text().unwrap().0);
        // a file where the folder should be
        std::fs::remove_dir_all(dir.join("Tasks")).unwrap();
        std::fs::write(dir.join("Tasks"), "").unwrap();
        assert!(f.create().unwrap_err().contains("Couldn't make the folder"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_projects_templates_come_before_mine() {
        let base = folder("list");
        let (project, own) = (base.join("project"), base.join("own"));
        let put = |dir: PathBuf, file: &str, text: &str| {
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join(file), text).unwrap();
        };
        put(project_dir(&project), "task.md.j2", TASK);
        put(project_dir(&project), "broken.md.j2", "{{ x");
        put(project_dir(&project), "readme.md", "not a template");
        put(own.join("notes"), "Task.md.j2", "mine\n");
        put(own.join("notes"), "Day.MD.J2", "\u{feff}day\r\n");
        let all = list(Some(&project), Some(&own));
        let seen: Vec<_> = all.iter().map(|t| (t.name.as_str(), t.place, t.template.is_ok())).collect();
        assert_eq!(seen, [("broken", Place::Project, false), ("Day", Place::Own, true), ("Task", Place::Project, true)]);
        assert_eq!(all[1].template.as_ref().unwrap().body, "day\n");
        assert!(list(None, None).is_empty());
        // a templates folder that is kept somewhere else and linked
        let linked = base.join("linked");
        std::fs::create_dir_all(linked.join("templates")).unwrap();
        if link_folder(&project_dir(&project), &project_dir(&linked)) {
            assert_eq!(list(Some(&linked), None).len(), 2);
            crate::test_util::unlink_folder(&project_dir(&linked));
        }
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn a_new_template_works_as_it_is() {
        let dir = folder("new").join("templates").join("notes");
        let path = create_template(&dir, " Oven #3 check ").unwrap();
        assert_eq!(path, dir.join("Oven #3 check.md.j2"));
        let text = std::fs::read_to_string(&path).unwrap();
        let given = Given::at("2026-12-24", "14:32", None);
        let mut f = Form::new(Template::parse("x", &text).unwrap(), given, "/notes".into(), "/notes".into(), "Oven drift");
        assert_eq!(f.name(), "Oven #3 check");
        assert_eq!(asked(&mut f).iter().map(|(q, _)| q.as_str()).collect::<Vec<_>>(), ["title", "status", "about", "seen"]);
        assert_eq!(f.target().unwrap(), "Oven drift.md");
        let front = "---\ntype: note\ntitle: Oven drift\ndate: 2026-12-24\nstatus: open\n";
        let rest = "## What was seen\n\n|\n\n## Follow-up\n\n- [ ]\n";
        assert_eq!(drawn(&f), format!("{front}related: []\n---\n\n# Oven drift\n\n{rest}"));
        answer(&mut f, "about", "Oven, Pump 1");
        assert_eq!(drawn(&f), format!("{front}related: [Oven, Pump 1]\n---\n\n# Oven drift\n\nAbout [[Oven]], [[Pump 1]].\n\n{rest}"));
        // one that's there is left alone
        std::fs::write(&path, "mine").unwrap();
        assert!(create_template(&dir, "Oven #3 check.md.j2").unwrap_err().contains("already"));
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "mine");
        for name in ["", "../x", "a/b", "con"] {
            assert!(create_template(&dir, name).is_err(), "{name}");
        }
        let _ = std::fs::remove_dir_all(dir.ancestors().nth(2).unwrap());
    }
}
