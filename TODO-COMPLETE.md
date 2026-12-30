# Pyroxene TODO: Complete

What's finished, moved word for word out of [TODO.md](TODO.md), which has what's still to do.
It's kept because it says what was wrong, why, how it was fixed, and which test would catch it again. The headings
are the same in both files, so "the case from TODO.md" in a comment may be here. Line numbers are from when each item
was written. The first items are from the code review of 2026-11-25.

## 🔴 Can lose data

- [x] **"Unsaved changes" dialog can close the wrong tab**
  - Where: `Dialog::ConfirmClose(usize)` in `src/app.rs:121`, handled in `src/app_dialogs.rs:271`
  - Why: the dialog stores the tab's *position*, and it doesn't block the window. Closing
    another tab while it's open shifts the positions, so "Don't Save" can close a different
    document. "Save" can crash if the position now points past the end of the list.
  - Try: with tabs `[notes, report*, todo*]`, close `report*`, then click the X on `notes`
    while the dialog is open, then pick "Don't Save".
  - Hint: every `Doc` already has a unique `id`. Store that instead of the position. Also look at `egui::Modal`.
  - Same idea, smaller risk: `Cmd::CloseIndex(usize)` and `Cmd::Activate(usize)`.

- [x] **Git Pull can be silently overwritten**
  - Where: `poll_git` in `src/app_cmd.rs:260`, `save_doc` in `src/app_cmd.rs:154`
  - Why: pull updates files on disk, but open tabs keep the old text, so the next Ctrl+S
    writes the old version back over the pulled one. The same thing happens if any other
    program edits the file.
  - Hint: record the file's modified time (`std::fs::metadata(..).modified()`) when you open
    and save it. Before saving, check whether it changed and ask. After a pull, reload
    tabs that have no unsaved changes.

- [x] **Saving isn't crash-safe**
  - Where: `std::fs::write` in `save_doc`, `src/app_cmd.rs:176`
  - Why: if the program crashes or the disk fills partway through a write, the file ends up half-written.
  - Hint: write to `notes.md.tmp` in the *same folder*, then `std::fs::rename` it over
    `notes.md`. Same folder matters, because a rename is only all-or-nothing within one disk.

- [x] **Settings are only saved when the app closes cleanly**
  - Where: `on_exit` in `src/app_dialogs.rs:699`
  - Why: after a crash you lose your recent files, the list of open tabs, and any setting changes.
  - Hint: save when a setting changes, or every so often when something has changed.

- [x] **Undo Changes can undo other files too**
  - Where: `git::undo_changes` and `git::diff` in `src/git.rs`
  - Why: Git reads the path after `--` as a pattern, not a file name. For a file named `a*.md`,
    `git restore -- a*.md` also restores `ab.md`, so its uncommitted changes are lost. Diff shows
    the other files too. Checked with `git diff HEAD -- 'a*.md'` (2026-12-21).
  - Hint: pass `:(literal)` before the path, or run Git with `--literal-pathspecs`, and add a test
    with a file named `a*.md` next to a changed `ab.md`.
  - Done: `git()` runs every command with `--literal-pathspecs`. Commit had the same problem (it
    also committed `ab.md`). Tested by `a_file_name_is_never_read_as_a_pattern`, with `a[b].md`,
    a name Windows allows too.

- [x] **Opening a file whose name isn't Unicode loses every setting** (Linux)
  - Where: `Settings::to_json` in `src/settings.rs`
  - Why: JSON can't hold such a path, so `to_json` fails and `unwrap_or_default` turns that into an
    empty text. `autosave_settings` then writes the empty text over `settings.json`, and the next start
    can't read it and falls back to the defaults. Checked with `caf\xe9.md` (2026-12-22): `to_json`
    gives `""`.
  - Hint: leave such paths out of the saved lists, and never write settings that failed to turn into JSON.
  - Done as hinted. Test: `a_path_that_isnt_unicode_doesnt_lose_the_settings`.

- [x] **Saving a file that isn't UTF-8 damages it, even with no changes made**
  - Where: `read_text` in `src/app.rs` (`String::from_utf8_lossy`), and `save_doc` in `src/app_cmd.rs`
  - Why: every byte that isn't UTF-8 becomes `\u{fffd}` when the file is opened, and Ctrl+S writes that back. It happens
    to an old note in Latin-1 (`caf\xe9`), and to a PDF opened through a link in the preview.
  - Try: checked 2026-12-29 with both: open the file and press Ctrl+S. "Saved", and the file's bytes have changed.
  - Hint: remember that the file didn't read as UTF-8, and don't save over it without asking. A file with a NUL byte isn't
    text at all, so don't open it in a tab.
  - Done, 2026-12-29. `read_text` says when a file isn't UTF-8, and `Doc::not_utf8` keeps that until it's saved.
    - Windows-1252 (Latin-1's letters are the same in it) and UTF-16 with a BOM are read as what they are, so é is right.
      The first save asks before it writes UTF-8. Writing the old encoding back would lose characters it doesn't have.
    - UTF-8 with a few wrong bytes stays UTF-8, or every é in it would be wrong. Saving asks there too.
    - A PDF, or a file with control characters in it that isn't UTF-8, isn't opened. A NUL byte alone isn't enough: in a
      file that is UTF-8 nothing is lost by saving.
    - "Save Mine Over It" and text restored after a crash ask as well.
    - Adding a word had the same bug: a `dictionary.txt` that couldn't be read was replaced by a list of that one word.
  - Tests: `other_encodings_are_recognized`, `a_file_that_isnt_utf8_is_only_saved_after_asking`,
    `restored_text_asks_too_if_its_file_isnt_utf8`, `a_file_that_isnt_text_isnt_opened`,
    `a_word_list_that_cant_be_read_is_left_alone` (`src/app_cmd.rs`) and
    `a_file_in_an_old_encoding_is_converted_from_the_dialog` (`src/app_dialogs.rs`).

## 🟡 Bugs waiting to happen

- [x] **A file opened by a relative path isn't reopened from another folder**
  - Where: `App::new` in `src/app_cmd.rs`, which hands the command line's files to `open_path` as given
  - Why: `pyroxene notes.md` keeps `notes.md` as the tab's path, and saves that in the open tabs and
    recent files (checked 2026-12-22). Started from somewhere else, that's another file or none. The same
    file opened again by its full path also gets a second tab.
  - Hint: `std::path::absolute` in `open_path`.
  - Done as hinted, through `full_path` in `src/app.rs`, which also follows `..`: a link to `../notes.md`
    in the preview made a second tab too. Test: `a_relative_path_is_opened_as_the_full_one`.

- [x] **Pyroxene crashes at start when given a file name that isn't Unicode** (Linux)
  - Where: `parse_args` in `src/main.rs`
  - Why: `std::env::args` panics on such an argument, so opening the file from the file manager or a
    terminal does nothing. Checked with `caf\xe9.md` (2026-12-22).
  - Hint: `std::env::args_os`.
  - Done as hinted. Test: `a_file_name_that_isnt_unicode_is_taken_from_the_command_line`.

- [x] **A typo in the command palette fails silently**
  - Where: `PALETTE` and `palette_cmd` in `src/app.rs`, fallback at line ~255
  - Why: each name is typed out twice, and any name that doesn't match falls through to
    `_ => Cmd::Sample`, which opens the sample document instead of reporting an error.
  - Hint: keep one table of `(name, shortcut, Cmd)` so each name exists in one place.

- [x] **`Cmd::Markup("bold")` uses strings for formatting actions**
  - Why: a typo like `"blod"` compiles fine and quietly does nothing.
  - Hint: a `MarkupAction` enum (`Bold`, `Italic`, `H(1)`, ...) lets the compiler catch typos.

- [x] **Won't compile on macOS**
  - Where: the `#[cfg(target_os = "macos")]` code in `src/main.rs` uses `winit`, which isn't in `Cargo.toml`.
  - Hint: add `winit` as a macOS-only dependency, or remove that code until you need it.

- [x] **`git::normalize` lowercases paths**
  - Where: `src/git.rs:147`
  - Why: this is right on Windows, but on Linux `Notes.md` and `notes.md` can be two different files.
  - Hint: only lowercase on Windows (`cfg!(windows)`).

- [x] **Undo Changes in Git reloads the file differently from opening it**
  - Where: `git_undo` in `src/app_cmd.rs:772`
  - Why: it doesn't strip a BOM or update the `crlf` flag the way `open_path` does.
  - Hint: share one "load this file into a Doc" function.

- [x] **HTML comments that span several lines show up in the preview**
  - Where: the `Event::Html` arm of `parse` in `src/preview.rs`
  - Why: pulldown-cmark hands over an HTML block one line at a time, and `strip_tags` cleans each
    line on its own. For `<!--`, a line of text, `-->`, the preview shows the middle line and a
    stray `--` (checked with a screenshot on 2026-11-26). HTML export is fine.
  - Hint: gather the block's lines until it ends, remove the comments, then strip tags, the way
    `html_text` in `src/publish/writer.rs` does.
  - Done: `parse` now gathers an HTML block until `End(HtmlBlock)` and cleans it once, with white
    space collapsed the way a browser shows it. `html_text` moved to `src/preview.rs`, so the
    preview and the Typst writer share one copy. Regression test:
    `preview::tests::html_comments_are_dropped_and_other_html_keeps_its_text`, the same input as
    the writer's test of that name.

- [x] **Git badges and Undo Changes don't work when the folder's path goes through a link**
  - Where: `repo_root` in `src/git.rs` (`git rev-parse --show-toplevel`), used by
    `StatusCache::refresh` and by `Cmd::GitUndo` and `Cmd::GitDiff` in `src/app_cmd.rs`
  - Why: Git answers with the folder's *real* path. The status cache stores files under that
    path, but the folder browser looks them up by the path the folder was opened with. Through
    a symlink, a junction or a Windows 8.3 short name (`RUNNER~1`) the two never match, so no
    badges show. Undo Changes cuts the root off the file's path, gets an empty path, and Git
    refuses it ("empty string is not a valid pathspec"). Nothing is lost, but the user sees an error.
  - Found by CI (2026-11-30): `status_in_a_new_repo` fails on GitHub's runners, whose temp folders
    are `C:\Users\RUNNER~1\...` on Windows and `/var/...` (a link to `/private/var`) on macOS.
  - Hint: keep the path the user opened. `git rev-parse --show-prefix` gives the folder's place
    inside the repository (like `notes/`), so drop that many parts from the end of the folder's
    own path. A symlinked folder in WSL reproduces the bug for a regression test.
  - Done: `repo_root` now works that way. The regression test,
    `a_folder_opened_through_a_link_keeps_its_git_status`, uses a junction on Windows and a symlink
    elsewhere, so it fails on the development machine too without the fix.

- [x] **Export to Typst fails when the note's folder path goes through a symlink**
  - Where: `plan` in `src/publish/export.rs`
  - Why: the template import is built from the paths as written, climbing out of the note's
    folder with `..`. Typst follows `..` from the folder's real location, so when a symlink is on
    the way up, the import points somewhere else. On macOS, Typst looked for
    `/private/Users/runner/.../dagr.typ`.
  - Found by CI (2026-11-30): `the_test_templates_compile` on macOS, before that test copied
    the templates next to its note.
  - Hint: Typst reads a path that starts with `/` as relative to `--root`, so the import can be
    `/` plus the template's path inside the root, with no `..` at all. Check that it works the
    same on Windows. A symlinked folder in WSL reproduces the bug for a regression test.
  - Done, differently from the hint: reproduced with a junction and `typst compile` 0.15.1, the
    `/` import works for a link deeper into the root, but a link that leads out of it fails with
    "source file must be contained in project root". So `plan` now works out the root and the
    import from the real paths (`canonicalize`), which handles both. Regression test:
    `a_note_reached_through_a_link_finds_its_template`. The link helper the Git test used moved
    to `src/test_util.rs`, so both tests share it.

- [x] **Pyroxene quits without a word when the computer has no OpenGL 2.0**
  - Where: `eframe::run_native` in `src/main.rs` returns the error, and `main` passes it on. The Windows
    program has no console (`windows_subsystem`), so the error is never seen.
  - Why: someone double-clicks Pyroxene and nothing happens. It can affect virtual machines, some remote
    desktops, and computers with missing graphics drivers.
  - Try: found 2026-12-23 in the Windows 11 test machine: "egui_glow requires opengl 2.0+", exit code 1. With
    Mesa's software OpenGL (`GALLIUM_DRIVER=llvmpipe`) next to the program, it opened and worked.
  - Hint: show a message box (`rfd` is already used) that says the graphics driver doesn't offer OpenGL 2.0.
    Drawing without OpenGL (eframe's `wgpu`) would be a bigger change, only if people run into this.
  - Done: `main` shows a message box when the window can't open, for this error and any other eframe
    returns. Screenshot mode stays silent, because a script can't close a box. Tests:
    `missing_opengl_is_explained_in_plain_words` and `another_start_error_doesnt_blame_opengl`.

- [x] **A merge with conflicts can't be finished in Pyroxene**
  - Where: `Job::Commit` in `run_job`, `src/git.rs`
  - Why: it runs `git commit -m ... -- <the ticked files>`, and Git refuses to commit only some files during a merge:
    "fatal: cannot do a partial commit during a merge", even when every file is ticked. So after a pull that ends in
    a conflict, the fixed files can only be committed in a terminal.
  - Try: checked 2026-12-28 with the same Git commands: two branches that change the same line, `git merge`, fix the
    file, `git add -A -- oven.md`, then `git commit -m x -- oven.md`.
  - Hint: during a merge (`git rev-parse -q --verify MERGE_HEAD` answers), add the files and commit without the list,
    once no conflict is left. That commit takes everything that's staged, so say so, and don't offer to leave files out.
  - Goes well with the Git panel ([FEATURES.md](FEATURES.md) §11), but doesn't have to wait for it.
  - Done, 2026-12-28, but the hint wasn't enough. During a merge the commit has no list of files, and takes what the merge
    changed. In the dialog those files can't be unticked, and other files stay out unless they're ticked.
    - Without the list, Git commits a note with its `<<<<<<<` marks still in it. So Pyroxene looks for them first
      (`git::unresolved`) and says what to do.
    - `git add` gives an error for a file that's deleted and added already, which a merge does when the other side deleted
      it. Only files with something left to add are added now. That also fixed committing a file removed with `git rm`.
    - A merge that ends with nothing changed can be committed too. Before, there was "Nothing to commit".
    - Tests: `a_merge_with_conflicts_can_be_finished`, `a_merge_that_changes_nothing_can_be_finished`,
      `a_file_removed_with_git_rm_can_be_committed` (`src/git.rs`), `a_merge_is_finished_in_the_commit_dialog`
      (`src/app_dialogs.rs`).

- [x] **"Show hidden files" is forgotten when Pyroxene closes**
  - Where: `show_all_files` in `src/app.rs`, which `App::new` always starts as `false`; `Cmd::ToggleShowAll` in
    `src/app_cmd.rs`
  - Why: the eye button in the Files panel changes only the running window. `Settings` has no field for it, so
    nothing is saved, and it has to be turned on again after every start.
  - Try: turn on the eye button, close Pyroxene and open it again: the hidden folders are gone.
  - Hint: a `show_hidden` field in `Settings`, off by default, which `autosave_settings` then saves like the
    others. The state is kept twice today (`show_all_files` and `FolderBrowser::show_hidden`), so make the setting
    the only one the button changes, and give it to the folder browser at the start too.
  - Found by Adam, 2026-12-28, using 1.0.0.
  - Done, 2026-12-29, as hinted, but with no second copy at all: `Settings::show_hidden` is the only one, and the folder
    browser is given it each time it lists a folder (`FolderBrowser::entries`). A copy would have been wrong after
    "Restore defaults" in Settings, which replaces every setting at once. That button hides hidden files again now.
  - Tests: `showing_hidden_files_is_remembered` and `restoring_the_defaults_hides_hidden_files_again` (`src/app_ui.rs`).

- [x] **Pull gives up when both sides have new commits**
  - Where: `Job::Pull` in `src/git.rs` (`git pull`), and `poll_git` in `src/app_cmd.rs`, which shows what Git says
  - Why: without a setting for it, Git doesn't choose between a merge and a rebase: "fatal: Need to specify how to
    reconcile divergent branches". What people see is that and ten lines of hints about `git config`. That's most
    people who write on two computers, or with someone else.
  - Try: checked 2026-12-28 with Git 2.43: two clones, a commit in each, push from one, `git pull` in the other.
  - Hint: `git pull --no-rebase` when there's no `pull.rebase` or `pull.ff` setting. A merge that stops can be finished in
    Pyroxene, and a rebase can't: its commit needs `git rebase --continue`. Someone who set `pull.rebase` has that problem.
  - And when the pull stops at a conflict, say so in plain words with the files' names (`git::resolve_first`), not Git's.
  - Done, 2026-12-29 (`pull` in `src/git.rs`), with more than the hint:
    - `branch.<name>.rebase` counts as a setting too, because `--no-rebase` would win over it.
    - A file that one side deleted, or that isn't text, has no `<<<<<<<` marks, so it's listed apart (`stopped`).
    - Pull during an unfinished merge says to finish it first. A merge that needs a name and email says so.
  - Rebasing still can't be finished in Pyroxene, which is an item of its own now.
  - Tests: `a_pull_merges_when_both_sides_have_new_commits`, `a_pull_follows_gits_own_settings`,
    `a_pull_that_stops_says_what_to_do_and_can_be_finished`, `a_pull_that_needs_a_name_says_so` (`src/git.rs`).

## 🔧 Checks and workflow

From the review of 2026-11-30. These keep the checks trustworthy, so a passing result means what it says.

- [x] **Make "ask before committing or pushing" an enforced setting, not only a rule in CLAUDE.md**
  - Why: a rule in CLAUDE.md only works if it's remembered. A permission setting is enforced by
    Claude Code itself every time, whatever happens in the conversation. It's the QMS idea: a
    control is stronger than an instruction.
  - Hint: commit a `.claude/settings.json` with
    `{ "permissions": { "ask": ["Bash(git commit:*)", "Bash(git push:*)"] } }`, then check that
    Claude Code really does ask before a commit.
  - Done: `.claude/settings.json` also covers the PowerShell tool (its rules are separate from
    Bash's), `git -C <path> commit` and `git -c <key>=<value> push` (which `git commit *` doesn't
    match), `gh pr merge`, and the GitHub plugin's tools that write to the repository.

- [x] **Fix the test that fails when Git signs commits**
  - Where: `git_pull_is_not_overwritten_by_the_next_save` in `src/app_cmd.rs`
  - Why: it fails when Git is set to sign commits (`commit.gpgsign=true`) and GPG can't ask for a
    passphrase, as in a Claude Code session, so "142 of 143 pass" has become normal in PR
    descriptions. A test that's known to fail teaches you to stop reading failures, and one day the
    failing test will be a different one.
  - Hint: its `run` helper passes `user.name` and `user.email` but not `commit.gpgsign=false`. Add that.
  - Check: with signing turned on in your Git settings, the full suite passes.
  - Done: `status_keeps_files_that_differ_only_in_case_apart` in `src/git.rs` had the same problem,
    but it only runs on Linux. Both now pass `commit.gpgsign=false`. To check it the same way on any
    machine, force signing on with a GPG program that doesn't exist:
    `GIT_CONFIG_COUNT=2 GIT_CONFIG_KEY_0=commit.gpgsign GIT_CONFIG_VALUE_0=true
    GIT_CONFIG_KEY_1=gpg.program GIT_CONFIG_VALUE_1=pyroxene-no-such-gpg cargo test`

- [x] **Have clippy check test code too, and get to zero warnings**
  - Why: plain `cargo clippy` skips test code. Four warnings have already appeared unnoticed in the
    tests at `src/app_cmd.rs:1876`, `:1928`, `:1936` and `:1973` (seen on 2026-11-30 with
    `--all-targets`). "No new warnings" also means comparing against main every time, while
    "zero warnings" can be checked at a glance.
  - Steps:
    - Change the command in CLAUDE.md to `cargo clippy --all-targets`.
    - Fix the 9 warnings in the app code: the unused theme fields `pink`, `table_stripe`,
      `text_faint` and `tab_active`, plus a few style suggestions.
    - Fix the four test warnings.
    - Then make the rule "zero warnings" (`cargo clippy --all-targets -- -D warnings` fails on any).
  - Done: zero warnings on Windows, Linux and the macOS target. `tab_active` was removed, because the
    active tab takes the editor theme's background. `pink`, `text_faint` and `table_stripe` stay as
    palette colours, marked `#[expect(dead_code, reason = ...)]`.

- [x] **Add GitHub Actions to run the checks on every pull request**
  - Why: the results show up on the PR before you merge, on all three systems. It also closes
    two gaps in DESIGN.md: GitHub's Apple Silicon (ARM) Mac runners can actually run the tests, which
    can't be done in-house, and the Linux run happens without the manual WSL step.
  - Hint: `.github/workflows/ci.yml` running `cargo test` and `cargo clippy --all-targets` on
    `windows-latest`, `ubuntu-latest` and `macos-latest`. Some tests skip themselves when `git` or
    `typst` is missing, so install Typst in the workflow so the compile tests really run. Do this
    after the GPG and clippy items, so the first runs come back clean.
  - Done: every pull request runs on all three systems (Adam's choice; the repository is private, so runs use Actions
    minutes). It also runs on main after each merge, because GitHub shares only main's build cache between branches;
    without it every new pull request built from scratch. The first run found two real bugs, now under 🟡: Git badges
    and Typst export through linked folders. The Git one made `status_in_a_new_repo` fail on Windows and macOS until it
    was fixed.

- [x] **CI took 20 to 30 minutes on Linux and Windows instead of about 5**
  - Why: a run on `main` that was cancelled partway (2026-12-22) saved its half-built cache, and GitHub never replaces
    a saved cache. Every run after it rebuilt nearly 300 crates.
  - Done: only a passing run on `main` saves the cache, and runs on `main` are no longer cancelled. Pull requests that
    change only `.md` files skip CI. `scripts/check.sh` runs everything Linux can check in one command.

- [x] **`many_open_tags_are_read_quickly` could fail on a busy computer too.** Seen twice, 2026-12-25.
      Done, and it was the program: for every comment left open in a template (`{# a`), `tags` looked for `#}`
      through the rest of the file, which took 3.4 s for 50,000 of them. It stops looking once there's none, and
      takes 3 ms. The test now allows 1 second for each kind of tag instead of 5.

## 🟢 Tidy-up (no rush)

- [x] Move `impl eframe::App for App` (the main loop) out of `app_dialogs.rs` into `app.rs`
      or its own file, so it's where you'd expect to find it.
- [x] Split `dialogs()` (about 570 lines) into one function per dialog.
- [x] `fn bold()` is copied into three files. Put one copy somewhere shared. Done: it's in
      `src/fonts.rs`.
- [x] `spell_changed` is also used as the preview's "last edit" timer. Rename it to something like `last_edit`.
      Done: it's `last_edit`.
- [x] Add a `DESIGN.md` covering the *why* behind decisions, so that context comes with a fresh clone.
- [x] Palette shortcut text can disagree with the real keys. The `keys` in `PALETTE` (`src/app.rs`)
      are only what the palette and the Keyboard Shortcuts dialog show. The keys are handled
      separately in `handle_keys` (`src/app_cmd.rs`). Build both from one list, or add a test
      that checks they match.
      Done with the test: the key tables moved, unchanged, into `GLOBAL_KEYS` and `DOC_KEYS`
      (`src/app_cmd.rs`), and `palette_shortcut_text_matches_the_real_keys` checks that each entry's
      keys run its command and that an entry showing no keys has none. They all agreed already.
      One list wasn't chosen: the tables depend on their order, some keys work only with a document
      open, and some commands have two keys (Ctrl+W and Ctrl+F4).
- [x] `git::diff` (`src/git.rs`) turns `\` into `/` in the file name it passes to Git. On Linux
      `\` is an ordinary character in a file name, so the diff fails for a file like `a\b.md`.
      Only replace it on Windows, the same way `normalize` now does.
      Done: the `\` is only replaced on Windows. Tested by `diff_of_a_file_with_a_backslash_in_its_name`
      (not built on Windows, where such a file can't exist).
- [x] `build.rs` uses `#[cfg(windows)]`, which checks the machine doing the build, not the target.
      So checking the macOS target from Windows (`--target aarch64-apple-darwin`) tries to embed the
      Windows icon and prints "program icon not embedded". Builds on a real Mac or Linux machine are
      fine. Hint: check `std::env::var("CARGO_CFG_TARGET_OS")` instead, with `winresource` still a
      Windows-only build dependency.
      Done as hinted: `cfg(windows)` stays around it, because `winresource` is only there on Windows.
- [x] The editor doesn't dim HTML comments the way it dims tags. In `src/highlight.rs` a `<` only
      starts a tag when a letter or `/` follows it, so `<!--`, the comment's text and `-->` all
      show as normal text. A comment can span lines, so this needs state carried from line to line,
      the way fenced code blocks are tracked.
      Done: `inline` dims `<!-- -->` and reports a comment left open, and `layout_job` carries it
      to the next lines (`Comment`). One that starts a line runs to `-->` past blank lines (an HTML
      block); one in a paragraph also ends at a blank line. Test: `html_comments_are_dimmed`.
- [x] The preview keeps the spaces on both sides of an inline HTML comment, so `Shown <!-- x -->
      after` shows two spaces between the words. A browser collapses them to one.
      Done, for dropped tags too: text that follows a space loses its own leading spaces (`parse` in
      `src/preview.rs`). Test: `spaces_around_dropped_inline_html_become_one`.
- [x] Since the Typst crates came in (#39), checking the macOS target from Windows
      (`cargo check --target aarch64-apple-darwin`) fails: `psm` (through `stacker` and
      `typst-eval`) compiles C code and needs a C compiler for macOS. CI's macOS runner still
      checks it. Either set up a cross C compiler (for example `cargo zigbuild`), or make CI the
      macOS check and change the commands in `CLAUDE.md`.
      Done from Linux (2026-12-21): clang is the C compiler for macOS and MinGW for Windows, so
      strict clippy for both runs locally; the commands are in `CLAUDE.md`. In #55 the Windows
      check failed, as it should, when an unused import was put back on purpose. From Windows it would still need a cross
      C compiler, so the commands moved to the Linux machine rather than the Windows one.
- [x] A `.typ` file gets the editor's Markdown colouring, which marks Typst's `#` and `=` lines as
      headings. Plain text would be better until §5 brings Typst colouring.
      Done: `highlight::plain_job`. Test: `a_typ_file_has_no_markdown_colours`.
- [x] Other files that aren't Markdown (`.py`, `.yaml`, `.toml`, ...) get the Markdown colouring too, so
      a `#` comment looks like a heading. `plain_job` would do for them as well. Decide what `.txt` and
      files with no extension should get.
      Done, with more than plain text (Adam, 2026-12-23): `.py`, `.typ`, `.toml`, `.yaml` and `.yml` get
      their own colours (`src/code_colours.rs`), and everything else that isn't Markdown is plain text.
      Tests: `the_file_name_decides_the_colours` and the ones in `code_colours.rs`.
- [x] The preview draws every file that isn't Typst as Markdown, so the `#` comments in a `.py`, `.toml`
      or `.yaml` file become big headings. Decide what it should show for them: the text in a code
      block, or no preview. Seen 2026-12-23.
      Done: no preview (Adam, 2026-12-23). Only notes and Typst files have one (`has_preview` in
      `app_pages.rs`), and on other files its commands say so. Test: `code_files_have_no_preview`.
- [x] The sidebar's outline reads every file as Markdown too, so it lists the `#` comments of a `.py` or
      `.toml` file as headings (`preview::outline`). Seen 2026-12-23.
      Done: it lists a note's headings and Typst's, and says that other files have none. The `#`
      comments in a note's front matter are left out too. Tests: `the_outline_lists_a_notes_headings`
      and `the_outline_reads_typst_and_leaves_code_alone`.
- [x] "Open Preview in Browser" draws a `.typ` file as Markdown (`Cmd::ExternalPreview`). It could open
      the PDF, or be turned off for Typst. Seen 2026-12-23.
      Done: it makes the PDF in the system's temporary folder and opens that. Test:
      `the_browser_gets_a_pdf_of_a_typst_file`.
- [x] The spell checker reads code as if it were a note, so names in `.py`, `.toml`, `.yaml` and `.typ`
      files get underlined. It could check only comments and strings there, or nothing. Seen 2026-12-23.
      Done: only comments and Python's docstrings are checked (Adam, 2026-12-23), and in a `.typ` file
      its text as well (`src/prose.rs`). Tests: `code_files_have_only_their_comments_checked`,
      `typst_files_have_their_text_and_comments_checked` and the ones in `prose.rs`.
- [x] In the preview, inline `code` sits a little higher than the words around it, and its grey box hangs
      below the line. Seen on Windows 11 on 2026-12-23. Check whether Linux does the same.
      Done: every font and size in a line now stands on the same baseline, and the box is drawn behind the
      letters only. Linux had it slightly: code sat about a pixel low, and its box hung too. Tests:
      `inline_code_stands_on_the_same_baseline_as_the_text`, `rows_of_only_code_are_as_far_apart_as_text`
      and `table_cells_stay_on_one_row`.
- [x] Selected text is dark purple on dark grey, in the editor and in every field, so it's hard to read
      (a contrast of 1.6 to 1; 4.5 is the least for text). Seen 2026-12-23.
      Done: selected text in the editor has the theme's own text colour, and fields use the palette's
      accent on a darker selection. Test: `selected_text_can_be_read`.
- [x] Clicking below the text of a short note takes the keyboard away instead of putting the cursor in the
      note, so what's typed next is lost. Seen 2026-12-23.
      Done: egui 0.34 ignores the height in `TextEdit::min_size`, so the field was only as tall as its
      text. Its height is now asked for in rows. Test: `a_click_below_the_text_types_in_the_note`.
- [x] A scrollbar shows beside a file tree that fits its panel. Seen 2026-12-23; it came with New Note (!74).
      Done: egui rounded the room under the tree up, to just over the panel's height. Test:
      `a_short_tree_has_no_scrollbar`.
- [x] The folder browser's menu says "Show in Explorer" on Linux and macOS too, where the program has
      another name ("Show in Files", "Reveal in Finder"). Seen 2026-12-23.
      Done: each system's own name, and its own file manager is asked (`folder::show_in_files`). Before, the
      folder went through egui's `open_url`, which on Windows starts the web browser. Explorer and Finder
      now select the file too. Tests: `the_folder_browsers_menu_shows_a_file_in_the_file_manager`,
      `a_file_is_shown_by_the_systems_file_manager`.
- [x] Clicking a file in the folder browser that Pyroxene can't edit (a picture, a PDF, a Word file) goes through
      `open_url` too, so on Windows it opens in the web browser, not in its own program. The address isn't
      escaped either, there and in `open_in_browser` (`app_cmd.rs`): a `#`, `?` or `%20` in a file's name leads to
      another file, or none. Found 2026-12-24 by reading the code.
      Done: a document opens in its own program (`folder::open_outside`). Only the kinds `folder::is_document`
      lists: anything else is shown in the file manager, because Windows would run a program or script from
      one click. The browser's addresses are escaped, the HTML preview's `<base>` too (`file_address`).
      Tests: `a_click_opens_a_document_but_never_a_program`, `a_program_or_script_is_not_a_document`,
      `a_file_address_leads_back_to_the_file`.
- [x] Front matter with thousands of lists inside each other ends the program: the YAML reader calls itself
      for each one until the stack is full (`publish/front_matter.rs`). Nobody writes that by accident, but
      a note from someone else could. Seen 2026-12-23 in a test with 100,000 of them.
      Done with the project search, which reads every note's front matter: `check_size` refuses it first.
      It also refuses aliases of aliases, which the reader copies until the memory is full. Test:
      `front_matter_too_big_to_read_is_an_error`.
- [x] The spell checker underlines every `[[wikilink]]` and `:emoji:` between two words as too many spaces,
      and its fix deletes the link: Harper is given spaces in their place. Seen 2026-12-23. Done: a finding
      that would delete something hidden is dropped (`Checker::check`). Test:
      `a_wikilink_is_not_too_many_spaces`.
- [x] With a note open, what's typed for a dialog goes into the note: Ctrl+G and a number wrote the number into
      it, because the editor kept the keyboard. Seen 2026-12-24 in the dialog for new notes. Done: a dialog
      takes the keyboard, and the editor gets it back when it closes (`handle_keys`). Test:
      `a_dialog_takes_the_keyboard_and_gives_it_back`.
- [x] On Windows, a link written as `[x](%5C%5Cserver%5Cshare%5Cx.md)` in any note of the open folder made Pyroxene
      look for that file while it worked out the backlinks, with no click. Windows then signs in to that
      computer, and a note can come from anyone. Found 2026-12-24 by reading the code, and seen on Windows with
      its own share. Done: `on_network` in `src/links.rs` knows such an address, and nothing looks for one unasked:
      links, the preview's pictures, an image or a `template.json` file for the pages preview, and the files a
      template names when it's imported. Tests: `a_link_to_another_computer_isnt_looked_for`,
      `an_image_on_another_computer_isnt_looked_for`, `a_template_cant_name_files_on_another_computer`.
- [x] Two things still open an address on another computer (`\\server\share`), both after a click: following such a
      link in the preview, and exporting a note that lists one under `supporting-notes`. Decide whether to ask first,
      since a note from someone else can hide it behind other text. Found 2026-12-24.
      Done: both ask first and show the real address (`App::ask_other_computer`), every time. The share that
      the open folder or the note is on needs no question. Tests: `a_link_to_another_computer_asks_first`,
      `export_asks_before_it_reads_notes_on_another_computer`, `the_share_the_notes_are_on_needs_no_question`.
- [x] The spell checker reads a note template (`.md.j2`) as plain text, so it underlines the names in
      `{{ title | yaml }}`. Its colours are plain text's too. Seen 2026-12-24.
      Done: a template is a language of its own (`Language::Template`). It has a note's colours, with its tags
      in their own, and only the note's text is checked: not the tags, the comments or the front matter. Tests:
      `a_templates_names_are_not_spelling_mistakes`, `a_template_has_a_notes_colours_and_its_tags_their_own`.
- [x] The spell checker underlines the `C.` in a sentence that ends in `190 °C.`, which engineering notes do
      often. Seen 2026-12-23 in a screenshot; which Harper rule it is hasn't been looked at.
      Done: it was the spelling rule. Harper takes any single letter and the full stop after it for one word,
      so units, variables and initials (`J. Smith`) were underlined unless the text ended there. Test:
      `a_letter_before_a_full_stop_is_not_a_spelling_mistake`.

## Ideas for tests

- [x] `find_in`: wraparound, searching backwards, case-insensitive matches, a query longer than the text
      Done: the three tests that start with `find_` (`src/app.rs`). They found nothing wrong.
- [x] `git::status` parsing with a renamed file and with a merge conflict
      Done, and it found a bug: for a rename that isn't staged (`git add -N`), or a copy
      (`status.renames = copies`), the old name was read as another change, and one such as `日記.md` ended
      the program. Tests: `status_of_a_renamed_or_copied_file_is_one_change`, `status_shows_merge_conflicts`.
- [x] Close-dialog bug: once fixed, write a test that would have caught it
      Done: `close_dialog_closes_its_own_document_after_tabs_shift` and
      `close_dialog_does_nothing_if_its_document_is_gone` (`src/app_cmd.rs`).
