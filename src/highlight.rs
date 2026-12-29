//! Colours Markdown in the editor (headings, emphasis, code, links, quotes, callouts, lists).
//! `code_colours.rs` does the other languages, with the same `Builder`.

use crate::callout;
use crate::note_templates::{self, Tag};
use crate::theme::{self, EditorTheme};
use egui::text::{LayoutJob, TextFormat};
use egui::{Color32, FontFamily, FontId};

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Kind {
    #[default]
    Normal,
    Heading,
    Strong,
    Emphasis,
    Code,
    Link,
    Quote,
    /// A callout's first line in its type colour: the `[!kind]` marker (bold) or the title.
    Callout(callout::Kind, bool),
    List,
    Markup,
    // the rest are only in code (code_colours.rs)
    Comment,
    String,
    Keyword,
    Function,
    Type,
    /// A key in YAML or TOML.
    Key,
    /// Numbers, and constants such as `true`.
    Number,
    /// Python's `self`.
    This,
    Decorator,
}

fn color(t: &EditorTheme, k: Kind) -> Color32 {
    match k {
        Kind::Normal => t.fg,
        Kind::Heading => t.heading,
        Kind::Strong => t.strong,
        Kind::Emphasis => t.emphasis,
        Kind::Code => t.code,
        Kind::Link => t.link,
        Kind::Quote => t.quote,
        Kind::Callout(k, _) => theme::callout_color(k, t.dark),
        Kind::List => t.list,
        Kind::Markup => t.markup,
        Kind::Comment => t.quote,
        Kind::String => t.code,
        Kind::Keyword => t.syntax.keyword,
        Kind::Function => t.syntax.function,
        Kind::Type => t.syntax.kind,
        Kind::Key => t.syntax.key,
        Kind::Number => t.syntax.number,
        Kind::This => t.syntax.this,
        Kind::Decorator => t.syntax.decorator,
    }
}

pub struct Builder<'a> {
    pub job: LayoutJob,
    theme: &'a EditorTheme,
    size: f32,
    line_height: f32,
}

impl<'a> Builder<'a> {
    pub fn new(theme: &'a EditorTheme, size: f32, line_height: f32) -> Self {
        Self { job: LayoutJob::default(), theme, size, line_height }
    }

    pub fn push(&mut self, s: &str, k: Kind) {
        if s.is_empty() {
            return;
        }
        let bold = matches!(k, Kind::Heading | Kind::Strong | Kind::Callout(_, true));
        let fmt = TextFormat {
            font_id: FontId::new(self.size, if bold { FontFamily::Name("mono-bold".into()) } else { FontFamily::Monospace }),
            color: color(self.theme, k),
            italics: match k {
                Kind::Emphasis => true,
                Kind::Comment | Kind::This => self.theme.syntax.italics,
                _ => false,
            },
            line_height: Some(self.line_height),
            ..Default::default()
        };
        self.job.append(s, 0.0, fmt);
    }
}

/// An HTML comment still open at the end of a line.
#[derive(Clone, Copy, PartialEq)]
enum Comment {
    Closed,
    /// It started a line, so it's an HTML block: it runs to `-->`, past blank lines too.
    Block,
    /// It started inside a paragraph: it also ends where the paragraph does, at a blank line.
    Para,
}

/// A wikilink that `s` starts with, `[[Note|alias]]` or `![[Note]]`: where the text it shows starts and ends, and
/// where the link itself does.
fn wikilink(s: &str) -> Option<(std::ops::Range<usize>, usize)> {
    let open = if s.starts_with("[[") { 2 } else if s.starts_with("![[") { 3 } else { return None };
    let close = open + s[open..].find("]]")?;
    let inner = &s[open..close];
    if inner.trim().is_empty() || inner.contains("[[") {
        return None;
    }
    Some((open + inner.find('|').map_or(0, |bar| bar + 1)..close, close + 2))
}

/// Inline spans of one line: `code`, **strong**, *emphasis*, [links](url), [[wikilinks]], tags and `<!-- -->`.
/// Returns true when the line ends inside an HTML comment.
fn inline(b: &mut Builder, line: &str, base: Kind) -> bool {
    let bytes = line.as_bytes();
    let mut i = 0;
    let mut plain_start = 0;
    let flush = |b: &mut Builder, from: usize, to: usize| {
        if to > from {
            b.push(&line[from..to], base);
        }
    };
    while i < bytes.len() {
        let c = bytes[i];
        if c == b'`' {
            let ticks = bytes[i..].iter().take_while(|x| **x == b'`').count();
            let pat = &line[i..i + ticks];
            if let Some(end) = line[i + ticks..].find(pat) {
                flush(b, plain_start, i);
                let stop = i + ticks + end + ticks;
                b.push(&line[i..stop], Kind::Code);
                i = stop;
                plain_start = i;
                continue;
            }
        } else if (c == b'*' || c == b'_') && i + 1 < bytes.len() && bytes[i + 1] == c {
            let pat = &line[i..i + 2];
            if let Some(end) = line[i + 2..].find(pat) {
                if end > 0 {
                    flush(b, plain_start, i);
                    b.push(pat, Kind::Markup);
                    b.push(&line[i + 2..i + 2 + end], Kind::Strong);
                    b.push(pat, Kind::Markup);
                    i = i + 2 + end + 2;
                    plain_start = i;
                    continue;
                }
            }
        } else if (c == b'*' || c == b'_') && i + 1 < bytes.len() && bytes[i + 1] != b' ' {
            let pat = &line[i..i + 1];
            let word_start = i == 0 || !bytes[i - 1].is_ascii_alphanumeric();
            if word_start {
                if let Some(end) = line[i + 1..].find(pat) {
                    if end > 0 {
                        flush(b, plain_start, i);
                        b.push(pat, Kind::Markup);
                        b.push(&line[i + 1..i + 1 + end], Kind::Emphasis);
                        b.push(pat, Kind::Markup);
                        i = i + 1 + end + 1;
                        plain_start = i;
                        continue;
                    }
                }
            }
        } else if c == b'~' && line[i..].starts_with("~~") {
            if let Some(end) = line[i + 2..].find("~~") {
                flush(b, plain_start, i);
                b.push(&line[i..i + 2 + end + 2], Kind::Markup);
                i = i + 2 + end + 2;
                plain_start = i;
                continue;
            }
        } else if let Some((shown, len)) = wikilink(&line[i..]) {
            flush(b, plain_start, i);
            b.push(&line[i..i + shown.start], Kind::Markup);
            b.push(&line[i + shown.start..i + shown.end], Kind::Link);
            b.push(&line[i + shown.end..i + len], Kind::Markup);
            i += len;
            plain_start = i;
            continue;
        } else if c == b'[' || (c == b'!' && line[i..].starts_with("![")) {
            let open = if c == b'!' { i + 1 } else { i };
            if let Some(close) = line[open..].find("](") {
                let close = open + close;
                if let Some(paren) = line[close + 2..].find(')') {
                    let stop = close + 2 + paren + 1;
                    flush(b, plain_start, i);
                    b.push(&line[i..open + 1], Kind::Markup);
                    b.push(&line[open + 1..close], Kind::Link);
                    b.push(&line[close..stop], Kind::Markup);
                    i = stop;
                    plain_start = i;
                    continue;
                }
            }
        } else if line[i..].starts_with("<!--") {
            flush(b, plain_start, i);
            match line[i + 4..].find("-->") {
                Some(end) => {
                    let stop = i + 4 + end + 3;
                    b.push(&line[i..stop], Kind::Markup);
                    i = stop;
                    plain_start = i;
                    continue;
                }
                None => {
                    b.push(&line[i..], Kind::Markup);
                    return true;
                }
            }
        } else if c == b'<' {
            if let Some(end) = line[i..].find('>') {
                let tag = &line[i..i + end + 1];
                if tag.len() > 2 && (tag.as_bytes()[1].is_ascii_alphabetic() || tag.as_bytes()[1] == b'/') {
                    flush(b, plain_start, i);
                    b.push(tag, Kind::Markup);
                    i += end + 1;
                    plain_start = i;
                    continue;
                }
            }
        }
        // advance one character
        i += line[i..].chars().next().map(|ch| ch.len_utf8()).unwrap_or(1);
    }
    flush(b, plain_start, bytes.len());
    false
}

/// How deeply a line is quoted, and where its text starts after the `>` markers. Up to three
/// spaces may come before each `>`; four or more after the last one make a code block, so the
/// returned position then still points at the spaces.
fn quote_prefix(line: &str) -> (usize, usize) {
    let spaces = |s: &str| s.len() - s.trim_start_matches(' ').len();
    let (mut depth, mut pos) = (0, 0);
    loop {
        let n = spaces(&line[pos..]);
        if n > 3 || !line[pos + n..].starts_with('>') {
            break;
        }
        depth += 1;
        pos += n + 1;
        if line[pos..].starts_with(' ') {
            pos += 1;
        }
    }
    let n = spaces(&line[pos..]);
    if n <= 3 {
        pos += n;
    }
    (depth, pos)
}

/// Text with no colouring, for files that are neither Markdown nor a language `code_colours.rs` knows.
pub fn plain_job(text: &str, theme: &EditorTheme, size: f32, line_height: f32) -> LayoutJob {
    let fmt = TextFormat {
        font_id: FontId::new(size, FontFamily::Monospace),
        color: theme.fg,
        line_height: Some(line_height),
        ..Default::default()
    };
    LayoutJob::single_section(text.to_string(), fmt)
}

pub fn layout_job(text: &str, theme: &EditorTheme, size: f32, line_height: f32) -> LayoutJob {
    let mut b = Builder::new(theme, size, line_height);
    let mut in_fence = false;
    let mut comment = Comment::Closed;
    // how deeply the previous line was quoted: a callout marker only counts where a quote starts
    let mut prev_depth = 0;
    // the front matter, found the way the preview finds it. It's YAML, not Markdown: `#` starts a
    // comment there, not a heading.
    let front = if text.starts_with("---") { text.len() - crate::preview::strip_front_matter(text).len() } else { 0 };
    let mut pos = 0;
    for line_nl in text.split_inclusive('\n') {
        let mut depth = 0;
        let in_front = pos < front;
        pos += line_nl.len();
        let (line, nl) = match line_nl.strip_suffix('\n') {
            Some(l) => (l, "\n"),
            None => (line_nl, ""),
        };
        let t = line.trim_start();
        if in_front {
            let comment = t.starts_with('#') || t.trim_end() == "---";
            b.push(line, if comment { Kind::Markup } else { Kind::Normal });
        } else if comment == Comment::Para && t.is_empty() {
            comment = Comment::Closed;
            b.push(line, Kind::Normal);
        } else if comment != Comment::Closed {
            match line.find("-->") {
                Some(end) => {
                    b.push(&line[..end + 3], Kind::Markup);
                    comment = if inline(&mut b, &line[end + 3..], Kind::Normal) { Comment::Para } else { Comment::Closed };
                }
                None => b.push(line, Kind::Markup),
            }
        } else if t.starts_with("```") || t.starts_with("~~~") {
            in_fence = !in_fence;
            b.push(line, Kind::Code);
        } else if in_fence {
            b.push(line, Kind::Code);
        } else if t.starts_with("<!--") && line.len() - t.len() <= 3 {
            // an HTML block
            b.push(&line[..line.len() - t.len()], Kind::Normal);
            if inline(&mut b, t, Kind::Normal) {
                comment = Comment::Block;
            }
        } else if t.starts_with('#') && t.trim_start_matches('#').starts_with(' ') {
            b.push(line, Kind::Heading);
        } else if t.starts_with('>') {
            let head;
            (depth, head) = quote_prefix(line);
            match callout::callout_header(&line[head..]).filter(|_| depth > prev_depth) {
                Some(c) => {
                    let marker = head + c.marker_len;
                    b.push(&line[..head], Kind::Quote);
                    b.push(&line[head..marker], Kind::Callout(c.kind, true));
                    b.push(&line[marker..], Kind::Callout(c.kind, false));
                }
                None => b.push(line, Kind::Quote),
            }
        } else if t == "---" || t == "***" || t == "___" {
            b.push(line, Kind::Markup);
        } else if let Some(head) = crate::markup::list_mark_end(line) {
            b.push(&line[..head], Kind::List);
            if inline(&mut b, &line[head..], Kind::Normal) {
                comment = Comment::Para;
            }
        } else if line.starts_with("    ") || line.starts_with('\t') {
            b.push(line, Kind::Code);
        } else if inline(&mut b, line, Kind::Normal) {
            comment = Comment::Para;
        }
        b.push(nl, Kind::Normal);
        prev_depth = depth;
    }
    if text.is_empty() {
        return plain_job(text, theme, size, line_height);
    }
    b.job
}

/// A template for new notes: a note's colours, with the template's tags in colours of their own.
pub fn template_job(text: &str, theme: &EditorTheme, size: f32, line_height: f32) -> LayoutJob {
    let parts = note_templates::parts(text);
    // Markdown is shown the text without what's in the tags, or it would take a `#` in a comment for a
    // heading. Only ASCII characters are changed, so every byte stays where it is.
    let mut seen = String::with_capacity(text.len());
    let mut at = 0;
    for (tag, kind) in &parts.tags {
        seen.push_str(&text[at..tag.start]);
        let stand_in = if *kind == Tag::Blank { 'x' } else { ' ' };
        seen.extend(text[tag.clone()].chars().map(|c| if c.is_ascii() && c != '\n' { stand_in } else { c }));
        at = tag.end;
    }
    seen.push_str(&text[at..]);

    // each front matter on its own, because only the first thing in a note is one
    let mut job = LayoutJob::default();
    let ends = parts.front.iter().flat_map(|f| [f.start, f.end]).chain([text.len()]);
    let mut from = 0;
    for to in ends {
        let part = layout_job(&seen[from..to], theme, size, line_height);
        job.sections.extend(part.sections.into_iter().map(|mut s| {
            s.byte_range = s.byte_range.start + from..s.byte_range.end + from;
            s
        }));
        from = to;
    }
    job.text = text.into();
    let colours: Vec<_> = parts
        .tags
        .into_iter()
        .map(|(tag, kind)| (tag, color(theme, if kind == Tag::Comment { Kind::Comment } else { Kind::Keyword })))
        .collect();
    restyle(&mut job, &colours, |format, colour| format.color = colour);
    job
}

/// Underlines byte ranges (spelling and grammar findings), each in its own colour. The ranges must be
/// sorted by their start.
pub fn underline(job: &mut LayoutJob, ranges: &[(std::ops::Range<usize>, Color32)]) {
    restyle(job, ranges, |format, colour| format.underline = egui::Stroke::new(1.5_f32, colour));
}

/// Changes the format of byte ranges, sorted by their start, by splitting the job's sections.
fn restyle(job: &mut LayoutJob, ranges: &[(std::ops::Range<usize>, Color32)], change: impl Fn(&mut TextFormat, Color32)) {
    if ranges.is_empty() {
        return;
    }
    let mut out = Vec::with_capacity(job.sections.len() + ranges.len() * 2);
    let mut ri = 0;
    for sec in job.sections.drain(..) {
        let mut pos = sec.byte_range.start;
        let end = sec.byte_range.end;
        while pos < end {
            while ri < ranges.len() && ranges[ri].0.end <= pos {
                ri += 1;
            }
            let (next, marked) = match ranges.get(ri) {
                Some((r, color)) if r.start <= pos => (r.end.min(end), Some(*color)),
                Some((r, _)) if r.start < end => (r.start, None),
                _ => (end, None),
            };
            let mut s = sec.clone();
            s.byte_range = pos..next;
            s.leading_space = if pos == sec.byte_range.start { sec.leading_space } else { 0.0 };
            if let Some(color) = marked {
                change(&mut s.format, color);
            }
            out.push(s);
            pos = next;
        }
    }
    job.sections = out;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn covers_all_text() {
        let t = crate::theme::editor_theme("vscodedark");
        let src = "# Head\nSome **bold** and *it* `code` [l](u) <b>x</b> é\n```\nfn\n```\n* item\n> [!warning]- Hot é\n> body\n";
        let job = layout_job(src, t, 16.0, 23.0);
        assert_eq!(job.text, src);
    }

    /// A template looks like the note it makes, and its tags stand out. What's in a tag isn't Markdown.
    #[test]
    fn a_template_has_a_notes_colours_and_its_tags_their_own() {
        let t = crate::theme::editor_theme("Nótt");
        let src = "---\npyroxene:\n  # why é\n---\n{# é\n# not a heading\n```\n#}\n---\n# also why\na: {{ b | yaml }}\n---\n# About {{ c_d_e }}\n\n{% if é %}\n**bold**\n";
        let job = template_job(src, t, 16.0, 23.0);
        assert_eq!(job.text, src);
        let mut at = 0;
        for s in &job.sections {
            assert_eq!(s.byte_range.start, at, "no gaps");
            at = s.byte_range.end;
            assert!(src.is_char_boundary(at));
        }
        assert_eq!(at, src.len());
        let colour = |piece: &str| {
            let at = src.find(piece).unwrap();
            job.sections.iter().find(|s| s.byte_range.contains(&at)).unwrap().format.color
        };
        let want = [
            ("  # why", Kind::Markup), ("{# é", Kind::Comment), ("# not a", Kind::Comment), ("# also", Kind::Markup), ("a: ", Kind::Normal), ("{{ b", Kind::Keyword),
            ("# About", Kind::Heading), ("{{ c_d_e", Kind::Keyword), ("{% if", Kind::Keyword), ("bold", Kind::Strong),
        ];
        for (piece, kind) in want {
            assert_eq!(colour(piece), color(t, kind), "{piece:?}");
        }
    }

    /// The colour and boldness of the piece of the job that is exactly `piece`.
    fn style_of(job: &LayoutJob, piece: &str) -> (Color32, bool) {
        let s = job.sections.iter().find(|s| &job.text[s.byte_range.clone()] == piece);
        let s = s.unwrap_or_else(|| panic!("no section {piece:?} in {:?}", job.sections.iter().map(|s| &job.text[s.byte_range.clone()]).collect::<Vec<_>>()));
        (s.format.color, s.format.font_id.family == FontFamily::Name("mono-bold".into()))
    }

    /// A wikilink is coloured like `[text](address)`: what it shows as a link, and the rest dimmed.
    #[test]
    fn wikilinks_are_coloured_as_links() {
        let t = crate::theme::editor_theme("vscodedark");
        let src = "é [[Cure Oven]], [[Oven#Night|the oven]] and ![[Costs]], not `[[code]]` or [[]] or [[open\n";
        let job = layout_job(src, t, 16.0, 23.0);
        assert_eq!(job.text, src);
        for shown in ["Cure Oven", "the oven", "Costs"] {
            assert_eq!(style_of(&job, shown).0, t.link, "{shown}");
        }
        for rest in ["[[Oven#Night|", "![["] {
            assert_eq!(style_of(&job, rest).0, t.markup, "{rest}");
        }
        assert_eq!(style_of(&job, "`[[code]]`").0, t.code);
        assert_eq!(style_of(&job, " or [[]] or [[open").0, t.fg);
    }

    #[test]
    fn callout_first_lines_take_their_type_colour() {
        for name in ["vscodedark", "Dagr"] {
            let t = crate::theme::editor_theme(name);
            let warning = theme::callout_color(callout::Kind::Warning, t.dark);
            let job = layout_job("> [!warning]- Hot surface\n> body", t, 16.0, 23.0);
            assert_eq!(style_of(&job, "> "), (t.quote, false));
            assert_eq!(style_of(&job, "[!warning]-"), (warning, true));
            assert_eq!(style_of(&job, " Hot surface"), (warning, false));
            assert_eq!(style_of(&job, "> body"), (t.quote, false));
        }
    }

    /// `#` in front matter is a YAML comment, not a heading. New Document from Typst Template writes many.
    #[test]
    fn front_matter_comments_are_not_headings() {
        let t = crate::theme::editor_theme("vscodedark");
        let job = layout_job("---\ntitle: **Not bold**\n# paper: \"us-letter\"\n---\n# Heading\n", t, 16.0, 23.0);
        assert_eq!(style_of(&job, "# paper: \"us-letter\""), (t.markup, false));
        assert_eq!(style_of(&job, "title: **Not bold**"), (t.fg, false), "values aren't Markdown");
        assert_eq!(style_of(&job, "---"), (t.markup, false));
        assert_eq!(style_of(&job, "# Heading"), (t.heading, true), "after the front matter, # is a heading again");
        // a document that doesn't start with front matter is unchanged
        let job = layout_job("# Heading\n---\n# Also a heading\n", t, 16.0, 23.0);
        assert_eq!(style_of(&job, "# Also a heading"), (t.heading, true));
    }

    /// HTML comments are dimmed like tags, across lines too. One that starts a line is an HTML block
    /// and runs to `-->` even past a blank line; one inside a paragraph also ends with the paragraph.
    #[test]
    fn html_comments_are_dimmed() {
        let t = crate::theme::editor_theme("vscodedark");
        let src = "Before\n<!--\nhidden\n\nstill hidden\n-->\nshown <!-- inline --> after\n- open <!-- here\n  hidden too\n\n# Heading\n";
        let job = layout_job(src, t, 16.0, 23.0);
        assert_eq!(job.text, src);
        assert_eq!(style_of(&job, "Before"), (t.fg, false));
        for piece in ["<!--", "hidden", "still hidden", "-->", "<!-- inline -->", "<!-- here", "  hidden too"] {
            assert_eq!(style_of(&job, piece), (t.markup, false), "{piece:?}");
        }
        assert_eq!(style_of(&job, "shown "), (t.fg, false));
        assert_eq!(style_of(&job, " after"), (t.fg, false));
        assert_eq!(style_of(&job, "# Heading"), (t.heading, true), "a blank line ends the paragraph's comment");
        // in code, `<!--` is only text and opens nothing
        let job = layout_job("`<!--` code\n```\n<!--\n```\nafter\n    <!--\nlast", t, 16.0, 23.0);
        assert_eq!(style_of(&job, "`<!--`"), (t.code, false));
        assert_eq!(style_of(&job, "<!--"), (t.code, false));
        assert_eq!(style_of(&job, "after"), (t.fg, false));
        assert_eq!(style_of(&job, "last"), (t.fg, false));
    }

    #[test]
    fn callouts_nested_in_quotes_and_lists_are_coloured() {
        let t = crate::theme::editor_theme("vscodedark");
        let job = layout_job("> [!note] Outer\n> > [!tip] Inner\n- item\n\n  > [!danger]", t, 16.0, 23.0);
        assert_eq!(style_of(&job, "[!note]").0, theme::callout_color(callout::Kind::Note, t.dark));
        assert_eq!(style_of(&job, "> > ").0, t.quote);
        assert_eq!(style_of(&job, "[!tip]").0, theme::callout_color(callout::Kind::Tip, t.dark));
        assert_eq!(style_of(&job, "[!danger]").0, theme::callout_color(callout::Kind::Danger, t.dark));
    }

    #[test]
    fn markers_that_are_not_callouts_stay_quote_coloured() {
        let t = crate::theme::editor_theme("vscodedark");
        // not on the first line of the quote, inside a code block, or not a marker at all
        for src in ["> text\n> [!note] x", ">\n> [!note] late", ">     [!note] code", "> [note] x", "> [! note] x"] {
            let job = layout_job(src, t, 16.0, 23.0);
            for s in &job.sections {
                if !job.text[s.byte_range.clone()].trim().is_empty() {
                    assert_eq!(s.format.color, t.quote, "{src:?}");
                }
            }
        }
    }
}
