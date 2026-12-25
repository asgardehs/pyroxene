//! The folder browser's icons: which icon each file and folder gets, and drawing them. The icons
//! and the lists of names are the Material Icon Theme's (assets/icons/README.md); `tables.rs` is
//! made from the theme's lists by assets/icons/make_tables.py.

mod tables;

use egui::{ColorImage, Context, TextureHandle, TextureOptions};
use std::borrow::Cow;
use std::collections::HashMap;

/// Looks `key` up in one of the sorted tables.
fn find(table: &'static [(&'static str, &'static str)], key: &str) -> Option<&'static str> {
    table.binary_search_by(|(k, _)| (*k).cmp(key)).ok().map(|i| table[i].1)
}

/// The icon for a file, by its name, matched the way VS Code matches icon themes: the whole name
/// first ("readme.md", ".gitignore"), then the longest extension ("d.ts" before "ts"). Case doesn't
/// matter.
pub fn for_file(name: &str) -> &'static str {
    let name = name.to_lowercase();
    if let Some(icon) = find(tables::FILE_NAMES, &name) {
        return icon;
    }
    // every part after a dot, longest first: "a.d.ts" tries "d.ts", then "ts"; ".env" tries "env"
    let mut rest = name.as_str();
    while let Some(dot) = rest.find('.') {
        rest = &rest[dot + 1..];
        if let Some(icon) = find(tables::EXTENSIONS, rest) {
            return icon;
        }
    }
    "file"
}

/// The icon for a folder, by its name. The theme matches a name with or without the decoration
/// that tools add (".github", "_build", "-dist", "__pycache__"), whatever its case.
///
/// Pyroxene also looks past a number in front, as notes folders often have one to sort them
/// ("1-Projects", "3-Resources", "6-Archive"), so they get the same icon as "projects" and so on.
pub fn for_folder(name: &str) -> &'static str {
    let name = name.to_lowercase();
    folder_key(&name).or_else(|| folder_key(without_number(&name)?)).unwrap_or("folder")
}

/// The theme's folder lookup: the name as it is, then without its decoration.
fn folder_key(name: &str) -> Option<&'static str> {
    if let Some(icon) = find(tables::FOLDERS, name) {
        return Some(icon);
    }
    let bare = match name.strip_prefix("__").and_then(|n| n.strip_suffix("__")) {
        Some(inner) => inner,
        None => name.strip_prefix(['.', '_', '-'])?,
    };
    find(tables::FOLDERS, bare)
}

/// "1-projects" → "projects", "1.1-tool shed" → "tool shed", "01 notes" → "notes". None when the
/// name doesn't start with a number and a separator, or there's nothing after it.
fn without_number(name: &str) -> Option<&str> {
    if !name.starts_with(|c: char| c.is_ascii_digit()) {
        return None;
    }
    let after = name.trim_start_matches(|c: char| c.is_ascii_digit() || c == '.');
    let rest = after.trim_start_matches(['-', '_', ' ']);
    (rest.len() < after.len() && !rest.is_empty()).then_some(rest)
}

/// The path of the closed folder in every folder icon, and the open folder that replaces it. Both
/// are the theme's (`generateOpenFolderIcons.ts` and `folderGenerator.ts`).
const CLOSED_FOLDER: &str = "m6.922 3.768-.644-.536A1 1 0 0 0 5.638 3H2a1 1 0 0 0-1 1v8a1 1 0 0 0 1 1h12a1 1 0 0 0 1-1V5a1 1 0 0 0-1-1H7.562a1 1 0 0 1-.64-.232";
const OPEN_FOLDER: &str = "M14.483 6H4.721a1 1 0 0 0-.949.684L2 12V5h12a1 1 0 0 0-1-1H7.562a1 1 0 0 1-.64-.232l-.644-.536A1 1 0 0 0 5.638 3H2a1 1 0 0 0-1 1v8a1 1 0 0 0 1 1h11l2.403-5.606A1 1 0 0 0 14.483 6";

/// A folder icon drawn open: the same icon with its folder path swapped for the open one, as the
/// theme's own build does. None if the icon has no closed-folder path to swap.
fn open_folder(svg: &[u8]) -> Option<Vec<u8>> {
    let text = std::str::from_utf8(svg).ok()?;
    text.contains(CLOSED_FOLDER).then(|| text.replacen(CLOSED_FOLDER, OPEN_FOLDER, 1).into_bytes())
}

/// The SVG to draw: the light version on a light background when the theme has one, and the open
/// version of an open folder.
fn svg_for(icon: &str, open: bool, light: bool) -> Option<Cow<'static, [u8]>> {
    let svg = light.then(|| tables::svg(&format!("{icon}_light"))).flatten().or_else(|| tables::svg(icon))?;
    if open {
        open_folder(svg).map(Cow::Owned)
    } else {
        Some(Cow::Borrowed(svg))
    }
}

/// Draws an SVG into a square image `px` pixels wide.
pub(crate) fn rasterize(svg: &[u8], px: u32) -> Option<ColorImage> {
    use resvg::{tiny_skia, usvg};
    let tree = usvg::Tree::from_data(svg, &usvg::Options::default()).ok()?;
    let mut pixmap = tiny_skia::Pixmap::new(px, px)?;
    let size = tree.size();
    let scale = px as f32 / size.width().max(size.height());
    resvg::render(&tree, tiny_skia::Transform::from_scale(scale, scale), &mut pixmap.as_mut());
    Some(ColorImage::from_rgba_premultiplied([px as usize, px as usize], pixmap.data()))
}

/// The icons as textures, each drawn the first time it's needed at a given size, so they stay sharp
/// at any display scaling. An icon that can't be drawn is remembered as None, not tried every frame.
#[derive(Default)]
pub struct Textures {
    made: HashMap<(&'static str, bool, bool, u32), Option<TextureHandle>>,
}

impl Textures {
    /// The texture for `icon`, `px` pixels wide, open (folders) and for a light background or not.
    pub fn get(&mut self, ctx: &Context, icon: &'static str, open: bool, light: bool, px: u32) -> Option<&TextureHandle> {
        self.made
            .entry((icon, open, light, px))
            .or_insert_with(|| {
                let image = rasterize(&svg_for(icon, open, light)?, px)?;
                Some(ctx.load_texture(format!("file-icon/{icon}/{open}/{light}/{px}"), image, TextureOptions::LINEAR))
            })
            .as_ref()
    }

    /// The icons made so far, as (icon, open, texture), for tests of what got drawn.
    #[cfg(test)]
    pub fn made(&self) -> Vec<(&'static str, bool, egui::TextureId)> {
        let mut v: Vec<_> = self.made.iter().filter_map(|((icon, open, ..), t)| Some((*icon, *open, t.as_ref()?.id()))).collect();
        v.sort_by_key(|(icon, open, _)| (*icon, *open));
        v
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_get_their_icons_by_name_then_extension() {
        for (name, icon) in [
            ("2026-12-08.md", "markdown"),
            ("README.md", "readme"),
            ("CLAUDE.md", "claude"),
            ("LICENSE", "license"),
            (".gitignore", "git"),
            ("pyproject.toml", "python-misc"),
            ("uv.lock", "uv"),
            ("Cargo.toml", "toml"),
            ("Paint DOE matrix v2.xlsx", "table"),
            ("dailylab_setup.py", "python"),
            ("report.typ", "typst"),
            ("notes.txt", "document"),
            ("NOTES.MD", "markdown"),
            ("types.d.ts", "typescript"),
            ("site.ts.map", "json"),
        ] {
            assert_eq!(for_file(name), icon, "{name}");
        }
    }

    #[test]
    fn unknown_files_get_the_plain_icon() {
        for name in ["data.xyz", "Makefile.unknownext", "noextension", "", "."] {
            assert_eq!(for_file(name), "file", "{name:?}");
        }
    }

    #[test]
    fn folders_match_with_or_without_decoration() {
        for (name, icon) in [
            ("docs", "folder-docs"),
            ("Docs", "folder-docs"),
            (".github", "folder-github"),
            (".git", "folder-git"),
            (".vscode", "folder-vscode"),
            (".claude", "folder-claude"),
            (".venv", "folder-environment"),
            ("__pycache__", "folder-python"),
            (".pytest_cache", "folder-python"),
            ("_src", "folder-src"),
            ("-src", "folder-src"),
        ] {
            assert_eq!(for_folder(name), icon, "{name}");
        }
    }

    #[test]
    fn numbered_notes_folders_look_past_the_number() {
        for (name, icon) in [
            ("1-Projects", "folder-project"),
            ("3-Resources", "folder-resource"),
            ("6-Archive", "folder-archive"),
            ("2-Notes", "folder-docs"),
            ("01 Notes", "folder-docs"),
            ("1.1_docs", "folder-docs"),
        ] {
            assert_eq!(for_folder(name), icon, "{name}");
        }
    }

    #[test]
    fn other_folders_get_the_plain_icon() {
        // a date isn't a number in front; "7-Tasks" has no icon of its own; an empty name
        for name in ["2026-12-08", "7-Tasks", "1.1-Tool Shed Standards", ".ruff_cache", "1-", "__", ""] {
            assert_eq!(for_folder(name), "folder", "{name:?}");
        }
    }

    #[test]
    fn number_prefix() {
        assert_eq!(without_number("1-projects"), Some("projects"));
        assert_eq!(without_number("1.1-tool shed"), Some("tool shed"));
        assert_eq!(without_number("01 notes"), Some("notes"));
        assert_eq!(without_number("2026"), None);
        assert_eq!(without_number("1-"), None);
        assert_eq!(without_number("projects"), None);
    }

    #[test]
    fn the_tables_are_sorted_without_repeats() {
        for table in [tables::FILE_NAMES, tables::EXTENSIONS, tables::FOLDERS] {
            assert!(table.windows(2).all(|w| w[0].0 < w[1].0), "a table isn't sorted, or has a name twice");
        }
    }

    #[test]
    fn every_icon_in_the_tables_exists() {
        let named = tables::FILE_NAMES.iter().chain(tables::EXTENSIONS).chain(tables::FOLDERS).map(|(_, icon)| *icon);
        for icon in named.chain(["file", "folder"]) {
            assert!(tables::svg(icon).is_some(), "no SVG for {icon}");
        }
    }

    #[test]
    fn every_icon_draws() {
        for icon in tables::ALL {
            let image = rasterize(tables::svg(icon).unwrap(), 16).unwrap_or_else(|| panic!("{icon} didn't draw"));
            assert!(image.pixels.iter().any(|p| p.a() > 0), "{icon} drew nothing");
        }
    }

    #[test]
    fn every_folder_icon_opens() {
        for icon in tables::ALL.iter().filter(|i| **i == "folder" || i.starts_with("folder-")) {
            let open = svg_for(icon, true, false).unwrap_or_else(|| panic!("{icon} has no open version"));
            assert_ne!(open.as_ref(), tables::svg(icon).unwrap(), "{icon}");
            assert!(rasterize(&open, 16).is_some(), "{icon} didn't draw open");
        }
    }

    #[test]
    fn light_versions_are_used_on_light_backgrounds() {
        assert_eq!(svg_for("toml", false, true).unwrap().as_ref(), tables::svg("toml_light").unwrap());
        assert_eq!(svg_for("toml", false, false).unwrap().as_ref(), tables::svg("toml").unwrap());
        // no light version: the usual one
        assert_eq!(svg_for("markdown", false, true).unwrap().as_ref(), tables::svg("markdown").unwrap());
    }

    #[test]
    fn textures_are_made_once_per_size() {
        let ctx = Context::default();
        let _ = ctx.run_ui(egui::RawInput::default(), |_| {});
        let mut t = Textures::default();
        let first = t.get(&ctx, "markdown", false, false, 16).unwrap().id();
        assert_eq!(t.get(&ctx, "markdown", false, false, 16).unwrap().id(), first);
        assert_ne!(t.get(&ctx, "markdown", false, false, 20).unwrap().id(), first);
        assert!(t.get(&ctx, "no-such-icon", false, false, 16).is_none());
    }
}
