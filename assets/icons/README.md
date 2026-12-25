# File and folder icons

The icons in the folder browser come from the
[Material Icon Theme](https://github.com/material-extensions/vscode-material-icon-theme) for VS Code,
which is MIT-licensed (`LICENSE-MaterialIconTheme.txt`, Copyright (c) 2025 Material Extensions). They
were copied from commit `5aea966e6c80c3db69570e532d6dca604bdb15c6` (2026-12-06) and are unchanged.
Two more are made the way the theme makes them, below.

Only the icons Pyroxene uses are here, from the theme's `src/core/icons/fileIcons.ts` and
`folderIcons.ts`: Markdown, Typst, notes and office files, common code and config files, and the
folders a notes folder or a project tends to have.

**Made the way the theme makes them.** The theme's build writes these instead of keeping them as files:

- `file.svg` and `folder.svg`: one path each, in the theme's default colour `#90a4ae`, written the way
  `generateFileIcons` and `generateFolderIcons` do (`src/core/generator/` in the theme).
- **Open folders:** the theme's build makes `folder-x-open.svg` from `folder-x.svg` by swapping the
  folder's path for an open one (`src/scripts/svg/generateOpenFolderIcons.ts`). Pyroxene does the same
  swap when it loads an icon (`file_icons::open_folder`), so the open versions aren't stored here.

**Which names get which icon** is in `src/file_icons/tables.rs`, made by `make_tables.py` from the
theme's own lists and rules, keeping only names whose icon is here. To add an icon, copy its `.svg`
from the theme's `icons/` folder into this one and run the script on a checkout of the theme:

    python assets/icons/make_tables.py path/to/vscode-material-icon-theme

The tests check that every name in the tables has an icon, that every icon draws, and that every
folder icon opens.
