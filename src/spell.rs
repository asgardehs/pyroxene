//! Spelling and grammar checking with Harper (`harper-core`), built into Pyroxene, so it's the
//! same on every system with nothing to install. English only, in five dialects (FEATURES.md §6).
//!
//! Harper's rules each have a name (`SpellCheck`, `RepeatedWords`, `UseTitleCase`, ...). Spelling
//! is the `SpellCheck` rule; every other rule is grammar or style, underlined in another colour.
//! Rules can be turned off one at a time (`Settings::rules_off`), and grammar as a whole.
//!
//! - `Checker::check` is the checking itself, a plain function of the text, easy to test.
//!   `check_file` checks only the prose of a code file (`prose.rs`).
//! - `Speller` is the editor's side. Harper takes about a second for its first check and hundreds
//!   of milliseconds for a long document, so checks run on a thread of their own, which only ever
//!   checks the newest text it was sent.
//! - Words added to the dictionary go into the open folder's `.pyroxene/dictionary.txt`, next to
//!   the notes that use them and versioned with them (or Pyroxene's own file with no folder open).

use crate::code_colours::Language;
use harper_core::linting::{Lint, LintGroup, Suggestion};
use harper_core::parsers::{Markdown, MarkdownOptions};
use harper_core::spell::{FstDictionary, MergedDictionary, MutableDictionary};
use harper_core::{Dialect, DictWordMetadata, Document};
use std::collections::HashSet;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;

/// The dialects Harper knows, by the language code kept in the settings (`Settings::dictionary`).
pub const DIALECTS: &[&str] = &["en-US", "en-GB", "en-CA", "en-AU", "en-IN"];

/// Harper's dialect for a language code. Any other code, like the `de-DE` an older Pyroxene could
/// save from the Windows checker, means American English.
pub fn dialect(code: &str) -> Dialect {
    match code {
        "en-GB" => Dialect::British,
        "en-CA" => Dialect::Canadian,
        "en-AU" => Dialect::Australian,
        "en-IN" => Dialect::Indian,
        _ => Dialect::American,
    }
}

/// A language code Pyroxene can check: the code itself if Harper has it, else `en-US`.
pub fn known_code(code: &str) -> &'static str {
    DIALECTS.iter().find(|c| **c == code).copied().unwrap_or("en-US")
}

/// Harper's spelling rule. Every other rule is grammar or style.
pub const SPELLING: &str = "SpellCheck";

/// Rules that don't fit comments in code: these often start in lower case, line things up with spaces,
/// and keep to the characters on the keyboard.
const NOT_IN_COMMENTS: &[&str] = &["SentenceCapitalization", "Spaces", "Dashes", "UseEllipsisCharacter", "NumericRangeEnDash"];

/// Rules that start off: title case in headings flags ordinary sentence-case headings.
pub fn default_rules_off() -> Vec<String> {
    vec!["UseTitleCase".to_string()]
}

/// A rule's name for people: `UseTitleCase` becomes "Use title case".
pub fn rule_name(rule: &str) -> String {
    let mut out = String::new();
    for (i, c) in rule.chars().enumerate() {
        if c.is_uppercase() && i > 0 {
            out.push(' ');
            out.extend(c.to_lowercase());
        } else {
            out.push(c);
        }
    }
    out
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Spelling,
    Grammar,
}

/// Byte ranges of the findings to underline, with their kind.
pub type Marks = Vec<(Range<usize>, Kind)>;

/// Something Harper found, by character positions in the text (the unit egui's cursor uses).
#[derive(Clone, Debug, PartialEq)]
pub struct Finding {
    pub chars: Range<usize>,
    /// The text as written: one word for spelling, sometimes several for grammar (`this this`).
    pub text: String,
    pub kind: Kind,
    /// The rule's name, for turning it off.
    pub rule: String,
    pub message: String,
    /// What to put in the finding's place. Empty means remove it.
    pub suggestions: Vec<String>,
}

/// Whether this is a letter with a full stop, such as the end of "190 °C.", a variable or an initial.
/// Harper takes the two for one word that it doesn't know, though it leaves the letter alone without the
/// full stop. Several (`J.R.`, `N.m.`) need a capital, so that `e.q.` is still a mistake.
fn is_letters(word: &[char]) -> bool {
    let pairs = word.chunks(2).all(|p| matches!(p, [letter, '.'] if letter.is_alphabetic()));
    pairs && (word.len() == 2 || word.iter().any(|c| c.is_uppercase()))
}

/// Harper set up for one dialect, one list of extra words and one choice of rules.
pub struct Checker {
    dictionary: Arc<MergedDictionary>,
    rules: LintGroup,
}

impl Checker {
    /// `grammar` false leaves only the spelling rule on; `rules_off` names rules to leave out.
    pub fn new(code: &str, words: &[String], grammar: bool, rules_off: &[String]) -> Self {
        let mut own = MutableDictionary::new();
        for w in words {
            // as written and in lower case, so "Ecoat" also accepts "ecoat" and "ECOAT" (Harper
            // tries a word as written and in lower case), as the Windows checker did
            own.append_word_str(w, DictWordMetadata::default());
            own.append_word_str(&w.to_lowercase(), DictWordMetadata::default());
        }
        let mut dictionary = MergedDictionary::new();
        dictionary.add_dictionary(FstDictionary::curated());
        dictionary.add_dictionary(Arc::new(own));
        let dictionary = Arc::new(dictionary);
        // Harper's own choice of rules, then ours
        let mut rules = LintGroup::new_curated(dictionary.clone(), dialect(code));
        if !grammar {
            rules.set_all_rules_to(Some(false));
            rules.config.set_rule_enabled(SPELLING, true);
        }
        for rule in rules_off {
            rules.config.set_rule_enabled(rule, false);
        }
        Checker { dictionary, rules }
    }

    /// What's wrong in a file's prose (`prose.rs`): the comments of a code file, or all of a note.
    pub fn check_file(&mut self, text: &str, language: Language) -> Vec<Finding> {
        let Some(prose) = crate::prose::of(text, language) else { return self.check(text) };
        let (file, prose_chars): (Vec<char>, Vec<char>) = (text.chars().collect(), prose.text.chars().collect());
        let mut found: Vec<Finding> = self
            .check(&prose.text)
            .into_iter()
            .filter(|f| !prose.names_code(&prose_chars, &f.chars))
            .filter(|f| !(prose.in_comment(&f.chars) && NOT_IN_COMMENTS.contains(&f.rule.as_str())))
            .filter_map(|f| {
                let chars = prose.place(&f.chars)?;
                let text = file.get(chars.clone())?.iter().collect();
                Some(Finding { chars, text, ..f })
            })
            .collect();
        // a Typst file's comments come after all of its text
        found.sort_by_key(|f| f.chars.start);
        found
    }

    /// What's wrong in a Markdown text, sorted by position, with no two findings overlapping.
    /// Harper skips front matter, code, link addresses, bare URLs and HTML tags itself; `mask`
    /// hides the rest that isn't prose.
    pub fn check(&mut self, text: &str) -> Vec<Finding> {
        let masked = mask(text);
        let doc = Document::new(&masked, &Markdown::new(MarkdownOptions::default()), self.dictionary.as_ref());
        let chars: Vec<char> = text.chars().collect();
        let mut lints: Vec<(String, Lint)> =
            self.rules.organized_lints(&doc).into_iter().flat_map(|(rule, lints)| lints.into_iter().map(move |l| (rule.clone(), l))).collect();
        // A fix for a stretch with something hidden in it would delete that: to Harper, a wikilink between
        // two words is only too many spaces.
        let seen: Vec<char> = masked.chars().collect();
        lints.retain(|(_, l)| l.suggestions.is_empty() || chars.get(l.span.start..l.span.end) == seen.get(l.span.start..l.span.end));
        lints.retain(|(rule, l)| rule != SPELLING || !chars.get(l.span.start..l.span.end).is_some_and(is_letters));
        without_overlaps(lints)
            .into_iter()
            .filter_map(|(rule, lint)| {
                let span = lint.span.start..lint.span.end;
                let text: String = chars.get(span.clone())?.iter().collect();
                let kind = if rule == SPELLING { Kind::Spelling } else { Kind::Grammar };
                // part numbers and other words with digits, which the Windows checker skipped too
                if kind == Kind::Spelling && text.chars().any(|c| c.is_ascii_digit()) {
                    return None;
                }
                let mut suggestions: Vec<String> = Vec::new();
                for s in lint.suggestions {
                    let with = match s {
                        Suggestion::ReplaceWith(c) => c.into_iter().collect(),
                        Suggestion::InsertAfter(c) => format!("{text}{}", c.into_iter().collect::<String>()),
                        Suggestion::Remove => String::new(),
                    };
                    // Harper can offer the same fix twice ("There's" for `Their`)
                    if with.trim_end() != text && !suggestions.iter().any(|s| s.trim_end() == with.trim_end()) {
                        suggestions.push(with);
                    }
                }
                Some(Finding { chars: span, text, kind, rule, message: lint.message, suggestions })
            })
            .collect()
    }
}

/// Keeps one finding where several overlap (`alot` is spelling, `SplitWords` and `OpenCompounds`):
/// the most important (Harper's lowest priority), then the longest. The same rule as Harper's
/// `remove_overlaps`, which would lose the rule names. Returns them sorted by position.
fn without_overlaps(mut lints: Vec<(String, Lint)>) -> Vec<(String, Lint)> {
    lints.sort_by_key(|(_, l)| l.priority);
    lints.sort_by_key(|(_, l)| (l.span.start, usize::MAX - l.span.end));
    let mut covered = 0;
    lints.retain(|(_, l)| {
        let keep = l.span.start >= covered;
        if keep {
            covered = l.span.end;
        }
        keep
    });
    lints
}

/// Blanks out what Harper would read as prose but isn't: `:emoji:` shortcodes (GitHub shows them as
/// emoji), `[[wikilinks]]` (a note's name) and a callout's `[!warning]` marker (`callout.rs`), which
/// Harper would call a sentence without a capital. Each character becomes one space, so positions
/// don't move; line breaks are kept.
pub fn mask(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = chars.clone();
    // callout markers: a quote line (any depth of `>`) that starts with one
    let mut line_start = 0;
    for line in text.split_inclusive('\n') {
        let quoted = line.trim_start_matches(['>', ' ', '\t']);
        if quoted.len() < line.len() && line.trim_start().starts_with('>') {
            if let Some(c) = crate::callout::callout_header(quoted) {
                let at = line_start + line[..line.len() - quoted.len()].chars().count();
                let marker = quoted[..c.marker_len].chars().count();
                for ch in &mut out[at..at + marker] {
                    *ch = ' ';
                }
            }
        }
        line_start += line.chars().count();
    }
    let mut i = 0;
    while i < chars.len() {
        let end = if chars[i] == '[' && chars.get(i + 1) == Some(&'[') {
            // up to the closing ]], on the same line
            (i + 2..chars.len().saturating_sub(1)).take_while(|&j| chars[j] != '\n').find(|&j| chars[j] == ']' && chars[j + 1] == ']').map(|j| j + 2)
        } else if chars[i] == ':' {
            let name = (i + 1..chars.len()).take_while(|&j| chars[j].is_ascii_alphanumeric() || chars[j] == '_').count();
            (name > 0 && chars.get(i + 1 + name) == Some(&':')).then_some(i + name + 2)
        } else {
            None
        };
        match end {
            Some(end) => {
                for c in &mut out[i..end] {
                    *c = ' ';
                }
                i = end;
            }
            None => i += 1,
        }
    }
    out.into_iter().collect()
}

/// Where words added to the dictionary go: `.pyroxene/dictionary.txt` in the open folder, so they
/// sit with the notes that use them. With no folder open, Pyroxene's own file (`own`, None in tests
/// and screenshot mode, so they never write there).
pub fn words_file(folder: Option<&Path>, own: Option<&Path>) -> Option<PathBuf> {
    match folder {
        Some(f) => Some(f.join(".pyroxene").join("dictionary.txt")),
        None => own.map(Path::to_path_buf),
    }
}

/// The words in a dictionary file: one per line, ignoring blank lines and `#` comments. A missing
/// file has none.
pub fn read_words(path: &Path) -> Vec<String> {
    let text = std::fs::read_to_string(path).unwrap_or_default();
    text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')).map(String::from).collect()
}

/// The dictionary file's text with `word` added at the end, or None if it's there already (in any
/// case). A new file starts with a line saying what it is.
pub fn with_word(file: Option<&str>, word: &str) -> Option<String> {
    let text = file.unwrap_or("# Words the spell checker accepts in this folder, one per line.\n");
    if text.lines().map(str::trim).any(|l| l.eq_ignore_ascii_case(word)) {
        return None;
    }
    let mut out = text.to_string();
    if !out.is_empty() && !out.ends_with('\n') {
        out.push('\n');
    }
    out.push_str(word);
    out.push('\n');
    Some(out)
}

/// What Harper is set up with: the dialect's code, the extra words, and the rules.
#[derive(Clone, PartialEq)]
struct Setup {
    code: String,
    words: Vec<String>,
    grammar: bool,
    rules_off: Vec<String>,
}

impl Setup {
    fn checker(&self) -> Checker {
        Checker::new(&self.code, &self.words, self.grammar, &self.rules_off)
    }
}

enum Request {
    /// Set up Harper again, for another dialect, word list or choice of rules.
    Setup(Setup),
    Check { doc: u64, key: u64, text: String, language: Language },
}

/// A finished check: the document, the key of the text it checked, and what it found.
pub struct Checked {
    pub doc: u64,
    pub key: u64,
    pub findings: Vec<Finding>,
}

/// The editor's spell checker: the checking thread and what it's set up with.
pub struct Speller {
    /// The language code (one of `DIALECTS`).
    pub lang: String,
    /// The extra words, and the file they came from.
    words: Vec<String>,
    words_file: Option<PathBuf>,
    grammar: bool,
    rules_off: Vec<String>,
    /// Findings to leave alone until Pyroxene closes: (rule, text in lower case).
    ignored: HashSet<(String, String)>,
    /// Changes whenever the dialect or the words do, so older results are never shown.
    generation: u64,
    thread: Option<(Sender<Request>, Receiver<Checked>)>,
}

impl Speller {
    pub fn new(code: &str) -> Self {
        Speller {
            lang: known_code(code).to_string(),
            words: Vec::new(),
            words_file: None,
            grammar: true,
            rules_off: default_rules_off(),
            ignored: HashSet::new(),
            generation: 0,
            thread: None,
        }
    }

    /// The dialect codes to choose from.
    pub fn languages(&self) -> Vec<String> {
        DIALECTS.iter().map(|c| c.to_string()).collect()
    }

    pub fn set_language(&mut self, code: &str) {
        let code = known_code(code);
        if self.lang != code {
            self.lang = code.to_string();
            self.setup();
        }
    }

    /// Mixed into the hash of a checked text, so a result is used only with the dialect and words
    /// it was checked with, and with the same parts of the file checked.
    pub fn key_extra(&self, language: Language) -> String {
        format!("{}#{}#{language:?}", self.lang, self.generation)
    }

    /// Uses the words in `file` (None: no extra words), reading it again only when it's another
    /// file than last time.
    pub fn use_words_file(&mut self, file: Option<PathBuf>) {
        if self.words_file != file {
            self.words = file.as_deref().map(read_words).unwrap_or_default();
            self.words_file = file;
            self.setup();
        }
    }

    /// Which rules run: grammar as a whole, and the rules turned off one by one.
    pub fn set_rules(&mut self, grammar: bool, rules_off: &[String]) {
        if self.grammar != grammar || self.rules_off != rules_off {
            self.grammar = grammar;
            self.rules_off = rules_off.to_vec();
            self.setup();
        }
    }

    /// Accepts `word` from now on. The caller saves it to the words file.
    pub fn add_word(&mut self, word: &str) {
        if !self.words.iter().any(|w| w.eq_ignore_ascii_case(word)) {
            self.words.push(word.to_string());
            self.setup();
        }
    }

    /// Leaves this rule's findings on this text alone until Pyroxene closes: for spelling, the word
    /// wherever it's written; for grammar, the same words again.
    pub fn ignore(&mut self, rule: &str, text: &str) {
        self.ignored.insert((rule.to_string(), text.to_lowercase()));
    }

    /// Whether a finding should be shown (it hasn't been ignored).
    pub fn shows(&self, f: &Finding) -> bool {
        !self.ignored.contains(&(f.rule.clone(), f.text.to_lowercase()))
    }

    /// Checks `text` on the checker thread, starting it first if needed. `repaint` is called when a
    /// result is ready, so the window draws it without waiting for input.
    pub fn request(&mut self, doc: u64, key: u64, text: String, language: Language, repaint: impl Fn() + Send + 'static) {
        if self.thread.is_none() {
            self.thread = Some(spawn(self.current(), repaint));
        }
        let send = self.thread.as_ref().map(|(tx, _)| tx.send(Request::Check { doc, key, text, language }));
        if matches!(send, Some(Err(_))) {
            self.thread = None; // the thread is gone; the next request starts a new one
        }
    }

    /// The newest finished check, if one has arrived since the last call.
    pub fn poll(&mut self) -> Option<Checked> {
        self.thread.as_ref().and_then(|(_, rx)| rx.try_iter().last())
    }

    fn current(&self) -> Setup {
        Setup { code: self.lang.clone(), words: self.words.clone(), grammar: self.grammar, rules_off: self.rules_off.clone() }
    }

    fn setup(&mut self) {
        self.generation += 1;
        if let Some((tx, _)) = &self.thread {
            let _ = tx.send(Request::Setup(self.current()));
        }
    }
}

/// The checker thread. It loads Harper and checks a sentence first, so the first real check isn't
/// the slow one. When several requests are waiting it applies every setup but checks only the
/// newest text, like the Typst preview's thread (`publish/live.rs`).
fn spawn(setup: Setup, repaint: impl Fn() + Send + 'static) -> (Sender<Request>, Receiver<Checked>) {
    let (to_thread, requests) = channel::<Request>();
    let (results, from_thread) = channel::<Checked>();
    std::thread::spawn(move || {
        let mut checker = setup.checker();
        checker.check("Pyroxene checks this sentence first, so the first real check is quick.");
        while let Ok(first) = requests.recv() {
            let mut job = None;
            for r in std::iter::once(first).chain(requests.try_iter()) {
                match r {
                    Request::Setup(setup) => checker = setup.checker(),
                    Request::Check { doc, key, text, language } => job = Some((doc, key, text, language)),
                }
            }
            if let Some((doc, key, text, language)) = job {
                let findings = checker.check_file(&text, language);
                if results.send(Checked { doc, key, findings }).is_err() {
                    break;
                }
                repaint();
            }
        }
    });
    (to_thread, from_thread)
}

/// Converts character ranges into byte ranges of `text`, in one pass, keeping what comes with
/// each. The ranges must be sorted by their start.
pub fn chars_to_bytes<T>(text: &str, ranges: impl Iterator<Item = (Range<usize>, T)>) -> Vec<(Range<usize>, T)> {
    let mut out = Vec::new();
    let mut at = text.char_indices().map(|(b, _)| b).chain(std::iter::once(text.len())).enumerate().peekable();
    let mut byte_at = |ch: usize| {
        while let Some(&(i, b)) = at.peek() {
            if i == ch {
                return Some(b);
            }
            at.next();
        }
        None
    };
    for (r, with) in ranges {
        if let (Some(a), Some(b)) = (byte_at(r.start), byte_at(r.end)) {
            if b > a {
                out.push((a..b, with));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(found: &[Finding]) -> Vec<&str> {
        found.iter().map(|f| f.text.as_str()).collect()
    }

    /// A checker with only the spelling rule on, as the Windows checker was.
    fn spelling(code: &str, words: &[String]) -> Checker {
        Checker::new(code, words, false, &[])
    }

    /// A checker with Harper's rules and Pyroxene's defaults (title case off).
    fn grammar() -> Checker {
        Checker::new("en-US", &[], true, &default_rules_off())
    }

    /// The findings in a file, each checked to be where it says.
    fn in_file(text: &str, language: Language) -> Vec<String> {
        let chars: Vec<char> = text.chars().collect();
        let found = grammar().check_file(text, language);
        assert!(found.windows(2).all(|w| w[0].chars.end <= w[1].chars.start), "in order: {found:?}");
        found.into_iter().map(|f| {
            assert_eq!(chars[f.chars.clone()].iter().collect::<String>(), f.text);
            f.text
        }).collect()
    }

    /// A template for new notes is checked like the note it makes: not its tags, nor either front matter.
    #[test]
    fn a_templates_names_are_not_spelling_mistakes() {
        let own = include_str!("note_templates/new.md.j2");
        assert_eq!(in_file(own, Language::Template), [""; 0]);
        let text = "---\npyroxene:\n  name: Obsrvation\n---\n---\nstat: {{ sttus | yaml }}\n---\n# Vist to {{ asst }}\n\nWe saw {{ thng }} in teh oven{% if nte %}, and the café wrks{% endif %}.\n";
        assert_eq!(in_file(text, Language::Template), ["Vist", "teh", "wrks"]);
    }

    /// Harper takes a letter and the full stop after it for one word, unless the text ends there.
    #[test]
    fn a_letter_before_a_full_stop_is_not_a_spelling_mistake() {
        for text in [
            "The oven ran at 190 °C. Then it stopped.", "It ran at 374 °F.\n\nThen it stopped.", "It weighs 5 g. Then it stopped.", "We solved for x. Then we stopped.",
            "It took 5 N.m. Then it stopped.", "It was signed by J. Smith.", "It was signed by J.R. Smith and É. Smith.",
        ] {
            assert_eq!(in_file(text, Language::Markdown), [""; 0], "{text}");
        }
        assert_eq!(in_file("Use a unit, e.q. a gram, at 5 °C. Then stpo.", Language::Markdown), ["e.q.", "stpo"]);
    }

    /// Code has names in it, not words, so only its comments are checked, without the rules that don't
    /// suit them. A name in a comment is left alone too.
    #[test]
    fn code_files_have_only_their_comments_checked() {
        let py = "# é thsi is `is_raedy`, see mian.py --  and getNmae\nnmae = 'wrnog'  # anothr one\ndef f():\n    \"\"\"A docstrng.\"\"\"\n";
        assert_eq!(in_file(py, Language::Python), ["thsi", "anothr", "docstrng"]);
        assert_eq!(in_file("# thsi\nnmae = \"wrnog\"\n", Language::Toml), ["thsi"]);
        assert_eq!(in_file("# thsi\nnmae: wrnog\n", Language::Yaml), ["thsi"]);
        assert!(in_file(py, Language::Markdown).len() > 5, "all of a note is checked");
    }

    /// A repeated word over two comment lines has a `#` in between, which its fix would delete.
    #[test]
    fn a_finding_across_comment_lines_is_left_out() {
        assert_eq!(in_file("# We fixed the the pump today.\n", Language::Python), ["the the"]);
        assert!(in_file("# We fixed the\n# the pump today.\n", Language::Python).is_empty());
    }

    /// A Typst file is a document, so its text is checked, inside code as well.
    #[test]
    fn typst_files_have_their_text_and_comments_checked() {
        let typ = "// a cmment\n#let nmae = \"wrnog\"\n= The hedaing\nThe pump -- see @fgi -- costs #nmae today... It is `wrnog`.\n\n#figure(rect(), caption: [A captoin])\n";
        assert_eq!(in_file(typ, Language::Typst), ["cmment", "hedaing", "captoin"]);
    }

    #[test]
    fn finds_misspellings_with_suggestions() {
        let mut c = spelling("en-US", &[]);
        let text = "This sentance has a misspeling.";
        let found = c.check(text);
        assert_eq!(words(&found), ["sentance", "misspeling"]);
        assert!(found[0].suggestions.iter().any(|s| s == "sentence"), "{:?}", found[0].suggestions);
        let chars: Vec<char> = text.chars().collect();
        assert_eq!(chars[found[1].chars.clone()].iter().collect::<String>(), "misspeling");
    }

    #[test]
    fn skips_what_isnt_prose() {
        let mut c = spelling("en-US", &[]);
        let note = "---\ntitle: Batch reprot\n---\n\n\
            `inlinecodez` [link](https://example.com/pathz) <span class=\"clsss\">fine</span>\n\
            Bare https://example.com/patthz and :smiley_facez: and [[Wiki Linkz]] and OP001192.\n\n\
            ```\nfn mispeled_code() {}\n```\n";
        assert_eq!(words(&c.check(note)), Vec::<&str>::new());
    }

    #[test]
    fn positions_are_characters_after_an_emoji() {
        let mut c = spelling("en-US", &[]);
        let text = "Emoji 😀 then a wrng word.";
        let found = c.check(text);
        assert_eq!(words(&found), ["wrng"]);
        let bytes = chars_to_bytes(text, found.iter().map(|f| (f.chars.clone(), f.kind)));
        assert_eq!(&text[bytes[0].0.clone()], "wrng");
        assert_eq!(bytes[0].1, Kind::Spelling);
    }

    #[test]
    fn added_words_are_accepted_in_any_case() {
        let text = "Ecoat and ecoat and ECOAT.";
        assert_eq!(spelling("en-US", &[]).check(text).len(), 3);
        assert!(spelling("en-US", &["Ecoat".into()]).check(text).is_empty());
    }

    #[test]
    fn dialects() {
        let text = "The colour of the color.";
        assert_eq!(words(&spelling("en-US", &[]).check(text)), ["colour"]);
        assert_eq!(words(&spelling("en-GB", &[]).check(text)), ["color"]);
        // an older setting from the Windows checker falls back to American English
        assert_eq!(known_code("de-DE"), "en-US");
        assert_eq!(known_code("en-AU"), "en-AU");
    }

    #[test]
    fn finds_grammar_with_its_rule_and_fixes() {
        let text = "Their is a plan, and this this is fine.";
        let found = grammar().check(text);
        assert_eq!(words(&found), ["Their", "this this"]);
        assert!(found.iter().all(|f| f.kind == Kind::Grammar && !f.message.is_empty()));
        assert!(found[0].suggestions.iter().any(|s| s == "There"), "{:?}", found[0].suggestions);
        assert_eq!(found[1].rule, "RepeatedWords");
        assert_eq!(found[1].suggestions, ["this"]);
    }

    #[test]
    fn one_finding_where_rules_overlap() {
        // `alot` is a misspelling, and two grammar rules say "a lot"
        let found = grammar().check("I did alot of work.");
        assert_eq!(words(&found), ["alot"]);
        assert!(found[0].suggestions.iter().any(|s| s == "a lot"), "{:?}", found[0].suggestions);
    }

    #[test]
    fn turning_rules_off() {
        let text = "# Weekly report on the water tank\n\nThis this is it.\n";
        // title case in headings is off unless asked for
        assert_eq!(words(&grammar().check(text)), ["This this"]);
        let all = Checker::new("en-US", &[], true, &[]).check(text);
        assert!(all.iter().any(|f| f.rule == "UseTitleCase"));
        // a rule turned off, and grammar as a whole
        assert!(Checker::new("en-US", &[], true, &["RepeatedWords".into(), "UseTitleCase".into()]).check(text).is_empty());
        assert!(Checker::new("en-US", &[], false, &[]).check(text).is_empty());
    }

    #[test]
    fn callout_markers_arent_sentences() {
        let text = "> [!warning] Hot surface\n> The cure oven runs hot.\n\n> > [!note]-\n> > Nested.\n";
        assert_eq!(words(&grammar().check(text)), Vec::<&str>::new());
        let m = mask(text);
        assert!(!m.contains("[!warning]") && m.contains("Hot surface") && !m.contains("[!note]-"));
        assert_eq!(m.chars().count(), text.chars().count());
    }

    #[test]
    fn rule_names_for_people() {
        assert_eq!(rule_name("UseTitleCase"), "Use title case");
        assert_eq!(rule_name("SpellCheck"), "Spell check");
    }

    /// What's hidden from Harper looks like spaces to it, and its fix for too many spaces would delete it.
    #[test]
    fn a_wikilink_is_not_too_many_spaces() {
        let mut c = Checker::new("en-US", &[], true, &[]);
        assert_eq!(c.check("The [[Cure Oven]] drifted, see [[Costs|the costs]] and :tada: again.\n"), []);
        let found = c.check("The  oven in [[Cure Oven]] drifted.\n");
        assert_eq!(found.iter().map(|f| (f.rule.as_str(), f.chars.clone())).collect::<Vec<_>>(), [("Spaces", 3..5)]);
    }

    #[test]
    fn mask_keeps_positions() {
        let text = "A :tada: and [[Note Nmae]] and 10:30 😀 [x](y)\nnext";
        let m = mask(text);
        assert_eq!(m.chars().count(), text.chars().count());
        assert!(!m.contains("tada") && !m.contains("Nmae"));
        assert!(m.contains("10:30") && m.contains("[x](y)") && m.ends_with("\nnext"));
        // an unclosed wikilink is left alone
        assert_eq!(mask("[[open"), "[[open");
    }

    #[test]
    fn dictionary_file_text() {
        let new = with_word(None, "Ecoat").unwrap();
        assert!(new.starts_with('#') && new.ends_with("Ecoat\n"));
        assert_eq!(with_word(Some(&new), "ECOAT"), None, "already there, in another case");
        assert_eq!(with_word(Some("one"), "two").unwrap(), "one\ntwo\n");
        let dir = std::env::temp_dir().join(format!("pyroxene-words-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("dictionary.txt");
        std::fs::write(&file, "# comment\n\nEcoat\n  OSHA  \n").unwrap();
        let read = read_words(&file);
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(read, ["Ecoat", "OSHA"]);
        assert_eq!(read_words(&dir.join("missing.txt")), Vec::<String>::new());
    }

    #[test]
    fn words_file_is_in_the_open_folder() {
        let own = Path::new("/data/Pyroxene/dictionary.txt");
        assert_eq!(words_file(Some(Path::new("/notes")), Some(own)), Some(PathBuf::from("/notes/.pyroxene/dictionary.txt")));
        assert_eq!(words_file(None, Some(own)), Some(own.to_path_buf()));
        assert_eq!(words_file(None, None), None);
    }

    /// The thread checks the newest text and sends it back with the key it was given.
    #[test]
    fn checks_on_its_own_thread() {
        let mut s = Speller::new("en-US");
        s.request(7, 42, "A wrng word.".into(), Language::Markdown, || {});
        let start = std::time::Instant::now();
        let got = loop {
            if let Some(c) = s.poll() {
                break c;
            }
            assert!(start.elapsed().as_secs() < 60, "no result from the checker thread");
            std::thread::sleep(std::time::Duration::from_millis(20));
        };
        assert_eq!((got.doc, got.key), (7, 42));
        assert_eq!(words(&got.findings), ["wrng"]);
        assert!(s.shows(&got.findings[0]));
        s.ignore(SPELLING, "WRNG");
        assert!(!s.shows(&got.findings[0]));
    }
}
