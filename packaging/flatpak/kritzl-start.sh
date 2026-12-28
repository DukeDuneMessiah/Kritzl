#!/bin/sh
# Flatpak only: the app ID changed from io.github.DukeDuneMessiah.Kritzel to org.kritzl.Kritzl. On the first start,
# copy the settings of the former ID, then run Kritzl. Notebooks lie in the user's folders and need nothing.
old="$HOME/.var/app/io.github.DukeDuneMessiah.Kritzel/config/kritzel-desktop"
new="${XDG_CONFIG_HOME:-$HOME/.var/app/org.kritzl.Kritzl/config}/kritzel-desktop"
if [ -d "$old" ] && [ ! -e "$new" ]; then
    cp -a "$old" "$new" || rm -rf "$new"
fi
exec /app/libexec/kritzl-desktop "$@"
