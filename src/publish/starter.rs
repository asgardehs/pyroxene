//! New Document from Typst Template (FEATURES.md §2b): a note whose front matter lists the template's
//! fields. With an example, the example's values are filled in and every other field is a comment
//! showing its default. Without one, the defaults are filled in, because they're the template's own
//! placeholders ("Document Title").
//!
//! Front matter carries text, numbers, `true`/`false`, lists and maps (FEATURES.md §2c). A field
//! whose value is anything else, such as `none`, a length or a function, is still listed, as a YAML
//! comment showing its Typst value, so it can be seen. Nothing in the template runs: it's read with
//! `typst-syntax`.
//!
//! The export reads the entry function's defaults here too, to know which fields take numbers and
//! which take content (`field_kinds`).

use typst_syntax::ast::{self, AstNode, Expr, Param};
use typst_syntax::SyntaxNode;

use super::export::Template;
use super::front_matter::Kind;

/// A value front matter can carry, or `Typst` for one it can't.
#[derive(Clone, Debug, PartialEq)]
enum Value {
    Text(String),
    Bool(bool),
    /// As written, such as `1.0`.
    Number(String),
    List(Vec<Value>),
    Map(Vec<(String, Value)>),
    Typst,
}

/// A named argument or parameter: its value, its Typst source on one line, and what kind of
/// values it takes (which only means something for a default).
#[derive(Clone, Debug, PartialEq)]
struct Arg {
    name: String,
    value: Value,
    src: String,
    kind: Kind,
}

/// Typst source on one line, for a comment.
fn one_line(node: &SyntaxNode) -> String {
    node.full_text().split_whitespace().collect::<Vec<_>>().join(" ")
}

fn value(e: Expr) -> Value {
    let carried = |v: &Value| *v != Value::Typst;
    match e {
        Expr::Str(s) if !s.get().contains('\n') => Value::Text(s.get().to_string()),
        Expr::Bool(b) => Value::Bool(b.get()),
        Expr::Int(_) | Expr::Float(_) => Value::Number(one_line(e.to_untyped())),
        // `[Plain words]` is text too
        Expr::ContentBlock(c) if c.body().exprs().all(|x| matches!(x, Expr::Text(_) | Expr::Space(_))) => {
            Value::Text(one_line(c.body().to_untyped()))
        }
        Expr::Array(a) => {
            let items: Option<Vec<Value>> = a
                .items()
                .map(|i| match i {
                    ast::ArrayItem::Pos(x) => Some(value(x)).filter(carried),
                    ast::ArrayItem::Spread(_) => None,
                })
                .collect();
            items.map_or(Value::Typst, Value::List)
        }
        Expr::Dict(d) => {
            let pairs: Option<Vec<(String, Value)>> = d
                .items()
                .map(|i| match i {
                    ast::DictItem::Named(n) => Some((n.name().as_str().to_string(), value(n.expr()))).filter(|(_, v)| carried(v)),
                    ast::DictItem::Keyed(k) => match k.key() {
                        Expr::Str(s) => Some((s.get().to_string(), value(k.expr()))).filter(|(_, v)| carried(v)),
                        _ => None,
                    },
                    ast::DictItem::Spread(_) => None,
                })
                .collect();
            pairs.map_or(Value::Typst, Value::Map)
        }
        _ => Value::Typst,
    }
}

fn kind(e: Expr) -> Kind {
    match e {
        Expr::ContentBlock(_) => Kind::Content,
        Expr::Int(_) | Expr::Float(_) => Kind::Number,
        _ => Kind::Other,
    }
}

fn arg(name: &str, e: Expr) -> Arg {
    Arg { name: name.to_string(), value: value(e), src: one_line(e.to_untyped()), kind: kind(e) }
}

/// The named parameters of the function `name` defined at the top of a Typst file, with their defaults.
fn defaults(src: &str, name: &str) -> Vec<Arg> {
    let root = typst_syntax::parse(src);
    let Some(markup) = root.cast::<ast::Markup>() else { return Vec::new() };
    for expr in markup.exprs() {
        let Expr::LetBinding(binding) = expr else { continue };
        let ast::LetBindingKind::Closure(n) = binding.kind() else { continue };
        let Some(Expr::Closure(closure)) = binding.init() else { continue };
        if n.as_str() == name {
            return closure
                .params()
                .children()
                .filter_map(|p| match p {
                    Param::Named(n) => Some(arg(n.name().as_str(), n.expr())),
                    _ => None,
                })
                .collect();
        }
    }
    Vec::new()
}

/// What kind of value each of the entry function's fields takes, from its default. Empty when the
/// template's file can't be read, as for a package, whose file is in Typst's cache.
pub fn field_kinds(tpl: &Template) -> Vec<(String, Kind)> {
    let src = tpl.read(&tpl.file).unwrap_or_default();
    defaults(&src, &tpl.entry).into_iter().map(|a| (a.name, a.kind)).collect()
}

/// The named arguments a document gives `name`, when its first rule for the whole document is
/// `#show: name.with(..)` (or `#show: name`, which gives none). None if it starts some other way.
fn example_args(src: &str, name: &str) -> Option<Vec<Arg>> {
    fn first_rule(node: &SyntaxNode) -> Option<ast::ShowRule<'_>> {
        if let Some(rule) = node.cast::<ast::ShowRule>() {
            if rule.selector().is_none() {
                return Some(rule);
            }
        }
        node.children().find_map(first_rule)
    }
    let root = typst_syntax::parse(src);
    match first_rule(&root)?.transform() {
        Expr::Ident(id) if id.as_str() == name => Some(Vec::new()),
        Expr::FuncCall(call) => match call.callee() {
            Expr::FieldAccess(fa) if fa.field().as_str() == "with" && matches!(fa.target(), Expr::Ident(id) if id.as_str() == name) => Some(
                call.args()
                    .items()
                    .filter_map(|a| match a {
                        ast::Arg::Named(n) => Some(arg(n.name().as_str(), n.expr())),
                        _ => None,
                    })
                    .collect(),
            ),
            _ => None,
        },
        _ => None,
    }
}

/// Text as a front matter value, quoted when YAML would read it as something else.
fn yaml_text(s: &str) -> String {
    let plain = !s.is_empty()
        && s.trim() == s
        && !s.contains(": ")
        && !s.contains(" #")
        && !s.starts_with(['"', '\'', '[', '{', '#', '-', '&', '*', '!', '|', '>', '%', '@', '`', '?', ':', ','])
        && !matches!(s.to_lowercase().as_str(), "true" | "false" | "yes" | "no" | "on" | "off" | "null" | "~")
        && s.parse::<f64>().is_err();
    if plain {
        s.to_string()
    } else if !s.contains('"') {
        format!("\"{s}\"")
    } else {
        format!("'{}'", s.replace('\'', "''"))
    }
}

/// A value that fits after `key: ` on one line, if it does.
fn scalar(v: &Value) -> Option<String> {
    match v {
        Value::Text(t) => Some(yaml_text(t)),
        Value::Bool(b) => Some(b.to_string()),
        Value::Number(n) => Some(n.clone()),
        Value::List(l) if l.is_empty() => Some("[]".into()),
        Value::Map(m) if m.is_empty() => Some("{}".into()),
        _ => None,
    }
}

/// A list or map as indented YAML lines.
fn block(v: &Value, indent: usize, out: &mut Vec<String>) {
    let pad = " ".repeat(indent);
    match v {
        Value::Map(pairs) => {
            for (k, v) in pairs {
                match scalar(v) {
                    Some(s) => out.push(format!("{pad}{}: {s}", yaml_text(k))),
                    None => {
                        out.push(format!("{pad}{}:", yaml_text(k)));
                        block(v, indent + 2, out);
                    }
                }
            }
        }
        Value::List(items) => {
            for item in items {
                match scalar(item) {
                    Some(s) => out.push(format!("{pad}- {s}")),
                    None => {
                        // the item's first line goes after the dash
                        let mut inner = Vec::new();
                        block(item, indent + 2, &mut inner);
                        if let Some(first) = inner.first_mut() {
                            *first = format!("{pad}- {}", first.trim_start());
                        }
                        out.extend(inner);
                    }
                }
            }
        }
        _ => {}
    }
}

/// A field's front matter lines, or a comment with its Typst value when it shouldn't be set.
fn lines(a: &Arg, set: bool, out: &mut Vec<String>) {
    match (&a.value, set) {
        (Value::Typst, _) | (_, false) => out.push(format!("# {}: {}", a.name, a.src)),
        (v, true) => match scalar(v) {
            Some(s) => out.push(format!("{}: {s}", a.name)),
            None => {
                out.push(format!("{}:", a.name));
                block(v, 2, out);
            }
        },
    }
}

/// The text of a new document for the template called `name`: its front matter, naming the
/// template, and an empty body.
pub fn new_document(tpl: &Template, name: &str) -> String {
    let read = |file: &str| tpl.read(file);
    let example = tpl.example.as_deref().and_then(read).and_then(|src| example_args(&src, &tpl.entry));
    let defaults = read(&tpl.file).map(|src| defaults(&src, &tpl.entry)).unwrap_or_default();
    let mut keys = tpl.fields.clone();
    // a template that takes any field may be given more than it names
    if let (true, Some(ex)) = (tpl.takes_any_field, &example) {
        keys.extend(ex.iter().map(|a| a.name.clone()).filter(|k| !tpl.fields.contains(k)));
    }
    let find = |list: &[Arg], k: &str| list.iter().find(|a| a.name == k).cloned();
    let mut out = vec!["---".to_string(), format!("template: {}", yaml_text(name))];
    for k in &keys {
        let default = find(&defaults, k);
        match (&example, default) {
            (Some(ex), default) => match (find(ex, k), default) {
                (Some(a), _) => lines(&a, true, &mut out),
                (None, Some(d)) => lines(&d, false, &mut out),
                (None, None) => out.push(format!("# {k}:")),
            },
            (None, Some(d)) => lines(&d, true, &mut out),
            (None, None) => out.push(format!("# {k}:")),
        }
    }
    out.push("---".to_string());
    out.push(String::new());
    out.join("\n") + "\n"
}

#[cfg(test)]
mod tests {
    use super::*;

    fn template(dir: &str) -> Template {
        Template::load(&crate::publish::export::tests::template_dir(dir).join("template.json")).unwrap()
    }

    #[test]
    fn values_front_matter_can_carry() {
        let args = example_args(
            "#import \"t.typ\": *\n#show: doc.with(a: \"x\", b: true, c: [Plain  words], d: [*bold*], e: (\"k\": 1,\n  j: \"two\"), \
             f: none, g: 2pt, h: 1.0, i: (\"a\", (x: true)), j: (1, len), k: (:))\n",
            "doc",
        )
        .unwrap();
        let v: Vec<(Value, &str)> = args.iter().map(|a| (a.value.clone(), a.src.as_str())).collect();
        let map = |pairs: &[(&str, Value)]| Value::Map(pairs.iter().map(|(k, v)| (k.to_string(), v.clone())).collect());
        assert_eq!(
            v,
            [
                (Value::Text("x".into()), "\"x\""),
                (Value::Bool(true), "true"),
                (Value::Text("Plain words".into()), "[Plain words]"),
                (Value::Typst, "[*bold*]"),
                (map(&[("k", Value::Number("1".into())), ("j", Value::Text("two".into()))]), "(\"k\": 1, j: \"two\")"),
                (Value::Typst, "none"),
                (Value::Typst, "2pt"),
                (Value::Number("1.0".into()), "1.0"),
                (Value::List(vec![Value::Text("a".into()), map(&[("x", Value::Bool(true))])]), "(\"a\", (x: true))"),
                (Value::Typst, "(1, len)"),
                (Value::Map(Vec::new()), "(:)"),
            ]
        );
    }

    #[test]
    fn defaults_say_what_a_field_takes() {
        let src = "#let other(a: \"no\") = a\n#let doc(title: \"T\", n: 2, sub: [x], flag: false, body) = body\n";
        let kinds: Vec<(String, Kind)> = defaults(src, "doc").into_iter().map(|a| (a.name, a.kind)).collect();
        let want = [("title", Kind::Other), ("n", Kind::Number), ("sub", Kind::Content), ("flag", Kind::Other)];
        assert_eq!(kinds, want.map(|(k, v)| (k.to_string(), v)));
    }

    #[test]
    fn lists_and_maps_are_written_as_yaml() {
        let mut out = Vec::new();
        let authors = Value::List(vec![
            Value::Map(vec![("name".into(), Value::Text("Ann".into())), ("email".into(), Value::Text("a@x.org".into()))]),
            Value::Map(vec![("name".into(), Value::Text("Bo".into()))]),
        ]);
        lines(&Arg { name: "authors".into(), value: authors, src: String::new(), kind: Kind::Other }, true, &mut out);
        lines(&Arg { name: "tags".into(), value: Value::List(vec![Value::Text("a b".into()), Value::Number("2".into())]), src: String::new(), kind: Kind::Other }, true, &mut out);
        lines(&Arg { name: "meta".into(), value: Value::Map(Vec::new()), src: "(:)".into(), kind: Kind::Other }, true, &mut out);
        assert_eq!(out, ["authors:", "  - name: Ann", "    email: a@x.org", "  - name: Bo", "tags:", "  - a b", "  - 2", "meta: {}"]);
        // and they read back the same way
        let md = format!("---\n{}\n---\n", out.join("\n"));
        let typ: Vec<String> = super::super::front_matter::read(&md).unwrap().iter().map(|(_, v)| super::super::front_matter::to_typst(v, Kind::Other)).collect();
        assert_eq!(typ, ["((\"name\": \"Ann\", \"email\": \"a@x.org\"), (\"name\": \"Bo\"))", "(\"a b\", \"2\")", "(:)"]);
    }

    #[test]
    fn only_a_document_that_starts_with_the_entry_is_an_example() {
        assert_eq!(example_args("#show: doc\n= Hi\n", "doc"), Some(Vec::new()));
        assert_eq!(example_args("#show heading: it => it\n#show: other.with(a: \"x\")\n#show: doc.with(a: \"y\")\n", "doc"), None);
        assert_eq!(example_args("= Just text\n", "doc"), None);
    }

    #[test]
    fn text_is_quoted_only_when_yaml_would_misread_it() {
        let q: Vec<String> =
            ["Home Heat Pump", "1.0", "true", "a: b", "", " pad", "#tag", "say \"hi\"", "\"hi\" she said", "October 20, 2026"]
                .iter()
                .map(|s| yaml_text(s))
                .collect();
        assert_eq!(
            q,
            [
                "Home Heat Pump",
                "\"1.0\"",
                "\"true\"",
                "\"a: b\"",
                "\"\"",
                "\" pad\"",
                "\"#tag\"",
                "say \"hi\"",
                "'\"hi\" she said'",
                "October 20, 2026"
            ]
        );
    }

    /// What to fill in was decided with Adam on 2026-11-30. Since 2c, `meta` is a real map.
    #[test]
    fn a_template_with_an_example_fills_in_its_values() {
        assert_eq!(
            new_document(&template("report"), "report"),
            "---\ntemplate: report\ntitle: Garden Shed\n\
             subtitle: What it takes to build one\nauthor: Ann Example\n\
             date: May 1, 2026\nversion: \"1.0\"\nmeta:\n  Status: Working draft\n\
             # paper: \"us-letter\"\n# cover: true\n# toc: true\n# logo: none\n\
             # font: report-font\n---\n\n"
        );
    }

    #[test]
    fn a_template_without_an_example_fills_in_its_defaults() {
        assert_eq!(
            new_document(&template("policy"), "policy"),
            "---\ntemplate: policy\ntitle: Untitled policy\nversion: XX\ndoc-type: Policy\n\
             owner: Nobody yet\nissued: Month DD, YYYY\n# author: none\ncover: true\ntoc: true\n\
             logo-light: assets/logo-light.svg\nlogo-dark: assets/logo-dark.svg\n---\n\n"
        );
    }

    #[test]
    fn the_built_in_template_shows_its_defaults() {
        assert_eq!(
            new_document(&Template::open(None).unwrap(), "Pyroxene"),
            "---\ntemplate: Pyroxene\ntitle: Untitled\n# subtitle: none\n# author: none\n# date: none\n\
             # version: none\nlayout: note\n# toc: auto\ndetails: {}\npaper: us-letter\naccent: \"#12734A\"\n---\n\n"
        );
    }

    #[test]
    fn a_template_that_takes_any_field_lists_the_examples_extras() {
        let dir = std::env::temp_dir().join(format!("pyroxene-starter-any-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("t.typ"), "#let doc(title: \"T\", ..rest, body) = body\n").unwrap();
        std::fs::write(dir.join("main.typ"), "#import \"t.typ\": *\n#show: doc.with(title: \"Mine\", venue: \"Hall\")\n").unwrap();
        std::fs::write(
            dir.join("template.json"),
            r#"{"file": "t.typ", "entry": "doc", "fields": ["title"], "takes_any_field": true, "example": "main.typ"}"#,
        )
        .unwrap();
        let t = Template::load(&dir.join("template.json")).unwrap();
        let text = new_document(&t, "doc");
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(text, "---\ntemplate: doc\ntitle: Mine\nvenue: Hall\n---\n\n");
    }
}
