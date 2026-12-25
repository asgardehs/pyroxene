#!/usr/bin/env python3
"""Makes assets/notices/third-party.html: the licences of everything Pyroxene is built from.

    scripts/make-notices.py

Run it after Cargo.lock changes. A test (notices.rs) fails until it has been. It needs cargo-about:

    cargo install --locked --features cli cargo-about

cargo-about finds the crates in the program on Windows and Linux, and each one's licence. It stops at
a licence that isn't in about.toml, so a new one is looked at before it ships. This script adds what it
leaves out: NOTICE and COPYRIGHT files, the licences of fonts and other files inside crates, the icons in
assets/, and the texts in assets/notices/, which no crate supplies.
"""

import html
import json
import re
import subprocess
import sys
import tomllib
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
NOTICES = ROOT / "assets" / "notices"
PAGE = NOTICES / "third-party.html"

# Pyroxene's own copies of other people's work, and the texts no crate supplies.
OURS = [
    ("Font Awesome Free", ROOT / "assets/fonts/LICENSE-FontAwesome.txt"),
    ("Material Icon Theme", ROOT / "assets/icons/LICENSE-MaterialIconTheme.txt"),
    ("Lucide", ROOT / "assets/ui/LICENSE-Lucide.txt"),
]

# The texts in assets/notices/ copied from a crate or its project, and the version they were read at.
COPIED = {
    # its project's NOTICE file, which the crates leave out:
    # https://github.com/typst/typst/blob/v0.15.1/NOTICE
    "Typst": ("typst", "0.15.1"),
    # the licence written inside each font file (its name table), with the OFL's full text for Cantarell
    "Hack font": ("epaint_default_fonts", "0.34.3"),
    "Cantarell font": ("sctk-adwaita", "0.10.1"),
}

# The line in a standard licence text that's left for the authors' names.
BLANK = re.compile(r"^Copyright (?:\(c\) )?(?:<year> <(?:owner|copyright holders)>|YEAR by AUTHOR EMAIL)\.? *$", re.M | re.I)
# Files at the top of a crate that say more than its licence does.
TOP = re.compile(r"^(notices?|copyright|authors|third.?party.*)(\.\w+)?$", re.I)
# Licence files deeper in a crate, next to the fonts or code they're about.
NESTED = re.compile(r"(licen[cs]e|notice|^copying|^ofl)", re.I)
# Text, not code or data that happens to have such a name.
TEXT = {"", ".txt", ".md", ".lib", ".foxit"}
# Folders whose files aren't in the program.
NOT_SHIPPED = {"test", "tests", "example", "examples", "benches", "doc", "docs", "scripts", "images"}


def lock_hash() -> str:
    """The crates in Cargo.lock as one number (FNV-1a), which notices.rs works out the same way."""
    lock = tomllib.loads((ROOT / "Cargo.lock").read_text(encoding="utf-8"))
    crates = sorted(f"{p['name']} {p['version']}\n" for p in lock["package"] if p["name"] != "pyroxene")
    h = 0xCBF29CE484222325
    for b in "".join(crates).encode():
        h = ((h ^ b) * 0x100000001B3) % 2**64
    return f"{h:016x}"


def read(path: Path) -> str:
    return path.read_text(encoding="utf-8", errors="replace").replace("\r\n", "\n").strip()


def extras(folder: Path, own_text: bool) -> list[tuple[str, str]]:
    """The other files of a crate that have to be passed on. `own_text` is whether cargo-about found
    the crate's own licence file; without it, any at the top of the crate is taken too."""
    found = []
    for path in sorted(folder.rglob("*")):
        inside = path.relative_to(folder)
        if not path.is_file() or path.suffix.lower() not in TEXT and not path.name.startswith("LICENSE"):
            continue
        if path.suffix.lower() in {".rs", ".json", ".toml", ".svg"} or NOT_SHIPPED & {p.lower() for p in inside.parts[:-1]}:
            continue
        top = len(inside.parts) == 1
        if TOP.match(path.name) if top and own_text else (NESTED.search(path.name) or top and TOP.match(path.name)):
            text = read(path)
            if text:
                found.append((inside.as_posix(), text))
    return found


def block(title: str, text: str) -> str:
    return f"<details><summary>{title}</summary><pre>{html.escape(text)}</pre></details>\n"


def main() -> None:
    try:
        run = subprocess.run(
            ["cargo", "about", "generate", "--locked", "--offline", "--fail", "--format", "json"],
            cwd=ROOT, capture_output=True, text=True, encoding="utf-8",
        )
    except FileNotFoundError:
        sys.exit("cargo isn't installed")
    if run.returncode != 0:
        sys.exit(run.stderr + "\nThe notices weren't made. If a licence isn't in about.toml, check that it can go "
                 "into a program under the GPL version 3, then add it. If crates are missing, run cargo fetch.")
    about = json.loads(run.stdout)

    crates, texts, without_text = {}, [], set()
    for licence in about["licenses"]:
        users = [u["crate"] for u in licence["used_by"] if u["crate"]["name"] != "pyroxene"]
        if not users:
            continue
        for c in users:
            key = (c["name"], c["version"])
            crates.setdefault(key, (Path(c["manifest_path"]).parent, set()))[1].add(licence["id"])
            if licence["source_path"] is None:
                without_text.add(key)
        text = licence["text"].strip()
        if licence["source_path"] is None:
            # these crates name the licence without its text, so the standard one needs their authors
            holders = [f"Copyright (c) {', '.join(c['authors']) or 'the ' + c['name'] + ' authors'} ({c['name']})" for c in users]
            text = BLANK.sub(lambda _: "\n".join(dict.fromkeys(holders)), text)
            if re.search(r"<year>|<owner>|<copyright holders>|\bYEAR\b", text):
                sys.exit(f"The standard {licence['id']} text has a blank this script doesn't know (BLANK)")
        texts.append((licence["name"], [f"{c['name']} {c['version']}" for c in users], text))

    for name, crate in COPIED.items():
        if crate not in crates:
            sys.exit(f"{crate[0]} isn't at {crate[1]} any more: read its notices again for "
                     f"assets/notices/{name}.txt, then change COPIED in this script")

    rows = "".join(
        f'<tr><td><a href="https://crates.io/crates/{n}/{v}">{n}</a></td><td>{v}</td><td>{", ".join(sorted(ids))}</td></tr>\n'
        for (n, v), (_, ids) in sorted(crates.items())
    )
    ours = "".join(block(html.escape(name), read(path)) for name, path in OURS)
    ours += "".join(block(html.escape(p.stem), read(p)) for p in sorted(NOTICES.glob("*.txt")))
    inside: dict[str, list[str]] = {}
    for (n, v), (folder, _) in sorted(crates.items()):
        for name, text in extras(folder, (n, v) not in without_text):
            inside.setdefault(text, []).append(f"{n} {v}: {name}")
    more = "".join(block(html.escape(", ".join(names)), text) for text, names in inside.items())
    licences = "".join(
        block(f"{html.escape(name)} <small>{html.escape(', '.join(users))}</small>", text)
        for name, users, text in sorted(texts, key=lambda t: (t[0], t[1]))
    )

    page = f"""<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="cargo-lock" content="{lock_hash()}">
<title>Pyroxene: third-party licences</title>
<style>
:root {{ color-scheme: light dark; }}
body {{ font: 16px/1.5 system-ui, sans-serif; max-width: 60rem; margin: 2rem auto; padding: 0 1rem; }}
table {{ border-collapse: collapse; width: 100%; font-size: 0.9rem; }}
th, td {{ text-align: left; padding: 0.2rem 0.8rem 0.2rem 0; border-bottom: 1px solid #8884; }}
summary {{ cursor: pointer; padding: 0.25rem 0; overflow-wrap: anywhere; }}
small {{ opacity: 0.7; }}
pre {{ white-space: pre-wrap; overflow-wrap: anywhere; font-size: 0.8rem; padding: 0.8rem; background: #8881; }}
</style>
</head>
<body>
<h1>Third-party licences</h1>
<p>Pyroxene is free software under the GNU General Public License, version 3 or later. It's built from the
work of many other people, listed here with the licences they chose. Thank you to all of them.</p>
<p>Each crate's name links to its page, where its source code is. That includes the crates under the Mozilla
Public License 2.0, which Pyroxene uses unchanged.</p>
<h2>Icons, fonts and texts</h2>
{ours}<h2>Rust crates</h2>
<p>The {len(crates)} crates in Pyroxene for Windows and Linux.</p>
<table>
<tr><th>Crate</th><th>Version</th><th>Licence</th></tr>
{rows}</table>
<h2>The crates' licences</h2>
{licences}<h2>Notices inside the crates</h2>
<p>For fonts, tables and code from elsewhere that a crate carries.</p>
{more}</body>
</html>
"""
    # a path from this computer has no place in it
    if str(Path.home()) in page:
        sys.exit("The page has a path from this computer in it")
    PAGE.write_text(page, encoding="utf-8", newline="\n")
    print(f"{PAGE.relative_to(ROOT)}: {len(crates)} crates, {len(texts)} licence texts, {len(inside)} other notices")


if __name__ == "__main__":
    main()
