//! Importing a Typst template as it is (FEATURES.md §2b): works out the template's entry function
//! and its fields, and writes them to a `template.json` next to the template for the export to use.
//!
//! The template is read with `typst-syntax`, the parser part of Typst, so nothing in it runs. The
//! entry function is the one the template's example starts with (`#show: dagr.with(..)`). A Typst
//! Universe package names its example in `typst.toml`. With no example, the candidates are the
//! functions that set up the page or the document and take the document as their one positional
//! argument, and if there are several the user picks one.

use std::path::{Path, PathBuf};

use typst_syntax::ast::{self, AstNode, Expr, Param};
use typst_syntax::package::PackageManifest;
use typst_syntax::{SyntaxKind, SyntaxNode};

use super::export::GENERATED;
use crate::links::on_network;

/// A function defined at the top of a Typst file: `#let name(..) = ..`.
#[derive(Clone, Debug, PartialEq)]
pub struct Function {
    pub name: String,
    /// The named parameters, in order. Front matter can fill these; positional ones, such as
    /// `body`, it can't.
    pub fields: Vec<String>,
    /// It has an argument sink (`..args`), so it takes any field.
    pub takes_any: bool,
    /// Its body has a `set page(..)` or `set document(..)`: what a template's entry function does.
    pub sets_up_page: bool,
    /// How many positional parameters it has.
    pub positional: usize,
}

impl Function {
    /// Whether it could start a document without an example to say so. `#show: f.with(..)` hands
    /// the document to `f` as its only positional argument, so a cover page that takes a title and
    /// a date positionally can't be the entry, however much page setup it does.
    fn could_be_entry(&self) -> bool {
        self.sets_up_page && self.positional == 1
    }
}

/// The likeliest entry first: the one with the most fields.
fn likeliest_first(mut entries: Vec<Entry>) -> Vec<Entry> {
    entries.sort_by_key(|e| std::cmp::Reverse(e.function.fields.len()));
    entries
}

/// The functions defined at the top level of a Typst file.
pub fn functions(src: &str) -> Vec<Function> {
    let root = typst_syntax::parse(src);
    let Some(markup) = root.cast::<ast::Markup>() else { return Vec::new() };
    let mut out = Vec::new();
    for expr in markup.exprs() {
        let Expr::LetBinding(binding) = expr else { continue };
        let ast::LetBindingKind::Closure(name) = binding.kind() else { continue };
        let Some(Expr::Closure(closure)) = binding.init() else { continue };
        let mut f = Function { name: name.as_str().to_string(), fields: Vec::new(), takes_any: false, sets_up_page: false, positional: 0 };
        for p in closure.params().children() {
            match p {
                Param::Named(n) => f.fields.push(n.name().as_str().to_string()),
                Param::Spread(_) => f.takes_any = true,
                Param::Pos(_) => f.positional += 1,
            }
        }
        f.sets_up_page = sets_up_page(closure.body().to_untyped());
        out.push(f);
    }
    out
}

fn sets_up_page(node: &SyntaxNode) -> bool {
    if node.kind() == SyntaxKind::SetRule {
        if let Some(Expr::Ident(target)) = node.cast::<ast::SetRule>().map(|s| s.target()) {
            if matches!(target.as_str(), "page" | "document") {
                return true;
            }
        }
    }
    node.children().any(sets_up_page)
}

/// The functions a document hands its whole body to: `#show: name.with(..)` or `#show: name`.
pub fn shown(src: &str) -> Vec<String> {
    fn walk(node: &SyntaxNode, out: &mut Vec<String>) {
        if let Some(rule) = node.cast::<ast::ShowRule>() {
            if rule.selector().is_none() {
                let name = match rule.transform() {
                    Expr::Ident(id) => Some(id),
                    Expr::FuncCall(call) => match call.callee() {
                        Expr::FieldAccess(fa) if fa.field().as_str() == "with" => match fa.target() {
                            Expr::Ident(id) => Some(id),
                            _ => None,
                        },
                        _ => None,
                    },
                    _ => None,
                };
                if let Some(id) = name {
                    if !out.iter().any(|n| n == id.as_str()) {
                        out.push(id.as_str().to_string());
                    }
                }
            }
        }
        for child in node.children() {
            walk(child, out);
        }
    }
    let mut out = Vec::new();
    walk(&typst_syntax::parse(src), &mut out);
    out
}

/// A possible entry function, and the file it's in.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    /// The file, relative to the template's folder, with `/` between folders.
    pub file: String,
    pub function: Function,
    /// The example document that starts with this function, if there is one: relative to the
    /// template's folder, or a full path for a package's starter file, whose `template.json` lives
    /// in Pyroxene's own folder.
    pub example: Option<String>,
}

/// What an import found in a template's folder.
#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    /// For a package in Typst's package folders, how a document imports it: `@preview/arkheion:0.1.2`.
    pub package: Option<String>,
    /// The possible entry functions. When there's more than one, the user picks.
    pub entries: Vec<Entry>,
    /// The entries came from the template's example, rather than from guessing.
    pub from_example: bool,
}

/// The `.typ` files in a folder, as (name, text), leaving out files the export generated.
fn typ_files(dir: &Path) -> Result<Vec<(String, String)>, String> {
    let read = std::fs::read_dir(dir).map_err(|e| format!("Couldn't read {}: {e}", dir.display()))?;
    let mut files = Vec::new();
    for e in read.flatten() {
        let p = e.path();
        if p.extension().is_some_and(|x| x.eq_ignore_ascii_case("typ")) && p.is_file() {
            let Ok(text) = std::fs::read_to_string(&p) else { continue };
            if !text.starts_with(GENERATED) {
                files.push((e.file_name().to_string_lossy().into_owned(), text));
            }
        }
    }
    files.sort();
    Ok(files)
}

/// The package spec for a package in Typst's own folders (`…/packages/preview/arkheion/0.1.2`).
/// A package anywhere else, such as a clone of its repository, is used as plain files.
fn package_spec(dir: &Path, m: &PackageManifest) -> Option<String> {
    let names: Vec<String> = dir.components().rev().take(4).map(|c| c.as_os_str().to_string_lossy().into_owned()).collect();
    match names.as_slice() {
        [version, name, namespace, packages]
            if packages == "packages" && *name == m.package.name.as_str() && *version == m.package.version.to_string() =>
        {
            Some(format!("@{namespace}/{name}:{version}"))
        }
        _ => None,
    }
}

/// Looks through a template's folder for its entry function.
pub fn find(dir: &Path) -> Result<Found, String> {
    let toml_path = dir.join("typst.toml");
    if toml_path.is_file() {
        return find_in_package(dir, &toml_path);
    }
    let files = typ_files(dir)?;
    if files.is_empty() {
        return Err(format!("There are no Typst files in {}.", dir.display()));
    }
    let defined: Vec<(&str, Function)> = files.iter().flat_map(|(n, t)| functions(t).into_iter().map(move |f| (n.as_str(), f))).collect();
    let entry = |(file, f): &(&str, Function)| Entry { file: file.to_string(), function: f.clone(), example: None };
    // a document in the folder that starts with one of the folder's functions is an example. Only
    // its first rule counts: a later one, such as arkheion's `#show: arkheion-appendices`, styles
    // part of the document.
    let mut entries: Vec<Entry> = Vec::new();
    for (example, text) in &files {
        if let Some(name) = shown(text).into_iter().next() {
            if let Some(d) = defined.iter().find(|(_, f)| f.name == name) {
                if !entries.iter().any(|e| e.function.name == name) {
                    entries.push(Entry { example: Some(example.clone()), ..entry(d) });
                }
            }
        }
    }
    if !entries.is_empty() {
        return Ok(Found { package: None, entries, from_example: true });
    }
    let entries = likeliest_first(defined.iter().filter(|(_, f)| f.could_be_entry()).map(entry).collect());
    if entries.is_empty() {
        return Err(format!(
            "No function in {} sets up the page or the document, so there's no entry function to use. \
             Write the template's template.json by hand instead.",
            dir.display()
        ));
    }
    Ok(Found { package: None, entries, from_example: false })
}

fn find_in_package(dir: &Path, toml_path: &Path) -> Result<Found, String> {
    let text = std::fs::read_to_string(toml_path).map_err(|e| format!("Couldn't read {}: {e}", toml_path.display()))?;
    let m: PackageManifest = toml::from_str(&text).map_err(|e| format!("{} isn't a usable typst.toml: {e}", toml_path.display()))?;
    let file = m.package.entrypoint.to_string();
    let starter = m.template.iter().flat_map(|t| [t.path.as_str(), t.entrypoint.as_str()]);
    if let Some(far) = starter.chain([file.as_str()]).find(|p| on_network(p)) {
        return Err(format!("{} names a file on another computer: {far}", toml_path.display()));
    }
    let src = std::fs::read_to_string(dir.join(&file)).map_err(|e| format!("Couldn't read the package's entry point {file}: {e}"))?;
    let defined = functions(&src);
    let package = package_spec(dir, &m);
    let entry = |f: &Function| Entry { file: file.clone(), function: f.clone(), example: None };
    // the package's starter document shows which function a document starts with
    if let Some(t) = &m.template {
        let starter = dir.join(t.path.as_str()).join(t.entrypoint.as_str());
        if let Ok(text) = std::fs::read_to_string(&starter) {
            let example = Some(starter.to_string_lossy().into_owned());
            let entries: Vec<Entry> = shown(&text)
                .first()
                .and_then(|n| defined.iter().find(|f| &f.name == n))
                .map(|f| Entry { example: example.clone(), ..entry(f) })
                .into_iter()
                .collect();
            if !entries.is_empty() {
                return Ok(Found { package, entries, from_example: true });
            }
        }
    }
    let entries = likeliest_first(defined.iter().filter(|f| f.could_be_entry()).map(entry).collect());
    if entries.is_empty() {
        return Err(format!("No function in {file} sets up the page or the document, so there's no entry function to use."));
    }
    Ok(Found { package, entries, from_example: false })
}

/// The files a Typst file glob-imports from its own folder tree (`#import "base.typ": *`).
/// Their functions are part of what the file offers, and so of what the generated file can call
/// (checked with Typst 0.15.1).
fn glob_imports(src: &str) -> Vec<String> {
    let root = typst_syntax::parse(src);
    let Some(markup) = root.cast::<ast::Markup>() else { return Vec::new() };
    markup
        .exprs()
        .filter_map(|e| match e {
            Expr::ModuleImport(m) if matches!(m.imports(), Some(ast::Imports::Wildcard)) => match m.source() {
                Expr::Str(s) if !s.get().starts_with('@') && !on_network(&s.get()) => Some(s.get().to_string()),
                _ => None,
            },
            _ => None,
        })
        .collect()
}

/// The functions a template file offers: its own, then those of the files it glob-imports.
pub fn offered(dir: &Path, file: &str) -> Vec<Function> {
    fn walk(path: &Path, seen: &mut Vec<PathBuf>, out: &mut Vec<Function>) {
        if seen.iter().any(|p| p == path) || seen.len() > 20 {
            return;
        }
        seen.push(path.to_path_buf());
        let Ok(src) = std::fs::read_to_string(path) else { return };
        out.extend(functions(&src));
        let here = path.parent().unwrap_or(Path::new(""));
        for f in glob_imports(&src) {
            walk(&here.join(f), seen, out);
        }
    }
    let mut out = Vec::new();
    walk(&dir.join(file), &mut Vec::new(), &mut out);
    out
}

/// A function of the template's own that could take the place of one of the writer's calls.
#[derive(Clone, Debug, PartialEq)]
pub struct Suggestion {
    /// The writer's call, such as `callout` or `data-table`.
    pub call: String,
    /// For a callout, the kind it's for.
    pub kind: Option<String>,
    pub function: String,
    /// Whether the user wants it. Suggestions start out accepted.
    pub accept: bool,
}

/// For each kind of callout, the words that name a function for it, the closest first. A kind with
/// no function of its own borrows a near one: a template without a tip callout uses its note.
const CALLOUT_WORDS: [(&str, &[&str]); 7] = [
    ("note", &["note", "notice", "info"]),
    ("info", &["info", "note", "notice"]),
    ("tip", &["tip", "hint", "success", "note", "notice", "info"]),
    ("success", &["success", "tip", "hint", "note", "notice", "info"]),
    ("caution", &["caution", "warning", "warn"]),
    ("warning", &["warning", "warn", "caution"]),
    ("danger", &["danger", "error", "warning", "warn"]),
];

/// The template's functions that look like callouts or tables, by name and by shape. A callout
/// takes only the body; a table takes `columns` by name and its cells (`..cells`), the way the
/// writer calls `data-table`. Header and body cells (`my-th`) aren't offered: they usually fix
/// the text size, which would stop wide tables from shrinking.
pub fn suggest(offered: &[Function], entry: &str) -> Vec<Suggestion> {
    let has_word = |f: &Function, w: &str| f.name.split('-').any(|p| p == w);
    let callouts: Vec<&Function> =
        offered.iter().filter(|f| f.name != entry && !f.sets_up_page && f.positional == 1 && !f.takes_any).collect();
    let mut out = Vec::new();
    for (kind, words) in CALLOUT_WORDS {
        if let Some(f) = words.iter().find_map(|w| callouts.iter().find(|f| has_word(f, w))) {
            out.push(Suggestion { call: "callout".into(), kind: Some(kind.into()), function: f.name.clone(), accept: true });
        }
    }
    let table = offered
        .iter()
        .find(|f| f.name != entry && has_word(f, "table") && f.takes_any && f.positional == 0 && f.fields.iter().any(|p| p == "columns"));
    if let Some(f) = table {
        out.push(Suggestion { call: "data-table".into(), kind: None, function: f.name.clone(), accept: true });
    }
    out
}

/// The `template.json` for an entry function, with the accepted suggestions as its `calls`.
/// Options are left to their defaults; until the import measures them (FEATURES.md §2b) they can
/// be added by hand.
pub fn template_json(entry: &Entry, package: Option<&str>, calls: &[Suggestion]) -> String {
    let mut j = serde_json::Map::new();
    j.insert("file".into(), entry.file.clone().into());
    if let Some(p) = package {
        j.insert("package".into(), p.into());
    }
    j.insert("entry".into(), entry.function.name.clone().into());
    j.insert("fields".into(), entry.function.fields.clone().into());
    if let Some(example) = &entry.example {
        j.insert("example".into(), example.clone().into());
    }
    if entry.function.takes_any {
        j.insert("takes_any_field".into(), true.into());
    }
    let mut calls_json = serde_json::Map::new();
    let mut kinds = serde_json::Map::new();
    for s in calls.iter().filter(|s| s.accept) {
        match &s.kind {
            Some(k) => {
                kinds.insert(k.clone(), s.function.clone().into());
            }
            None => {
                calls_json.insert(s.call.clone(), s.function.clone().into());
            }
        }
    }
    if !kinds.is_empty() {
        calls_json.insert("callout".into(), kinds.into());
    }
    if !calls_json.is_empty() {
        j.insert("calls".into(), calls_json.into());
    }
    let mut s = serde_json::to_string_pretty(&serde_json::Value::Object(j)).unwrap_or_default();
    s.push('\n');
    s
}

/// Where an imported template's `template.json` goes: next to the template.
pub fn json_path(dir: &Path) -> PathBuf {
    dir.join("template.json")
}

/// The test note's body: some of everything the writer makes, so the template's calls for callouts,
/// tables and code are tried as well as its entry function.
const TEST_BODY: &str = "\
# A test document

Pyroxene compiles this when a template is imported. It has *emphasis*, **strong text**, `code`, a \
[link](https://typst.app) and a footnote.[^1]

## Lists

- One
- Two
  - Nested

1. First
2. Second

## A table

| Item | Load (kW) | Notes |
|------|-----------|-------|
| Oven | 420 | gas today |
| Washer | 85 | steam |

## Code

```python
def load(kw):
    return kw * 1.1
```

> [!warning] A callout
> With a paragraph inside.

> A plain quote.

[^1]: The footnote.
";

/// Compiles a test note with an imported template, in memory: what New from Template makes for it
/// (the example's values in the front matter), with a body that has every kind of block the writer
/// makes. The note is placed as if it sat in the template's folder, so it needs nothing else, and
/// nothing is written, apart from packages it needs, which are downloaded from `server`. Returns how many pages it came to, or Typst's errors.
pub fn test_compile(json: &Path, server: Option<super::packages::Server>) -> Result<usize, String> {
    let tpl = super::export::Template::load(json)?;
    let md = super::starter::new_document(&tpl, &super::library::name_of(json)) + TEST_BODY;
    let note = tpl.dir.join("Pyroxene test note.md");
    let out = super::export::preview_output(&note, &md, &tpl)?;
    let mut world = super::world::DocWorld::new(&out.plan.root, &out.plan.main_path(), out.typ, out.plan.fonts.as_deref())?;
    world.download_from(server);
    match world.compile() {
        Ok(c) => Ok(c.document.pages().len()),
        Err(problems) => Err(problems.iter().map(ToString::to_string).collect::<Vec<_>>().join("\n")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::publish::export::tests::{copy_template, temp_folder, template_dir, TEMPLATES};
    use crate::publish::export::Template;

    fn names(found: &Found) -> Vec<(&str, &str)> {
        found.entries.iter().map(|e| (e.file.as_str(), e.function.name.as_str())).collect()
    }

    #[test]
    fn functions_list_their_named_parameters() {
        let src = "#let plain(x) = x\n#let doc(title: \"T\", doc-type: none, body) = { set page(paper: \"a4\"); body }\n\
                   #let any(..args, body) = { set document(title: \"x\"); body }\n#let x = 1\n#let inner() = { let f(a: 1) = a }\n";
        let f = functions(src);
        assert_eq!(f.iter().map(|f| f.name.as_str()).collect::<Vec<_>>(), ["plain", "doc", "any", "inner"]);
        assert_eq!(f[1].fields, ["title", "doc-type"]);
        assert!(f[1].sets_up_page && !f[1].takes_any);
        assert!(f[2].takes_any && f[2].sets_up_page && f[2].fields.is_empty());
        assert!(!f[0].sets_up_page && f[3].fields.is_empty(), "only the top level counts");
        assert_eq!(f.iter().map(|f| f.positional).collect::<Vec<_>>(), [1, 1, 1, 0]);
        assert!(f[1].could_be_entry() && f[2].could_be_entry() && !f[0].could_be_entry());
        let cover = &functions("#let cover(title, date) = page[#title #date]\n#let c2(title, date) = { set page(); title }\n")[1];
        assert!(cover.sets_up_page && !cover.could_be_entry());
    }

    #[test]
    fn show_rules_name_the_entry() {
        let src = "#import \"t.typ\": *\n#show: doc.with(title: \"x\")\n#show: other\n#show heading: it => it\n#show: doc.with()\n#show: it => it\n";
        assert_eq!(shown(src), ["doc", "other"]);
    }

    #[test]
    fn only_the_first_rule_of_an_example_names_the_entry() {
        let dir = std::env::temp_dir().join(format!("pyroxene-import-first-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("t.typ"), "#let doc(title: none, body) = body\n#let appendices(body) = body\n").unwrap();
        std::fs::write(dir.join("example.typ"), "#import \"t.typ\": *\n#show: doc.with(title: \"x\")\nText\n#show: appendices\n= A\n").unwrap();
        let found = find(&dir).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(names(&found), [("t.typ", "doc")]);
    }

    /// A template in two files, the second importing the first with `*`, and two examples of it.
    fn request_template(name: &str) -> PathBuf {
        let dir = temp_folder(name);
        let example = "#import \"request.typ\": *\n#show: request.with(kind: \"Quote\")\n= Scope\n";
        for (file, text) in [
            ("base.typ", "#let base(title: none, body) = { set page(); body }\n#let base-warning(body) = body\n#let base-table(columns: auto, ..cells) = table(columns: columns, ..cells)\n"),
            ("request.typ", "#import \"base.typ\": *\n#let request-cover(title, date) = page[#title #date]\n#let request(kind: none, due: none, body) = { set page(); body }\n"),
            ("example-long.typ", example),
            ("example-short.typ", example),
        ] {
            std::fs::write(dir.join(file), text).unwrap();
        }
        dir
    }

    #[test]
    fn templates_are_found_from_their_examples() {
        let request = request_template("import-examples");
        // `base` sets up the page too, but the examples name `request`, once each
        for (dir, want) in [(template_dir("report"), ("report.typ", "report")), (request.clone(), ("request.typ", "request"))] {
            let found = find(&dir).unwrap();
            assert!(found.from_example, "{want:?}");
            assert_eq!(names(&found), [want]);
            assert_eq!(found.package, None);
        }
        let _ = std::fs::remove_dir_all(&request);
    }

    #[test]
    fn without_an_example_the_functions_that_set_up_the_page_are_offered() {
        // this one has no example document
        let found = find(&template_dir("policy")).unwrap();
        assert!(!found.from_example);
        // not policy-cover, which takes its title and date positionally; the likeliest comes first
        assert_eq!(names(&found), [("policy.typ", "policy"), ("policy.typ", "policy-divider")]);
    }

    #[test]
    fn imports_match_the_hand_written_template_json() {
        for (dir, entry) in [("report", "report"), ("policy", "policy")] {
            let d = template_dir(dir);
            let found = find(&d).unwrap();
            let e = found.entries.iter().find(|e| e.function.name == entry).unwrap();
            let json = template_json(e, None, &[]);
            let mine = Template::load(&d.join("template.json")).unwrap();
            let imported: Template = serde_json::from_str(&json).unwrap();
            assert_eq!(
                (imported.file, imported.entry, imported.fields, imported.example),
                (mine.file, mine.entry, mine.fields, mine.example),
                "{dir}"
            );
            assert!(!imported.takes_any_field);
        }
    }

    #[test]
    fn a_package_is_imported_by_its_name() {
        let dir = std::env::temp_dir().join(format!("pyroxene-import-pkg-{}", std::process::id()));
        let pkg = dir.join("packages").join("preview").join("tidy-note").join("1.2.3");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(pkg.join("template")).unwrap();
        std::fs::write(
            pkg.join("typst.toml"),
            "[package]\nname = \"tidy-note\"\nversion = \"1.2.3\"\nentrypoint = \"lib.typ\"\n\n[template]\npath = \"template\"\nentrypoint = \"main.typ\"\n",
        )
        .unwrap();
        std::fs::write(pkg.join("lib.typ"), "#let tidy(title: none, ..rest, body) = body\n#let other(body) = { set page(); body }\n").unwrap();
        std::fs::write(pkg.join("template").join("main.typ"), "#import \"@preview/tidy-note:1.2.3\": tidy\n#show: tidy.with(title: \"x\")\n").unwrap();
        let found = find(&pkg).unwrap();
        assert_eq!(found.package.as_deref(), Some("@preview/tidy-note:1.2.3"));
        assert_eq!(names(&found), [("lib.typ", "tidy")]);
        let json = template_json(&found.entries[0], found.package.as_deref(), &[]);
        let t: Template = serde_json::from_str(&json).unwrap();
        assert!(t.takes_any_field && t.package.is_some());
        // its template.json lives in Pyroxene's own folder, so the starter file is a full path
        assert_eq!(t.example.map(PathBuf::from), Some(pkg.join("template").join("main.typ")));

        // the same package outside Typst's folders is used as plain files
        let found = find(&dir.join("packages").join("preview").join("tidy-note").join("1.2.3")).unwrap();
        assert!(found.package.is_some());
        let copy = dir.join("clone");
        std::fs::create_dir_all(copy.join("template")).unwrap();
        for f in ["typst.toml", "lib.typ", "template/main.typ"] {
            std::fs::copy(pkg.join(f), copy.join(f)).unwrap();
        }
        assert_eq!(find(&copy).unwrap().package, None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn arkheion_from_the_typst_package_cache() {
        // only where Typst has downloaded it
        let Some(dir) = dirs::cache_dir().map(|d| d.join("typst").join("packages").join("preview").join("arkheion").join("0.1.2")) else { return };
        if !dir.is_dir() {
            return;
        }
        let found = find(&dir).unwrap();
        assert!(found.from_example);
        assert_eq!(found.package.as_deref(), Some("@preview/arkheion:0.1.2"));
        assert_eq!(names(&found), [("template.typ", "arkheion")]);
        assert_eq!(found.entries[0].function.fields, ["title", "abstract", "keywords", "authors", "custom-authors", "date"]);
    }

    /// The `calls` of a template.json, as JSON.
    fn calls_of(json: &str) -> serde_json::Value {
        serde_json::from_str::<serde_json::Value>(json).unwrap()["calls"].clone()
    }

    #[test]
    fn imported_look_alikes_match_the_hand_written_calls() {
        for (dir, file, entry) in [("report", "report.typ", "report"), ("policy", "policy.typ", "policy")] {
            let d = template_dir(dir);
            let offered = offered(&d, file);
            let suggestions = suggest(&offered, entry);
            let e = Entry { file: file.into(), function: offered.iter().find(|f| f.name == entry).unwrap().clone(), example: None };
            let json = template_json(&e, None, &suggestions);
            let mine = std::fs::read_to_string(d.join("template.json")).unwrap();
            assert_eq!(calls_of(&json), calls_of(&mine), "{dir}");
        }
    }

    #[test]
    fn look_alikes_reach_through_glob_imports() {
        // request.typ defines none of its own, but imports base.typ with `*`
        let d = request_template("import-globs");
        let s = suggest(&offered(&d, "request.typ"), "request");
        let _ = std::fs::remove_dir_all(&d);
        let pairs: Vec<(Option<&str>, &str)> = s.iter().map(|s| (s.kind.as_deref(), s.function.as_str())).collect();
        assert!(pairs.contains(&(Some("warning"), "base-warning")) && pairs.contains(&(None, "base-table")), "{pairs:?}");
        // an import loop doesn't hang
        let dir = std::env::temp_dir().join(format!("pyroxene-import-loop-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.typ"), "#import \"b.typ\": *\n#let a-note(body) = body\n").unwrap();
        std::fs::write(dir.join("b.typ"), "#import \"a.typ\": *\n#import \"@preview/x:1.0.0\": *\n#let b-tip(body) = body\n").unwrap();
        let names: Vec<String> = offered(&dir, "a.typ").into_iter().map(|f| f.name).collect();
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(names, ["a-note", "b-tip"]);
    }

    /// Windows would sign in to the computer that someone else's template names.
    #[test]
    fn a_template_cant_name_files_on_another_computer() {
        let import = |path: &str| glob_imports(&format!("#import \"{path}\": *\n"));
        assert_eq!(import("sub/b.typ"), ["sub/b.typ"]);
        assert!(import(r"\\\\server\\share\\b.typ").is_empty() && import("//server/share/b.typ").is_empty());

        let dir = std::env::temp_dir().join(format!("pyroxene-import-network-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let with = |entry: &str, path: &str| {
            let toml = format!("[package]\nname = \"x\"\nversion = \"1.0.0\"\nentrypoint = '{entry}'\n\n[template]\npath = '{path}'\nentrypoint = \"main.typ\"\n");
            std::fs::write(dir.join("typst.toml"), toml).unwrap();
            find(&dir).unwrap_err()
        };
        assert!(with(r"\\server\share\lib.typ", "template").contains("another computer"));
        assert!(with("lib.typ", "//server/share").contains("another computer"));
        assert!(with("lib.typ", "template").contains("Couldn't read the package's entry point"), "only missing");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn look_alikes_go_by_name_and_shape() {
        let src = "#let doc(title: none, body) = { set page(); body }\n\
                   #let x-warning(body) = body\n\
                   #let x-hazard-mark(col, fill) = box()\n\
                   #let x-callout(kind: \"warning\", body) = body\n\
                   #let x-info-panel(..args) = none\n\
                   #let x-th(body) = strong(body)\n\
                   #let dtable(cols, ..cells) = table(columns: cols, ..cells)\n\
                   #let x-table(columns: auto, ..cells) = table(columns: columns, ..cells)\n";
        let s = suggest(&functions(src), "doc");
        let pairs: Vec<(Option<&str>, &str)> = s.iter().map(|s| (s.kind.as_deref(), s.function.as_str())).collect();
        // caution and danger borrow the warning; nothing is close enough for note, info, tip or success
        assert_eq!(pairs, [(Some("caution"), "x-warning"), (Some("warning"), "x-warning"), (Some("danger"), "x-warning"), (None, "x-table")]);
        assert!(s.iter().all(|s| s.accept), "suggestions start out accepted");
        // nothing that fits: no calls at all
        let arkheion = "#let arkheion(title: \"\", body) = { set page(); body }\n#let arkheion-appendices(body) = body\n";
        assert!(suggest(&functions(arkheion), "arkheion").is_empty());
        let e = Entry { file: "t.typ".into(), function: functions(src).remove(0), example: None };
        assert!(calls_of(&template_json(&e, None, &[])).is_null());
        // only accepted suggestions are saved
        let mut s = s;
        s[0].accept = false;
        s[3].accept = false;
        assert_eq!(calls_of(&template_json(&e, None, &s)), serde_json::json!({"callout": {"warning": "x-warning", "danger": "x-warning"}}));
    }

    #[test]
    fn a_folder_without_an_entry_says_why() {
        let dir = std::env::temp_dir().join(format!("pyroxene-import-none-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        assert!(find(&dir).unwrap_err().contains("no Typst files"));
        std::fs::write(dir.join("helpers.typ"), "#let box-it(body) = box(body)\n").unwrap();
        assert!(find(&dir).unwrap_err().contains("by hand"));
        // a file the export generated is not part of the template
        std::fs::write(dir.join("note.typ"), format!("{GENERATED} from \"note.md\".\n#let x(body) = {{ set page(); body }}\n#show: x\n")).unwrap();
        assert!(find(&dir).unwrap_err().contains("by hand"));
        let _ = std::fs::remove_dir_all(&dir);
    }
    /// Templates that work pass the test compile.
    #[test]
    fn the_test_templates_pass_the_test_compile() {
        for t in TEMPLATES {
            let dir = temp_folder(&format!("test-compile-{t}"));
            copy_template(t, &dir);
            let pages = test_compile(&dir.join("template.json"), None).unwrap_or_else(|e| panic!("{t}: {e}"));
            assert!(pages > 1, "{t}: {pages} pages");
            assert!(!dir.join("Pyroxene test note.typ").exists(), "{t}: nothing is written");
            let _ = std::fs::remove_dir_all(&dir);
        }
    }

    /// A template that can't compile says so, with Typst's error and where it is.
    #[test]
    fn a_broken_template_fails_the_test_compile() {
        let dir = crate::publish::export::tests::temp_folder("test-compile-broken");
        std::fs::write(dir.join("t.typ"), "#let doc(title: none, body) = { set page(); no-such-thing; body }\n").unwrap();
        let found = find(&dir).unwrap();
        std::fs::write(dir.join("template.json"), template_json(&found.entries[0], None, &[])).unwrap();
        let e = test_compile(&dir.join("template.json"), None).unwrap_err();
        assert!(e.contains("no-such-thing") && e.contains("/t.typ:1"), "{e}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
