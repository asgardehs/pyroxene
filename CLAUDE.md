# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## What this is

Pyroxene is a native Markdown editor written in Rust with egui/eframe 0.34. It is meant to be a
notes app that keeps notes in the same folder as your work, tracked with Git. It was inspired by Markdown
Monster (a Windows app), whose licence doesn't allow copying: never take code, messages or artwork from it.
See `DESIGN.md` for why
things are built the way they are, `FEATURES.md` for the roadmap (what's still to do),
`FEATURES-COMPLETE.md` for the features that are done, `TODO.md` for known bugs, ranked by severity, and
`TODO-COMPLETE.md` for the ones that are fixed. Line numbers in the `TODO` files are from when an item was
written and may have moved since. Sections have the same numbers in both feature files, so "FEATURES.md 2b" in
a comment may be in `FEATURES-COMPLETE.md`. In the same way, "the case from TODO.md" may be in `TODO-COMPLETE.md`.

The app is Windows-first, with Linux next and macOS after that. Fonts come from the system (`fonts.rs`):
Segoe UI, Consolas and Segoe UI Emoji from `%WINDIR%\Fonts` on Windows, and the desktop's own fonts
through fontconfig (`fc-match`) on Linux. Spell checking uses Harper (`harper-core`), built in,
the same on every system (`spell.rs`). The program icon is embedded by `build.rs` through `winresource`. On
Linux the full test suite passes (in WSL and in CI), and the release build runs on Fedora under
Wayland (screenshot mode, 2026-12-21). On macOS the
tests run in CI on GitHub's Apple Silicon runners, but the window hasn't been run. Its only platform
code is in `main.rs` (screenshot mode), through a macOS-only `winit` dependency.

CI (`.github/workflows/ci.yml`) runs strict clippy and `cargo test` on Windows, Linux and macOS for
every pull request that changes more than `.md` files, with Typst installed so the tests that compare
with the `typst` program run. Its results are on the pull request. It also runs on `main`, which saves the
build cache. Run `scripts/check.sh` before every commit anyway: it finds most problems sooner.

**A release** is made by `.github/workflows/release.yml` when a tag like `v1.2.3` is pushed: the same tests, then
a zip for Windows and a tarball for Linux in a draft release, which Adam publishes. `scripts/release.py` packs
them and writes the page's text. Before the tag: the version in `Cargo.toml`, and in `CHANGELOG.md` its date,
as `## 1.2.3 (2027-01-31)`. A file that has to be in the downloads goes in `CONTENTS` in that script.

## Commands

```sh
cargo build                     # dev profile (opt-level 1, deps at opt-level 2)
cargo run -- path/to/file.md    # open files given as arguments
cargo build --release           # on Windows needs no Visual C++ runtime (.cargo/config.toml)
scripts/install-linux.sh        # Linux: release build into ~/.local, with launcher entry and icon
cargo test                      # unit tests live next to the code in each module
cargo test markup::             # tests in one module
cargo test status_in_a_new_repo # one test by name
cargo clippy --all-targets -- -D warnings  # test code too; fails on any warning
scripts/check.sh                # before a commit, on Linux: its tests, and clippy for all three systems
scripts/release.py check v1.2.3 # before a release: do the tag, Cargo.toml and the changelog agree?
scripts/make-notices.py         # after Cargo.lock changes: the third-party licences page (needs cargo-about)
```

**Checking Windows and macOS from Linux.** Code behind `#[cfg(windows)]` or `#[cfg(unix)]` is only
compiled for that system, so a Linux build can't see its warnings, such as an import left unused on
Windows. Strict clippy for the other two targets catches them before CI does, and `scripts/check.sh`
runs it. `psm` (through `stacker` and Typst) and `aws-lc-sys` (HTTPS) compile C for the target, so each
needs a C compiler for it. On Fedora: `sudo dnf install clang llvm mingw64-gcc`, plus `rustup target add
aarch64-apple-darwin x86_64-pc-windows-gnu`. A separate target folder keeps these builds apart from
the Linux one. By hand:

```sh
# macOS: some of the C needs Apple's headers, so the script compiles each file as if it were empty
CARGO_TARGET_DIR=target/cross CC_aarch64_apple_darwin=$PWD/scripts/clang-macos-check.sh AR_aarch64_apple_darwin=llvm-ar \
  cargo clippy --target aarch64-apple-darwin --all-targets -- -D warnings
# Windows: MinGW brings windows.h; gnu instead of the shipped msvc, but the same cfg(windows) code
CARGO_TARGET_DIR=target/cross cargo clippy --target x86_64-pc-windows-gnu --all-targets -- -D warnings
```

Linux tests run in WSL (Debian), with their own target folder so they don't disturb the Windows build.
From Git Bash, set `MSYS_NO_PATHCONV=1` first so the `/mnt/c` path isn't rewritten:

```sh
wsl -d Debian -- bash -lc 'cd /mnt/c/dev/pyroxene && CARGO_TARGET_DIR=$HOME/pyroxene-linux-target cargo test'
```

Screenshot mode renders the UI headlessly, saves a PNG and exits:

```sh
cargo run -- --screenshot shots/now.png shots/sample.md
```

This mode uses default settings, never saves settings, skips the background Git polling, and takes the
capture around frame 120. Use it to check UI changes visually. `shots/` is gitignored.

Some tests depend on the machine. The `git.rs` tests run the real `git` program in a temp folder and skip themselves if
Git isn't installed. `status_keeps_files_that_differ_only_in_case_apart` also skips itself where file names ignore case
(Windows), so it only really runs on Linux. The `spell.rs` tests run Harper, which is built in, so they run everywhere.
Export compiles inside Pyroxene, so its tests always run. The Typst writer's compile tests and the preview's comparison
with `typst compile` (in `world.rs`) run the installed `typst` program and skip themselves if Typst isn't installed.

## How work is done here

These are Adam's rules for this repo. `DESIGN.md` has the reasons behind the code itself.

**Branches and pull requests**

- One branch and one pull request per item (`fix/...`, `feat/...`, `chore/...`, `docs/...`),
  branched from an up-to-date `main`.
- Work `TODO.md` items in the order Adam picks (top to bottom unless he says otherwise). An item that's done is
  ticked, and moved from `TODO.md` to the same section of `TODO-COMPLETE.md`, in the same pull request. Add
  anything new you find but don't fix to `TODO.md`.
- A feature that's done is ticked, and moved from `FEATURES.md` to the same section of
  `FEATURES-COMPLETE.md`, in the same pull request.
- A change that people using Pyroxene will notice gets a line in `CHANGELOG.md`, in the same pull request.
- Adam merges pull requests on GitHub himself and then says "merged". Only then start the next branch.
- **Ask before committing or pushing.** `.claude/settings.json` enforces this with `ask` permission
  rules, so Claude Code asks even in auto mode. Keep it covering every way to commit or push.
- **Documents:** a new document can go straight to `main`. A major change to an existing document
  goes on a `docs/...` branch and is merged through a pull request, because Git history is the
  revision log, the way a QMS keeps one for controlled documents. Small edits go straight to `main`
  only when Adam says so.
- Commit messages and pull request descriptions say *why* the change was made and how it was checked. A pull
  request's description follows the template for its kind in `.github/PULL_REQUEST_TEMPLATE/` (`bug.md`,
  `feature.md`, `chore.md`, `docs.md`), or else the general one, `.github/pull_request_template.md`.

**Checking changes**

- **A bug fix comes with a regression test.** Briefly bring the old behaviour back to see the test
  fail, then restore it.
- **A refactor is shown to be a move.** Diff the old and new code ignoring whitespace, and run the
  same tests against both.
- **Check, don't assume.** Platform claims get the macOS check or the Linux tests above, and the CI
  run on the pull request. Facts written
  into the docs are checked against the code first.
- `cargo test` passes and `cargo clippy --all-targets -- -D warnings` reports **zero warnings**. Fix
  a warning rather than silence it. Where code is kept on purpose but not used yet (like palette
  colours in `theme.rs`), mark it `#[expect(dead_code, reason = "...")]`, not `#[allow]`: `expect`
  complains once the code is used, so the marker can't go stale.
- UI code can be tested without a window: build an app with `App::with_settings(Settings::default(),
  None)`, make a `Context::default()`, call `crate::setup_fonts(&ctx)`, and draw frames with
  `ctx.run(RawInput { .. }, ..)`. See the tests in `app_dialogs.rs`. Screenshot mode never opens a
  dialog, so dialog changes need these tests.
- Line endings vary by file: most use CRLF, and some use LF. Keep each file's existing endings.

## Architecture

**One `App` struct, split over several files.** `App`, `Doc`, `Cmd` and `Dialog` are defined in
`app.rs`. The `impl App` blocks are spread across:

- `app_cmd.rs`: `App::new`, `run(cmd)` (the big command dispatcher), keyboard shortcuts (`handle_keys`),
  open and save, Git actions, `drain`, and `screenshot_step`
- `app_ui.rs`: the main toolbar (the main menu behind its ☰ button, the folder and Git branch
  widgets, command search, the window's commands), the editor's formatting toolbar, the tool strip
  on the left, and the sidebar island (files tree, outline, search, backlinks). Also the chrome's shared
  pieces: `icon_button`, and `island_fill` / `island_edge` for the rounded panels.
- `app_main.rs`: start page, tabs, find bar, editor, preview pane, and status bar
- `app_pages.rs`: which files have a preview (`has_preview`: notes and Typst files, not code or plain
  text), and the preview pane's pages (FEATURES.md 2d): always for a `.typ` file, and for a note
  when its tab's "Markdown | Pages" switch (`Doc::pages`, not saved) is on. It asks `publish::live`
  for compiles, turns the pages into textures, and lists errors above them.
- `app_dialogs.rs`: every modal dialog, one method per `Dialog` variant (`link_dialog`,
  `git_commit_dialog`, ...). Each returns an `Outcome { keep, cmds, edit }`, which `dialogs()` applies. A
  new dialog needs a `Dialog` variant, a method, a line in `dialogs()`, and an entry in `every_dialog`
  in the tests (the compiler points you there). While a dialog is open the editor doesn't have the keyboard
  (`handle_keys` takes it away and gives it back).
- `app_switcher.rs`: the quick switcher (Ctrl+P): its popup, keys, and the row that makes a new note. While
  it's open, the document's own keys (`DOC_KEYS`) do nothing.
- `app_search.rs`: the sidebar's Search tab (Ctrl+Shift+F): its field, results and folder suggestions.
  `poll_search` runs the search again when the query, the folder or an open document changed. Also the saved searches:
  `poll_saved` reads them again when `Searches::stale` is set or the settings name another folder.
- `app_links.rs`: `Cmd::FollowLink`, for every link clicked in the preview or Ctrl+clicked in the editor
  (`EditorLinks` finds the one under the mouse), and what the preview shows of
  a note's links (`PreviewLinks`: the `related` line and which links are broken). Also the sidebar's Backlinks
  tab, with what the note itself links to (`Notes::outgoing`), which draws its rows with `App::result_rows` from
  `app_search.rs`, and updating links after a rename
  (`find_moved_links`, then `Dialog::UpdateLinks`, then `update_moved_links`).
- `app_loop.rs`: `impl eframe::App` (`logic` / `ui` / `on_exit`), **the per-frame main loop**. `logic`
  runs every frame, even while the window is minimized, so anything that must not wait for the window
  to be seen goes there (the close guard, polling, the title); it never draws. `ui` runs only while the
  window can be seen: it lays out the panels and calls into the files above.

**Every action goes through the `Cmd` queue.** UI code pushes onto `self.queue` and doesn't change state
directly. `drain()` runs the queued commands through `App::run`, both mid-frame and after the dialogs are
drawn. New features should add a `Cmd` variant and a branch in `run`, not change state inside widget
code. The command palette is one table, `PALETTE` in `app.rs`, of `PaletteEntry { name, keys, cmd }`.
Choosing an entry pushes its `cmd` directly, so to add a palette command you add one `entry(...)` line. The
`keys` text is only for display (in the palette and the Keyboard Shortcuts dialog). The keys themselves
are the `GLOBAL_KEYS` and `DOC_KEYS` tables in `app_cmd.rs`, which `handle_keys` reads. A change to
either side must keep them in step: `palette_shortcut_text_matches_the_real_keys` fails otherwise.

**Pure logic stays out of the UI modules, where it's easy to test:**

- `markup.rs`: the formatting commands (bold, lists, headers, quotes and so on). `apply(action, text,
  sel, cfg)` takes a `MarkupAction` (the same enum `Cmd::Markup` carries) and returns an `Edit { text,
  sel }`, or `None` when there's nothing to do. A new action needs a variant, an arm in `apply`, and an
  entry in the `ALL` list in the tests (the compiler points you there). It works in **character
  indices**, not bytes, to match egui's `CCursor`. Use `byte_of` / `char_count` when converting.
- `preview.rs`: pulldown-cmark → a simple `Vec<Block>` → drawn with egui. The same module also handles
  HTML export (`to_html_fragment` / `to_html_page`), the outline, and stripping front matter.
- `pictures.rs`: the pictures the preview shows for a note's images. `files` finds a note's image files, leaving
  out those that mustn't be opened without a click (web and network addresses). `Pictures` reads them on a thread:
  first every image's size, then the picture at the width it's drawn, once it's nearly in view. The preview
  only draws what's there and lists what it wants (`preview::Ctx::wanted`).
- `highlight.rs`: builds the editor's syntax-coloured `LayoutJob` for Markdown. It also draws the
  spelling underlines.
- `code_colours.rs`: the same for Python, TOML and YAML (through `syntect`, with the definitions Typst
  already carries) and Typst (`typst-syntax`'s own highlighter). `Language::of` picks by the file's
  extension; anything else that isn't Markdown is plain text. `Colours` keeps the reader's state after
  each line, so an edit rereads only the lines it can change, and a long file is read over several
  frames. A theme's colours for code are its `Syntax` (`theme.rs`).
- `folder.rs`: the folder browser's list of files, and making, renaming and moving them
  (`create_note`, `create_folder`, `rename`, `move_into`, and `check_name` for names Windows refuses).
  None of them replaces a file. A name is typed in the tree: `Naming` holds it, and `name_field` in
  `app_ui.rs` draws it. After a rename or move, `App::follow` gives the new path to everything that
  kept the old one (tabs, settings, the tree's open folders), so a new place that keeps paths belongs
  there, and in `App::delete_path`. `to_trash` deletes to the Recycle Bin or Trash, never for good. After
  changing it, run its real test by name on Linux and Windows:
  `cargo test deleted_files_are_in_the_real_trash -- --ignored`. `show_in_files` opens the system's file
  manager, and `open_outside` a file's own program; their real test is `the_real_file_manager_opens`. Only
  what `is_document` lists may be opened with a click: the system runs a program or script it's given.
- `note_templates.rs`: templates for new notes (`templates/notes/*.md.j2`, FEATURES.md 9c), filled in by `minijinja`.
  `Template::parse` reads the block for Pyroxene and works out what to ask; the format is described at the top of the
  file. `Form` is a template being filled in, and `Form::create` writes the note, never over another. What Pyroxene
  supplies is in `Given`; a new blank goes there and in `GIVEN`, or it's asked for. The dialogs are `PickNoteTemplate`,
  `NewNote` and `NewNoteTemplate`. `parts` finds a template's tags and front matter for the editor's colours
  (`highlight::template_job`) and the spell checker (`prose.rs`). A new template starts as `note_templates/new.md.j2`.
  "New from Typst Template" is something else (`publish/starter.rs`).
- `notices.rs`: the licences of everything Pyroxene is built from, as a page About opens (`Cmd::ThirdPartyLicences`).
  `scripts/make-notices.py` makes it, with `about.toml` for the licences a crate may have, and a test fails when
  Cargo.lock has changed since. A font, icon set or other work added to the repository goes in the script's `OURS`.
- `images.rs`: images pasted or dropped into a note (FEATURES.md V1.4). `Place` says where a note's images go
  (`Settings::image_folder`): `save` writes a pasted picture as a PNG, `add` copies an image file unless it's in
  the project already, and both give the address for the link. `PasteKey` notices a Ctrl+V that egui says
  nothing about, because there was no text. `App::clipboard` reads the real clipboard, and tests put their own there.
- `switcher.rs`: what the quick switcher finds. `Finder` lists the open folder's text files on a thread of
  its own, leaving out what Git ignores (`watch::Rules`), with each note's `title`. `rank` is the pure
  function that matches and orders them.
- `search.rs`: searching the folder's notes. `parse` reads a query (words, `field:value`, then `FROM` a
  folder and `WHERE` conditions in the style of SQL, described at the top of the file), `search_text`
  tests one note, and `run` goes through the folder with `switcher::walk`. `Searcher` runs it on a thread.
- `saved.rs`: searches kept under a name, in `searches.json`. `file` says where that is (`Settings::searches_folder`, or the
  project's `.pyroxene`), and `change` adds, renames or deletes one. It reads the file again first, and never writes over
  one it can't read.
- `moving.rs`: moving the notes a search found. `Moving` runs the search again on a thread for every note (`Job::every`),
  and says which can't go into the chosen folder (`stays`). `App::move_files` in `app_search.rs` moves them, and looks at
  the links once for all. `Moved` is kept for moving them back.
- `links.rs`: links between notes. Read a note's Markdown with `links::events`, not with pulldown-cmark's
  `Parser`: it's the same events with the wikilinks tidied up. `Notes::resolve` decides which file a name
  or path means, for `[[wikilinks]]` and for front matter fields such as `related`
  (`Settings::link_fields`). `Index` lists the folder's files and reads the notes' links on a thread, again
  whenever `FolderBrowser::refresh` was called; only changed notes are read again. `Notes::backlinks` gives the
  notes that link to a file. A new kind of link belongs in `note_links`, or backlinks won't count it, and in
  `relink::places`, or a rename can't update it. Check a path from a note or a template with `on_network` before
  looking for it on disk unasked: on Windows, only looking for `\\server\share` signs in to that computer.
  After a click, ask first with `App::ask_other_computer`.
- `relink.rs`: what a rename or move does to links. `plan` compares where each link led before
  (`Notes::before`) with where it leads now, and `Rewrite::apply` changes a note's text. An edit is kept only if
  reading the note again shows that link right and every other link as it was.
- `file_icons.rs`: which icon each file and folder in the folder browser gets (by whole name, then
  extension, as VS Code does), and the icons as textures. The icons are the Material Icon Theme's SVGs
  (`assets/icons/README.md`). `file_icons/tables.rs` is made by `assets/icons/make_tables.py` from the
  theme's own lists, so run that again rather than editing the tables.
- `fonts.rs`: which installed font files the window uses, found once per run. On Windows the
  Segoe UI family and Consolas; elsewhere it asks `fc-match` for the desktop's sans-serif and
  monospace fonts (regular and bold) and a few symbol fonts, keeping only outline fonts, which
  egui can draw. `setup_fonts` in `main.rs` turns them into egui's font families.
- `gutter.rs`: the line numbers' numbering, worked out from the laid-out rows (which row starts
  which line, with word wrap). `draw_gutter` in `app_main.rs` paints it.
- `spell.rs`: spelling and grammar checking with Harper. `Checker::check(text)` returns `Finding`s by character
  position, each with its rule (`SpellCheck` is spelling, every other rule grammar), message and fixes, no two
  overlapping. Harper skips code, front matter, URLs and HTML itself; `mask()` hides `:emoji:`, `[[wikilinks]]` and
  callout markers. Rules can be turned off (`Settings::rules_off`, `check_grammar`). `Speller` runs the checks on a
  thread of their own, because Harper's first check takes about a second, and holds the project's word list
  (`.pyroxene/dictionary.txt` in the open folder) and the words ignored this session. `update_spelling` (`app_cmd.rs`)
  sends it the text and takes the results.
- `prose.rs`: what the spell checker reads in a code file: the comments and docstrings of Python, TOML
  and YAML, and a Typst file's text and comments. `of` builds a small Markdown text of them and keeps
  where each character came from. `Checker::check_file` checks that and moves the findings back,
  leaving out names from the code, and any finding that isn't one unbroken piece of the file (its fix
  would delete what's between).
- `recovery.rs`: crash recovery. `Recovery::update` (called every frame from `logic`, through
  `update_recovery` in `app_cmd.rs`) keeps a copy of each unsaved tab's text in this run's own
  folder under the data folder; `find` returns the copies a crash left, for `Dialog::Recover`. A
  file lock tells a crashed run's folder from a running one's. `Recovery::root` is None in tests
  and screenshot mode, so they never write there.
- `update.rs`: the check for a new version, off until turned on in Settings. `Check::poll` (every frame, from
  `logic`) asks GitHub once a day on a thread, and keeps the answer in the settings. `Check::ask` is None in tests
  and screenshot mode. It only understands release tags like `v1.2.3`. `web.rs` has the HTTPS connection it shares
  with `publish/packages.rs`. Nothing else in Pyroxene goes online by itself, and README.md says so.
- `watch.rs`: notices changes other programs make in the open folder. `Watcher` works on a thread of
  its own (`notify`), leaves out what Git ignores (`Rules`), and sends one `News::Changed` per burst,
  which `poll_watcher` in `app_cmd.rs` turns into a refresh of the tree, the Git badges and open tabs.
  On Linux it watches folder by folder (`Tree`), elsewhere the whole tree at once. `App::watch_folder`
  is false in tests and screenshot mode.
- `git.rs`: runs the system `git` program, always with arguments passed as a list. Slow jobs (pull, push,
  clone, commit) run on a thread through `git::spawn(Job)` → `Receiver`, which `App::poll_git` checks every
  frame. `StatusCache` supplies the status badges in the folder browser and refreshes about every 10 s, or sooner
  when `watch.rs` sees a change.
- `publish/`: everything for publishing through Typst (FEATURES.md §2) lives in this folder. It isn't named `typst`
  because a local module of that name would hide the `typst` crate the live preview needs. `writer.rs` has
  `to_typst(md, &TypstOptions)`, which walks pulldown-cmark's events the way the HTML export does and knows nothing
  about any one template. `export.rs` is Export to Typst: it reads a template's `template.json`, writes `<note>.typ`
  next to the note and compiles it into the PDF on a thread, inside Pyroxene (`DocWorld::pdf`, through `typst-pdf`).
  `import.rs` reads a template with `typst-syntax` (nothing in it runs) to find its entry function and fields, and
  writes that `template.json`. `world.rs` compiles Typst in memory (`DocWorld`, Typst's `World`), and `live.rs` runs
  those compiles and renders the pages on one thread for the preview, compiling only the newest job. `packages.rs` finds
  `@preview/...` packages in the `typst` program's folders and downloads missing ones, only after a click
  (`Cmd::DownloadPackages`, or an export). `App::packages` is None in tests and screenshot mode. After changing it, run
  its real test on Linux and Windows: `cargo test the_real_server -- --ignored`. `library.rs` lists the templates: the
  project's `templates/`, Pyroxene's own in its data folder (`App::own_templates`, None in tests and screenshot mode),
  ones linked where they are, and the built-in one (`publish/pyroxene/`), which stands for "none chosen": its
  `template.json` path is None everywhere (`Template::open`), and an export writes it into the document.

**Caching between frames:** the highlight job and the parsed preview are cached under a hash of the text
plus settings (`hash_str`, `hl_cache`, `pv_cache`, `pv_doc`). `last_edit`, when the text last
changed, debounces spell checking and both previews.

**Theming:** `theme.rs` holds the window chrome colours (the user's Nótt dark and Dagr light palettes),
the editor themes and the preview themes. `apply_visuals` applies them again only when dark/light
changes. The window follows JetBrains' "Islands" look: the main toolbar, tool strip and status bar
sit on a darker `frame`, and the sidebar and editor are rounded `island`s with a gap between
(`ISLAND_RADIUS`, `ISLAND_GAP`). An island's corners are cut after its content is drawn
(`island_edge`), so content may paint square backgrounds. The chrome's icons are Lucide line icons
(`ui_icons.rs`, `assets/ui/`), drawn white and tinted. The folder browser's and tabs' file icons are
the Material SVGs (`file_icons.rs`), and the preview's callouts use Font Awesome (the `"fa"` font
family). There are also `"bold"` and `"mono-bold"` families, set up in `main.rs`.

**Settings:** `settings.rs` saves to `dirs::config_dir()/Pyroxene/settings.json`. The struct uses
`#[serde(default)]` so older settings files still load, and it must stay that way. Settings are saved
about a second after they change (`autosave_settings`) and again on exit, always with `write_atomic`.
In screenshot mode and in tests there's no settings file (`settings_file` is `None`), so the real one is
never touched.

**Docs/tabs:** `self.docs: Vec<Doc>` and `self.active: Option<usize>`. Each `Doc` has a unique `id`,
which the editor widget uses for its `Id` and which the caches use as a key. Commands and dialogs refer
to documents by `Doc::id` (`Cmd::CloseDoc`, `Cmd::ActivateDoc`, `Dialog::ConfirmClose`), never by tab
position, because positions shift when a tab closes. New code must do the same. When a file is opened
(`open_path`), its UTF-8 BOM is removed and CRLF line endings are converted to LF in memory. The `crlf`
flag records this so `save_doc` can write CRLF back. `read_text` also reads Windows-1252 and UTF-16, and `not_utf8`
records that, so that `save_doc` asks before it writes UTF-8 over such a file. Anything new that writes a tab's text over
its file has to ask too.

## Codebase Search (SocratiCode)

This project is indexed with SocratiCode. Always use its MCP tools to explore the codebase
before reading any files directly.

### Workflow

1. **Start most explorations with `codebase_search`.**
   Hybrid semantic + keyword search (vector + BM25, RRF-fused) runs in a single call.
   - Use broad, conceptual queries for orientation: "how is authentication handled",
     "database connection setup", "error handling patterns".
   - Use precise queries for symbol lookups: exact function names, constants, type names.
   - Prefer search results to infer which files to read — do not speculatively open files.
   - **When to use grep instead**: If you already know the exact identifier, error string,
     or regex pattern, grep/ripgrep is faster and more precise — no semantic gap to bridge.
     Use `codebase_search` when you're exploring, asking conceptual questions, or don't
     know which files to look in.

2. **Follow the graph before following imports.**
   Use `codebase_graph_query` to see what a file imports and what depends on it before
   diving into its contents. This prevents unnecessary reading of transitive dependencies.
   - **Before modifying or deleting a file**, check its dependents with `codebase_graph_query`
     to understand the blast radius.
   - **When planning a refactor**, use the graph to identify all affected files before
     making changes.

3. **Use Impact Analysis BEFORE refactoring, renaming, or deleting code.**
   The symbol-level call graph (`codebase_impact`, `codebase_flow`, `codebase_symbol`,
   `codebase_symbols`) goes one step deeper than the file graph: it knows which
   functions and methods call which.
   - `codebase_impact` answers "what breaks if I change X?" (blast radius — every file
     that transitively calls into the target).
   - `codebase_flow` answers "what does this code do?" by tracing forward from an entry
     point. Call with no `entrypoint` to discover candidate entry points (auto-detected
     via orphans, conventional names like `main()`, framework routes, tests).
   - `codebase_symbol` gives a 360° view of one function: definition, callers, callees.
   - `codebase_symbols` lists symbols in a file or searches by name.
   - Always prefer these over reading multiple files when the question is about
     dependencies between functions, not concepts.

4. **Read files only after narrowing down via search.**
   Once search results clearly point to 1–3 files, read only the relevant sections.
   Never read a file just to find out if it's relevant — search first.

5. **Use `codebase_graph_circular` when debugging unexpected behaviour.**
   Circular dependencies cause subtle runtime issues; check for them proactively.
   Also run `codebase_graph_circular` when you notice import-related errors or unexpected
   initialisation order.

6. **Check `codebase_status` if search returns no results.**
   The project may not be indexed yet. Run `codebase_index` if needed, then wait for
   `codebase_status` to confirm completion before searching.

7. **Leverage context artifacts for non-code knowledge.**
   Projects can define a `.socraticodecontextartifacts.json` config to expose database
   schemas, API specs, infrastructure configs, architecture docs, and other project
   knowledge that lives outside source code. These artifacts are auto-indexed alongside
   code during `codebase_index` and `codebase_update`.
   - Run `codebase_context` early to see what artifacts are available.
   - Use `codebase_context_search` to find specific schemas, endpoints, or configs
     before asking about database structure or API contracts.
   - If `codebase_status` shows artifacts are stale, run `codebase_context_index` to
     refresh them.

### When to use each tool

| Goal | Tool |
|------|------|
| Understand what a codebase does / where a feature lives | `codebase_search` (broad query) |
| Find a specific function, constant, or type | `codebase_search` (exact name) or grep if you know already the exact string |
| Find exact error messages, log strings, or regex patterns | grep / ripgrep |
| See what a file imports or what depends on it | `codebase_graph_query` |
| Check blast radius before modifying or deleting a file | `codebase_impact` (symbol-level) or `codebase_graph_query` (file-level) |
| **What breaks if I change function X?** | `codebase_impact target=X` |
| **What does this entry point actually do?** | `codebase_flow entrypoint=X` |
| **List entry points in this codebase** | `codebase_flow` (no args) |
| **Who calls this function and what does it call?** | `codebase_symbol name=X` |
| **What functions/classes exist in this file?** | `codebase_symbols file=path` |
| **Search for symbols by name across the project** | `codebase_symbols query=X` |
| Spot architectural problems | `codebase_graph_circular`, `codebase_graph_stats` |
| Visualise module structure | `codebase_graph_visualize` |
| Verify index is up to date | `codebase_status` |
| Discover what project knowledge (schemas, specs, configs) is available | `codebase_context` |
| Find database tables, API endpoints, infra configs | `codebase_context_search` |
