//! Searching the open folder's notes (FEATURES.md 9b): what a query means, which notes match it, and
//! the thread that reads them. `app_search.rs` draws it.
//!
//! A query is words, then `FROM` with a folder, then `WHERE` with conditions, each part optional:
//!
//! ```text
//! cure "night shift" type:observation FROM Equipment/Oven WHERE status != 'done' AND title LIKE '%drift%'
//! ```
//!
//! - Every word and "phrase" has to be somewhere in the note. `name:value` is short for `name = 'value'`.
//! - `FROM` and `WHERE` are written in capitals, so "a letter from the supplier" is still a plain search.
//! - A condition tests a front matter field, or one of two names that aren't fields: `file` (the file's
//!   name, with or without its ending) and `text` (the note, line by line).
//! - `LIKE` works as in SQL: `%` is any text, `_` is one character, and the whole value has to fit.
//! - A list matches if any entry does. A note without the field matches neither `=` nor `!=`, as in SQL.
//!
//! Upper and lower case never matter.

use crate::folder::{is_markdown, is_typst};
use crate::publish::front_matter;
use crate::switcher::{title_in, walk};
use std::cmp::Ordering as Order;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, TryRecvError};
use std::sync::Arc;
use yaml_rust2::Yaml;

/// The most rows (notes and their lines) in the results.
const MOST_ROWS: usize = 500;
/// The most folders offered for a `FROM` that names none.
const MOST_FOLDERS: usize = 8;
/// Brackets and NOTs inside each other. Reading a query goes a level deeper for each one.
const DEEPEST: usize = 50;
/// A match further into its line than this is shown without the line's start.
const LEAD: usize = 24;
/// No more of a line than this is kept to show.
const LONGEST: usize = 240;

// ---------- the query ----------

/// What to search for.
#[derive(Clone, Debug, PartialEq)]
pub struct Query {
    /// The folder after `FROM`, and where in the query it's written
    pub folder: Option<(String, Range<usize>)>,
    test: Test,
}

#[derive(Clone, Debug, PartialEq)]
enum Test {
    All(Vec<Test>),
    Any(Vec<Test>),
    Not(Box<Test>),
    Field {
        /// In lower case
        name: String,
        /// `!=` or `NOT LIKE`: the note has the field, and no value of it fits
        not: bool,
        check: Check,
    },
}

#[derive(Clone, Debug, PartialEq)]
enum Check {
    Fits(Pattern),
    /// `<`, `<=`, `>` or `>=`
    Compares(&'static str, String),
}

/// One character for each character, in lower case, so places in the result are places in the text.
fn fold(s: &str) -> impl Iterator<Item = char> + '_ {
    s.chars().map(|c| c.to_lowercase().next().unwrap_or(c))
}

/// A `LIKE` pattern: the pieces between its `%`s. None in a piece is `_`, any one character.
#[derive(Clone, Debug, PartialEq)]
struct Pattern(Vec<Vec<Option<char>>>);

impl Pattern {
    /// Fits exactly this value.
    fn exactly(value: &str) -> Self {
        Pattern(vec![fold(value.trim()).map(Some).collect()])
    }

    /// Fits a value with this somewhere in it.
    fn containing(text: &str) -> Self {
        Pattern(vec![vec![], fold(text).map(Some).collect(), vec![]])
    }

    fn like(s: &str) -> Self {
        let mut pieces = vec![vec![]];
        let mut chars = fold(s).peekable();
        while let Some(c) = chars.next() {
            let one = match c {
                '%' => {
                    pieces.push(vec![]);
                    continue;
                }
                '_' => None,
                // `\%` is a percent sign
                '\\' => Some(chars.next_if(|n| matches!(n, '%' | '_' | '\\')).unwrap_or(c)),
                c => Some(c),
            };
            pieces.last_mut().expect("never empty").push(one);
        }
        Pattern(pieces)
    }

    /// Where the pieces are in `text`, from place `from` on, if it fits. `text` is folded.
    fn find(&self, text: &[char], from: usize) -> Option<Vec<Range<usize>>> {
        let fits = |piece: &[Option<char>], at: usize| {
            text.get(at..at + piece.len()).is_some_and(|t| piece.iter().zip(t).all(|(p, c)| p.is_none_or(|p| p == *c)))
        };
        let (first, rest) = self.0.split_first()?;
        if !fits(first, from) {
            return None;
        }
        let mut found: Vec<_> = std::iter::once(from..from + first.len()).collect();
        let mut at = from + first.len();
        let Some((last, middle)) = rest.split_last() else {
            return (at == text.len()).then_some(found);
        };
        for piece in middle {
            let start = (at..=text.len().checked_sub(piece.len())?).find(|&i| fits(piece, i))?;
            at = start + piece.len();
            found.push(start..at);
        }
        let start = text.len().checked_sub(last.len()).filter(|&s| s >= at && fits(last, s))?;
        found.push(start..text.len());
        found.retain(|r| !r.is_empty());
        Some(found)
    }

    /// Everything to mark in a line that fits. A word is marked each time it's there.
    fn marks(&self, line: &[char]) -> Option<Vec<Range<usize>>> {
        let mut marks = self.find(line, 0)?;
        if self.0.len() == 3 && self.0[0].is_empty() && self.0[2].is_empty() {
            while let Some(more) = marks.last().and_then(|m| self.find(line, m.end)).filter(|m| !m.is_empty()) {
                marks.extend(more);
            }
        }
        Some(marks)
    }
}

/// Reads a query. None if there's nothing in it. The error says what's wrong, for someone who may still
/// be typing.
pub fn parse(input: &str) -> Result<Option<Query>, String> {
    let mut all = Vec::new();
    let mut folder = None;
    let mut at = 0;
    let where_at = loop {
        at += input[at..].len() - input[at..].trim_start().len();
        let rest = &input[at..];
        if rest.is_empty() {
            break None;
        }
        if let Some(phrase) = rest.strip_prefix('"') {
            // a quote that isn't closed yet goes on to the end
            let end = phrase.find('"').unwrap_or(phrase.len());
            if !phrase[..end].trim().is_empty() {
                all.push(field("text", Check::Fits(Pattern::containing(&phrase[..end]))));
            }
            at += (end + 2).min(rest.len());
            continue;
        }
        let word = &rest[..rest.find(char::is_whitespace).unwrap_or(rest.len())];
        match word {
            "WHERE" => break Some(at + word.len()),
            "FROM" => {
                let (name, range, end) = read_folder(input, at + word.len())?;
                folder = Some((name, range));
                break end;
            }
            _ => {}
        }
        if let Some((name, value)) = field_and_value(word) {
            let (value, len) = match value.strip_prefix('"') {
                Some(_) => {
                    let quoted = &rest[name.len() + 2..];
                    let end = quoted.find('"').unwrap_or(quoted.len());
                    (&quoted[..end], (name.len() + 2 + end + 1).min(rest.len()))
                }
                None => (value, word.len()),
            };
            all.push(field(name, Check::Fits(Pattern::exactly(value))));
            at += len;
        } else {
            all.push(field("text", Check::Fits(Pattern::containing(word))));
            at += word.len();
        }
    };
    if let Some(from) = where_at {
        let mut c = Conditions { tokens: tokens(&input[from..]), at: 0, depth: 0 };
        all.push(c.any()?);
        if let Some(t) = c.tokens.get(c.at) {
            return Err(format!("Didn't expect {} there. Join conditions with AND or OR, and put quotes around a value with spaces", t.text()));
        }
    }
    Ok((folder.is_some() || !all.is_empty()).then_some(Query { folder, test: Test::All(all) }))
}

fn field(name: &str, check: Check) -> Test {
    Test::Field { name: name.to_lowercase(), not: false, check }
}

/// `type:observation` as its two halves. A time (`12:30`), a web address and `C:\` are only text.
fn field_and_value(word: &str) -> Option<(&str, &str)> {
    let (name, value) = word.split_once(':')?;
    let named = name.starts_with(char::is_alphabetic) && name.chars().all(|c| c.is_alphanumeric() || matches!(c, '_' | '-'));
    (named && !value.is_empty() && !value.starts_with(['/', '\\', ':'])).then_some((name, value))
}

/// The folder after `FROM`: its name, where it's written, and where the conditions start. It needs no
/// quotes, even with spaces in it: it goes on to `WHERE` or the end.
fn read_folder(input: &str, from: usize) -> Result<(String, Range<usize>, Option<usize>), String> {
    let start = from + input[from..].len() - input[from..].trim_start().len();
    let rest = &input[start..];
    let (name, end) = match rest.chars().next().filter(|c| matches!(c, '\'' | '"')) {
        Some(q) => {
            let close = rest[1..].find(q).map_or(rest.len(), |i| i + 1);
            (&rest[1..close], (close + 1).min(rest.len()))
        }
        None => {
            let is_where = |&(i, _): &(usize, &str)| {
                let after = &rest[i + "WHERE".len()..];
                rest[..i].chars().next_back().is_none_or(char::is_whitespace) && after.chars().next().is_none_or(char::is_whitespace)
            };
            let end = rest.match_indices("WHERE").find(is_where).map_or(rest.len(), |(i, _)| i);
            let name = rest[..end].trim_end();
            (name, name.len())
        }
    };
    let range = start..start + end;
    let after = input[range.end..].trim_start();
    let conditions = input.len() - after.len();
    if after.is_empty() {
        Ok((name.trim().into(), range, None))
    } else if after == "WHERE" || after.strip_prefix("WHERE").is_some_and(|a| a.starts_with(char::is_whitespace)) {
        Ok((name.trim().into(), range, Some(conditions + "WHERE".len())))
    } else {
        Err("After the folder comes WHERE. Words to search for go before FROM".into())
    }
}

/// The query with another folder after its `FROM`.
pub fn with_folder(input: &str, folder: &str) -> String {
    let Ok(Some(Query { folder: Some((_, range)), .. })) = parse(input) else { return input.to_string() };
    let bare = !folder.starts_with(['\'', '"']) && folder.split_whitespace().all(|w| w != "WHERE");
    let quote = if bare { "" } else if folder.contains('"') { "'" } else { "\"" };
    let space = if input[..range.start].ends_with(char::is_whitespace) { "" } else { " " };
    let after = &input[range.end..];
    let gap = if after.is_empty() || after.starts_with(char::is_whitespace) { "" } else { " " };
    format!("{}{space}{quote}{folder}{quote}{gap}{after}", &input[..range.start])
}

#[derive(Clone, Debug, PartialEq)]
enum Token {
    Word(String),
    Quoted(String),
    Op(&'static str),
    Open,
    Close,
}

impl Token {
    fn text(&self) -> String {
        match self {
            Token::Word(w) => w.clone(),
            Token::Quoted(q) => format!("'{q}'"),
            Token::Op(o) => o.to_string(),
            Token::Open => "(".into(),
            Token::Close => ")".into(),
        }
    }
}

fn tokens(s: &str) -> Vec<Token> {
    let mut out = Vec::new();
    let mut chars = s.chars().peekable();
    while let Some(&c) = chars.peek() {
        if c.is_whitespace() {
            chars.next();
        } else if let '\'' | '"' = c {
            chars.next();
            let mut text = String::new();
            while let Some(n) = chars.next() {
                // a quote written twice is one in the text
                if n == c && chars.next_if_eq(&c).is_none() {
                    break;
                }
                text.push(n);
            }
            out.push(Token::Quoted(text));
        } else if let '(' | ')' = c {
            chars.next();
            out.push(if c == '(' { Token::Open } else { Token::Close });
        } else if let '=' | '<' | '>' | '!' = c {
            chars.next();
            out.push(match c {
                '=' => Token::Op("="),
                '!' if chars.next_if_eq(&'=').is_some() => Token::Op("!="),
                '!' => Token::Word("!".into()),
                '<' if chars.next_if_eq(&'>').is_some() => Token::Op("!="),
                '<' if chars.next_if_eq(&'=').is_some() => Token::Op("<="),
                '<' => Token::Op("<"),
                _ if chars.next_if_eq(&'=').is_some() => Token::Op(">="),
                _ => Token::Op(">"),
            });
        } else {
            let mut word = String::new();
            while let Some(n) = chars.next_if(|n| !n.is_whitespace() && !matches!(n, '(' | ')' | '=' | '<' | '>' | '!')) {
                word.push(n);
            }
            out.push(Token::Word(word));
        }
    }
    out
}

/// Reads the conditions after `WHERE`. NOT binds closest, then AND, then OR.
struct Conditions {
    tokens: Vec<Token>,
    at: usize,
    depth: usize,
}

impl Conditions {
    /// Takes the next token if it's this word, in any case.
    fn word(&mut self, word: &str) -> bool {
        let there = matches!(self.tokens.get(self.at), Some(Token::Word(w)) if w.eq_ignore_ascii_case(word));
        self.at += usize::from(there);
        there
    }

    fn any(&mut self) -> Result<Test, String> {
        let mut tests = vec![self.all()?];
        while self.word("OR") {
            tests.push(self.all()?);
        }
        Ok(if tests.len() == 1 { tests.remove(0) } else { Test::Any(tests) })
    }

    fn all(&mut self) -> Result<Test, String> {
        let mut tests = vec![self.one()?];
        while self.word("AND") {
            tests.push(self.one()?);
        }
        Ok(if tests.len() == 1 { tests.remove(0) } else { Test::All(tests) })
    }

    fn one(&mut self) -> Result<Test, String> {
        self.depth += 1;
        if self.depth > DEEPEST {
            return Err("That's too many brackets inside each other".into());
        }
        let test = if self.word("NOT") {
            Test::Not(Box::new(self.one()?))
        } else if self.tokens.get(self.at) == Some(&Token::Open) {
            self.at += 1;
            let inside = self.any()?;
            if self.tokens.get(self.at) != Some(&Token::Close) {
                return Err("A bracket isn't closed".into());
            }
            self.at += 1;
            inside
        } else {
            self.condition()?
        };
        self.depth -= 1;
        Ok(test)
    }

    fn condition(&mut self) -> Result<Test, String> {
        let keyword = |w: &str| ["AND", "OR", "NOT", "LIKE"].iter().any(|k| w.eq_ignore_ascii_case(k));
        let name = match self.tokens.get(self.at) {
            Some(Token::Word(w)) if !keyword(w) => w.clone(),
            Some(Token::Quoted(q)) => q.clone(),
            _ => return Err("A condition goes here, such as status = 'open' or title LIKE '%oven%'".into()),
        };
        self.at += 1;
        let not_like = self.word("NOT");
        let op = if self.word("LIKE") {
            "LIKE"
        } else {
            match self.tokens.get(self.at) {
                Some(Token::Op(op)) if !not_like => {
                    self.at += 1;
                    op
                }
                _ => return Err(format!("After {name} comes =, !=, <, >, LIKE or NOT LIKE")),
            }
        };
        let value = match self.tokens.get(self.at) {
            Some(Token::Word(w)) if !keyword(w) => w.clone(),
            Some(Token::Quoted(q)) => q.clone(),
            _ => return Err(format!("{name} {}{op} needs a value", if not_like { "NOT " } else { "" })),
        };
        self.at += 1;
        let check = match op {
            "LIKE" => Check::Fits(Pattern::like(&value)),
            "=" | "!=" => Check::Fits(Pattern::exactly(&value)),
            _ => Check::Compares(op, fold(value.trim()).collect()),
        };
        Ok(Test::Field { name: name.to_lowercase(), not: not_like || op == "!=", check })
    }
}

/// Which of two values comes first. Numbers go by size and everything else by the alphabet, which also
/// puts dates like 2026-12-23 in order. A number and a word can't be compared.
fn compare(a: &str, b: &str) -> Option<Order> {
    let number = |s: &str| s.trim_start_matches(['-', '+', '.']).starts_with(|c: char| c.is_ascii_digit());
    if number(a) != number(b) {
        return None;
    }
    match (a.parse::<f64>(), b.parse::<f64>()) {
        // "inf" and "nan" are numbers to Rust
        (Ok(x), Ok(y)) if number(a) => x.partial_cmp(&y),
        _ => Some(a.cmp(b)),
    }
}

impl Check {
    fn passes(&self, value: &[char]) -> bool {
        match self {
            Check::Fits(p) => p.find(value, 0).is_some(),
            Check::Compares(op, than) => {
                let value: String = value.iter().collect();
                compare(value.trim(), than).is_some_and(|o| match *op {
                    "<" => o.is_lt(),
                    "<=" => o.is_le(),
                    ">" => o.is_gt(),
                    _ => o.is_ge(),
                })
            }
        }
    }
}

impl Test {
    /// Whether it asks for a front matter field, so the front matter has to be read.
    fn needs_fields(&self) -> bool {
        match self {
            Test::All(t) | Test::Any(t) => t.iter().any(Test::needs_fields),
            Test::Not(t) => t.needs_fields(),
            Test::Field { name, .. } => name != "text" && name != "file",
        }
    }

    fn passes(&self, note: &Note) -> bool {
        match self {
            Test::All(t) => t.iter().all(|t| t.passes(note)),
            Test::Any(t) => t.iter().any(|t| t.passes(note)),
            Test::Not(t) => !t.passes(note),
            Test::Field { name, not, check } => match name.as_str() {
                "text" => note.lines.iter().any(|l| check.passes(&note.folded[l.clone()])) != *not,
                "file" => note.names.iter().any(|n| check.passes(n)) != *not,
                _ => {
                    let mut values = note.fields.iter().filter(|(n, _)| n == name).flat_map(|(_, v)| v).peekable();
                    values.peek().is_some() && values.any(|v| check.passes(v)) != *not
                }
            },
        }
    }

    /// The patterns that a line of the note has to fit, whose matches are shown.
    fn shown<'a>(&'a self, out: &mut Vec<&'a Pattern>) {
        match self {
            Test::All(t) | Test::Any(t) => t.iter().for_each(|t| t.shown(out)),
            Test::Field { name, not: false, check: Check::Fits(p) } if name == "text" => out.push(p),
            Test::Not(_) | Test::Field { .. } => {}
        }
    }
}

// ---------- one note ----------

/// A note, ready to be tested.
struct Note {
    /// The file's name with and without its ending
    names: [Vec<char>; 2],
    folded: Vec<char>,
    /// The lines' places in `folded`
    lines: Vec<Range<usize>>,
    fields: Vec<(String, Vec<Vec<char>>)>,
}

/// A line of a note that matched.
#[derive(Clone, Debug, PartialEq)]
pub struct Hit {
    /// Its number, from 1
    pub line: usize,
    /// The first match, in characters from the start of the line
    pub col: usize,
    pub len: usize,
    /// The line to show: without its indent, and without its start if the match is far along
    pub text: String,
    /// The matches, as bytes of `text`
    pub marks: Vec<Range<usize>>,
}

/// Tests one note. None if it doesn't match, or else its matching lines, `most` of them: a note found
/// only by its front matter has none. `bad` is set if its front matter can't be read.
fn search_text(query: &Query, name: &str, text: &str, md: bool, most: usize, bad: &mut bool) -> Option<Vec<Hit>> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let stem = name.rsplit_once('.').map_or(name, |(s, _)| s);
    let mut note = Note { names: [name, stem].map(|n| fold(n).collect()), folded: Vec::with_capacity(text.len()), lines: Vec::new(), fields: Vec::new() };
    for line in text.lines() {
        let start = note.folded.len();
        note.folded.extend(fold(line));
        note.lines.push(start..note.folded.len());
    }
    if md && query.test.needs_fields() {
        match front_matter::read(text) {
            Ok(fields) => note.fields = fields.iter().map(|(k, v)| (k.to_lowercase(), values(v))).collect(),
            Err(_) => *bad = true,
        }
    }
    if !query.test.passes(&note) {
        return None;
    }
    let mut patterns = Vec::new();
    query.test.shown(&mut patterns);
    let hit = |(i, line): (usize, &str)| {
        let folded = &note.folded[note.lines[i].clone()];
        let mut marks: Vec<_> = patterns.iter().filter_map(|p| p.marks(folded)).flatten().collect();
        marks.sort_by_key(|m| (m.start, m.end));
        // a line that only has to be there, as with LIKE '%'
        (!marks.is_empty()).then(|| shown_line(i + 1, line, marks))
    };
    Some(if patterns.is_empty() { Vec::new() } else { text.lines().enumerate().filter_map(hit).take(most).collect() })
}

/// The values of a front matter field: one, or each entry of a list.
fn values(v: &Yaml) -> Vec<Vec<char>> {
    match v {
        Yaml::Array(items) => items.iter().flat_map(values).collect(),
        one => front_matter::scalar_text(one).map(|t| fold(t.trim()).collect()).into_iter().collect(),
    }
}

/// `marks` are in order, and there's at least one.
pub(crate) fn shown_line(number: usize, line: &str, marks: Vec<Range<usize>>) -> Hit {
    let first = marks[0].clone();
    let indent = line.chars().take_while(|c| c.is_whitespace()).count().min(first.start);
    let cut = first.start - indent > LEAD;
    let start = if cut { first.start - LEAD / 2 } else { indent };
    let mut hit = Hit { line: number, col: first.start, len: first.len(), text: if cut { "…".into() } else { String::new() }, marks: Vec::new() };
    let mut marks = marks.into_iter().peekable();
    for (i, c) in line.chars().enumerate().skip(start).take(LONGEST) {
        while marks.next_if(|m| m.end <= i).is_some() {}
        let at = hit.text.len();
        hit.text.push(if c.is_whitespace() { ' ' } else { c });
        if marks.peek().is_some_and(|m| m.contains(&i)) {
            match hit.marks.last_mut() {
                Some(m) if m.end == at => m.end = hit.text.len(),
                _ => hit.marks.push(at..hit.text.len()),
            }
        }
    }
    hit
}

// ---------- the folder ----------

/// Where a result is.
#[derive(Clone, Debug, PartialEq)]
pub enum Place {
    File(PathBuf),
    /// An open document that isn't one of the folder's notes, by its `Doc::id`
    Tab(u64),
}

/// An open document. Its text is searched as it is in the editor, saved or not.
pub struct Tab {
    pub id: u64,
    pub path: Option<PathBuf>,
    pub title: String,
    pub text: String,
}

/// A note that matched.
#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    pub place: Place,
    pub name: String,
    /// The `title` in its front matter
    pub title: Option<String>,
    /// The folder it's in, from the open folder down
    pub folder: String,
    pub hits: Vec<Hit>,
}

#[derive(Debug, Default)]
pub struct Results {
    pub found: Vec<Found>,
    /// There are more than were listed
    pub cut: bool,
    /// Why nothing could be searched
    pub problem: Option<String>,
    /// Folders to choose from, when `FROM` doesn't name one yet
    pub folders: Vec<String>,
    /// Notes whose front matter was needed and couldn't be read
    pub bad_fields: usize,
    /// Notes that couldn't be read at all, or aren't text
    pub unread: usize,
    /// Those of `found` whose front matter couldn't be read. `NOT` is true of them whatever is in it.
    pub unsure: Vec<Place>,
}

/// Everything a search needs, so it can run on a thread of its own.
pub struct Job {
    pub root: Option<PathBuf>,
    pub hidden: bool,
    pub query: Query,
    pub tabs: Vec<Tab>,
    /// Find every note, without its lines, and not only as many rows as the list shows
    pub every: bool,
}

/// The folder in `root` that `written` names, with its path from `root` as it's spelled on disk.
fn find_folder(root: &Path, written: &str) -> Option<(PathBuf, String)> {
    let (mut dir, mut folder) = (root.to_path_buf(), String::new());
    for part in written.split(['/', '\\']).filter(|p| !p.is_empty() && *p != ".") {
        let same: Vec<String> = std::fs::read_dir(&dir)
            .ok()?
            .flatten()
            .filter(|e| e.path().is_dir())
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| fold(n).eq(fold(part)))
            .collect();
        // on Linux "Oven" and "oven" can be two folders
        let name = same.iter().find(|n| *n == part).or(same.first())?;
        dir.push(name);
        folder = if folder.is_empty() { name.clone() } else { format!("{folder}/{name}") };
    }
    Some((dir, folder))
}

/// The folders whose path has `written` in it, those whose own name starts with it first. With nothing
/// written, the open folder's own.
fn folders_like(root: &Path, written: &str, hidden: bool, stop: &AtomicBool) -> Vec<String> {
    let written: String = fold(&written.replace('\\', "/")).collect();
    let mut found = Vec::new();
    walk(root, (root.to_path_buf(), String::new()), hidden, stop, &mut |e| {
        if e.is_dir {
            let path = if e.folder.is_empty() { e.name.to_string() } else { format!("{}/{}", e.folder, e.name) };
            let folded: String = fold(&path).collect();
            let offer = if written.is_empty() { e.folder.is_empty() } else { folded.contains(&written) };
            if offer {
                let own = fold(e.name).collect::<String>().starts_with(&written) || folded.starts_with(&written);
                found.push((!own, path.matches('/').count(), folded, path));
            }
        }
        true
    });
    found.sort();
    found.truncate(MOST_FOLDERS);
    found.into_iter().map(|f| f.3).collect()
}

/// Runs a search. Gives up early once `stop` is set.
pub fn run(job: &Job, stop: &AtomicBool) -> Results {
    let mut out = Results::default();
    let start = match (&job.root, &job.query.folder) {
        (None, Some(_)) => {
            out.problem = Some("Open a folder to use FROM".into());
            return out;
        }
        (None, None) => None,
        (Some(root), None) => Some((root.clone(), String::new())),
        (Some(root), Some((written, _))) => {
            let start = if written.is_empty() { None } else { find_folder(root, written) };
            if start.is_none() {
                out.folders = folders_like(root, written, job.hidden, stop);
                out.problem = Some(if written.is_empty() { "Which folder?".into() } else { format!("There's no folder \"{written}\"") });
                return out;
            }
            start
        }
    };
    let mut files = Vec::new();
    if let (Some(root), Some(start)) = (&job.root, &start) {
        walk(root, start.clone(), job.hidden, stop, &mut |e| {
            if !e.is_dir && (is_markdown(&e.path) || is_typst(&e.path)) && e.path.is_file() {
                files.push((e.folder.to_lowercase(), e.name.to_lowercase(), e.folder.to_string(), e.name.to_string(), e.path));
            }
            true
        });
    }
    files.sort();
    let mut rows = 0;
    let mut search = |place: Place, name: &str, folder: &str, text: &str| {
        let md = match &place {
            Place::File(p) => is_markdown(p),
            Place::Tab(_) => is_markdown(Path::new(name)) || !name.contains('.'),
        };
        let mut bad = false;
        // one line more than there's room for shows that there are more
        let room = (MOST_ROWS - rows).saturating_sub(1);
        let most = if job.every { 0 } else { room + 1 };
        if let Some(mut hits) = search_text(&job.query, name, text, md, most, &mut bad) {
            if rows == MOST_ROWS {
                out.cut = true;
                return false;
            }
            if hits.len() > room {
                hits.truncate(room);
                out.cut = true;
            }
            if !job.every {
                rows += 1 + hits.len();
            }
            if bad {
                out.unsure.push(place.clone());
            }
            out.found.push(Found { title: if md { title_in(text) } else { None }, place, name: name.into(), folder: folder.into(), hits });
        }
        out.bad_fields += usize::from(bad);
        !stop.load(Ordering::Relaxed)
    };
    // open documents that aren't among the folder's notes: untitled ones, and other kinds of files
    for t in &job.tabs {
        let among = t.path.as_ref().is_some_and(|p| files.iter().any(|f| f.4 == *p));
        let wanted = job.query.folder.is_none() || t.path.as_ref().zip(start.as_ref()).is_some_and(|(p, (dir, _))| p.starts_with(dir));
        if !among && wanted {
            let dir = t.path.as_deref().and_then(Path::parent);
            let folder = dir.map(|d| job.root.as_ref().and_then(|r| d.strip_prefix(r).ok()).unwrap_or(d).display().to_string().replace('\\', "/"));
            if !search(Place::Tab(t.id), &t.title, &folder.unwrap_or_default(), &t.text) {
                return out;
            }
        }
    }
    let mut unread = 0;
    for (_, _, folder, name, path) in files {
        let tab = job.tabs.iter().find(|t| t.path.as_ref() == Some(&path));
        let read;
        let text = match tab {
            Some(t) => &t.text,
            None => match std::fs::read_to_string(&path) {
                Ok(t) => {
                    read = t;
                    &read
                }
                Err(_) => {
                    unread += 1;
                    continue;
                }
            },
        };
        if !search(Place::File(path), &name, &folder, text) {
            break;
        }
    }
    out.unread = unread;
    out
}

/// Runs searches on a thread of their own, the newest one only.
#[derive(Default)]
pub struct Searcher {
    pub results: Option<Results>,
    job: Option<(Receiver<Results>, Arc<AtomicBool>)>,
}

impl Searcher {
    /// Starts a search in place of the one that's running. The last results stay until it's done.
    /// `wake` is called from the thread then.
    pub fn start(&mut self, job: Job, wake: impl Fn() + Send + 'static) {
        self.stop();
        let (out, results) = channel();
        let stop = Arc::new(AtomicBool::new(false));
        self.job = Some((results, stop.clone()));
        std::thread::spawn(move || {
            let _ = out.send(run(&job, &stop));
            wake();
        });
    }

    /// Takes in results that are ready.
    pub fn poll(&mut self) {
        let Some((job, _)) = &self.job else { return };
        match job.try_recv() {
            Ok(results) => self.results = Some(results),
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => {}
        }
        self.job = None;
    }

    pub fn busy(&self) -> bool {
        self.job.is_some()
    }

    pub fn stop(&mut self) {
        if let Some((_, stop)) = self.job.take() {
            stop.store(true, Ordering::Relaxed);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOTE: &str = "---\ntitle: Cure oven drift\ntype: observation\nstatus: Open\npriority: 10\ndate: 2026-11-30\n\
related: [Cure Oven, Cost Estimates]\nowner:\n---\n# Night shift\n\nThe cure oven drifted 4 °C.\n    Reset the controller; temperature held, 100% sure.\n";

    fn query(q: &str) -> Query {
        parse(q).unwrap_or_else(|e| panic!("{q}: {e}")).unwrap()
    }

    fn hits(q: &str) -> Option<Vec<Hit>> {
        search_text(&query(q), "2026-11-30 Drift.md", NOTE, true, 100, &mut false)
    }

    /// The numbers of the lines found, or None if the note doesn't match.
    fn lines(q: &str) -> Option<Vec<usize>> {
        hits(q).map(|h| h.iter().map(|h| h.line).collect())
    }

    #[test]
    fn every_word_has_to_be_in_the_note() {
        assert_eq!(lines("DRIFTED controller"), Some(vec![12, 13]));
        assert_eq!(lines("drifted washer"), None);
        // a phrase is in one line, as it's written
        assert_eq!(lines("\"night shift\""), Some(vec![10]));
        assert_eq!(lines("\"shift night\""), None);
        assert_eq!(lines("\"night sh"), Some(vec![10]), "a quote that isn't closed yet");
        assert_eq!(lines("don't"), None);
        for nothing in ["", "  ", "\"\"", "\" "] {
            assert_eq!(parse(nothing), Ok(None));
        }
    }

    #[test]
    fn a_word_with_a_colon_tests_a_field() {
        for (q, found) in [
            ("type:observation", true),
            ("TYPE:Observation status:open", true),
            ("type:task", false),
            ("type:observ", false),
            ("related:\"cure oven\"", true),
            ("related:\"Cost Estimates\" type:observation", true),
            ("related:Cure", false),
            ("missing:x", false),
        ] {
            assert_eq!(hits(q), found.then(Vec::new), "{q}");
        }
        assert_eq!(lines("status:open controller"), Some(vec![13]));
        // these are text
        for q in ["12:30", "https://example.com", "C:\\notes", "type:", ":x", "a::b"] {
            assert_eq!(query(q).test, Test::All(vec![field("text", Check::Fits(Pattern::containing(q)))]), "{q}");
        }
    }

    #[test]
    fn where_tests_fields_as_sql_does() {
        for (q, found) in [
            ("type = 'observation'", true),
            ("type = observation and STATUS = \"OPEN\"", true),
            ("type = task OR status = open", true),
            ("type = task", false),
            ("type != task", true),
            ("type <> observation", false),
            ("title LIKE '%oven%'", true),
            ("title like 'cure%'", true),
            ("title LIKE 'oven'", false),
            ("title LIKE '%oven'", false),
            ("title LIKE 'c_re%dr_ft'", true),
            ("title NOT LIKE '%washer%'", true),
            // any entry of a list
            ("related = 'Cure Oven'", true),
            ("related != 'Cure Oven'", false),
            ("related LIKE 'cost%'", true),
            // numbers by size, dates in order, and never a number with a word
            ("priority > 9", true),
            ("priority >= 10 AND priority <= 10.0", true),
            ("priority < 9", false),
            ("status > 2 OR status < 2", false),
            ("date >= 2026-11-30 AND date < 2026-12", true),
            ("date > '2026-12-01'", false),
            // without the field, or without a value in it, neither fits. NOT turns that around.
            ("missing = x", false),
            ("missing != x", false),
            ("owner != x", false),
            ("missing NOT LIKE x", false),
            ("NOT missing = x", true),
            // AND binds before OR, and brackets change that
            ("status = open OR type = task AND type = none", true),
            ("(status = open OR type = task) AND type = none", false),
            ("NOT (type = task OR type = none)", true),
            ("file LIKE '2026-%'", true),
            ("file = '2026-11-30 drift' AND file = '2026-11-30 Drift.md'", true),
            ("file NOT LIKE '%.md'", false),
        ] {
            assert_eq!(hits(&format!("WHERE {q}")), found.then(Vec::new), "{q}");
        }
    }

    #[test]
    fn conditions_on_the_text_show_its_lines() {
        assert_eq!(lines("WHERE text LIKE '%controller%'"), Some(vec![13]));
        assert_eq!(lines("WHERE text LIKE '# %'"), Some(vec![10]));
        assert_eq!(lines("WHERE text LIKE '%100\\% sure%'"), Some(vec![13]));
        assert_eq!(lines("WHERE text LIKE '%100\\%'"), None);
        assert_eq!(lines("WHERE text NOT LIKE '%washer%'"), Some(vec![]));
        assert_eq!(lines("WHERE text NOT LIKE '%oven%'"), None);
        assert_eq!(lines("shift WHERE type = observation"), Some(vec![10]));
        assert_eq!(lines("WHERE type = task OR text LIKE '%drifted%'"), Some(vec![12]));
    }

    #[test]
    fn a_pattern_takes_quotes_and_odd_lengths() {
        let fits = |p: &str, v: &str| Pattern::like(p).find(&fold(v).collect::<Vec<_>>(), 0).is_some();
        assert!(fits("%", "") && fits("%%", "x") && fits("", "") && !fits("", "x"));
        assert!(fits("a%a", "aa") && !fits("a%a", "a"), "one a can't be both");
        assert!(fits("%ab%b%", "abab") && !fits("%ab%ab%", "ab"));
        assert!(fits("___", "abc") && !fits("___", "ab"));
        assert!(fits("PRÜF%", "Prüfung") && fits("a\\b", "a\\b"));
        assert_eq!(tokens("'it''s' \"a \"\"b\"\"\" open"), [Token::Quoted("it's".into()), Token::Quoted("a \"b\"".into()), Token::Word("open".into())]);
    }

    #[test]
    fn from_takes_a_folder_with_or_without_quotes() {
        let folder = |q: &str| query(q).folder.unwrap().0;
        assert_eq!(folder("FROM Equipment/Oven"), "Equipment/Oven");
        assert_eq!(folder("cure oven FROM 1-Projects/Tool Shed WHERE type = task"), "1-Projects/Tool Shed");
        assert_eq!(folder("FROM 'Tool Shed' WHERE type = task"), "Tool Shed");
        assert_eq!(folder("FROM \"WHERE else\""), "WHERE else");
        assert_eq!(folder("FROM Bob's files "), "Bob's files");
        assert_eq!(folder("FROM WHEREABOUTS WHERE type = task"), "WHEREABOUTS");
        assert_eq!(folder("FROM"), "");
        assert_eq!(folder("FROM WHERE type = task"), "");
        // small letters are words, and so is a quoted FROM
        for q in ["letter from the supplier", "where is it", "\"FROM\" FROMAGE"] {
            assert_eq!(query(q).folder, None);
        }
        assert_eq!(with_folder("cure FROM pai WHERE type = task", "1 Projects/Paint"), "cure FROM 1 Projects/Paint WHERE type = task");
        assert_eq!(with_folder("cure FROM", "Paint"), "cure FROM Paint");
        assert_eq!(with_folder("FROM  'x' ", "WHERE it is"), "FROM  \"WHERE it is\" ");
        assert_eq!(with_folder("FROM WHERE a = b", "Paint"), "FROM Paint WHERE a = b");
    }

    #[test]
    fn a_query_that_isnt_right_says_why() {
        for (q, why) in [
            ("WHERE", "A condition goes here"),
            ("WHERE type = task AND", "A condition goes here"),
            ("WHERE AND", "A condition goes here"),
            ("WHERE type", "After type comes"),
            ("WHERE type task", "After type comes"),
            ("WHERE type NOT = task", "After type comes"),
            ("WHERE type =", "type = needs a value"),
            ("WHERE type NOT LIKE", "type NOT LIKE needs a value"),
            ("WHERE related = Cure Oven", "Didn't expect Oven there"),
            ("WHERE type = task FROM x", "Didn't expect FROM there"),
            ("WHERE (type = task", "A bracket isn't closed"),
            ("WHERE type = task)", "Didn't expect ) there"),
            ("FROM 'a' cure", "Words to search for go before FROM"),
        ] {
            let e = parse(q).unwrap_err();
            assert!(e.contains(why), "{q}: {e}");
        }
        // a pasted heap of brackets must not use up the stack
        assert!(parse(&format!("WHERE {}", "(".repeat(100_000))).unwrap_err().contains("too many brackets"));
        assert!(parse(&format!("WHERE {}", "NOT ".repeat(100_000))).unwrap_err().contains("too many brackets"));
    }

    #[test]
    fn a_hit_says_where_the_match_is() {
        let text = |h: &Hit| h.marks.iter().map(|m| h.text[m.clone()].to_string()).collect::<Vec<_>>();
        let h = &hits("temperature e").unwrap();
        let h = h.iter().find(|h| h.line == 13).unwrap();
        // without the indent, and with the end of the line after the match
        assert!(h.text.starts_with("Reset the") && text(h).contains(&"temperature".to_string()), "{h:?}");
        assert_eq!((h.col, h.len), (5, 1));
        // the degree sign is two bytes and one character
        let h = &hits("c.").unwrap()[0];
        assert_eq!((h.line, h.col, h.len, text(h)), (12, 25, 2, vec!["C.".to_string()]));
        let long = format!("{} drift İ and Drift {}", "word ".repeat(30), "x".repeat(1000));
        let h = &search_text(&query("drift"), "a.md", &long, true, 9, &mut false).unwrap()[0];
        assert!(h.text.starts_with('…') && h.text.chars().count() <= LONGEST + 1);
        assert_eq!((h.col, text(h)), (151, vec!["drift".to_string(), "Drift".to_string()]));
    }

    /// A folder of notes for one test, removed when dropped.
    struct Notes(PathBuf);

    impl Notes {
        fn new(name: &str, files: &[(&str, &str)]) -> Self {
            let dir = std::env::temp_dir().join(format!("pyroxene-search-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            for (f, text) in files {
                let f = dir.join(f);
                std::fs::create_dir_all(f.parent().unwrap()).unwrap();
                std::fs::write(f, text).unwrap();
            }
            Notes(dir)
        }

        fn run(&self, q: &str, tabs: Vec<Tab>) -> Results {
            run(&Job { root: Some(self.0.clone()), hidden: false, query: query(q), tabs, every: false }, &AtomicBool::new(false))
        }

        fn found(&self, q: &str) -> Vec<String> {
            let r = self.run(q, vec![]);
            assert_eq!(r.problem, None, "{q}");
            r.found.iter().map(|f| if f.folder.is_empty() { f.name.clone() } else { format!("{}/{}", f.folder, f.name) }).collect()
        }
    }

    impl Drop for Notes {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn a_search_reads_the_folders_notes() {
        let n = Notes::new(
            "folder",
            &[
                ("b.md", "---\ntitle: B note\ntype: task\n---\noven\n"),
                ("A.typ", "= oven\n"),
                ("Equipment/Tool Shed/log.md", "---\ntype: task\n---\nOVEN\r\n"),
                ("Equipment/Tool Shed/Old/log.md", "oven\n"),
                ("Equipment/other.md", "oven\n"),
                ("script.py", "oven\n"),
                (".hidden/x.md", "oven\n"),
                (".gitignore", "out/\n"),
                ("out/made.md", "oven\n"),
                ("broken.md", "---\ntype: [task\n---\n"),
            ],
        );
        std::fs::write(n.0.join("latin1.md"), b"caf\xe9 oven\n").unwrap();
        assert_eq!(n.found("oven"), ["A.typ", "b.md", "Equipment/other.md", "Equipment/Tool Shed/log.md", "Equipment/Tool Shed/Old/log.md"]);
        assert_eq!(n.found("oven FROM equipment/tool shed"), ["Equipment/Tool Shed/log.md", "Equipment/Tool Shed/Old/log.md"]);
        assert_eq!(n.found("FROM Equipment\\Tool Shed\\ WHERE type = task"), ["Equipment/Tool Shed/log.md"]);
        assert_eq!(n.found("FROM . WHERE type = task"), ["b.md", "Equipment/Tool Shed/log.md"]);
        assert_eq!(n.found("FROM out"), ["out/made.md"], "asked for by name, so it isn't left out");
        let r = n.run("type:task", vec![]);
        assert_eq!((r.bad_fields, r.unread, r.found[0].title.as_deref()), (1, 1, Some("B note")));
        assert_eq!(n.run("oven", vec![]).bad_fields, 0, "the front matter wasn't needed");
    }

    #[test]
    fn from_offers_folders_to_choose() {
        let n = Notes::new("choose", &[("Equipment/Oven/a.md", ""), ("Old/Ovens/a.md", ""), ("Oven drift/a.md", ""), ("Coven/a.md", "")]);
        let r = n.run("FROM ov", vec![]);
        assert_eq!(r.problem.as_deref(), Some("There's no folder \"ov\""));
        assert_eq!(r.folders, ["Oven drift", "Equipment/Oven", "Old/Ovens", "Coven"]);
        assert_eq!(n.run("FROM", vec![]).folders, ["Coven", "Equipment", "Old", "Oven drift"]);
        assert_eq!(n.run("FROM equipment/o", vec![]).folders, ["Equipment/Oven"]);
        // never out of the open folder
        for q in ["FROM ..", "FROM Old/../..", "FROM /etc"] {
            assert!(n.run(q, vec![]).problem.is_some(), "{q}");
        }
    }

    /// What's in the editor counts, not what was last saved. Documents from elsewhere are searched too.
    #[test]
    fn open_documents_are_searched_as_they_are() {
        let n = Notes::new("tabs", &[("Sub/a.md", "saved\n"), ("b.py", "saved\n")]);
        let tab = |id, path: Option<PathBuf>, title: &str| Tab { id, path, title: title.into(), text: "typed\n".into() };
        let tabs = || vec![tab(1, None, "Untitled"), tab(2, Some(n.0.join("Sub").join("a.md")), "a.md"), tab(3, Some(n.0.join("b.py")), "b.py")];
        let places = |q: &str| n.run(q, tabs()).found.into_iter().map(|f| f.place).collect::<Vec<_>>();
        let a = Place::File(n.0.join("Sub").join("a.md"));
        assert_eq!(places("typed"), [Place::Tab(1), Place::Tab(3), a.clone()]);
        assert_eq!(places("saved"), []);
        assert_eq!(places("typed FROM Sub"), [a]);
        let alone = Job { root: None, hidden: false, query: query("typed"), tabs: tabs(), every: false };
        assert_eq!(run(&alone, &AtomicBool::new(false)).found.len(), 3);
        let from = Job { query: query("FROM x"), ..alone };
        assert_eq!(run(&from, &AtomicBool::new(false)).problem.as_deref(), Some("Open a folder to use FROM"));
    }

    #[test]
    fn a_long_list_is_cut_and_says_so() {
        let n = Notes::new("long", &[("a.md", &"oven\n".repeat(MOST_ROWS - 1)), ("b.md", "oven\n")]);
        let r = n.run("oven", vec![]);
        assert_eq!((r.found.len(), r.found[0].hits.len(), r.cut), (1, MOST_ROWS - 1, true));
        assert!(!n.run("oven WHERE file = a", vec![]).cut, "just as many as there's room for");
        let r = n.run("oven oven WHERE file = b", vec![]);
        assert_eq!((r.found[0].hits[0].marks.len(), r.cut), (1, false));
    }
}
