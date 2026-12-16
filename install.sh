#!/bin/bash
# Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
# Installs the WBS TAP plugin into the OBS of this user. No sudo.
#   ./install.sh            install (the .so beside this script, or built here with cargo)
#   ./install.sh --remove   take it away
set -e
cd "$(dirname "$0")"
D="${XDG_CONFIG_HOME:-$HOME/.config}/obs-studio/plugins/wbs-tap"
if [ "$1" = --remove ]; then rm -rf "$D"; echo "• removed $D"; exit 0; fi
if [ -f wbs-tap.so ]; then SO=wbs-tap.so; else cargo build --release -p wbs-obs; SO=target/release/libwbs_tap.so; fi
mkdir -p "$D/bin/64bit"
# A new file, then a move: OBS may have the old one open.
cp "$SO" "$D/bin/64bit/wbs-tap.so.new"; mv "$D/bin/64bit/wbs-tap.so.new" "$D/bin/64bit/wbs-tap.so"
echo "✔ $D/bin/64bit/wbs-tap.so"
if pgrep -x obs >/dev/null; then echo "• OBS runs: start it again to load the plugin"; fi
if flatpak info com.obsproject.Studio >/dev/null 2>&1; then echo "• The Flatpak of OBS does not see the Tap's memory: use the package of your distribution"; fi
