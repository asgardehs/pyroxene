# Pyroxene TODO

Known bugs and cleanup, highest priority first. What's finished is in [TODO-COMPLETE.md](TODO-COMPLETE.md), under the
same headings. When an item here is done, tick it, say how it was done, and move it there.
Features have their own list, in [FEATURES.md](FEATURES.md). Line numbers are from when an item was written and may
have moved since.

## 🔴 Can lose data

Nothing open.

## 🟡 Bugs waiting to happen

- [ ] **A rebase that stops can't be finished in Pyroxene**
  - Where: `Job::Commit` in `run_job` and `pull`, `src/git.rs`
  - Why: only for someone who set `pull.rebase`, or the same for a branch. When their pull stops at a conflict, the
    message is Git's own, and the rebase needs `git rebase --continue`, which Pyroxene doesn't run.
  - Hint: at least say in plain words which files it's about, and that it has to be finished in a terminal.
  - Found 2026-12-29 while fixing the pull.

- [ ] **A link to a PDF or a picture can't be followed**
  - Where: `App::follow_link` in `src/app_links.rs`, which opens every file with `open_path`
  - Why: `[report](report.pdf)` in the preview only says that it isn't a text file. The folder browser opens the same file
    in its own program (`Cmd::OpenOutside`, only for what `folder::is_document` lists).
  - Decide: a note can come from anyone, and its text can hide where a link leads. So perhaps ask before another program
    is started.
  - Then take these links into `EditorLinks` too, which leaves them out for now.
  - Found 2026-12-29 while adding links to the editor.

## 🔧 Checks and workflow

- [ ] **A test can fail while the computer is busy with something else:** `pictures_far_below_wait_until_theyre_near`.
      Seen once, 2026-12-25. The images' sizes are read in no particular order, and one that isn't known yet takes
      little room. So the last image can be near enough to be read before those above it have their size. That's
      harmless in the program. Reading the sizes in the note's order may fix it.

- [ ] **Update Harper when it uses a fixed `zip`.** `harper-core` 3.2.0 brings in `zip` 8.6.0, which has five known
      vulnerabilities (the critical one is GHSA-m665-v7pm-7grj, fixed in 9.0.5). They don't affect Pyroxene: Harper only
      opens zip files for its rule packs (`weirpack`), which Pyroxene doesn't use. So the alerts on GitHub were dismissed,
      2026-12-29. If Pyroxene ever opens a rule pack, this has to be done first. To look: `cargo tree -i zip@8.6.0`.

## 🟢 Tidy-up (no rush)

- [ ] In a narrow window, the status bar's zoom and theme menus are drawn over the file's name when the folder and
      file names are long. Seen 2026-12-25 while testing the version check, which leaves out what doesn't fit.
      Shortening the names from the left (`breadcrumbs`, `src/app_main.rs`) would fix it.
- [ ] Tab can fail to nest a list item: with an indent of 2 spaces under `1. `, or 4 under `100. `, the item moves but stays
      at the same level, as Markdown reads it. Indenting to where the item above has its text would fix it
      (`indent`, `src/markup.rs`). Found 2026-12-25 while rewriting the list commands.
- [ ] Tab moves only the lines it covers: an item's further lines and the items nested in it stay where they were.
      Found 2026-12-25.
- [ ] A link by name never finds a note in a hidden folder, even while hidden files are shown: `Notes::list`
      (`src/links.rs`) always leaves them out, but the quick switcher and search follow the eye button. Decide whether
      links should follow it too. Found 2026-12-28 by reading the code.
- [ ] The filter above the folder browser never finds a hidden file, even while hidden files are shown:
      `FolderBrowser::search` (`src/folder.rs`) always leaves them out, but the tree under it follows the eye button.
      Found 2026-12-29 by reading the code.

## Ideas for tests

Nothing open.

## ✅ Keep doing

- Logic that never touches the screen, like `markup.rs`, which returns an `Edit`. It's easy to test.
- Routing every action through one `Cmd` queue
- Passing Git commands as lists of arguments, and running slow Git work in the background
- `#[serde(default)]` on settings, so old settings files keep loading
