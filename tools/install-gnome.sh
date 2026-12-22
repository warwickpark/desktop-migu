#!/bin/sh
# Install the GNOME Shell extension for the current user.
set -eu
cd "$(dirname "$0")/.."
uuid=migu@mercen.net
target="${XDG_DATA_HOME:-$HOME/.local/share}/gnome-shell/extensions/$uuid"
mkdir -p "$target"
install -m 644 "gnome/$uuid/metadata.json" "gnome/$uuid/extension.js" "$target/"
install -m 644 assets/icons/icon.png "$target/icon.png"
sh tools/gnome-setup.sh > "$target/install.sh"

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
