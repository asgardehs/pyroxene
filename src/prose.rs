//! Picks out the prose in a code file for the spell checker: the comments (and Python's docstrings) in
//! Python, TOML and YAML, in Typst the document's own text as well, and in a template for new notes the
//! note's text without the tags.
//!
//! `of` builds a small Markdown text with only the prose in it, which Harper reads like any note, and
//! remembers where each character came from. A finding is moved back with `Prose::place`, which turns
//! down one that isn't a single unbroken piece of the file: its fix would write over what's between,
//! such as the `#` of the next comment line.

use crate::code_colours::{comments, Comment, Language};
use crate::note_templates::{self, Tag};
use std::ops::Range;
use typst_syntax::{LinkedNode, SyntaxKind};

/// Stands in for code in the middle of a sentence, so the words around it still read as a sentence.
/// Harper doesn't check Markdown's inline code.
const CODE: &str = "`x`";

/// Comments for tools rather than people.
const FOR_TOOLS: &[&str] = &["noqa", "type:", "pylint:", "pragma:", "fmt:", "ruff:", "mypy:", "yaml-language-server:", "!"];

pub struct Prose {
    pub text: String,
    /// For each character of `text`, its character position in the file. None for what was put in
    /// between.
    from: Vec<Option<usize>>,
    /// Where in `text`, in characters, the comments start. Before that comes a Typst file's own text.
    comments_at: usize,
}

/// The prose in a file, or None when all of it is.
pub fn of(text: &str, language: Language) -> Option<Prose> {
    let mut b = Build::new(text);
    match language {
        Language::Markdown | Language::Plain => return None,
        Language::Template => b.template(),
        Language::Python | Language::Toml | Language::Yaml => b.comments(&comments(text, language)),
        Language::Typst => {
            let root = typst_syntax::parse(text);
            let root = LinkedNode::new(&root);
            // the content inside code, such as a caption, is read after the text around it
            let mut inside = Vec::new();
            b.markup(&root, &mut inside);
            while let Some(block) = inside.pop() {
                b.block();
                b.markup(&block, &mut inside);
            }
            b.block();
            b.out.comments_at = b.out.from.len();
            let mut found = Vec::new();
            typst_comments(&root, &mut found);
            b.comments(&found);
        }
    }
    Some(b.out)
}

impl Prose {
    /// Where a range of `text`, in characters, is in the file, if it's one unbroken piece there.
    pub fn place(&self, chars: &Range<usize>) -> Option<Range<usize>> {
        let from = self.from.get(chars.clone())?;
        let start = (*from.first()?)?;
        from.iter().enumerate().all(|(i, c)| *c == Some(start + i)).then(|| start..start + from.len())
    }

    /// Whether a range of `text`, in characters, is in a comment.
    pub fn in_comment(&self, chars: &Range<usize>) -> bool {
        chars.start >= self.comments_at
    }

    /// Whether a range of `text` (given as its characters) holds a name from the code, or part of one: comments are full of
    /// `file.rs`, `is_ready` and `getName`. Only in comments, because a document's text is prose.
    pub fn names_code(&self, text: &[char], chars: &Range<usize>) -> bool {
        if !self.in_comment(chars) {
            return false;
        }
        let start = text[..chars.start].iter().rposition(|c| c.is_whitespace()).map_or(0, |i| i + 1);
        let end = text[chars.end..].iter().position(|c| c.is_whitespace()).map_or(text.len(), |i| chars.end + i);
        text[start..end].split(|c| c.is_whitespace()).any(is_name)
    }
}

/// Whether a word is written the way code names things: punctuation or a capital in the middle.
fn is_name(word: &[char]) -> bool {
    let word: String = word.iter().collect();
    let word = word.trim_matches(|c: char| !c.is_alphanumeric() && c != '_');
    let chars: Vec<char> = word.chars().collect();
    let inside = chars.get(1..chars.len().saturating_sub(1)).unwrap_or_default();
    word.contains('_') || inside.iter().any(|c| "./\\:=([{<>@#".contains(*c)) || chars.windows(2).any(|w| w[0].is_lowercase() && w[1].is_uppercase())
}

struct Build<'a> {
    file: &'a str,
    /// The character position of each byte that starts one.
    char_at: Vec<usize>,
    out: Prose,
}

impl<'a> Build<'a> {
    fn new(file: &'a str) -> Self {
        let mut char_at = vec![0; file.len() + 1];
        let mut count = 0;
        for (byte, _) in file.char_indices() {
            char_at[byte] = count;
            count += 1;
        }
        char_at[file.len()] = count;
        Self { file, char_at, out: Prose { text: String::new(), from: Vec::new(), comments_at: 0 } }
    }

    /// Adds a piece of the file, by its bytes.
    fn add(&mut self, bytes: Range<usize>) {
        let start = self.char_at[bytes.start];
        let piece = &self.file[bytes];
        self.out.text.push_str(piece);
        self.out.from.extend((0..piece.chars().count()).map(|i| Some(start + i)));
    }

    /// Adds something that isn't in the file.
    fn put(&mut self, s: &str) {
        self.out.text.push_str(s);
        self.out.from.extend(s.chars().map(|_| None));
    }

    /// Ends the paragraph, if there is one.
    fn block(&mut self) {
        if !self.out.text.is_empty() {
            while !self.out.text.ends_with("\n\n") {
                self.put("\n");
            }
        }
    }

    /// Adds the text of the note a template makes. A blank stands for words that aren't there yet, and the
    /// other tags leave nothing. Its comments aren't checked, because they're mostly about names.
    fn template(&mut self) {
        let parts = note_templates::parts(self.file);
        let mut skip: Vec<(Range<usize>, &str)> = parts.front.into_iter().map(|f| (f, "\n")).collect();
        skip.extend(parts.tags.into_iter().map(|(tag, kind)| (tag, if kind == Tag::Blank { CODE } else { "" })));
        skip.sort_by_key(|(r, _)| r.start);
        let mut at = 0;
        for (r, instead) in skip {
            // a tag in the front matter is gone already
            if r.start >= at {
                self.add(at..r.start);
                self.put(instead);
                at = r.end;
            }
        }
        self.add(at..self.file.len());
        self.out.comments_at = self.out.from.len();
    }

    /// Adds comments. Those on lines of their own, one right below the other, are one paragraph, as
    /// they read; one after code is a paragraph of its own.
    fn comments(&mut self, found: &[Comment]) {
        let mut last_end = None; // where the previous comment's line ended, if the next one can join it
        for (i, c) in found.iter().enumerate() {
            let line_start = self.file[..c.bytes.start].rfind('\n').map_or(0, |n| n + 1);
            let alone = self.file[line_start..c.bytes.start].trim().is_empty();
            let line_end = self.file[c.bytes.end..].find('\n').map_or(self.file.len(), |n| c.bytes.end + n + 1);
            if !alone || last_end != Some(line_start) || c.block || i.checked_sub(1).is_some_and(|p| found[p].block) {
                self.block();
            }
            last_end = alone.then_some(line_end);
            if c.block {
                self.block_comment(c.bytes.clone());
            } else {
                let line = &self.file[c.bytes.clone()];
                let words = line.trim_start().trim_start_matches(['#', '/']);
                let words = words.strip_prefix(' ').unwrap_or(words);
                self.comment_line(c.bytes.end - words.len()..c.bytes.end);
            }
        }
        self.block();
    }

    fn comment_line(&mut self, bytes: Range<usize>) {
        let words = &self.file[bytes.clone()];
        // a line of dashes, or an empty one, is a gap between two paragraphs
        if !words.chars().any(char::is_alphanumeric) {
            self.block();
        } else if !FOR_TOOLS.iter().any(|t| words.starts_with(t)) {
            self.add(bytes);
            self.put("\n");
        }
    }

    /// A comment with a start and an end: Python's docstrings and Typst's `/* */`. The indentation its
    /// lines share goes, so what's left is only what an example in it adds.
    fn block_comment(&mut self, bytes: Range<usize>) {
        let whole = &self.file[bytes.clone()];
        let quotes: &[char] = &['"', '\''];
        let (open, close): (&[char], &[char]) = if whole.trim_start().starts_with(quotes) { (quotes, quotes) } else { (&['/', '*'], &['*', '/']) };
        let inner = whole.trim_start().trim_start_matches(open);
        let start = bytes.end - inner.len();
        let end = start + inner.trim_end_matches(close).len();
        let lines = self.file[start..end].split_inclusive('\n');
        let indent = |l: &str| l.len() - l.trim_start_matches([' ', '\t']).len();
        let shared = lines.clone().skip(1).filter(|l| !l.trim().is_empty()).map(indent).min().unwrap_or(0);
        let mut at = start;
        for (i, line) in lines.enumerate() {
            let skip = if i == 0 { indent(line) } else { shared.min(indent(line)) };
            self.comment_line(at + skip..at + line.trim_end_matches('\n').len().max(skip));
            at += line.len();
        }
    }

    /// Adds a Typst document's text. What's in square brackets inside code goes into `inside`.
    fn markup<'n>(&mut self, node: &LinkedNode<'n>, inside: &mut Vec<LinkedNode<'n>>) {
        for child in node.children() {
            use SyntaxKind::*;
            match child.kind() {
                Text | SmartQuote => self.add(child.range()),
                Space => {
                    if !self.out.text.is_empty() && !self.out.text.ends_with(char::is_whitespace) {
                        self.add(child.range());
                    }
                }
                Escape if child.len() == 2 => self.add(child.offset() + 1..child.offset() + 2),
                // the characters Typst makes of them, so Harper doesn't ask for those instead
                Shorthand => self.put(match child.leaf_text().as_str() {
                    "--" => "–",
                    "---" => "—",
                    "..." => "…",
                    "-?" => "",
                    "-" => "-",
                    _ => " ",
                }),
                Linebreak => self.put(" "),
                Parbreak => self.block(),
                Markup | Strong | Emph => self.markup(&child, inside),
                Heading => self.own_line("# ", &child, inside),
                ListItem | EnumItem | TermItem => self.own_line("- ", &child, inside),
                Escape | Raw | Equation | Ref | Link => self.put(CODE),
                // these have only markup around them or belong to the item they start
                Hash | Label | Semicolon | Error | Star | Underscore | HeadingMarker | ListMarker | EnumMarker | TermMarker | Colon => {}
                LeftBracket | RightBracket | LineComment | BlockComment | Shebang | End => {}
                kind => {
                    // code: a statement leaves nothing in the text, anything else stands for something
                    if !matches!(kind, LetBinding | SetRule | ShowRule | ModuleImport | ModuleInclude) {
                        self.put(CODE);
                    }
                    contents(&child, inside);
                }
            }
        }
    }

    fn own_line<'n>(&mut self, marker: &str, node: &LinkedNode<'n>, inside: &mut Vec<LinkedNode<'n>>) {
        self.block();
        self.put(marker);
        self.markup(node, inside);
        self.block();
    }
}

/// The outermost content blocks (`[...]`) in some Typst code.
fn contents<'a>(node: &LinkedNode<'a>, found: &mut Vec<LinkedNode<'a>>) {
    for child in node.children() {
        if child.kind() == SyntaxKind::ContentBlock {
            found.push(child);
        } else {
            contents(&child, found);
        }
    }
}

fn typst_comments(node: &LinkedNode, found: &mut Vec<Comment>) {
    match node.kind() {
        SyntaxKind::LineComment => found.push(Comment { bytes: node.range(), block: false }),
        SyntaxKind::BlockComment => found.push(Comment { bytes: node.range(), block: true }),
        _ => node.children().for_each(|c| typst_comments(&c, found)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The prose, with every piece checked to be where `place` says it is.
    fn prose(text: &str, language: Language) -> String {
        let p = of(text, language).expect("a code file");
        let (file, out): (Vec<char>, Vec<char>) = (text.chars().collect(), p.text.chars().collect());
        assert_eq!(out.len(), p.from.len());
        for (i, c) in out.iter().enumerate() {
            if let Some(r) = p.place(&(i..i + 1)) {
                assert_eq!(file[r.start], *c);
            }
        }
        p.text
    }

    #[test]
    fn notes_and_plain_text_are_all_prose() {
        assert!(of("# a", Language::Markdown).is_none());
        assert!(of("# a", Language::Plain).is_none());
    }

    #[test]
    fn a_templates_tags_and_front_matter_are_not_prose() {
        let template = "---\npyroxene:\n  name: x\n---\n{# why #}\n---\na: {{ b }}\n---\n# {{ title }}\n\nAbout {{ c | link }}, é{% if d %} and more{% endif %}.\n";
        assert_eq!(prose(template, Language::Template), "\n\n\n# `x`\n\nAbout `x`, é and more.\n");
    }

    #[test]
    fn only_the_comments_of_code_are_prose() {
        let py = "#!/usr/bin/env python\n# One é\n# two\n\n# ---\n## Three\nx = 'no'  # after\n# next\ny = 1  # noqa: E501\n";
        assert_eq!(prose(py, Language::Python), "One é\ntwo\n\nThree\n\nafter\n\nnext\n\n");
        assert_eq!(prose("# A note\ntitle = \"no # no\" # yes\n", Language::Toml), "A note\n\nyes\n\n");
        assert_eq!(prose("# A note\nkey: no\ntext: |\n  # no\n", Language::Yaml), "A note\n\n");
        assert_eq!(prose("x = 1\n", Language::Python), "");
        assert_eq!(prose("", Language::Python), "");
    }

    #[test]
    fn docstrings_lose_only_the_indentation_they_share() {
        let py = "def f():\n    \"\"\"Does it.\n\n    Like this:\n\n        f()\n    \"\"\"\n    s = \"\"\"no\"\"\"\n";
        assert_eq!(prose(py, Language::Python), "Does it.\n\nLike this:\n\n    f()\n\n", "and a string isn't one");
    }

    #[test]
    fn typst_gives_its_text_and_comments_without_the_code() {
        let typ = "#import \"a.typ\": *\n#let n = 1 // why\n= Title é <lab>\nSome *bold* text\\# -- with #n and $x^2$, see @lab.\n\n- item\n#figure(image(\"no.png\"), caption: [A _good_ caption])\n/* more */";
        assert_eq!(prose(typ, Language::Typst), "# Title é\n\nSome bold text# – with `x` and `x`, see `x`.\n\n- item\n\n`x`\n\nA good caption\n\nwhy\n\nmore \n\n");
    }

    /// A fix is written over the finding's place, so a finding may not reach over a comment's marker.
    #[test]
    fn a_place_is_one_unbroken_piece_of_the_file() {
        let p = of("# the\n# the end\n", Language::Python).unwrap();
        assert_eq!(p.text, "the\nthe end\n\n");
        assert_eq!(p.place(&(4..11)), Some(8..15));
        assert_eq!(p.place(&(0..7)), None);
        assert_eq!(p.place(&(0..99)), None);
    }

    /// Code is checked while it's being typed, so it's often cut off in the middle of something.
    #[test]
    fn half_typed_code_is_no_trouble() {
        let py = "# é\nx = '''a\n'''\ndef f():\n    \"\"\"Dé.\n\n   \n      x\n  \"\"\"  # b\n";
        let typ = "/* é\n   b */ = A *b _c_* \\u{41} \\é #f([a #g[é]], $x$)[- b\n/ T: d] `r` --- // é\n+ é";
        for (text, languages) in [(py, &[Language::Python, Language::Toml, Language::Yaml][..]), (typ, &[Language::Typst])] {
            for (from, _) in text.char_indices() {
                for &language in languages {
                    prose(&text[..from], language);
                    prose(&text[from..], language);
                }
            }
        }
    }

    #[test]
    fn names_from_the_code_are_recognised() {
        for name in ["src/main.rs", "is_ready", "getName", "(see", "a.b()", "x=1", "`__init__`"] {
            let chars: Vec<char> = name.chars().collect();
            assert_eq!(is_name(&chars), name != "(see", "{name}");
        }
        for word in ["word.", "(word)", "\"Word\",", "don't", "well-known", "PDF", "end:"] {
            assert!(!is_name(&word.chars().collect::<Vec<_>>()), "{word}");
        }
    }
}
