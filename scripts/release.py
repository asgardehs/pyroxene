#!/usr/bin/env python3
"""Makes the downloads and the text of a release, for .github/workflows/release.yml.

    scripts/release.py check v1.0.0              is this version ready to be released?
    scripts/release.py package windows <program> pack the program, into target/package/
    scripts/release.py package linux <program>
    scripts/release.py notes                     print the release page's text

It works on Python 3.9 and with nothing else installed, because the Linux build runs on an old system.
"""

import io
import re
import sys
import tarfile
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
OUT = ROOT / "target" / "package"

# What's in each download: the name there, the file here, and whether it can be run.
BOTH = [
    ("LICENSE", "LICENSE", False),
    ("LICENSING.md", "LICENSING.md", False),
    ("THIRD-PARTY-LICENCES.html", "assets/notices/third-party.html", False),
]
CONTENTS = {
    "windows": [("README.txt", "assets/windows/README.txt", False), *BOTH],
    "linux": [
        ("README.txt", "assets/linux/README.txt", False),
        ("install.sh", "scripts/install-linux.sh", True),
        ("pyroxene.desktop", "assets/linux/pyroxene.desktop", False),
        ("pyroxene-icon-32.png", "assets/brand/pyroxene-icon-32.png", False),
        ("pyroxene-icon-256.png", "assets/brand/pyroxene-icon-256.png", False),
        *BOTH,
    ],
}

INSTALL = """\
## Install

**Windows:** download `{windows}`, unpack it, and open `pyroxene.exe` in the folder.
Windows warns the first time ("Windows protected your PC"), because this version isn't signed yet. Choose
**More info**, then **Run anyway**.

**Linux:** download `{linux}`, unpack it, and run `./install.sh` in the folder. It needs a system from 2022
or later (glibc 2.34) on an Intel or AMD processor.

`README.txt` in each download says how to update and uninstall. `SHA256SUMS` has the checksums, and
`gh attestation verify <file> --repo asgardehs/pyroxene` shows that a download was built from this code.
"""


def version() -> str:
    found = re.search(r'^version = "(.*)"$', (ROOT / "Cargo.toml").read_text(encoding="utf-8"), re.M)
    return found[1] if found else sys.exit("Cargo.toml has no version")


def folder(system: str) -> str:
    return f"pyroxene-{version()}-{system}-x86_64"


def archive(system: str) -> str:
    return folder(system) + (".zip" if system == "windows" else ".tar.gz")


def changes() -> "tuple[str, str]":
    """What CHANGELOG.md says after this version's number, and its changes."""
    text = (ROOT / "CHANGELOG.md").read_text(encoding="utf-8")
    found = re.search(rf"^## {re.escape(version())}(?: \(([^)\n]*)\))?\n(.*?)(?=^## |\Z)", text, re.M | re.S)
    return (found[1] or "", found[2].strip()) if found else sys.exit(f"CHANGELOG.md has nothing about {version()}")


def check(tag: str) -> None:
    # the check for a new version (src/update.rs) only understands tags like this
    if not re.fullmatch(r"v\d+\.\d+\.\d+", tag):
        sys.exit(f"{tag} isn't a version like v1.2.3")
    if tag != f"v{version()}":
        sys.exit(f"The tag is {tag}, but Cargo.toml says {version()}")
    if not re.fullmatch(r"\d{4}-\d\d-\d\d", changes()[0]):
        sys.exit(f"CHANGELOG.md needs the date after {version()}: ## {version()} (2027-01-31)")
    print(f"Pyroxene {version()} can be released")


def package(system: str, program: Path) -> None:
    inside = folder(system)
    name = "pyroxene.exe" if system == "windows" else "pyroxene"
    files = [(name, program.read_bytes(), True)]
    for to, source, runs in CONTENTS[system]:
        data = (ROOT / source).read_bytes()
        if system == "windows" and not source.endswith((".html", ".png")):
            data = data.replace(b"\r\n", b"\n").replace(b"\n", b"\r\n")
        files.append((to, data, runs))

    OUT.mkdir(parents=True, exist_ok=True)
    out = OUT / archive(system)
    if system == "windows":
        with zipfile.ZipFile(out, "w", zipfile.ZIP_DEFLATED, compresslevel=9) as z:
            for to, data, _ in files:
                z.writestr(f"{inside}/{to}", data)
    else:
        with tarfile.open(out, "w:gz", compresslevel=9) as t:
            for to, data, runs in files:
                entry = tarfile.TarInfo(f"{inside}/{to}")
                entry.size, entry.mode, entry.mtime = len(data), 0o755 if runs else 0o644, int(program.stat().st_mtime)
                t.addfile(entry, io.BytesIO(data))
    print(f"{out.relative_to(ROOT)}: {out.stat().st_size / 1e6:.0f} MB")


def notes() -> None:
    # the changelog's own headings are a level below this page's
    text = INSTALL.format(windows=archive("windows"), linux=archive("linux")) + "\n## What's new\n\n" + changes()[1]
    # GitHub shows every line break on a release's page, so a paragraph or list item goes on one line
    print(re.sub(r"(?<=[^\n])\n(?!\n|#|- ) *", " ", text))


def main() -> None:
    args = sys.argv[1:]
    if len(args) == 2 and args[0] == "check":
        check(args[1])
    elif len(args) == 3 and args[0] == "package" and args[1] in CONTENTS:
        package(args[1], Path(args[2]))
    elif args == ["notes"]:
        notes()
    else:
        sys.exit(__doc__)


if __name__ == "__main__":
    main()
