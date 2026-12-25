//! Colours for the window chrome, the editor themes and the preview themes.
//! The window uses the person's own Nótt (dark) & Dagr (light) palette
//! (https://asgardehs.github.io/docs/theme/): surface layers for the chrome,
//! functional colours for status and focus, and the editor palette for text.

use egui::Color32;

pub const fn hex(v: u32) -> Color32 {
    Color32::from_rgb(((v >> 16) & 0xff) as u8, ((v >> 8) & 0xff) as u8, (v & 0xff) as u8)
}

#[derive(Clone, Copy)]
pub struct Chrome {
    pub dark: bool,
    pub sidebar_bg: Color32,
    pub sidebar_strip: Color32,
    pub sidebar_header: Color32,
    pub main_bg: Color32,
    pub text: Color32,
    pub text_dim: Color32,
    #[expect(dead_code, reason = "part of the palette, not used yet")]
    pub text_faint: Color32,
    pub link: Color32,
    #[expect(dead_code, reason = "part of the palette, not used since the active tab took the focus colour")]
    pub accent: Color32,
    pub input_bg: Color32,
    pub border: Color32,
    pub ok_green: Color32,
    pub error_red: Color32,
    /// The window's backdrop, which the islands (the sidebar and the editor) sit on.
    pub frame: Color32,
    /// The islands' own fill, and their hairline edge.
    pub island: Color32,
    pub island_border: Color32,
}

/// How round the islands' corners are, and the gap between them, in points.
pub const ISLAND_RADIUS: u8 = 10;
pub const ISLAND_GAP: f32 = 6.0;

/// Accent colours of the palette (editor tokens), used for icons in the chrome.
#[derive(Clone, Copy)]
pub struct Accents {
    pub red: Color32,
    pub orange: Color32,
    pub yellow: Color32,
    pub green: Color32,
    pub cyan: Color32,
    pub purple: Color32,
    #[expect(dead_code, reason = "part of the palette, not used yet")]
    pub pink: Color32,
}

pub fn accents(dark: bool) -> Accents {
    if dark {
        Accents {
            red: hex(0xE35F5B),
            orange: hex(0xE8A25C),
            yellow: hex(0xE6DC82),
            green: hex(0x8DC776),
            cyan: hex(0x6EB8D6),
            purple: hex(0xA692D6),
            pink: hex(0xDE80A4),
        }
    } else {
        Accents {
            red: hex(0xB53D3A),
            orange: hex(0x8F5C18),
            yellow: hex(0x6E601A),
            green: hex(0x3A6525),
            cyan: hex(0x2B6A8A),
            purple: hex(0x5B4A9E),
            pink: hex(0xA84272),
        }
    }
}

pub struct ChromeExtra {
    pub focus: Color32,
    pub warning: Color32,
    pub selection: Color32,
    pub hover: Color32,
}

/// A callout's colour, from the Nótt (dark) or Dagr (light) accents. The types are grouped the same
/// way as `md2typ.py`'s `CALLOUTS`: note and info, tip and success, then caution, warning and danger.
pub fn callout_color(kind: crate::callout::Kind, dark: bool) -> Color32 {
    use crate::callout::Kind;
    let a = accents(dark);
    match kind {
        Kind::Note | Kind::Info => a.cyan,
        Kind::Tip | Kind::Success => a.green,
        Kind::Caution => a.yellow,
        Kind::Warning => a.orange,
        Kind::Danger => a.red,
    }
}

/// Selected text in a field, as (background, text). egui also draws the edge of the field being typed in
/// with the text's colour, so it's a purple. In the dark theme the focus colour itself is too dark to read
/// as text, so there it's the accent.
pub fn field_selection(dark: bool) -> (Color32, Color32) {
    let x = chrome_extra(dark);
    if dark { (chrome(dark).sidebar_header, accents(dark).purple) } else { (x.selection, x.focus) }
}

pub fn chrome_extra(dark: bool) -> ChromeExtra {
    if dark {
        ChromeExtra { focus: hex(0x6B52B8), warning: hex(0xA88714), selection: hex(0x3D4457), hover: hex(0x30374A) }
    } else {
        ChromeExtra { focus: hex(0x4F3B95), warning: hex(0x8C6E0E), selection: hex(0xC9D1DF), hover: hex(0xD2CEC0) }
    }
}

pub fn chrome(dark: bool) -> Chrome {
    if dark {
        // Nótt surface layers
        Chrome {
            dark,
            sidebar_bg: hex(0x161B26),
            sidebar_strip: hex(0x0C0F16),
            sidebar_header: hex(0x242A3B),
            main_bg: hex(0x1A1F2E),
            text: hex(0xE6E4DA),
            text_dim: hex(0x757C90),
            text_faint: hex(0x30374A),
            link: hex(0x6EB8D6),
            accent: hex(0x2E7AB5),
            input_bg: hex(0x0C0F16),
            border: hex(0x30374A),
            ok_green: hex(0x3E8855),
            error_red: hex(0xC74A35),
            frame: hex(0x0C0F16),
            island: hex(0x1A1F2E),
            island_border: hex(0x242A3B),
        }
    } else {
        // Dagr surface layers
        Chrome {
            dark,
            sidebar_bg: hex(0xEDE9DB),
            sidebar_strip: hex(0xD2CEC0),
            sidebar_header: hex(0xE6E1D1),
            main_bg: hex(0xF5F1E4),
            text: hex(0x1F2330),
            text_dim: hex(0x6B6A58),
            text_faint: hex(0xBCB8AB),
            link: hex(0x1A5B8F),
            accent: hex(0x1A5B8F),
            input_bg: hex(0xFBF8EC),
            border: hex(0xBCB8AB),
            ok_green: hex(0x2A6E3F),
            error_red: hex(0xA0351F),
            frame: hex(0xE6E1D1),
            island: hex(0xF5F1E4),
            island_border: hex(0xD2CEC0),
        }
    }
}

/// An editor theme's colours for code (`code_colours.rs`). Comments take the theme's `quote` colour and
/// strings its `code` colour, which every theme here already uses for them. In Nótt and Dagr each part
/// has the colour the palette's own page gives it (https://asgardehs.github.io/docs/theme/). The page
/// doesn't name YAML and TOML keys, so they get its colour for tags.
#[derive(Clone, Copy)]
pub struct Syntax {
    pub keyword: Color32,
    pub function: Color32,
    /// types and classes
    pub kind: Color32,
    /// keys in YAML and TOML
    pub key: Color32,
    /// numbers, and constants such as `true`
    pub number: Color32,
    /// Python's `self`
    pub this: Color32,
    pub decorator: Color32,
    /// whether comments and `self` are slanted
    pub italics: bool,
}

#[derive(Clone, Copy)]
pub struct EditorTheme {
    pub name: &'static str,
    pub dark: bool,
    pub bg: Color32,
    pub fg: Color32,
    pub heading: Color32,
    pub strong: Color32,
    pub emphasis: Color32,
    pub code: Color32,
    pub link: Color32,
    pub quote: Color32,
    pub list: Color32,
    pub markup: Color32,
    pub syntax: Syntax,
    pub active_line: Color32,
    pub selection: Color32,
    pub cursor: Color32,
}

pub const EDITOR_THEMES: &[EditorTheme] = &[
    EditorTheme {
        name: "Nótt",
        dark: true,
        bg: hex(0x1A1F2E),
        fg: hex(0xE6E4DA),
        heading: hex(0xA692D6),
        strong: hex(0xE8A25C),
        emphasis: hex(0xDE80A4),
        code: hex(0xE6DC82),
        link: hex(0x6EB8D6),
        quote: hex(0x757C90),
        list: hex(0xDE80A4),
        markup: hex(0x757C90),
        syntax: Syntax {
            keyword: hex(0xDE80A4),
            function: hex(0x8DC776),
            kind: hex(0x6EB8D6),
            key: hex(0x6EB8D6),
            number: hex(0xE8A25C),
            this: hex(0xA692D6),
            decorator: hex(0x757C90),
            italics: true,
        },
        active_line: hex(0x262C3F),
        selection: hex(0x3D4457),
        cursor: hex(0xE6E4DA),
    },
    EditorTheme {
        name: "Dagr",
        dark: false,
        bg: hex(0xF5F1E4),
        fg: hex(0x1F2330),
        heading: hex(0x5B4A9E),
        strong: hex(0x8F5C18),
        emphasis: hex(0xA84272),
        code: hex(0x6E601A),
        link: hex(0x2B6A8A),
        quote: hex(0x6B6A58),
        list: hex(0xA84272),
        markup: hex(0x6B6A58),
        syntax: Syntax {
            keyword: hex(0xA84272),
            function: hex(0x3A6525),
            kind: hex(0x2B6A8A),
            key: hex(0x2B6A8A),
            number: hex(0x8F5C18),
            this: hex(0x5B4A9E),
            decorator: hex(0x6B6A58),
            italics: true,
        },
        active_line: hex(0xEDE9DB),
        selection: hex(0xC9D1DF),
        cursor: hex(0x1F2330),
    },
    EditorTheme {
        name: "vscodedark",
        dark: true,
        bg: hex(0x1e1e1e),
        fg: hex(0xd4d4d4),
        heading: hex(0x569cd6),
        strong: hex(0x569cd6),
        emphasis: hex(0xc586c0),
        code: hex(0xce9178),
        link: hex(0x3794ff),
        quote: hex(0x6a9955),
        list: hex(0x6796e6),
        markup: hex(0x808080),
        syntax: Syntax {
            keyword: hex(0xc586c0),
            function: hex(0xdcdcaa),
            kind: hex(0x4ec9b0),
            key: hex(0x9cdcfe),
            number: hex(0xb5cea8),
            this: hex(0x569cd6),
            decorator: hex(0xdcdcaa),
            italics: false,
        },
        active_line: Color32::from_rgba_premultiplied(40, 40, 40, 255),
        selection: hex(0x264f78),
        cursor: hex(0xaeafad),
    },
    EditorTheme {
        name: "monokai",
        dark: true,
        bg: hex(0x272822),
        fg: hex(0xf8f8f2),
        heading: hex(0xa6e22e),
        strong: hex(0xfd971f),
        emphasis: hex(0xfd971f),
        code: hex(0xe6db74),
        link: hex(0x66d9ef),
        quote: hex(0x75715e),
        list: hex(0xf92672),
        markup: hex(0x75715e),
        syntax: Syntax {
            keyword: hex(0xf92672),
            function: hex(0xa6e22e),
            kind: hex(0x66d9ef),
            key: hex(0xf92672),
            number: hex(0xae81ff),
            this: hex(0xfd971f),
            decorator: hex(0xa6e22e),
            italics: false,
        },
        active_line: hex(0x3e3d32),
        selection: hex(0x49483e),
        cursor: hex(0xf8f8f0),
    },
    EditorTheme {
        name: "twilight",
        dark: true,
        bg: hex(0x141414),
        fg: hex(0xf7f7f7),
        heading: hex(0xcf6a4c),
        strong: hex(0xcda869),
        emphasis: hex(0xcda869),
        code: hex(0x8f9d6a),
        link: hex(0x7587a6),
        quote: hex(0x5f5a60),
        list: hex(0xf9ee98),
        markup: hex(0x5f5a60),
        syntax: Syntax {
            keyword: hex(0xcda869),
            function: hex(0xdad085),
            kind: hex(0x9b859d),
            key: hex(0xac885b),
            number: hex(0xcf6a4c),
            this: hex(0x7587a6),
            decorator: hex(0xdad085),
            italics: false,
        },
        active_line: hex(0x1f1f1f),
        selection: hex(0x313c45),
        cursor: hex(0xa7a7a7),
    },
    EditorTheme {
        name: "visualstudio",
        dark: false,
        bg: hex(0xffffff),
        fg: hex(0x000000),
        heading: hex(0x0000ff),
        strong: hex(0x0000a0),
        emphasis: hex(0x800080),
        code: hex(0xa31515),
        link: hex(0x0066cc),
        quote: hex(0x008000),
        list: hex(0x0451a5),
        markup: hex(0x808080),
        syntax: Syntax {
            keyword: hex(0x0000ff),
            function: hex(0x795e26),
            kind: hex(0x267f99),
            key: hex(0x0451a5),
            number: hex(0x098658),
            this: hex(0x0000ff),
            decorator: hex(0x795e26),
            italics: false,
        },
        active_line: hex(0xf2f6fb),
        selection: hex(0xadd6ff),
        cursor: hex(0x000000),
    },
    EditorTheme {
        name: "github",
        dark: false,
        bg: hex(0xffffff),
        fg: hex(0x24292e),
        heading: hex(0x005cc5),
        strong: hex(0x24292e),
        emphasis: hex(0x6f42c1),
        code: hex(0x032f62),
        link: hex(0x0366d6),
        quote: hex(0x6a737d),
        list: hex(0xe36209),
        markup: hex(0x959da5),
        syntax: Syntax {
            keyword: hex(0xd73a49),
            function: hex(0x6f42c1),
            kind: hex(0x6f42c1),
            key: hex(0x22863a),
            number: hex(0x005cc5),
            this: hex(0x005cc5),
            decorator: hex(0x6f42c1),
            italics: false,
        },
        active_line: hex(0xf6f8fa),
        selection: hex(0xc8e1ff),
        cursor: hex(0x24292e),
    },
];

pub fn editor_theme(name: &str) -> &'static EditorTheme {
    EDITOR_THEMES.iter().find(|t| t.name == name).unwrap_or(&EDITOR_THEMES[0])
}

#[derive(Clone, Copy)]
pub struct PreviewTheme {
    pub name: &'static str,
    /// picks the dark or light accents for callouts
    pub dark: bool,
    pub bg: Color32,
    pub text: Color32,
    pub heading: Color32,
    pub link: Color32,
    pub code_bg: Color32,
    pub inline_code_bg: Color32,
    pub border: Color32,
    pub quote_text: Color32,
    pub quote_bar: Color32,
    pub mark_bg: Color32,
    pub table_stripe: Color32,
}

pub const PREVIEW_THEMES: &[PreviewTheme] = &[
    PreviewTheme {
        name: "Nótt",
        dark: true,
        bg: hex(0x1A1F2E),
        text: hex(0xE6E4DA),
        heading: hex(0xA692D6),
        link: hex(0x6EB8D6),
        code_bg: hex(0x13171F),
        inline_code_bg: hex(0x30374A),
        border: hex(0x30374A),
        quote_text: hex(0x9298A8),
        quote_bar: hex(0xA692D6),
        mark_bg: hex(0x5C5530),
        table_stripe: hex(0x242A3B),
    },
    PreviewTheme {
        name: "Dagr",
        dark: false,
        bg: hex(0xF5F1E4),
        text: hex(0x1F2330),
        heading: hex(0x5B4A9E),
        link: hex(0x2B6A8A),
        code_bg: hex(0xEDE9DB),
        inline_code_bg: hex(0xE6E1D1),
        border: hex(0xD2CEC0),
        quote_text: hex(0x6B6A58),
        quote_bar: hex(0x5B4A9E),
        mark_bg: hex(0xEFE69D),
        table_stripe: hex(0xEDE9DB),
    },
    PreviewTheme {
        name: "Github Dark",
        dark: true,
        bg: hex(0x0d1117),
        text: hex(0xe6edf3),
        heading: hex(0xf0f6fc),
        link: hex(0x4493f8),
        code_bg: hex(0x161b22),
        inline_code_bg: hex(0x343941),
        border: hex(0x30363d),
        quote_text: hex(0x9198a1),
        quote_bar: hex(0x3d444d),
        mark_bg: hex(0x6b5a14),
        table_stripe: hex(0x151b23),
    },
    PreviewTheme {
        name: "Github",
        dark: false,
        bg: hex(0xffffff),
        text: hex(0x1f2328),
        heading: hex(0x1f2328),
        link: hex(0x0969da),
        code_bg: hex(0xf6f8fa),
        inline_code_bg: hex(0xeff1f3),
        border: hex(0xd1d9e0),
        quote_text: hex(0x59636e),
        quote_bar: hex(0xd1d9e0),
        mark_bg: hex(0xfff8c5),
        table_stripe: hex(0xf6f8fa),
    },
    PreviewTheme {
        name: "Blackout",
        dark: true,
        bg: hex(0x000000),
        text: hex(0xdddddd),
        heading: hex(0xf5a623),
        link: hex(0x6cb4ff),
        code_bg: hex(0x1a1a1a),
        inline_code_bg: hex(0x2a2a2a),
        border: hex(0x333333),
        quote_text: hex(0x999999),
        quote_bar: hex(0xf5a623),
        mark_bg: hex(0x5a4a00),
        table_stripe: hex(0x111111),
    },
    PreviewTheme {
        name: "Sepia",
        dark: false,
        bg: hex(0xf8f1e3),
        text: hex(0x433422),
        heading: hex(0x6b3e1f),
        link: hex(0x9c4a1a),
        code_bg: hex(0xefe5d0),
        inline_code_bg: hex(0xebdfc4),
        border: hex(0xd8c8a8),
        quote_text: hex(0x7a6650),
        quote_bar: hex(0xc9b48c),
        mark_bg: hex(0xf3dc8c),
        table_stripe: hex(0xf1e7d3),
    },
];

pub fn preview_theme(name: &str) -> &'static PreviewTheme {
    PREVIEW_THEMES.iter().find(|t| t.name == name).unwrap_or(&PREVIEW_THEMES[0])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preview_themes_say_whether_they_are_dark() {
        for t in PREVIEW_THEMES {
            let [r, g, b, _] = t.bg.to_array();
            let luma = 0.299 * r as f32 + 0.587 * g as f32 + 0.114 * b as f32;
            assert_eq!(t.dark, luma < 128.0, "{}", t.name);
        }
    }
}
