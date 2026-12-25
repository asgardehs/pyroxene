# Licensing

Pyroxene, a notes app that keeps notes next to your work.
Copyright (C) 2026 Adam Bick

This program is free software: you can redistribute it and/or modify it under the terms of the GNU
General Public License as published by the Free Software Foundation, either version 3 of the
License, or (at your option) any later version.

This program is distributed in the hope that it will be useful, but WITHOUT ANY WARRANTY; without
even the implied warranty of MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE. See the GNU
General Public License for more details.

You should have received a copy of the GNU General Public License along with this program, in the
file [LICENSE](LICENSE). If not, see <https://www.gnu.org/licenses/>.

## Additional permission for exported documents

Additional permission under GNU GPL version 3 section 7:

When Pyroxene exports or copies a document, it writes some material of its own into the result:
for example the Typst definitions at the top of an exported `.typ` file (callouts, tables, code
blocks), and the HTML and style sheet around an exported HTML page. As a special exception, you
may use, copy, modify and distribute that material, as part of the exported document or of any
work made from it (such as the PDF compiled from it), under terms of your choice, without the GNU
General Public License applying to it.

This exception covers only the material Pyroxene writes into documents. It doesn't apply to
Pyroxene itself or to its source code. If you modify Pyroxene, you may extend this exception to
your version, but you are not required to; if you don't, delete this section from your version.

**Why:** your notes and the documents made from them are yours. Without this exception, a report
exported from Pyroxene would arguably carry GPL-licensed code into whatever you send it to.

## What this licence doesn't cover

These are under their own licences, kept next to them:

- **Font Awesome Free** fonts and icons, in `assets/fonts/`: fonts under the SIL OFL 1.1, icons
  under CC BY 4.0 ([LICENSE-FontAwesome.txt](assets/fonts/LICENSE-FontAwesome.txt)).
- **Material Icon Theme** file and folder icons, in `assets/icons/`: MIT
  ([LICENSE-MaterialIconTheme.txt](assets/icons/LICENSE-MaterialIconTheme.txt)).
- **Lucide** line icons for the window's toolbars, in `assets/ui/`: ISC
  ([LICENSE-Lucide.txt](assets/ui/LICENSE-Lucide.txt)).
- **The Rust crates** Pyroxene is built from, each under its own licence, all of them compatible
  with the GPL version 3. Some of them carry fonts and other files with licences of their own.

[The third-party licences](assets/notices/third-party.html) has all of these in full. It's built
into Pyroxene: About opens it.
