# Pyroxene design notes

This file records *why* Pyroxene is built the way it is, so the reasons come with a fresh clone.
The other files cover the rest:

- [CLAUDE.md](CLAUDE.md): how the code is laid out, and how to build and test it
- [FEATURES.md](FEATURES.md): what's planned next, and the reasoning for each feature
- [FEATURES-COMPLETE.md](FEATURES-COMPLETE.md): the features that are done, and how each was made
- [TODO.md](TODO.md): known bugs and cleanup
- [TODO-COMPLETE.md](TODO-COMPLETE.md): the bugs that are fixed, and how

When a decision here changes, update this file in the same change.

## What Pyroxene is, and isn't

**A notes app that keeps your notes right next to your work.** Notes, research, data and analysis
scripts live together in one project folder, tracked by Git. When it's time, the same notes become a
finished document, typeset by Typst. Nothing gets copied into another tool. (FEATURES.md has the
full statement.)

**It isn't an IDE.** Programming stays in Zed. A feature that only makes sense for writing code
belongs there, not here.

**Why it exists.** Markdown Monster was the long-time favourite editor on Windows, for its layout
and its simplicity, but it only runs on Windows. On Linux and macOS that meant Obsidian, which is
resource hungry. Typora was never part of the picture. Pyroxene keeps what made Markdown Monster
good and runs everywhere.

**Markdown Monster showed what a good editor feels like. It isn't the spec.** What Pyroxene does is decided
by where Pyroxene is going.

**It's its own product, not a lookalike.** It has its own name, the Nótt (dark) and Dagr (light)
colour palettes, and its own logos. Don't bring back Markdown Monster's names, colours or artwork.

**No code or text comes from Markdown Monster.** Its licence doesn't allow passing any part of it on, so don't
look in its source or its installed files, and don't copy its messages. The first drafts of the editing
commands, the delays and some messages followed it. They were replaced in December 2026, before the first release:
the commands in `markup.rs` were written again from a description of what each should do, by a separate Claude
that wasn't shown the old code.

**What's in scope:**
- **Git:** built in, because version control is half of "next to your work".
- **AI helpers:** deferred to a later release.
- **Weblog publishing:** left out. Publishing goes through Typst instead.

## Technology choices

**Rust with egui/eframe**, for three reasons:
- **Responsiveness:** typing and scrolling must never lag.
- **Light on resources:** this is where Obsidian fell short. egui draws the window directly, with
  no browser engine inside, so the app starts fast and stays small.
- **100% pure Rust:** prefer pure-Rust crates. A dependency that links a C library, or needs one
  installed to build, is a cost to weigh before adding it. As of 2026-11-26 nothing in the build
  does: the file dialogs (`rfd`) use the pure-Rust `xdg-portal` backend on Linux, not GTK.
  One was added on 2026-12-24: HTTPS, for downloading Typst packages, goes through `ureq` and `rustls`,
  whose cryptography (`aws-lc-rs`) is C. It's built into Pyroxene with the C compiler, so there's nothing to
  install. The other ways cost more: OpenSSL has to be installed on Linux, the pure-Rust provider for
  `rustls` is still a pre-release, and `rustls` has deprecated its `ring` provider.

  Installed programs that Pyroxene *runs*, listed below, don't count against this, because they
  aren't linked into Pyroxene.

**pulldown-cmark is the one Markdown parser.** The preview turns its output into Pyroxene's own
`Vec<Block>` and draws that natively with egui, not in a browser. The outline and HTML export use
the same parser, and so does the Typst writer (`src/publish/`). Callouts are
detected by Pyroxene itself (`callout.rs`) rather than with the parser's GFM option, so every
callout type takes one path through the code (FEATURES.md §1 explains why).

**The tools already on the computer, not built-in copies:**
- **Git:** the installed `git` program, with arguments always passed as a list (never through a
  shell). This is chosen over a Git library such as `gix` or `git2` because it uses your existing
  Git configuration, credentials and SSH keys, and behaves exactly like Git on the command line.
  (`git2` would also link the C library libgit2.)
- **Spelling and grammar:** Harper (`harper-core`), built into Pyroxene, so it's the same on every
  system and there's nothing to install. Grammar is underlined in another colour than spelling,
  and any of its rules can be turned off. It's pure Rust, and the dictionary comes with it, which makes
  the program about 16 MB bigger. Words you add go into the open folder's
  `.pyroxene/dictionary.txt`, versioned with the notes that use them (FEATURES.md §6).
- **Fonts:** the system's own, so nothing but the Font Awesome icons is bundled. On Windows that's
  Segoe UI, Consolas and Segoe UI Emoji from the Windows fonts folder. On Linux it's whatever the
  desktop uses for sans-serif and monospace, found through fontconfig's `fc-match` (the program,
  not a library, as with Git), plus whichever common symbol fonts are installed. egui draws every
  glyph in one colour, so emoji are monochrome on every system.
- **Typst:** the plan follows the same pattern. The first export milestone runs your installed
  `typst` command. The `typst-syntax` parser comes in to import templates, and the `typst` crate
  for the live preview (FEATURES.md §2). Both are pure Rust.
- **Python scripts:** uv, which will come with Pyroxene as a program of its own, next to it. It's an exception to using
  what's already there: few computers have uv, and it means a script's packages, and Python itself, don't have to be
  set up by hand (FEATURES.md §3). It isn't linked in, because uv isn't made to be used as a library.

**Templates are used as they are.** Pyroxene learns what a Typst template needs when it's imported,
instead of asking templates to follow Pyroxene's conventions. Users bring templates they already
have, and editing someone else's template to suit one app isn't a fair ask (FEATURES.md §2b).

**Windows first, then Linux, then macOS. All three are goals.** Windows comes first because it's
where the work happens, including most development. Linux is next, because it's the preferred
system personally. macOS is last, because only an Intel Mac is available: Apple Silicon (ARM) builds
can be compiled but not run in-house.

The only Windows-only part left is the program icon, which other systems go without. Spelling
is Harper's on every system. Fonts come from fontconfig on Linux, and fall back to egui's built-in ones
where it isn't installed (usually macOS). Where things stand on 2026-11-30:
- **Linux:** the full test suite passes (WSL Debian, and GitHub's Ubuntu runner in CI). On
  2026-12-21 the release build ran on Fedora under Wayland with no code changes (screenshot mode).
  `scripts/install-linux.sh` installs it for one user, with a launcher entry
  (`assets/linux/pyroxene.desktop`) whose name matches the window's app_id.
- **macOS:** the tests run in CI on GitHub's Apple Silicon runners. The window hasn't been run.

CI runs on every pull request that changes more than documents, on all three systems. Its first
run found two bugs with paths that go through links (symlinks, junctions, 8.3 short names), which
don't occur on the development machine. Both are fixed, and described in TODO-COMPLETE.md.

## How the code is built, and why

**Every action goes through the `Cmd` queue.** Menus, the toolbar, keyboard shortcuts and the
command palette all push the same `Cmd` values, and `App::run` is the one place that changes
state. A feature added there works from every entry point, and tests can drive the app through
`App::run` without a window.

**Logic that never touches the screen stays out of the UI files.** `markup.rs` returns an
`Edit`, `preview.rs` returns blocks and HTML, and `spell::mask` returns text. These are plain
functions, so they're quick to test. New features should follow the same pattern: FEATURES.md asks
for `callout_header`, `to_typst` and `path_context` as pure functions.

**Documents are referred to by `Doc::id`, never by tab position.** Dialogs don't block the window,
so tabs can close while a dialog is open and positions shift. The "Unsaved changes" dialog once
closed the wrong document this way.

**Mistakes should fail to compile.** Formatting actions are a `MarkupAction` enum, not strings.
Each palette command is one `PaletteEntry` that holds its own `Cmd`, so there's no second list of
names to drift. Test lists of every action and every dialog are checked by an exhaustive `match`,
so a new one can't be left out. Each of these replaced code where a typo compiled and then failed
silently.

**Slow work runs in the background.** Git pull, push, clone and commit run on a thread
(`git::spawn`), and the window checks for the result every frame. The planned Typst compile,
script runner and link index follow the same pattern, so typing never stutters.

**Every frame redraws everything (immediate mode).** This is how egui works. Anything expensive is
cached between frames under a hash of its input (the highlighted text, the parsed preview), and
spell checking waits for a pause in typing.

**Pyroxene watches only what Git would keep.** Changes made by other programs show up by themselves
(`watch.rs`), but a build or a `.venv` shouldn't cause refreshes. On Linux there's a second reason: the
system limits how many folders one user can watch, and other editors share that limit. So ignored folders
are never watched there, rather than watched and filtered afterwards as on Windows and macOS.

## Your text is never lost

This rule outranks convenience. Each of these closes a way to lose work:

- **Saves are all-or-nothing.** The file is written to a temporary file in the same folder, synced to
  disk, then renamed over the original (`write_atomic`). A crash partway through leaves the old file.
- **A save never overwrites a change made elsewhere.** Each tab records the file's modified time and
  size. If the file changed on disk (after a Git pull, or another program saving it), Pyroxene asks
  before saving over it. Tabs without unsaved changes simply reload.
- **Unsaved text survives a crash.** Every tab with unsaved changes has a copy in Pyroxene's data
  folder, written after a 2 s pause in typing and at least every 20 s, and offered at the next start
  (`recovery.rs`). A copy is deleted only when its tab is saved or closed, or when you discard it. A
  restored tab is unsaved, so the file on disk changes only when you save. Which copies belong to a
  crash is decided by a file lock, not by a process number, because the system always drops a lock
  when its program ends, while numbers are used again.
- **Deleting a file only moves it** to the Recycle Bin or Trash, after asking, and offers to save unsaved
  text first. Where the system has no Recycle Bin for a drive, Pyroxene says so and leaves the file, because
  the usual fallback is to delete it for good.
- **Renaming, moving and making files never replaces one.** The system's own rename overwrites without
  a word, so a name that's taken is refused.
- **Settings are saved soon after they change**, not only on a clean exit, so a crash doesn't lose
  your open tabs and recent files.
- **Old settings files keep loading.** `Settings` uses `#[serde(default)]`, so a new setting never
  makes an older file fail to load.
- **Line endings round-trip.** A file opened with CRLF line endings is saved with CRLF. (A UTF-8
  byte-order mark is dropped when a file is opened, the same way everywhere a file is read.)
- **Files are saved as UTF-8, and a file in another encoding is never converted without asking.** Writing the old
  encoding back isn't offered, because it has no place for characters such as → that may have been typed since.
- **Running scripts is opt-in.** The planned script runner runs a script only when you ask for it, never because a
  `.py` file is in a folder you opened. One in Pyroxene's own templates folder runs when you pick it. One in the
  project is shown to you first, and again after it has changed, because a project can come from anyone
  (FEATURES.md §3).

## How changes are checked

- **Tests sit next to the code** in each module (`cargo test`).
- **A bug fix comes with a test that fails without the fix.** The old behaviour is briefly brought
  back to see the test fail.
- **A refactor is shown to be a move.** The old and new code are compared ignoring whitespace, and
  the same tests are run against both.
- **The UI can be tested without a window.** Tests build an app with `App::with_settings` and draw
  frames with egui's `Context` (see the dialog tests). `--screenshot` renders the whole window to a
  PNG for checking visual changes.
- **Platform claims are checked, not assumed.** `cargo check --target aarch64-apple-darwin` for
  macOS, and WSL for Linux behaviour, locally. CI runs the tests on all three systems for every
  pull request that changes code. Tests that need Git or a case-sensitive file system skip
  themselves where those aren't available.
- **One change per branch and pull request**, with the reasoning in the description.
