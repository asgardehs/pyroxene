//! Obsidian-style callouts: a quote whose first line is `[!kind]`, optionally followed by a
//! fold marker (`+` open, `-` collapsed) and a title.
//!
//! ```markdown
//! > [!warning] Hot surface
//! > The cure oven runs at 200 °C.
//! ```
//!
//! This is the one place the first line is read, so the preview, the HTML export and the
//! planned Typst writer all agree on what is a callout. pulldown-cmark's own GFM alerts stay
//! off (see FEATURES.md §1): they only know five types, and no titles or fold markers.

/// The callout types `md2typ.py` handles. Anything else is shown as a `Note`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Note,
    Info,
    Tip,
    Success,
    Caution,
    Warning,
    Danger,
}

impl Kind {
    pub const ALL: [Kind; 7] = [Kind::Note, Kind::Info, Kind::Tip, Kind::Success, Kind::Caution, Kind::Warning, Kind::Danger];

    /// The lowercase name used in Markdown, HTML and Typst (`warning`).
    pub fn name(self) -> &'static str {
        match self {
            Kind::Note => "note",
            Kind::Info => "info",
            Kind::Tip => "tip",
            Kind::Success => "success",
            Kind::Caution => "caution",
            Kind::Warning => "warning",
            Kind::Danger => "danger",
        }
    }

    /// The title shown when the callout doesn't have one (`Warning`).
    pub fn label(self) -> &'static str {
        match self {
            Kind::Note => "Note",
            Kind::Info => "Info",
            Kind::Tip => "Tip",
            Kind::Success => "Success",
            Kind::Caution => "Caution",
            Kind::Warning => "Warning",
            Kind::Danger => "Danger",
        }
    }

    /// Unknown types fall back to `Note`, as in `md2typ.py`.
    fn from_name(name: &str) -> Kind {
        let name = name.to_lowercase();
        Kind::ALL.into_iter().find(|k| k.name() == name).unwrap_or(Kind::Note)
    }
}

/// Whether the callout can be folded, and how it starts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fold {
    /// `+`: foldable, starts open
    Open,
    /// `-`: foldable, starts collapsed
    Closed,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Callout {
    pub kind: Kind,
    /// The text after the marker, trimmed. Empty when there's no title.
    pub title: String,
    pub fold: Option<Fold>,
    /// How many bytes of the line the `[!kind]` marker and fold sign take up, so callers can
    /// drop them and keep the rest of the line as the title.
    pub marker_len: usize,
}

/// The callout a quote starts with, if any. `quote` is where the quote starts in `md`, and `para`
/// where its first paragraph starts. The marker has to be on the first line of the quote, as in
/// `md2typ.py`, so a quote that opens with an empty `>` line is a plain quote.
pub fn at_quote_start(md: &str, quote: usize, para: usize) -> Option<Callout> {
    if md[quote..para].contains("\n") {
        return None;
    }
    callout_header(&md[para..])
}

/// Reads a callout header from the first line of a quote, with the `>` already removed.
/// Same rule as `md2typ.py`: `^\[!(\w+)\]([+-]?)\s*(.*)`.
pub fn callout_header(line: &str) -> Option<Callout> {
    let line = line.lines().next().unwrap_or("");
    let rest = line.strip_prefix("[!")?;
    let name_len: usize = rest.chars().take_while(|c| c.is_alphanumeric() || *c == '_').map(char::len_utf8).sum();
    if name_len == 0 {
        return None;
    }
    let (name, rest) = rest.split_at(name_len);
    let rest = rest.strip_prefix(']')?;
    let (fold, rest) = match rest.chars().next() {
        Some('+') => (Some(Fold::Open), &rest[1..]),
        Some('-') => (Some(Fold::Closed), &rest[1..]),
        _ => (None, rest),
    };
    Some(Callout {
        kind: Kind::from_name(name),
        title: rest.trim().to_string(),
        fold,
        marker_len: line.len() - rest.len(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_type_in_upper_and_lower_case() {
        for k in Kind::ALL {
            for name in [k.name().to_string(), k.name().to_uppercase(), k.label().to_string()] {
                let c = callout_header(&format!("[!{name}]")).unwrap_or_else(|| panic!("{name}"));
                assert_eq!(c.kind, k, "{name}");
                assert_eq!(c.title, "");
                assert_eq!(c.fold, None);
            }
        }
    }

    #[test]
    fn title_and_fold_markers() {
        let c = callout_header("[!warning] Hot surface").unwrap();
        assert_eq!((c.kind, c.title.as_str(), c.fold), (Kind::Warning, "Hot surface", None));
        assert_eq!(c.marker_len, "[!warning]".len());

        let c = callout_header("[!tip]-").unwrap();
        assert_eq!((c.kind, c.title.as_str(), c.fold), (Kind::Tip, "", Some(Fold::Closed)));
        assert_eq!(c.marker_len, "[!tip]-".len());

        let c = callout_header("[!danger]+   Mind the gap  ").unwrap();
        assert_eq!((c.kind, c.title.as_str(), c.fold), (Kind::Danger, "Mind the gap", Some(Fold::Open)));

        // a title with no space after the marker, as the regular expression allows
        assert_eq!(callout_header("[!note]Heads up").unwrap().title, "Heads up");
        // only the first line counts
        assert_eq!(callout_header("[!info] One\nTwo").unwrap().title, "One");
    }

    #[test]
    fn unknown_types_become_notes() {
        let c = callout_header("[!question] Why?").unwrap();
        assert_eq!((c.kind, c.title.as_str()), (Kind::Note, "Why?"));
        assert_eq!(callout_header("[!my_type]").unwrap().kind, Kind::Note);
    }

    #[test]
    fn plain_quotes_are_not_callouts() {
        for line in ["", "Just a quote", "[!] empty", "[note]", "[!note", "[! note]", " [!note]", r"\[!note]", "[!no te]"] {
            assert_eq!(callout_header(line), None, "{line:?}");
        }
    }
}
