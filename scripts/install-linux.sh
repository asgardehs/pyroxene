#!/bin/sh
# Installs Pyroxene for the current user, so it shows up in the desktop's app launcher and in "Open
# with" for Markdown files. Nothing needs root. A release has this script as install.sh, next to the
# program, and installs that. In the source code, it builds the program first.
#
#   scripts/install-linux.sh              install into ~/.local (install.sh in a release)
#   scripts/install-linux.sh --uninstall  remove what the install put there
#
# PREFIX=/some/dir changes ~/.local. Settings (~/.config/Pyroxene) and templates
# (~/.local/share/Pyroxene) are the program's own and are never touched.
set -eu

PREFIX="${PREFIX:-$HOME/.local}"
BIN="$PREFIX/bin/pyroxene"
DESKTOP="$PREFIX/share/applications/pyroxene.desktop"
ICONS="$PREFIX/share/icons/hicolor"

refresh() {
    # Not every desktop has these; the launcher picks the changes up on its own later if they're missing.
    command -v update-desktop-database >/dev/null 2>&1 && update-desktop-database -q "$PREFIX/share/applications" || true
    command -v gtk-update-icon-cache >/dev/null 2>&1 && gtk-update-icon-cache -q -t "$ICONS" || true
}

if [ "${1:-}" = "--uninstall" ]; then
    rm -f "$BIN" "$DESKTOP" "$ICONS/32x32/apps/pyroxene.png" "$ICONS/256x256/apps/pyroxene.png"
    refresh
    echo "Removed Pyroxene from $PREFIX"
    exit 0
fi

cd "$(dirname "$0")"
if [ -f pyroxene ]; then
    # a release: everything is in this folder
    program=pyroxene entry=pyroxene.desktop icons=.
else
    cd ..
    cargo build --release
    program=target/release/pyroxene entry=assets/linux/pyroxene.desktop icons=assets/brand
fi

install -Dm755 "$program" "$BIN"
install -Dm644 "$entry" "$DESKTOP"
install -Dm644 "$icons/pyroxene-icon-32.png" "$ICONS/32x32/apps/pyroxene.png"
install -Dm644 "$icons/pyroxene-icon-256.png" "$ICONS/256x256/apps/pyroxene.png"
refresh

echo "Installed Pyroxene to $BIN"
case ":$PATH:" in
    *":$PREFIX/bin:"*) ;;
    *) echo "Note: $PREFIX/bin isn't on your PATH, so 'pyroxene' won't run from a terminal (the launcher still works)." ;;
esac
