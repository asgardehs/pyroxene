//! Where templates live (FEATURES.md §2b): a `templates/` folder in the project, versioned with the
//! notes, and Pyroxene's own `templates/` folder for personal ones. A template imported from
//! anywhere else stays where it is, and the settings keep a link to it. Each template is a folder
//! with a `template.json`, named after the folder. When two have the same name, the project's wins,
//! then Pyroxene's own, then a linked one. The template built into Pyroxene comes last, so there's always
//! one to use. It has no files, so wherever a `template.json` is kept, None stands for it.

use std::path::{Path, PathBuf};

/// The `template.json` file name.
pub const JSON: &str = "template.json";

/// Where a listed template comes from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Place {
    Project,
    Own,
    Linked,
    BuiltIn,
}

impl Place {
    pub fn label(self) -> &'static str {
        match self {
            Place::Project => "project",
            Place::Own => "mine",
            Place::Linked => "linked",
            Place::BuiltIn => "built in",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Listed {
    pub name: String,
    /// None for the built-in template.
    pub json: Option<PathBuf>,
    pub place: Place,
}

/// The name of the built-in template.
pub const BUILT_IN: &str = "Pyroxene";

/// The project's template folder, inside the open folder.
pub fn project_dir(folder: &Path) -> PathBuf {
    folder.join("templates")
}

/// Pyroxene's own template folder, in its data folder.
pub fn own_dir() -> Option<PathBuf> {
    dirs::data_dir().map(|d| d.join("Pyroxene").join("templates"))
}

/// A template's name: the name of the folder its `template.json` is in.
pub fn name_of(json: &Path) -> String {
    json.parent().and_then(Path::file_name).map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

/// The templates in a folder of templates: its subfolders that have a `template.json`.
fn in_folder(dir: &Path, place: Place) -> Vec<Listed> {
    let Ok(read) = std::fs::read_dir(dir) else { return Vec::new() };
    let mut out: Vec<Listed> = read
        .flatten()
        .map(|e| e.path().join(JSON))
        .filter(|j| j.is_file())
        .map(|json| Listed { name: name_of(&json), json: Some(json), place })
        .collect();
    out.sort_by_key(|t| t.name.to_lowercase());
    out
}

/// Every template there is to choose from, the project's first. Linked templates whose folder has
/// gone are left out, and so is any template with the same name as one listed before it.
pub fn list(project: Option<&Path>, own: Option<&Path>, linked: &[PathBuf]) -> Vec<Listed> {
    let mut all = Vec::new();
    if let Some(p) = project {
        all.extend(in_folder(&project_dir(p), Place::Project));
    }
    if let Some(o) = own {
        all.extend(in_folder(o, Place::Own));
    }
    all.extend(linked.iter().filter(|j| j.is_file()).map(|j| Listed { name: name_of(j), json: Some(j.clone()), place: Place::Linked }));
    all.push(Listed { name: BUILT_IN.into(), json: None, place: Place::BuiltIn });
    let mut out: Vec<Listed> = Vec::new();
    for t in all {
        if !out.iter().any(|o| o.name.eq_ignore_ascii_case(&t.name)) {
            out.push(t);
        }
    }
    out
}

/// The template a note names in its front matter (`template: my-report`), if there is one.
pub fn find(name: &str, project: Option<&Path>, own: Option<&Path>, linked: &[PathBuf]) -> Option<Listed> {
    list(project, own, linked).into_iter().find(|t| t.name.eq_ignore_ascii_case(name))
}

/// Where an import writes `template.json`. A template in a folder of its own gets it next to it.
/// A package in Typst's package folders gets a folder in Pyroxene's own, named after the package,
/// because Typst's cache isn't a place to keep things and Typst finds the package by its name.
pub fn json_for(dir: &Path, package: Option<&str>, own: Option<&Path>) -> Option<PathBuf> {
    match package {
        None => Some(dir.join(JSON)),
        Some(spec) => {
            let name = spec.trim_start_matches('@').split(['/', ':']).nth(1).unwrap_or(spec);
            own.map(|o| o.join(name).join(JSON))
        }
    }
}

/// Whether a `template.json` is already in one of the template folders, so it needs no link.
pub fn in_a_template_folder(json: &Path, project: Option<&Path>, own: Option<&Path>) -> bool {
    let folder = json.parent().and_then(Path::parent);
    folder.is_some_and(|f| project.is_some_and(|p| f == project_dir(p)) || own.is_some_and(|o| f == o))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("pyroxene-library-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn template(dir: &Path) -> PathBuf {
        std::fs::create_dir_all(dir).unwrap();
        let json = dir.join(JSON);
        std::fs::write(&json, r#"{"file": "t.typ", "entry": "doc"}"#).unwrap();
        json
    }

    #[test]
    fn the_project_wins_then_mine_then_linked() {
        let base = temp_folder("list");
        let (project, own) = (base.join("notes"), base.join("own"));
        let p_dagr = template(&project.join("templates").join("dagr"));
        let o_dagr = template(&own.join("Dagr"));
        let o_policy = template(&own.join("policy"));
        std::fs::create_dir_all(own.join("not-a-template")).unwrap();
        let l_policy = template(&base.join("elsewhere").join("policy"));
        let l_rfx = template(&base.join("elsewhere").join("rfx"));
        let gone = base.join("gone").join(JSON);
        let linked = vec![l_policy, l_rfx.clone(), gone];
        let all = list(Some(&project), Some(&own), &linked);
        let seen: Vec<(&str, Place)> = all.iter().map(|t| (t.name.as_str(), t.place)).collect();
        assert_eq!(seen, [("dagr", Place::Project), ("policy", Place::Own), ("rfx", Place::Linked), ("Pyroxene", Place::BuiltIn)]);
        assert_eq!((&all[0].json, &all[1].json, &all[3].json), (&Some(p_dagr.clone()), &Some(o_policy), &None));
        let find = |name: &str, project: Option<&Path>, own: Option<&Path>, linked: &[PathBuf]| find(name, project, own, linked).map(|t| t.json);
        // names ignore case, as they would in a Windows folder
        assert_eq!(find("DAGR", Some(&project), Some(&own), &linked), Some(Some(p_dagr)));
        assert_eq!(find("dagr", None, Some(&own), &linked), Some(Some(o_dagr)));
        assert_eq!(find("rfx", None, None, &linked), Some(Some(l_rfx)));
        assert_eq!(find("nothing", Some(&project), Some(&own), &linked), None);
        // the built-in one is always there, until someone has a template of that name
        assert_eq!(find("pyroxene", None, None, &[]), Some(None));
        let mine = template(&own.join("pyroxene"));
        assert_eq!(find("pyroxene", Some(&project), Some(&own), &linked), Some(Some(mine)));
        assert!(list(Some(&project), Some(&own), &linked).iter().all(|t| t.place != Place::BuiltIn));
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn packages_get_a_folder_of_their_own() {
        let own = Path::new("/own");
        assert_eq!(json_for(Path::new("/t/dagr"), None, Some(own)), Some(PathBuf::from("/t/dagr").join(JSON)));
        assert_eq!(json_for(Path::new("/cache/x"), Some("@preview/arkheion:0.1.2"), Some(own)), Some(own.join("arkheion").join(JSON)));
        assert_eq!(json_for(Path::new("/cache/x"), Some("@preview/arkheion:0.1.2"), None), None);
    }

    #[test]
    fn templates_in_a_template_folder_need_no_link() {
        let (project, own) = (Path::new("/notes"), Path::new("/own"));
        assert!(in_a_template_folder(&project.join("templates").join("a").join(JSON), Some(project), Some(own)));
        assert!(in_a_template_folder(&own.join("a").join(JSON), Some(project), Some(own)));
        assert!(!in_a_template_folder(Path::new("/repo/typst-templates/my-report/template.json"), Some(project), Some(own)));
        assert!(!in_a_template_folder(&own.join("a").join(JSON), None, None));
    }
}
