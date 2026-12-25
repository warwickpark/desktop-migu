#!/bin/sh
# Install the GNOME Shell extension for the current user, from the unpacked
# Desktop Migu archive or from the source tree. The app is installed separately.
set -eu
here=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd)
uuid=migu@mercen.net
if [ -d "$here/$uuid" ]; then
  source="$here/$uuid"
  icon="$here/net.mercen.migu-256.png"
else
  source="$here/../../gnome/$uuid"
  icon="$here/../../assets/icons/icon-256.png"
fi
target="${XDG_DATA_HOME:-$HOME/.local/share}/gnome-shell/extensions/$uuid"
mkdir -p "$target"
install -m 644 "$source/metadata.json" "$source/extension.js" "$target/"
install -m 644 "$icon" "$target/icon.png"

# A running Shell does not know a new extension yet, so gnome-extensions
# cannot enable it. Add it to the list that the next session reads.
enabled=$(gsettings get org.gnome.shell enabled-extensions)
case "$enabled" in
  *"'$uuid'"*) ;;
  "@as []" | "[]") gsettings set org.gnome.shell enabled-extensions "['$uuid']" ;;
  *) gsettings set org.gnome.shell enabled-extensions "${enabled%]}, '$uuid']" ;;
esac
if [ "$(gsettings get org.gnome.shell disable-user-extensions)" = true ]; then
  echo "Extensions are turned off. Turn them on in the Extensions app." >&2
fi
echo "Installed. Log out and back in, then start Desktop Migu."
