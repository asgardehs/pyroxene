# Pyroxene

<img src="assets/brand/pyroxene-icon-256.png" alt="" width="96" align="right">

**A Markdown notes app that keeps your notes right next to your work: in the same folder, version-controlled
with Git, and ready to become a finished document.**

![Pyroxene with a project open: its files on the left, a note being written in the middle, and the preview on the right](assets/readme/window.png)

Notes, data and scripts live together in one project folder, as ordinary files. When it's time, the same
notes become a report, typeset by [Typst](https://typst.app). Nothing is copied into another tool, and Git
keeps the history of all of it.

Pyroxene is a native program for Windows and Linux, written in Rust. There's no browser inside, no account,
and nothing about you or your notes is collected.

## What it does

**Write**

- A Markdown editor with a live preview beside it, tables, task lists, callouts and code blocks
- Spelling and grammar checked on your own computer, by [Harper](https://writewithharper.com), in English
- Images pasted or dropped into a note, and saved next to it
- Unsaved text that comes back after a crash

**Find and connect**

- `[[Wikilinks]]` between notes, and backlinks that show what points to a note
- Renaming or moving a note offers to update the links to it
- Go to any file with Ctrl+P, and search every note with Ctrl+Shift+F, by words or by its front matter:
  `cure type:observation WHERE status != 'done'`
- Searches you use often, saved under a name, and the notes they find moved to another folder together
- Templates for new notes, which ask for what they need

**Keep the history**

- Git is built into the window: see what changed, commit, pull, push and start a branch
- Changes other programs make in the folder show up by themselves

**Publish**

- See your note as finished pages while you type, then export it to PDF. Typst is built in, so there's nothing
  more to install.
- Start with Pyroxene's own template, or import a Typst template you already have
- Save a note as HTML

![A note and a report made with Pyroxene's own template](assets/readme/typst-template.png)

## Install

Download it from the [releases page](../../releases) and unpack it:

- **Windows:** open `pyroxene.exe` in the folder. Windows warns the first time ("Windows protected your PC"),
  because this version isn't signed yet. Choose **More info**, then **Run anyway**.
- **Linux:** run `./install.sh` in the folder.

You can also [build it yourself](#build-it).

What it needs:

- **Windows or Linux** on an Intel or AMD processor, with OpenGL 2.0 or newer. On Linux, a system from 2022 or
  later. macOS is planned for after 1.0.
- **[Git](https://git-scm.com)**, for the Git features. Everything else works without it.

To uninstall it, delete its folder on Windows, or run `scripts/install-linux.sh --uninstall` (`install.sh` in the
download) on Linux. Your notes stay where they are.

## Getting started

1. Open the folder your work is in: ☰ > File > Open Folder. It can be one you already use, with or without Git.
2. Click a note to open it, or press Ctrl+Shift+N to start one from a template.
3. Switch the preview from **Markdown** to **Pages** to see the finished document.
4. Choose ☰ > File > Export to Typst to make the PDF.

Every command is in the search field at the top of the window, with its shortcut if it has one.

A few lines at the top of a note fill in the template. `layout: report` adds a cover and a table of contents:

```yaml
---
title: Watering trial
author: Greenhouse team
date: 2026-12-18
layout: report
---
```

## Your files stay yours

- Notes are plain Markdown files in your own folder. Stop using Pyroxene and they're all still there.
- Pyroxene goes online only when you ask it to: for Git, to download a Typst package, or to open a link. It can
  also look for a new version once a day, if you turn that on in Settings.
- What Pyroxene writes into the documents you export is yours to use under any terms.

## Build it

You need [Rust](https://rustup.rs) 1.92 or newer and a C compiler.

```sh
cargo run --release        # build and start it
scripts/install-linux.sh   # Linux: install it for your user, with a launcher entry
```

[CLAUDE.md](CLAUDE.md) explains how the code is laid out and tested, [DESIGN.md](DESIGN.md) why it's built the
way it is, and [FEATURES.md](FEATURES.md) what's planned.

To report a bug or help out, see [CONTRIBUTING.md](CONTRIBUTING.md). For a security problem, see
[SECURITY.md](SECURITY.md).

## License

Pyroxene is free software under the [GNU General Public License, version 3 or later](LICENSE), with an
exception for the documents you export ([LICENSING.md](LICENSING.md)). The fonts, icons and libraries in it have
[licenses of their own](assets/notices/third-party.html).

## Built with Claude

Pyroxene was built with help from [Claude](https://claude.com/claude-code), Anthropic's AI model, which wrote
most of the code, tests and documentation. Adam Bick decides what Pyroxene does and how it works, and approves
every change before it goes in.
