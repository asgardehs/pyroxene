//! Markdown preview: parse with pulldown-cmark into simple blocks, then draw them with egui.

use crate::callout::{self, Callout, Fold, Kind};
use crate::code_colours::Language;
use crate::links::Link;
use crate::pictures::Picture;
use crate::theme::{self, PreviewTheme};
use egui::collapsing_header::CollapsingState;
use egui::epaint::text::PlacedRow;
use egui::text::{Galley, LayoutJob, TextFormat};
use egui::{Color32, CornerRadius, FontFamily, FontId, Margin, Rect, Sense, Stroke, Ui, Vec2};
use pulldown_cmark::{Alignment, CodeBlockKind, Event, HeadingLevel, LinkType, Options, Tag, TagEnd};
use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use typst_syntax::{LinkedNode, SyntaxKind};

#[derive(Clone, Default, Debug)]
pub struct Style {
    pub bold: bool,
    pub italic: bool,
    pub strike: bool,
    pub code: bool,
    pub underline: bool,
    pub mark: bool,
    pub small: bool,
    /// This is an image, and the text is its description
    pub image: Option<Link>,
    pub link: Option<Link>,
}

#[derive(Clone, Debug)]
pub struct Span {
    pub text: String,
    pub style: Style,
}

#[derive(Debug)]
pub enum Block {
    Heading(usize, Vec<Span>),
    Para(Vec<Span>),
    Code(String, String),
    /// A quote, or a callout when it starts with `[!kind]`.
    Quote(Option<Header>, Vec<Block>),
    List(Option<u64>, Vec<Item>),
    Rule,
    Table(Vec<Alignment>, Vec<Vec<Span>>, Vec<Vec<Vec<Span>>>),
}

/// A callout's header line. `title` is the rest of the line after the `[!kind]` marker, with its
/// formatting kept. It's empty when the callout has no title.
#[derive(Debug)]
pub struct Header {
    pub callout: Callout,
    pub title: Vec<Span>,
}

#[derive(Debug, Default)]
pub struct Item {
    pub task: Option<bool>,
    pub blocks: Vec<Block>,
}

enum Frame {
    Root(Vec<Block>),
    Quote(Option<Header>, Vec<Block>),
    List(Option<u64>, Vec<Item>),
    Item(Item),
}

impl Frame {
    fn push(&mut self, b: Block) {
        match self {
            Frame::Root(v) | Frame::Quote(_, v) => v.push(b),
            Frame::Item(i) => i.blocks.push(b),
            Frame::List(_, items) => {
                if let Some(last) = items.last_mut() {
                    last.blocks.push(b)
                }
            }
        }
    }
}

pub fn options() -> Options {
    Options::ENABLE_TABLES
        | Options::ENABLE_STRIKETHROUGH
        | Options::ENABLE_TASKLISTS
        | Options::ENABLE_FOOTNOTES
        | Options::ENABLE_HEADING_ATTRIBUTES
        | Options::ENABLE_WIKILINKS
}

/// Drops a leading YAML front matter block.
pub fn strip_front_matter(md: &str) -> &str {
    let t = md.strip_prefix('\u{feff}').unwrap_or(md);
    if let Some(rest) = t.strip_prefix("---\n").or_else(|| t.strip_prefix("---\r\n")) {
        let mut pos = 0;
        for line in rest.split_inclusive('\n') {
            if line.trim_end() == "---" {
                return &rest[pos + line.len()..];
            }
            pos += line.len();
        }
    }
    t
}

/// Drops the `marker` bytes (`[!kind]` and the fold sign) from the start of a callout's first
/// line. pulldown-cmark splits the marker into several pieces of text, which this walks across.
fn strip_marker(mut spans: Vec<Span>, mut marker: usize) -> Vec<Span> {
    for s in spans.iter_mut() {
        if marker == 0 {
            break;
        }
        let cut = marker.min(s.text.len());
        if !s.text.is_char_boundary(cut) {
            break;
        }
        s.text.drain(..cut);
        marker -= cut;
    }
    spans.retain(|s| !s.text.is_empty() || s.style.image.is_some());
    if let Some(first) = spans.first_mut() {
        first.text = first.text.trim_start().to_string();
    }
    if let Some(last) = spans.last_mut() {
        last.text = last.text.trim_end().to_string();
    }
    spans.retain(|s| !s.text.is_empty() || s.style.image.is_some());
    spans
}

pub(crate) fn strip_tags(html: &str) -> String {
    let mut out = String::new();
    let mut in_tag = false;
    for c in html.chars() {
        match c {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => out.push(c),
            _ => {}
        }
    }
    out.replace("&nbsp;", "\u{a0}").replace("&amp;", "&").replace("&lt;", "<").replace("&gt;", ">")
}

/// Removes HTML comments, then tags, from a whole HTML block. Clean the block in one go: a comment
/// can span several of the lines the parser hands over.
pub(crate) fn html_text(html: &str) -> String {
    let mut rest = html;
    let mut out = String::new();
    while let Some(i) = rest.find("<!--") {
        out.push_str(&rest[..i]);
        rest = match rest[i + 4..].find("-->") {
            Some(j) => &rest[i + 4 + j + 3..],
            None => "",
        };
    }
    out.push_str(rest);
    strip_tags(&out)
}

/// A table while it's being read: the column alignments, the header cells, and the body rows.
fn link_to(kind: LinkType, target: &str) -> Link {
    match kind {
        LinkType::WikiLink { .. } => Link::Note(target.into()),
        _ => Link::Url(target.into()),
    }
}

type TableParts = (Vec<Alignment>, Vec<Vec<Span>>, Vec<Vec<Vec<Span>>>);

pub fn parse(md: &str, soft_as_hard: bool) -> Vec<Block> {
    let md = strip_front_matter(md);
    let mut stack = vec![Frame::Root(Vec::new())];
    let mut spans: Vec<Span> = Vec::new();
    let mut style = Style::default();
    let mut links: Vec<Link> = Vec::new();
    let mut code: Option<(String, String)> = None;
    let mut heading: Option<usize> = None;
    let mut image_alt: Option<(Link, String)> = None;
    // an HTML block's lines, gathered until it ends
    let mut html: Option<String> = None;
    // table state
    let mut table: Option<TableParts> = None;
    let mut row: Vec<Vec<Span>> = Vec::new();
    let mut in_head = false;
    // where the quote that was just opened starts, until the next event
    let mut quote_start: Option<usize> = None;
    // while reading a callout's first line: the length of its `[!kind]` marker
    let mut title_marker: Option<usize> = None;

    fn flush(stack: &mut [Frame], spans: &mut Vec<Span>) {
        if spans.iter().any(|s| !s.text.trim().is_empty() || s.style.image.is_some()) {
            let v = std::mem::take(spans);
            stack.last_mut().unwrap().push(Block::Para(v));
        } else {
            spans.clear();
        }
    }

    fn end_title(stack: &mut [Frame], spans: &mut Vec<Span>, marker: usize) {
        let title = strip_marker(std::mem::take(spans), marker);
        if let Some(Frame::Quote(Some(h), _)) = stack.last_mut() {
            h.title = title;
        }
    }

    // A dropped comment or tag leaves the spaces from both sides of it, in two pieces of text. Like a
    // browser, keep only the first: none at the start of a line, one between words.
    let push_text = |spans: &mut Vec<Span>, style: &Style, links: &[Link], text: &str| {
        let after_space = match spans.last() {
            Some(s) => !s.style.code && s.style.image.is_none() && s.text.ends_with([' ', '\n']),
            None => true,
        };
        let text = if after_space { text.trim_start_matches(' ') } else { text };
        if text.is_empty() {
            return;
        }
        let mut st = style.clone();
        st.link = links.last().cloned();
        spans.push(Span { text: text.to_string(), style: st });
    };

    // An HTML block becomes a paragraph of its text, with white space collapsed the way a browser
    // shows it (and the way the Typst export writes it).
    let html_para = |stack: &mut [Frame], spans: &mut Vec<Span>, style: &Style, links: &[Link], h: &str| {
        let t = html_text(h).split_whitespace().collect::<Vec<_>>().join(" ");
        if !t.is_empty() {
            push_text(spans, style, links, &t);
            flush(stack, spans);
        }
    };

    for (ev, range) in crate::links::events(md) {
        // A callout is a quote whose first line, read straight from the source, is `[!kind] ...`.
        // The parser splits that text into pieces, so it isn't put back together from the events.
        if let (Some(qs), Event::Start(Tag::Paragraph)) = (quote_start.take(), &ev) {
            if let Some(c) = callout::at_quote_start(md, qs, range.start) {
                if let Some(Frame::Quote(h, _)) = stack.last_mut() {
                    title_marker = Some(c.marker_len);
                    *h = Some(Header { callout: c, title: Vec::new() });
                }
            }
        }
        if let Some((_, buf)) = code.as_mut() {
            match ev {
                Event::Text(t) => {
                    buf.push_str(&t);
                    continue;
                }
                Event::End(TagEnd::CodeBlock) => {
                    let (lang, buf) = code.take().unwrap();
                    stack.last_mut().unwrap().push(Block::Code(lang, buf.trim_end_matches('\n').to_string()));
                    continue;
                }
                _ => continue,
            }
        }
        if let Some(buf) = html.as_mut() {
            match ev {
                Event::Html(h) | Event::Text(h) => buf.push_str(&h),
                Event::End(TagEnd::HtmlBlock) => {
                    let h = html.take().unwrap();
                    html_para(&mut stack, &mut spans, &style, &links, &h);
                }
                _ => {}
            }
            continue;
        }
        if let Some((_, alt)) = image_alt.as_mut() {
            match ev {
                Event::Text(t) | Event::Code(t) => {
                    alt.push_str(&t);
                    continue;
                }
                Event::End(TagEnd::Image) => {
                    let (url, alt) = image_alt.take().unwrap();
                    let mut st = style.clone();
                    st.image = Some(url);
                    st.link = links.last().cloned();
                    spans.push(Span { text: alt, style: st });
                    continue;
                }
                _ => continue,
            }
        }
        match ev {
            Event::Start(tag) => match tag {
                Tag::Paragraph => flush(&mut stack, &mut spans),
                Tag::Heading { level, .. } => {
                    flush(&mut stack, &mut spans);
                    heading = Some(match level {
                        HeadingLevel::H1 => 1,
                        HeadingLevel::H2 => 2,
                        HeadingLevel::H3 => 3,
                        HeadingLevel::H4 => 4,
                        HeadingLevel::H5 => 5,
                        HeadingLevel::H6 => 6,
                    });
                }
                Tag::BlockQuote(_) => {
                    flush(&mut stack, &mut spans);
                    stack.push(Frame::Quote(None, Vec::new()));
                    quote_start = Some(range.start);
                }
                Tag::CodeBlock(kind) => {
                    flush(&mut stack, &mut spans);
                    let lang = match kind {
                        CodeBlockKind::Fenced(l) => l.to_string(),
                        CodeBlockKind::Indented => String::new(),
                    };
                    code = Some((lang, String::new()));
                }
                Tag::List(start) => {
                    flush(&mut stack, &mut spans);
                    stack.push(Frame::List(start, Vec::new()));
                }
                Tag::Item => {
                    flush(&mut stack, &mut spans);
                    stack.push(Frame::Item(Item::default()));
                }
                Tag::Table(al) => {
                    flush(&mut stack, &mut spans);
                    table = Some((al, Vec::new(), Vec::new()));
                }
                Tag::TableHead => {
                    in_head = true;
                    row.clear();
                }
                Tag::TableRow => row.clear(),
                Tag::TableCell => spans.clear(),
                Tag::Emphasis => style.italic = true,
                Tag::Strong => style.bold = true,
                Tag::Strikethrough => style.strike = true,
                Tag::Link { link_type, dest_url, .. } => links.push(link_to(link_type, &dest_url)),
                Tag::Image { link_type, dest_url, .. } => image_alt = Some((link_to(link_type, &dest_url), String::new())),
                Tag::HtmlBlock => {
                    flush(&mut stack, &mut spans);
                    html = Some(String::new());
                }
                _ => {}
            },
            Event::End(tag) => match tag {
                TagEnd::Paragraph => {
                    if let Some(marker) = title_marker.take() {
                        end_title(&mut stack, &mut spans, marker);
                    }
                    flush(&mut stack, &mut spans)
                }
                TagEnd::Heading(_) => {
                    let v = std::mem::take(&mut spans);
                    stack.last_mut().unwrap().push(Block::Heading(heading.take().unwrap_or(1), v));
                }
                TagEnd::BlockQuote(_) => {
                    flush(&mut stack, &mut spans);
                    if let Some(Frame::Quote(h, v)) = stack.pop() {
                        stack.last_mut().unwrap().push(Block::Quote(h, v));
                    }
                }
                TagEnd::Item => {
                    flush(&mut stack, &mut spans);
                    if let Some(Frame::Item(it)) = stack.pop() {
                        if let Some(Frame::List(_, items)) = stack.last_mut() {
                            items.push(it);
                        }
                    }
                }
                TagEnd::List(_) => {
                    flush(&mut stack, &mut spans);
                    if let Some(Frame::List(start, items)) = stack.pop() {
                        stack.last_mut().unwrap().push(Block::List(start, items));
                    }
                }
                TagEnd::TableCell => row.push(std::mem::take(&mut spans)),
                TagEnd::TableHead => {
                    in_head = false;
                    if let Some(t) = table.as_mut() {
                        t.1 = std::mem::take(&mut row);
                    }
                }
                TagEnd::TableRow => {
                    if let Some(t) = table.as_mut() {
                        t.2.push(std::mem::take(&mut row));
                    }
                }
                TagEnd::Table => {
                    if let Some((a, h, r)) = table.take() {
                        stack.last_mut().unwrap().push(Block::Table(a, h, r));
                    }
                }
                TagEnd::Emphasis => style.italic = false,
                TagEnd::Strong => style.bold = false,
                TagEnd::Strikethrough => style.strike = false,
                TagEnd::Link => {
                    links.pop();
                }
                _ => {}
            },
            Event::Text(t) => push_text(&mut spans, &style, &links, &t),
            Event::Code(t) => {
                let mut st = style.clone();
                st.code = true;
                st.link = links.last().cloned();
                spans.push(Span { text: t.to_string(), style: st });
            }
            // the end of a callout's first line: everything so far is its title
            Event::SoftBreak | Event::HardBreak if title_marker.is_some() => {
                end_title(&mut stack, &mut spans, title_marker.take().unwrap_or(0))
            }
            Event::SoftBreak => push_text(&mut spans, &style, &links, if soft_as_hard { "\n" } else { " " }),
            Event::HardBreak => push_text(&mut spans, &style, &links, "\n"),
            Event::Rule => {
                flush(&mut stack, &mut spans);
                stack.last_mut().unwrap().push(Block::Rule);
            }
            Event::TaskListMarker(done) => {
                if let Some(Frame::Item(it)) = stack.last_mut() {
                    it.task = Some(done);
                }
            }
            Event::InlineHtml(h) => {
                let tag = h.trim().to_ascii_lowercase();
                let open = !tag.starts_with("</");
                let name: String = tag.trim_start_matches("</").trim_start_matches('<').chars().take_while(|c| c.is_ascii_alphanumeric()).collect();
                match name.as_str() {
                    "b" | "strong" => style.bold = open,
                    "i" | "em" => style.italic = open,
                    "u" | "ins" => style.underline = open,
                    "s" | "del" | "strike" => style.strike = open,
                    "mark" => style.mark = open,
                    "small" | "sub" | "sup" => style.small = open,
                    "code" | "kbd" => style.code = open,
                    "br" => push_text(&mut spans, &style, &links, "\n"),
                    _ => {}
                }
            }
            // HTML outside an HTML block: treat it like one
            Event::Html(h) => html_para(&mut stack, &mut spans, &style, &links, &h),
            Event::FootnoteReference(r) => {
                let mut st = style.clone();
                st.small = true;
                spans.push(Span { text: format!("[{r}]"), style: st });
            }
            _ => {}
        }
        let _ = in_head;
    }
    flush(&mut stack, &mut spans);
    while stack.len() > 1 {
        match stack.pop().unwrap() {
            Frame::Quote(h, v) => stack.last_mut().unwrap().push(Block::Quote(h, v)),
            Frame::List(s, items) => stack.last_mut().unwrap().push(Block::List(s, items)),
            Frame::Item(it) => {
                if let Some(Frame::List(_, items)) = stack.last_mut() {
                    items.push(it)
                }
            }
            Frame::Root(_) => {}
        }
    }
    match stack.pop() {
        Some(Frame::Root(v)) => v,
        _ => Vec::new(),
    }
}

/// Everything the renderer needs besides the blocks.
pub struct Ctx {
    pub theme: PreviewTheme,
    pub size: f32,
    pub clicked_link: Option<Link>,
    pub id_counter: usize,
    /// The wikilinks that lead nowhere, as they're written
    pub broken: Arc<HashSet<String>>,
    /// The files of the note's images, and what has been read of them
    pub images: Arc<HashMap<Link, PathBuf>>,
    pub pictures: Arc<HashMap<PathBuf, Picture>>,
    /// The pictures in view, or nearly, and how wide they're drawn, in pixels
    pub wanted: Vec<(PathBuf, u32)>,
}

impl Ctx {
    pub fn new(theme: PreviewTheme, size: f32) -> Self {
        Ctx {
            theme,
            size,
            clicked_link: None,
            id_counter: 0,
            broken: Arc::default(),
            images: Arc::default(),
            pictures: Arc::default(),
            wanted: Vec::new(),
        }
    }

    fn is_broken(&self, link: &Link) -> bool {
        matches!(link, Link::Note(target) if self.broken.contains(target)) || self.problem(link).is_some()
    }

    fn picture(&self, image: &Link) -> Option<(&PathBuf, &Picture)> {
        self.pictures.get_key_value(self.images.get(image)?)
    }

    /// Why an image can't be shown.
    fn problem(&self, image: &Link) -> Option<&str> {
        self.picture(image)?.1.problem.as_deref()
    }

    /// What pointing at a link says.
    fn hint(&self, link: &Link) -> String {
        if let Some(problem) = self.problem(link) {
            return problem.into();
        }
        if !self.is_broken(link) {
            return link.text().into();
        }
        let name = crate::links::parts(link.text()).0;
        let kind = if crate::images::is_image(Path::new(name)) { "image" } else { "note" };
        format!("There's no {kind} called \"{name}\"")
    }
}

/// The text size at 100% zoom, where a picture is its own size.
pub const BASE_SIZE: f32 = 16.0;

/// How high a line of text is, for its size.
const LINE: f32 = 1.5;

/// A line of text ready to be laid out, and what's in it, by byte range.
#[derive(Default)]
struct Line {
    job: LayoutJob,
    /// Where each leads, and the image that's there instead if it can't be shown
    links: Vec<(Range<usize>, Link, Option<Link>)>,
    /// Inline code and marked text, with the colour of the box behind it.
    boxes: Vec<(Range<usize>, Color32)>,
}

fn line_for(spans: &[Span], cx: &Ctx, size: f32, base_color: Color32, bold_all: bool) -> Line {
    let mut line = Line::default();
    for s in spans {
        let st = &s.style;
        let mut sz = size;
        if st.small {
            sz *= 0.82;
        }
        let bold = st.bold || bold_all;
        let family = if st.code {
            FontFamily::Monospace
        } else if bold {
            crate::fonts::bold()
        } else {
            FontFamily::Proportional
        };
        if st.code {
            sz *= 0.88;
        }
        let mut color = base_color;
        if st.link.is_some() && st.image.is_none() {
            color = cx.theme.link;
        }
        if st.image.is_some() {
            color = cx.theme.quote_text;
        }
        let mut fmt = TextFormat {
            font_id: FontId::new(sz, family),
            color,
            italics: st.italic || st.image.is_some(),
            line_height: Some(size * LINE),
            ..Default::default()
        };
        if st.strike {
            fmt.strikethrough = Stroke::new(1.0_f32, color);
        }
        // an image that can't be shown is a link to its file, unless it's inside another link
        let leads = st.link.as_ref().or(st.image.as_ref());
        let broken = st.image.as_ref().or(leads).is_some_and(|l| cx.is_broken(l));
        if st.underline || broken || (st.link.is_some() && st.image.is_none()) {
            fmt.underline = Stroke::new(1.0_f32, color);
            if broken {
                fmt.color = cx.theme.quote_text;
                fmt.underline.color = theme::accents(cx.theme.dark).red;
            }
        }
        let text = match st.image {
            Some(_) => format!("🖼 {}", if s.text.is_empty() { "image" } else { &s.text }),
            None => s.text.clone(),
        };
        let start = line.job.text.len();
        line.job.append(&text, 0.0, fmt);
        let bytes = start..line.job.text.len();
        if st.code || st.mark {
            line.boxes.push((bytes.clone(), if st.mark { cx.theme.mark_bg } else { cx.theme.inline_code_bg }));
        }
        if let Some(l) = leads {
            line.links.push((bytes, l.clone(), if broken { st.image.clone() } else { None }));
        }
    }
    line
}

/// How far below the top of its line a font's baseline is.
fn baseline(ui: &Ui, font: &FontId) -> f32 {
    let galley = ui.fonts_mut(|f| f.layout_no_wrap("x".into(), font.clone(), Color32::WHITE));
    let glyph = galley.rows.first().and_then(|r| r.glyphs.first());
    glyph.map_or(0.0, |g| g.font_face_ascent + 0.5 * (g.font_height - g.font_face_height))
}

/// Lays out a line's text with every font in it on the same baseline.
///
/// egui lines up the bottoms of the line heights, not the letters, so a smaller font sits too high or
/// too low, by how tall its letters are: Consolas too high next to Segoe UI. A line height that's
/// shorter by the difference puts it right.
fn lay_out(ui: &Ui, mut job: LayoutJob, base: &FontId) -> Arc<Galley> {
    let height = base.size * LINE;
    let on = baseline(ui, base);
    for s in &mut job.sections {
        if s.format.font_id != *base {
            s.format.line_height = Some(height + baseline(ui, &s.format.font_id) - on);
        }
    }
    let mut galley = ui.fonts_mut(|f| f.layout_job(job));
    // a row with only that font in it came out lower than the others, so give it the same height
    let pixels = ui.ctx().pixels_per_point();
    let missing = |row: &PlacedRow| ((height - row.height()) * pixels).round().max(0.0) / pixels;
    if galley.rows.iter().any(|r| missing(r) > 0.0) {
        let g = Arc::make_mut(&mut galley);
        let mut down = 0.0;
        for row in &mut g.rows {
            down += missing(row);
            row.pos.y += down;
        }
        g.rect.max.y += down;
        g.mesh_bounds.max.y += down;
    }
    galley
}

/// The boxes behind some of a galley's text, one for each row it's on. Each is as high as its font.
fn boxes_behind(galley: &Galley, boxes: &[(Range<usize>, Color32)]) -> Vec<(Rect, Color32)> {
    let mut out: Vec<(Rect, Color32)> = Vec::new();
    let mut bytes = galley.job.text.char_indices().map(|(b, _)| b);
    for row in &galley.rows {
        let mut last = None; // the box the previous letter is in
        for g in &row.glyphs {
            let Some(at) = bytes.next() else { return out };
            let within = boxes.iter().position(|(r, _)| r.contains(&at));
            if let Some(i) = within {
                let top = row.pos + Vec2::new(g.pos.x, g.pos.y - g.font_ascent);
                let letter = Rect::from_min_size(top, Vec2::new(g.advance_width, g.font_height));
                match out.last_mut() {
                    Some((rect, _)) if last == within => *rect = rect.union(letter),
                    _ => out.push((letter, boxes[i].1)),
                }
            }
            last = within;
        }
        if row.ends_with_newline {
            bytes.next();
        }
    }
    out
}

/// Text with links, code and images in it. A picture goes on a line of its own, between the text before
/// and after it. One that can't be shown, or hasn't been read yet, stays in the text as its description.
fn rich_label(ui: &mut Ui, spans: &[Span], cx: &mut Ctx, size: f32, color: Color32, bold_all: bool) {
    let is_shown = |s: &Span| s.style.image.as_ref().and_then(|i| cx.picture(i)).is_some_and(|(_, p)| p.size.is_some());
    let shown: Vec<usize> = (0..spans.len()).filter(|i| is_shown(&spans[*i])).collect();
    if shown.is_empty() {
        return text_label(ui, spans, cx, size, color, bold_all);
    }
    // one below the other, in a table's cell too, where text doesn't wrap
    let wrap = ui.wrap_mode();
    ui.vertical(|ui| {
        ui.style_mut().wrap_mode = Some(wrap);
        let mut from = 0;
        for to in shown.into_iter().chain([spans.len()]) {
            // the space around the picture isn't wanted at the start or end of a line
            text_label(ui, &strip_marker(spans[from..to].to_vec(), 0), cx, size, color, bold_all);
            if let Some(image) = spans.get(to) {
                draw_picture(ui, image, cx);
            }
            from = to + 1;
        }
    });
}

/// The widest a picture is in a table, whose columns are as wide as what's in them, in letter heights.
const IN_TABLE: f32 = 20.0;

/// Draws an image that `Ctx::picture` has the size of: its own size, or as wide as there's room for.
fn draw_picture(ui: &mut Ui, span: &Span, cx: &mut Ctx) {
    let Some((path, picture)) = span.style.image.as_ref().and_then(|i| cx.picture(i)) else { return };
    let Some(own) = picture.size else { return };
    let own = own * cx.size / BASE_SIZE;
    let room = if ui.wrap_mode() == egui::TextWrapMode::Extend { cx.size * IN_TABLE } else { ui.available_width() };
    let sense = if span.style.link.is_some() { Sense::click() } else { Sense::hover() };
    let (rect, mut resp) = ui.allocate_exact_size(own * (room / own.x).min(1.0), sense);
    match &picture.texture {
        Some(t) => ui.painter().image(t.id(), rect, Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0)), Color32::WHITE),
        None => ui.painter().rect_filled(rect, 4.0, cx.theme.code_bg),
    };
    let view = ui.clip_rect();
    let wanted = view.expand2(Vec2::new(0.0, view.height())).intersects(rect);
    let wanted = wanted.then(|| (path.clone(), (rect.width() * ui.ctx().pixels_per_point()).round() as u32));
    cx.wanted.extend(wanted);
    if !span.text.is_empty() {
        resp = resp.on_hover_text(&span.text);
    }
    if let Some(link) = &span.style.link {
        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            cx.clicked_link = Some(link.clone());
        }
    }
}

fn text_label(ui: &mut Ui, spans: &[Span], cx: &mut Ctx, size: f32, color: Color32, bold_all: bool) {
    if spans.is_empty() {
        return;
    }
    let Line { mut job, links, boxes } = line_for(spans, cx, size, color, bold_all);
    // A table's cells are as wide as their text; everything else wraps at the window's edge.
    let extend = ui.wrap_mode() == egui::TextWrapMode::Extend;
    job.wrap.max_width = if extend { f32::INFINITY } else { ui.available_width() };
    let base = FontId::new(size, if bold_all { crate::fonts::bold() } else { FontFamily::Proportional });
    let galley = lay_out(ui, job, &base);
    let sense = if links.is_empty() { Sense::hover() } else { Sense::click() };
    let (pos, galley, resp) = egui::Label::new(galley).sense(sense).layout_in_ui(ui);
    if !links.is_empty() {
        if let Some(p) = resp.hover_pos() {
            let cc = galley.cursor_from_pos(p - pos);
            let byte = galley.job.text.char_indices().nth(cc.index).map(|(b, _)| b).unwrap_or(usize::MAX);
            if let Some((_, url, image)) = links.iter().find(|(r, ..)| r.contains(&byte)) {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                if resp.clicked() {
                    cx.clicked_link = Some(url.clone());
                }
                resp.clone().on_hover_text(cx.hint(image.as_ref().unwrap_or(url)));
            }
        }
    }
    for (rect, fill) in boxes_behind(&galley, &boxes) {
        ui.painter().rect_filled(rect.translate(pos.to_vec2()).expand(1.0), 3.0, fill);
    }
    ui.painter().galley(pos, galley, color);
}

pub fn render(ui: &mut Ui, blocks: &[Block], cx: &mut Ctx) {
    let gap = cx.size;
    for (i, b) in blocks.iter().enumerate() {
        if i > 0 {
            ui.add_space(gap * 0.75);
        }
        render_block(ui, b, cx);
    }
}

fn render_block(ui: &mut Ui, b: &Block, cx: &mut Ctx) {
    let t = cx.theme;
    let t = &t;
    let size = cx.size;
    match b {
        Block::Heading(level, spans) => {
            let scale = match level {
                1 => 2.0,
                2 => 1.5,
                3 => 1.25,
                4 => 1.0,
                5 => 0.875,
                _ => 0.85,
            };
            ui.add_space(size * 0.4);
            rich_label(ui, spans, cx, size * scale, t.heading, true);
            if *level <= 2 {
                ui.add_space(4.0);
                let w = ui.available_width();
                let (r, _) = ui.allocate_exact_size(Vec2::new(w, 1.0), Sense::hover());
                ui.painter().rect_filled(r, 0.0, t.border);
            }
        }
        Block::Para(spans) => rich_label(ui, spans, cx, size, t.text, false),
        Block::Code(lang, code) => {
            egui::Frame::new()
                .fill(t.code_bg)
                .corner_radius(6.0)
                .stroke(Stroke::new(1.0_f32, t.border))
                .inner_margin(Margin::same((size * 0.9) as i8))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    if !lang.is_empty() {
                        ui.label(egui::RichText::new(lang).size(size * 0.7).color(t.quote_text));
                    }
                    let mut job = LayoutJob::default();
                    job.append(
                        code,
                        0.0,
                        TextFormat {
                            font_id: FontId::monospace(size * 0.85),
                            color: t.text,
                            line_height: Some(size * 1.35),
                            ..Default::default()
                        },
                    );
                    job.wrap.max_width = ui.available_width();
                    ui.label(job);
                });
        }
        Block::Quote(Some(h), inner) => render_callout(ui, h, inner, cx),
        Block::Quote(None, inner) => {
            let resp = egui::Frame::new()
                .inner_margin(Margin { left: (size) as i8, right: 0, top: 2, bottom: 2 })
                .show(ui, |ui| {
                    let saved = cx.theme;
                    cx.theme.text = saved.quote_text;
                    render(ui, inner, cx);
                    cx.theme = saved;
                });
            let r = resp.response.rect;
            ui.painter().rect_filled(Rect::from_min_size(r.min, Vec2::new(4.0, r.height())), 0.0, t.quote_bar);
        }
        Block::List(start, items) => {
            for (i, it) in items.iter().enumerate() {
                let marker = match (it.task, start) {
                    (Some(true), _) => "☑".to_string(),
                    (Some(false), _) => "☐".to_string(),
                    (None, Some(n)) => format!("{}.", n + i as u64),
                    (None, None) => "•".to_string(),
                };
                ui.horizontal_top(|ui| {
                    let w = size * 1.6;
                    let (r, _) = ui.allocate_exact_size(Vec2::new(w, size * 1.5), Sense::hover());
                    ui.painter().text(
                        r.right_top() + Vec2::new(-size * 0.35, size * 0.18),
                        egui::Align2::RIGHT_TOP,
                        marker,
                        FontId::proportional(size),
                        t.text,
                    );
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 2.0;
                        for (k, blk) in it.blocks.iter().enumerate() {
                            if k > 0 {
                                ui.add_space(size * 0.4);
                            }
                            render_block(ui, blk, cx);
                        }
                    });
                });
                ui.add_space(size * 0.2);
            }
        }
        Block::Rule => {
            ui.add_space(size * 0.5);
            let w = ui.available_width();
            let (r, _) = ui.allocate_exact_size(Vec2::new(w, 3.0), Sense::hover());
            ui.painter().rect_filled(r, 1.0, t.border);
            ui.add_space(size * 0.5);
        }
        Block::Table(_al, head, rows) => {
            cx.id_counter += 1;
            egui::ScrollArea::horizontal().id_salt(("tbl", cx.id_counter)).show(ui, |ui| {
                egui::Frame::new().stroke(Stroke::new(1.0_f32, t.border)).show(ui, |ui| {
                    // egui stripes a grid in the window's faint colour, which belongs to the chrome's
                    // theme, not the preview's: a dark window with a light preview hid the text
                    ui.visuals_mut().faint_bg_color = t.table_stripe;
                    egui::Grid::new(("grid", cx.id_counter))
                        .striped(true)
                        .spacing(Vec2::new(size * 1.2, size * 0.5))
                        .min_col_width(size * 3.0)
                        .show(ui, |ui| {
                            for cell in head {
                                rich_label(ui, cell, cx, size, t.heading, true);
                            }
                            ui.end_row();
                            for r in rows {
                                for cell in r {
                                    rich_label(ui, cell, cx, size, t.text, false);
                                }
                                ui.end_row();
                            }
                        });
                });
            });
        }
    }
}

/// The Font Awesome icon for each callout type.
pub fn callout_icon(kind: Kind) -> char {
    match kind {
        Kind::Note => '\u{f303}',    // pencil
        Kind::Info => '\u{f05a}',    // circle-info
        Kind::Tip => '\u{f0eb}',     // lightbulb
        Kind::Success => '\u{f00c}', // check
        Kind::Caution => '\u{f06a}', // circle-exclamation
        Kind::Warning => '\u{f071}', // triangle-exclamation
        Kind::Danger => '\u{f0e7}',  // bolt
    }
}

const CHEVRON_RIGHT: char = '\u{f054}';
const CHEVRON_DOWN: char = '\u{f078}';

/// A callout: a tinted box with a coloured bar, an icon and a title. `-` and `+` callouts fold
/// when the title is clicked, starting closed and open respectively.
fn render_callout(ui: &mut Ui, h: &Header, inner: &[Block], cx: &mut Ctx) {
    let size = cx.size;
    let color = theme::callout_color(h.callout.kind, cx.theme.dark);
    let fa = |s: f32| FontId::new(s, FontFamily::Name("fa".into()));
    cx.id_counter += 1;
    let id = ui.id().with(("callout", cx.id_counter));
    let resp = egui::Frame::new()
        .fill(color.gamma_multiply(0.12))
        .corner_radius(4.0)
        .inner_margin(Margin {
            left: (size * 1.1) as i8,
            right: (size * 0.8) as i8,
            top: (size * 0.5) as i8,
            bottom: (size * 0.5) as i8,
        })
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            let mut fold = h.callout.fold.map(|f| CollapsingState::load_with_default_open(ui.ctx(), id, f == Fold::Open));
            let chevron_w = if fold.is_some() { size * 1.5 } else { 0.0 };
            let title = if h.title.is_empty() {
                vec![Span { text: h.callout.kind.label().to_string(), style: Style::default() }]
            } else {
                h.title.clone()
            };
            let header = ui.horizontal_top(|ui| {
                let (r, _) = ui.allocate_exact_size(Vec2::new(size * 1.5, size * 1.5), Sense::hover());
                ui.painter().text(r.left_center(), egui::Align2::LEFT_CENTER, callout_icon(h.callout.kind), fa(size * 0.85), color);
                ui.vertical(|ui| {
                    ui.set_max_width(ui.available_width() - chevron_w);
                    rich_label(ui, &title, cx, size, color, true);
                });
            });
            match fold.as_mut() {
                Some(state) => {
                    let r = header.response.rect;
                    let right = ui.max_rect().right();
                    let chevron = if state.is_open() { CHEVRON_DOWN } else { CHEVRON_RIGHT };
                    let mid = egui::pos2(right, r.top() + size * 0.75);
                    ui.painter().text(mid, egui::Align2::RIGHT_CENTER, chevron, fa(size * 0.7), color);
                    let click = ui.interact(r.with_max_x(right), id.with("header"), Sense::click());
                    if click.hovered() {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                    }
                    if click.clicked() {
                        state.toggle(ui);
                    }
                    state.show_body_unindented(ui, |ui| {
                        ui.add_space(size * 0.4);
                        render(ui, inner, cx);
                    });
                }
                None if !inner.is_empty() => {
                    ui.add_space(size * 0.4);
                    render(ui, inner, cx);
                }
                None => {}
            }
        });
    let r = resp.response.rect;
    let bar = CornerRadius { nw: 4, sw: 4, ne: 0, se: 0 };
    ui.painter().rect_filled(Rect::from_min_size(r.min, Vec2::new(4.0, r.height())), bar, color);
}

/// Drops the `marker` bytes from the start of a callout's first line, as `strip_marker` does for
/// the preview, and trims the spaces around the title.
fn strip_marker_events(events: Vec<Event>, mut marker: usize) -> Vec<Event> {
    let mut out = Vec::new();
    for ev in events {
        match ev {
            Event::Text(t) if marker > 0 && t.is_char_boundary(marker.min(t.len())) => {
                let cut = marker.min(t.len());
                marker -= cut;
                if cut < t.len() {
                    out.push(Event::Text(t[cut..].to_string().into()));
                }
            }
            other => {
                marker = 0;
                out.push(other);
            }
        }
    }
    if let Some(Event::Text(t)) = out.first_mut() {
        *t = t.trim_start().to_string().into();
    }
    if let Some(Event::Text(t)) = out.last_mut() {
        *t = t.trim_end().to_string().into();
    }
    out.retain(|e| !matches!(e, Event::Text(t) if t.is_empty()));
    out
}

/// The HTML that opens a callout, in the shape Obsidian uses. Foldable callouts are `<details>`,
/// so they open and close without any script.
fn callout_open_html(c: &Callout, title: Vec<Event>) -> String {
    let title = strip_marker_events(title, c.marker_len);
    let mut inner = String::new();
    if title.is_empty() {
        inner.push_str(c.kind.label());
    } else {
        pulldown_cmark::html::push_html(&mut inner, title.into_iter());
    }
    let (tag, head, attrs) = match c.fold {
        None => ("div", "div", ""),
        Some(Fold::Open) => ("details", "summary", " data-callout-fold=\"+\" open"),
        Some(Fold::Closed) => ("details", "summary", " data-callout-fold=\"-\""),
    };
    let kind = c.kind.name();
    format!(
        "<{tag} class=\"callout\" data-callout=\"{kind}\"{attrs}>\n<{head} class=\"callout-title\">\
<span class=\"callout-title-inner\">{inner}</span></{head}>\n<div class=\"callout-content\">\n"
    )
}

fn callout_close_html(c: &Callout) -> &str {
    if c.fold.is_some() {
        "</div>\n</details>\n"
    } else {
        "</div>\n</div>\n"
    }
}

/// Turns each quote that starts with `[!kind]` into a callout, and leaves everything else as it is.
fn with_callouts<'a, T>(md: &str, events: T) -> Vec<Event<'a>>
where
    T: Iterator<Item = (Event<'a>, Range<usize>)>,
{
    let mut out = Vec::new();
    // one entry for each open quote: its callout, if it is one
    let mut quotes: Vec<Option<Callout>> = Vec::new();
    // a quote that has started but isn't written yet, until the next event shows what it is
    let mut pending: Option<(Event<'a>, usize)> = None;
    // a callout's first line, collected until its line break
    let mut title: Option<(Callout, Vec<Event<'a>>)> = None;
    for (ev, range) in events {
        if let Some((start, qs)) = pending.take() {
            let found = match &ev {
                Event::Start(Tag::Paragraph) => callout::at_quote_start(md, qs, range.start),
                _ => None,
            };
            if let Some(c) = found {
                quotes.push(Some(c.clone()));
                title = Some((c, Vec::new()));
                // the paragraph starts again after the title, if there is more of it
                continue;
            }
            quotes.push(None);
            out.push(start);
        }
        if let Some((c, inline)) = title.as_mut() {
            // a link or emphasis that runs onto the next line keeps the title going, so its tags
            // open and close inside the title
            let open = inline.iter().filter(|e| matches!(e, Event::Start(_))).count();
            let closed = inline.iter().filter(|e| matches!(e, Event::End(_))).count();
            match ev {
                Event::SoftBreak | Event::HardBreak if open > closed => inline.push(Event::Text(" ".into())),
                Event::SoftBreak | Event::HardBreak => {
                    out.push(Event::Html(callout_open_html(c, std::mem::take(inline)).into()));
                    out.push(Event::Start(Tag::Paragraph));
                    title = None;
                }
                Event::End(TagEnd::Paragraph) => {
                    out.push(Event::Html(callout_open_html(c, std::mem::take(inline)).into()));
                    title = None;
                }
                other => inline.push(other),
            }
            continue;
        }
        match ev {
            Event::Start(Tag::BlockQuote(_)) => pending = Some((ev, range.start)),
            Event::End(TagEnd::BlockQuote(_)) => match quotes.pop() {
                Some(Some(c)) => out.push(Event::Html(callout_close_html(&c).to_string().into())),
                _ => out.push(ev),
            },
            other => out.push(other),
        }
    }
    out
}

/// Gives each wikilink its address (`hrefs`). One that has none is plain text.
fn with_hrefs<'a, 'h>(
    events: impl Iterator<Item = (Event<'a>, Range<usize>)> + 'h,
    hrefs: Hrefs<'h>,
) -> impl Iterator<Item = (Event<'a>, Range<usize>)> + 'h
where
    'a: 'h,
{
    // for each open link, whether it's written
    let mut open: Vec<bool> = Vec::new();
    events.filter_map(move |(ev, range)| {
        let ev = match ev {
            Event::Start(Tag::Link { link_type: LinkType::WikiLink { .. }, dest_url, title, id }) => {
                let href = hrefs(&dest_url);
                open.push(href.is_some());
                Event::Start(Tag::Link { link_type: LinkType::Inline, dest_url: href?.into(), title, id })
            }
            Event::Start(Tag::Image { link_type: LinkType::WikiLink { .. }, dest_url, title, id }) => {
                let dest_url = hrefs(&dest_url).map_or(dest_url, Into::into);
                Event::Start(Tag::Image { link_type: LinkType::Inline, dest_url, title, id })
            }
            Event::Start(tag @ Tag::Link { .. }) => {
                open.push(true);
                Event::Start(tag)
            }
            Event::End(TagEnd::Link) if open.pop() == Some(false) => return None,
            ev => ev,
        };
        Some((ev, range))
    })
}

/// Finds a wikilink's address in the HTML, if the file it names is there.
pub type Hrefs<'a> = &'a dyn Fn(&str) -> Option<String>;

/// The HTML for "Copy as HTML", and the body of the page `to_html_page` makes.
pub fn to_html_fragment(md: &str, soft_as_hard: bool, hrefs: Hrefs) -> String {
    let md = strip_front_matter(md);
    let events = with_callouts(md, with_hrefs(crate::links::events(md), hrefs));
    let parser = events.into_iter().map(|e| match e {
        Event::SoftBreak if soft_as_hard => Event::HardBreak,
        other => other,
    });
    let mut html = String::new();
    pulldown_cmark::html::push_html(&mut html, parser);
    html
}

/// A standalone HTML page for "Save as HTML" and the browser preview (F12), styled like the preview.
pub fn to_html_page(title: &str, md: &str, soft_as_hard: bool, hrefs: Hrefs, t: &PreviewTheme) -> String {
    let body = to_html_fragment(md, soft_as_hard, hrefs);
    let c = |c: Color32| format!("#{:02x}{:02x}{:02x}", c.r(), c.g(), c.b());
    let mut callouts = String::new();
    callouts.push_str(".callout { border-left:4px solid; border-radius:4px; padding:.5em 1em; margin:1em 0; }\n");
    callouts.push_str(".callout-title { font-weight:600; } summary.callout-title { cursor:pointer; }\n");
    callouts.push_str(".callout-content > :first-child { margin-top:.5em; } .callout-content > :last-child { margin-bottom:0; }\n");
    for k in Kind::ALL {
        let (col, name) = (theme::callout_color(k, t.dark), k.name());
        let (r, g, b) = (col.r(), col.g(), col.b());
        let hex = c(col);
        callouts.push_str(&format!(".callout[data-callout=\"{name}\"] {{ border-color:{hex}; background:rgba({r},{g},{b},.12); }} "));
        callouts.push_str(&format!(".callout[data-callout=\"{name}\"] .callout-title {{ color:{hex}; }}\n"));
    }
    format!(
        "<!DOCTYPE html>\n<html>\n<head>\n<meta charset=\"utf-8\">\n<title>{title}</title>\n<style>\n\
body {{ background:{bg}; color:{fg}; font-family:'Segoe UI',Helvetica,Arial,sans-serif; font-size:16px; line-height:1.5; max-width:980px; margin:0 auto; padding:32px; }}\n\
a {{ color:{link}; }}\nh1,h2 {{ border-bottom:1px solid {border}; padding-bottom:.3em; }}\n\
code {{ background:{icode}; padding:.2em .4em; border-radius:6px; font-family:Consolas,monospace; font-size:85%; }}\n\
pre {{ background:{code}; padding:16px; border-radius:6px; overflow:auto; border:1px solid {border}; }}\npre code {{ background:none; padding:0; }}\n\
blockquote {{ color:{qt}; border-left:4px solid {qb}; margin:0; padding:0 1em; }}\n\
table {{ border-collapse:collapse; }} th,td {{ border:1px solid {border}; padding:6px 13px; }}\nimg {{ max-width:100%; }}\n\
{callouts}</style>\n</head>\n<body>\n{body}</body>\n</html>\n",
        bg = c(t.bg),
        fg = c(t.text),
        link = c(t.link),
        border = c(t.border),
        icode = c(t.inline_code_bg),
        code = c(t.code_bg),
        qt = c(t.quote_text),
        qb = c(t.quote_bar),
    )
}

/// Headings for the outline: (level, text, 1-based line). None for a file that can't have any: code
/// and plain text.
pub fn outline(text: &str, language: Language) -> Option<Vec<(usize, String, usize)>> {
    match language {
        Language::Markdown => Some(markdown_outline(text)),
        Language::Typst => {
            let mut out = Vec::new();
            typst_headings(&LinkedNode::new(&typst_syntax::parse(text)), text, &mut out);
            Some(out)
        }
        Language::Template | Language::Python | Language::Toml | Language::Yaml | Language::Plain => None,
    }
}

/// Typst's `=` headings, wherever they are, such as inside a `#block[...]`.
fn typst_headings(node: &LinkedNode, text: &str, out: &mut Vec<(usize, String, usize)>) {
    if node.kind() == SyntaxKind::Heading {
        let mut level = 1;
        let mut title = String::new();
        for child in node.children() {
            match child.kind() {
                SyntaxKind::HeadingMarker => level = child.len(),
                SyntaxKind::Markup => title = child.full_text().trim().to_string(),
                _ => {}
            }
        }
        let line = text[..node.offset()].matches('\n').count() + 1;
        out.push((level, title, line));
        return;
    }
    for child in node.children() {
        typst_headings(&child, text, out);
    }
}

fn markdown_outline(md: &str) -> Vec<(usize, String, usize)> {
    let mut out = Vec::new();
    let mut in_fence = false;
    // front matter is YAML, where `#` starts a comment
    let front = md[..md.len() - strip_front_matter(md).len()].lines().count();
    for (i, line) in md.lines().enumerate().skip(front) {
        let t = line.trim_start();
        if t.starts_with("```") || t.starts_with("~~~") {
            in_fence = !in_fence;
            continue;
        }
        if in_fence {
            continue;
        }
        let n = t.chars().take_while(|c| *c == '#').count();
        if (1..=6).contains(&n) && t[n..].starts_with(' ') {
            out.push((n, t[n..].trim().trim_end_matches('#').trim().to_string(), i + 1));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Lays a paragraph out in a `width` wide window with four pixels to a point, so that rounding to
    /// pixels hides nothing.
    fn laid_out(md: &str, width: f32, system_fonts: bool) -> (Arc<Galley>, Vec<(Rect, Color32)>) {
        let Some(Block::Para(spans)) = parse(md, false).into_iter().next() else { panic!("a paragraph") };
        let ctx = egui::Context::default();
        if system_fonts {
            crate::setup_fonts(&ctx);
        }
        let mut input = egui::RawInput::default();
        input.viewports.entry(egui::ViewportId::ROOT).or_default().native_pixels_per_point = Some(4.0);
        let mut out = None;
        let _ = ctx.run_ui(input, |ui| {
            let cx = Ctx::new(*theme::preview_theme("Nótt"), 16.0);
            let mut line = line_for(&spans, &cx, 16.0, Color32::WHITE, false);
            line.job.wrap.max_width = width;
            let galley = lay_out(ui, line.job, &FontId::proportional(16.0));
            let boxes = boxes_behind(&galley, &line.boxes);
            out = Some((galley, boxes));
        });
        out.unwrap()
    }

    /// Letters of any font and size stand on the same line, and the box behind code fits its letters
    /// instead of hanging below. With the system's fonts (Consolas on Windows) and egui's own.
    #[test]
    fn inline_code_stands_on_the_same_baseline_as_the_text() {
        for system_fonts in [true, false] {
            let (galley, boxes) = laid_out("Text `code` and <mark>marked</mark> <small>small</small>", 1000.0, system_fonts);
            assert_eq!(galley.rows.len(), 1);
            let row = &galley.rows[0];
            let on = row.glyphs[0].pos.y;
            for g in &row.glyphs {
                assert!((g.pos.y - on).abs() <= 0.26, "{:?} is at {}, not {on}", g.chr, g.pos.y);
            }
            assert_eq!(boxes.len(), 2);
            let code = &row.glyphs[5];
            assert_eq!(code.chr, 'c');
            let b = boxes[0].0;
            assert!((b.left() - code.pos.x).abs() < 0.01 && (b.width() - 4.0 * code.advance_width).abs() < 1.0, "{b:?}");
            assert!((b.top() - (on - code.font_ascent)).abs() < 0.3 && (b.height() - code.font_height).abs() < 0.01, "{b:?}");
            assert!(b.bottom() <= row.height() + 0.5, "{b:?} in a row {} high", row.height());
        }
    }

    /// Rows are the same distance apart, whether they hold text, code or both.
    #[test]
    fn rows_of_only_code_are_as_far_apart_as_text() {
        for system_fonts in [true, false] {
            let (galley, boxes) = laid_out("Text `code that goes on and on for some rows` text and more text", 90.0, system_fonts);
            assert!(galley.rows.len() > 4 && boxes.len() > 2);
            let on: Vec<f32> = galley.rows.iter().map(|r| r.pos.y + r.glyphs[0].pos.y).collect();
            for w in on.windows(2) {
                assert!((w[1] - w[0] - 24.0).abs() <= 0.6, "{on:?}");
            }
            assert!((galley.size().y - 24.0 * galley.rows.len() as f32).abs() < 1.0);
        }
    }

    /// A table's column grows to fit its text, and a paragraph wraps in the window.
    #[test]
    fn table_cells_stay_on_one_row() {
        let rows = |md: &str| {
            let ctx = egui::Context::default();
            let input = || egui::RawInput {
                screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(400.0, 600.0))),
                ..Default::default()
            };
            crate::setup_fonts(&ctx);
            let frame = || {
                let mut cx = Ctx::new(*theme::preview_theme("Nótt"), 16.0);
                ctx.run_ui(input(), |ui| render(ui, &parse(md, false), &mut cx))
            };
            // A grid's first frame only measures.
            let _ = frame();
            let out = frame();
            let of = |s: &egui::Shape| if let egui::Shape::Text(t) = s { Some(t.galley.rows.len()) } else { None };
            out.shapes.iter().filter_map(|s| of(&s.shape)).collect::<Vec<_>>()
        };
        assert_eq!(rows("| Where | What |\n|---|---|\n| a cell | Text and `code` with more words |\n"), [1, 1, 1, 1]);
        assert!(rows("Text and `code` that goes on for much longer than the window is wide, so it wraps")[0] > 1);
    }

    #[test]
    fn the_outline_lists_a_notes_headings() {
        let md = "---\ntitle: x\n# paper: a4\n---\n# One\n```\n# no\n```\n## Two ##\n";
        assert_eq!(outline(md, Language::Markdown).unwrap(), [(1, "One".into(), 5), (2, "Two".into(), 9)]);
        assert_eq!(outline("# One\n", Language::Markdown).unwrap(), [(1, "One".into(), 1)]);
    }

    /// `#` starts a comment in code and an expression in Typst, never a heading.
    #[test]
    fn the_outline_reads_typst_and_leaves_code_alone() {
        let typ = "#set page()\n= One *é* <lab>\n// = no\ntext\n=== Three\n#block[\n  == Two\n]\n`= no`\n";
        assert_eq!(outline(typ, Language::Typst).unwrap(), [(1, "One *é*".into(), 2), (3, "Three".into(), 5), (2, "Two".into(), 7)]);
        for language in [Language::Python, Language::Toml, Language::Yaml, Language::Plain] {
            assert_eq!(outline("# a comment\n", language), None);
        }
    }

    #[test]
    fn parses_basic_blocks() {
        let b = parse("# Title\n\nSome **bold** text\n\n* a\n* [x] b\n\n> q\n\n```rust\nfn x() {}\n```\n\n| a | b |\n|---|---|\n| 1 | 2 |\n", true);
        assert!(matches!(b[0], Block::Heading(1, _)));
        assert!(matches!(b[1], Block::Para(_)));
        if let Block::Para(s) = &b[1] {
            assert!(s.iter().any(|x| x.style.bold));
        }
        assert!(matches!(b[2], Block::List(None, _)));
        assert!(matches!(b[3], Block::Quote(None, _)));
        assert!(matches!(b[4], Block::Code(_, _)));
        assert!(matches!(b[5], Block::Table(..)));
    }

    /// Pyroxene doesn't turn `:smile:` into 😄 (the emoji panel and its shortcodes are gone), so
    /// the preview and the exported HTML show what the note says. An emoji typed as itself still
    /// comes through as written.
    #[test]
    fn emoji_shortcodes_stay_as_written() {
        let md = "Ship it :rocket: 🚀";
        let Some(Block::Para(s)) = parse(md, false).into_iter().next() else { panic!() };
        assert_eq!(text(&s), md);
        assert_eq!(to_html_fragment(md, false, &|_| None), "<p>Ship it :rocket: 🚀</p>\n");
    }

    fn text(spans: &[Span]) -> String {
        spans.iter().map(|s| s.text.as_str()).collect()
    }

    /// Everything in these blocks as plain text, so tests can check nothing was dropped or left in.
    fn all_text(blocks: &[Block]) -> String {
        let mut out = String::new();
        for b in blocks {
            match b {
                Block::Heading(_, s) | Block::Para(s) => out += &text(s),
                Block::Code(_, c) => out += c,
                Block::Quote(h, inner) => {
                    if let Some(h) = h {
                        out += &text(&h.title);
                    }
                    out += &all_text(inner);
                }
                Block::List(_, items) => items.iter().for_each(|i| out += &all_text(&i.blocks)),
                Block::Rule | Block::Table(..) => {}
            }
            out.push('|');
        }
        out
    }

    /// The callout at the top of `md`: its header, its title and what is inside it.
    fn callout(md: &str) -> (Callout, String, String) {
        let blocks = parse(md, false);
        match blocks.into_iter().next() {
            Some(Block::Quote(Some(h), inner)) => (h.callout, text(&h.title), all_text(&inner)),
            other => panic!("not a callout: {md:?} gave {other:?}"),
        }
    }

    #[test]
    fn callouts_of_every_type_and_case() {
        for k in Kind::ALL {
            for name in [k.name().to_string(), k.name().to_uppercase()] {
                let (c, title, body) = callout(&format!("> [!{name}] Some title \n> The body.\n"));
                assert_eq!(c.kind, k, "{name}");
                assert_eq!(c.fold, None);
                assert_eq!(title, "Some title");
                assert_eq!(body, "The body.|");
            }
        }
    }

    #[test]
    fn callout_without_a_title() {
        let (c, title, body) = callout("> [!tip]\n> Keep it short.\n");
        assert_eq!((c.kind, title.as_str(), body.as_str()), (Kind::Tip, "", "Keep it short.|"));
    }

    #[test]
    fn callout_fold_markers() {
        let (c, title, body) = callout("> [!tip]-\n> Collapsed until clicked.\n");
        assert_eq!((c.fold, title.as_str(), body.as_str()), (Some(Fold::Closed), "", "Collapsed until clicked.|"));
        let (c, title, _) = callout("> [!warning]+ Hot surface\n> 200 °C.\n");
        assert_eq!((c.fold, title.as_str()), (Some(Fold::Open), "Hot surface"));
    }

    #[test]
    fn unknown_callout_types_are_notes() {
        let (c, title, _) = callout("> [!question] Why?\n> Because.\n");
        assert_eq!((c.kind, title.as_str()), (Kind::Note, "Why?"));
    }

    #[test]
    fn callout_titles_keep_their_formatting() {
        let blocks = parse("> [!warning] Hot **surface**\n> body", false);
        let Some(Block::Quote(Some(h), _)) = blocks.first() else { panic!("{blocks:?}") };
        assert_eq!(text(&h.title), "Hot surface");
        assert!(h.title.iter().any(|s| s.text == "surface" && s.style.bold));
    }

    #[test]
    fn callout_title_ends_at_any_line_break() {
        // two trailing spaces make a hard break
        let (_, title, body) = callout("> [!note] Title  \n> body");
        assert_eq!((title.as_str(), body.as_str()), ("Title", "body|"));
        // soft breaks as hard breaks changes nothing
        let blocks = parse("> [!note] Title\n> body", true);
        let Some(Block::Quote(Some(h), inner)) = blocks.first() else { panic!() };
        assert_eq!((text(&h.title), all_text(inner)), ("Title".to_string(), "body|".to_string()));
    }

    #[test]
    fn callout_with_only_a_title() {
        let (_, title, body) = callout("> [!danger] Mind the gap");
        assert_eq!((title.as_str(), body.as_str()), ("Mind the gap", ""));
    }

    #[test]
    fn callout_body_can_hold_other_blocks() {
        let (_, _, body) = callout("> [!note]\n> # Head\n> - one\n> - two");
        assert_eq!(body, "Head|one|two||");
    }

    #[test]
    fn callouts_nested_in_quotes_and_lists() {
        let blocks = parse("> > [!danger] Inner\n> > body\n", false);
        let Some(Block::Quote(None, outer)) = blocks.first() else { panic!("{blocks:?}") };
        let Some(Block::Quote(Some(h), _)) = outer.first() else { panic!("{outer:?}") };
        assert_eq!((h.callout.kind, text(&h.title)), (Kind::Danger, "Inner".to_string()));

        let blocks = parse("- item\n\n  > [!info] Inside\n  > body\n", false);
        let Some(Block::List(_, items)) = blocks.first() else { panic!("{blocks:?}") };
        let found = items[0].blocks.iter().any(|b| matches!(b, Block::Quote(Some(h), _) if h.callout.kind == Kind::Info));
        assert!(found, "{blocks:?}");
    }

    #[test]
    fn plain_quotes_stay_plain() {
        for md in [
            "> just a quote\n> more",
            "> [note] not a callout\n",
            "> [! note] spaced\n",
            // the marker has to be on the first line of the quote, as in md2typ.py
            ">\n> [!note] late\n",
            // four spaces in a quote make a code block
            ">     [!note] code\n",
            // an escaped bracket
            r"> \[!note] escaped",
        ] {
            let blocks = parse(md, false);
            assert!(matches!(blocks.first(), Some(Block::Quote(None, _))), "{md:?} gave {blocks:?}");
        }
        let blocks = parse("> just a quote\n> more", false);
        assert_eq!(all_text(&blocks), "just a quote more||");
    }

    #[test]
    fn only_the_quote_start_is_checked() {
        // a later paragraph starting with a marker is just text
        let blocks = parse("> first\n>\n> [!note] second\n", false);
        assert!(matches!(blocks.first(), Some(Block::Quote(None, _))), "{blocks:?}");
        assert!(all_text(&blocks).contains("[!note] second"));
    }
    /// Draws the blocks for `frames` frames, clicking on the text `click` (if given) in the second
    /// and third frames, and returns every piece of text drawn in the last one.
    fn drawn(md: &str, frames: usize, click: Option<&str>) -> Vec<String> {
        let ctx = egui::Context::default();
        crate::setup_fonts(&ctx);
        let blocks = parse(md, false);
        let mut texts: Vec<(String, egui::Pos2)> = Vec::new();
        for f in 0..frames {
            let mut events = Vec::new();
            if let (Some(target), 1 | 2) = (click, f) {
                let at = texts.iter().find(|(t, _)| t == target).map(|(_, p)| *p + Vec2::new(2.0, 4.0));
                let pos = at.expect("the click target is drawn");
                events.push(egui::Event::PointerMoved(pos));
                let pressed = f == 1;
                events.push(egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() });
            }
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(800.0, 600.0))),
                events,
                ..Default::default()
            };
            let out = ctx.run_ui(input, |ui| {
                egui::CentralPanel::default().show_inside(ui, |ui| {
                    let theme = *crate::theme::preview_theme("Nótt");
                    let mut cx = Ctx::new(theme, 16.0);
                    render(ui, &blocks, &mut cx);
                });
            });
            fn collect(shape: &egui::Shape, out: &mut Vec<(String, egui::Pos2)>) {
                match shape {
                    egui::Shape::Text(t) => out.push((t.galley.text().to_string(), t.pos)),
                    egui::Shape::Vec(v) => v.iter().for_each(|s| collect(s, out)),
                    _ => {}
                }
            }
            texts.clear();
            out.shapes.iter().for_each(|s| collect(&s.shape, &mut texts));
        }
        texts.into_iter().map(|(t, _)| t).collect()
    }

    #[test]
    fn callout_preview_shows_icon_and_title() {
        let t = drawn("> [!warning] Hot surface\n> 200 °C", 2, None);
        assert!(t.contains(&"Hot surface".to_string()), "{t:?}");
        assert!(t.contains(&"200 °C".to_string()), "{t:?}");
        assert!(t.contains(&callout_icon(Kind::Warning).to_string()), "{t:?}");
        assert!(!t.iter().any(|s| s.contains("[!")), "{t:?}");
        // the default title is the type name
        let t = drawn("> [!tip]\n> body", 2, None);
        assert!(t.contains(&"Tip".to_string()), "{t:?}");
    }

    #[test]
    fn folded_callouts_open_and_close_when_clicked() {
        let closed = "> [!tip]- Hidden\n> secret";
        let t = drawn(closed, 2, None);
        assert!(t.contains(&"Hidden".to_string()) && !t.contains(&"secret".to_string()), "{t:?}");
        assert!(t.contains(&CHEVRON_RIGHT.to_string()), "{t:?}");
        let t = drawn(closed, 30, Some("Hidden"));
        assert!(t.contains(&"secret".to_string()), "a click opens it: {t:?}");
        assert!(t.contains(&CHEVRON_DOWN.to_string()), "{t:?}");

        let open = "> [!tip]+ Shown\n> visible";
        let t = drawn(open, 2, None);
        assert!(t.contains(&"visible".to_string()), "{t:?}");
        let t = drawn(open, 30, Some("Shown"));
        assert!(!t.contains(&"visible".to_string()), "a click closes it: {t:?}");
    }

    /// A table's stripes are the preview theme's, whatever the window's theme: a light preview in
    /// a dark window had dark stripes under its dark text.
    #[test]
    fn table_stripes_are_the_preview_themes_own() {
        let ctx = egui::Context::default();
        crate::setup_fonts(&ctx);
        ctx.set_visuals(egui::Visuals::dark());
        let blocks = parse("| a | b |\n| - | - |\n| 1 | 2 |\n| 3 | 4 |\n| 5 | 6 |\n", false);
        let theme = *crate::theme::preview_theme("Dagr");
        let mut fills = Vec::new();
        for _ in 0..3 {
            let out = ctx.run_ui(egui::RawInput::default(), |ui| {
                egui::CentralPanel::default().show_inside(ui, |ui| {
                    let mut cx = Ctx::new(theme, 16.0);
                    render(ui, &blocks, &mut cx);
                });
            });
            fills = out.shapes.iter().filter_map(|c| if let egui::Shape::Rect(r) = &c.shape { Some(r.fill) } else { None }).collect();
        }
        let dark_stripe = egui::Visuals::dark().faint_bg_color;
        assert!(fills.contains(&theme.table_stripe), "no stripe in Dagr's colour: {fills:?}");
        assert!(!fills.contains(&dark_stripe), "a stripe in the dark window's colour: {fills:?}");
    }

    #[test]
    fn callout_icons_are_in_the_bundled_font() {
        let ctx = egui::Context::default();
        crate::setup_fonts(&ctx);
        let _ = ctx.run_ui(egui::RawInput::default(), |_| {});
        let fa = FontId::new(16.0, FontFamily::Name("fa".into()));
        let icons: String = Kind::ALL.into_iter().map(callout_icon).chain([CHEVRON_RIGHT, CHEVRON_DOWN]).collect();
        for c in icons.chars() {
            assert!(ctx.fonts_mut(|f| f.has_glyph(&fa, c)), "missing U+{:04X}", c as u32);
        }
    }

    fn html(md: &str) -> String {
        to_html_fragment(md, false, &|_| None)
    }

    /// The HTML pulldown-cmark makes by itself, which documents without callouts must still get.
    fn plain_html(md: &str) -> String {
        let mut out = String::new();
        pulldown_cmark::html::push_html(&mut out, pulldown_cmark::Parser::new_ext(md, options()));
        out
    }

    #[test]
    fn html_callout_has_obsidian_shape() {
        let h = html("> [!warning] Hot surface\n> The cure oven runs at 200 °C.\n");
        assert_eq!(
            h,
            "<div class=\"callout\" data-callout=\"warning\">\n<div class=\"callout-title\"><span class=\"callout-title-inner\">Hot surface</span></div>\n<div class=\"callout-content\">\n<p>The cure oven runs at 200 °C.</p>\n</div>\n</div>\n"
        );
    }

    #[test]
    fn html_callouts_of_every_type_and_case() {
        for k in Kind::ALL {
            for name in [k.name().to_string(), k.name().to_uppercase()] {
                let h = html(&format!("> [!{name}]\n> body"));
                assert!(h.starts_with(&format!("<div class=\"callout\" data-callout=\"{}\">", k.name())), "{h}");
                assert!(h.contains(&format!("<span class=\"callout-title-inner\">{}</span>", k.label())), "{h}");
                assert!(!h.contains("[!"), "{h}");
            }
        }
    }

    #[test]
    fn html_foldable_callouts_are_details() {
        let h = html("> [!tip]-\n> Collapsed until clicked.");
        assert!(h.starts_with("<details class=\"callout\" data-callout=\"tip\" data-callout-fold=\"-\">\n<summary class=\"callout-title\">"), "{h}");
        assert!(h.ends_with("</div>\n</details>\n"), "{h}");
        let h = html("> [!tip]+ Open\n> Shown.");
        assert!(h.starts_with("<details class=\"callout\" data-callout=\"tip\" data-callout-fold=\"+\" open>"), "{h}");
        assert!(h.contains("<span class=\"callout-title-inner\">Open</span></summary>"), "{h}");
    }

    #[test]
    fn html_unknown_callouts_are_notes() {
        let h = html("> [!question] Why?\n> Because.");
        assert!(h.starts_with("<div class=\"callout\" data-callout=\"note\">"), "{h}");
        assert!(h.contains(">Why?</span>"), "{h}");
    }

    #[test]
    fn html_callout_titles_keep_formatting_and_are_escaped() {
        let h = html("> [!warning] Hot **surface** <3 & more\n> body");
        assert!(h.contains("<span class=\"callout-title-inner\">Hot <strong>surface</strong> &lt;3 &amp; more</span>"), "{h}");
    }

    #[test]
    fn html_callout_body_and_breaks() {
        // only a title
        let h = html("> [!danger] Mind the gap");
        assert!(h.ends_with("Mind the gap</span></div>\n<div class=\"callout-content\">\n</div>\n</div>\n"), "{h}");
        // a hard break ends the title too, and the rest of the paragraph follows
        let h = html("> [!note] Title  \n> one  \n> two");
        assert!(h.contains(">Title</span></div>\n<div class=\"callout-content\">\n<p>one<br />\ntwo</p>"), "{h}");
        // soft breaks as hard breaks still applies inside the callout
        let h = to_html_fragment("> [!note] Title\n> one\n> two", true, &|_| None);
        assert!(h.contains(">Title</span></div>\n<div class=\"callout-content\">\n<p>one<br />\ntwo</p>"), "{h}");
        // other blocks inside
        let h = html("> [!note]\n> # Head\n> - a");
        assert!(h.contains("<div class=\"callout-content\">\n<h1>Head</h1>\n<ul>\n<li>a</li>\n</ul>\n</div>"), "{h}");
    }

    #[test]
    fn html_callout_title_keeps_its_tags_balanced() {
        let h = html("> [!note] See [the \n> docs](x.md) and *more \n> text*\n> body");
        assert!(h.contains(">See <a href=\"x.md\">the docs</a> and <em>more text</em></span>"), "{h}");
        assert!(h.contains("<div class=\"callout-content\">\n<p>body</p>"), "{h}");
    }

    #[test]
    fn html_callouts_nested_in_quotes_and_lists() {
        let h = html("> > [!danger] Inner\n> > body\n");
        assert!(h.starts_with("<blockquote>\n<div class=\"callout\" data-callout=\"danger\">"), "{h}");
        assert!(h.ends_with("</div>\n</div>\n</blockquote>\n"), "{h}");
        let h = html("> [!note] Outer\n> > [!tip] Inner\n> > body");
        assert_eq!(h.matches("class=\"callout\"").count(), 2, "{h}");
        assert_eq!(h.matches("<div").count(), h.matches("</div>").count(), "{h}");
        let h = html("- item\n\n  > [!info] Inside\n  > body\n");
        assert!(h.contains("<div class=\"callout\" data-callout=\"info\">"), "{h}");
        assert_eq!(h.matches("<div").count(), h.matches("</div>").count(), "{h}");
    }

    #[test]
    fn html_wikilinks_lead_to_the_note_or_are_text() {
        let hrefs = |t: &str| match t {
            "Cure Oven" | "Cure Oven#Part" => Some("../Oven/Cure Oven.md".to_string()),
            "photo.png" => Some("img/photo.png".to_string()),
            _ => None,
        };
        let html = |md: &str| to_html_fragment(md, false, &hrefs);
        assert_eq!(html("[[Cure Oven]]"), "<p><a href=\"../Oven/Cure%20Oven.md\">Cure Oven</a></p>\n");
        assert_eq!(html("[[Cure Oven#Part|the *hot* one]]"), "<p><a href=\"../Oven/Cure%20Oven.md\">the <em>hot</em> one</a></p>\n");
        assert_eq!(html("[[Gone|a *b*]] and [c](d.md)"), "<p>a <em>b</em> and <a href=\"d.md\">c</a></p>\n");
        assert_eq!(html("![[photo.png]]"), "<p><img src=\"img/photo.png\" alt=\"photo.png\" /></p>\n");
        // in a callout's title, which is written on its own
        assert!(html("> [!note] See [[Cure Oven]]\n> x").contains("See <a href=\"../Oven/Cure%20Oven.md\">Cure Oven</a></span>"));
    }

    #[test]
    fn html_without_callouts_is_unchanged() {
        for md in [
            "> just a quote\n> more",
            "> [note] not a callout\n",
            ">\n> [!note] late\n",
            ">     [!note] code\n",
            "> first\n>\n> [!note] second\n",
            "> > nested\n> > quote\n",
            "- list\n\n  > quoted in a list\n",
            "# Title\n\nSome **bold** and a [link](x.md).\n\n| a | b |\n|---|---|\n| 1 | 2 |\n",
        ] {
            assert_eq!(html(md), plain_html(md), "{md:?}");
        }
    }

    #[test]
    fn html_page_styles_every_callout_type() {
        let t = crate::theme::preview_theme("Dagr");
        let page = to_html_page("x", "> [!tip] Hi\n> body", false, &|_| None, t);
        for k in Kind::ALL {
            let hex = {
                let c = crate::theme::callout_color(k, false);
                format!("#{:02x}{:02x}{:02x}", c.r(), c.g(), c.b())
            };
            assert!(page.contains(&format!(".callout[data-callout=\"{}\"] {{ border-color:{hex};", k.name())), "{k:?}");
        }
        assert!(page.contains("<div class=\"callout\" data-callout=\"tip\">"));
    }

    #[test]
    fn front_matter_is_stripped() {
        assert_eq!(strip_front_matter("---\ntitle: x\n---\n# Hi"), "# Hi");
    }

    /// An HTML block arrives one line at a time. Its comments used to be cleaned line by line, so the
    /// middle of a comment and a stray `--` showed in the preview. The same input as the Typst
    /// writer's `html_comments_are_dropped_and_other_html_keeps_its_text`.
    #[test]
    fn html_comments_are_dropped_and_other_html_keeps_its_text() {
        let md = "<!-- hidden -->\n\nshown <!-- also\nhidden --> text <b>bold</b><br>next\n\n<div>\nblock <i>text</i>\n</div>\n\n<!--\nhidden -> still\n-->\n";
        let out = all_text(&parse(md, false));
        assert!(!out.contains("hidden"), "{out}");
        assert!(!out.contains("--"), "{out}");
        assert!(out.contains("block text"), "{out}");
        assert!(out.starts_with("shown "), "{out}");
    }

    /// Dropping an inline comment or tag leaves the spaces from both sides of it. A browser shows
    /// one, so the preview does too.
    #[test]
    fn spaces_around_dropped_inline_html_become_one() {
        for (md, want) in [
            ("Shown <!-- x --> after", "Shown after|"),
            ("Shown <!-- x --> <!-- y --> after", "Shown after|"),
            ("Shown <span> after</span>", "Shown after|"),
            ("Shown <!-- x -->\nafter", "Shown after|"),
            ("Shown <br> after", "Shown \nafter|"),
            ("# <!-- x --> Title", "Title|"),
            // the space is kept when it's the only one
            ("Shown<!-- x --> after", "Shown after|"),
            ("Shown <!-- x -->after", "Shown after|"),
            ("**Bold** and `code` after", "Bold and code after|"),
            // and code keeps its own
            ("`` a` `` after", "a` after|"),
        ] {
            assert_eq!(all_text(&parse(md, false)), want, "{md:?}");
        }
    }
}
