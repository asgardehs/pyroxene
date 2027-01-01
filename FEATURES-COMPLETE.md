# Pyroxene Features: Complete

What's finished, moved word for word out of [FEATURES.md](FEATURES.md), which has what's still to do.
It's kept because it says how and why each part was made, and what was tried. Sections have the same
numbers in both files, so "FEATURES.md 2b" in the code or a document is section 2b here. Line numbers,
and what "today" means, are from when each part was written.

## Suggested order

| Step | What you get | Builds | Why this order |
|---|---|---|---|
| 1. Callouts | Obsidian-style callouts in the preview and HTML | callout detection shared by every output | Small, and the Typst writer needs it |
| 2a–c. Typst writer, template import and export | `md2typ.py`, built in, compiled with your `typst` command | Markdown → Typst with no knowledge of any one template, and an import that works out what a template needs | Replaces your script. 2a needs **no new dependencies**; the import adds the `typst-syntax` parser |
| 2d–e. Live document preview | The PDF updates as you type | the `typst` crate inside Pyroxene | The main feature's payoff |
| 6. Spelling and grammar (Harper) | Done: spelling and grammar on every system | — | The pulldown-cmark 0.13 upgrade in §4 removes a duplicate dependency |
| 7. Line numbers | A line-number gutter in the editor, on or off | a gutter drawn from the editor's laid-out rows | Small and independent; can be done any time |

## v1: what 1.0 needs

### Already planned: do these as written there

| Item | Where | Why it's needed for 1.0 |
|---|---|---|
| Wikilinks, all three forms: **done 2026-12-23** | §4 (pulldown-cmark 0.13) | The notes already use them |
| Backlinks panel, refreshed by itself: **done 2026-12-23** | §4b, part 1 | "Which notes point here?" is how linked notes are followed |
| Renaming a note offers to update its links: **done 2026-12-23** | §4b follow-on, with V1.2 below | Rename arrives with V1.2, and with wikilinks in 1.0 a rename must not break them silently (§9's "Trust" row) |
| Quick switcher (Ctrl+P): **done 2026-12-23** | §9a | Small, and used constantly |
| Search across the project (Ctrl+Shift+F): **done 2026-12-23** | §9b | The main way notes are found |
| Note templates: **done 2026-12-24** | §9c | Every new note starts in the right shape |
| Links in front matter (`related`): **done 2026-12-23** | §9e | Goes with §4: one resolver for both |
| Typst packages when offline: **done 2026-12-24** | §2d, the "Packages" item | A report that fails to build with no clear reason, on a train, breaks the "finished document" promise |

### New for 1.0

#### V1.1 Crash recovery for unsaved text

Saves were already all-or-nothing, but text that was never saved was lost if Pyroxene crashed or the
machine lost power. That was the one gap left in DESIGN.md's "Your text is never lost".

- [x] **Keep a recovery copy** of every tab with unsaved changes, untitled tabs included, in
      `<data dir>/Pyroxene/recovery/`: the text, plus a small JSON file with the tab's path (or
      none), line endings and the file's time and size as last read. Always through `write_atomic`.
      Done 2026-12-22 (`src/recovery.rs`): written after a 2 s pause in typing, and at least every
      20 s without one. It compares the text itself instead of using `last_edit`, which commands
      such as Bold and Undo don't set. The copy's own modified time says when it was written.
- [x] **Delete the copy** when the tab is saved, or closed with "Don't save". A clean exit
      leaves the recovery folder empty.
- [x] **On start, if copies are there,** a dialog lists them (file name, time, first line) with
      Restore and Discard for each. A restored tab opens with unsaved changes, so nothing is
      written over the file on disk until you save. If that file changed since the copy was made,
      the dialog says so, and saving asks first. Discard takes two clicks. "Decide Later" keeps
      the copies for the next start.
- [x] **Two windows at once** (not in the first plan): each running Pyroxene has a folder of its own,
      with a lock the system drops when the program ends, so one window never offers or deletes
      another's copies.
- [x] Never in tests or screenshot mode (no data folder, like `settings_file`). Tests drawn without
      a window: a copy appears after an edit, goes after saving, and a restored tab comes back
      dirty with the right text.
- [x] Add the rule to DESIGN.md's "Your text is never lost" list.

#### V1.2 File operations in the folder browser

The right-click menu had only Open, Open this folder and Show in Explorer. A notes app needs the
rest without leaving it:

- [x] **New note** and **New folder** in the folder that was right-clicked (or the open folder).
      The name is asked for in place in the tree, and the new note opens. With §9c, "New note"
      offers the templates.
      Done 2026-12-23. Right-clicking a file uses the folder it's in, and the room under the tree is
      the open folder. New note is also the + above the tree, and both are in the File menu and the
      command palette. `.md` is added unless the name ends like another text file. Enter makes it;
      Escape or a click elsewhere drops the name. Names Windows refuses (`What?.md`, `CON`) are
      refused on every system, because Git couldn't check such a file out there.
- [x] **Rename** (F2) and **move** (drag a row onto a folder). An open tab follows its file.
      Done 2026-12-23. F2 renames the active document's file, and Rename in the right-click menu any
      file or folder. A row dropped on a file goes into that file's folder, and under the tree into the
      open folder. Tabs keep their unsaved text and undo history, also when a folder they're in is
      renamed. Nothing is ever replaced: if the name is taken, nothing moves.
- [x] With §4b's index, a rename or move offers to update the links that point to the file, and the relative
      links in a note that moves, listing the files that will change first. Done 2026-12-23 (§4b).
- [x] **Delete** sends the file to the Recycle Bin (the `trash` crate, which also handles
      Linux and macOS), never deletes it outright, and asks first. An open tab with unsaved
      changes asks the same way closing it does.
      Done 2026-12-23, in the right-click menu, the File menu and the command palette. Where there's no
      Recycle Bin (a network drive) it fails and the file stays. The `trash` crate has been
      unmaintained since 2026-12-13, with 5.4.2 as its last release. Nothing comparable replaces it
      yet, so only `folder::to_trash` uses it.
- [x] Each one is a `Cmd` (`Cmd::NewNote`, `Cmd::RenamePath`, ...) with its file work in a pure
      function that's tested on a temp folder, like the `git.rs` tests: `create_note`, `create_folder`,
      `rename` and `move_into` in `folder.rs`. Tests never use the real Recycle Bin: `App::trash` is a
      stand-in there, and the one test that does use it only runs when named.
- [x] Refresh the tree and the Git badges after each one (`FolderBrowser::refresh`). New note and
      New folder do, through `App::after_create`, which also scrolls to what was made, and so do
      rename and move, through `App::after_move`, and delete (`App::delete_path`).

#### V1.3 Notice changes made outside Pyroxene

The files tree was only re-read after Pyroxene's own actions. A note made by `daily.py`, Claude
Code or a Git pull didn't appear until Refresh was clicked. Open tabs already reloaded, about
every 10 s through `reload_changed_docs`.

- [x] **One file watcher** (the `notify` crate) on the open folder, the same one §4b and §9b plan.
      Build it once here and they reuse it.
      Done 2026-12-22 (`src/watch.rs`). It says only *that* something changed. §4b and §9b will need
      it to say which files; the thread has their paths already.
- [x] On a change: refresh the tree, ask Git for status sooner, and check open tabs right away
      rather than waiting for the next poll. Collect bursts (a `git pull` touches many files) into
      one refresh about 300 ms after the last event.
      Done, and changes that never pause (a log being written) are reported every 2 s. Asking Git
      no longer takes the repository's lock (`--no-optional-locks`), so it can't get in the way of a
      Git command in a terminal. The 10 s poll stays, for tabs from outside the folder and for
      changes inside `.git/`, such as a commit made in a terminal.
- [x] Skip `.git/` and what `.gitignore` ignores, so a build or a `.venv` doesn't cause refreshes.
      Done with the `ignore` crate; a test compares it with `git check-ignore`. On Linux the ignored
      folders aren't watched at all: Pyroxene's own repository has 14,905 folders, and 33 are watched.
- [x] If the watcher can't start (a network drive, too many folders on Linux), keep today's
      behaviour and say so once in the status bar. More than 10,000 folders counts as too many. Some
      network drives give no error and just report nothing, which Pyroxene can't tell from a quiet folder.

#### V1.4 Paste or drop an image into a note

Moved here from "Ideas to consider". Screenshots of equipment, charts from a script, a photo of a
whiteboard: these belong in the note.

- [x] **Paste** (Ctrl+V with an image on the clipboard) and **drop** an image file onto the editor.
      Done 2026-12-24 (`src/images.rs`). An image file copied in a file manager can be pasted too, and Paste
      Image is in the Tools menu and the command search, for when the clipboard has text as well.
  - egui says nothing about a Ctrl+V with no text to paste, so Pyroxene notices the V coming up without ever
    going down (`PasteKey`).
  - A dropped image goes in at the cursor, because winit doesn't say where in the window it was dropped.
    Other files still open, and so does an image when the open tab isn't a Markdown note.
  - **On Linux under Wayland nothing can be dropped on the window at all:** winit 0.30 doesn't have it. Copying
    the file and pasting it does the same there.
- [x] Save it next to the note, in an `assets/` folder beside it (make it a setting), named after
      the note and the time (`2026-12-09 Cure oven drift 1432.png`). A dropped file from
      somewhere else is copied; one already inside the project folder is linked where it is.
      The setting is "Folder for pasted images". No file is ever replaced: a second image in the same minute
      gets a ` 2`. A note that isn't saved yet has no folder, so Pyroxene asks to save it first.
- [x] Insert `![](assets/...)` at the cursor, as a relative path with `/` (as §4a says).
- [x] The Typst export reaches images through its root, which takes in the note's folder
      (`export::plan_with`). Add a test that a pasted image in `assets/` shows in the PDF.
      The root now takes in the folders of a note's images too: one linked where it is, such as
      `../photos/oven.jpg`, could be outside it and stopped the whole PDF.
- [x] **Show images in the Markdown preview.** It only showed 🖼 and the description, so a pasted image was seen
      in the pages preview, the HTML and the PDF, but not there.
      Done 2026-12-24 (`src/pictures.rs`): PNG, JPEG, GIF (its first picture), WebP, BMP and SVG, also as
      `![[photo.png]]`, in lists, callouts and tables. A picture is on a line of its own, its own size or as wide
      as there's room for, and drawn again when its file changes in the open folder.
  - A missing image keeps its description, underlined in red, and pointing at it says why.
  - Web images aren't downloaded, and addresses on another computer (`\\server\share`) aren't opened, because
    nobody clicked anything: on Windows, opening one signs in to that computer.

#### V1.5 Release: something people can install

- [x] **A licence for Pyroxene** (`LICENSE`) and the `license` field in `Cargo.toml`. Choose it
      before anything is published.
      Done: GPL-3.0-or-later, with an additional permission (`LICENSING.md`) so the Typst and CSS
      Pyroxene writes into exported documents carry no licence terms. The About dialog shows the
      copyright, the licence and the no-warranty notice, as GPL section 5(d) asks.
- [x] **Take out the Typst templates Pyroxene was first tried with** before the repository is made public. They
      aren't Pyroxene's to give away.
      Done 2026-12-25. The tests use two made-up ones (`src/publish/test_templates/`).
- [x] **A template of Pyroxene's own,** for notes and reports, so publishing works right after installing.
      Done 2026-12-25 (`src/publish/pyroxene/`), written from scratch. A note starts with its title and goes
      straight on; `layout: report` adds a cover and a table of contents. It's listed as "built in", and
      used until another template is chosen. An export writes it into the `.typ` file rather than import it:
      Typst can't read a template on a different drive from the note, and the file still compiles when it's
      moved or sent to someone. It only uses the fonts Typst carries.

- [x] **Third-party notices:** a generated list of every crate's licence (`cargo about`), shipped
      with the program and shown from Help → About.
      Done 2026-12-25: `scripts/make-notices.py` makes `assets/notices/third-party.html`, and "Third-party
      licences" in About opens it in the browser. The page is in the program, so the `.exe` alone has it.
      It covers the crates on Windows and Linux, not macOS. The script adds what `cargo about` leaves out:
      NOTICE files, the fonts inside crates (Typst's and the window's), our icons, and Rust's own library.
      A crate whose licence isn't in `about.toml` stops the script, and a test fails when `Cargo.lock`
      has changed since the page was made.

- [x] **README.md**, with `assets/readme/typst-template.png`.
      Done 2026-12-25, with a picture of the window (`assets/readme/window.png`) showing a made-up project. Its
      Install section has said how to install the downloads since the release.

- [x] **CONTRIBUTING.md**, and a short **SECURITY.md** that links to
      <https://asgardehs.github.io/security/>.
      Done 2026-12-25. The code of conduct is a link too, so each is kept in one place.

- [x] **CHANGELOG.md**, started at 1.0, written for the people using it.
      Done 2026-12-25.

- [x] **Decide how it's installed on Windows:** a zip with the `.exe` is the smallest start. An
      installer, or winget, can come later.
      Decided 2026-12-25: the zip.
- [x] **Decide about code signing.** Without it Windows SmartScreen warns on the first run.
      Either sign it, or explain the warning on the release page.
      Decided 2026-12-25: 1.0 isn't signed, and the release page and the zip's `README.txt` explain the warning.
      Signing through SignPath comes after 1.0.
- [x] **A release workflow** (`.github/workflows/release.yml`): pushing a tag `v1.0.0` builds the
      release `.exe` and attaches it to a GitHub release with the notices. It builds Linux too (V1.6).
      Done 2026-12-25. It runs the tests on all three systems, builds a zip for Windows and a tarball for Linux,
      and makes a draft release, which is published by hand. `scripts/release.py` packs the downloads and writes
      the release page's text from `CHANGELOG.md`, and refuses a tag that doesn't match `Cargo.toml` and a dated
      changelog. Linux is built on AlmaLinux 9, so it runs on systems from 2022 on (glibc 2.34).
      `scripts/install-linux.sh` is in the tarball as `install.sh`, and installs the program next to it.
- [x] **Run CI on `main` again** once the project is back on GitHub. Done 2026-12-25.
- [x] **Version 1.0.0** in `Cargo.toml`, shown in the About dialog. Done 2026-12-25.
- [x] **Publish the code** at <https://github.com/asgardehs/pyroxene>. Pyroxene was written in a private repository
      first, so the history here starts with one commit of the finished files (December 2026).
- [x] **Try the release workflow** before the first tag: Actions > Release > Run workflow makes the
      downloads without a release.
      Done 2026-12-25. Trying its Windows download by hand found that Enter did nothing in the command search,
      which was fixed before the tag.
- [x] **Release it:** the date in `CHANGELOG.md`, and the README's Install section, which said 1.0 wasn't out yet.
      Then push the tag `v1.0.0`, look at the draft release, and publish it.
      Done 2026-12-25: <https://github.com/asgardehs/pyroxene/releases/tag/v1.0.0>. The draft's downloads were
      tried on Windows 11 and Fedora before it was published. Not seen yet: the steps past Windows' warning, and
      the window on Windows with a real graphics card.

#### V1.6 Which systems 1.0 is for

- [x] **Decide:** 1.0 for Windows only, with Linux and macOS as previews, or for all three.
      Decided 2026-12-21: **1.0 is for Windows and Linux.** macOS comes after 1.0 (see below).
- [x] **Fonts on Linux:** `setup_fonts` only reads `%WINDIR%\Fonts`, so elsewhere the text falls
      back to egui's built-in fonts, and there's no colour emoji. Load the system's own (for
      example through `fontdb`, which Typst already uses), with the same family names.
      Done 2026-12-21 (`src/fonts.rs`): fontconfig's `fc-match` gives the desktop's own
      sans-serif and monospace fonts, which `fontdb` couldn't (it doesn't read the desktop's
      choice). Bold text is now bold on Linux; before, the "bold" family fell back to regular.
      Symbol fonts (Noto Sans Symbols 2, DejaVu Sans, Symbola, ...) are used if installed, for ✓
      and →. Colour emoji can't be done with fonts: egui draws every glyph in one colour, on
      Windows too.
- [x] **Spelling on Linux** is a stub today (`spell.rs`). Either §6 (Harper) comes before 1.0 on
      Linux, or 1.0 says spelling is Windows-only.
      Done 2026-12-21: Harper checks spelling on every system (§6, first part).
- [x] **"Show in Explorer"** opens a `file:///` URL. Check that it opens the file manager on Linux,
      and name it there ("Show in Files").
      Done 2026-12-24: each system's file manager is asked by its own program, under its own name.

#### V1.7 Smaller items

- [x] **Ctrl+Shift+F** opens the Search tab (§9b). Done 2026-12-23. Ctrl+J is free since the emoji panel
      went (#50).
- [x] **Check for a new version,** off until turned on: once a day, ask GitHub's releases page
      for the latest tag and say so in the status bar. Nothing is downloaded or installed.
      Done 2026-12-25 (`src/update.rs`), with "Check for a new version once a day" in Settings, which also says
      what the last check found. It asks for `releases/latest`, which GitHub answers with the address of the
      newest release, so no page is read. After a failure it tries again in an hour. A release's tag has to be
      `v1.2.3`: anything else, such as `v1.2.3-beta`, isn't taken for a new version.

### TODO.md items to clear before 1.0

These are open in [TODO.md](TODO.md) and visible to someone using Pyroxene:

- [x] `git::diff` turns `\` into `/` on every system, so on Linux Diff fails for a file
      with `\` in its name ("Tidy-up"). Done 2026-12-21.
- [x] Undo Changes reads the file name as a pattern, so for `a*.md` it also undoes `ab.md`
      ("Can lose data"). Done 2026-12-21, for Diff and Commit too.
- [x] The palette's shortcut text can disagree with the real keys. Add the test that they match
      ("Tidy-up"). Done 2026-12-21; they already agreed.
- [x] The preview shows two spaces around an inline HTML comment ("Tidy-up"). Done 2026-12-22.
- [x] A `.typ` file gets the Markdown colouring, so Typst's `#` and `=` lines look like headings
      ("Tidy-up"). Done 2026-12-22 as plain text, and with Typst's own colours since 2026-12-23.

The rest of TODO.md (ideas for tests, for example) can wait.

## 1. Callouts (admonitions)

Your notes use **Obsidian-style** callouts: lowercase types, optional titles, and optional fold markers.

```markdown
> [!warning] Hot surface
> The cure oven runs at 200 °C.

> [!tip]-
> Collapsed until clicked.
```

The types `md2typ.py` handles today: `note`, `info`, `tip`, `success`, `caution`, `warning`, `danger`.

**The Markdown parser won't do this for you.** I tested pulldown-cmark 0.12.2 (the version
Pyroxene uses) with `ENABLE_GFM` on:

| Syntax | Recognized? |
|---|---|
| `> [!note]`, `> [!NOTE]` | ✅ as `BlockQuoteKind::Note` |
| `> [!warning] Hot surface` (with a title) | ❌ plain quote |
| `> [!danger]`, `> [!info]`, `> [!success]` | ❌ plain quote |
| `> [!tip]-` (collapsible) | ❌ plain quote |

So recognize callouts yourself, and **leave `ENABLE_GFM` off**. If it's on, the five GitHub
types take one path through the code and everything else takes another. One path is simpler.

- [x] **A pure function** `callout_header(line) -> Option<Callout { kind, title, fold }>` using
      the same rule as `md2typ.py` line 263: `^\[!(\w+)\]([+-]?)\s*(.*)`. Unknown types fall back
      to `note`, the same way the script does.
- [x] **Finding the first line:** the parser can split `[!warning]` into several pieces of text, so
      don't try to reassemble it from those. Use `Parser::into_offset_iter()`, which gives each block's
      byte range in the source, and read the quote's first line straight from the source.
- [x] **Keep the result:** change `Block::Quote(Vec<Block>)` (`src/preview.rs`) to carry an
      `Option<Callout>`, and drop the `[!kind] title` text from the first paragraph.
- [x] **Preview:** a colored bar, an icon (Font Awesome is already bundled), and the title, which
      defaults to the type name ("Warning"). `-` starts collapsed and `+` starts open, using an
      egui `CollapsingHeader`.
- [x] **Theme colors** for each type in `theme.rs`: `callout_color` takes them from the Nótt and
      Dagr accents, grouped like `md2typ.py` (note and info cyan, tip and success green, caution
      yellow, warning orange, danger red). `pink` is still unused.
- [x] **HTML export:** Obsidian's `<div class="callout" data-callout="warning">`, since GitHub's
      `markdown-alert` has no titles or folding. Foldable callouts are `<details>`, so they open and
      close without a script, and the exported page colours each type like the preview. No icons
      yet: the page doesn't carry Font Awesome.
- [x] **Editor coloring** for the `> [!warning]` line in `highlight.rs`: the marker in bold and the
      title in the type's colour, only where a quote (or a deeper nested quote) starts
- [x] **An "Insert Callout" command** as a pure function in `markup.rs`, with a test. It puts
      `> [!note]` above the selected lines and selects `note` to type over; on a callout it takes
      the header off again. In the palette and the toolbar's extra formatting menu.
- [x] **Tests:** every type, upper and lower case, with and without a title, `+` and `-`, an
      unknown type, and a plain `>` quote that must stay a plain quote

---

## 2. Publish to Typst (the main feature)

### Keep these ideas from `md2typ.py`
- **The Markdown is the source of truth.** Generated `.typ` files say "do not edit by hand".
- **A layer of helper functions** sits between the content and the look, which is what makes several templates possible.
- **`col_spec`:** every column gets room for its longest word, and the spare width goes to the columns that would wrap.
- **Layout care:** callouts and figures never split across pages, wide code blocks move to a
  sideways page and take their heading with them, and table headers repeat after a page break.
- **Supporting notes are attached inside the paper's PDF** (`pdf.attach`), so every figure can be traced to its source.

### Change these
| Today in `md2typ.py` | In Pyroxene | Why |
|---|---|---|
| Line-by-line regular expressions | pulldown-cmark, which Pyroxene already uses | The parser already handles nesting, escaping and odd URLs |
| `PAPER`, `NOTES`, `scope:`, `"Appendix A"` written into the script | front matter in each document (2c) | One converter for every document |
| Names found and replaced for each template, and a hand-written cover for each | templates imported as they are (2b) | A new template, yours or anyone's, needs no change to Pyroxene |
| Global `PORTRAIT_PT` / `CHAR_EM`, changed inside `build()` | measured by Typst while compiling, or found by the import (2b) | No hidden state between builds, and no numbers to look up |
| Run the script, then `typst compile`, then open the PDF | live preview inside Pyroxene (2d) | One step instead of three |

### 2a. The Typst writer (milestone 1: replaces `md2typ.py`)
- [x] **New file `src/publish/writer.rs`** with `to_typst(md, &TypstOptions) -> String`. Everything
      for §2 lives in the `src/publish/` folder. It isn't called `typst`, because a module of that
      name would hide the `typst` crate that §2d brings in. The writer walks
      pulldown-cmark's parse output, the same way `to_html_fragment` and `with_callouts`
      (`preview.rs`) do for HTML. It's a pure function with no window involved, so it's as easy
      to test as `markup.rs`.
- [x] **No template knowledge in the writer.** It produces the same calls for every template
      (`callout`, `data-table`, `data-th`, `data-td`, `code-block`) plus plain Typst (`=` headings,
      lists, `#strong`, `#link`, `#figure`). Everything that differs between templates comes from
      the import (2b).
- [x] **Escaping:** port `esc()`, which escapes `#$@<>*_` and backtick, brackets, `~`, `=`, plus `//`, `--` and `...`.
      Also port the rule at line 110 that stops Typst from reading `(`, `;` or `.` as part of the `#call` before it.
      The writer also escapes `-?` (a soft hyphen), runs of `/` of any length, and text that would
      start a Typst list at the start of a line (`1\.`, `\-`, `/ `). A test compiles tricky lines
      with Typst and checks that each one reads back unchanged.
- [x] **Inline:** bold and italic nested in any order, code (`#raw("...")`), `http(s)` links as
      `#link`, internal and missing links as plain text, wikilinks as `#emph[alias]` as they are now.
      Also strikethrough (`#strike`) and footnotes (`#footnote`), which the parser already reads
      but `md2typ.py` never handled.
- [x] **Blocks:** headings with a level shift, bullet, numbered and task lists (☐ ☑), tables
      through `data-table` (with `col_spec` ported to Rust), code blocks sized to fit with the
      sideways-page rule, quotes and callouts (§1), images as `#figure(image(...), caption: [...])`,
      and rules. Drop HTML comments, and read front matter without printing it.
      `col_spec` gives the same widths as the script (the tests use widths it produced). A table
      under a "Revision history" heading stays on one page with its last column wide, however many
      columns it has. Sideways pages and page breaks are only used at the top level, because Typst
      allows neither inside a list, a quote or a footnote (checked with 0.15.1). The page and font
      widths were `TypstOptions` at first; Typst measures them now (2b, "Widths without settings").
- [x] **Raw Typst blocks:** a ```` ```{=typst} ```` fenced block (the syntax Pandoc uses) goes into
      the output unchanged. A note can then call a template's own functions that Markdown has no
      syntax for, such as `rfx-requirements` or `wi-steps`. The Markdown preview shows it as a code block.
- [x] **Regression tests from cases that trip `md2typ.py` today** (tested 2026-11-25):

| Markdown | `md2typ.py` produces | Should produce |
|---|---|---|
| `**bold *and italic***` | `#strong[bold \*and italic]\*` | `#strong[bold #emph[and italic]]` |
| `[the docs](https://en.wikipedia.org/wiki/Oven_(cooking))` | `#link("…/Oven_(cooking")[the docs])` | `#link("…/Oven_(cooking)")[the docs]` |
| `` `a``b` `` | `#raw("a")#raw("b")` | `#raw("a``b")` |

- [x] **Migration test:** convert a long, real document with both the script and the writer, compile
      both, and compare the PDFs page by page.
      Done 2026-11-29 in two templates, with the document's own settings from `md2typ.py` (heading shift -1,
      every code block sideways, page breaks before two headings). Both give the same number of pages and
      the same text. Cover fields (`**Subtitle:**` and so on) stay in the body until they move to front
      matter (2c), which pushes some pages along. A list with a table between blank lines moves others: that
      makes it a loose list in CommonMark, spaced like paragraphs, as Pyroxene's preview shows it, where
      `md2typ.py` kept it tight.
- [x] **An "Export to Typst…" command** (File menu and palette, `src/publish/export.rs`): writes
      `<note>.typ` and `<note>.pdf` next to the note and runs your installed `typst compile` on a
      thread, the same pattern as `git.rs`. Images then resolve as they are, with nothing copied:
      Typst's `--root` is the folder holding both the note and the template, and the import is a
      relative path. A `.typ` written by hand, or a PDF from somewhere else, is never replaced.
      The template is chosen once ("Choose Typst Template…") and kept in the settings. Its
      `template.json` is written by hand at this milestone: `file`, `entry`, `fields` (front
      matter keys that match are passed to the entry function, and a leading `#` heading is the
      title), `calls` (the template's own functions, from which the bridge is written) and
      `options` (`TypstOptions`). The first two map tables and callouts but leave `data-th` and `data-td`
      plain, because the templates' own header cells fix the text at 10pt and wide tables would no longer
      shrink. The import generates `template.json` later.

### 2b. Templates: import them as they are
**Goal:** any Typst template works without being edited, including other people's. A public
release needs this, because users will bring templates they already have. Pyroxene works out
what it needs when a template is imported and saves it in a `template.json` next to the template.
You can edit that file to override a guess, and a template that ships its own skips the guessing.

What the import finds by itself:

- [x] **The entry function and its fields.** Parse the template with `typst-syntax` (the parser
      part of Typst, 0.15.1, the same version as §2d) and list each `#let name(…, body)` function
      with its parameter names and defaults. The template's example file shows which one is the
      entry point: all five examples at hand start with `#show: X.with(…)`. Typst Universe templates name a starter file in
      `typst.toml` under `[template]`: the arkheion package in your Typst cache has
      `template/main.typ`, which starts with `#show: arkheion.with(…)`. With no example and
      several candidates, ask.
      Done in `src/publish/import.rs` ("Import Typst Template…"). Only the first `#show:` of an
      example counts, because arkheion's example ends with `#show: arkheion-appendices`. With no
      example, the candidates are functions that `set page` or `set document` and take one
      positional argument (the document): for the tests' `policy.typ` that leaves `policy` and
      `policy-divider` but not `policy-cover`, and the one with the most fields is offered first. The
      field names are saved, and their defaults are left until "New document from template" needs
      them. A package in Typst's package folders is imported by name (`"package":
      "@preview/arkheion:0.1.2"`), and its `template.json` goes in Pyroxene's own template folder
      (below), not Typst's cache. A `template.json` that's already there is used as it is. 
      The import gives the same `file`, `entry` and `fields` as the first two, written by hand.
- [x] **Which front matter goes where.** The entry function's parameter names are the front matter
      keys (2c). Skip keys it doesn't take and warn about them, because Typst stops with
      `unexpected argument: scope` otherwise (checked with Typst 0.15.1). A function with `..args`
      takes everything.
      The export skips those keys and names them in the status bar, and `..args` is saved as
      `"takes_any_field": true`. The import has no note to warn about, and a dialog on every export
      would nag, because notes often carry keys like `tags` and `status` that no template takes, so
      the status bar is the warning (decided 2026-11-29).
- [x] **Callouts and tables need nothing from the template.** The generated file defines plain
      versions of everything the writer calls *before* it imports the template. Checked with Typst
      0.15.1: a template's own `callout` replaces the plain one, and a `data-table` the template
      doesn't define falls back to it. Build the plain versions from Typst's own elements (`table`,
      `quote`, `raw`, `figure`), because most templates style those with `show` rules, so tables
      and code take on the template's look without any help.
      The plain versions are written: `FALLBACKS` in `src/publish/writer.rs`, and the export puts
      them ahead of the template import.
- [x] **Offer the template's own look-alikes.** If it has functions named like callouts
      (`policy-warning`, `report-notice`) or tables (`policy-table`), suggest them during the import ("Use
      `policy-warning` for warning callouts?") and save the answers as a mapping in `template.json`.
      Pyroxene then writes a small bridge into the generated Typst (`#let callout(kind, ..) = if kind
      == "warning" { policy-warning(body) } …`), so the template file is never touched. This replaces
      the names written into `md2typ.py`.
      Done: after the entry function, the import ticks a box for each function whose name has a
      callout word (`note`/`notice`/`info`, `tip`/`hint`/`success`, `caution`, `warning`/`warn`,
      `danger`/`error`) or `table` in it, and whose shape fits the writer's call: a callout takes
      only the body, and a table takes `columns` by name plus `..cells`. A kind without a function
      of its own borrows the nearest (a tip can use `policy-notice`). It reaches functions the
      template file glob-imports. Header and body cells aren't offered, because they often fix the size
      of the text. Imported fresh, the first two templates get exactly the `calls` that were written by
      hand. What `md2typ.py` did for code blocks has no counterpart: a template that doesn't style `raw`
      gets Typst's plain code.
- [x] **Widths without settings.** Try running `col_spec` inside the generated Typst, measuring at
      compile time (`layout` for the text width, `measure` for the cell text) instead of using
      `PORTRAIT_PT` and `CHAR_EM`. Not tested yet. If it doesn't work, the import does a test compile
      and saves the widths in `template.json`.
      It works (Typst 0.15.1), so no test compile is needed. `col_spec` is now `pyx-col-spec` in
      `FALLBACKS`, and `pyx-table` and `pyx-code` call it inside `layout`, which gives the room
      there is: a portrait page, a sideways one, or inside a list. Each cell's words are measured
      in the document's own font, and code shrinks until its longest line fits. Tables inside
      `layout` still break across pages with their header repeated. `text_width`,
      `sideways_width`, `char_em` and `table_size` are gone from `TypstOptions` and from
      `template.json`. Given `md2typ.py`'s guess of 0.56 em a letter, `pyx-col-spec`
      gives the script's widths exactly (the writer's tests). The migration test's document keeps
      its page count and text in both templates. Some cells wrap at different points, which moves a few
      page breaks. Typst sets code at 0.8 em of the
      size, which the old estimate missed, so tight code comes out a little larger than before.
- [x] **Fonts:** a `fonts/` folder next to the template goes to the compiler automatically,
      replacing `--font-path`. Done with the export (2a): the `fonts/` folder next
      to `template.json`.
- [x] **A test compile** with a sample document at the end of the import, shown in the document
      preview (2d), so a template that won't work says so straight away.
      Done (`import::test_compile`), reported rather than shown: the preview needs a saved note,
      and New from Template plus Save gives one. Once `template.json` is written, a test note is
      compiled on a thread: what New from Template makes for the template, with a body that has
      headings, lists, a table, code, a callout, a quote and a footnote. It's placed as if it sat in
      the template's folder and nothing is written. The status bar gives its page count, or a
      dialog says the template was imported but the test document doesn't compile, with Typst's
      errors.
- [x] **"New document from template":** a `.md` whose front matter lists the entry function's
      fields, filled in with the example's values.
      Done in `src/publish/starter.rs` (File, New from Template…). It opens a new, unsaved tab whose
      front matter starts with `template: <name>`, so the note keeps its template. The import now
      records the example in `template.json` (`"example": "example.typ"`; a package's starter file
      is a full path, because its `template.json` lives in Pyroxene's own folder). Decided
      2026-11-30: with an example, its values are filled in and every other field is a comment
      showing its default (`# paper: "us-letter"`). Without one, the defaults are filled in,
      because they're the template's own placeholders ("Document Title"). A value front matter
      can't carry, such as `none`, a length or a function, is always a comment with its Typst
      value (`# logo: none`), and the export skips comments. (Until 2c, dictionaries and numbers
      were comments too.) A package's defaults aren't read, because its file is in Typst's cache rather
      than next to `template.json`; its example's values still are. The editor used to colour
      those `#` comments as headings; it now treats front matter as YAML (`highlight.rs`).
- [x] **Decide where templates live:** a `templates/` folder in the project, versioned with the notes,
      or Pyroxene's data folder for personal ones. Probably both, with the project folder
      winning. Typst Universe packages are fetched and cached by `typst-kit` (2d).
      Decided 2026-11-29, in `src/publish/library.rs`. There are two template folders: the open
      folder's `templates/`, and `templates/` in Pyroxene's data folder (`%APPDATA%\Pyroxene` on
      Windows). Each subfolder with a `template.json` is a template, named after the folder. A
      template imported from anywhere else stays where it is, and the settings keep a link to it
      (`typst_templates`), so edits to it show up straight away. A package gets a folder in
      Pyroxene's own, named after it. With the same name in several places, the project's wins,
      then Pyroxene's own, then a linked one. "Choose Typst Template…" lists them all, plus
      "Browse…". A note can name its own with `template:` (2c, brought forward), which beats
      the chosen one.
- [x] **Templates in real use are the first test:** import four of them like anyone else's, without reworking
      them, plus the arkheion package as a template someone else wrote. The entry functions are found for
      all of them, arkheion compiles from Typst's package cache (tests in `import.rs` and `export.rs`), and
      the import offers the templates' own callouts and tables, also those of a file a template imports.
      The page widths are still `TypstOptions`
      defaults until the next item.

What the import can't do alone:
- **Fields with a structure,** such as `authors: [{name: …, email: …}]`, convert from YAML as they
  are (2c), but the user has to follow the shape. The example's values show it.
- **Slide decks** lay content out through their own functions, one call per slide,
  so Markdown would need a rule like "each `##` heading starts a slide". Leave decks for later; raw
  Typst blocks (2a) work in them meanwhile.

### 2c. Per-document settings in front matter

```yaml
---
title: Heating the Greenhouse
subtitle: What it would take
version: 0.4
template: report
prepared-by: ...
prepared-for: ...
supporting-notes:
  - research/Heat Loss.md
  - research/Cost Estimates.md
page-break-before: [Appendix A]
landscape-code: auto
---
```

- [x] **Pyroxene's own keys and the template's.** `template`, `supporting-notes`, `page-break-before`
      and `landscape-code` are Pyroxene's. (`template` works already, from 2b: it names a template
      from the template folders, and is never passed to the entry function.) Every other key goes to the template's entry function if
      it takes it (2b), so `title`, `subtitle` and `version` reach the template without Pyroxene knowing
      what they mean. A template may well call `prepared-by` above `author`, and then the export says that it
      left `prepared-by` out.
      Documents use the template's own field names.
      Done (2026-11-30): `page-break-before` takes a heading or a list of them, and
      `landscape-code` takes `auto`, `all` or `never`. A note's value replaces the template's
      `template.json` option, and a value Pyroxene can't use stops the export with a message.
      `supporting-notes` (`src/publish/supporting.rs`, design agreed 2026-11-30): the listed notes,
      relative to the note's folder, become a companion document in the same template,
      `<note> - Supporting Notes.typ`/`.pdf` next to the note. It's compiled first, and the note
      attaches its PDF (`pdf.attach`, relationship `supplement`), as `md2typ.py` did. A plain list
      gives a companion that inherits the note's fields with the title "Supporting Notes"; a map
      (`notes:` plus fields) replaces fields on the companion's cover and can add an `intro` in
      Markdown. Each note is a `=` section titled by its front matter `title`, else its first
      heading, else its file name, with a small "Note dated … · Source: …" line. Its own first
      heading becomes the section, so its `##` headings stay `==`, as in `md2typ.py`'s output.
      Typst's root takes in the notes' folders, and their image paths are rewritten to reach
      them. A cover line such as "Supplied with: …" stays the note's own, in its `meta`, since
      only some templates have such a row. Without the key, notes stay in Pyroxene.
- [x] **YAML to Typst values:** strings, numbers, lists and maps become Typst strings, numbers,
      arrays and dictionaries, so any template field can be filled in without Pyroxene knowing what
      it means. A field whose default is content (`[…]` or `none`) gets the value as Markdown,
      converted to Typst.
      Done in `src/publish/front_matter.rs`, with two changes decided 2026-11-30, both checked with
      Typst 0.15.1:
      - **Numbers follow the field's default.** A number is a Typst number only where the
        default is one, and otherwise text exactly as written, because Typst prints the number
        `1.0` as "1", which is wrong for a version. A package's defaults can't be read (its file is
        in Typst's cache), so its numbers stay text.
      - **Markdown only where the default is a content block** (`[…]`), not `none`. Templates
        often pass `author` (default `none`) to `set document(author: …)`, and Typst refuses
        content there ("expected string, found content").

      `true`/`false` are booleans and an empty value is `none`. Lists become arrays and maps become
      dictionaries in the order written, which a cover's rows need; inside them numbers are text,
      since there's no default to follow. New Document from Template (2b) now writes lists, maps
      and numbers as real YAML too, so a template's `meta` is a map rather than a comment.
- [x] **A YAML reader:** Pyroxene currently just removes front matter (`strip_front_matter`).
      `md2typ.py` reads plain `key: value` lines, which can't hold lists like `supporting-notes`.
      The well-known `serde_yaml` crate is no longer maintained, so check what's current before you pick one.
      Checked 2026-11-30: `serde_yaml` is deprecated, `serde_yml` is flagged unsound and
      unmaintained (RUSTSEC-2025-0068), and `serde_yaml_ng` and `serde_norway` haven't changed
      since 2024. Chose `yaml-rust2` 0.13: pure Rust, two dependencies, maintained, and its maps keep
      their order (reading through `serde_json` would sort the keys). Front matter that isn't valid
      YAML stops the export with a message saying so.

### 2d. Live document preview (the `typst` crate inside Pyroxene)

Decided 2026-12-04:
- **A `.typ` file** shows its pages automatically when the preview pane is open: it has no other
  preview, so there's nothing to switch. It compiles the text as it is in the editor, unsaved
  changes included.
- **A Markdown note** keeps the Markdown preview, with a **switch** to its pages in its template.
  Many people (Adam included) write in the editor and only look at a preview to check the result,
  so the pages never appear on their own. The switch is **remembered per tab**.
- **An unsaved note** with the switch on says "Save the note to see its pages": the Typst needs the
  note's folder for its relative paths.
- **Supporting notes** aren't previewed: the preview shows the main note, without the companion
  PDF that the export attaches. Seeing attachments belongs to a PDF view (see the ideas at the end).

Pull requests: (1) compiling inside Pyroxene, (2) the preview pane, `.typ` files first and then the
switch for notes, (3) packages. After that, 2b's test compile and 2e.

Decided 2026-12-06: a `.typ` file reads from the folder open in the sidebar when it's inside it
(so `#import "../template/..."` works), otherwise from its own folder. The switch for notes lasts
for the session only; it isn't saved with the open tabs.

- [x] **The switch for notes:** a pages switch on each Markdown tab (its pane header, a palette
      command), compiling only the main document from `export::outputs`, without supporting notes.
      An unsaved note says "Save the note to see its pages"; a note without a template offers to
      choose one.
      Done: "Markdown | Pages" above a note's preview, and "Toggle Document Pages" in the palette
      (no shortcut), which also opens the preview pane. The template is the one Export to Typst
      uses (`App::note_template`), and `export::preview_output` builds the note alone: the export's
      `#pdf.attach` of the supporting notes' PDF would stop the compile while that PDF doesn't exist.
      Typst's errors point into the generated Typst, so clicking one doesn't go to a line of the note.
- [x] **Refresh when a file the document reads changes on disk** (the template, an included file, a
      figure). The pages compile again only when the tab's text changes; each compile does read
      the files again.
      Done in `live.rs`: after each compile the thread notes the files it read from disk
      (`DocWorld::read_from_disk`, from typst-kit's `dependencies()`, as `typst watch` does),
      missing ones included. While no job comes, it checks their size and modified time every
      0.7 s, and when one has changed it compiles the last job again under the same id. Only the
      last job is watched, which is the tab on screen.

- [x] Implement typst's `World` trait (this gives typst its fonts, files, and the main file). The main file
      is the generated Typst in memory; figures, the template, and fonts come from disk. The `typst-kit`
      crate does the font search and package downloads, so you don't write those yourself.
      Done in `src/publish/world.rs` (`DocWorld`): typst-kit's `FileStore` caches the files, and
      `FsRoot` keeps reads inside the root. Fonts are found in the `typst` program's order (the
      template's `fonts/`, the system's, Typst's own), so on the shipped templates every page
      renders pixel for pixel the same as `typst compile` makes it (the test
      `the_test_templates_preview_as_they_export`). `Plan::main_path` names the main file
      from the note's real folder, so it lines up with the root.
- [x] Compile → `typst-render` turns each page into an image → show it as an egui texture. This is the same idea as
      `logo_texture` in `app_main.rs`. The rendering half is done (`world::render`, premultiplied
      RGBA for `egui::ColorImage::from_rgba_premultiplied`); the textures come with the pane.
      Done for `.typ` files in `src/app_pages.rs`: the widest page fills the pane, times the
      preview zoom, and the pages are rendered again when that scale drifts more than 5%. Each page
      has a key (a hash of the page and the scale), and only pages whose key the pane doesn't
      already show are rendered, so an edit usually redraws one or two pages. A `.typ` file reads
      from the folder open in the sidebar when it's inside it, otherwise from its own folder. Its
      fonts are the system's and Typst's own: there's no template `fonts/` folder to find, as there
      is for a note.
- [x] Recompile after a pause in typing, reusing your preview-refresh timer (`PREVIEW_REFRESH_MS`).
      Do the compile in the background so typing never stutters.
      Done: `src/publish/live.rs` compiles and renders on one thread, keeping a `DocWorld` per tab.
      Of the jobs waiting, only the newest is compiled, and the pane uses only the answer to its
      newest request.
- [x] Show compile errors in the preview area instead of a blank page
      Done: the errors are listed in a strip above the last pages that compiled; clicking one in
      the file goes to its line. Warnings are counted in the status bar, with the list on hover.
- [x] Packages (`#import "@preview/..."`) need the network. Cache them, and give a clear message when offline.
      Done 2026-12-24 (`publish/packages.rs`). Packages are read from the folders where the `typst`
      program and Tinymist keep them: the data folder's `typst/packages` for any namespace, then
      the cache folder's for `@preview`. Downloads go into that same cache folder. In the preview, a missing
      package is named above the pages with a **Download** button. One click gets everything
      the document needs, including the packages those packages use. Nothing is downloaded without a click, because the
      preview compiles while you type, and a note can come from anyone. Export, Open Preview in Browser and
      the test compile after an import are clicks already, so they download by themselves. Offline, the
      message names the package and says to try again once online. A name or version that doesn't exist
      says so, with the newest version. typst-kit's own downloader needs OpenSSL, so
      Pyroxene has a small one of its own (`ureq` with `rustls`, see DESIGN.md).
- [x] **Versions:** as of 2026-11-25 `typst` is 0.15.1 and `tinymist` 0.15.2 (built on
      `typst ^0.15`). Pin `typst`, and `typst-syntax` for the import (2b), to the minor version
      Tinymist uses, so the preview (§2), the import and the editor's error messages (§5) never disagree.
      Done: every Typst crate in `Cargo.toml` is `0.15.1`, which Cargo keeps on 0.15.x, the same
      as the installed `typst` program.

### 2e. Export
- [x] **PDF** with `typst-pdf`. Once 2d works, this replaces the `typst compile` step from 2a.
      Done: `export::compile` compiles the `.typ` it wrote in a `DocWorld` (same root and fonts
      as `typst compile` was given) and `DocWorld::pdf` makes the PDF, dated now in UTC. The
      `typst` program isn't needed to export any more. On a two-page test file both PDFs have two
      pages, and each page, placed back into Typst as an image, renders the same pixels.
- [x] **Supporting notes** as a second document, compiled first and attached to the paper's PDF, as you do now
      Unchanged: the companion is compiled first, and the note's `#pdf.attach` reads its PDF from
      disk (the test `supporting_notes_become_a_companion_attached_to_the_note`).
- [x] **Keep the `.typ` export** as well, for anyone who wants to adjust the Typst by hand
      Kept: the `.typ` is still written next to the note, and the PDF is made from it.

---

## 3. Running analysis scripts and templates (Python)

### Option C: minijinja, templates in Rust with no Python

- [x] Add `minijinja` to `Cargo.toml`. Done 2026-12-24, for note templates (§9c), and so are the next two.
- [x] Template files ending `.md.j2` in the templates folder
- [x] Ask for missing values: if a template uses `{{ batch_number }}` and the context doesn't have it,
      show a small dialog asking for it. `Template::undeclared_variables(false)` lists the variables a template uses.

## 4. Linking notes: wikilinks, path completion, backlinks

- [x] **pulldown-cmark 0.13** finds them (`ENABLE_WIKILINKS`). Done 2026-12-23. It was tried beside
      comrak on 24 cases: both handle every form, and pulldown-cmark also reads `![[photo.png]]`.
      Staying with it keeps one parser, which Harper uses too.
- [x] **What a link means** is ours: `Notes::resolve` in `src/links.rs`, the same for `[[Cure Oven]]` in
      the text and `Cure Oven` in `related` (§9e has the rules). `links::events` is the parser with the
      wikilinks tidied up, and the preview, HTML and Typst all read a note through it.
- [x] **In the preview** a wikilink opens its note, at the heading if it names one. One that leads
      nowhere is underlined in red. `#heading` works in `[text](note.md#heading)` too.
- [x] **In HTML** it's a link to the note's file, from the note's folder. **In Typst** it's the name or
      alias in italics, as before.
- [x] **Backlinks and link completion use our own link index,** not markdown-oxide through an LSP client
      (Adam's decision, 2026-12-23). The folder walk, the file watcher and the search thread are there
      already, and there's no extra program to ship.

### 4b. Backlinks that keep themselves up to date

**Pick what "self-updating" means for you. These are two different features:**
1. The backlinks panel refreshes by itself when files change. (core, do this first)
2. Renaming or moving a file rewrites the links that point to it. (follow-on)

- [x] **Link index (shared piece), done 2026-12-23:** `links::Index` reads every note in the open folder on a
      thread and keeps, for each file, the notes that link to it (`links.rs`).
  - It counts wikilinks, Markdown links and images (`[x](../b.md#part)`), and the front matter link fields
    (§9e), all resolved the way a click on the link is.
  - The names are ready first, so links can be followed while the notes are still being read.
- [x] **Keeping it fresh:** a save, a change in Pyroxene, or one by another program (`watch.rs`) reads the changed
      notes again, and only those. Then every link is looked up again, because one new file can change where
      any link leads. For 5,000 notes with 30,000 links that takes about 0.2 s on the thread, and the first
      reading 0.4 s (dev build). Unsaved text in other tabs counts too, instead of what's in the file.
- [x] **Sidebar panel:** the Backlinks tab, beside Search. It follows the note that's open, and lists the notes
      that link to it with each line that does. A click opens the note with the link selected.
- [x] **Follow-on: update links on rename, done 2026-12-23** (`relink.rs`). After a rename or move in the folder
      browser, Pyroxene lists the notes with links that no longer lead to the same file, and what each link would
      become. Nothing in them changes until "Update Links" is clicked.
  - It compares where every link led before with where it leads now. So it also finds a moved note's own links,
    links into and out of a moved folder, images, and a name that now means another note.
  - A link keeps its style: a name stays a name, and a path stays a path. Only its target's characters change, and
    the note is read again after each change to check that no other link did.
  - A link that can't be written (a name with `]]` in it) is shown in red and left alone.
  - Unsaved text is changed in its tab and stays unsaved. A second rename before the answer asks about both.
  - Finding the links takes about 0.3 s in 5,000 notes, on a thread. Writing takes about 6.5 ms a note, in the
    window's thread, so a folder that 240 notes link to holds it for 1.6 s.
  - Links in `.typ` files, and renames made by other programs, aren't handled.
- [x] **Outgoing links in the same tab:** what the open note links to, beside what links to it. Today the tab only
      answers "who points here?", so following a note's own links means reading through it.
  - The index has the pieces: `Source::of` reads a note's links with their lines, and `Notes::lead` says which file
    each one leads to. Use the open tab's text, so unsaved links count.
  - `Notes::leads_to` is close, but not it: its rows name the note the link is *in*, and it leaves out links that
    lead nowhere. Here a row is the file it leads *to*, and a missing one is worth showing in red, as in the preview.
  - Decide: whether web addresses are listed too, and whether a click opens the linked note or selects the link.
  - **Done, 2026-12-29** (`Notes::outgoing`, `App::outgoing_rows`). Each file is listed once, in the order the note links
    to them, under the backlinks. Web addresses are listed too, after the files.
  - A click opens it, at the heading the first link names. "Show in Text" in the row's menu selects the link instead.
  - A picture, a PDF and the like open in their own program, as in the folder browser: the row shows the file's name, which
    a link in the text can hide.
  - Only what was looked for is called missing. An address on another computer, or of another kind (`tel:`), says "not
    checked", because looking for it can sign in there (`on_network`).
  - `<me@example.com>` is a `mailto:` link now. It was taken for a file, in a Ctrl+click too.

### 4c. Links in the editor

A link can only be followed in the preview, so someone who writes with the preview closed has to open it for one click.

- [x] **Colour wikilinks:** `inline` in `highlight.rs` only knows `[text](address)`, so `[[Cure Oven]]` looks like
      ordinary text. It needs an arm for `[[...]]` and `![[...]]`, after the one for code, so `` `[[code]]` `` stays code.
- [x] **Ctrl+click follows a link** (Cmd on macOS), wikilinks and `[text](address)` both, as in VS Code. A plain click
      has to keep placing the cursor, or a link's text couldn't be edited. Decide if that's what it should be.
  - `links::note_links` gives every link with its place in the text, in bytes, front matter fields such as
    `related` included. Compare that with the clicked character (`cursor_from_pos`, which the right-click menu
    uses), and push the `Cmd::FollowLink` that the preview pushes. That command also asks before it opens anything on
    another computer.
  - Find the links with `note_links`, not with the colours: the colours go line by line and only guess.
- [x] **Show that it can be clicked:** with Ctrl held, a hand cursor and an underline on the link under the mouse. Also
      "Open Link" in the right-click menu, for people who don't know about Ctrl+click.
- **Done, 2026-12-29.** Ctrl+click it is.
  - `EditorLinks` in `app_links.rs` keeps the text's links until the text changes, so moving the mouse with Ctrl held
    doesn't read the note again on every frame.
  - The character has to be under the mouse (`char_under`, `app_main.rs`). `cursor_from_pos` gives the nearest one, so a
    click in the empty space beside a link would have followed it.
  - Only notes have links here: not code, and not templates, whose links still have blanks in them.
  - Links to pictures, PDFs and other files that aren't text are left out, because Pyroxene can't open them in a tab (TODO.md).

## 5. Editing `.typ` files (Tinymist)

### Language features through the LSP client

- [x] Typst syntax coloring in the editor, with `typst-syntax`'s own highlighter
      (`code_colours.rs`), 2026-12-23. The server's semantic tokens could add more later.

### Pyroxene changes needed regardless
- [x] `folder::is_markdown` / `is_text_file`: add `.typ`
      Done in `is_text_file` only: a `.typ` file opens in the editor, but it isn't Markdown.
- [x] Choose the preview by file type: Markdown documents use `preview.rs`, `.typ` documents use the Typst preview
      Done in `app_pages.rs`: a `.typ` file always shows its pages, and a note has the
      "Markdown | Pages" switch (§2d).

## 6. Spelling and grammar with Harper

**Decided 2026-11-30:** replace the Windows spell checker with [Harper](https://writewithharper.com)'s
library, `harper-core`, built into Pyroxene, in English only and with grammar checking on. German
writing happens in email and Discord, not in Pyroxene, so other languages aren't needed.

### Why
- **Self-contained:** it ships inside Pyroxene, with nothing else to install.
- **The same on all three systems.** Today Linux and macOS have no spell checking at all
  (DESIGN.md: it "falls back quietly").
- **Grammar, not only spelling,** which was the reason for choosing Harper in the first place.
- **It fits DESIGN.md:** pure Rust, Apache-2.0, and it reads Markdown with pulldown-cmark.

### Library, not language server
`harper-ls` exists, but use `harper-core` directly. This is the opposite of the Tinymist decision
(§5), because the facts are different:

| | Tinymist | Harper |
|---|---|---|
| Designed to be used as a library | No, there's no stable API | Yes. `harper-core` is the engine behind Harper's own browser and Obsidian versions, and follows normal version-number rules for compatibility |
| Build impact | Very large | Acceptable (below) |
| What you get back | LSP messages to decode | Rust values: `Lint { span, lint_kind, message, suggestions }` |

### Measured (harper-core 3.2.0, Linux release build, 2026-11-30)
| | Result |
|---|---|
| C libraries | none: no `-sys` crates among its 262 dependencies |
| Positions | `Span<char>`, character indices, the same unit egui uses (today `spell.rs` converts UTF-16 units into byte offsets) |
| Program size | about **15 MB more** (stripped). The dictionary and grammar rules are built in. |
| Startup | about 0.5 s to load the dictionary, then about 1 s warm-up on the first check |
| After warm-up | **2.5 ms** for a typical note, 350 ms for a 95 KB document |
| Dialects | American, British, Canadian, Australian, Indian |
| Markdown it depends on | pulldown-cmark **0.13**. Pyroxene is on 0.12, and §4 plans the upgrade for wikilinks anyway. Until then, both versions get compiled. |

**On a test note**, it caught `their is a plan` ("Did you mean `there`?"), `this this` (repeated word),
`sentance`, `misspeling` and `Dont`, each with good suggestions. It correctly skipped a misspelling
inside a code block, a URL with parentheses, a wikilink, and the front matter.

**False alarms to handle:** the `[!warning]` callout header ("doesn't start with a capital letter"),
the part number `OP001192`, and a style rule asking for title case in headings.

### Tasks
**Done in two parts (2026-12-21 and 2026-12-22).** The first does what the Windows checker did,
on every system: spelling only, with the thread, the project dictionary, Ignore and the
right-click suggestions. The second turns on grammar, with its own colour and rules you can turn
off.

- [x] **Add `harper-core = "3.2"`.** Builds will take longer, because it brings in 262 crates.
      Its thesaurus crate builds `zstd-sys` (C) at build time only; nothing of it is in the program.
- [x] **Keep the checking a pure function,** like `markup.rs`: `check(text, &Checker) ->
      Vec<Finding { chars: Range<usize>, kind, message, suggestions }>`. Keep the module name
      `spell.rs`, or rename it (`check.rs`). If you rename it, show the rename is a move, per your rule.
      Done: `Checker::check(text) -> Vec<Finding>` in `spell.rs` (the name stayed). Harper's
      `SpellCheck` isn't exported, so it's a `LintGroup` with every rule off but that one.
- [x] **Move checking off the UI thread.** `update_spelling` (`src/app_cmd.rs`) calls the checker
      inside the frame. That's fine for Windows' checker, but not with Harper's warm-up and 350 ms
      for long documents.
  - A checker thread owns the `LintGroup`. Its `lint` method needs `&mut self`, so one owner is simplest.
  - The thread receives `(doc id, text hash, text)` over a channel and sends findings back, like `git::spawn`.
  - The UI keeps only a result whose hash matches the current text, and drops stale ones.
  - Load the dictionary and warm up at launch on that thread, so the first check isn't slow.
  - Done: `Speller` in `spell.rs`. The thread starts with the first check, not at launch, so tests
    and screenshot mode that never check spelling don't load Harper. Screenshot mode waits for
    the first result. Measured: 0.45 s to load, 0.9 s for the first check, then about 1 ms.
- [x] **Masking:** keep callout headers out with Harper's `Masker` trait, using `callout.rs` to find
      them. Check front matter with a deliberate misspelling in it. Keep only the parts of
      `spell::mask` that Harper doesn't already skip.
      First part: Harper skips front matter (tested with a misspelling in it), code, link
      addresses, bare URLs and HTML tags. `mask` now hides only `:emoji:` shortcodes and
      `[[wikilinks]]`, and words with digits (part numbers) are dropped, as Windows did. Callout
      headers only matter for grammar, so they're left for the second part.
      Second part: `mask` also blanks a callout's `[!kind]` marker, at any quote depth, using
      `callout::callout_header`. A blanked string was simpler than Harper's `Masker` and keeps
      every masking rule in one place.
- [x] **A project dictionary, next to your work:**
  - "Add to dictionary" writes to a word list in the project folder, for example
    `.pyroxene/dictionary.txt`, one word per line. It's versioned with the notes that use those
    words. With no folder open, use Pyroxene's own data folder.
  - Load it as a `MutableDictionary` and merge it with the built-in one (`MergedDictionary`).
    Tested with "Ecoat".
  - Write it with `write_atomic`.
  - Decide the file's name and location.
  - Done: `.pyroxene/dictionary.txt` in the open folder (decided 2026-12-21), else
    `Pyroxene/dictionary.txt` in the data folder. `#` lines are comments. Each word is added as
    written and in lower case, so `Ecoat` also accepts `ecoat` and `ECOAT`.
- [x] **Ignore** applies to this session only. Filter the findings in Pyroxene, or check whether
      Harper's `ignored_lints` module fits.
      Done: filtered in Pyroxene (`Speller::shows`), so it takes effect without checking again.
- [x] **Rules you can turn off:** a list of disabled rule names in `Settings`, with
      `#[serde(default)]`. Start with heading title case off. Look at `LintGroup`'s config for how
      rules are named.
      Done: `Settings::rules_off` (rule names such as `UseTitleCase`, which starts off) and
      `Settings::check_grammar` for grammar as a whole. "Turn off" is in the right-click menu; the
      spelling menu (top right) lists the rules turned off, to turn them back on.
- [x] **Underline color by kind:** red for spelling, and an accent color from `theme.rs` for grammar.
      `highlight::underline` takes byte ranges and one color today, so give it `(range, color)`
      pairs. Convert character ranges to bytes in one pass over the text, because `byte_of` walks the
      text from the start each time.
      Done: red for spelling and the cyan accent for grammar; `spell::chars_to_bytes` converts in
      one pass. Where rules overlap (`alot` is spelling and two grammar rules), one finding is
      kept, the way Harper's `remove_overlaps` chooses.
- [x] **Right-click menu:** replace `WordMenu` (`src/app.rs`), which is built around a single word,
      with the finding under the cursor. Show its message and suggestions. Harper's `Suggestion` can
      replace, remove or insert text, and a finding can cover several words, like `this this`.
      Then "Add to dictionary" (spelling only), "Ignore", and "Turn off this rule".
      Done: `App::finding_menu`. A removal shows as "Remove …", an insertion as the text with it
      added. Ignore lasts the session and applies to that rule on that text.
- [x] **Settings:** `dictionary` now holds the dialect. Map `en-US` → American, `en-GB` → British,
      `en-CA`, `en-AU` and `en-IN`. Keep the field name so older settings files still load. An
      unknown value (like `de-DE`) falls back to American. The language menu (`src/app_ui.rs`)
      lists the five dialects.
- [x] **Remove the Windows checker:**
  - Delete the COM code in `spell.rs` and the stub for other systems.
  - Remove the `windows` crate from `Cargo.toml`. As of 2026-11-30, `spell.rs` is its only user.
  - `std::os::windows` (the no-console flag in `git.rs`) is part of Rust itself and stays.
- [x] **Tests from the test note:**
  - Catches `their`/`there`, `this this` and `sentance`. (First part: `sentance` and other
    misspellings; second part: `their`/`there` and `this this`.)
  - Skips a misspelling in a code block, a URL, a wikilink and a callout header.
  - A word in the project dictionary isn't flagged.
  - An old `dictionary` setting maps to the right dialect.

  These tests now run on every system, not only Windows.
- [x] **Record the program size before and after** in the pull request description.
      First part: 71.4 MB → 87.3 MB stripped (+15.9 MB), 91.4 → 109.5 MB as built, on Linux.
- [x] **Update the docs in the same pull request:**
  - DESIGN.md: the spell-checking bullet under "the tools already on the computer", and the
    "falls back quietly" paragraph
  - CLAUDE.md: "Spell checking uses the Windows spell-checker COM API", and the note that the
    `spell.rs` tests need Windows
  - this section's row in the tables at the top

---

## 7. Line numbers

A gutter beside the editor with each line's number, turned on and off like word wrap. Added
2026-11-30.

### How
egui's `TextEdit` has no gutter, so Pyroxene draws one. The editor (`src/app_main.rs`) already
lays out its text with a layouter and shows it inside a `ScrollArea`; `TextEdit::show` returns the
laid-out galley and where it was placed (`galley`, `galley_pos`), so the gutter can be painted from
the galley's rows in the same scroll area, and it scrolls with the text.

- With word wrap on, a long line takes several rows: only its first row gets the number, and the
  rows after it stay blank, the way other editors do it.
- The gutter is as wide as the largest number needs, in the editor's monospace font at the
  editor's size, in a dim colour from the editor theme, and the line with the cursor in the
  normal text colour.
- The editor centres a text column of the configured width; the gutter goes in the space to its
  left, so turning it on doesn't move the text when there's room.

### Tasks
- [x] **A setting:** `line_numbers: bool` in `Settings`, which already uses `#[serde(default)]`,
      so older settings files still load. Decide the default. Decided: off, since most notes are
      prose.
- [x] **Turning it on and off:** a `Cmd` like `Cmd::ToggleWrap`, in the View menu next to word
      wrap, in the command palette (`PALETTE`), and a checkbox in the Settings dialog beside "Wrap
      long lines". Decided: no keyboard shortcut for now.
- [x] **Keep the numbering pure:** a function that takes the text and the galley's rows and
      returns which row gets which number, testable without a window. In egui 0.32 each row has
      `ends_with_newline` (checked 2026-11-30), so a row starts a line when the row before it
      ended one.
- [x] **Tests:** the numbering with and without wrapping, an empty document, a last line without
      a newline, and a frame drawn without a window (as the tests in `app_dialogs.rs` do).
- [x] **Check it with a screenshot** (`--screenshot`), with word wrap on and off.

Done 2026-12-04. The numbering is in `src/gutter.rs` and the drawing in `draw_gutter`
(`src/app_main.rs`). One addition to the plan above: with word wrap off the editor also scrolls
sideways, so the gutter stays at the left edge and the text scrolls under it.

---

## 9. Notes day to day: find, capture, connect

### Order within this section

| Step | Why here |
|---|---|
| 9a. Quick switcher | Small, used constantly, and reuses the file walk that already exists |
| 9b. Search | The main way notes are found. Its folder walk and front matter reading are reused by 9e and §4b |
| 9c. Note templates | Every new note starts the same way. Fixed templates need only minijinja (§3 Option C) |
| 9d. Daily note | A note template with a search inside it, so it waits for that part of 9c |
| 9e. Links in front matter | Goes with §4: one resolver for `[[Cure Oven]]` in the text and `Cure Oven` in `related` |

---

### 9a. Quick switcher

Press a key, type part of a note's name, press Enter, and the note opens. It's faster than the
folder tree once there are more than a few dozen notes.

```text
┌─────────────────────────────────────────────┐
│ cure ov                                     │
├─────────────────────────────────────────────┤
│ Cure Oven.md                 equipment/     │
│ 2026-11-30 Cure oven drift.md  observations/│
│ Cure oven PM meeting.md      meetings/      │
└─────────────────────────────────────────────┘
```

Done 2026-12-23, and the template picker with 9c. `src/switcher.rs` lists the files and
ranks them, and `src/app_switcher.rs` draws the popup.

- [x] **`Cmd::QuickOpen` on Ctrl+P.** Ctrl+P is free; Ctrl+Shift+P is already the command palette,
      the same pairing VS Code and Zed use. Add a palette entry too. It's "Go to File" there and in
      the File menu.
- [x] **The list** is the folder's text files, without what Git ignores and without hidden files unless the
      folder browser shows them. The plan was to reuse `FolderBrowser::search`, but that stops after
      5000 entries and 6 folders deep, runs on the UI thread, and doesn't read titles.
- [x] **Better matching than "contains":** match the letters in order with gaps allowed (`cov`
      finds `Cure Oven`), and rank by where they match: start of the name, then start of a word,
      then anywhere. Then rank recently opened notes higher (`settings.recent_files` already keeps the
      list). It's a pure function, `rank`, with tests. Every word typed has to match, in any order,
      and a word can match the folder (`oven log` finds `Equipment/Oven/log.md`).
- [x] **Also match the `title` in front matter,** so a note saved as `2026-11-30-obs.md` can be
      found as "Cure oven drift".
- [x] **Watch the walk's limits:** the folder is read on a thread of its own each time the switcher opens,
      while the last list is already there. Measured with 20,000 notes on Linux: 0.4 s to list them with
      their titles, and about 10 ms to rank them for each letter typed. It lists at most 50,000 files.
- [x] **Enter with nothing typed** goes back to the note opened before this one.
- [x] **Enter on a name that doesn't exist** makes the note, at the top of the open folder. It's the last
      row, and says so.
- [x] Making it from a template, which can put it in another folder: the row below that one (9c).

### 9b. Search across the project

```text
Search: cure oven temperature type:observation
─────────────────────────────────────────────────────────────
observations/2026-11-30 Cure oven drift.md
   12  Cure oven temperature drifted 4 °C during the night shift…
   31  …reset the controller; temperature held after 02:00.
research/Cost Estimates.md
    8  A new cure oven with tighter temperature control would…
```

**How it runs** (done 2026-12-23, `src/search.rs` and `src/app_search.rs`):
- [x] **A background thread,** as in the quick switcher: only the newest query matters, so an older
      search is dropped when a new one starts. Typing never waits for the disk.
- [x] **The quick switcher's folder walk** (`switcher::walk`), not the `ignore` crate's as first
      planned: it already leaves out what Git ignores, by the same rules as the file watcher.
- [x] **`.md` and `.typ` files,** and every open document as it is in the editor, saved or not. A
      file that isn't UTF-8 is skipped, and the results say how many were.
- [x] **Matching:** every word must appear somewhere in the note (not necessarily on the same line).
      Case never matters. Text in quotes is one phrase. Regular expressions can come later, if at
      all.
- [x] **Results** are grouped by file, with each matching line, its number and the matches marked.
      They stop at 500 rows and say so. They follow changes in the folder and in open documents.
- [x] **Clicking a result** opens the note with the match selected (`Cmd::OpenResult`).
- [x] **Where it is:** the sidebar's Search tab, which Ctrl+Shift+F opens. §4b's Backlinks tab is
      beside it.

**Front matter filters,** because notes have types:
- [x] `type:observation`, `status:open`, `related:"Cure Oven"`: a word with a colon tests a front
      matter field instead of the text. The quotes are needed for values with spaces.
- [x] A list field matches if any entry matches, so `related:"Cure Oven"` finds every note that has
      Cure Oven anywhere in its `related` list.
- [x] A filter alone, with no words, lists every note it matches: `type:task status:open` is a
      task list for the whole project.

**`FROM` and `WHERE`,** borrowed from SQL (Adam's idea, 2026-12-23). They go after the words, if any:

```text
cure "night shift" FROM Equipment/Oven WHERE status != done AND title LIKE '%drift%'
```

- [x] **`FROM folder`** searches that folder and the ones in it. The name needs no quotes, even with
      spaces. While it names no folder yet, the ones it could mean are listed to click on.
- [x] **`WHERE`** tests front matter fields with `=`, `!=`, `<`, `<=`, `>`, `>=`, `LIKE` and
      `NOT LIKE`, joined with `AND`, `OR`, `NOT` and brackets. Two names aren't fields: `file` is the
      file's name, and `text` is the note, line by line.
- [x] **`LIKE` as in SQL:** `%` is any text, `_` is one character, and the whole value has to fit, so
      "contains oven" is `LIKE '%oven%'`.
- [x] **A note without the field** matches neither `=` nor `!=`, as in SQL. `NOT status = done` finds
      notes with no status too.
- [x] **Capitals for `FROM` and `WHERE`,** so "a letter from the supplier" is still a plain search.
      `AND`, `OR`, `NOT` and `LIKE` can be small.
- [x] **Mistakes are explained** under the field while typing, not shown as "nothing found".

**Speed:** there's no index. A search that read all of 5,000 made-up notes (24 MB) took under 0.3 s in a
development build (2026-12-23). If a real vault is ever too slow, keep the notes' text in memory, kept
up to date by the file watcher, together with §4b's link index.

### 9c. Note templates

Fixed templates are done (2026-12-24, `src/note_templates.rs`). Script templates wait for §3's runner.
Ctrl+Shift+N, the File menu, the palette and the quick switcher all lead to the same list. An observation
template looks like this:

```jinja
---
pyroxene:
  name: Observation
  folder: 2-Notes
  file: "{{ date }} {{ title }}"
  ask:
    status: [open, contained, resolved]
    raised: "{{ date }}"
    assets: { hint: Asset }
---

---
type: observation
title: {{ title | yaml }}
date: {{ raised }}
status: {{ status }}
related: {{ assets | yaml_list }}
---

**Assets:** {{ assets | link }}

## What was seen

{{ cursor }}

## Follow-up
- [ ]
```

- [x] **Where templates live:** `templates/notes/*.md.j2` in the project, versioned with the notes, then
      `notes/` in Pyroxene's own templates folder for personal ones. The project's win when two files have the
      same name. `.j2` files are now text files, so Pyroxene opens them, and they don't count as notes.
- [x] **The block for Pyroxene** comes first and isn't written to the note. All of it is optional:
  - `name` in the list, else the file's name.
  - `folder` in the open folder, else beside the open note. It can't lead out of the open folder.
  - `file`, the note's file name, else its title.
  - `ask`: what to ask for, in order. A list is a choice, text is the answer to start with, and
    `{ choices, default, hint }` spells it out. A misspelled key is an error, not ignored.
- [x] **Filling the blanks:** Pyroxene supplies `date`, `time` and the open note (`note.title`, `note.file` and
      its front matter, such as `note.area`). Whatever else the template uses is asked for, also when `ask`
      doesn't list it. The plan also had `folder`, but nothing needed it.
- [x] **Filters for front matter:** `yaml` puts quotes round text that needs them (`Tank #3` would lose its end
      as a comment), `yaml_list` makes a list from names with commas between them, and `link` makes wikilinks.
      Nothing answered leaves `due:`, `[]` or nothing, never a link to nothing. A note whose front matter
      wouldn't be valid YAML isn't made, and the dialog says why.
- [x] **Never overwrite:** if the name is taken, ` 2`, ` 3` and so on is added. The dialog shows the name first.
- [x] **Open it ready to type:** at `{{ cursor }}`, or else in the first empty section or list item.
- [x] **One list:** a template with a mistake in it is listed too, with the line and what's wrong. With only one
      template, the list isn't shown.
- [x] **Adding and changing templates:** New Note Template (the File menu, the palette, and a button in the list)
      asks for a name, and whether it's for this folder or every one. The new template opens in the editor. It
      works as it is, and its comments say how to write one. Edit, beside each template in the list, opens it.
- [x] **A template can't do harm:** projects come from other people through Git. minijinja can't read files or
      run programs, and a template that would never end is stopped (its `fuel` setting).
- [x] **Tests:** as pure functions, and with the keyboard in a whole window.
      Ten templates in real use, converted from Foam's format, make the same notes as the script they came
      from, but for the empty line the cursor waits in.

### 9e. Links in front matter (`related`)

Notes are connected through a `related` field. Wikilinks don't go there, because they aren't the
right YAML. It parses, but it doesn't mean what you'd expect (checked with a YAML reader):

| Written as | YAML reads it as |
|---|---|
| `related: [[Cure Oven]]` | a list inside a list: `[["Cure Oven"]]` |
| `related: "[[Cure Oven]]"` | the text `[[Cure Oven]]` (Obsidian's way) |
| `related: [Cure Oven, Cost Estimates]` | a list of two names ✅ |
| a block list: `- Cure Oven` / `- research/Cost Estimates.md` | a list of a name and a path ✅ |

YAML reads `[` as the start of a list. Quoting every link works, but it makes every note
harder to write and gives Python scripts brackets to strip. **Keep `related` as plain names and
paths, and teach Pyroxene which fields hold links.** The vault doesn't change.

- [x] **A setting, `link_fields`,** default `["related"]`: the front matter fields whose entries are
      links. A field can hold one value or a list.
- [x] **One resolver for every link,** shared with §4: `resolve(entry, from) -> Option<PathBuf>`.
  - Has a `/` or ends in `.md`: a path. Try it relative to the note first, then to the project
    folder.
  - Otherwise: a note name, matched against file names without `.md`, ignoring case, the way
    `[[Cure Oven]]` is matched. If two notes share a name, pick the one closest to the note that
    links to it, and list both in the broken-link report (§4b) so you can tell them apart.
  - `[[Cure Oven]]` in the text and `Cure Oven` in `related` then mean exactly the same thing.
  - Pure function, with tests for a name, a path, a path from the project folder, a missing
    note and two notes with the same name.
- [x] **Clickable in the preview:** the preview doesn't show other front matter. Show the link fields
      above the note as a row of links (`Related: Cure Oven · Cost Estimates`); clicking
      one runs `Cmd::OpenPath`. An entry that doesn't resolve is drawn as a broken link.
- [x] **Backlinks count them** (§4b): a note listed in another note's `related` shows in its
      Backlinks tab, as `related: Cure Oven`, so it's distinct from a link in the text.
- [x] **Renaming updates them** (§4b's follow-on): rewrite the entry in `related` the way a
      wikilink is rewritten. Edit only that entry's text, so the rest of the front matter
      (comments, order, quoting) stays exactly as written. Don't load the YAML and write it back
      out.
- [x] **Search uses them already:** `related:"Cure Oven"` (9b).

---

## 15. Doing something with a search

- [x] **15a. Saved searches.** Give a search a name, and it's in the Search tab and the command palette from then on. First,
      because it's small and the rest builds on it. This one finds the tasks that were closed without a date:

  ```sql
  FROM Tasks WHERE status = 'closed' AND NOT closed LIKE '____-__-__'
  ```

  - Each `_` is one character, so `NOT ... LIKE` is true when the date is missing, empty, or not a date. It works now.
  - Done 2026-12-31 (`saved.rs`, and `app_search.rs` for the window). The bookmark button in the Search tab, or "Save This
    Search" in the palette, asks for a name. While the field is empty the saved ones are listed above the examples, with
    Rename and Delete in the right-click menu. In the palette each is `Search: <name>`, so that a project can't pass one
    off as a command.
  - **Where they're kept** (Adam, 2026-12-31): in the project's `.pyroxene/searches.json`, so that they're in Git and on every
    computer, unless the Settings name another folder. That can be one in the project, or a full path, which every project
    then shares. Choosing another folder moves nothing: the status bar says where the old ones stayed.
  - JSON, because a query has quotes of both kinds and can start with `#`. It's one search per line, sorted by name, so a
    diff shows only what changed.
  - A file that can't be read, such as one with a Git conflict in it, is never written over. The Search tab says what's wrong.
  - Enter saves, but never replaces another search. That takes a click on Replace, with the old search in view.
  - A search can only read, and `FROM` can't leave the open folder, so one that came with a project is safe to run.
- [x] **15b. "Move These Notes..."** on a search's results: pick a folder, see the list, confirm.
  - Tidying the tasks is then a saved search and a move. It knows nothing about tasks, so it does old meetings as well.
  - **Show every note before anything moves,** each with a tick, and which can't go because the folder has a file with that
    name. `folder::move_into` never replaces one.
  - **Never act on part of the results.** Search stops at 500 rows (`MOST_ROWS`), so the move has to look for all of them.
  - Links follow: `find_moved_links` already takes several moves and asks once. A script that moves files breaks the links
    that give a path. Each move goes through `App::after_move`, as one file's does, so that open tabs follow too.
  - Notes that are there already are left out, so doing it twice does nothing.
  - "Move them back" afterwards: Ctrl+Z doesn't undo a move.
  - Done 2027-01-01 (`moving.rs`, and `App::move_files` in `app_search.rs`). The folder button in the Search tab, or "Move These
    Notes" in the palette, runs the search again on a thread for every note it finds.
  - **Not through `after_move`** in the end: it would ask Git and look for links again after each of several hundred files.
    `move_files` does what it does, with those two once at the end.
  - **A note may be found for no reason:** `NOT status = open` is true of one whose front matter can't be read. Those aren't
    ticked until someone does, and neither are Typst files, because paths in them aren't updated.
  - Two found notes with the same name can't both go. Upper and lower case are the same for that on Linux too, because a
    project is shared through Git.
  - "Move Them Back" is under the search until it's changed, and in the palette until Pyroxene closes. What was renamed
    since goes back under its new name, and one whose place is taken stays, and can be tried again.
  - Only folders in the project can be chosen, because links are only followed there. A new one is made in the folder browser.
