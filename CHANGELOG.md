# Changelog

What's new in each version of Pyroxene, for the people who use it. The newest version is first.

## 1.0.2 (not released yet)

### New

- The Backlinks tab also lists what the open note links to, with missing notes in red and web addresses apart. A click opens
  one, and "Show in Text" in its right-click menu shows where the link is.
- Searches can be saved under a name, with the bookmark button in the Search tab. They're listed there while the field is
  empty, and in the command search. They're kept in the project, in `.pyroxene/searches.json`, or in a folder you choose in
  Settings.
- The notes a search found can be moved to another folder, with the folder button in the Search tab. Every note is shown
  first, none replaces another file, the links to them can be updated, and "Move Them Back" undoes it.

### Fixed

- Ctrl+click on an email address such as `<me@example.com>` looked for a file with that name

## 1.0.1 (2026-12-29)

### New

- Ctrl+click follows a link in the editor, and so does "Open Link" in its right-click menu
- `[[Wikilinks]]` have the colour of links in the editor

### Fixed

- Saving a file that isn't UTF-8, such as an old note in Windows-1252, damaged its accented letters. Now they're shown
  right, and Pyroxene asks before it converts the file to UTF-8.
- A PDF or another file that isn't text no longer opens in a tab, where saving would have damaged it
- "Add to dictionary" no longer replaces a word list that can't be read
- A merge with conflicts, such as one from a pull, can be finished with Commit. Pyroxene first checks that Git's conflict
  marks are gone.
- A file that was deleted with `git rm` can be committed
- "Show hidden files" in the folder browser stays on after Pyroxene is closed and opened again
- Pull works when both you and someone else have new commits: it merges them, unless your Git settings say otherwise.
  If you both changed the same file, it says which one and how to finish.

## 1.0.0 (2026-12-25)

The first version, for Windows and Linux.

### Writing

- A Markdown editor with a live preview, tabs, find and replace, a formatting toolbar, and dark and light themes
- Callouts, tables, task lists and code blocks, and colours for Python, TOML, YAML and Typst files
- Spelling and grammar checking in English (American, Australian, British, Canadian and Indian), done on your
  computer. A project can have its own word list.
- Images pasted or dropped into a note are saved next to it, and shown in the preview
- Text you hadn't saved is offered back after a crash

### Finding and connecting notes

- Links between notes with `[[wikilinks]]`, and in the `related` field at the top of a note
- Backlinks: which notes point to the one you're reading
- Renaming or moving a note offers to update the links to it
- Go to any file by name (Ctrl+P), and search every note by its words or its front matter (Ctrl+Shift+F)
- Templates for new notes, which ask for what they need (Ctrl+Shift+N)

### Your project folder

- A file browser to make, rename, move and delete notes and folders. Deleted files go to the Recycle Bin or Trash.
- Git in the window: see what changed, commit, pull, push, clone, and start a branch
- Changes other programs make in the folder show up by themselves

### Staying up to date

- Pyroxene can check for a new version once a day and say so in the status bar. It's off until you turn it on in
  Settings, and it never downloads or installs anything.

### Publishing

- See a note as finished pages while you write, and export it to PDF. Typst is built in.
- A template for notes and reports comes with Pyroxene, and you can import Typst templates you already have
- Save a note as HTML, or copy it as HTML

### Good to know

- On Linux under Wayland, files can't be dropped on the window. Copy the file and paste it instead.
- Emoji are drawn in one colour.
- The Git features need [Git](https://git-scm.com) installed.
- macOS isn't supported yet.
