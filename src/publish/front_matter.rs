//! Front matter (FEATURES.md 2c): read as YAML, and turned into Typst values for the template's
//! entry function, so any field can be filled in without Pyroxene knowing what it means.
//!
//! How a value becomes Typst (decided 2026-11-30):
//! - text stays a string. Only a field whose default is a content block (`[…]`) gets it as Markdown,
//!   converted to Typst content: a field that defaults to `none` may be used as text, as an
//!   `author` is (`set document(author: …)` refuses content).
//! - a number is passed as text exactly as written, unless the field's default is a number:
//!   Typst prints the number `1.0` as "1", which is wrong for a version.
//! - `true` and `false` are booleans, and an empty value is `none`.
//! - lists become arrays, and maps become dictionaries, in the order written. Inside them, numbers
//!   are text as written, since there's no default to follow.

use yaml_rust2::parser::Parser;
use yaml_rust2::{Event, Yaml, YamlLoader};

use super::writer::{self, TypstOptions};
use crate::preview;
use std::collections::HashMap;

/// Lists and maps inside each other, at most. The reader calls itself for each one, so thousands of
/// them would use up the stack and end the program.
const DEEPEST: usize = 64;
/// Values in one note's front matter, at most, with what aliases (`*name`) repeat counted each time:
/// the reader copies it, so aliases of aliases could fill the memory from a few lines.
const MOST_VALUES: usize = 100_000;

/// What a field's default says about the values it takes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    /// A content block, such as `[Draft]`: text is Markdown.
    Content,
    /// A number: a number stays a number.
    Number,
    /// Anything else, or no default known.
    Other,
}

/// A note's front matter, as (key, value) pairs in the order written. A note without front matter
/// has none. Front matter that isn't YAML, or isn't `key: value` pairs, is an error.
pub fn read(md: &str) -> Result<Vec<(String, Yaml)>, String> {
    let md = md.strip_prefix('\u{feff}').unwrap_or(md);
    let body = preview::strip_front_matter(md);
    if body.len() == md.len() {
        return Ok(Vec::new());
    }
    // between the opening line and the closing `---`
    let block = &md[..md.len() - body.len()];
    let inner = block.split_once('\n').map_or("", |(_, rest)| rest);
    let inner = inner.trim_end().strip_suffix("---").unwrap_or(inner);
    check_size(inner)?;
    let docs = YamlLoader::load_from_str(inner).map_err(|e| format!("The front matter isn't valid YAML: {e}"))?;
    match docs.into_iter().next() {
        None | Some(Yaml::Null) => Ok(Vec::new()),
        Some(Yaml::Hash(h)) => Ok(h.into_iter().filter_map(|(k, v)| scalar_text(&k).map(|k| (k, v))).collect()),
        Some(_) => Err("The front matter has to be key: value lines.".into()),
    }
}

/// Refuses front matter the reader couldn't take in safely. This looks at the YAML piece by piece,
/// without calling itself. A mistake in the YAML is left for the reader to report.
fn check_size(yaml: &str) -> Result<(), String> {
    let mut parser = Parser::new_from_str(yaml);
    // the lists and maps that are open: their anchor, and how many values came before them
    let mut open: Vec<(usize, usize)> = Vec::new();
    let mut sizes: HashMap<usize, usize> = HashMap::new();
    let mut values = 0_usize;
    while let Ok((event, _)) = parser.next_token() {
        match event {
            Event::StreamEnd => break,
            Event::Scalar(_, _, anchor, _) => {
                values += 1;
                sizes.insert(anchor, 1);
            }
            Event::Alias(anchor) => values += sizes.get(&anchor).copied().unwrap_or(1),
            Event::SequenceStart(anchor, _) | Event::MappingStart(anchor, _) => {
                open.push((anchor, values));
                values += 1;
            }
            Event::SequenceEnd | Event::MappingEnd => {
                if let Some((anchor, before)) = open.pop() {
                    sizes.insert(anchor, values - before);
                }
            }
            _ => {}
        }
        if open.len() > DEEPEST {
            return Err("The front matter has too many lists inside each other.".into());
        }
        if values > MOST_VALUES {
            return Err("The front matter is too long.".into());
        }
    }
    Ok(())
}

/// A single value as text: what Pyroxene's own keys, such as `template`, need. Numbers as written.
pub fn scalar_text(v: &Yaml) -> Option<String> {
    match v {
        Yaml::String(s) | Yaml::Real(s) => Some(s.clone()),
        Yaml::Integer(i) => Some(i.to_string()),
        Yaml::Boolean(b) => Some(b.to_string()),
        _ => None,
    }
}

/// A front matter value as Typst, for a field whose default is of this kind.
pub fn to_typst(v: &Yaml, kind: Kind) -> String {
    match v {
        Yaml::String(s) if kind == Kind::Content => format!("[{}]", writer::to_typst(s, &TypstOptions::default()).trim()),
        Yaml::Real(s) if kind == Kind::Number => s.clone(),
        Yaml::Integer(i) if kind == Kind::Number => i.to_string(),
        Yaml::String(s) | Yaml::Real(s) => writer::str_lit(s),
        Yaml::Integer(i) => writer::str_lit(&i.to_string()),
        Yaml::Boolean(b) => b.to_string(),
        Yaml::Array(items) => match items.len() {
            0 => "()".into(),
            // `(x)` is just `x` in Typst: one item needs the comma
            1 => format!("({},)", to_typst(&items[0], Kind::Other)),
            _ => format!("({})", items.iter().map(|i| to_typst(i, Kind::Other)).collect::<Vec<_>>().join(", ")),
        },
        Yaml::Hash(h) if h.is_empty() => "(:)".into(),
        Yaml::Hash(h) => {
            let pairs: Vec<String> =
                h.iter().filter_map(|(k, v)| scalar_text(k).map(|k| format!("{}: {}", writer::str_lit(&k), to_typst(v, Kind::Other)))).collect();
            format!("({})", pairs.join(", "))
        }
        Yaml::Null | Yaml::Alias(_) | Yaml::BadValue => "none".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn typst_of(md: &str, kind: Kind) -> Vec<(String, String)> {
        read(md).unwrap().iter().map(|(k, v)| (k.clone(), to_typst(v, kind))).collect()
    }

    #[test]
    fn values_become_typst_in_the_order_written() {
        let md = "---\ntitle: \"A: note\"\nversion: 1.0\ncount: 3\ntoc: false\nempty:\n\
                  tags: [one, 2]\nsolo: [x]\nmeta:\n  Status: Working draft\n  Prepared for: Ops\n\
                  authors:\n  - name: Ann\n    email: a@x.org\n# a comment\n---\n# Body\n";
        let got = typst_of(md, Kind::Other);
        let want = [
            ("title", "\"A: note\""),
            ("version", "\"1.0\""),
            ("count", "\"3\""),
            ("toc", "false"),
            ("empty", "none"),
            ("tags", "(\"one\", \"2\")"),
            ("solo", "(\"x\",)"),
            ("meta", "(\"Status\": \"Working draft\", \"Prepared for\": \"Ops\")"),
            ("authors", "((\"name\": \"Ann\", \"email\": \"a@x.org\"),)"),
        ];
        assert_eq!(got, want.map(|(k, v)| (k.to_string(), v.to_string())));
    }

    #[test]
    fn a_number_default_keeps_numbers_and_a_content_default_takes_markdown() {
        assert_eq!(typst_of("---\nv: 1.0\nn: 3\n---\n", Kind::Number), [("v".into(), "1.0".into()), ("n".into(), "3".into())]);
        let content = typst_of("---\nsub: Heat *pump* notes\n---\n", Kind::Content);
        assert_eq!(content[0].1, "[Heat #emph[pump] notes]");
    }

    #[test]
    fn front_matter_that_isnt_yaml_is_an_error() {
        assert!(read("# No front matter\n").unwrap().is_empty());
        assert!(read("---\n---\nText\n").unwrap().is_empty());
        assert!(read("---\ntitle: [unclosed\n---\n").unwrap_err().contains("isn't valid YAML"));
        assert!(read("---\n- just\n- a list\n---\n").unwrap_err().contains("key: value"));
        // a BOM and Windows line endings are fine
        assert_eq!(read("\u{feff}---\r\ntemplate: dagr\r\n---\r\n").unwrap().len(), 1);
    }

    #[test]
    fn pyroxenes_own_keys_read_as_text() {
        let fm = read("---\ntemplate: my-report\nversion: 0.4\n---\n").unwrap();
        assert_eq!(fm.iter().map(|(_, v)| scalar_text(v)).collect::<Vec<_>>(), [Some("my-report".into()), Some("0.4".into())]);
    }

    /// Either of these would end the program: the first by using up the stack, the second the memory.
    #[test]
    fn front_matter_too_big_to_read_is_an_error() {
        let deep = read(&format!("---\na:\n  {}x\n---\n", "- ".repeat(100_000)));
        assert!(deep.unwrap_err().contains("inside each other"));
        assert!(read(&format!("---\na: {}{}\n---\n", "[".repeat(100_000), "]".repeat(100_000))).is_err());
        let mut aliases = "l0: &l0 [x, x, x, x, x, x, x, x, x, x]\n".to_string();
        for n in 1..12 {
            let one = format!("*l{}", n - 1);
            aliases.push_str(&format!("l{n}: &l{n} [{}]\n", vec![one; 10].join(", ")));
        }
        assert!(read(&format!("---\n{aliases}---\n")).unwrap_err().contains("too long"));
        // what people do write
        let fine = read("---\nowner: &me Adam\nreviewer: *me\na: [[[[[[[[x]]]]]]]]\n---\n").unwrap();
        assert_eq!(scalar_text(&fine[1].1).as_deref(), Some("Adam"));
    }
}
