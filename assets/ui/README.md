# Toolbar icons

The line icons in the window's chrome (the main toolbar, the tool strip, the editor's formatting
toolbar, the tabs and the status bar) come from [Lucide](https://lucide.dev), which is ISC-licensed
(`LICENSE-Lucide.txt`, Copyright (c) 2026 Lucide Icons and Contributors). They were copied from
commit `92e9f3192b35c5ef10375626234e68bf29afde52` (2026-12-22) and are unchanged.

Only the icons Pyroxene uses are here. Lucide has no plain bold icon at that commit, so bold uses
`letter-b`.

**How they are drawn.** Lucide draws in `currentColor`. `src/ui_icons.rs` sets that to white,
draws each icon into a texture the first time it's needed, at the screen's pixel size, and tints it
when painting, so one texture serves every colour.

**To add an icon,** copy its `.svg` from Lucide's `icons/` folder at the same commit into this one,
and add its name to the sorted list in `src/ui_icons.rs`. The tests check the list is sorted, that
every icon draws, and that the window uses every icon.

The folder browser's coloured file and folder icons are a different set, in `assets/icons/`.
