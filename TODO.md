# Pyroxene TODO

Known bugs and cleanup, highest priority first. What's finished is in [TODO-COMPLETE.md](TODO-COMPLETE.md), under the
same headings. When an item here is done, tick it, say how it was done, and move it there.
Features have their own list, in [FEATURES.md](FEATURES.md). Line numbers are from when an item was written and may
have moved since.

## 🔴 Can lose data

Nothing open.

## 🟡 Bugs waiting to happen

- [ ] **"Show hidden files" is forgotten when Pyroxene closes**
  - Where: `show_all_files` in `src/app.rs`, which `App::new` always starts as `false`; `Cmd::ToggleShowAll` in
    `src/app_cmd.rs`
  - Why: the eye button in the Files panel changes only the running window. `Settings` has no field for it, so
    nothing is saved, and it has to be turned on again after every start.
  - Try: turn on the eye button, close Pyroxene and open it again: the hidden folders are gone.
  - Hint: a `show_hidden` field in `Settings`, off by default, which `autosave_settings` then saves like the
    others. The state is kept twice today (`show_all_files` and `FolderBrowser::show_hidden`), so make the setting
    the only one the button changes, and give it to the folder browser at the start too.
  - Found by Adam, 2026-12-28, using 1.0.0.

- [ ] **A merge with conflicts can't be finished in Pyroxene**
  - Where: `Job::Commit` in `run_job`, `src/git.rs`
  - Why: it runs `git commit -m ... -- <the ticked files>`, and Git refuses to commit only some files during a merge:
    "fatal: cannot do a partial commit during a merge", even when every file is ticked. So after a pull that ends in
    a conflict, the fixed files can only be committed in a terminal.
  - Try: checked 2026-12-28 with the same Git commands: two branches that change the same line, `git merge`, fix the
    file, `git add -A -- oven.md`, then `git commit -m x -- oven.md`.
  - Hint: during a merge (`git rev-parse -q --verify MERGE_HEAD` answers), add the files and commit without the list,
    once no conflict is left. That commit takes everything that's staged, so say so, and don't offer to leave files out.
  - Goes well with the Git panel ([FEATURES.md](FEATURES.md) §11), but doesn't have to wait for it.

## 🔧 Checks and workflow

- [ ] **A test can fail while the computer is busy with something else:** `pictures_far_below_wait_until_theyre_near`.
      Seen once, 2026-12-25. The images' sizes are read in no particular order, and one that isn't known yet takes
      little room. So the last image can be near enough to be read before those above it have their size. That's
      harmless in the program. Reading the sizes in the note's order may fix it.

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

## Ideas for tests

Nothing open.

## ✅ Keep doing

- Logic that never touches the screen, like `markup.rs`, which returns an `Edit`. It's easy to test.
- Routing every action through one `Cmd` queue
- Passing Git commands as lists of arguments, and running slow Git work in the background
- `#[serde(default)]` on settings, so old settings files keep loading
