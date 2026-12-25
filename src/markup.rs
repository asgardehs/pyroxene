//! The commands that edit Markdown text. Every function takes the text and the selection as character positions, which
//! is what egui's text cursor counts in, and gives back the changed text. Inside, positions are bytes: `to_bytes` and
//! `Edit::new` convert at the edges. `apply` runs the toolbar's actions.
//!
//! Written in December 2026 from a description of what each command should do (DESIGN.md).

use std::ops::Range;

/// The changed text and the new selection, in characters.
#[derive(Debug, Clone, PartialEq)]
pub struct Edit {
    pub text: String,
    /// the new selection
    pub sel: (usize, usize),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ListKind {
    Bullet,
    Check,
    Number,
}

impl Edit {
    fn new(text: String, bytes: (usize, usize)) -> Edit {
        let start = char_count(&text[..bytes.0]);
        let end = start + char_count(&text[bytes.0..bytes.1]);
        Edit { text, sel: (start, end) }
    }
}

/// How the person likes their Markdown written, from the settings.
#[derive(Clone)]
pub struct MarkupConfig {
    pub italic_symbol: String,
    pub list_symbol: String,
    pub tab: String,
}

impl Default for MarkupConfig {
    fn default() -> Self {
        Self { italic_symbol: "*".into(), list_symbol: "*".into(), tab: "    ".into() }
    }
}

/// A formatting action from the toolbar, menus, command palette or keyboard. It's an enum rather
/// than a string so that a typo is a compile error instead of an action that quietly does nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MarkupAction {
    /// Two spaces and a line break (Shift+Enter).
    SoftBreak,
    Bold,
    Italic,
    Strikethrough,
    /// `<small>`
    Small,
    /// `<u>`
    Underline,
    /// `<mark>`, a highlight
    Mark,
    Subscript,
    Superscript,
    InlineCode,
    /// A heading of this level. A level outside 1 to 6 is treated as the nearest one.
    Heading(u8),
    Quote,
    BulletList,
    CheckList,
    NumberedList,
    PageBreak,
    NonBreakingSpace,
    NonBreakingHyphen,
    HorizontalRule,
    /// Turns the selection into a link without the Link dialog.
    QuickLink,
    /// Turns the selection into an image without the Image dialog.
    QuickImage,
    /// A Mermaid diagram code block.
    Mermaid,
    /// An Obsidian-style callout (`> [!note]`) around the selected lines.
    Callout,
    UpperCase,
    LowerCase,
    ProperCase,
    HtmlEncode,
    UrlEncode,
}

/// Runs a formatting action. None means there's nothing to do, such as changing the case of an empty selection.
pub fn apply(action: MarkupAction, text: &str, sel: (usize, usize), cfg: &MarkupConfig) -> Option<Edit> {
    use MarkupAction::*;
    let around = |before: &str, after: &str| surround(text, sel, before, after);
    let put = |what: &str| insert_text(text, sel, what);
    let list = |kind| toggle_list(text, sel, kind, &cfg.list_symbol);
    Some(match action {
        Bold => around("**", "**"),
        Italic => around(&cfg.italic_symbol, &cfg.italic_symbol),
        Strikethrough => around("~~", "~~"),
        Small => around("<small>", "</small>"),
        Underline => around("<u>", "</u>"),
        Mark => around("<mark>", "</mark>"),
        Subscript => around("<sub>", "</sub>"),
        Superscript => around("<sup>", "</sup>"),
        InlineCode => inline_code(text, sel),
        Heading(level) => heading(text, sel, level.into()),
        Quote => quote(text, sel),
        Callout => callout(text, sel),
        BulletList => list(ListKind::Bullet),
        CheckList => list(ListKind::Check),
        NumberedList => list(ListKind::Number),
        SoftBreak => put("  \n"),
        NonBreakingSpace => put("&nbsp;"),
        NonBreakingHyphen => put("&#8209;"),
        HorizontalRule => put("\n---\n"),
        PageBreak => put("\n<div style='page-break-after: always'></div>\n"),
        QuickLink => quick_link(text, sel, "["),
        QuickImage => quick_link(text, sel, "!["),
        Mermaid => code_block(text, sel, "mermaid"),
        UpperCase => return change_selected(text, sel, str::to_uppercase),
        LowerCase => return change_selected(text, sel, str::to_lowercase),
        ProperCase => return change_selected(text, sel, title_case),
        HtmlEncode => return change_selected(text, sel, html_escape),
        UrlEncode => return change_selected(text, sel, percent_encode),
    })
}

/// Code in a line. Text with backticks in it needs more of them around it, and a space where it starts or ends
/// with one.
fn inline_code(text: &str, sel: (usize, usize)) -> Edit {
    let code = selected(text, sel);
    let marks = "`".repeat(longest_backticks(&code) + 1);
    let space = if code.starts_with('`') || code.ends_with('`') { " " } else { "" };
    surround(text, sel, &format!("{marks}{space}"), &format!("{space}{marks}"))
}

/// A link or image without its dialog: the selected text, with the cursor where the address goes. A web address
/// that's selected is its own link.
fn quick_link(text: &str, sel: (usize, usize), opening: &str) -> Edit {
    let (start, end) = to_bytes(text, sel);
    let label = &text[start..end];
    let has_scheme = |scheme: &&str| label.trim_start().get(..scheme.len()).is_some_and(|s| s.eq_ignore_ascii_case(scheme));
    if opening == "[" && ["https:", "http:", "mailto:", "ftp:"].iter().any(has_scheme) {
        return link(text, sel, label, label);
    }
    let new = format!("{opening}{label}]()");
    let inside = new.len() - 1;
    replace(text, start..end, &new, (inside, inside))
}

// ---- Positions ----

/// The byte where a character starts. Past the end gives the text's length.
pub fn byte_of(text: &str, char_index: usize) -> usize {
    text.char_indices().nth(char_index).map_or(text.len(), |(at, _)| at)
}

pub fn char_count(text: &str) -> usize {
    text.chars().count()
}

/// Line and column of a character, both from 1.
pub fn line_col(text: &str, char_index: usize) -> (usize, usize) {
    let before = &text[..byte_of(text, char_index)];
    (before.matches('\n').count() + 1, char_count(&before[line_begin(before, before.len())..]) + 1)
}

/// The character index where a line (from 1) starts.
pub fn line_start(text: &str, line: usize) -> usize {
    if line <= 1 {
        return 0;
    }
    let end_of_previous = text.chars().enumerate().filter(|(_, c)| *c == '\n').nth(line - 2);
    end_of_previous.map_or_else(|| char_count(text), |(at, _)| at + 1)
}

pub fn selected(text: &str, sel: (usize, usize)) -> String {
    let (start, end) = to_bytes(text, sel);
    text[start..end].to_string()
}

/// The selection in bytes, in order and inside the text.
fn to_bytes(text: &str, sel: (usize, usize)) -> (usize, usize) {
    (byte_of(text, sel.0.min(sel.1)), byte_of(text, sel.0.max(sel.1)))
}

/// Where the line holding this byte begins.
fn line_begin(text: &str, at: usize) -> usize {
    text[..at].rfind('\n').map_or(0, |newline| newline + 1)
}

/// The lines of a selection, whole, without the last one's line break.
fn lines_of(text: &str, (start, end): (usize, usize)) -> Range<usize> {
    let last = if start < end && text[..end].ends_with('\n') {
        end - 1 // the selection only touches the next line at its start
    } else {
        text[end..].find('\n').map_or(text.len(), |newline| end + newline)
    };
    line_begin(text, start)..last
}

/// Puts `with` in place of a range. `sel` is counted in bytes from the start of `with`.
fn replace(text: &str, range: Range<usize>, with: &str, sel: (usize, usize)) -> Edit {
    let new = [&text[..range.start], with, &text[range.end..]].concat();
    Edit::new(new, (range.start + sel.0, range.start + sel.1))
}

// ---- Inserting ----

pub fn insert_text(text: &str, sel: (usize, usize), what: &str) -> Edit {
    let (start, end) = to_bytes(text, sel);
    replace(text, start..end, what, (what.len(), what.len()))
}

/// Puts inline marks such as `**` around the selection, or around the cursor.
pub fn surround(text: &str, sel: (usize, usize), before: &str, after: &str) -> Edit {
    let (start, end) = to_bytes(text, sel);
    if start == end {
        return replace(text, start..end, &[before, after].concat(), (before.len(), before.len()));
    }
    let one_line = !text[start..end].contains('\n');
    let mut out = String::new();
    let mut at = start;
    for piece in text[start..end].split_inclusive('\n') {
        let piece_end = at + piece.trim_end_matches('\n').len();
        // A list, quote or heading mark only works at the start of its line, so the pair goes after it.
        let begin = line_begin(text, at);
        let inner_start = at.max(begin + opening_len(&text[begin..piece_end]));
        let inner = &text[inner_start..piece_end];
        let core = inner.trim();
        if !core.is_empty() {
            let lead = inner.len() - inner.trim_start().len();
            let core_end = inner_start + lead + core.len();
            out += &text[at..inner_start + lead];
            out.extend([before, core, after]);
            out += &text[core_end..at + piece.len()];
        } else if one_line {
            out.extend([before, piece, after]);
        } else {
            out += piece;
        }
        at += piece.len();
    }
    replace(text, start..end, &out, (0, out.len()))
}

pub fn link(text: &str, sel: (usize, usize), label: &str, address: &str) -> Edit {
    insert_text(text, sel, &format!("[{label}]({})", encode_url(address)))
}

pub fn image(text: &str, sel: (usize, usize), alt: &str, address: &str) -> Edit {
    insert_text(text, sel, &format!("![{alt}]({})", encode_url(address)))
}

/// Inserts images that are saved already, each in a paragraph of its own. The addresses are written as they are.
pub fn images(text: &str, sel: (usize, usize), addresses: &[String]) -> Edit {
    let images: Vec<String> = addresses.iter().map(|address| format!("![]({address})")).collect();
    insert_text(text, sel, &images.join("\n\n"))
}

pub fn encode_url(address: &str) -> String {
    address.trim().replace(' ', "%20")
}

/// How many backticks there are in the longest row of them.
fn longest_backticks(text: &str) -> usize {
    text.split(|c| c != '`').map(str::len).max().unwrap_or(0)
}

/// A fenced code block around the selected text, on lines of its own.
pub fn code_block(text: &str, sel: (usize, usize), language: &str) -> Edit {
    let (start, end) = to_bytes(text, sel);
    // Line breaks at the end of the selection stay in the text, but after the block.
    let body = text[start..end].trim_end_matches('\n');
    let body_end = start + body.len();
    let fence = "`".repeat(3.max(longest_backticks(body) + 1));

    let lead = break_before(text, start);
    let head = format!("{lead}{fence}{language}\n");
    let block = format!("{head}{body}\n{fence}");
    let rest = &text[body_end..];
    let tail = if rest.is_empty() || rest.starts_with('\n') { "" } else { "\n" };
    let sel = if start == end { (head.len(), head.len()) } else { (lead.len(), block.len()) };
    replace(text, start..body_end, &format!("{block}{tail}"), sel)
}

/// An empty table with a header. It goes after the selected text, because nothing in it would keep that text.
pub fn table(text: &str, sel: (usize, usize), rows: usize, columns: usize) -> Edit {
    const MOST: usize = 1000; // a slip of the finger shouldn't use up the memory
    let headers: Vec<String> = (1..=columns.clamp(1, MOST)).map(|n| format!("Column {n}")).collect();
    let row = |cell: &dyn Fn(&str) -> String| {
        let cells: Vec<String> = headers.iter().map(|header| cell(header)).collect();
        format!("| {} |", cells.join(" | "))
    };
    let mut table = vec![row(&|header| header.to_string()), row(&|header| "-".repeat(header.len()))];
    table.resize(2 + rows.min(MOST), row(&|header| " ".repeat(header.len())));

    let (_, at) = to_bytes(text, sel);
    let new = format!("{}{}", break_before(text, at), table.join("\n"));
    // Text on the line right under a table would become another row of it. So there's an empty line after it, and
    // the cursor goes below that, ready to go on writing.
    let already = text[at..].bytes().take(2).take_while(|b| *b == b'\n').count();
    let after = new.len() + 2;
    replace(text, at..at, &format!("{new}{}", "\n".repeat(2 - already)), (after, after))
}

/// The line break needed for something here to start on a line of its own.
fn break_before(text: &str, at: usize) -> &'static str {
    if at == line_begin(text, at) {
        ""
    } else {
        "\n"
    }
}

// ---- Reading a line ----

/// A line read as a list item. All positions are bytes in the line.
struct Item<'a> {
    line: &'a str,
    /// the bullet or number, after any quote marks and indentation
    mark: Range<usize>,
    /// where the space after the mark ends: at the task box if there is one, else at the text
    body: usize,
    task: bool,
    text: usize,
}

impl<'a> Item<'a> {
    fn read(line: &'a str) -> Option<Item<'a>> {
        let start = prefix_len(line);
        let rest = &line.as_bytes()[start..];
        let digits = rest.iter().take_while(|b| b.is_ascii_digit()).count();
        let mark_len = match (digits, rest.get(digits)?) {
            (0, b'-' | b'+' | b'*') => 1,
            (1..=9, b'.' | b')') => digits + 1,
            _ => return None,
        };
        let mark = start..start + mark_len;
        let body = mark.end + space_len(&line[mark.end..]);
        // `* * *` is a line across the page, not a list
        if body == mark.end || is_rule(&line[start..]) {
            return None;
        }
        let after_box = ["[ ]", "[x]", "[X]"].iter().find_map(|b| line[body..].strip_prefix(b));
        let box_space = after_box.map_or(0, space_len);
        let task = box_space > 0;
        let text = if task { body + 3 + box_space } else { body };
        Some(Item { line, mark, body, task, text })
    }

    fn digits(&self) -> Option<&'a str> {
        let digits = &self.line[self.mark.start..self.mark.end - 1];
        (!digits.is_empty()).then_some(digits)
    }

    fn kind(&self) -> ListKind {
        match self.digits() {
            _ if self.task => ListKind::Check,
            Some(_) => ListKind::Number,
            None => ListKind::Bullet,
        }
    }

    /// The mark, its space and any box, for the item after this one.
    fn next_opening(&self) -> String {
        let mark = &self.line[self.mark.clone()];
        let mark = match self.digits() {
            Some(digits) => format!("{}{}", number_like(digits, number_after(value_of(digits))), &mark[digits.len()..]),
            None => mark.to_string(),
        };
        let space = &self.line[self.mark.end..self.body];
        let task = if self.task { format!("[ ]{}", &self.line[self.body + 3..self.text]) } else { String::new() };
        format!("{mark}{space}{task}")
    }
}

/// The length of the quote marks and indentation a line starts with.
fn prefix_len(line: &str) -> usize {
    line.len() - line.trim_start_matches([' ', '\t', '>']).len()
}

fn space_len(text: &str) -> usize {
    text.len() - text.trim_start_matches([' ', '\t']).len()
}

/// Whether a line has nothing on it, or nothing after its quote marks.
fn is_blank(line: &str) -> bool {
    line[prefix_len(line)..].trim().is_empty()
}

/// The length of a heading's `##` and the space after it. A `#hashtag` has none.
fn heading_len(text: &str) -> Option<usize> {
    let marks = text.len() - text.trim_start_matches('#').len();
    let space = space_len(&text[marks..]);
    ((1..=6).contains(&marks) && (space > 0 || marks == text.len())).then_some(marks + space)
}

/// The length of all the marks before a line's own text: quote, list and heading.
fn opening_len(line: &str) -> usize {
    let start = Item::read(line).map_or_else(|| prefix_len(line), |item| item.text);
    start + heading_len(&line[start..]).unwrap_or(0)
}

/// A thematic break, such as `---` or `* * *`.
fn is_rule(text: &str) -> bool {
    let mut marks = text.bytes().filter(|b| !matches!(b, b' ' | b'\t'));
    match marks.next() {
        Some(first @ (b'-' | b'*' | b'_')) => {
            let mut others = 0;
            marks.all(|b| {
                others += 1;
                b == first
            }) && others >= 2
        }
        _ => false,
    }
}

const BIGGEST_NUMBER: u32 = 999_999_999; // CommonMark allows nine digits

fn number_after(number: u32) -> u32 {
    (number + 1).min(BIGGEST_NUMBER)
}

/// The value of an item's digits. There are nine at most, so they always fit.
fn value_of(digits: &str) -> u32 {
    digits.parse().unwrap_or(BIGGEST_NUMBER)
}

/// Writes a number the way `old` was written: `07` is followed by `08`.
fn number_like(old: &str, number: u32) -> String {
    let width = if old.starts_with('0') { old.len() } else { 0 };
    format!("{number:0width$}")
}

// ---- Whole lines ----

/// Changes each line of the selection. Blank lines among several are left alone.
fn change_lines(text: &str, sel: (usize, usize), change: impl Fn(&str) -> String) -> Edit {
    let (start, end) = to_bytes(text, sel);
    let block = lines_of(text, (start, end));
    let several = text[block.clone()].contains('\n');
    let lines = text[block.clone()].split('\n');
    let new: Vec<String> =
        lines.map(|line| if several && is_blank(line) { line.to_string() } else { change(line) }).collect();
    select_lines(text, block, &new.join("\n"), start == end)
}

/// Puts changed lines back, with the cursor at their end or all of them selected.
fn select_lines(text: &str, block: Range<usize>, new: &str, cursor: bool) -> Edit {
    replace(text, block, new, (if cursor { new.len() } else { 0 }, new.len()))
}

/// Makes each line a heading. In a quote, the mark goes after the `>`. Indentation goes, or the line could be code.
pub fn heading(text: &str, sel: (usize, usize), level: usize) -> Edit {
    let marks = "#".repeat(level.clamp(1, 6));
    change_lines(text, sel, |line| {
        let title = &line[prefix_len(line)..];
        format!("{}{marks} {}", &line[..quote_len(line)], &title[heading_len(title).unwrap_or(0)..])
    })
}

/// Quotes the lines, or takes one level of quoting off if they're all quoted.
pub fn quote(text: &str, sel: (usize, usize)) -> Edit {
    let (start, end) = to_bytes(text, sel);
    let block = lines_of(text, (start, end));
    let lines = || text[block.clone()].split('\n');
    let quoted = |line: &str| line[space_len(line)..].starts_with('>');
    let mut written = lines().filter(|line| !line.trim().is_empty()).peekable();
    let take_off = written.peek().is_some() && written.all(quoted);
    let new: Vec<String> = lines()
        .map(|line| match line {
            _ if take_off && quoted(line) => {
                let (indentation, rest) = line.split_at(space_len(line));
                let rest = &rest[1..];
                format!("{indentation}{}", rest.strip_prefix([' ', '\t']).unwrap_or(rest))
            }
            _ if take_off => line.to_string(),
            // a line that's empty between others needs no space, but under a cursor it's ready to type
            "" if start < end => ">".to_string(),
            _ => format!("> {line}"),
        })
        .collect();
    select_lines(text, block.clone(), &new.join("\n"), start == end)
}

/// Turns the lines the selection covers into a callout by adding `> [!note]` above them, and selects `note` so the
/// type can be typed over. A plain quote just gets the header line. On a callout, the header is taken off again,
/// leaving a plain quote, the way Quote toggles.
fn callout(text: &str, sel: (usize, usize)) -> Edit {
    fn unquote(line: &str) -> Option<&str> {
        line.trim_start().strip_prefix('>').map(str::trim_start)
    }
    let (start, end) = to_bytes(text, sel);
    let block = lines_of(text, (start, end));
    let body = &text[block.clone()];
    let mut written = body.split('\n').filter(|line| !line.trim().is_empty()).peekable();
    let quoted = written.peek().is_some() && written.all(|line| unquote(line).is_some());
    let first = body.split('\n').next().unwrap_or("");
    if quoted && unquote(first).and_then(crate::callout::callout_header).is_some() {
        // the header goes with its line break, or on the last line with the one before it
        let header = block.start..block.start + first.len();
        let header = if header.end < text.len() { header.start..header.end + 1 } else { header.start.saturating_sub(1)..header.end };
        let left = if start == end { 0 } else { body.len().saturating_sub(first.len() + 1) };
        return replace(text, header, "", (0, left));
    }
    let body = if quoted {
        body.to_string()
    } else if body.trim().is_empty() && !body.contains('\n') {
        "> ".to_string()
    } else {
        let lines: Vec<String> =
            body.split('\n').map(|line| if line.is_empty() { ">".to_string() } else { format!("> {line}") }).collect();
        lines.join("\n")
    };
    replace(text, block, &format!("> [!note]\n{body}"), (4, 8))
}

/// Makes the lines items of a list, or takes the marks off if they all are already.
pub fn toggle_list(text: &str, sel: (usize, usize), kind: ListKind, bullet: &str) -> Edit {
    let (start, end) = to_bytes(text, sel);
    let block = lines_of(text, (start, end));
    let mut written = text[block.clone()].split('\n').filter(|line| !is_blank(line)).peekable();
    let take_off =
        written.peek().is_some() && written.all(|line| Item::read(line).is_some_and(|item| item.kind() == kind));

    let edit = change_lines(text, sel, |line| {
        let item = Item::read(line);
        let prefix = &line[..prefix_len(line)];
        let rest = &line[item.as_ref().map_or(prefix.len(), |item| item.text)..];
        let mark = match kind {
            _ if take_off => String::new(),
            ListKind::Bullet => format!("{bullet} "),
            // a task that's ticked stays ticked
            ListKind::Check => match item.filter(|item| item.task) {
                Some(item) => format!("{bullet} {} ", &line[item.body..item.body + 3]),
                None => format!("{bullet} [ ] "),
            },
            ListKind::Number => "1. ".to_string(),
        };
        format!("{prefix}{mark}{rest}")
    });
    if take_off || kind != ListKind::Number {
        return edit;
    }
    // Every line starts as `1.`, and is then counted at its own level.
    let new = &edit.text[block.start..edit.text.len() - (text.len() - block.end)];
    let all = vec![true; new.split('\n').count()];
    let (counted, _) = make_changes(new, &Outline::read(new, &all).numbers, (0, 0));
    select_lines(text, block, &counted, start == end)
}

pub fn delete_line(text: &str, sel: (usize, usize)) -> Edit {
    let block = lines_of(text, to_bytes(text, sel));
    if block.end < text.len() {
        return replace(text, block.start..block.end + 1, "", (0, 0));
    }
    replace(text, block.start.saturating_sub(1)..block.end, "", (0, 0))
}

// ---- Lists ----

/// The byte where a list item's text starts, after its mark and any task box.
pub fn list_mark_end(line: &str) -> Option<usize> {
    Item::read(line).map(|item| item.text)
}

/// What Enter does at the end of a list item. None means an ordinary Enter.
pub fn continue_list(text: &str, sel: (usize, usize)) -> Option<Edit> {
    let (at, end) = to_bytes(text, sel);
    if at != end || !(at == text.len() || text[at..].starts_with('\n')) {
        return None;
    }
    let begin = line_begin(text, at);
    let line = &text[begin..at];
    let item = Item::read(line)?;
    if Outline::read(text, &[]).fenced[line_index(text, at)] {
        return None;
    }
    let prefix = &line[..item.mark.start];
    if item.text == line.len() {
        let ended = format!("{prefix}\n");
        return Some(replace(text, begin..at, &ended, (ended.len(), ended.len())));
    }
    let next = format!("\n{prefix}{}", item.next_opening());
    Some(replace(text, at..at, &next, (next.len(), next.len())))
}

/// What Tab does: nests list items, or indents.
pub fn indent(text: &str, sel: (usize, usize), tab: &str) -> Edit {
    let at = to_bytes(text, sel);
    let items = all_items(text, at);
    if !items && !text[at.0..at.1].contains('\n') {
        return insert_text(text, sel, tab);
    }
    shift_lines(text, at, items, |line| {
        let place = if items { quote_len(line) } else { 0 };
        (place..place, if is_blank(line) { "" } else { tab })
    })
}

/// What Shift+Tab does: takes one level of indentation off.
pub fn outdent(text: &str, sel: (usize, usize), tab: &str) -> Edit {
    let at = to_bytes(text, sel);
    let items = all_items(text, at);
    shift_lines(text, at, items, |line| {
        let place = if items { quote_len(line) } else { 0 };
        (place..place + one_tab_len(&line[place..], tab), "")
    })
}

/// Changes the indentation of the selection's lines, then puts the numbers of their list right.
fn shift_lines<'t>(
    text: &str,
    at: (usize, usize),
    items: bool,
    change: impl Fn(&str) -> (Range<usize>, &'t str),
) -> Edit {
    let block = lines_of(text, at);
    let mut changed = vec![false; line_index(text, block.start)];
    let mut changes = Vec::new();
    let mut begin = block.start;
    for line in text[block].split('\n') {
        let (range, with) = change(line);
        // A line that stays as it was doesn't count as changed, so it can't lose its number.
        changed.push(!range.is_empty() || !with.is_empty());
        if changed.last() == Some(&true) {
            changes.push(Change { range: begin + range.start..begin + range.end, with: with.to_string() });
        }
        begin += line.len() + 1;
    }
    let (mut new, mut at) = make_changes(text, &changes, at);
    if items && !changes.is_empty() {
        (new, at) = make_changes(&new, &Outline::read(&new, &changed).numbers, at);
    }
    Edit::new(new, at)
}

/// Whether the lines of a selection are all list items. Blank lines between them don't matter.
fn all_items(text: &str, at: (usize, usize)) -> bool {
    let block = lines_of(text, at);
    let lines = || text[block.clone()].split('\n').enumerate().filter(|(_, line)| !is_blank(line));
    if lines().next().is_none() || !lines().all(|(_, line)| Item::read(line).is_some()) {
        return false;
    }
    let first = line_index(text, block.start);
    let fenced = Outline::read(text, &[]).fenced;
    lines().all(|(n, _)| !fenced[first + n])
}

/// The number of the line holding this byte, from 0.
fn line_index(text: &str, at: usize) -> usize {
    text[..at].matches('\n').count()
}

/// The length of a line's quote marks, with the space that belongs to the last one. Indentation inside a quote comes
/// after them: before them, it would turn the quote into code.
fn quote_len(line: &str) -> usize {
    let Some(last) = line[..prefix_len(line)].rfind('>') else { return 0 };
    last + 1 + usize::from(line[last + 1..].starts_with(' '))
}

/// The length of the indentation that one Shift+Tab takes off, at most as wide as `tab`.
fn one_tab_len(line: &str, tab: &str) -> usize {
    let width = if tab.contains('\t') { TAB_STOP } else { tab.len() };
    let spaces = line.bytes().take(width).take_while(|b| *b == b' ').count();
    spaces + usize::from(spaces < width && line[spaces..].starts_with('\t'))
}

/// One piece of the text to replace.
struct Change {
    range: Range<usize>,
    with: String,
}

/// Makes the changes, which are in order and don't overlap, and moves the selection along with its text.
fn make_changes(text: &str, changes: &[Change], sel: (usize, usize)) -> (String, (usize, usize)) {
    let mut out = String::with_capacity(text.len() + changes.len() * 4);
    let mut copied = 0;
    for change in changes {
        out += &text[copied..change.range.start];
        out += &change.with;
        copied = change.range.end;
    }
    out += &text[copied..];

    let moved = |at: usize, after_insertion: bool| {
        let (mut added, mut removed) = (0, 0);
        for Change { range, with } in changes {
            let passed = range.end < at || range.end == at && (after_insertion || !range.is_empty());
            if !passed {
                let inside = at.saturating_sub(range.start);
                return at - inside + added - removed + inside.min(with.len());
            }
            added += with.len();
            removed += range.len();
        }
        at + added - removed
    };
    // A cursor stays with the text after it. A selection from a line's start goes on covering the whole line.
    (out, (moved(sel.0, sel.0 == sel.1), moved(sel.1, true)))
}

// ---- The structure of the text ----

/// What the lists and code blocks of a text are, read line by line the way CommonMark does: a stack of open quotes and
/// items, where each line first goes on with the ones it can and then opens new ones. It's more lenient about what is
/// an item, because the text is still being typed: a number other than 1 or an empty item may follow text directly.
struct Outline {
    /// for each line, whether it's inside a fenced code block
    fenced: Vec<bool>,
    /// the changes that put the numbers right in the lists with a changed line
    numbers: Vec<Change>,
}

/// An open quote or list item. The bottom one stands for the document.
#[derive(Default)]
struct Container {
    /// for an item: how many columns its further lines are indented
    item_width: Option<usize>,
    /// the list that the items directly in here belong to; a nested one belongs to the list around it
    list: Option<usize>,
    /// the number of the last item directly in here, unless a bullet came after it
    last_number: Option<u32>,
}

struct Fence {
    mark: char,
    len: usize,
    /// how many containers were open around it
    depth: usize,
}

const TAB_STOP: usize = 4;
/// Marks nested deeper than this count as text, which keeps the work in proportion to the text.
const DEEPEST: usize = 100;

impl Outline {
    /// `changed` says for each line whether it was changed. Lines past its end weren't.
    fn read(text: &str, changed: &[bool]) -> Outline {
        let mut fenced = Vec::new();
        let mut numbers: Vec<(usize, Change)> = Vec::new();
        let mut list_changed: Vec<bool> = Vec::new();
        let mut open = vec![Container::default()];
        let mut fence: Option<Fence> = None;
        let mut in_paragraph = false;
        let mut next_line = 0;

        for (index, line) in text.split('\n').enumerate() {
            let begin = next_line;
            next_line += line.len() + 1;
            let line_changed = changed.get(index).copied().unwrap_or(false);
            let mut reader = Reader::new(line);
            let goes_on = 1 + open[1..].iter().take_while(|container| reader.enter(container)).count();

            let in_fence = fence.as_ref().filter(|fence| goes_on >= fence.depth);
            fenced.push(in_fence.is_some());
            if let Some(inside) = in_fence {
                if reader.indentation() < 4 && closes(inside, reader.rest()) {
                    fence = None;
                }
                continue;
            }
            fence = None;

            // A paragraph's next line belongs to it even without the item's indentation or the quote's mark.
            if in_paragraph && goes_on < open.len() && !reader.is_blank() && !starts_block(reader.rest()) {
                continue;
            }
            open.truncate(goes_on);
            if reader.is_blank() {
                in_paragraph = false;
                continue;
            }

            let mut first_mark = true;
            while open.len() <= DEEPEST {
                let Some(parent) = open.last_mut() else { break };
                if reader.enter_quote() {
                    parent.end_list();
                    open.push(Container::default());
                } else if let Some(item) = Item::read(reader.rest()) {
                    let starts_list = parent.list.is_none();
                    let list = *parent.list.get_or_insert(list_changed.len());
                    if starts_list {
                        list_changed.push(false);
                    }
                    list_changed[list] |= line_changed;

                    parent.last_number = item.digits().map(|digits| {
                        let old = value_of(digits);
                        // In `- 5. x` the 5 may well be text, so only a line's first mark is changed.
                        if !first_mark || starts_list && !line_changed {
                            return old;
                        }
                        let new = parent.last_number.map_or(1, number_after);
                        if new != old {
                            let at = begin + reader.at;
                            let change = Change { range: at..at + digits.len(), with: number_like(digits, new) };
                            numbers.push((list, change));
                        }
                        new
                    });
                    first_mark = false;
                    let task = item.task;
                    let item_width = Some(reader.enter_item(item.mark.len()));
                    open.push(Container { item_width, list: Some(list), last_number: None });
                    if task {
                        break; // what follows a task box is text
                    }
                } else {
                    break;
                }
            }

            in_paragraph = false;
            if reader.is_blank() {
                continue;
            }
            if let Some(parent) = open.last_mut() {
                parent.end_list();
            }
            fence = fence_mark(reader.rest()).filter(|_| reader.indentation() < 4).map(|(mark, len)| Fence {
                mark,
                len,
                depth: open.len(),
            });
            in_paragraph = !starts_block(reader.rest());
        }

        let numbers = numbers.into_iter().filter(|(list, _)| list_changed[*list]).map(|(_, change)| change).collect();
        Outline { fenced, numbers }
    }
}

impl Container {
    /// Text ends a list, except inside an item: items nested in the same one go on counting after it.
    fn end_list(&mut self) {
        if self.item_width.is_none() {
            self.list = None;
            self.last_number = None;
        }
    }
}

/// Reads a line from the left. Columns count a tab up to the next tab stop.
struct Reader<'a> {
    line: &'a str,
    /// the next byte that isn't a space, and its column
    at: usize,
    column: usize,
    /// the column where the content of the containers entered so far starts
    base: usize,
}

impl<'a> Reader<'a> {
    fn new(line: &'a str) -> Reader<'a> {
        let mut reader = Reader { line, at: 0, column: 0, base: 0 };
        reader.skip_space();
        reader
    }

    fn rest(&self) -> &'a str {
        &self.line[self.at..]
    }

    fn is_blank(&self) -> bool {
        self.at == self.line.len()
    }

    fn indentation(&self) -> usize {
        self.column.saturating_sub(self.base)
    }

    fn skip_space(&mut self) {
        for b in self.rest().bytes() {
            match b {
                b' ' => self.column += 1,
                b'\t' => self.column += TAB_STOP - self.column % TAB_STOP,
                _ => break,
            }
            self.at += 1;
        }
    }

    /// Goes into an open container, if this line is part of it.
    fn enter(&mut self, container: &Container) -> bool {
        match container.item_width {
            Some(width) if self.is_blank() || self.indentation() >= width => {
                self.base += width;
                true
            }
            Some(_) => false,
            None => self.enter_quote(),
        }
    }

    fn enter_quote(&mut self) -> bool {
        if !self.rest().starts_with('>') {
            return false;
        }
        self.at += 1;
        self.column += 1;
        self.base = self.column;
        self.skip_space();
        // the first space belongs to the quote mark
        self.base += usize::from(self.column > self.base);
        true
    }

    /// Goes past a list mark, and returns how far the item's further lines are indented.
    fn enter_item(&mut self, mark_len: usize) -> usize {
        let before = self.indentation();
        self.at += mark_len;
        self.column += mark_len;
        let mark_end = self.column;
        self.skip_space();
        let space = self.column - mark_end;
        // Five spaces or more are one space and then indented code.
        let width = before + mark_len + if space > 4 || self.is_blank() { 1 } else { space };
        self.base += width;
        width
    }
}

/// Whether text without its indentation starts something other than a paragraph.
fn starts_block(text: &str) -> bool {
    text.starts_with('>')
        || heading_len(text).is_some()
        || fence_mark(text).is_some()
        || is_rule(text)
        || Item::read(text).is_some()
}

/// The character and length of a code fence that this text opens.
fn fence_mark(text: &str) -> Option<(char, usize)> {
    let mark = text.chars().next().filter(|c| matches!(c, '`' | '~'))?;
    let info = text.trim_start_matches(mark);
    let len = text.len() - info.len();
    // "```a```" on one line is inline code
    (len >= 3 && !(mark == '`' && info.contains('`'))).then_some((mark, len))
}

fn closes(fence: &Fence, text: &str) -> bool {
    let rest = text.trim_start_matches(fence.mark);
    text.len() - rest.len() >= fence.len && space_len(rest) == rest.len()
}

// ---- The selected text ----

/// Changes the selected text and keeps it selected. None with nothing selected.
pub fn change_selected(text: &str, sel: (usize, usize), f: impl Fn(&str) -> String) -> Option<Edit> {
    let (start, end) = to_bytes(text, sel);
    if start == end {
        return None;
    }
    let new = f(&text[start..end]);
    Some(replace(text, start..end, &new, (0, new.len())))
}

/// The selection as plain text without Markdown.
pub fn remove_formatting(text: &str, sel: (usize, usize)) -> Option<Edit> {
    use pulldown_cmark::{Event, Parser, TagEnd};
    change_selected(text, sel, |src| {
        let mut out = String::new();
        // `^a^` isn't formatting here: the preview shows the marks
        let options = pulldown_cmark::Options::all() - pulldown_cmark::Options::ENABLE_SUPERSCRIPT;
        for ev in Parser::new_ext(src, options) {
            match ev {
                Event::Text(t) | Event::Code(t) => out.push_str(&t),
                Event::SoftBreak | Event::HardBreak => out.push('\n'),
                Event::End(TagEnd::Paragraph) | Event::End(TagEnd::Heading(_)) | Event::End(TagEnd::Item) => out.push('\n'),
                Event::End(TagEnd::CodeBlock) => out.push('\n'),
                    _ => {}
            }
        }
        let mut out = out.trim_end_matches('\n').to_string();
        if src.ends_with('\n') {
            out.push('\n');
        }
        out
    })
}

pub fn title_case(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut word = String::new();
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        let inside = !word.is_empty()
            && (is_combining(c) || matches!(c, '\'' | '’') && chars.peek().is_some_and(|next| next.is_alphanumeric()));
        if c.is_alphanumeric() || inside {
            word.push(c);
        } else {
            push_capitalized(&mut out, &word);
            word.clear();
            out.push(c);
        }
    }
    push_capitalized(&mut out, &word);
    out
}

fn push_capitalized(out: &mut String, word: &str) {
    // The whole word at once, because a Greek sigma is written differently at a word's end.
    let small = word.to_lowercase();
    let mut chars = small.chars();
    out.extend(chars.next().into_iter().flat_map(char::to_uppercase));
    out.push_str(chars.as_str());
}

/// An accent written as a character of its own, as in `e` + U+0301. The standard library can't tell.
fn is_combining(c: char) -> bool {
    matches!(c, '\u{300}'..='\u{36f}' | '\u{1ab0}'..='\u{1aff}' | '\u{1dc0}'..='\u{1dff}' | '\u{20d0}'..='\u{20ff}')
}

pub fn html_escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out += "&amp;",
            '<' => out += "&lt;",
            '>' => out += "&gt;",
            '"' => out += "&quot;",
            _ => out.push(c),
        }
    }
    out
}

/// Encodes one part of a web address: everything but RFC 3986's unreserved characters.
pub fn percent_encode(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for b in text.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => out.push(char::from(b)),
            _ => out += &format!("%{b:02X}"),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cfg() -> MarkupConfig {
        MarkupConfig::default()
    }

    #[test]
    fn bold_wraps_and_keeps_spaces_outside() {
        let e = apply(MarkupAction::Bold, "say hello ", (4, 10), &cfg()).unwrap();
        assert_eq!(e.text, "say **hello** ");
        let e = apply(MarkupAction::Bold, "ab", (1, 1), &cfg()).unwrap();
        assert_eq!(e.text, "a****b");
        assert_eq!(e.sel, (3, 3));
    }

    #[test]
    fn inline_code_with_backtick() {
        let e = apply(MarkupAction::InlineCode, "a`b", (0, 3), &cfg()).unwrap();
        assert_eq!(e.text, "``a`b``");
    }

    #[test]
    fn headers_replace_level() {
        let e = apply(MarkupAction::Heading(2), "### Title", (3, 3), &cfg()).unwrap();
        assert_eq!(e.text, "## Title");
    }

    #[test]
    fn heading_level_stays_between_1_and_6() {
        assert_eq!(apply(MarkupAction::Heading(0), "Title", (0, 0), &cfg()).unwrap().text, "# Title");
        assert_eq!(apply(MarkupAction::Heading(9), "Title", (0, 0), &cfg()).unwrap().text, "###### Title");
    }

    const ALL: &[MarkupAction] = {
        use MarkupAction::*;
        &[
            SoftBreak, Bold, Italic, Strikethrough, Small, Underline, Mark, Subscript, Superscript, InlineCode,
            Heading(1), Heading(2), Heading(3), Heading(4), Heading(5), Heading(6), Quote, BulletList, CheckList,
            NumberedList, PageBreak, NonBreakingSpace, NonBreakingHyphen, HorizontalRule, QuickLink, QuickImage,
            Mermaid, Callout, UpperCase, LowerCase, ProperCase, HtmlEncode, UrlEncode,
        ]
    };

    /// Doesn't compile if an action is added to `MarkupAction` but not here. Add it to `ALL` too.
    fn _all_is_complete(a: MarkupAction) {
        use MarkupAction::*;
        match a {
            SoftBreak | Bold | Italic | Strikethrough | Small | Underline | Mark | Subscript | Superscript
            | InlineCode | Heading(_) | Quote | BulletList | CheckList | NumberedList | PageBreak
            | NonBreakingSpace | NonBreakingHyphen | HorizontalRule | QuickLink | QuickImage | Mermaid | Callout
            | UpperCase | LowerCase | ProperCase | HtmlEncode | UrlEncode => {}
        }
    }

    #[test]
    fn every_action_changes_the_selected_text() {
        let text = "hELLO wORLD <&>";
        let sel = (0, char_count(text));
        for &a in ALL {
            let e = apply(a, text, sel, &cfg()).unwrap_or_else(|| panic!("{a:?} did nothing"));
            assert_ne!(e.text, text, "{a:?} left the text as it was");
        }
    }

    #[test]
    fn lists_toggle_and_number() {
        let e = apply(MarkupAction::BulletList, "one\ntwo", (0, 7), &cfg()).unwrap();
        assert_eq!(e.text, "* one\n* two");
        let e2 = apply(MarkupAction::BulletList, &e.text, (0, 11), &cfg()).unwrap();
        assert_eq!(e2.text, "one\ntwo");
        let e3 = apply(MarkupAction::NumberedList, "one\ntwo", (0, 7), &cfg()).unwrap();
        assert_eq!(e3.text, "1. one\n2. two");
        let e4 = apply(MarkupAction::CheckList, "task", (0, 0), &cfg()).unwrap();
        assert_eq!(e4.text, "* [ ] task");
    }

    #[test]
    fn quote_toggles() {
        let e = apply(MarkupAction::Quote, "a\nb", (0, 3), &cfg()).unwrap();
        assert_eq!(e.text, "> a\n> b");
        let e = apply(MarkupAction::Quote, &e.text, (0, 7), &cfg()).unwrap();
        assert_eq!(e.text, "a\nb");
    }

    /// The text and selected text after a callout action.
    fn callout_edit(text: &str, sel: (usize, usize)) -> (String, String) {
        let e = apply(MarkupAction::Callout, text, sel, &cfg()).unwrap();
        let picked = selected(&e.text, e.sel);
        (e.text, picked)
    }

    #[test]
    fn callout_wraps_lines_and_selects_the_type() {
        let (t, picked) = callout_edit("one\ntwo", (0, 7));
        assert_eq!((t.as_str(), picked.as_str()), ("> [!note]\n> one\n> two", "note"));
        // blank lines inside become bare `>` lines, so the callout keeps going
        assert_eq!(callout_edit("a\n\nb", (0, 4)).0, "> [!note]\n> a\n>\n> b");
        // on an empty line it starts a callout to type into
        assert_eq!(callout_edit("", (0, 0)), ("> [!note]\n> ".to_string(), "note".to_string()));
        // only the lines the cursor or selection covers, counted in characters
        let (t, picked) = callout_edit("café\nmid\nafter", (6, 6));
        assert_eq!((t.as_str(), picked.as_str()), ("café\n> [!note]\n> mid\nafter", "note"));
    }

    #[test]
    fn callout_on_a_quote_adds_the_header_and_toggles_back() {
        let (t, picked) = callout_edit("> a\n> b", (0, 7));
        assert_eq!((t.as_str(), picked.as_str()), ("> [!note]\n> a\n> b", "note"));
        // again: back to the plain quote, still selected
        let e = apply(MarkupAction::Callout, &t, (0, char_count(&t)), &cfg()).unwrap();
        assert_eq!((e.text.as_str(), selected(&e.text, e.sel).as_str()), ("> a\n> b", "> a\n> b"));
        // with the cursor on the header line, only that line goes
        let e = apply(MarkupAction::Callout, "x\n> [!tip]- Title\n> body", (4, 4), &cfg()).unwrap();
        assert_eq!((e.text.as_str(), e.sel), ("x\n> body", (2, 2)));
        // a header on the last line takes the line break before it
        let e = apply(MarkupAction::Callout, "x\n> [!note]", (4, 4), &cfg()).unwrap();
        assert_eq!((e.text.as_str(), e.sel), ("x", (1, 1)));
    }

    #[test]
    fn inserted_callouts_are_recognised_by_the_preview() {
        for text in ["one", "", "> quoted", "a\n\nb"] {
            let e = apply(MarkupAction::Callout, text, (0, char_count(text)), &cfg()).unwrap();
            let blocks = crate::preview::parse(&e.text, false);
            assert!(matches!(blocks.first(), Some(crate::preview::Block::Quote(Some(_), _))), "{text:?} gave {:?}", e.text);
            assert_eq!(blocks.len(), 1, "{text:?} gave {:?}", e.text);
        }
    }

    #[test]
    fn enter_continues_list() {
        let e = continue_list("* one", (5, 5)).unwrap();
        assert_eq!(e.text, "* one\n* ");
        let e = continue_list("1. one", (6, 6)).unwrap();
        assert_eq!(e.text, "1. one\n2. ");
        let e = continue_list("* one\n* ", (8, 8)).unwrap();
        assert_eq!(e.text, "* one\n\n");
        // mid-line Enter is a normal Enter
        assert!(continue_list("* one", (3, 3)).is_none());
        // quoted, ")" numbering and task items
        assert_eq!(continue_list("> 3) x", (6, 6)).unwrap().text, "> 3) x\n> 4) ");
        assert_eq!(continue_list("- [x] done", (10, 10)).unwrap().text, "- [x] done\n- [ ] ");
        assert_eq!(continue_list(">   - ", (6, 6)).unwrap().text, ">   \n");
    }

    #[test]
    fn tab_on_list_lines_renumbers() {
        let c = cfg();
        let t = "1. a\n2. b\n3. c";
        // indent the second item: it becomes a nested list starting at 1, and "c" becomes 2
        let e = indent(t, (6, 6), &c.tab);
        assert_eq!(e.text, "1. a\n    1. b\n2. c");
        let back = outdent(&e.text, (12, 12), &c.tab);
        assert_eq!(back.text, "1. a\n2. b\n3. c");
        // not a list line: a soft tab at the cursor
        assert_eq!(indent("ab", (1, 1), &c.tab).text, "a    b");
    }

    #[test]
    fn link_encodes_spaces() {
        let e = link("x", (0, 1), "x", "my file.md");
        assert_eq!(e.text, "[x](my%20file.md)");
    }

    /// pulldown-cmark 0.13 can read ` ^2^` as raised text, which the preview doesn't.
    #[test]
    fn removing_formatting_keeps_what_isnt_formatting() {
        let plain = |s: &str| remove_formatting(s, (0, char_count(s))).unwrap().text;
        assert_eq!(plain("x ^2^ is **about** ~5 or ~6"), "x ^2^ is about ~5 or ~6");
        assert_eq!(plain("[[Cure Oven|the oven]] and [[Costs]]"), "the oven and Costs");
    }

    const TAB: &str = "    ";

    /// Reads a text with `|` for the cursor, or two of them around a selection.
    fn marked(text: &str) -> (String, (usize, usize)) {
        let places: Vec<usize> = text.chars().enumerate().filter(|(_, c)| *c == '|').map(|(n, _)| n).collect();
        let start = places[0];
        (text.replace('|', ""), (start, places.get(1).map_or(start, |end| end - 1)))
    }

    /// Writes an edit the same way.
    fn shown(edit: &Edit) -> String {
        let mut chars: Vec<char> = edit.text.chars().collect();
        chars.insert(edit.sel.1, '|');
        if edit.sel.0 != edit.sel.1 {
            chars.insert(edit.sel.0, '|');
        }
        chars.into_iter().collect()
    }

    #[track_caller]
    fn check(edit: impl Fn(&str, (usize, usize)) -> Edit, before: &str, after: &str) {
        let (text, sel) = marked(before);
        assert_eq!(shown(&edit(&text, sel)), after, "from {before:?}");
        // the ends of a selection may come in either order
        assert_eq!(shown(&edit(&text, (sel.1, sel.0))), after, "from {before:?}, backwards");
    }

    #[track_caller]
    fn tab(before: &str, after: &str) {
        check(|text, sel| indent(text, sel, TAB), before, after);
    }

    #[track_caller]
    fn untab(before: &str, after: &str) {
        check(|text, sel| outdent(text, sel, TAB), before, after);
    }

    /// Tab gives `after`, and Shift+Tab gives `before` back.
    #[track_caller]
    fn there_and_back(before: &str, after: &str) {
        tab(before, after);
        untab(after, before);
    }

    #[test]
    fn positions_count_characters() {
        assert_eq!((byte_of("é🎉a", 0), byte_of("é🎉a", 1), byte_of("é🎉a", 2)), (0, 2, 6));
        assert_eq!((byte_of("é🎉a", 3), byte_of("é🎉a", usize::MAX), byte_of("", 5)), (7, 7, 0));
        assert_eq!(char_count("e\u{301}🎉"), 3);
        assert_eq!(line_col("", 0), (1, 1));
        assert_eq!(line_col("é\nbc", 1), (1, 2));
        assert_eq!(line_col("é\nbc", 2), (2, 1));
        assert_eq!(line_col("é\nbc", 99), (2, 3));
        assert_eq!(line_col("a\n", 2), (2, 1));
        let starts: Vec<usize> = (0..5).map(|line| line_start("é\nbc\n", line)).collect();
        assert_eq!(starts, [0, 0, 2, 5, 5]);
        assert_eq!(line_start("ab", 2), 2);
        assert_eq!(selected("é🎉a", (2, 1)), "🎉");
        assert_eq!(selected("abc", (1, 99)), "bc");
    }

    #[test]
    fn the_lines_of_a_selection() {
        assert_eq!(lines_of("a\nb\nc", (0, 2)), 0..1);
        assert_eq!(lines_of("a\nb\nc", (2, 2)), 2..3);
        assert_eq!(lines_of("a\nb\nc", (0, 3)), 0..3);
        assert_eq!(lines_of("a\n", (2, 2)), 2..2);
    }

    #[test]
    fn inserting_replaces_the_selection() {
        check(|t, s| insert_text(t, s, "é🎉"), "a|b|c", "aé🎉|c");
        check(|t, s| link(t, s, "my site", " https://a.b/c d "), "see |this|.", "see [my site](https://a.b/c%20d)|.");
        check(|t, s| image(t, s, "", "a b.png"), "|", "![](a%20b.png)|");
        assert_eq!(encode_url("  a b  c "), "a%20b%20%20c");
    }

    #[test]
    fn surround_keeps_spaces_outside() {
        let bold = |text: &str, sel| surround(text, sel, "**", "**");
        assert_eq!(bold("say hello ", (4, 10)), Edit { text: "say **hello** ".into(), sel: (4, 14) });
        check(bold, "a|b", "a**|**b");
        check(bold, "|  é \t|x", "|  **é** \t|x");
        check(bold, "a|  |b", "a|**  **|b");
        check(|t, s| surround(t, s, "<kbd>", "</kbd>"), "|a|", "|<kbd>a</kbd>|");
    }

    #[test]
    fn surround_gives_each_line_its_own_pair() {
        let bold = |text: &str, sel| surround(text, sel, "**", "**");
        check(bold, "a |b\n\n  \nc  \nd| e", "a |**b**\n\n  \n**c**  \n**d**| e");
        check(bold, "|a\n|b", "|**a**\n|b");
        check(bold, "a|\n\n|b", "a|\n\n|b");
    }

    #[test]
    fn surround_leaves_the_marks_of_a_line_working() {
        let bold = |text: &str, sel| surround(text, sel, "**", "**");
        check(bold, "|- one\n> 2. [x] two\n# three|", "|- **one**\n> 2. [x] **two**\n# **three**|");
        check(bold, "-| one|", "-| **one**|");
        check(bold, "|- |", "|**- **|");
    }

    #[test]
    fn code_blocks() {
        let code = |text: &str, sel| code_block(text, sel, "rust");
        check(code, "|", "```rust\n|\n```");
        check(code, "a|b", "a\n```rust\n|\n```\nb");
        check(code, "a\n|\nb", "a\n```rust\n|\n```\nb");
        check(code, "a |b| c", "a \n|```rust\nb\n```|\n c");
        check(code, "|a\n|b", "|```rust\na\n```|\nb");
        check(code, "|a\n\n|", "|```rust\na\n```|\n\n");
        check(code, "|x `a` y|", "|```rust\nx `a` y\n```|");
        check(code, "|````\na\n````|", "|`````rust\n````\na\n````\n`````|");
    }

    #[test]
    fn tables() {
        let small = "| Column 1 | Column 2 |\n| -------- | -------- |\n|          |          |";
        let insert = |text: &str, sel| table(text, sel, 1, 2);
        let expect = |before: &str, after: &str| check(insert, before, &after.replace("TABLE", small));
        expect("|", "TABLE\n\n|");
        expect("a|", "a\nTABLE\n\n|");
        expect("a\n|\n", "a\nTABLE\n\n|");
        expect("a|b", "a\nTABLE\n\n|b");
        expect("a\n|\nb", "a\nTABLE\n\n|b");
        expect("a\n|\n\nb", "a\nTABLE\n\n|b");
        expect("|kept|", "kept\nTABLE\n\n|");
        assert_eq!(table("", (0, 0), 0, 0).text, "| Column 1 |\n| -------- |\n\n");
        let wide = table("", (0, 0), 2, 12).text;
        assert!(wide.trim_end().lines().all(|line| line.len() == wide.lines().next().unwrap().len()));
        table("", (0, 0), 0, usize::MAX);
        table("", (0, 0), usize::MAX, 1);
    }

    #[test]
    fn headings() {
        check(|t, s| heading(t, s, 2), "### Ti|tle", "## Title|");
        check(|t, s| heading(t, s, 1), "#hash|tag", "# #hashtag|");
        check(|t, s| heading(t, s, 2), "a\n|\nb", "a\n## |\nb");
        check(|t, s| heading(t, s, 3), "|#", "### |");
        check(|t, s| heading(t, s, 2), "a|\n\n# b\n|c", "|## a\n\n## b|\nc");
        check(|t, s| heading(t, s, 2), "> é|", "> ## é|");
        check(|t, s| heading(t, s, 99), "####### a|", "###### ####### a|");
        check(|t, s| heading(t, s, 0), "a|", "# a|");
    }

    #[test]
    fn quotes() {
        check(quote, "a|b", "> ab|");
        check(quote, "|", "> |");
        check(quote, "|a\n\nb|", "|> a\n>\n> b|");
        check(quote, "|> a\n>\n> b|", "|a\n\nb|");
        check(quote, "|> a\n\n> b|", "|a\n\nb|");
        check(quote, "|> > a\n>b|", "|> a\nb|");
        check(quote, "|> a\nb|", "|> > a\n> b|");
        check(quote, "- a\n  > b|", "- a\n  b|");
    }

    #[test]
    fn a_heading_on_an_indented_line_isnt_code() {
        check(|t, s| heading(t, s, 2), "    a|b", "## ab|");
        check(|t, s| heading(t, s, 2), ">   a|b", "> ## ab|");
    }

    #[test]
    fn toggling_a_list() {
        let bullet = |t: &str, s| toggle_list(t, s, ListKind::Bullet, "*");
        let task = |t: &str, s| toggle_list(t, s, ListKind::Check, "*");
        let number = |t: &str, s| toggle_list(t, s, ListKind::Number, "*");
        check(bullet, "o|ne", "* one|");
        check(task, "o|ne", "* [ ] one|");
        check(number, "|one\n\ntwo|", "|1. one\n\n2. two|");
        check(bullet, "|", "* |");
        check(task, "a\n|\nb", "a\n* [ ] |\nb");
        check(bullet, "|- a\n\n+ b|", "|a\n\nb|");
        check(bullet, "|- a\n  b|", "|* a\n  * b|");
        check(bullet, "- [ ] a|", "* a|");
        check(task, "|- [x] a\n1. b|", "|* [x] a\n* [ ] b|");
        check(task, "|- [x] a\n+ [ ] b|", "|a\nb|");
        check(number, "3) a|", "a|");
        check(number, "> - a|", "> 1. a|");
        check(number, "x\n|5. a\nb\n|y", "x\n|1. a\n2. b|\ny");
        check(bullet, "|\n\n|", "|\n|\n");
    }

    #[test]
    fn toggled_numbers_count_at_their_own_level() {
        let number = |t: &str, s| toggle_list(t, s, ListKind::Number, "*");
        check(number, "|- a\n    - b\n    - c\n- d|", "|1. a\n    1. b\n    2. c\n2. d|");
        check(number, "- 2024. was good|", "1. 2024. was good|");
        let many = "a\n".repeat(11);
        assert!(number(&many, (0, 99)).text.ends_with("9. a\n10. a\n11. a\n"));
    }

    #[test]
    fn deleting_lines() {
        check(delete_line, "a\nb|b\nc", "a\n|c");
        check(delete_line, "a\nb|", "a|");
        check(delete_line, "a\n|", "a|");
        check(delete_line, "a\nb|\n", "a\n|");
        check(delete_line, "|a\n|b", "|b");
        check(delete_line, "a|\nb|\nc", "|c");
        check(delete_line, "é|", "|");
        check(delete_line, "|", "|");
    }

    #[test]
    fn reading_a_list_item() {
        let text = |line: &'static str| list_mark_end(line).map(|at| &line[at..]);
        assert_eq!(text("- é"), Some("é"));
        assert_eq!(text(" > >\t12)  a"), Some("a"));
        assert_eq!(text("* [x] a"), Some("a"));
        assert_eq!(text("1. [X]\ta"), Some("a"));
        assert_eq!(text("- [ ]"), Some("[ ]"));
        assert_eq!(text("- [x](y)"), Some("[x](y)"));
        assert_eq!(text("+ "), Some(""));
        for line in ["", "-", "-a", "1.", "1.a", "1 a", "1234567890. a", "é", "> a", "* * *", "- - -", "**a** b"] {
            assert_eq!(list_mark_end(line), None, "{line:?}");
        }
    }

    #[test]
    fn enter_goes_on_with_a_list() {
        let enter = |text: &str, sel| continue_list(text, sel).unwrap();
        check(enter, "> 3) x|", "> 3) x\n> 4) |");
        check(enter, "  -  é|\nb", "  -  é\n  -  |\nb");
        check(enter, "* [x] a|", "* [x] a\n* [ ] |");
        check(enter, "9. a|", "9. a\n10. |");
        check(enter, "09. a|", "09. a\n10. |");
        check(enter, "01. a|", "01. a\n02. |");
        check(enter, "999999999. a|", "999999999. a\n999999999. |");
        for ordinary in ["|- a", "- |a", "- |a|", "a|", "|", "-|", "```\n- a|\n```", "* * *|"] {
            let (text, sel) = marked(ordinary);
            assert_eq!(continue_list(&text, sel), None, "{ordinary:?}");
        }
        assert!(continue_list("- a", (99, 99)).is_some());
    }

    #[test]
    fn enter_on_an_empty_item_ends_the_list() {
        let enter = |text: &str, sel| continue_list(text, sel).unwrap();
        check(enter, "* one\n* |", "* one\n\n|");
        check(enter, ">   - |", ">   \n|");
        check(enter, "- [ ] |\nb", "\n|\nb");
    }

    #[test]
    fn tab_in_ordinary_text() {
        tab("a|b", "a    |b");
        tab("a|bc|d", "a    |d");
        tab("|a\n\nb|", "|    a\n\n    b|");
        tab("|a\n|b", "|    a\n|b");
        tab("|", "    |");
        untab("      a|b", "  a|b");
        untab("  a|", "a|");
        untab("\ta|", "a|");
        untab("  \ta|", "a|");
        untab("  |  a", "|a");
        untab("|    a\n  b\nc|", "|a\nb\nc|");
        check(|t, s| outdent(t, s, "\t"), "      a|", "  a|");
        check(|t, s| indent(t, s, "\t"), "- a\n- b|", "- a\n\t- b|");
    }

    #[test]
    fn tab_nests_an_item_and_the_numbers_follow() {
        there_and_back("1. a\n2. b|\n3. c", "1. a\n    1. b|\n2. c");
        there_and_back("1. a\n|2. b\n3. c", "1. a\n    |1. b\n2. c");
        there_and_back("1. a\n|2. b\n3. c|\n4. d", "1. a\n|    1. b\n    2. c|\n2. d");
        there_and_back("1. a\n    1. b\n2. c|\n3. d", "1. a\n    1. b\n    2. c|\n2. d");
        there_and_back("- a\n- |", "- a\n    - |");
        tab("1. a\n2. |", "1. a\n    1. |");
    }

    #[test]
    fn a_list_keeps_the_number_it_starts_at() {
        there_and_back("5. a\n6. b|\n7. c", "5. a\n    1. b|\n6. c");
        untab("5. a|\n9. b", "5. a|\n9. b"); // nothing to take off, so nothing changes
        tab("3) a\n9) b|\n9)  c", "3) a\n    1) b|\n4)  c");
    }

    #[test]
    fn numbers_that_get_longer_or_shorter() {
        let list = |numbers: Range<usize>| numbers.map(|n| format!("{n}. a\n")).collect::<String>();
        let before = format!("{}10. b\n11. c|c", list(1..10));
        tab(&before, &format!("{}10. b\n    1. c|c", list(1..10)));
        let nested = format!("{}    1. b|\n10. c\n11. d", list(1..10));
        untab(&nested, &format!("{}10. b|\n11. c\n12. d", list(1..10)));
        there_and_back(
            &format!("{}|9. x\n10. b|\n11. c", list(1..9)),
            &format!("{}|    1. x\n    2. b|\n9. c", list(1..9)),
        );
    }

    #[test]
    fn only_the_list_of_the_changed_lines_is_counted() {
        there_and_back(
            "7. x\n7. y\n\ntext\n\n1. a\n2. b|\n\n# H\n4. z\n4. z",
            "7. x\n7. y\n\ntext\n\n1. a\n    1. b|\n\n# H\n4. z\n4. z",
        );
        tab("4. x\n4. y\n> 1. a\n> 2. b|", "4. x\n4. y\n> 1. a\n>     1. b|");
    }

    #[test]
    fn a_list_goes_on_over_blank_and_further_lines() {
        there_and_back("1. a\n\n2. b|\n\n3. c", "1. a\n\n    1. b|\n\n2. c");
        there_and_back("|1. a\n\n2. b|\n\n3. c", "|    1. a\n\n    2. b|\n\n3. c");
        there_and_back("1. a\n\n   more\n2. b|\n3. c", "1. a\n\n   more\n    1. b|\n2. c");
        there_and_back("1. a\nwrapped\n2. b|\n3. c", "1. a\nwrapped\n    1. b|\n2. c");
        there_and_back("1. a\n   > quoted\n2. b|", "1. a\n   > quoted\n    1. b|");
    }

    #[test]
    fn nested_and_quoted_lists() {
        there_and_back("> 1. a\n> 2. b|\n> 3. c", "> 1. a\n>     1. b|\n> 2. c");
        there_and_back("- > 1. a\n  > 2. b|", "- > 1. a\n  >     1. b|");
        tab("1. a\n    1. b\n    2. c|\n2. d\n    1. e", "1. a\n    1. b\n        1. c|\n2. d\n    1. e");
        untab("1. a\n    1. b|\n    2. c\n2. d", "1. a\n2. b|\n    1. c\n3. d");
        untab("1. a\n    - b|\n2. c", "1. a\n- b|\n1. c");
        // text that looks like a number inside another item stays
        tab("- x\n- 2024. was good|", "- x\n    - 2024. was good|");
    }

    #[test]
    fn code_inside_items_is_not_a_list() {
        there_and_back("1. a\n   ```\n   7. x\n   ```\n2. b|\n3. c", "1. a\n   ```\n   7. x\n   ```\n    1. b|\n2. c");
        // a line outside the item ends its code, even without a closing fence
        there_and_back("1. a\n   ~~~\n   7. x\n2. b\n3. c|", "1. a\n   ~~~\n   7. x\n2. b\n    1. c|");
        tab("- a\n  ```\n  - x|\n  ```", "- a\n  ```\n  - x    |\n  ```");
    }

    #[test]
    fn every_function_takes_every_selection() {
        let texts = [
            "",
            "\n",
            "\n\n\n",
            " ",
            "é",
            "🎉\n",
            "e\u{301}\u{301}",
            "\u{301}",
            "\t- a",
            "a\r\nb",
            "\u{a0}- a",
            "- ",
            "-",
            "1.",
            "* * *",
            "- - 1. a",
            "> > - é",
            ">",
            ">\t1) a\n>",
            "- [ ] ",
            "- [x]\n- [X] é",
            "9. a\n9. b\n   1. c",
            "999999999. a\n1. b",
            "000. a\n0. b",
            "    5. a\n\n\n6) b",
            "1. ```\n   1. a\n   ```\n2. b",
            "~~~\n- a",
            "``` `\n````",
            "# a\n#\n#b",
            "a  \n\n b\t\n",
            "- > 1. é\n  > 2. 🎉\nlazy\n> x",
            "  \t> \t- a\n\t\t1. b",
        ];
        for text in texts {
            let len = char_count(text);
            for start in 0..=len + 2 {
                for end in 0..=len + 2 {
                    try_everything(text, (start, end));
                }
            }
            try_everything(text, (usize::MAX, 0));
        }
    }

    fn try_everything(text: &str, sel: (usize, usize)) {
        let len = char_count(text);
        let clamped = (sel.0.min(sel.1).min(len), sel.0.max(sel.1).min(len));
        let mut edits = vec![
            insert_text(text, sel, "é"),
            surround(text, sel, "**", "**"),
            surround(text, sel, "", ""),
            link(text, sel, "é", " "),
            image(text, sel, "", "é é"),
            code_block(text, sel, "é"),
            table(text, sel, 1, 2),
            heading(text, sel, 3),
            quote(text, sel),
            delete_line(text, sel),
        ];
        for kind in [ListKind::Bullet, ListKind::Check, ListKind::Number] {
            edits.push(toggle_list(text, sel, kind, "-"));
        }
        for tab in ["    ", "  ", "\t", ""] {
            edits.extend([indent(text, sel, tab), outdent(text, sel, tab)]);
        }
        edits.extend(continue_list(text, sel));
        let changed = change_selected(text, sel, title_case);
        assert_eq!(changed.is_some(), clamped.0 != clamped.1);
        edits.extend(changed);
        for edit in &edits {
            let len = char_count(&edit.text);
            assert!(edit.sel.0 <= edit.sel.1 && edit.sel.1 <= len, "{text:?} {sel:?} gave {edit:?}");
        }
        // what was typed is still there, apart from the tick of a task that's no longer one
        let letters = |text: &str| {
            text.replace("[X]", "").replace("[x]", "").chars().filter(|c| c.is_alphabetic()).collect::<String>()
        };
        for edit in edits[7..9].iter().chain(&edits[10..13]) {
            assert_eq!(letters(&edit.text), letters(text), "{text:?} {sel:?}");
        }
        assert_eq!(selected(text, sel), selected(text, clamped));
        line_col(text, sel.0);
        line_start(text, sel.0);
        list_mark_end(text);
    }

    #[test]
    fn long_texts_take_no_longer_than_their_length() {
        // Work that grows as the square of the length would make this test take minutes.
        for piece in ["1. a\n", "- ", "> ", "    ", "`", "#", "- a\n\n", "> - 1. ", "9", "\n", "[ ] ", "*a "] {
            let text = piece.repeat(40_000 / piece.len());
            let text = format!("{text}x\n{}", "\n".repeat(5_000));
            for sel in [(0, 0), (0, usize::MAX), (usize::MAX, usize::MAX)] {
                try_everything(&text, sel);
            }
        }
    }

    #[test]
    fn changing_the_selected_text() {
        check(|t, s| change_selected(t, s, |x| x.to_uppercase()).unwrap(), "a|ß|c", "a|SS|c");
        assert_eq!(change_selected("abc", (1, 1), title_case), None);
        assert_eq!(change_selected("abc", (7, 9), title_case), None);
        assert_eq!(title_case("don't STOP, l’été d'or"), "Don't Stop, L’été D'or");
        assert_eq!(title_case("'quoted' well-known 3rd"), "'Quoted' Well-Known 3rd");
        assert_eq!(title_case("e\u{301}te\u{301} ΟΔΟΣ"), "E\u{301}te\u{301} Οδος");
        assert_eq!(html_escape("<a href=\"x\">é & 'b'</a>"), "&lt;a href=&quot;x&quot;&gt;é &amp; 'b'&lt;/a&gt;");
        assert_eq!(percent_encode("a-b._~ /é?"), "a-b._~%20%2F%C3%A9%3F");
    }
}
