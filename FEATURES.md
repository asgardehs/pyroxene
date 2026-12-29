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
| [§4](FEATURES-COMPLETE.md#4-linking-notes-wikilinks-path-completion-backlinks), [§4b](FEATURES-COMPLETE.md#4b-backlinks-that-keep-themselves-up-to-date) | Wikilinks, backlinks, links that survive a rename | 4a, 4c, outgoing links, broken-link report |
| [§6](FEATURES-COMPLETE.md#6-spelling-and-grammar-with-harper) | Spelling and grammar | |
| [§7](FEATURES-COMPLETE.md#7-line-numbers) | Line numbers | |
| [§9a](FEATURES-COMPLETE.md#9a-quick-switcher) | Quick switcher | |
| [§9b](FEATURES-COMPLETE.md#9b-search-across-the-project) | Search | more of SQL, if it's missed |
| [§9c](FEATURES-COMPLETE.md#9c-note-templates) | Note templates | script templates, a preview |
| [§9e](FEATURES-COMPLETE.md#9e-links-in-front-matter-related) | Links in front matter | completion |

## Suggested order

| Step | What you get | Builds | Why this order |
|---|---|---|---|
| 3. Analysis runner | Rerun scripts, and the figures refresh | a background script runner | Feeds fresh figures into 2d |
| 4. Linking notes | Wikilinks, path completion, backlinks | completion popup, link index | Quality of life for the notes side |
| 5. Editing `.typ` files | Completions and errors while writing templates | LSP client for Tinymist | You edit templates less often than notes |
| 8. AI agents through ACP | Ask an AI agent about your notes, and review its edits before they land | an ACP client: agent process, chat pane, permission and diff dialogs | After the Typst work. Pyroxene holds no models or API keys; you bring the agent |
| 9. Notes day to day | Quick switcher, search with front matter filters, note templates, the daily note, `related` as links | a search thread, a template picker, one link resolver shared with §4 | 9a, 9b, 9c and 9e are done. 9d waits for §3 |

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
- Links that can be clicked in the editor, not only in the preview: §4c
- Outgoing links beside the backlinks: §4b
- A choice of font for the editor: §10
- "New Note from Template" in the folder browser's right-click menu: §9c
- A Git panel, with the changes, the commit message and the history: §11

**The rest:**
- Signing the Windows program through [SignPath](https://signpath.org/), which only takes projects that are
  already released. Its step has a place in `.github/workflows/release.yml`.
- §3 the analysis runner, and §9d the daily note that waits for it
- §4a path completion (if it isn't done along with wikilinks)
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

- [ ] **A "Rerun analysis" command:** run the scripts a document depends on, listed in its front
      matter (for example `analysis: [scripts/yield_trend.py]`), then refresh the document
      preview (§2d). The figures in the PDF are then always made from the current data.

### Choose an option

Three questions to ask:
1. **Do my templates need logic, like calling an API, reading a spreadsheet, or doing math? Or do they just fill in blanks?**
   If they just fill in blanks, Option C may be all you need.
2. **Will Pyroxene run on computers that don't have Python installed?** If so, look at Option B.
3. **Do different scripts need different packages?** If so, Option B handles that best.

| | A: venv with pip | B: uv | C: minijinja (no Python) |
|---|---|---|---|
| Needs Python installed | Yes | No, uv can download it | No |
| Extra pieces to ship | None | the `uv` program (one file) | one Rust crate |
| First-time setup | ~3 s for the venv, plus pip installs | under a second, plus downloads | none |
| Packages | one shared venv | each script lists its own | n/a |
| Good for | automation you already write in Python | the same, without the setup headaches | fill-in-the-blank templates |
| Tested here (Linux) | ✅ | ✅ uv 0.13.10 | ✅ minijinja 3.1.0 |

**These options can be combined:** C for simple templates, and A or B for scripts. They
share everything on the Pyroxene side below.

### Shared by all options (do this part regardless)
- [ ] A templates folder in Pyroxene's own data folder: `dirs::data_dir()/Pyroxene/templates/`
- [ ] **Safety rule:** only run scripts from that folder, and only when the user picks one. Never
      run a `.py` file just because it's in a folder someone opened.
- [ ] `Cmd::RunTemplate(PathBuf)` plus a background job, the same pattern as `git::Job` and `git::spawn`
- [ ] Context passed to the template: document path, selection, folder, date, and anything from the
      document's front matter (for example `batch_number: 2026-117`)
- [ ] The output goes in through the existing `Cmd::InsertText`
- [ ] Errors are shown with the existing `Dialog::Info`, the same way Git errors are
- [ ] A "Templates" list in the command palette and sidebar, built from the templates folder

### Option A: Pyroxene's own venv, using pip

Your original idea, adapted for a Windows desktop app with no console. What changed from
your first version, and why:

| Your line | Problem | Why |
|---|---|---|
| `"python3"` | Often missing on Windows, or a stub that opens the Microsoft Store | Try `py -3`, then `python` |
| `"{}/bin/pip"` | Wrong folder on Windows | Windows uses `Scripts\python.exe` |
| `Stdio::inherit()` | Output goes nowhere | `windows_subsystem = "windows"` means no console. Capture the output instead. |
| `.status()` | Freezes the window | pip takes seconds or minutes. Use a background thread. |
| `"pyenv"` | Unpredictable location | A GUI app's working folder could be `System32`. Use `dirs::data_dir()`. |
| `Path::exists()` | A half-built venv stays broken | Check that the venv's Python actually *runs* |
| `pip install --upgrade pip` | Fails on Windows | `pip.exe` can't replace itself while running. Use `python -m pip`. |

Tested on Linux: the first call created the venv in 3.0 s, the second took 18 ms, a deliberately broken venv
was rebuilt, and `pip_install`, template output, and error messages all worked. **Still untested:
the Windows-only parts** (`py -3`, `Scripts\`, the no-console flag).

- [ ] Add `src/python.rs` (below) and `mod python;` in `main.rs`
- [ ] Test on Windows
- [ ] A "Python packages" box in Settings, saved in `Settings`, that runs `pip_install` when it changes

```rust
//! A private Python environment for templates and automation.
//! Same shape as git.rs: plain functions that return Result<String, String>,
//! run on a background thread by the caller.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// Where Pyroxene keeps its own venv, e.g. %APPDATA%\Pyroxene\venv on Windows.
/// Never relative: a GUI app's working folder is unpredictable.
pub fn venv_dir() -> Option<PathBuf> {
    dirs::data_dir().map(|d| d.join("Pyroxene").join("venv"))
}

/// Windows venvs put programs in Scripts\ with .exe; everything else uses bin/.
pub fn venv_python(venv: &Path) -> PathBuf {
    if cfg!(windows) {
        venv.join("Scripts").join("python.exe")
    } else {
        venv.join("bin").join("python")
    }
}

/// Runs a program with its output captured (a GUI app has no console to inherit).
/// `input` is written to the program's stdin, if given.
fn run(program: &Path, args: &[&str], input: Option<&str>) -> Result<String, String> {
    let mut cmd = Command::new(program);
    cmd.args(args)
        .stdin(if input.is_some() { Stdio::piped() } else { Stdio::null() })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // no console window flashing up
    }
    let mut child = cmd.spawn().map_err(|e| format!("Couldn't start {}: {e}", program.display()))?;
    if let (Some(text), Some(mut stdin)) = (input, child.stdin.take()) {
        let text = text.to_string();
        // write on its own thread so a script that prints a lot can't deadlock us
        std::thread::spawn(move || {
            let _ = stdin.write_all(text.as_bytes());
        });
    }
    let out = child.wait_with_output().map_err(|e| format!("{} stopped unexpectedly: {e}", program.display()))?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).to_string())
    } else {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        Err(if err.is_empty() { format!("{} exited with {}", program.display(), out.status) } else { err })
    }
}

/// The first Python on this computer that actually runs.
/// On Windows `python3` is often missing, or is a stub that opens the Microsoft Store.
fn find_system_python() -> Result<(PathBuf, Vec<&'static str>), String> {
    let candidates: &[(&str, &[&'static str])] =
        if cfg!(windows) { &[("py", &["-3"]), ("python", &[])] } else { &[("python3", &[]), ("python", &[])] };
    for (prog, pre) in candidates {
        let mut args = pre.to_vec();
        args.extend(["-c", "import venv, sys; print(sys.version)"]);
        if run(Path::new(prog), &args, None).is_ok() {
            return Ok((PathBuf::from(prog), pre.to_vec()));
        }
    }
    Err("Python 3 wasn't found. Install it from python.org (tick \"Add to PATH\").".into())
}

/// Makes sure the venv exists and works. Returns the venv's python.
/// Slow the first time (seconds), instant afterwards.
pub fn ensure_venv(venv: &Path) -> Result<PathBuf, String> {
    let py = venv_python(venv);
    // check for the python *inside*, not the folder: a half-finished venv has the folder too
    if run(&py, &["-c", "pass"], None).is_ok() {
        return Ok(py);
    }
    if venv.exists() {
        std::fs::remove_dir_all(venv).map_err(|e| format!("Couldn't remove the broken environment: {e}"))?;
    }
    if let Some(parent) = venv.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let (sys_py, pre) = find_system_python()?;
    let venv_s = venv.to_string_lossy().to_string();
    let mut args = pre;
    args.extend(["-m", "venv", venv_s.as_str()]);
    run(&sys_py, &args, None).map_err(|e| format!("Couldn't create the Python environment: {e}"))?;
    Ok(py)
}

/// `python -m pip`, not `pip`: on Windows pip.exe can't replace itself while running.
pub fn pip_install(py: &Path, packages: &[&str]) -> Result<String, String> {
    let mut args = vec!["-m", "pip", "install", "--disable-pip-version-check"];
    args.extend(packages);
    run(py, &args, None).map_err(|e| format!("Couldn't install {}: {e}", packages.join(", ")))
}

/// Runs a template script. The document's details go in as JSON on stdin,
/// and whatever the script prints comes back to be inserted.
pub fn run_template(py: &Path, script: &Path, context: &serde_json::Value) -> Result<String, String> {
    let script_s = script.to_string_lossy().to_string();
    run(py, &[script_s.as_str()], Some(&context.to_string()))
}
```

A template script for Option A (or B) reads the context as JSON and prints Markdown:

```python
# templates/batch_record.py
import json, sys
ctx = json.load(sys.stdin)   # {"batch_number": "2026-117", "chemical": "Acetone", ...}
print(f"## Batch {ctx['batch_number']}\n\n- Chemical: {ctx['chemical']}")
```

### Option B: uv

[uv](https://docs.astral.sh/uv/) is a single program that replaces `venv` and `pip`, and
it's much faster. Two things make it a good fit here:

1. **It doesn't need Python installed.** `uv python install` downloads one. That removes the
   "Python wasn't found" error entirely, if you ship `uv` alongside `pyroxene.exe`.
2. **Each script can list its own packages** in a comment block at the top (PEP 723), and
   `uv run` sets up a matching environment automatically and caches it:

```python
# /// script
# requires-python = ">=3.10"
# dependencies = ["python-slugify"]
# ///
import json, sys
from slugify import slugify
ctx = json.load(sys.stdin)
print(f"## Batch {ctx['batch_number']} ({slugify(ctx['chemical'])})")
```

Tested on Linux with uv 0.13.10: `echo '{"batch_number":"2026-117","chemical":"Acetone Grade A"}' | uv run tpl.py`
printed `## Batch 2026-117 (acetone-grade-a)`. `uv venv` and `uv pip install --python ...`
also worked, if you'd rather keep one shared venv like Option A.

- [ ] Decide how to get `uv`: ship it next to `pyroxene.exe` (the Tinymist decision in §5 applies here too), or
      ask users to install it
- [ ] Reuse Option A's `run()` helper. Only the commands change:
      `uv run <script>` in place of `ensure_venv` plus `pip_install` plus `python <script>`
- [ ] With no Python installed, `uv run` downloads one the first time, so show a "Setting up Python..." status message
- [ ] Find out where uv keeps its cache on Windows, and whether to point it inside Pyroxene's data folder
      (`UV_CACHE_DIR`)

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

- [ ] **Outgoing links in the same tab:** what the open note links to, beside what links to it. Today the tab only
      answers "who points here?", so following a note's own links means reading through it.
  - The index has the pieces: `Source::of` reads a note's links with their lines, and `Notes::lead` says which file
    each one leads to. Use the open tab's text, so unsaved links count.
  - `Notes::leads_to` is close, but not it: its rows name the note the link is *in*, and it leaves out links that
    lead nowhere. Here a row is the file it leads *to*, and a missing one is worth showing in red, as in the preview.
  - Decide: whether web addresses are listed too, and whether a click opens the linked note or selects the link.
- [ ] **Free extra:** broken-link report. Any target in the index that doesn't exist on disk is a broken link.

### 4c. Links in the editor

A link can only be followed in the preview, so someone who writes with the preview closed has to open it for one click.

- [ ] **Colour wikilinks:** `inline` in `highlight.rs` only knows `[text](address)`, so `[[Cure Oven]]` looks like
      ordinary text. It needs an arm for `[[...]]` and `![[...]]`, after the one for code, so `` `[[code]]` `` stays code.
- [ ] **Ctrl+click follows a link** (Cmd on macOS), wikilinks and `[text](address)` both, as in VS Code. A plain click
      has to keep placing the cursor, or a link's text couldn't be edited. Decide if that's what it should be.
  - `links::note_links` gives every link with its place in the text, in bytes, front matter fields such as
    `related` included. Compare that with the clicked character (`cursor_from_pos`, which the right-click menu
    uses), and push the `Cmd::FollowLink` that the preview pushes. That command also asks before it opens anything on
    another computer.
  - Find the links with `note_links`, not with the colours: the colours go line by line and only guess.
- [ ] **Show that it can be clicked:** with Ctrl held, a hand cursor and an underline on the link under the mouse. Also
      "Open Link" in the right-click menu, for people who don't know about Ctrl+click.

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
| For | observation, research, meeting, task | anything that needs live data (the daily note, 9d) |
| File | `observation.md.j2` | `daily.py` |
| Runs | inside Pyroxene, with minijinja (§3 Option C) | your Python, through §3's runner |
| Needs §3? | only the minijinja crate | yes, the runner |

- [ ] **"New Note from Template..." in the folder browser's right-click menu,** below New Note. Today the menu has only New
      Note and New Folder (`new_items` in `app_ui.rs`), and templates are in the ☰ menu and on Ctrl+Shift+N.
  - The note should go in the folder that was clicked. `Cmd::NoteFromTemplate` carries only a title, and
    `use_note_template` starts beside the open note, so the command needs a folder too, as `Cmd::NewNote` has.
  - Decide: a template can name its own folder (`folder: 2-Notes`). Does the clicked folder win over it?
- [ ] **Script templates** in the same list, with §3's runner.
- [ ] **A preview of the note** beside the questions. It's quick enough: the note is already filled in for every
      frame the dialog is open.

### 9d. The daily note

The daily note is already a Python script: it lists the agenda and aging tasks, then leaves blanks
for observations and new items. Pyroxene shouldn't rebuild that. It gives the script a button and
opens what it makes.

- [ ] **"Today's note"** (a command and a shortcut): if today's note exists, open it. If not, run
      the daily script and open the note it made. Running it twice in a day never makes a second
      note.
- [ ] **How the script and Pyroxene agree** (decide one):
  - The script prints the note to stdout, and Pyroxene saves it under a name set in settings
    (for example `daily/{{ date }}.md`). The script stays simple and can still run from the
    terminal.
  - Or the script writes the file itself and prints the path. Nothing changes in the script you
    have now.
- [ ] **Runs through §3's runner,** with its safety rule: only scripts from a templates folder, and
      only when you choose them. Errors show in `Dialog::Info` with the script's stderr.
- [ ] **Context for the script:** project folder, date, and a `--date` argument so yesterday's note
      can be made after the fact.
- [ ] **Aging tasks need tasks to be findable.** The script already finds them its own way. Later,
      9b's `type:task status:open` filter could give Pyroxene the same list. Don't change the
      script for this.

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

## Ideas to consider (my suggestions, not from your list)

- [ ] **Diagrams with Mermaid:** popular in Markdown notes, but rendering them natively is a big job. Look at what exists before committing to it.
- [ ] **A PDF view** for the exported PDF, with tools to see what's attached to it (the supporting
      notes the export attaches, 2c), since the document preview shows only the main note.
- [ ] **Record the Git commit in exported PDFs** (footer or PDF metadata), so a report can be traced to the exact version of the notes and data that produced it
