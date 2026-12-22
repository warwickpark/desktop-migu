#!/bin/sh
# Remove what tools/install-linux.sh put into the current user's home. Settings
# and the GNOME extension stay.
set -eu
id=net.mercen.migu
data="${XDG_DATA_HOME:-$HOME/.local/share}"
rm -f "${XDG_BIN_HOME:-$HOME/.local/bin}/migu" \
  "$data/applications/$id.desktop" \
  "$data/icons/hicolor/256x256/apps/$id.png" \
  "$data/icons/hicolor/512x512/apps/$id.png" \
  "${XDG_CONFIG_HOME:-$HOME/.config}/autostart/$id.desktop"
if command -v update-desktop-database >/dev/null; then
  update-desktop-database -q "$data/applications" || true
fi
echo "Removed Desktop Migu. To remove the GNOME extension too: gnome-extensions uninstall migu@mercen.net"
