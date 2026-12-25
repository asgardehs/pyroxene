//! Colours Python, Typst, TOML and YAML in the editor. `highlight.rs` does Markdown, and every other
//! file is plain text.
//!
//! Typst comes with its own parser, which is fast enough to read a whole file on every change. The
//! others use the syntax definitions Typst carries for its code blocks (from the `bat` project), read
//! line by line by `syntect`. That takes about 0.1 ms a line, too slow for a whole file on every key,
//! so `Colours` keeps what it knows about each line and reads again only what an edit can change.

use crate::highlight::{plain_job, Builder, Kind};
use crate::theme::EditorTheme;
use egui::text::LayoutJob;
use std::ops::Range;
use std::path::Path;
use std::sync::LazyLock;
use syntect::parsing::{ParseState, Scope, ScopeStack, SyntaxSet};
use typst_syntax::{LinkedNode, Tag};

/// How many lines to read in one frame. A long file gets its colours over the next few frames, so
/// opening one doesn't freeze the window.
pub const LINES_PER_FRAME: usize = 400;

/// A longer line than this, in bytes, stays plain: it's data rather than something to read.
const LONGEST_LINE: usize = 4000;

/// How the editor colours a file.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Language {
    Markdown,
    /// A template for new notes, `.md.j2`: Markdown with blanks in it (`note_templates.rs`).
    Template,
    Python,
    Typst,
    Toml,
    Yaml,
    #[default]
    Plain,
}

impl Language {
    /// By the file's extension. A document that isn't saved yet is a note.
    pub fn of(path: Option<&Path>) -> Self {
        let Some(path) = path else { return Self::Markdown };
        if crate::folder::is_markdown(path) {
            return Self::Markdown;
        }
        if crate::folder::is_typst(path) {
            return Self::Typst;
        }
        let name = path.file_name().map(|n| n.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
        if name.ends_with(crate::note_templates::ENDING) {
            return Self::Template;
        }
        let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
        match ext.as_str() {
            "py" => Self::Python,
            "toml" => Self::Toml,
            "yaml" | "yml" => Self::Yaml,
            _ => Self::Plain,
        }
    }
}

/// Where the reader is between two lines, such as inside a string that goes on.
#[derive(Clone, PartialEq)]
struct State {
    parse: ParseState,
    scopes: ScopeStack,
}

impl State {
    fn new(language: Language) -> Self {
        let set = syntaxes();
        let ext = match language {
            Language::Python => "py",
            Language::Toml => "toml",
            _ => "yaml",
        };
        let syntax = set.find_syntax_by_extension(ext).unwrap_or_else(|| set.find_syntax_plain_text());
        Self { parse: ParseState::new(syntax), scopes: ScopeStack::new() }
    }

    /// Reads one line, without its newline, and returns its pieces: where each one ends, and what `is`
    /// makes of its scopes.
    fn read<T: PartialEq + Default>(&mut self, line: &str, is: impl Fn(&ScopeStack) -> T) -> Vec<(usize, T)> {
        let mut pieces: Vec<(usize, T)> = Vec::new();
        let mut at = 0;
        let mut piece = |end: usize, kind: T| {
            if end > at {
                at = end;
                match pieces.last_mut() {
                    Some(last) if last.1 == kind => last.0 = end,
                    _ => pieces.push((end, kind)),
                }
            }
        };
        if line.len() <= LONGEST_LINE {
            for (pos, op) in self.parse.parse_line(line, syntaxes()).unwrap_or_default() {
                piece(pos, is(&self.scopes));
                // it only fails when a definition closes more than it opened; the colours go on
                let _ = self.scopes.apply(&op);
            }
            piece(line.len(), is(&self.scopes));
        } else {
            piece(line.len(), T::default());
        }
        pieces
    }
}

/// The definitions Typst already has in memory. They want each line without its newline.
fn syntaxes() -> &'static SyntaxSet {
    &typst::text::RAW_SYNTAXES
}

/// Which kind each scope gets. The first match counts, so the longer names come first.
static SCOPES: LazyLock<Vec<(Scope, Kind)>> = LazyLock::new(|| {
    [
        ("comment", Kind::Comment),
        ("string", Kind::String),
        ("storage.type.string", Kind::String), // the f and r before a Python string
        ("constant.character.escape", Kind::String),
        ("constant", Kind::Number),
        ("keyword.operator.logical", Kind::Keyword), // and, or, not, in, is
        ("keyword.operator", Kind::Normal),
        ("keyword", Kind::Keyword),
        ("storage.type.tag-handle", Kind::Type), // YAML's !!str
        ("storage", Kind::Keyword),
        ("punctuation.definition.annotation", Kind::Decorator),
        ("variable.annotation", Kind::Decorator),
        ("variable.function", Kind::Function),
        ("support.function", Kind::Function),
        ("entity.name.function", Kind::Function),
        ("entity.name.class", Kind::Type),
        ("entity.other.inherited-class", Kind::Type),
        ("support.type", Kind::Type),
        ("support.class", Kind::Type),
        ("variable.language", Kind::This),
        ("entity.name.tag", Kind::Key), // a key in YAML and TOML
        ("entity.name.table", Kind::Type),
        ("entity.name.other.anchor", Kind::Type),
        ("variable.other.alias", Kind::Type),
        ("entity.other.document", Kind::Markup), // YAML's ---
    ]
    .into_iter()
    .filter_map(|(name, kind)| Some((Scope::new(name).ok()?, kind)))
    .collect()
});

/// The innermost scope that has a kind decides.
fn kind_of(scopes: &ScopeStack) -> Kind {
    let known = |scope: &Scope| SCOPES.iter().find(|(prefix, _)| prefix.is_prefix_of(*scope)).map(|(_, kind)| *kind);
    scopes.scopes.iter().rev().find_map(known).unwrap_or(Kind::Normal)
}

/// A comment in a code file.
#[derive(Clone, PartialEq, Debug)]
pub struct Comment {
    pub bytes: Range<usize>,
    /// It has an end of its own, so it can run over several lines. Python's docstrings are these.
    pub block: bool,
}

/// The comments of a Python, TOML or YAML file, in order. It reads the whole file, so it's for the
/// spell checker's thread.
pub fn comments(text: &str, language: Language) -> Vec<Comment> {
    let [comment, block] = ["comment", "comment.block"].map(|name| Scope::new(name).ok());
    let within = |scopes: &ScopeStack, name: Option<Scope>| name.is_some_and(|n| scopes.scopes.iter().any(|s| n.is_prefix_of(*s)));
    let mut state = State::new(language);
    let mut found: Vec<Comment> = Vec::new();
    let mut line_start = 0;
    let mut open = false; // the last line ended inside a block comment
    for line in text.split('\n') {
        let mut at = 0;
        for (end, kind) in state.read(line, |s| within(s, comment).then(|| within(s, block))) {
            if let Some(block) = kind {
                let bytes = line_start + at..line_start + end;
                match found.last_mut() {
                    Some(last) if open && at == 0 && block => last.bytes.end = bytes.end,
                    _ => found.push(Comment { bytes, block }),
                }
            }
            at = end;
        }
        open = within(&state.scopes, block);
        line_start += line.len() + 1;
    }
    found
}

struct Line {
    text: Box<str>,
    pieces: Vec<(usize, Kind)>,
    /// The state at the line's end, once it has been read.
    after: Option<State>,
}

/// The colours of the text shown last, kept so that an edit only reads the lines it can change.
#[derive(Default)]
pub struct Colours {
    language: Language,
    lines: Vec<Line>,
    /// The first line still to read. The ones before it are right.
    todo: usize,
    /// From this line on, the lines were read in one go before the edit. Once one of them ends in the
    /// same state as it did then, the rest can't have changed.
    settled: usize,
}

impl Colours {
    /// The coloured text, and whether that's all of it. If not, call again with the same text: each
    /// call reads up to `budget` lines, and lines not read yet are plain or keep their old colours.
    pub fn job(&mut self, text: &str, language: Language, theme: &EditorTheme, size: f32, line_height: f32, budget: usize) -> (LayoutJob, bool) {
        if text.is_empty() {
            return (plain_job(text, theme, size, line_height), true);
        }
        let mut b = Builder::new(theme, size, line_height);
        match language {
            Language::Markdown => return (crate::highlight::layout_job(text, theme, size, line_height), true),
            Language::Template => return (crate::highlight::template_job(text, theme, size, line_height), true),
            Language::Plain => return (plain_job(text, theme, size, line_height), true),
            Language::Typst => {
                typst_pieces(&LinkedNode::new(&typst_syntax::parse(text)), Kind::Normal, &mut b);
                return (b.job, true);
            }
            Language::Python | Language::Toml | Language::Yaml => {}
        }
        self.take(text, language);
        self.read(budget);
        for (i, line) in self.lines.iter().enumerate() {
            if i > 0 {
                b.push("\n", Kind::Normal);
            }
            let mut at = 0;
            for &(end, kind) in &line.pieces {
                b.push(&line.text[at..end], kind);
                at = end;
            }
            b.push(&line.text[at..], Kind::Normal);
        }
        (b.job, self.todo == self.lines.len())
    }

    /// Takes the new text, keeping the lines at the start and at the end that are the same as before.
    fn take(&mut self, text: &str, language: Language) {
        if self.language != language {
            *self = Self { language, ..Self::default() };
        }
        let new: Vec<&str> = text.split('\n').collect();
        let old = self.lines.len();
        let same = |(a, b): &(&Line, &&str)| *a.text == ***b;
        let start = self.lines.iter().zip(&new).take_while(same).count();
        if start == old && start == new.len() {
            return;
        }
        let end = self.lines[start..].iter().rev().zip(new[start..].iter().rev()).take_while(same).count();
        // After an earlier edit that isn't read to its end, the lines read since then no longer match
        // the ones below, so only the lines past both points are still settled.
        let unread = if self.todo < old { (self.settled.max(self.todo) + new.len()).saturating_sub(old) } else { 0 };
        self.settled = unread.max(new.len() - end);
        self.todo = self.todo.min(start);
        let changed = new[start..new.len() - end].iter().map(|l| Line { text: (*l).into(), pieces: Vec::new(), after: None });
        self.lines.splice(start..old - end, changed);
    }

    /// Reads up to `budget` lines, and returns how many it read.
    fn read(&mut self, budget: usize) -> usize {
        let before = self.todo.checked_sub(1).and_then(|i| self.lines[i].after.clone());
        let mut state = before.unwrap_or_else(|| State::new(self.language));
        let mut count = 0;
        while self.todo < self.lines.len() && count < budget {
            let line = &mut self.lines[self.todo];
            line.pieces = state.read(&line.text, kind_of);
            count += 1;
            let as_before = self.todo >= self.settled && line.after.as_ref() == Some(&state);
            line.after = Some(state.clone());
            self.todo = if as_before { self.lines.len() } else { self.todo + 1 };
        }
        count
    }
}

/// Typst's own highlighter names the parts of its syntax tree. A part without a name of its own takes
/// the one around it.
fn typst_pieces(node: &LinkedNode, around: Kind, b: &mut Builder) {
    let kind = match typst_syntax::highlight(node) {
        None => around,
        Some(tag) => match tag {
            Tag::Comment => Kind::Comment,
            Tag::Strong | Tag::ListTerm => Kind::Strong,
            Tag::Emph => Kind::Emphasis,
            Tag::Link => Kind::Link,
            Tag::Raw => Kind::Code,
            Tag::Heading => Kind::Heading,
            Tag::ListMarker => Kind::List,
            Tag::Label | Tag::Ref => Kind::Key,
            Tag::Keyword | Tag::MathDelimiter => Kind::Keyword,
            Tag::Number => Kind::Number,
            Tag::String | Tag::Escape => Kind::String,
            Tag::Function => Kind::Function,
            Tag::Interpolated => Kind::Type,
            Tag::Punctuation | Tag::Operator | Tag::MathOperator | Tag::MathGroupingParens => Kind::Normal,
            // half-typed code is an error at every step, so it stays as it was
            Tag::Error => around,
        },
    };
    let text = node.leaf_text();
    if !text.is_empty() {
        b.push(text, kind);
    }
    for child in node.children() {
        typst_pieces(&child, kind, b);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::Color32;

    const PYTHON: &str = "@cache\nclass Ship(Base):\n    \"\"\"Größe\n    # still text\"\"\"\n    def go(self, n: int = 3) -> str:\n        # note\n        if n is None: return f\"é {n}\"\n        return self.name\n";
    const TOML: &str = "# note\ntitle = \"x\"\n[a.b]\nn = 12\non = true\nday = 2026-12-23\n";
    const YAML: &str = "---\n# note\ntitle: some text\nn: 12\non: true\nkeep: &spot\n  - 'x'\ntext: |\n  # not a note\nlast: *spot\n";
    const TYPST: &str = "= Title é\n#let n = 12 // note\n#set text(size: 3pt, font: \"Inter\")\n*bold* and _slanted_ @ref\n- item\n";

    fn theme() -> &'static EditorTheme {
        crate::theme::editor_theme("Nótt")
    }

    fn fresh(text: &str, language: Language) -> LayoutJob {
        let (job, done) = Colours::default().job(text, language, theme(), 16.0, 23.0, usize::MAX);
        assert!(done);
        job
    }

    /// The colour of the first place `piece` is found.
    fn colour(job: &LayoutJob, piece: &str) -> Color32 {
        let at = job.text.find(piece).unwrap_or_else(|| panic!("no {piece:?}"));
        job.sections.iter().find(|s| s.byte_range.contains(&at)).unwrap().format.color
    }

    fn check(text: &str, language: Language, expected: &[(&str, Color32)]) {
        let job = fresh(text, language);
        assert_eq!(job.text, text);
        for (piece, want) in expected {
            assert_eq!(colour(&job, piece), *want, "{piece:?} in {language:?}");
        }
    }

    #[test]
    fn the_extension_picks_the_language() {
        let of = |p: &str| Language::of(Some(Path::new(p)));
        assert_eq!(Language::of(None), Language::Markdown, "a new document is a note");
        for (path, want) in [
            ("a.md", Language::Markdown),
            ("a.MKD", Language::Markdown),
            ("Visit.md.j2", Language::Template),
            ("VISIT.MD.J2", Language::Template),
            ("page.html.j2", Language::Plain),
            ("a.py", Language::Python),
            ("a.typ", Language::Typst),
            ("Cargo.toml", Language::Toml),
            ("a.yaml", Language::Yaml),
            (".gitlab-ci.YML", Language::Yaml),
            ("a.txt", Language::Plain),
            ("README", Language::Plain),
            (".gitignore", Language::Plain),
            ("a.rs", Language::Plain),
        ] {
            assert_eq!(of(path), want, "{path}");
        }
    }

    #[test]
    fn python_is_coloured() {
        let t = theme();
        let s = &t.syntax;
        check(PYTHON, Language::Python, &[
            ("@cache", s.decorator),
            ("class", s.keyword),
            ("Ship", s.kind),
            ("Base", s.kind),
            ("Größe", t.quote),
            ("# still text", t.quote),
            ("def", s.keyword),
            ("go", s.function),
            ("int", s.kind),
            ("3", s.number),
            ("# note", t.quote),
            ("is", s.keyword),
            ("None", s.number),
            ("return", s.keyword),
            ("é {", t.code),
            ("self.name", s.this),
            ("name", t.fg),
        ]);
    }

    #[test]
    fn toml_and_yaml_are_coloured() {
        let t = theme();
        let s = &t.syntax;
        check(TOML, Language::Toml, &[("# note", t.quote), ("title", s.key), ("\"x\"", t.code), ("a.b", s.kind), ("12", s.number), ("true", s.number), ("2026", s.number)]);
        check(YAML, Language::Yaml, &[
            ("---", t.markup),
            ("# note", t.quote),
            ("title", s.key),
            ("some text", t.code),
            ("12", s.number),
            ("true", s.number),
            ("spot", s.kind),
            ("'x'", t.code),
            ("# not a note", t.code),
        ]);
    }

    #[test]
    fn typst_is_coloured() {
        let t = theme();
        let s = &t.syntax;
        check(TYPST, Language::Typst, &[
            ("= Title é", t.heading),
            ("#let", s.keyword),
            ("12", s.number),
            ("// note", t.quote),
            ("text", s.function),
            ("3pt", s.number),
            ("\"Inter\"", t.code),
            ("*bold*", t.strong),
            (" and ", t.fg),
            ("_slanted_", t.emphasis),
            ("@ref", s.key),
            ("- item", t.list),
        ]);
    }

    #[test]
    fn other_files_and_empty_ones_are_plain() {
        let job = fresh("# not a heading\n**not bold**\n", Language::Plain);
        assert_eq!(job.sections.len(), 1);
        assert_eq!(job.sections[0].format.color, theme().fg);
        for language in [Language::Python, Language::Typst, Language::Toml, Language::Yaml, Language::Plain] {
            assert_eq!(fresh("", language).text, "");
        }
    }

    /// Edits one text many times, reading only a few lines after some of them. Whenever the colours
    /// are complete they must be the ones a fresh read gives.
    #[test]
    fn colours_kept_through_edits_match_a_fresh_read() {
        let bases = [(Language::Python, PYTHON), (Language::Toml, TOML), (Language::Yaml, YAML)];
        for (run, (language, base)) in (0..4).flat_map(|run| bases.map(|b| (run, b))) {
            let mut text = base.repeat(4);
            let mut kept = Colours::default();
            let bits = ["\"\"\"", "\n", "'", "# ", "|\n  ", "x", "[", "", "\"", "a: b\n", "é"];
            // a small fixed sequence of numbers that look random, so a failure can be repeated
            let mut seed: usize = 7 + run;
            let mut next = |below: usize| {
                seed = (seed * 1_103_515_245 + 12_345) % (1 << 31);
                (seed >> 8) % below.max(1)
            };
            for step in 0..150 {
                let snap = |text: &str, mut i: usize| {
                    while !text.is_char_boundary(i) {
                        i -= 1;
                    }
                    i
                };
                let from = snap(&text, next(text.len() + 1));
                let to = snap(&text, (from + next(12)).min(text.len()));
                let bit = bits[next(bits.len())];
                text.replace_range(from..to.max(from), bit);
                let (job, done) = kept.job(&text, language, theme(), 16.0, 23.0, next(9));
                assert_eq!(job.text, text);
                if done || step % 3 == 0 {
                    let (job, done) = kept.job(&text, language, theme(), 16.0, 23.0, usize::MAX);
                    assert!(done);
                    // not assert_eq, which would print both jobs in full
                    assert!(job == fresh(&text, language), "run {run}, step {step} in {language:?}:\n{text}");
                }
            }
        }
    }

    /// Typing in a long file reads the line that changed and not the whole file.
    #[test]
    fn an_edit_reads_only_what_it_can_change() {
        let mut text = "x = 1  # one\n".repeat(1000);
        let mut kept = Colours::default();
        kept.take(&text, Language::Python);
        assert_eq!(kept.read(usize::MAX), 1001);
        assert_eq!(kept.read(usize::MAX), 0);
        text.insert(13 * 500, 'y');
        kept.take(&text, Language::Python);
        assert_eq!(kept.read(usize::MAX), 2, "the line, and the next one to see that nothing changed for it");
        text.insert(13 * 500, '\n');
        kept.take(&text, Language::Python);
        assert!(kept.read(usize::MAX) <= 3);
        // opening a long string changes everything after it
        text.insert_str(13 * 500, "\"\"\"");
        kept.take(&text, Language::Python);
        assert_eq!(kept.read(usize::MAX), 502, "the line and all 501 after it");
    }

    /// A long file is coloured over several frames, from the top.
    #[test]
    fn a_long_file_is_coloured_a_part_at_a_time() {
        let text = "x = 1\n".repeat(25);
        let mut kept = Colours::default();
        let number = theme().syntax.number;
        let numbers = |job: &LayoutJob| job.sections.iter().filter(|s| s.format.color == number).count();
        for (want, finished) in [(10, false), (20, false), (25, true)] {
            let (job, done) = kept.job(&text, Language::Python, theme(), 16.0, 23.0, 10);
            assert_eq!((numbers(&job), done), (want, finished));
            assert_eq!(job.text, text);
        }
    }
}
