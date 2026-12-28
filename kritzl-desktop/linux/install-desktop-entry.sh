#!/bin/sh
# Installs Kritzl for the current user as an app with its icon: start menu, task bar (under Wayland the compositor
# finds the icon through the app ID `org.kritzl.Kritzl`) and the action "Bildschirmausschnitt in Kritzl", which can
# be put on a key or a pen button in the desktop settings.
#   kritzl-desktop/linux/install-desktop-entry.sh [path to the kritzl-desktop program]
# Remove again: kritzl-desktop/linux/install-desktop-entry.sh --remove
set -eu
here=$(cd "$(dirname "$0")" && pwd)
repo=$(cd "$here/../.." && pwd)
data="${XDG_DATA_HOME:-$HOME/.local/share}"
entry="$data/applications/org.kritzl.Kritzl.desktop"
png="$data/icons/hicolor/256x256/apps/org.kritzl.Kritzl.png"
# Entry and icon of the former app ID.
rm -f "$data/applications/io.github.DukeDuneMessiah.Kritzel.desktop" "$data/icons/hicolor/256x256/apps/io.github.DukeDuneMessiah.Kritzel.png"
if [ "${1:-}" = "--remove" ]; then
    rm -f "$entry" "$png"
    echo "Kritzl-Starter entfernt."
    exit 0
fi
bin="${1:-$repo/target/release/kritzl-desktop}"
bin=$(cd "$(dirname "$bin")" && pwd)/$(basename "$bin")
if [ ! -x "$bin" ]; then
    echo "Programm fehlt: $bin (zuerst: cargo build --release -p kritzl-desktop)" >&2
    exit 1
fi
mkdir -p "$(dirname "$entry")" "$(dirname "$png")"
cp "$repo/kritzl-desktop/assets/icon.png" "$png"
sed "s|@BIN@|$bin|g" "$here/org.kritzl.Kritzl.desktop" > "$entry"
command -v update-desktop-database >/dev/null 2>&1 && update-desktop-database "$data/applications" >/dev/null 2>&1 || true
command -v gtk-update-icon-cache >/dev/null 2>&1 && gtk-update-icon-cache -q -t "$data/icons/hicolor" >/dev/null 2>&1 || true
echo "Kritzl ist im Startmenü: $entry"
