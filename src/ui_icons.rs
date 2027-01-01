//! The window chrome's line icons: the toolbar, the tool strip, the tabs' buttons and the status bar.
//! They are Lucide's (assets/ui/README.md), drawn in white and tinted when painted, so one texture
//! serves every colour. The folder browser's coloured file icons are `file_icons.rs`, not these.

use egui::{Color32, Context, Rect, TextureHandle, TextureOptions, Ui, Vec2};
use std::collections::HashMap;

macro_rules! icons {
    ($($name:literal),* $(,)?) => {
        /// Every icon by its Lucide name, sorted by name.
        const ICONS: &[(&str, &[u8])] = &[$(($name, include_bytes!(concat!("../assets/ui/", $name, ".svg")))),*];
    };
}

icons![
    "a-arrow-down",
    "bookmark",
    "chevron-down",
    "chevron-right",
    "code",
    "columns-2",
    "ellipsis",
    "eye",
    "eye-off",
    "folder",
    "folder-input",
    "folder-open",
    "git-branch",
    "git-commit-horizontal",
    "globe",
    "heading-1",
    "heading-2",
    "heading-3",
    "heading-4",
    "heading-5",
    "image",
    "italic",
    "letter-b",
    "link",
    "list",
    "list-checks",
    "list-ordered",
    "list-tree",
    "locate",
    "maximize",
    "menu",
    "moon",
    "panel-left-close",
    "plus",
    "presentation",
    "quote",
    "refresh-cw",
    "rotate-ccw-clock",
    "search",
    "settings",
    "spell-check",
    "square-code",
    "strikethrough",
    "sun",
    "table",
    "video",
    "x",
];

fn svg(name: &str) -> Option<&'static [u8]> {
    ICONS.binary_search_by(|(n, _)| (*n).cmp(name)).ok().map(|i| ICONS[i].1)
}

/// The icon in white: Lucide draws with `currentColor`, which is set here instead of by CSS.
fn white(svg: &[u8]) -> Vec<u8> {
    String::from_utf8_lossy(svg).replace("currentColor", "#ffffff").into_bytes()
}

#[derive(Default)]
pub struct Textures {
    made: HashMap<(&'static str, u32), Option<TextureHandle>>,
}

impl Textures {
    /// The icon drawn `px` pixels square, made the first time it's asked for.
    pub fn get(&mut self, ctx: &Context, name: &'static str, px: u32) -> Option<&TextureHandle> {
        self.made
            .entry((name, px))
            .or_insert_with(|| {
                let image = crate::file_icons::rasterize(&white(svg(name)?), px)?;
                Some(ctx.load_texture(format!("ui-icon/{name}/{px}"), image, TextureOptions::LINEAR))
            })
            .as_ref()
    }

    /// Paints the icon `size` points square, centred on `center`, in `color`. It's drawn for this
    /// screen's pixels and placed on whole pixels so its thin lines stay sharp.
    pub fn paint(&mut self, ui: &Ui, name: &'static str, center: egui::Pos2, size: f32, color: Color32) {
        let ppp = ui.ctx().pixels_per_point();
        let snap = |v: f32| (v * ppp).round() / ppp;
        let min = egui::pos2(snap(center.x - size / 2.0), snap(center.y - size / 2.0));
        if let Some(tex) = self.get(ui.ctx(), name, (size * ppp).round() as u32) {
            let uv = Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
            ui.painter().image(tex.id(), Rect::from_min_size(min, Vec2::splat(size)), uv, color);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_icons_are_sorted_so_they_can_be_found() {
        assert!(ICONS.windows(2).all(|w| w[0].0 < w[1].0), "keep the icons! list sorted by name");
    }

    #[test]
    fn every_icon_draws() {
        for (name, data) in ICONS {
            let image = crate::file_icons::rasterize(&white(data), 32).unwrap_or_else(|| panic!("{name} didn't draw"));
            assert!(image.pixels.iter().any(|p| p.a() > 0), "{name} drew nothing");
        }
    }

    /// Icons nothing draws only make the program bigger. This looks for each name in the code that
    /// draws the chrome, without its tests, whose strings can match a short name by chance.
    #[test]
    fn every_icon_is_used() {
        let drawing: String = [include_str!("app_ui.rs"), include_str!("app_main.rs")]
            .iter()
            .map(|src| src.split("#[cfg(test)]").next().unwrap_or_default())
            .collect();
        let unused: Vec<&str> = ICONS.iter().map(|(n, _)| *n).filter(|n| !drawing.contains(&format!("\"{n}\""))).collect();
        assert!(unused.is_empty(), "remove these from the icons! list and assets/ui, or use them: {unused:?}");
    }

    #[test]
    fn unknown_icons_are_none() {
        assert!(svg("no-such-icon").is_none());
    }
}
