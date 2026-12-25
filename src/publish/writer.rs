//! Markdown to Typst (FEATURES.md §2a), replacing `md2typ.py`.
//!
//! `to_typst` walks pulldown-cmark's events, the same way `preview::to_html_fragment` does for
//! HTML, so it's a pure function that's tested without a window. Its output is the same for every
//! template: plain Typst markup, plus a few function calls that a template can define for itself
//! (FEATURES.md §2b). Nothing in here knows about any one template.

use std::collections::{HashMap, HashSet};
use std::ops::Range;

use pulldown_cmark::{CodeBlockKind, CowStr, Event, HeadingLevel, LinkType, Tag, TagEnd};
use serde::Deserialize;

use crate::callout::{self, Callout, Kind};
use crate::preview;

/// When a code block gets a sideways (landscape) page of its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Sideways {
    All,
    /// only code too wide to read on a portrait page
    Auto,
    Never,
}

/// How one document is written out. A template's `template.json` supplies these for now, and
/// later they come from the document's front matter (FEATURES.md §2c). Sizes are in points. Page
/// and font widths aren't here: Typst measures them while it lays out the page (`FALLBACKS`).
/// The defaults are `md2typ.py`'s.
#[derive(Clone, Debug, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct TypstOptions {
    /// Added to each Markdown heading level, so -1 turns `##` into Typst's `=`. Levels stop at 1.
    pub heading_shift: i32,
    /// Headings whose text starts with any of these begin on a new page.
    pub page_break_before: Vec<String>,
    /// The largest text size for code on a portrait page and on a sideways one. Wider code is set
    /// smaller, so its longest line fits.
    pub code_size: f64,
    pub sideways_code_size: f64,
    pub sideways: Sideways,
    /// Put before relative image paths, ending in `/`. A supporting note's text goes into a file in
    /// another folder (FEATURES.md 2c), so its images need the way back to its own folder. Not
    /// something a template sets.
    #[serde(skip)]
    pub image_dir: String,
}

impl Default for TypstOptions {
    fn default() -> Self {
        TypstOptions {
            heading_shift: 0,
            page_break_before: Vec::new(),
            code_size: 8.5,
            sideways_code_size: 9.0,
            sideways: Sideways::Auto,
            image_dir: String::new(),
        }
    }
}

/// With `Sideways::Auto`, code with a line longer than this many characters gets a sideways page.
const SIDEWAYS_AFTER: usize = 100;

/// Plain versions of every function the writer calls. The generated file defines these *before*
/// it imports the template, so a template's own definitions replace them (FEATURES.md §2b, checked
/// with Typst 0.15.1). Tables and code are built from Typst's own `table` and `raw`, so a template's
/// `show` rules for those still apply. Callouts have no Typst element, so they get a plain look.
///
/// After them come Pyroxene's own helpers, which size table columns and code with the document's
/// own fonts while Typst lays out the page (`layout` gives the room there is, on a sideways page or
/// inside a list too). The writer hands them the table or code function at the call, because a
/// function defined here would otherwise keep calling the plain version.
pub const FALLBACKS: &str = r##"// Plain versions of the calls Pyroxene writes. A template's own definitions replace them.
#let callout(kind, title: none, body) = {
  let accent = (
    note: rgb("#2B5C8A"), info: rgb("#2B5C8A"), tip: rgb("#3D7A45"), success: rgb("#3D7A45"),
    caution: rgb("#B07A1A"), warning: rgb("#B5561E"), danger: rgb("#A63A32"),
  ).at(kind, default: rgb("#2B5C8A"))
  let title = if title == none { upper(kind.first()) + kind.slice(1) } else { title }
  block(width: 100%, fill: accent.lighten(92%), stroke: (left: 2pt + accent), inset: (x: 10pt, y: 8pt),
    stack(spacing: 0.65em, text(weight: "bold", fill: accent, title), body))
}
#let data-table(columns: auto, ..cells) = table(columns: columns, align: left + top, ..cells)
#let data-th(body) = strong(body)
#let data-td(body) = body
#let code-block(size: 8.5pt, body) = { set text(size: size); body }

// Column widths, measured (md2typ.py's col_spec): every column gets room for its longest word. If
// everything fits on one line the width is shared in proportion; otherwise the spare width goes to
// the columns that would wrap, weighted by the square root of their average cell length.
#let pyx-col-spec(plain, width, width-of: s => measure(s).width) = {
  let inset = 16pt
  let ncol = plain.at(0).len()
  let (mins, needs, weights) = ((), (), ())
  for k in range(ncol) {
    let cells = plain.map(r => r.at(k, default: ""))
    let words = cells.map(c => c.split(regex("[\s–/]+"))).flatten()
    mins.push(calc.max(0pt, ..words.map(width-of)) + inset)
    needs.push(calc.max(0pt, ..cells.map(width-of)) + inset)
    weights.push(calc.sqrt(cells.map(c => c.clusters().len()).sum() / cells.len()) + 0.1)
  }
  let total = needs.sum()
  if total <= width { return needs.map(n => n / total * width) }
  let least = mins.sum()
  if least > width { return mins.map(m => m / least * width) }
  let w = mins
  for _ in range(10) {
    let spare = width - w.sum()
    let grow = range(ncol).filter(k => w.at(k) < needs.at(k) - 0.5pt)
    if spare < 0.5pt or grow.len() == 0 { break }
    let weight = grow.map(k => weights.at(k)).sum()
    for k in grow { w.at(k) = calc.min(needs.at(k), w.at(k) + spare * weights.at(k) / weight) }
  }
  w
}
#let pyx-table(table-fn, plain, ..cells) = layout(size => table-fn(columns: pyx-col-spec(plain, size.width), ..cells))
// Code as large as allowed, but small enough for its longest line to fit (22pt for the padding).
#let pyx-code(code-fn, largest, line, body) = layout(size => {
  let wide = measure({ set text(size: largest); raw(line) }).width
  let room = size.width - 22pt
  code-fn(size: if wide > room { largest * (room / wide) } else { largest }, body)
})
"##;

/// The fenced code block language whose body goes into the output unchanged (Pandoc's syntax).
const RAW_TYPST: &str = "{=typst}";

/// A parser event and the part of the source it came from.
type Spanned<'a> = (Event<'a>, Range<usize>);

/// Converts a Markdown document (front matter and all) to the body of a Typst document.
pub fn to_typst(md: &str, opts: &TypstOptions) -> String {
    let md = preview::strip_front_matter(md);
    let events: Vec<Spanned> = crate::links::events(md).collect();

    // Typst writes a footnote where it's referenced, but Markdown defines it somewhere else
    // (usually at the end), so the definitions are taken out and converted first.
    let mut defs: Vec<(CowStr, Vec<Spanned>)> = Vec::new();
    let mut body = Vec::new();
    let mut uses: HashMap<String, usize> = HashMap::new();
    let mut it = events.into_iter();
    while let Some((ev, range)) = it.next() {
        match ev {
            Event::Start(Tag::FootnoteDefinition(label)) => {
                let inner: Vec<_> = it.by_ref().take_while(|(e, _)| !matches!(e, Event::End(TagEnd::FootnoteDefinition))).collect();
                defs.push((label, inner));
            }
            ev => {
                if let Event::FootnoteReference(l) = &ev {
                    *uses.entry(l.to_string()).or_default() += 1;
                }
                body.push((ev, range));
            }
        }
    }
    let mut notes = Footnotes::default();
    // A footnote is a container, and Typst allows no pages or page breaks inside one.
    let note_opts = TypstOptions { sideways: Sideways::Never, page_break_before: Vec::new(), ..opts.clone() };
    for (label, inner) in defs {
        let mut w = Writer::new(md, &note_opts, Footnotes::default());
        for (ev, range) in inner {
            w.event(ev, range);
        }
        // Referenced more than once: the first one gets a label and the others point at it.
        let shared = uses.get(label.as_ref()).is_some_and(|&n| n > 1);
        let id = shared.then(|| format!("fn-{}", notes.text.len() + 1));
        notes.text.insert(label.to_string(), (w.finish().trim().to_string(), id));
    }

    let mut w = Writer::new(md, opts, notes);
    for (ev, range) in body {
        w.event(ev, range);
    }
    w.finish()
}

/// Escapes plain text for Typst markup: the characters that start markup, plus the shorthands
/// `//` (a comment), `--` and `---` (dashes), `-?` (a soft hyphen) and `...` (an ellipsis).
pub fn esc(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 8);
    // the last character written without an escape, and how many dots in a row
    let mut prev: Option<char> = None;
    let mut dots = 0;
    for c in text.chars() {
        let escape = matches!(c, '\\' | '#' | '$' | '@' | '<' | '>' | '*' | '_' | '`' | '[' | ']' | '~' | '=')
            || (c == '/' && prev == Some('/'))
            || ((c == '-' || c == '?') && prev == Some('-'))
            || (c == '.' && dots == 2);
        if escape {
            out.push('\\');
            out.push(c);
            prev = None;
            dots = 0;
        } else {
            out.push(c);
            prev = Some(c);
            dots = if c == '.' { dots + 1 } else { 0 };
        }
    }
    out
}

/// A Typst string literal.
pub(crate) fn str_lit(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            '\r' => {}
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// At the start of a line, `- `, `+ `, `/ ` and `1. ` begin a Typst list, so escape them.
/// Markdown has already decided this text isn't a list (it was written `1\.` or `\-`).
fn guard_line_start(s: String) -> String {
    let digits = s.bytes().take_while(u8::is_ascii_digit).count();
    let at = if digits > 0 && s[digits..].starts_with('.') {
        Some(digits)
    } else if s.starts_with(['-', '+', '/']) {
        Some(0)
    } else {
        None
    };
    match at {
        Some(at) if s[at + 1..].is_empty() || s[at + 1..].starts_with(char::is_whitespace) => {
            format!("{}\\{}", &s[..at], &s[at..])
        }
        _ => s,
    }
}

/// A figure's caption: the alt text without a leading "Figure 3." (Typst numbers figures itself).
fn figure_caption(alt: &str) -> &str {
    if let Some(rest) = alt.strip_prefix("Figure ") {
        let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
        if digits > 0 {
            if let Some(rest) = rest[digits..].strip_prefix('.') {
                return rest.trim_start();
            }
        }
    }
    alt
}

/// Turns `%20` and the like back into characters, since Typst wants the file name as it is on disk.
pub(crate) fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        let hex = (b[i] == b'%' && i + 2 < b.len())
            .then(|| std::str::from_utf8(&b[i + 1..i + 3]).ok().and_then(|h| u8::from_str_radix(h, 16).ok()))
            .flatten();
        match hex {
            Some(byte) => {
                out.push(byte);
                i += 3;
            }
            None => {
                out.push(b[i]);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[derive(Default)]
struct Footnotes {
    /// label → (converted text, the Typst label when it's referenced more than once)
    text: HashMap<String, (String, Option<String>)>,
    written: HashSet<String>,
}

struct List {
    /// the next item's number in a numbered list
    number: Option<u64>,
    first: bool,
}

#[derive(Default)]
struct Table {
    /// each row's cells as Typst, and as plain text for sizing the columns (the header first)
    rows: Vec<Vec<String>>,
    plain: Vec<Vec<String>>,
    /// under a Revision history heading
    revisions: bool,
}

struct Writer<'o> {
    md: &'o str,
    opts: &'o TypstOptions,
    notes: Footnotes,
    out: String,
    /// how far each open list item indents the lines inside it
    indents: Vec<usize>,
    /// a list item's marker, until its first line is written
    marker: Option<String>,
    /// the line being built
    inline: String,
    /// text not yet escaped
    text: String,
    /// the last thing written was a function call, so a `(` or `;` right after would join it
    after_call: bool,
    /// for each open link, whether it was written as a call
    links: Vec<bool>,
    lists: Vec<List>,
    /// an open heading's level
    heading: Option<usize>,
    /// the plain text of the heading or table cell being read
    capture: Option<String>,
    /// the last heading was Revision history, so tables are written as revision tables
    in_revisions: bool,
    table: Option<Table>,
    /// an open image: its address and its alt text
    image: Option<(String, String)>,
    /// where a quote that was just opened starts, until the next event shows if it's a callout
    quote_start: Option<usize>,
    /// a callout whose first line (its title) is being read, and how much of its marker is left to skip
    title: Option<Callout>,
    skip: usize,
    /// for each open quote, whether it's a callout
    quotes: Vec<bool>,
    code: Option<(String, String)>,
    html: Option<String>,
    in_comment: bool,
}

impl<'o> Writer<'o> {
    fn new(md: &'o str, opts: &'o TypstOptions, notes: Footnotes) -> Self {
        Writer {
            md,
            opts,
            notes,
            out: String::new(),
            indents: Vec::new(),
            marker: None,
            inline: String::new(),
            text: String::new(),
            after_call: false,
            links: Vec::new(),
            lists: Vec::new(),
            heading: None,
            capture: None,
            in_revisions: false,
            table: None,
            image: None,
            quote_start: None,
            title: None,
            skip: 0,
            quotes: Vec::new(),
            code: None,
            html: None,
            in_comment: false,
        }
    }

    fn finish(mut self) -> String {
        self.flush_inline();
        let body = self.out.trim_end();
        if body.is_empty() {
            String::new()
        } else {
            format!("{body}\n")
        }
    }

    // ---- lines and blocks

    /// Writes one line at the current indent, after the pending list marker if there is one.
    fn line(&mut self, s: &str) {
        let n = self.indents.len();
        let (depth, marker) = match self.marker.take() {
            Some(m) => (n - 1, m),
            None => (n, String::new()),
        };
        let pad: usize = self.indents[..depth].iter().sum();
        let l = format!("{}{marker}{s}", " ".repeat(pad));
        self.out.push_str(l.trim_end());
        self.out.push('\n');
    }

    fn blank(&mut self) {
        if !self.out.is_empty() && !self.out.ends_with("\n\n") {
            self.out.push('\n');
        }
    }

    fn flush_inline(&mut self) {
        self.flush_text();
        let s = std::mem::take(&mut self.inline);
        if !s.trim().is_empty() {
            self.line(s.trim_end());
        }
        self.after_call = false;
    }

    // ---- inline

    /// Escapes the text gathered so far into the line.
    fn flush_text(&mut self) {
        let text = std::mem::take(&mut self.text);
        self.plain(&text);
    }

    fn plain(&mut self, s: &str) {
        if s.is_empty() {
            return;
        }
        let mut e = esc(s);
        if self.after_call && e.starts_with(['(', ';', '.']) {
            e.insert(0, '\\');
        }
        if self.inline.is_empty() {
            e = guard_line_start(e);
        }
        self.inline.push_str(&e);
        self.after_call = false;
    }

    /// Writes a whole call, such as `#raw("x")`.
    fn call(&mut self, s: &str) {
        self.flush_text();
        self.inline.push_str(s);
        self.after_call = true;
    }

    /// Starts a call whose content follows, such as `#strong[`.
    fn open(&mut self, s: &str) {
        self.flush_text();
        self.inline.push_str(s);
        self.after_call = false;
    }

    fn close(&mut self) {
        self.call("]");
    }

    // ---- events

    fn event(&mut self, ev: Event, range: Range<usize>) {
        // A callout is a quote whose first line, read straight from the source, is `[!kind] ...`,
        // the same test the preview uses. The parser splits that text up, so it isn't read from events.
        if let Some(qs) = self.quote_start.take() {
            let found = match &ev {
                Event::Start(Tag::Paragraph) => callout::at_quote_start(self.md, qs, range.start),
                _ => None,
            };
            match found {
                Some(c) => {
                    self.skip = c.marker_len;
                    self.title = Some(c);
                }
                None => self.open_quote(None),
            }
        }
        if self.in_comment {
            if let Event::InlineHtml(h) = &ev {
                self.in_comment = !h.contains("-->");
            }
            return;
        }
        if let Some((_, body)) = self.code.as_mut() {
            match ev {
                Event::Text(t) => body.push_str(&t),
                Event::End(TagEnd::CodeBlock) => self.end_code(),
                _ => {}
            }
            return;
        }
        if let Some(buf) = self.html.as_mut() {
            match ev {
                Event::Html(h) | Event::Text(h) => buf.push_str(&h),
                Event::End(TagEnd::HtmlBlock) => self.end_html(),
                _ => {}
            }
            return;
        }
        if let Some((_, alt)) = self.image.as_mut() {
            match ev {
                Event::Text(t) | Event::Code(t) => alt.push_str(&t),
                Event::End(TagEnd::Image) => self.end_image(),
                _ => {}
            }
            return;
        }
        match ev {
            Event::Start(tag) => self.start(tag, range.start),
            Event::End(tag) => self.end(tag),
            Event::Text(t) => {
                let mut t: &str = &t;
                // a callout's `[!kind]` marker isn't part of its title
                if self.skip > 0 {
                    let n = self.skip.min(t.len());
                    if t.is_char_boundary(n) {
                        t = &t[n..];
                        self.skip -= n;
                    } else {
                        self.skip = 0;
                    }
                }
                if self.title.is_some() && self.inline.is_empty() && self.text.is_empty() {
                    t = t.trim_start();
                }
                if let Some(plain) = self.capture.as_mut() {
                    plain.push_str(t);
                }
                self.text.push_str(t);
            }
            Event::Code(t) => {
                if let Some(plain) = self.capture.as_mut() {
                    plain.push_str(&t);
                }
                self.call(&format!("#raw({})", str_lit(&t)));
            }
            Event::SoftBreak | Event::HardBreak if self.title.is_some() => self.end_title(),
            Event::SoftBreak => self.text.push(' '),
            Event::HardBreak => {
                self.flush_text();
                self.inline.push_str(" \\ ");
                self.after_call = false;
            }
            Event::Rule => {
                self.flush_inline();
                self.line("#line(length: 100%)");
                self.blank();
            }
            Event::TaskListMarker(done) => {
                self.flush_text();
                self.inline.push_str(if done { "☑ " } else { "☐ " });
                self.after_call = false;
            }
            Event::FootnoteReference(label) => self.footnote(&label),
            Event::InlineHtml(h) => {
                let tag = h.trim().to_ascii_lowercase();
                if tag.starts_with("<!--") {
                    self.in_comment = !tag.contains("-->");
                } else if tag.starts_with("<br") {
                    self.event(Event::HardBreak, range);
                }
                // any other tag is dropped, and the text inside it stays
            }
            Event::Html(h) => {
                // HTML outside an HTML block: treat it like one
                self.html = Some(h.to_string());
                self.end_html();
            }
            _ => {}
        }
    }

    fn start(&mut self, tag: Tag, at: usize) {
        match tag {
            Tag::Paragraph => self.flush_inline(),
            Tag::Heading { level, .. } => {
                self.flush_inline();
                let md = match level {
                    HeadingLevel::H1 => 1,
                    HeadingLevel::H2 => 2,
                    HeadingLevel::H3 => 3,
                    HeadingLevel::H4 => 4,
                    HeadingLevel::H5 => 5,
                    HeadingLevel::H6 => 6,
                };
                let level = (md + self.opts.heading_shift).max(1) as usize;
                self.heading = Some(level);
                self.capture = Some(String::new());
            }
            Tag::CodeBlock(kind) => {
                self.flush_inline();
                let lang = match kind {
                    CodeBlockKind::Fenced(info) => info.trim().to_string(),
                    CodeBlockKind::Indented => String::new(),
                };
                self.code = Some((lang, String::new()));
            }
            Tag::HtmlBlock => {
                self.flush_inline();
                self.html = Some(String::new());
            }
            Tag::List(start) => {
                self.flush_inline();
                self.lists.push(List { number: start, first: true });
            }
            Tag::Item => {
                self.flush_inline();
                // A numbered list that doesn't start at 1 gives its first number; `+` counts on from it.
                let marker = match self.lists.last_mut() {
                    Some(List { number: Some(n), first }) => {
                        let m = if *first && *n != 1 { format!("{n}. ") } else { "+ ".to_string() };
                        *n += 1;
                        *first = false;
                        m
                    }
                    _ => "- ".to_string(),
                };
                self.indents.push(marker.len());
                self.marker = Some(marker);
            }
            Tag::BlockQuote(_) => {
                self.flush_inline();
                self.quote_start = Some(at);
            }
            Tag::Table(_) => {
                self.flush_inline();
                self.table = Some(Table { revisions: self.in_revisions, ..Table::default() });
            }
            Tag::TableHead | Tag::TableRow => {
                if let Some(t) = self.table.as_mut() {
                    t.rows.push(Vec::new());
                    t.plain.push(Vec::new());
                }
            }
            Tag::TableCell => {
                self.flush_text();
                self.inline.clear();
                self.after_call = false;
                self.capture = Some(String::new());
            }
            // Another note, or an image that only its name is known of: its name. Where the file is, the
            // writer can't know, and Typst makes no PDF at all if an image is missing.
            Tag::Link { link_type: LinkType::WikiLink { .. }, .. } | Tag::Image { link_type: LinkType::WikiLink { .. }, .. } => {
                self.open("#emph[");
                self.links.push(true);
            }
            Tag::Image { dest_url, .. } => {
                self.flush_text();
                self.image = Some((dest_url.to_string(), String::new()));
            }
            Tag::Emphasis => self.open("#emph["),
            Tag::Strong => self.open("#strong["),
            Tag::Strikethrough => self.open("#strike["),
            Tag::Link { dest_url, .. } => {
                // Web links stay links. Links to other notes, and missing ones, are plain text.
                let web = dest_url.starts_with("http://") || dest_url.starts_with("https://");
                if web {
                    self.open(&format!("#link({})[", str_lit(&dest_url)));
                }
                self.links.push(web);
            }
            _ => {}
        }
    }

    fn end(&mut self, tag: TagEnd) {
        match tag {
            TagEnd::Paragraph => {
                // a paragraph that was only a callout's first line leaves no gap under it
                let only_title = self.title.is_some();
                self.end_title();
                self.flush_inline();
                if !only_title {
                    self.blank();
                }
            }
            TagEnd::Heading(_) => {
                self.flush_text();
                let content = std::mem::take(&mut self.inline);
                let level = self.heading.take().unwrap_or(1);
                let plain = self.capture.take().unwrap_or_default();
                let plain = plain.trim();
                self.in_revisions = plain.eq_ignore_ascii_case("revision history");
                // only at the top level: Typst allows no page breaks inside a list or a quote
                let breaks = self.opts.page_break_before.iter().any(|p| !p.is_empty() && plain.starts_with(p.as_str()));
                if breaks && self.indents.is_empty() {
                    self.line("#pagebreak(weak: true)");
                }
                self.line(&format!("{} {}", "=".repeat(level), content.trim()));
                self.after_call = false;
                self.blank();
            }
            TagEnd::List(_) => {
                self.flush_inline();
                self.lists.pop();
                // a blank line inside a list would space its items apart
                if self.lists.is_empty() {
                    self.blank();
                }
            }
            TagEnd::Item => {
                self.flush_inline();
                if self.marker.is_some() {
                    self.line(""); // an empty item
                }
                self.indents.pop();
            }
            TagEnd::BlockQuote(_) => {
                self.flush_inline();
                self.indents.pop();
                // no gap before the closing bracket
                while self.out.ends_with("\n\n") {
                    self.out.pop();
                }
                let callout = self.quotes.pop().unwrap_or(false);
                self.line(if callout { "]]" } else { "]" });
                self.blank();
            }
            TagEnd::TableCell => {
                self.flush_text();
                let cell = std::mem::take(&mut self.inline).trim().to_string();
                let plain = self.capture.take().unwrap_or_default().trim().to_string();
                self.after_call = false;
                if let Some(t) = self.table.as_mut() {
                    if let (Some(r), Some(p)) = (t.rows.last_mut(), t.plain.last_mut()) {
                        r.push(cell);
                        p.push(plain);
                    }
                }
            }
            TagEnd::Table => self.write_table(),
            TagEnd::Emphasis | TagEnd::Strong | TagEnd::Strikethrough => self.close(),
            // an ordinary image has been written by now (`end_image`)
            TagEnd::Link | TagEnd::Image if self.links.pop() == Some(true) => self.close(),
            _ => {}
        }
    }

    fn end_code(&mut self) {
        let Some((lang, body)) = self.code.take() else { return };
        let body = body.replace("\r\n", "\n");
        let body = body.trim_end_matches('\n');
        if lang == RAW_TYPST {
            for l in body.lines() {
                self.line(l);
            }
        } else {
            let lang = lang.split_whitespace().next().unwrap_or("");
            let lang = if lang.is_empty() { String::new() } else { format!("lang: {}, ", str_lit(lang)) };
            let line = body.lines().max_by_key(|l| l.chars().count()).unwrap_or("");
            let longest = line.chars().count();
            // Sideways pages only at the top level: a page can't start inside a list or a quote.
            let nested = !self.indents.is_empty();
            let sideways = !nested
                && match self.opts.sideways {
                    Sideways::All => true,
                    Sideways::Auto => longest > SIDEWAYS_AFTER,
                    Sideways::Never => false,
                };
            let largest = if sideways { self.opts.sideways_code_size } else { self.opts.code_size };
            // Typst sizes it to fit (`pyx-code`), measuring the longest line
            let call = format!("#pyx-code(code-block, {largest}pt, {}, raw(block: true, {lang}{}))", str_lit(line), str_lit(body));
            if sideways {
                let heading = self.take_heading();
                self.line("#page(flipped: true)[");
                if let Some(h) = heading {
                    self.line(&h);
                }
                self.line(&call);
                self.line("]");
            } else {
                self.line(&call);
            }
        }
        self.blank();
    }

    fn end_html(&mut self) {
        let Some(html) = self.html.take() else { return };
        let text = preview::html_text(&html);
        let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
        if !text.is_empty() {
            self.text.push_str(&text);
            self.flush_inline();
            self.blank();
        }
    }

    /// Starts a quote, or a callout once its title is known.
    fn open_quote(&mut self, callout: Option<(Kind, String)>) {
        let open = match callout.as_ref() {
            None => "#quote(block: true)[".to_string(),
            // callouts never split across pages
            Some((kind, title)) if title.is_empty() => {
                format!("#block(breakable: false)[#callout({})[", str_lit(kind.name()))
            }
            Some((kind, title)) => format!("#block(breakable: false)[#callout({}, title: [{title}])[", str_lit(kind.name())),
        };
        self.line(&open);
        self.quotes.push(callout.is_some());
        self.indents.push(2);
    }

    /// The end of a callout's first line: what follows its marker is its title.
    fn end_title(&mut self) {
        let Some(c) = self.title.take() else { return };
        self.flush_text();
        let title = std::mem::take(&mut self.inline).trim().to_string();
        self.after_call = false;
        self.skip = 0;
        self.open_quote(Some((c.kind, title)));
    }

    fn write_table(&mut self) {
        let Some(t) = self.table.take() else { return };
        let ncol = t.rows.first().map_or(0, Vec::len);
        if ncol == 0 {
            return;
        }
        let small = !t.revisions && ncol >= 5;
        let mut lines = Vec::new();
        if small {
            lines.push("#[#set text(size: 0.85em)".to_string());
        }
        if t.revisions {
            // it stays on one page, every column as narrow as it goes and the rest for the last (the change)
            lines.push("#block(breakable: false)[#data-table(".to_string());
            lines.push(format!("  columns: ({}1fr),", "auto, ".repeat(ncol - 1)));
        } else {
            // Typst works out the widths (`pyx-table`), measuring each cell's plain text
            let row = |r: &Vec<String>| (0..ncol).map(|k| str_lit(r.get(k).map_or("", String::as_str)) + ", ").collect::<String>();
            let plain: String = t.plain.iter().map(|r| format!("({}), ", row(r).trim_end())).collect();
            lines.push(format!("#pyx-table(data-table, ({}),", plain.trim_end()));
        }
        for (i, row) in t.rows.iter().enumerate() {
            let f = if i == 0 { "data-th" } else { "data-td" };
            let cells: Vec<String> = (0..ncol).map(|k| format!("{f}[{}]", row.get(k).map_or("", String::as_str))).collect();
            let cells = cells.join(", ");
            // the header row repeats when a table breaks across pages
            lines.push(if i == 0 { format!("  table.header({cells}),") } else { format!("  {cells},") });
        }
        lines.push(if t.revisions { ")]" } else { ")" }.to_string());
        if small {
            lines.push("]".to_string());
        }
        for l in lines {
            self.line(&l);
        }
        self.blank();
    }

    fn end_image(&mut self) {
        let Some((url, alt)) = self.image.take() else { return };
        let alt = alt.trim();
        if url.starts_with("http://") || url.starts_with("https://") {
            // Typst doesn't download images, so a web image becomes a link to it
            let shown = if alt.is_empty() { url.as_str() } else { alt };
            self.call(&format!("#link({})[{}]", str_lit(&url), esc(shown)));
            return;
        }
        let caption = figure_caption(alt);
        let caption = if caption.is_empty() { String::new() } else { format!(", caption: [{}]", guard_line_start(esc(caption))) };
        let mut path = percent_decode(&url);
        // a path from the root (`/…`) or a full one (`C:/…`) is left as it is
        if !path.starts_with('/') && !path.contains(':') {
            path.insert_str(0, &self.opts.image_dir);
        }
        // figures never split across pages
        self.call(&format!("#block(breakable: false)[#figure(image({}, width: 100%){caption})]", str_lit(&path)));
    }

    /// Takes back the heading just written, and the page break before it, so the heading moves onto
    /// a sideways page with the code under it, as in `md2typ.py`.
    fn take_heading(&mut self) -> Option<String> {
        let end = self.out.trim_end_matches('\n').len();
        let start = self.out[..end].rfind('\n').map_or(0, |i| i + 1);
        if !self.out[start..end].starts_with('=') {
            return None;
        }
        let heading = self.out[start..end].to_string();
        self.out.truncate(start);
        // the sideways page starts a new page anyway
        const BREAK: &str = "#pagebreak(weak: true)\n";
        if self.out.ends_with(BREAK) {
            self.out.truncate(self.out.len() - BREAK.len());
        }
        Some(heading)
    }

    fn footnote(&mut self, label: &str) {
        let Some((text, id)) = self.notes.text.get(label).cloned() else {
            self.text.push_str(&format!("[^{label}]"));
            return;
        };
        let call = match id {
            Some(id) if !self.notes.written.insert(label.to_string()) => format!("#footnote(<{id}>)"),
            Some(id) => format!("#footnote[{text}]<{id}>"),
            None => format!("#footnote[{text}]"),
        };
        self.call(&call);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command;

    fn typ(md: &str) -> String {
        to_typst(md, &TypstOptions::default())
    }

    /// Compiles a Typst document with the installed `typst`. None when Typst isn't installed,
    /// so the test skips itself the way the Git tests do.
    fn compile(name: &str, src: &str) -> Option<Result<(), String>> {
        let installed = Command::new("typst").arg("--version").output().is_ok_and(|o| o.status.success());
        if !installed {
            return None;
        }
        let dir = std::env::temp_dir().join(format!("pyroxene-typst-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("t.typ"), src).unwrap();
        std::fs::write(dir.join("fig.svg"), FIGURE).unwrap();
        let out = Command::new("typst").arg("compile").arg(dir.join("t.typ")).arg(dir.join("t.pdf")).output().unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        Some(if out.status.success() { Ok(()) } else { Err(String::from_utf8_lossy(&out.stderr).into_owned()) })
    }

    /// An image for the compile tests to use as `fig.svg`.
    const FIGURE: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="200" height="80"><rect width="200" height="80" fill="#88aabb"/></svg>"##;

    // The cases from FEATURES.md §2a that `md2typ.py` gets wrong (tested 2026-11-25).
    #[test]
    fn md2typ_regressions() {
        assert_eq!(typ("**bold *and italic***"), "#strong[bold #emph[and italic]]\n");
        assert_eq!(
            typ("[the docs](https://en.wikipedia.org/wiki/Oven_(cooking))"),
            "#link(\"https://en.wikipedia.org/wiki/Oven_(cooking)\")[the docs]\n"
        );
        assert_eq!(typ("`a``b`"), "#raw(\"a``b\")\n");
    }

    #[test]
    fn inline_styles() {
        assert_eq!(
            typ("Some **bold**, *italic*, ~~gone~~ and `co\"de`."),
            "Some #strong[bold], #emph[italic], #strike[gone] and #raw(\"co\\\"de\")\\.\n"
        );
    }

    #[test]
    fn web_links_stay_links_and_others_become_text() {
        assert_eq!(
            typ("[web](https://a.b/c) [note](Other%20Note.md) [missing][nowhere]"),
            "#link(\"https://a.b/c\")[web] note \\[missing\\]\\[nowhere\\]\n"
        );
    }

    #[test]
    fn wikilinks_show_the_alias_or_the_note_name() {
        assert_eq!(
            typ("See [[Note]], [[Note#Part|the alias]] and [[Other#Part]]."),
            "See #emph[Note], #emph[the alias] and #emph[Other]\\.\n"
        );
        // in a table the bar needs a backslash, which isn't part of the link
        assert!(typ("| a | b |\n|---|---|\n| [[Note\\|the alias]] | x |").contains("#emph[the alias]"));
        // where the image is isn't known here, and a missing one would stop the whole PDF
        assert_eq!(typ("![[photo.png]] and ![[Note#Part]]"), "#emph[photo.png] and #emph[Note]\n");
        assert_eq!(typ("`[[code]]`"), "#raw(\"[[code]]\")\n");
    }

    #[test]
    fn escaping() {
        assert_eq!(esc("#a $b$ @c <d> *e* _f_ `g` [h] ~i =j \\k"),
            "\\#a \\$b\\$ \\@c \\<d\\> \\*e\\* \\_f\\_ \\`g\\` \\[h\\] \\~i \\=j \\\\k");
        assert_eq!(esc("a // b /// c"), "a /\\/ b /\\// c");
        assert_eq!(esc("a -- b --- c -? d"), "a -\\- b -\\-- c -\\? d");
        assert_eq!(esc("wait... and ......"), "wait..\\. and ..\\...\\.");
    }

    // A call followed straight away by `(`, `;` or `.` would take it as part of the call.
    #[test]
    fn text_after_a_call_is_kept_out_of_it() {
        assert_eq!(
            typ("**b**(c) and `x`;y and *e*.f and **g** (h)"),
            "#strong[b]\\(c) and #raw(\"x\")\\;y and #emph[e]\\.f and #strong[g] (h)\n"
        );
    }

    #[test]
    fn text_that_would_start_a_typst_list_is_escaped() {
        assert_eq!(typ("1\\. not a list"), "1\\. not a list\n");
        assert_eq!(typ("12\\. not a list"), "12\\. not a list\n");
        assert_eq!(typ("\\- not a list"), "\\- not a list\n");
        assert_eq!(typ("\\+ not a list"), "\\+ not a list\n");
        assert_eq!(typ("/ not: a term"), "\\/ not: a term\n");
        assert_eq!(typ("- \\- an item"), "- \\- an item\n");
        // only at the start of a line
        assert_eq!(typ("a - b 1. c / d"), "a - b 1. c / d\n");
        assert_eq!(typ("-1 and 1.5"), "-1 and 1.5\n");
    }

    #[test]
    fn headings_shift_and_start_pages() {
        let opts = TypstOptions { heading_shift: -1, page_break_before: vec!["Appendix".into()], ..TypstOptions::default() };
        assert_eq!(
            to_typst("# Title\n\n## Intro\n\n### Part *one*\n\n## Appendix A\n", &opts),
            "= Title\n\n= Intro\n\n== Part #emph[one]\n\n#pagebreak(weak: true)\n= Appendix A\n"
        );
        assert_eq!(typ("## Two"), "== Two\n");
    }

    #[test]
    fn lists() {
        assert_eq!(
            typ("- one\n- two\n  - nested\n- three\n\n3. c\n4. d\n\ntext\n\n1. e\n2. f\n"),
            "- one\n- two\n  - nested\n- three\n\n3. c\n+ d\n\ntext\n\n+ e\n+ f\n"
        );
        assert_eq!(typ("- [ ] todo\n- [x] done\n"), "- ☐ todo\n- ☑ done\n");
        // A loose Markdown list stays loose: blank lines space Typst list items apart too.
        assert_eq!(typ("- a\n\n  more\n- b\n"), "- a\n\n  more\n\n- b\n");
        assert_eq!(typ("10. ten\n11. eleven\n    - inside\n"), "10. ten\n+ eleven\n  - inside\n");
        assert_eq!(typ("-\n- b\n"), "-\n- b\n");
    }

    #[test]
    fn breaks_and_rules() {
        assert_eq!(typ("a\nb"), "a b\n");
        assert_eq!(typ("a  \nb"), "a \\ b\n");
        assert_eq!(typ("a\n\n---\n\nb"), "a\n\n#line(length: 100%)\n\nb\n");
    }

    #[test]
    fn html_comments_are_dropped_and_other_html_keeps_its_text() {
        let out = typ("<!-- hidden -->\n\nshown <!-- also\nhidden --> text <b>bold</b><br>next\n\n<div>\nblock <i>text</i>\n</div>\n\n<!--\nhidden -> still\n-->\n");
        assert!(!out.contains("hidden"), "{out}");
        assert!(out.contains("bold \\ next"), "{out}");
        assert!(out.contains("block text"), "{out}");
        assert!(out.starts_with("shown "), "{out}");
    }

    /// A supporting note's images keep their way back to its folder (FEATURES.md 2c).
    #[test]
    fn relative_images_can_be_reached_from_another_folder() {
        let opts = TypstOptions { image_dir: "research/".into(), ..TypstOptions::default() };
        assert!(to_typst("![](figs/a.png)", &opts).contains("image(\"research/figs/a.png\""));
        assert!(to_typst("![](/top.png)", &opts).contains("image(\"/top.png\""), "from the root");
        assert!(to_typst("![](C:/pics/a.png)", &opts).contains("image(\"C:/pics/a.png\""), "a full path");
        assert!(to_typst("![](https://x.org/a.png)", &opts).contains("#link(\"https://x.org/a.png\")"));
    }

    #[test]
    fn front_matter_is_not_printed() {
        assert_eq!(typ("---\ntitle: X\n---\n\n# Hi\n"), "= Hi\n");
    }

    // A ```{=typst} block calls a template's own functions, which Markdown has no syntax for.
    #[test]
    fn raw_typst_goes_through_unchanged() {
        let md = "Before\n\n```{=typst}\n#rfx-requirements(\n  (a: [x_y], b: 2),\n)\n```\n\nAfter";
        assert_eq!(typ(md), "Before\n\n#rfx-requirements(\n  (a: [x_y], b: 2),\n)\n\nAfter\n");
        assert_eq!(
            typ("```python\nprint(\"hi\")\n```"),
            "#pyx-code(code-block, 8.5pt, \"print(\\\"hi\\\")\", raw(block: true, lang: \"python\", \"print(\\\"hi\\\")\"))\n"
        );
    }

    #[test]
    fn footnotes_are_written_where_they_are_referenced() {
        let md = "One[^a] two[^b] again[^a] none[^zz].\n\n[^a]: First *note*.\n[^b]: Second.\n";
        assert_eq!(
            typ(md),
            "One#footnote[First #emph[note]\\.]<fn-1> two#footnote[Second.] again#footnote(<fn-1>) none\\[^zz\\].\n"
        );
    }

    #[test]
    fn empty_documents_stay_empty() {
        assert_eq!(typ(""), "");
        assert_eq!(typ("---\ntitle: X\n---\n"), "");
        assert_eq!(typ("<!-- just a comment -->"), "");
    }

    #[test]
    fn code_blocks_are_sized_by_typst_from_their_longest_line() {
        assert_eq!(
            typ("```python\nprint(1)\nprint(\"longer\")\n```"),
            "#pyx-code(code-block, 8.5pt, \"print(\\\"longer\\\")\", raw(block: true, lang: \"python\", \"print(1)\\nprint(\\\"longer\\\")\"))\n"
        );
    }

    /// The size `pyx-code` picks for a line of code, in a column this wide.
    fn code_size(line: &str, width: &str) -> Option<String> {
        let src = format!(
            "{FALLBACKS}#block(width: {width})[#pyx-code((size: none, body) => [#metadata(size)<s>], 8.5pt, {line}, raw(\"x\"))]\n",
            line = str_lit(line)
        );
        eval("code-size", &src, "query(<s>).first().value")
    }

    #[test]
    fn code_shrinks_until_its_longest_line_fits() {
        let Some(short) = code_size("short", "400pt") else { return };
        assert_eq!(short, "\"8.5pt\"", "short code keeps the largest size");
        let long = "x".repeat(150);
        let size = |w: &str| code_size(&long, w).unwrap().trim_matches('"').trim_end_matches("pt").parse::<f64>().unwrap();
        let (wide, narrow) = (size("400pt"), size("200pt"));
        assert!(wide < 8.5 && narrow < wide, "{wide} {narrow}");
        // the line then just fits the room there is, less 22pt of padding
        assert!((narrow / wide - (200.0 - 22.0) / (400.0 - 22.0)).abs() < 0.01, "{wide} {narrow}");
    }

    // Code too wide for a portrait page gets a sideways one, and the heading above it goes along.
    #[test]
    fn wide_code_gets_a_sideways_page_with_its_heading() {
        let long = "y".repeat(150);
        let opts = TypstOptions { page_break_before: vec!["Listing".into()], ..TypstOptions::default() };
        assert_eq!(
            to_typst(&format!("Intro\n\n## Listing\n\n```\n{long}\n```\n\nAfter"), &opts),
            format!("Intro\n\n#page(flipped: true)[\n== Listing\n#pyx-code(code-block, 9pt, \"{long}\", raw(block: true, \"{long}\"))\n]\n\nAfter\n")
        );
        // never inside a list, where a page can't start, and narrower there
        let out = typ(&format!("- item\n\n  ```\n  {long}\n  ```\n"));
        assert!(!out.contains("#page"), "{out}");
        assert!(out.contains("\n  #pyx-code(code-block, 8.5pt, "), "{out}");
        let all = TypstOptions { sideways: Sideways::All, ..TypstOptions::default() };
        assert!(to_typst("```\nshort\n```", &all).starts_with("#page(flipped: true)[\n#pyx-code(code-block, 9pt, "));
        let never = TypstOptions { sideways: Sideways::Never, ..TypstOptions::default() };
        assert!(!to_typst(&format!("```\n{long}\n```"), &never).contains("#page"));
    }

    #[test]
    fn tables_use_data_table_with_a_repeating_header() {
        assert_eq!(
            typ("| A | B |\n|---|---|\n| 1 | **two** words |\n"),
            "#pyx-table(data-table, ((\"A\", \"B\",), (\"1\", \"two words\",),),\n  table.header(data-th[A], data-th[B]),\n  data-td[1], data-td[#strong[two] words],\n)\n"
        );
        // one column, and quotes in the plain text
        assert!(typ("| Say \"hi\" |\n|---|\n| x |\n").starts_with("#pyx-table(data-table, ((\"Say \\\"hi\\\"\",), (\"x\",),),\n"));
    }

    /// Evaluates a Typst expression in a document with the installed `typst`, as JSON. None when
    /// Typst isn't installed.
    fn eval(name: &str, src: &str, expr: &str) -> Option<String> {
        let installed = Command::new("typst").arg("--version").output().is_ok_and(|o| o.status.success());
        if !installed {
            return None;
        }
        // tests run side by side, so every call gets its own folder
        static CALLS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let n = CALLS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("pyroxene-typst-eval-{name}-{}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("t.typ"), src).unwrap();
        let out = Command::new("typst").arg("eval").arg(expr).arg("--in").arg(dir.join("t.typ")).output().unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        Some(String::from_utf8_lossy(&out.stdout).trim().to_string())
    }

    /// `pyx-col-spec`'s widths, rounded to whole points. With `md2typ`, it measures text the way
    /// `md2typ.py` guessed it, 0.56 em a letter at this size; otherwise with the real font.
    fn col_widths(rows: &[&[&str]], width: f64, md2typ: Option<f64>) -> Option<Vec<u32>> {
        let plain: String = rows.iter().map(|r| format!("({}),", r.iter().map(|c| str_lit(c) + ",").collect::<String>())).collect();
        let width_of = md2typ.map_or(String::new(), |size| format!(", width-of: s => s.clusters().len() * 0.56 * {size}pt"));
        let src = format!("{FALLBACKS}#context [#metadata(pyx-col-spec(({plain}), {width}pt{width_of}))<w>]\n");
        let json = eval("cols", &src, "query(<w>).first().value")?;
        let widths: Vec<String> = serde_json::from_str(&json).unwrap();
        Some(widths.iter().map(|w| w.trim_end_matches("pt").parse::<f64>().unwrap().round() as u32).collect())
    }

    // The expected widths come from running `md2typ.py`'s own `col_spec` on the same cells.
    #[test]
    fn column_widths_match_md2typ() {
        let Some(two) = col_widths(&[&["A", "B"], &["1", "two words"]], 468.0, Some(10.0)) else { return };
        assert_eq!(two, [115, 353]);
        let wraps: &[&[&str]] = &[
            &["Item", "Description", "Cost"],
            &["Cure oven", "A long description of the electric cure oven replacement with heat recovery and controls", "$1,200,000"],
            &["Stage 1A", "Washer heat pump retrofit for the pretreatment stages", "$450,000"],
        ];
        assert_eq!(col_widths(wraps, 468.0, Some(10.0)).unwrap(), [66, 330, 72]);
        let crowded: &[&[&str]] = &[
            &["Abbreviation", "Electrification", "Decarbonisation", "Interconnection", "Recommendation", "Implementation"],
            &["x", "y", "z", "w", "v", "u"],
        ];
        assert_eq!(col_widths(crowded, 468.0, Some(8.5)).unwrap(), [68, 82, 82, 82, 77, 77]);
        let split: &[&[&str]] = &[&["Scope", "Source", "Notes"], &["Scope 2 – market", "utility/REC", "Purchased electricity, location and market based"]];
        assert_eq!(col_widths(split, 450.0, Some(10.0)).unwrap(), [106, 78, 267]);
    }

    #[test]
    fn column_widths_are_measured_with_the_font() {
        // the same rule with real letters: a column of wide letters gets more than one of narrow ones
        let Some(w) = col_widths(&[&["WWWWWWWWWW", "iiiiiiiiii"]], 400.0, None) else { return };
        assert!(w[0] > w[1] * 2 && w[0] + w[1] == 400, "{w:?}");
    }

    #[test]
    fn tables_and_code_fill_the_room_they_are_given() {
        // compiled with a template whose table and code functions report what they were given
        let md = "| A | B |\n|---|---|\n| 1 | two words |\n\n- item\n\n  | A | B |\n  |---|---|\n  | 1 | two words |\n";
        let report = "#let data-table(columns: auto, ..cells) = [#metadata(columns.sum())<t>]\n";
        let src = format!("{FALLBACKS}{report}#set page(width: 500pt, margin: 50pt)\n{}", typ(md));
        let Some(json) = eval("room", &src, "query(<t>).map(m => m.value)") else { return };
        let widths: Vec<String> = serde_json::from_str(&json).unwrap();
        let pt = |w: &String| w.trim_end_matches("pt").parse::<f64>().unwrap();
        assert!((pt(&widths[0]) - 400.0).abs() < 0.01, "{widths:?}");
        assert!(pt(&widths[1]) < 400.0 - 5.0, "narrower inside a list: {widths:?}");
    }

    /// Typst's plain text of some content, to check escaped text reads back as it was written.
    const PLAIN: &str = r#"#let plain(c) = {
  if type(c) == str { c }
  else if c.has("text") { c.text }
  else if c.has("children") { c.children.map(plain).sum(default: "") }
  else if c.has("body") { plain(c.body) }
  else if c == [ ] { " " }
  else { "" }
}
"#;

    #[test]
    fn revision_history_and_wide_tables() {
        let md = "## Revision history\n\n| Date | Rev | Change |\n|---|---|---|\n| 2026-11-26 | B | Added *x* |\n\n## Next\n\n| a | b | c | d | e |\n|---|---|---|---|---|\n| 1 | 2 | 3 | 4 | 5 |\n";
        let out = typ(md);
        let revisions = "#block(breakable: false)[#data-table(\n  columns: (auto, auto, 1fr),\n  table.header(data-th[Date], data-th[Rev], data-th[Change]),\n  data-td[2026-11-26], data-td[B], data-td[Added #emph[x]],\n)]\n";
        assert!(out.contains(revisions), "{out}");
        // five or more columns: smaller text, and the next heading ends the revision history
        assert!(out.contains("== Next\n\n#[#set text(size: 0.85em)\n#pyx-table(data-table, ("), "{out}");
        assert!(out.ends_with("\n)\n]\n"), "{out}");
        // a revision log with more columns keeps the last one wide
        let four = typ("## Revision History\n\n| Date | Rev | By | Change |\n|---|---|---|---|\n| 1 | 2 | 3 | 4 |\n");
        assert!(four.contains("columns: (auto, auto, auto, 1fr),"), "{four}");
    }

    #[test]
    fn quotes_and_callouts() {
        assert_eq!(typ("> A plain quote\n> on two lines."), "#quote(block: true)[\n  A plain quote on two lines.\n]\n");
        assert_eq!(
            typ("> [!warning] Hot surface\n> The cure oven runs at 200 °C."),
            "#block(breakable: false)[#callout(\"warning\", title: [Hot surface])[\n  The cure oven runs at 200 °C.\n]]\n"
        );
        // the fold sign is dropped (paper doesn't fold), and a missing title is left to the template
        assert_eq!(typ("> [!tip]-\n> Collapsed until clicked."), "#block(breakable: false)[#callout(\"tip\")[\n  Collapsed until clicked.\n]]\n");
        assert_eq!(typ("> [!NOTE]"), "#block(breakable: false)[#callout(\"note\")[\n]]\n");
        assert_eq!(
            typ("> [!custom] Odd *one*\n> x"),
            "#block(breakable: false)[#callout(\"note\", title: [Odd #emph[one]])[\n  x\n]]\n"
        );
        // the marker has to be on the quote's first line
        assert_eq!(typ(">\n> [!note] Not a callout"), "#quote(block: true)[\n  \\[!note\\] Not a callout\n]\n");
    }

    #[test]
    fn quotes_nest_in_lists_and_in_each_other() {
        assert_eq!(
            typ("- item\n\n  > [!info]\n  > - a\n  > - b\n\n> outer\n>\n> > inner\n"),
            "- item\n\n  #block(breakable: false)[#callout(\"info\")[\n    - a\n    - b\n  ]]\n\n#quote(block: true)[\n  outer\n\n  #quote(block: true)[\n    inner\n  ]\n]\n"
        );
    }

    #[test]
    fn images_become_figures() {
        assert_eq!(
            typ("![Figure 3. Cure oven *front*](figures/oven%20front.svg)"),
            "#block(breakable: false)[#figure(image(\"figures/oven front.svg\", width: 100%), caption: [Cure oven front])]\n"
        );
        assert_eq!(typ("![](a.png)."), "#block(breakable: false)[#figure(image(\"a.png\", width: 100%))]\\.\n");
        // Typst doesn't download images
        assert_eq!(typ("![logo](https://x.y/l.png)"), "#link(\"https://x.y/l.png\")[logo]\n");
        assert_eq!(percent_decode("a%20b%zz%2"), "a b%zz%2");
    }

    // Typst refuses pages and page breaks inside containers (checked with 0.15.1), so nothing in a
    // footnote, a list or a quote asks for one.
    #[test]
    fn no_pages_inside_containers() {
        let long = "w".repeat(150);
        let opts = TypstOptions { page_break_before: vec!["Break".into()], ..TypstOptions::default() };
        let md = format!("Text[^n]\n\n> ## Break here\n\n- ## Break again\n\n[^n]: A note\n\n    ```\n    {long}\n    ```\n");
        let out = to_typst(&md, &opts);
        assert!(!out.contains("#page"), "{out}");
        assert!(out.contains("#footnote[A note\n\n#pyx-code(code-block, "), "{out}");
        if let Some(r) = compile("containers", &format!("{FALLBACKS}{out}")) {
            r.unwrap_or_else(|e| panic!("{e}\n{out}"));
        }
    }

    // Each line is converted, compiled, and must read back in Typst as the text it started as.
    #[test]
    fn escaped_text_reads_back_unchanged() {
        let cases = [
            ("#a $b$ @c ~e =f and a < d > b", "#a $b$ @c ~e =f and a < d > b"),
            ("a \\* b \\_ c \\` d \\[e\\] f x\\\\y", "a * b _ c ` d [e] f x\\y"),
            ("a // b /// c", "a // b /// c"),
            ("a -- b --- c - d -? e", "a -- b --- c - d -? e"),
            ("wait... and ......", "wait... and ......"),
            ("1\\. not a list", "1. not a list"),
            ("\\- not a list", "- not a list"),
            ("\\+ not a list", "+ not a list"),
            ("/ not: a term", "/ not: a term"),
            ("**b**(c) and `x`;y and *e*.f", "b(c) and x;y and e.f"),
            ("[[Note|the alias]] and [[Other#Part]].", "the alias and Other."),
            ("Oven [the docs](https://en.wikipedia.org/wiki/Oven_(cooking)).", "Oven the docs."),
        ];
        let mut src = String::from(PLAIN);
        for (md, want) in cases {
            src += &format!("#assert.eq(plain[{}], {}, message: {})\n", typ(md).trim(), str_lit(want), str_lit(md));
        }
        match compile("readback", &src) {
            None => {}
            Some(r) => r.unwrap_or_else(|e| panic!("{e}\n{src}")),
        }
    }

    #[test]
    fn a_document_with_everything_compiles() {
        let md = "---\ntitle: Sample\n---\n\n# Title\n\nA paragraph with **bold**, *italic*, ~~struck~~, `code`, a [link](https://typst.app) and [[a note]].[^n]\n\n## Lists\n\n- one\n- two\n  1. nested\n  2. numbered\n- [ ] todo\n- [x] done\n\n7. seven\n8. eight\n\n-\n- after an empty item\n\nLine one  \nline two\n\n---\n\n```rust\nfn main() { println!(\"hi\"); }\n```\n\n```{=typst}\n#text(fill: red)[raw Typst]\n```\n\n<!-- a comment -->\n\n[^n]: The footnote, used once.\n";
        let blocks = format!(
            "## Blocks\n\n| A | B |\n|---|---|\n| 1 | *two* |\n\n## Revision history\n\n| Date | Rev | Change |\n|---|---|---|\n| 2026-11-26 | A | First |\n\n\
             ## Wide table\n\n| a | b | c | d | e |\n|---|---|---|---|---|\n| 1 | 2 | 3 | 4 | 5 |\n\n\
             > [!warning] Hot surface\n> The cure oven runs at 200 °C.\n\n> [!tip]-\n> - folded away\n\n> A plain quote\n>\n> > nested\n\n\
             ![Figure 1. A figure](fig.svg)\n\n## Wide listing\n\n```\n{}\n```\n\nAfter the sideways page.\n",
            "z".repeat(150)
        );
        let src = format!("{FALLBACKS}{}{}", typ(md), typ(&blocks));
        match compile("everything", &src) {
            None => {}
            Some(r) => r.unwrap_or_else(|e| panic!("{e}\n{src}")),
        }
    }
}
