"""Writes src/file_icons/tables.rs: which file names, extensions and folder names get which icon.

    python assets/icons/make_tables.py <checkout of vscode-material-icon-theme>

The lists come from the Material Icon Theme's src/core/icons/fileIcons.ts and folderIcons.ts, read
with the theme's own rules (its src/core/generator/):

- Each icon's names are written into one map in order, so a later icon replaces an earlier one.
- Icons tied to an icon pack (`enabledFor`) count only for the theme's default pack, Angular.
- Folders use the "specific" folder theme, the theme's default.

Only names whose icon is in assets/icons are kept: any other name falls back to the plain file or
folder icon, as it should. Every .svg in assets/icons is embedded, so to add an icon, copy its .svg
from the theme's icons/ folder and run this again.
"""

import os
import re
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
OUT = os.path.join(HERE, "..", "..", "src", "file_icons", "tables.rs")


def objects(text):
    """Every `{ name: '...', ... }` object in the theme's TypeScript, as (name, its text)."""
    out = []
    for m in re.finditer(r"\{\s*name: '([^']+)'", text):
        depth = 0
        for j in range(m.start(), len(text)):
            depth += {"{": 1, "}": -1}.get(text[j], 0)
            if depth == 0:
                out.append((m.group(1), text[m.start() : j + 1]))
                break
    return out


def strings(body, key):
    m = re.search(key + r":\s*\[(.*?)\]", body, re.S)
    return re.findall(r"'([^']*)'", m.group(1)) if m else []


def counts(body):
    pack = re.search(r"enabledFor:\s*\[(.*?)\]", body, re.S)
    if pack and "IconPack.Angular" not in pack.group(1):
        return False
    return re.search(r"disabled:\s*true", body) is None


def read(theme, path):
    with open(os.path.join(theme, path), encoding="utf-8") as f:
        return f.read()


def main(theme):
    svgs = sorted(f[:-4] for f in os.listdir(HERE) if f.endswith(".svg"))
    have = set(svgs)

    names, exts, dirs = {}, {}, {}
    for icon, body in objects(read(theme, "src/core/icons/fileIcons.ts")):
        if counts(body):
            for e in strings(body, "fileExtensions"):
                exts[e.lower()] = icon
            for n in strings(body, "fileNames"):
                names[n.lower()] = icon
    folders = read(theme, "src/core/icons/folderIcons.ts")
    folders = folders[: folders.index("name: 'classic'")]  # the "specific" theme comes first
    for icon, body in objects(folders):
        if counts(body):
            for n in strings(body, "folderNames"):
                dirs[n.lower()] = icon

    lines = [
        "//! Made by assets/icons/make_tables.py from the Material Icon Theme's lists. Run it again",
        "//! rather than editing this by hand. Every table is sorted, for binary search.",
        "",
    ]

    def table(name, what, d):
        rows = sorted((k, v) for k, v in d.items() if v in have)
        lines.append(f"/// {what}")
        lines.append(f"pub(super) const {name}: &[(&str, &str)] = &[")
        lines.extend(f'    ("{k}", "{v}"),' for k, v in rows)
        lines.append("];")
        lines.append("")

    table("FILE_NAMES", "Whole file names, in lower case.", names)
    table("EXTENSIONS", "File extensions, in lower case, without the dot. Some have two parts (\"d.ts\").", exts)
    table("FOLDERS", "Folder names, in lower case, without decoration (see `file_icons::folder_key`).", dirs)

    lines.append("/// The SVG of every icon in assets/icons, by name.")
    lines.append("pub(super) fn svg(name: &str) -> Option<&'static [u8]> {")
    lines.append("    Some(match name {")
    lines.extend(f'        "{s}" => include_bytes!("../../assets/icons/{s}.svg"),' for s in svgs)
    lines.append("        _ => return None,")
    lines.append("    })")
    lines.append("}")
    lines.append("")
    lines.append("#[cfg(test)]")
    lines.append("pub(super) const ALL: &[&str] = &[")
    lines.extend(f'    "{s}",' for s in svgs)
    lines.append("];")

    os.makedirs(os.path.dirname(OUT), exist_ok=True)
    with open(OUT, "w", encoding="utf-8", newline="\n") as f:
        f.write("\n".join(lines) + "\n")
    print(f"{OUT}: {len(svgs)} icons")


if __name__ == "__main__":
    if len(sys.argv) != 2:
        sys.exit(__doc__)
    main(sys.argv[1])
