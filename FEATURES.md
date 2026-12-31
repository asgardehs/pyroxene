# Pyroxene Feature List

Started 2026-11-25 and reworked the same day around what Pyroxene is for.
Bug fixes and cleanup live in [TODO.md](TODO.md). What has to be done for version 1.0 is in
[v1: what 1.0 needs](#v1-what-10-needs).

## What Pyroxene is

> **A notes app for keeping your notes right next to your work: in the same folder,
> version-controlled with Git, and ready to become a finished document.**

Notes, research, data, and analysis scripts live together in one project folder. When it's
time, the same notes become a report, a long-form paper, or whatever you need, typeset by
Typst in the template you pick. Nothing gets copied into another tool, and Git keeps the
history of all of it.

**It isn't an IDE.** Programming stays in Zed.

| The promise | What already exists | What this list adds |
|---|---|---|
| A notes app | editor, preview, file browser, outline, tabs, find | callouts (§1), linking notes (§4), finding and capturing notes (§9), spelling and grammar on every system (§6), line numbers (§7), AI agents of your choosing (§8) |
| Next to your work, version-controlled | folder browser, built-in Git | running analysis scripts (§3) |
| Ready to become a finished document | HTML export | **publishing to Typst (§2)**, editing templates (§5) |

## What's finished

Finished parts are in [FEATURES-COMPLETE.md](FEATURES-COMPLETE.md), under the same section numbers. When an
item here is done, tick it, say how it was done, and move it there.

| Section | What it is | Still to do here |
|---|---|---|
| [V1.1](FEATURES-COMPLETE.md#v11-crash-recovery-for-unsaved-text) | Crash recovery for unsaved text | |
| [V1.2](FEATURES-COMPLETE.md#v12-file-operations-in-the-folder-browser) | File operations in the folder browser | |
| [V1.3](FEATURES-COMPLETE.md#v13-notice-changes-made-outside-pyroxene) | Changes made outside Pyroxene | |
| [V1.4](FEATURES-COMPLETE.md#v14-paste-or-drop-an-image-into-a-note) | Images pasted or dropped into a note, and shown in the preview | |
| [§1](FEATURES-COMPLETE.md#1-callouts-admonitions) | Callouts | |
| [§2a](FEATURES-COMPLETE.md#2a-the-typst-writer-milestone-1-replaces-md2typpy) | The Typst writer | |
| [§2b](FEATURES-COMPLETE.md#2b-templates-import-them-as-they-are) | Importing templates | |
| [§2c](FEATURES-COMPLETE.md#2c-per-document-settings-in-front-matter) | Settings in front matter | cover lines out of the body |
| [§2d](FEATURES-COMPLETE.md#2d-live-document-preview-the-typst-crate-inside-pyroxene) | Live document preview | |
| [§2e](FEATURES-COMPLETE.md#2e-export) | Export | |
| [§3 C](FEATURES-COMPLETE.md#option-c-minijinja-templates-in-rust-with-no-python) | Filling in templates with `minijinja` | the rest of §3 |
| [§4](FEATURES-COMPLETE.md#4-linking-notes-wikilinks-path-completion-backlinks), [§4b](FEATURES-COMPLETE.md#4b-backlinks-that-keep-themselves-up-to-date), [§4c](FEATURES-COMPLETE.md#4c-links-in-the-editor) | Wikilinks, backlinks, links that survive a rename, links in the editor, outgoing links | 4a (paths, and names after `[[`), broken-link report |
| [§6](FEATURES-COMPLETE.md#6-spelling-and-grammar-with-harper) | Spelling and grammar | |
| [§7](FEATURES-COMPLETE.md#7-line-numbers) | Line numbers | |
| [§9a](FEATURES-COMPLETE.md#9a-quick-switcher) | Quick switcher | |
| [§9b](FEATURES-COMPLETE.md#9b-search-across-the-project) | Search | more of SQL, if it's missed |
| [§9c](FEATURES-COMPLETE.md#9c-note-templates) | Note templates | script templates, a preview |
| [§9e](FEATURES-COMPLETE.md#9e-links-in-front-matter-related) | Links in front matter | completion |

## Suggested order

| Step | What you get | Builds | Why this order |
|---|---|---|---|
| 15. Doing something with a search | Saved searches, moving the notes a search found | a list of searches, moving several files at once | Small, needs no Python, and §9d and §13 build on it |
| 3. Analysis runner | Rerun scripts, and the figures refresh | a background script runner, a sandbox | Feeds fresh figures into 2d. Off until it's turned on |
| 4. Linking notes | Wikilinks, path completion, backlinks | completion popup, link index | Quality of life for the notes side |
| 5. Editing `.typ` files | Completions and errors while writing templates | LSP client for Tinymist | You edit templates less often than notes |
| 8. AI agents through ACP | Ask an AI agent about your notes, and review its edits before they land | an ACP client: agent process, chat pane, permission and diff dialogs | After the Typst work. Pyroxene holds no models or API keys; you bring the agent |
| 9. Notes day to day | Quick switcher, search with front matter filters, note templates, the daily note, `related` as links | a search thread, a template picker, one link resolver shared with §4 | 9a, 9b, 9c and 9e are done. 9d waits for `search` in templates (9c) |

---

## v1: what 1.0 needs

Added 2026-12-09. Version 1.0 is the first version someone else could install and trust with their
notes. It's ready when the promise at the top of this file holds without workarounds:
- notes are **found** (by name and by what they say)
- notes are **created** in the right shape, in the right place
- notes are **linked**, and the links survive renames
- **text is never lost** (DESIGN.md's rule)
- it **installs** like any other program

Everything below is either already planned in this file (linked, not repeated), new here, or a
TODO.md item to clear first. What isn't listed waits until after 1.0.

### Already planned: do these as written there

All of these are done. They're in [FEATURES-COMPLETE.md](FEATURES-COMPLETE.md#already-planned-do-these-as-written-there).

### New for 1.0

#### V1.5 Release: something people can install

What's done is in [FEATURES-COMPLETE.md](FEATURES-COMPLETE.md#v15-release-something-people-can-install).

Nothing is left here.

#### V1.6 Which systems 1.0 is for

What's done is in [FEATURES-COMPLETE.md](FEATURES-COMPLETE.md#v16-which-systems-10-is-for).

- [ ] **Run the window on a real Linux desktop**, and fix what's broken. Started 2026-12-21: the
      release build runs on Fedora under Wayland and opens from the app launcher with its icon
      (`scripts/install-linux.sh`). Still to do: use it for real notes for a while.

#### V1.7 Smaller items

What's done is in [FEATURES-COMPLETE.md](FEATURES-COMPLETE.md#v17-smaller-items).

Nothing is left here.

### After 1.0

**Asked for first** (Adam, 2026-12-28, from using 1.0.0):
- A choice of font for the editor: §10
- "New Note from Template" in the folder browser's right-click menu: §9c
- A Git panel, with the changes, the commit message and the history: §11

**From comparing Pyroxene with other notes apps** (2026-12-30: Obsidian, Notion, OneNote, Evernote and Apple Notes):
- Suggestions while typing `[[`, with the rest of path completion: §4a
- Math: §12
- Tasks that can be ticked in the preview, and found across the project: §13
- Saving by itself, as a setting: §14

**Automations without scripts** (Adam, 2026-12-31): what his own scripts do for his notes, built in, so that nobody has
to run code they can't read:
- Saved searches, and moving the notes a search found: §15
- "Close Task", which sets the status and the date together: §13c
- A search inside a note template: §9c, and the daily note, which is made with one: §9d

**The rest:**
- Signing the Windows program through [SignPath](https://signpath.org/), which only takes projects that are
  already released. Its step has a place in `.github/workflows/release.yml`.
- §3 the analysis runner, for data work, with its sandbox
- §5 editing `.typ` files with Tinymist
- macOS (V1.6): run the window on a real Mac, its fonts, spelling, and "Reveal in Finder"
- §8 AI agents through ACP
- The remaining "Ideas to consider"

---

## 2. Publish to Typst (the main feature)

**Goal:** `md2typ.py`, made general and built in. You write notes in Markdown, pick a template,
see the finished document as you type, and export the PDF. Any Typst template works as it is,
including other people's, which a public release needs (2b).

### 2c. Per-document settings in front matter

What's done is in [FEATURES-COMPLETE.md](FEATURES-COMPLETE.md#2c-per-document-settings-in-front-matter).

- [ ] Move the `**Prepared by:**` and similar lines out of the body and into front matter, so the
      body is only content

## 3. Running analysis scripts and templates (Python)

Your analysis scripts (cleaning up CSVs, making graphs) live in the project folder next to the
notes. Pyroxene runs them, and what they produce, such as SVG figures and CSV tables, feeds the
documents in §2. The same runner handles templates that insert text at the cursor.

**For data work, not for keeping notes in order** (Adam, 2026-12-31). Pyroxene is public, and not everyone who uses it reads
Python or looks at what they're about to run. So whatever most people need is built in and needs no script: the daily
note (§9d), closing tasks (§13c), tidying a folder (§15b). What's left for Python is pandas and matplotlib.

**Decided 2026-12-30** (Adam): scripts are Python, run by [uv](https://docs.astral.sh/uv/), which comes with Pyroxene.
Text with blanks to fill in stays with `minijinja` (Option C below, done). What else was looked at is
[at the end](#considered-and-not-chosen) of this part.

**Why uv:**
- **Each script lists its own packages,** in a comment block at the top (PEP 723). So it still runs on another computer, or
  in a year, and two scripts can need different versions.
- **Python doesn't have to be installed.** uv uses the one that's there if it fits, and can download one if not.

```python
# /// script
# requires-python = ">=3.11"
# dependencies = ["matplotlib"]
# ///
import json, sys
ctx = json.load(sys.stdin)   # {"batch_number": "2026-117", "chemical": "Acetone", ...}
print(f"## Batch {ctx['batch_number']}\n\n- Chemical: {ctx['chemical']}")
```

### Which scripts may run

A script can do anything you can: read files, delete them, send them somewhere. A project folder can come from anyone, and
showing a script to someone who doesn't read Python protects nothing: they click Run to get their figure. So the rules have
to hold for a person who clicks without understanding:

- [ ] **Off until it's turned on,** in the Settings, which say that it's for people who write their own scripts. A project
      can't turn it on. It could be on for everyone once [the sandbox](#the-sandbox) works on Windows.
- [ ] **Nothing runs by itself.** Not because a folder or a note was opened, and not because a note's front matter names a
      script. Only after a click or a command.
- [ ] **A script in Pyroxene's own templates folder** (`dirs::data_dir()/Pyroxene/templates/`) runs when it's picked. Only
      you put scripts there.
- [ ] **A script in the project asks first,** the first time: a dialog with its path, the packages it lists, and a button that
      opens it to read. "Rerun analysis" asks once for all of its scripts that are new or changed.
  - It also says what the script can reach, which anyone can judge: "It can change files in this project, and nothing else".
- [ ] **It asks again when the script has changed,** so a pull can't bring in other code unseen. Keep a hash of what was
      allowed, with its path.
  - A script can import a file beside it (`import oven_utils`), and that one can change too. So the hash has to cover the
    `.py` files in the script's folder, and in the folders inside it.
  - What was allowed is kept in Pyroxene's data folder, never in the project: a project mustn't be able to allow itself.
  - Decide: while you're writing a script in Zed, every run asks. Perhaps "Always allow in this project", which
    the dialog explains, and Settings can take back. The sandbox makes that much safer.
- [ ] **The project doesn't decide how uv works.** Without these, a cloned project does (tried 2026-12-30, uv 0.11.32):
  - `--no-config`: a `uv.toml` in the project can name another server to get packages from.
  - `--no-env-file`: nothing is read from a `.env` file.
  - `--no-project`: with a `pyproject.toml` there, uv makes a `.venv` and a `uv.lock` in the project and installs its
    packages, even with `--script`. Decide if scripts that count on their project's packages should work, as a choice.
- [ ] **Ask before downloading.** README.md says that Pyroxene goes online only when you ask it to.
  - `uv sync --offline --script x.py` ends with 0 if everything the script needs is there. If not, say what will be
    downloaded, and after a click do the same without `--offline`. A script without the block at the top doesn't need it
    (uv calls that an error, 2).
  - Then `uv run --offline ...` runs it. In one step it wouldn't be clear what went wrong: a missing package ends with 1, as
    most failing scripts do.
  - `--offline` holds back uv, not the script. That's for the sandbox.

### The sandbox

A script runs confined to the project: it can change files there and in a temp folder of its own, read Python, its packages
and the system's own folders, and nothing else. It limits what goes wrong when someone allows a script they shouldn't have.
It doesn't protect the project itself, where Git brings back only what was committed.

**Tried 2026-12-31 on Linux** with Landlock, which is part of the kernel: a program gives up its access to all but some
folders, can't take it back, and every program it starts is held to it. A script with pandas and matplotlib read its CSV and
wrote its SVG. Another couldn't read, write or delete a file outside the project (not through a link or a second program
either), change its own packages, or open a TCP connection.

- [ ] **Around Python, not uv,** which has to write to its cache. `uv sync --script` gets the packages ready first, then
      `uv python find --script x.py` names the Python to start. It worked that way in the trial.
- [ ] **Packages can run code while they're installed,** before there's a sandbox. uv's `--no-build` refuses those, and then a
      package that has no ready-made build can't be used. Decide: refuse, or ask.
- [ ] **`.git` has to stay out of reach.** In the trial a script could write a Git hook, and Git runs those outside the sandbox.
      Landlock allows whole folders and can't leave out one inside, so either the project's other files and folders are allowed
      one by one (then a script can't make a new file next to them), or it only gets the folders it needs.
- [ ] **Windows first, before anything is promised.** It has no Landlock. Try AppContainer with one script: it probably needs
      permissions set on the project, Python and the packages. Do they stay behind afterwards? Is it fast enough? OpenAI's
      Codex has a sandbox for Windows of its own to read (Apache-2.0).
- [ ] **macOS:** the `procage` crate (MIT or Apache-2.0) says it covers macOS and Linux. Not tried.
- [ ] **If a script can't be confined, say so** and don't run it as if it were: an older Linux kernel, for example.
- [ ] **Full access,** for a script of your own that needs files elsewhere: a list of extra folders in the Settings. Never a
      button in the dialog, and never something a project can ask for.

### Shipping uv

uv can't be built in the way Typst is. Typst is a library, compiled into `pyroxene.exe`. uv is a program: its crates are on
crates.io, but only as parts of uv (it needs 88 crates, 60 of them its own, numbered 0.0.x). So
**`uv` goes next to `pyroxene.exe` in the download**, and Pyroxene starts it, as §5 plans for Tinymist. You still
install nothing.

- [ ] **The release workflow** downloads the uv version that's named in the repository, checks it against its checksum, and
      `scripts/release.py` packs it (`CONTENTS`). For Windows and Linux on Intel and AMD now, and Apple Silicon with macOS.
- [ ] **Size:** the downloads are 40 MB (Windows) and 44 MB (Linux) for 1.0.1. uv 0.14.0 adds about 16 and 18 MB.
      Unpacked it's bigger: 0.11.32 for Linux is 66 MB.
- [ ] **On Linux, `install.sh` mustn't put it in `~/.local/bin`:** that's where uv's own installer puts it, so it would replace
      yours. Use a folder of Pyroxene's own, such as `~/.local/lib/pyroxene/`, and `--uninstall` removes it.
- [ ] **Which uv runs:** the one that came with Pyroxene, so that every computer does the same. In a development build, where
      there is none, the one on the `PATH`.
- [ ] **Keeping it up to date:** uv had 22 releases from October to December 2026. Look for a new one before every release of
      Pyroxene, and at its security fixes in between.
- [ ] **Licences:** uv is MIT or Apache-2.0. It goes on the third-party page (`OURS` in `scripts/make-notices.py`), with those of
      what's compiled into it.
- [ ] **Where its files go:** decide whether to share the uv cache you may have already, which saves space and downloads, or keep
      one in Pyroxene's data folder (`UV_CACHE_DIR`, `UV_PYTHON_INSTALL_DIR`), which is easier to remove.
- [ ] Try it on Windows, unsigned: does Defender or a company's rules stop a second program that downloads others?

### The runner

- [ ] **First, one script:** a command that runs a script you pick and shows what it printed, or its error. "Rerun analysis"
      and script templates (§9c) build on it.
- [ ] A `Cmd` plus a background job, the same pattern as `git::Job` and `git::spawn`. What to get right:
  - Catch the output (`Stdio::piped()`): a program with a window has no console to print to. On Windows, no
    console window may flash up (`creation_flags`, as in `git.rs`).
  - Write to the script's stdin on a thread of its own, or one that prints a lot while it's reading stops both.
  - A Stop button. It has to end the script too, not only uv.
- [ ] The script runs with the project as its folder, so `data/oven.csv` means the same as in a terminal.
- [ ] **Context,** as JSON on stdin: document path, selection, folder, date, and anything from the document's front matter (for
      example `batch_number: 2026-117`)
- [ ] For a template, what it prints goes in through the existing `Cmd::InsertText`
- [ ] Errors are shown with the existing `Dialog::Info`, the same way Git errors are: the end of what the script wrote to stderr
- [ ] "Setting up Python..." in the status bar while something is downloaded
- [ ] A "Templates" list in the command palette and sidebar, built from the templates folder
- [ ] **A "Rerun analysis" command:** run the scripts a document depends on, listed in its front
      matter (for example `analysis: [scripts/yield_trend.py]`), then refresh the document
      preview (§2d). The figures in the PDF are then always made from the current data.
- [ ] **For a small figure, no script at all:** Typst reads a CSV itself, in a `{=typst}` block: `#let rows = csv("oven.csv",
      row-type: dictionary)`, then an average, a table or simple bars. Tried 2026-12-30 with the `typst` program's
      Python package. Try it in a note, and put an example in the documentation.

### Considered and not chosen

- **Option A: Pyroxene's own venv, with pip.** Worked on Linux, but every script shares one set of packages, Python has to be
  installed, and making and mending the venv is code to look after. That code is in Git: `git show 80c61f3:FEATURES.md`.
- **Option B: uv.** Chosen, above.
- **R, Julia or PowerShell scripts.** Not now, because nobody has asked. The runner starts a program and reads what it prints, so
  another language is a small addition.
- **A language built into Pyroxene** (Rhai, Lua, RustPython): none has pandas or matplotlib, which the analysis needs. Rhai (pure
  Rust, and it can only do what it's given) is the one to look at if Pyroxene's own commands should ever be scripted.
- **Monty,** a small Python made for running an AI's code safely, in Rust (tried 2026-12-31, 1.7.0). It can be given one
  folder, and a script that averaged a CSV worked. But it has no packages: `No module named 'pandas'`. For text without
  packages there are note templates, so it would only be a second Python with other rules.
- **Python built in through PyO3:** still needs Python on the computer.

### Option C: minijinja, templates in Rust with no Python

What's done is in [FEATURES-COMPLETE.md](FEATURES-COMPLETE.md#option-c-minijinja-templates-in-rust-with-no-python).

If a template is mostly text with blanks, you don't need Python at all. The
[`minijinja`](https://docs.rs/minijinja) crate (Jinja2 syntax, the same as in Python's Jinja)
runs inside Pyroxene, so there's nothing to install and nothing to go wrong at startup:

```jinja
## Batch {{ batch_number }}

- Chemical: {{ chemical }}
- Date: {{ date }}
{% for step in steps %}- [ ] {{ step }}
{% endfor %}
```

```rust
use minijinja::{context, Environment};

let mut env = Environment::new();
env.add_template("batch_record", &template_text)?;
let out = env.get_template("batch_record")?.render(context! {
    batch_number => "2026-117", chemical => "Acetone", date => "2026-11-25",
    steps => vec!["Weigh", "Mix", "QC sample"],
})?;
```

Tested with minijinja 3.1.0; it rendered the batch record with all three checklist steps.

- [ ] Rendering is fast and has no side effects, so the template picker can show a live preview

---

## 4. Linking notes: wikilinks, path completion, backlinks

What's done is in [FEATURES-COMPLETE.md](FEATURES-COMPLETE.md#4-linking-notes-wikilinks-path-completion-backlinks).

Your notes already use wikilinks in all three forms, `[[note]]`, `[[note|alias]]` and
`[[note#heading]]` (`md2typ.py` handles each one), so **wikilinks aren't optional anymore.**

- [ ] **`![[photo.png]]` in the Typst export** is only the image's name. The writer doesn't know where the
      file is, and a missing image would stop the whole PDF. V1.4 (pasting images) is a good time for it.

### 4a. Path completion

Typing `](` or `![](` pops up a list of files relative to the current document,
narrowed as you type.

```markdown
See the [safety sheet](./sds/ac   ← popup: acetone.md, acetonitrile.md
```

Typing `[[` does the same with the names of notes. Today a name has to be remembered and typed in full.

```markdown
The zone 3 reading was high, see [[cure   ← popup: Cure Oven, Cure Oven Drift
```

- [ ] **Completion popup (shared piece).** egui's text box has no built-in popup, so you build it once:
  - Position it: the editor already finds the cursor's position on screen with
    `galley.pos_from_cursor` (`app_main.rs:394`, for the active-line highlight). Show an
    `egui::Area` there.
  - Keys: Up/Down to move, Enter/Tab to accept, Esc to close. Your `take_key` helper
    (`app.rs`) already removes keys before the editor sees them.
  - Keep it independent of what it's suggesting: a list of `(label, insert_text, detail)`
    items. That way Typst completions (§5) can use it unchanged.
  - Look at first: `src/completer/mod.rs` in the [`egui_code_editor`](https://crates.io/crates/egui_code_editor)
    crate (MIT; read at 0.5.2, 2026-12-27). It's a popup on a plain `TextEdit`, and shows how to take the keys
    before the editor and place the popup at the cursor. An example only, not a dependency: it completes single
    words from a word list, not paths, and the crate's editor would replace ours with less. Code copied from it
    needs its licence notice.
- [ ] **Recognizing the context:** a pure function `path_context(text, cursor) -> Option<(start, partial)>`
      that spots `](`, `![](`, `<img src="`, and `[ref]: `. Put it in `markup.rs` with tests.
- [ ] **Note names after `[[`:** also in `![[`, but not in code. This may be the part to do first: it needs no paths, and link
      fields such as `related` (§9e) offer the same names.
  - The names are there already: `links::Notes` has every file's (`names`), before it has read any links. `switcher::rank`
    puts matches in order for Ctrl+P, by name, title and folder. Use the same order here.
  - What goes in has to lead to the note that was picked. A name that several notes have goes to the closest one
    (`Notes::resolve`), so for the others put in the path.
  - After `#`, that note's headings, and after `[[#`, this note's own. After `|` the popup closes, because the rest is the
    text to show.
  - A name that can't be written in a link, such as one with `]]` in it, stays off the list.
- [ ] **Listing files:** reuse `FolderBrowser::entries` (`folder.rs`) on the folder the partial
      path points to. Folders end with `/` so you can keep drilling down.
- [ ] **Anchors:** after `#`, suggest heading anchors. `preview::outline` already finds the
      headings; it needs a slug function that matches the one the preview uses.
- [ ] Paths with spaces: insert `%20` or wrap in `<...>`, whichever your link handler at
      `app_main.rs:478` reads back correctly
- [ ] Windows: always insert `/`, never `\`

### 4b. Backlinks that keep themselves up to date

What's done is in [FEATURES-COMPLETE.md](FEATURES-COMPLETE.md#4b-backlinks-that-keep-themselves-up-to-date).

"Which documents link to this one?" shown in the sidebar, and refreshed automatically.

- [ ] **Free extra:** broken-link report. Any target in the index that doesn't exist on disk is a broken link.

---

## 5. Editing `.typ` files (Tinymist)

Completions, errors, and hover help while editing templates or any Typst you write by hand. This
matters less than §2, because your documents are written in Markdown. The LSP client built here
can also run markdown-oxide (§4).

### Architecture (decide first)
There are two ways to build Tinymist into the app:

| | A: Ship Tinymist next to `pyroxene.exe` and talk to it as a separate process (recommended) | B: Compile Tinymist's code into Pyroxene |
|---|---|---|
| How | Start `tinymist`, exchange LSP messages over stdin/stdout | Depend on `tinymist-query` and related crates |
| If it crashes | Pyroxene survives; restart it | Takes Pyroxene down with it |
| Upgrading | Replace one file | Rebuild, and fix whatever changed (no stable API) |
| Build time | No change | Much longer, since tinymist pulls in PDF, SVG, HTML, and preview code |
| Feels built-in? | Yes, if your installer includes it | Yes |

Either way it ships with Pyroxene, and the user never installs anything. Option A is how
editors like VS Code and Zed use Tinymist.

Keep the `typst` crate and Tinymist on the same minor version (see the versions item in §2d).

### Language features through the LSP client

What's done is in [FEATURES-COMPLETE.md](FEATURES-COMPLETE.md#language-features-through-the-lsp-client).

- [ ] **LSP client:** the `lsp-types` crate provides the message types, but you still write
      the plumbing: start the process, send JSON-RPC messages with a `Content-Length` header,
      and read replies on a background thread. Use a channel like your Git jobs do.
- [ ] Tell the server when a document opens, changes, or closes (`didOpen`, `didChange`, `didClose`)
- [ ] **Diagnostics:** draw errors as squiggles. You already have this for spelling:
      `highlight::underline` (`highlight.rs:195`).
- [ ] **Watch out:** LSP counts positions in UTF-16 by default, but egui counts characters.
      The Windows spell checker had the same problem, solved in `spell::utf16_to_bytes`, which went
      with it in §6 (it's in the Git history).
- [ ] **Completions:** feed the shared popup from §4a
- [ ] Hover help, go to definition, and formatting (Tinymist includes a Typst formatter)

### Pyroxene changes needed regardless
What's done is in [FEATURES-COMPLETE.md](FEATURES-COMPLETE.md#pyroxene-changes-needed-regardless).

- [ ] Markdown-only commands (Bold puts `**`, but Typst bold is `*`) need either Typst versions or
      to be turned off for `.typ` files
- [ ] **"New Typst File" in the folder browser's right-click menu** (`new_items` in `app_ui.rs`), once editing `.typ` files
      is ready. New Note makes one already if the name is typed with its ending (`report.typ`), but nothing says so.

---

## 8. AI agents through ACP (the Agent Client Protocol)

**Decided 2026-11-30:** when AI comes to Pyroxene, it comes through
[ACP](https://agentclientprotocol.com) (the Agent Client Protocol), with Pyroxene as an ACP
*client*. ACP is to AI agents what LSP is to language servers: an editor starts an agent of the
user's choosing and talks to it in one standard way.

### Why ACP
- **Pyroxene holds no models and no API keys.** The agent you already use (Claude, Codex, Gemini
  CLI, Copilot and many more speak ACP) handles its own sign-in and billing. Pyroxene stays a notes
  app.
- **It fits DESIGN.md's "tools already on the computer".** The agent is a separate program, like
  `git` and `typst`, and like the decision to run Tinymist as its own process (§5).
- **There's an official Rust library:** `agent-client-protocol` (Apache-2.0). It doesn't need
  tokio, so it fits how Pyroxene runs slow work: a thread and a channel, like `git::spawn`.
- **It suits a notes app.** The agent can ask the *editor* for a file, so it sees unsaved changes,
  and can write through the editor, so its edits arrive as reviewable changes with undo instead of
  files changing behind Pyroxene's back.

### What was checked (2026-11-30, from agentclientprotocol.com and the GitHub organisation)
| | |
|---|---|
| Transport | JSON-RPC 2.0 over stdin/stdout. The editor starts the agent as a child process; the agent's stderr is for its logs. Remote transports are still being worked on. |
| Versions | Protocol v1 is stable. v2 became a preview on 2026-11-20 and isn't frozen. Build on v1. |
| Rust library | `agent-client-protocol` 5.6.1 (2026-11-25). The `process` feature starts an agent as a child process. Its core doesn't depend on an async runtime. |
| What a client must do | `initialize`, `session/new` (with the folder as `cwd`), `session/prompt`, show `session/update` notifications as they stream in, `session/cancel`, and answer `session/request_permission`. |
| What a client may offer | `fs/read_text_file` and `fs/write_text_file`, terminals, passing MCP servers to the agent. Anything not advertised, the agent must not use. |
| Edits | A tool call can carry a diff (`path`, `oldText`, `newText`). How to show it, and whether to accept it in parts, is up to the client. Permission is asked per tool call: allow once or always, reject once or always. |
| Clients to learn from | `oxi` (a native Rust/egui ACP client), Open Knowledge (a Markdown knowledge base with ACP agents) and Oleafly (a Typst and Markdown editor). Learn from what they do, not from their code. |

### Tasks
- [ ] **Agents in the settings:** a list of agents (name, command, arguments, environment), with
      `#[serde(default)]`. Starting with the Claude adapter is the obvious first test.
- [ ] **The connection on its own thread,** talking to the UI over channels, the way Git jobs do.
      The agent is started for a session with the open folder as its working folder, and stopped
      when the session ends or Pyroxene closes.
- [ ] **A chat pane:** the conversation as it streams in (messages, the agent's reasoning, its
      plan, and each tool call with what it touches), a box to type in, and a Stop button
      (`session/cancel`). Decide where the pane goes (beside the preview, or as a sidebar tab).
- [ ] **Context:** send the current note, or the selection, with a prompt.
- [ ] **Permissions:** `session/request_permission` becomes a dialog (a new `Dialog` variant) with
      the agent's options. Show paths and commands in full, as the spec asks.
- [ ] **Reading files:** answer `fs/read_text_file` from the open tab when the file is open, so the
      agent sees unsaved text, and from disk otherwise.
- [ ] **Writing files:** take `fs/write_text_file` as an edit to the open tab (marked unsaved, and
      undoable), or show it as a diff to accept before it's written with `write_atomic`. Decide
      which; whole-file accept or reject first, parts later.
- [ ] **Don't offer terminals at first.** Pyroxene isn't an IDE; running commands can come later,
      if at all.
- [ ] **Tests:** the library can play the agent's side too, so a fake agent over an in-memory pipe
      can test the client without any real agent installed.
- [ ] **Update DESIGN.md and CLAUDE.md** in the same pull request: AI agents join "the tools
      already on the computer".

---

## 9. Notes day to day: find, capture, connect

Added 2026-12-07, once the live Typst preview (§2d) was working. §2 turns notes into finished
documents. This section is about the notes themselves: writing them quickly in a consistent shape,
and finding them again.

**What the notes are,** most common first: observations and research notes, then meetings and
tasks. A daily note comes from a Python script (agenda, aging tasks, then blanks for observations
and new items). Notes are connected through a `related` field in front matter more than through
wikilinks in the text. **Notes are found mostly by searching,** and by following links where
there are any. That's why search comes first here, ahead of backlinks.

What a notes app needs, and where each piece is:

| Need | Means | Where |
|---|---|---|
| **Find** | jump to a note by name, search inside every note | 9a, 9b |
| **Capture** | a new note starts in the right shape, in the right folder | 9c, 9d |
| **Connect** | links in the text and in front matter both count | 9e, §4 |
| **Trust** | renaming doesn't break links, broken links are reported, Git keeps the history | §4b, Git (exists) |

### 9b. Search across the project

What's done is in [FEATURES-COMPLETE.md](FEATURES-COMPLETE.md#9b-search-across-the-project).

Find every note that mentions something, with the line it's on, and open it at that line.

- [ ] Not there: `SELECT`, `ORDER BY`, `IN`, `IS NULL`. Results are in folder order. Add one when it's
      missed.

### 9c. Note templates

What's done is in [FEATURES-COMPLETE.md](FEATURES-COMPLETE.md#9c-note-templates).

"New note from template" asks which kind of note, fills what it can, asks for the rest, and opens
the new note in the right folder.

**Two kinds of template, one menu:**

| | Fixed template | Script template |
|---|---|---|
| For | observation, research, meeting, task, the daily note (9d) | text worked out from data |
| File | `observation.md.j2` | `batch_summary.py` |
| Runs | inside Pyroxene, with minijinja (§3 Option C) | your Python, through §3's runner |
| Needs §3? | only the minijinja crate | yes, the runner |

- [ ] **"New Note from Template..." in the folder browser's right-click menu,** below New Note. Today the menu has only New
      Note and New Folder (`new_items` in `app_ui.rs`), and templates are in the ☰ menu and on Ctrl+Shift+N.
  - The note should go in the folder that was clicked. `Cmd::NoteFromTemplate` carries only a title, and
    `use_note_template` starts beside the open note, so the command needs a folder too, as `Cmd::NewNote` has.
  - Decide: a template can name its own folder (`folder: 2-Notes`). Does the clicked folder win over it?
- [ ] **A search inside a template,** so that a note can start with a list of other notes. The template decides how it looks,
      and Pyroxene only supplies what was found:

  ```jinja
  ## Aging tasks
  {% for task in search("type:task status:open") %}
  - [[{{ task.title }}]], due {{ task.due }}
  {% endfor %}
  ```

  - `search` goes in `GIVEN` (`note_templates.rs`), or it's taken for a blank and asked for.
  - What a note gives: its title, its path, its front matter fields, and its age in days. Decide what age is counted from: a
    field such as `created`, or the first commit. A file's own date changes with every clone.
  - It reads the folder, so it runs once, on a thread, before the note is filled in. The dialog fills the note in again for
    every frame.
  - A template can only read this way, and what it finds goes into a note you see. So it needs no question first.
- [ ] **Script templates** in the same list, with §3's runner.
- [ ] **A preview of the note** beside the questions. It's quick enough: the note is already filled in for every
      frame the dialog is open.

### 9d. The daily note

The daily note is a Python script today: it lists the agenda and aging tasks, then leaves blanks
for observations and new items. **Changed 2026-12-31** (Adam): it becomes a note template, not a script that Pyroxene
runs. Then it needs neither Python nor §3, and works for everyone. The plan to run the script is in Git:
`git show ac8350a:FEATURES.md`.

- [ ] **"Today's note"** (a command and a shortcut): if today's note exists, open it. If not, make it from the daily
      template. Running it twice in a day never makes a second note.
  - The template's own `folder` and `file` say where it is (`file: "{{ date }}"`). Look there first: `Form::create` never
    replaces a note, and gives the new one another name instead.
  - Which template is the daily one: a setting. Pyroxene can come with one to start from.
- [ ] **Aging tasks** come from a search in the template (9c). Tasks that are a checkbox in a note wait for §13b.
- [ ] **Another day's note,** so that yesterday's can be made after the fact: the same command with a date.
- [ ] **The agenda:** decide where it comes from. A search for meeting notes with today's date needs nothing new, and a
      calendar file (`.ics`) in the project is a modest job. Signing in to an online calendar isn't planned: it's a lot of
      work, and Pyroxene goes online only when it's asked to. Copying one calendar to another isn't for Pyroxene either,
      because few people need it.

### 9e. Links in front matter (`related`)

What's done is in [FEATURES-COMPLETE.md](FEATURES-COMPLETE.md#9e-links-in-front-matter-related).

- [ ] **Completion:** inside a link field, the §4a popup offers note names, the way it offers paths
      after `](`.

---

## 10. The editor's font

The Settings have the editor's font size but not its font, which is always the system's: Consolas on Windows, and the
desktop's monospace font on Linux (`fonts.rs`).

- [ ] **The list of fonts:** `system_fonts` in `publish/world.rs` already lists every installed font for Typst, with its
      file and family, on each system. Share it rather than write another. It takes a while the first time, so load it on a
      thread when the Settings open.
- [ ] **The setting:** `editor_font` in `Settings`, empty for the system's, with a list in the Settings dialog under
      "Editor font size". Show each name in its own font only if that's quick.
- [ ] **Drawing with it:** the editor asks for egui's `Monospace` family by name in `highlight.rs` and `app_main.rs`
      (the text, the line numbers and the row height), and so do code in the preview and some dialogs. Give the
      editor a family of its own, regular and bold, so that only the editor changes.
- [ ] **Changing it while running:** `setup_fonts` (`main.rs`) runs once at the start, and has to run again when the
      font changes.
- [ ] **What can go wrong:** the font was uninstalled, or the settings came from another computer: use the system's
      font and keep the setting. No bold face: use the regular one, as `setup_fonts` does now. Fonts egui can't draw
      (bitmap, Type 1) stay off the list.
- [ ] Decide: only monospace fonts, or every font. Typst's list says which are monospace. With other fonts, tables
      and code no longer line up in the editor, but some people prefer them for writing.

---

## 11. A Git panel

Alt+G opens a dialog in the middle of the window: a message, the changed files with a tick each, and Commit. It covers
the notes while you decide what to commit, closes when it's done, and nothing in Pyroxene shows the commits already made.
The panel replaces it: a place to check the changes, write the message, commit, and see the history, the way VS Code's
Source Control panel works.

**One pull request each, in this order.** After the first, the dialog can go.

- [ ] **11a. The panel:** a Git tab in the sidebar, beside Backlinks (`SideTop::Git`). Its button is the strip's commit
      button, and Alt+G and every "Commit" in the menus open it.
  - From the top: the branch, the message, Commit (and Commit and Push), then the changed files with their letters,
    ticks, and All / None. Pull and Push have a place here too. `git_commit_dialog` (`app_dialogs.rs`) has most of it.
  - It stays right by itself: `StatusCache` refreshes the changes already. The dialog reads them once, when it opens.
    Ticks and a half-written message have to survive a refresh, and a commit that fails.
  - During a merge it does what the dialog does: the merge's own files can't be left out, and Git's message is there already.
  - Opening it doesn't save anything. Today Alt+G saves every open file first, which suits a dialog but not a panel.
    Save when Commit is clicked, and say which files have unsaved text until then.
  - Decide: ticks, as now, or staging, as in VS Code. Ticks are simpler and always commit what's in the file. Staging
    adds a step, but shows what was staged in a terminal, and could take part of a file later.
- [ ] **11b. Check before committing:** a click on a file shows its changes in the editor's place, not in a dialog that
      covers the panel. `git::diff` gives the text, but refuses a new file ("hasn't been committed yet"): show all of it as
      added. Undo Changes and Open are in the file's right-click menu, and Undo still asks first.
- [ ] **11c. The history,** below the changes: each commit's message, author and date, with the branches and tags on it.
  - `git log -z --topo-order --format=...` with the hash, its parents (`%p`), author, date, names (`%D`) and message, on
    a thread (`git::spawn`'s pattern), a few hundred at a time. A long history mustn't slow the window down.
  - A click on a commit shows the files it changed, and a click on one of those its changes.
- [ ] **11d. The graph:** lines and dots beside the history that show where branches split and join. Which column each commit
      and line gets is a pure function of the hashes and parents, so it goes in a module of its own, tested without a window.
      Only the rows in view are drawn (`show_rows`, as the search results do).
- [ ] **Later, if it's missed:** the history of the open note only, switching branches, and help with a merge conflict:
      both versions side by side, and a button to keep one. Today the marks are edited by hand, and then Commit
      finishes the merge.

---

## 12. Math

`$x^2$` in a note is plain text today, in the preview and in the PDF. The only way to get a formula is a `{=typst}` code
block, which shows in the pages and the PDF, but not in the preview. Typst is good at math, so a report should have it.

- [ ] **Finding it:** `ENABLE_MATH` in `preview::options()`. The parser then gives `InlineMath` for `$...$` and `DisplayMath`
      for `$$...$$`.
  - **Prices** were tried with it, 2026-12-30 (pulldown-cmark 0.13.6). "It cost $450,000 and then $1,200,000", "from $5 to
    $10" and a table of prices stay text. But "$5-$10 a kg" and "US$5 and CA$7" become formulas. Decide: a rule of ours on
    top (no formula that starts with a digit and ends just before one, say), or `\$` in those notes.
- [ ] **Decide what's inside the dollars:** LaTeX or Typst's own math.
  - LaTeX (`\frac{a}{b}`) is what Obsidian and GitHub read, so the notes work elsewhere too. It has to be converted.
  - Typst's (`a/b`) needs nothing, but every other program shows it wrong. Notes are meant to outlive Pyroxene, so LaTeX
    looks right, and the `{=typst}` block stays for the rest.
- [ ] **Converting LaTeX:** look first at [`mitex`](https://crates.io/crates/mitex) (Apache-2.0, pure Rust, 0.2.4).
      Tried 2026-12-30: fractions, integrals and matrices convert. Some of its output calls functions that aren't Typst's
      (`#textmath` for `\text{...}`, `pmatrix`). They're defined in its Typst package, so those definitions have to
      come along, without a download.
- [ ] **In the PDF and the pages:** the Typst writer writes the formula. One that's wrong mustn't stop the whole PDF: show its
      source in its place, and say where it is.
- [ ] **In the preview:** egui can't draw math. Typst can, as a picture: compile the formula on a thread, as `live.rs` does,
      and keep the picture for as long as the formula and the colours are the same. One in a line of text has to sit on
      the line, so its baseline is needed too.
- [ ] **In HTML:** the parser writes `<span class="math ...">` with the source in it, which a browser shows as it is. Decide:
      Typst's picture as SVG, or MathML.
- [ ] **In the editor:** its own colour (`highlight.rs`), and hidden from the spell checker if Harper reads it as words
      (`spell::mask`).

---

## 13. Tasks

Nothing shows which `- [ ]` items are still open across the notes. There are two kinds of task, and only one
needs work: **a note that is a task** is found already, with `type:task status:open` (§9b). **A checkbox inside a note**,
from a meeting say, can only be found by opening the note.

- [ ] **13a. Tick it in the preview.** The preview draws ☐ and ☑ as text, so ticking one means finding it in the editor.
  - `preview::Item` needs its marker's place in the text. `links::events` gives it, but `parse` takes the front matter off
    first, so add that back.
  - A click pushes a `Cmd` with the `Doc::id` and the place, as `clicked_link` does for a link. The change is a
    `markup::Edit`, so Ctrl+Z undoes it.
  - The preview can be older than the text by a moment. Change it only if there's still a `[ ]` or `[x]` at that place.
  - Items in callouts and in other lists count too.
- [ ] **13b. Every open task in the project,** with its note and line, and a click that opens it there.
  - Search has most of it: the query, `FROM` a folder, `WHERE`, the thread and the rows. So perhaps `task` is a third name
    that isn't a front matter field, beside `file` and `text`: `task:open FROM Meetings`. Decide what happens to notes that
    have a field with that name.
  - Read the items with the parser, not by looking for `- [ ]`, or the ones in code count too.
- [ ] **13c. "Close Task",** for a note that is a task: it sets the status and today's date together. By hand that's two edits,
      and the date is the one that's forgotten.
  - Nobody else has the same field names, so the Settings say which field and value mean closed, and which field gets the date
    (for example `status: closed`, and the date in `closed`).
  - The change is a `markup::Edit` in the front matter, so Ctrl+Z undoes it. Everything else in there stays as it's written,
    comments and quotes too, so change the lines rather than write the YAML again.
  - A date that's there already stays.
  - It doesn't move the note. Files that move by themselves are a surprise, and this one is open in front of you (§15b).
  - Tasks that were closed without a date are found with a search (§15a). Git may know when the status changed. Pyroxene can
    suggest that date but not fill it in: the day of the commit isn't always the day it was finished.
- [ ] **Later, if it's missed:** dates and people in an item, and ticking it in the list.

---

## 14. Saving by itself

A note reaches its file only when it's saved by hand. Crash recovery (V1.1) keeps unsaved text safe, so this isn't about losing it. It's
that everything next to the notes sees the old text until then: Git, the analysis scripts, and other programs.

- [ ] **A setting,** off at first. When it's on, a note is saved after a pause in typing, and when the window loses the
      keyboard or another tab is chosen.
- [ ] **It never asks and never replaces anything.** `save_doc` opens a dialog when the file changed on disk or isn't UTF-8.
      A dialog nobody asked for would take the keyboard in the middle of a word. So those tabs stay unsaved and say why, and
      Ctrl+S asks as it does now.
- [ ] **Quietly:** `write_doc` says "Saved ..." in the status bar, adds the file to the recent ones, and refreshes the
      tree and Git's badges. That's right for Ctrl+S, but not every few seconds.
- [ ] A document that has no file yet isn't saved, and crash recovery keeps it as now.
- [ ] Decide: only notes, or code and `.typ` files too. A half-written script that's saved can be run.
- [ ] Decide: what about a file with Git's conflict marks in it, halfway through a merge?

---

## 15. Doing something with a search

Added 2026-12-31. Two scripts of Adam's keep his notes in order: one makes the daily note, and one tidies the folder with the
tasks every couple of weeks. It moves them by status, and flags the ones that were closed without a date. Both do the same
thing: **run a search, then do something with what it found.** So Pyroxene gets that, and not a feature for each script.
The search is there (§9b). What's missing is keeping it, and what comes after.

- [ ] **15a. Saved searches.** Give a search a name, and it's in the Search tab and the command palette from then on. First,
      because it's small and the rest builds on it. This one finds the tasks that were closed without a date:

  ```sql
  FROM Tasks WHERE status = 'closed' AND NOT closed LIKE '____-__-__'
  ```

  - Each `_` is one character, so `NOT ... LIKE` is true when the date is missing, empty, or not a date. It works now.
  - Decide where they're kept: in the project (`.pyroxene/`, as the word list is), so that they're in Git and on every
    computer, or in the settings. A search can only read, so one that came with a project is safe to run.
- [ ] **15b. "Move These Notes..."** on a search's results: pick a folder, see the list, confirm.
  - Tidying the tasks is then a saved search and a move. It knows nothing about tasks, so it does old meetings as well.
  - **Show every note before anything moves,** each with a tick, and which can't go because the folder has a file with that
    name. `folder::move_into` never replaces one.
  - **Never act on part of the results.** Search stops at 500 rows (`MOST_ROWS`), so the move has to look for all of them.
  - Links follow: `find_moved_links` already takes several moves and asks once. A script that moves files breaks the links
    that give a path. Each move goes through `App::after_move`, as one file's does, so that open tabs follow too.
  - Notes that are there already are left out, so doing it twice does nothing.
  - "Move them back" afterwards: Ctrl+Z doesn't undo a move.
- [ ] **Later, if it's a chore:** a rule for a folder, such as "in `Tasks`, notes with `status: closed` belong in
      `Tasks/Closed`", and one command that shows what it would move.

---

## Ideas to consider (my suggestions, not from your list)

- [ ] **Diagrams with draw.io** (Adam's idea, 2026-12-30): a diagram drawn in [draw.io](https://www.drawio.com) that a note
      shows, and that opens in draw.io again to change it. A separate program, like `git`, so nothing of it ships with
      Pyroxene. Its editor can't go inside the window: it's a web page, and Pyroxene has no browser in it (DESIGN.md).
  - **One file is both the picture and the diagram:** `oven-line.drawio.svg` or `.drawio.png` is an image with the diagram
    inside it. So `![](oven-line.drawio.svg)` needs nothing new to show it, and the preview reads it again when it changes.
  - **What's missing is the way there and back:** "Edit in draw.io" when a picture is right-clicked in the preview (there's
    no menu there today), and "New Diagram", which makes the file and its link. The system usually opens a `.svg` in the
    browser, so Pyroxene has to find draw.io itself: `drawio` on Linux, its folder on Windows, or a path in the Settings.
  - **SVG or PNG:** draw.io writes a label as HTML, which `resvg` and Typst can't draw, with ordinary text to fall back on.
    Tried 2026-12-30 with `resvg` 0.47 and a small file made by hand in that shape: the labels show, but so does a line
    "Text is not SVG - cannot display". Without the text to fall back on (draw.io's "Optimize"), the labels are gone. A PNG
    has neither problem, but isn't sharp at every size, and Git can't show what changed in it.
  - **Try first, with the real program:** its own SVG in the preview and in a PDF, and whether it saves back into the same
    file. Only start it after a click: a diagram from someone else can make it fetch things from the web.
  - It isn't a canvas like Obsidian's, where notes themselves are laid out as cards. It may also make Mermaid (below)
    unnecessary.
- [ ] **Diagrams with Mermaid:** popular in Markdown notes, but rendering them natively is a big job. Look at what exists before committing to it.
- [ ] **A PDF view** for the exported PDF, with tools to see what's attached to it (the supporting
      notes the export attaches, 2c), since the document preview shows only the main note.
- [ ] **Record the Git commit in exported PDFs** (footer or PDF metadata), so a report can be traced to the exact version of the notes and data that produced it
