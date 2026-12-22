#!/bin/sh
# Build Desktop Migu and add it to the applications of the current user.
# With --app, leave the GNOME extension alone. With --uninstall, remove the app
# again. Settings are kept.
set -eu
cd "$(dirname "$0")/.."
id=net.mercen.migu
bin="$HOME/.local/bin/migu"
data="${XDG_DATA_HOME:-$HOME/.local/share}"
entry="$data/applications/$id.desktop"
icon="$data/icons/hicolor/512x512/apps/$id.png"

refresh() {
  if command -v update-desktop-database >/dev/null; then
    update-desktop-database -q "$data/applications" || true
  fi
  # A cache without the icon would hide it. Themes without one need nothing.
  if [ -f "$data/icons/hicolor/icon-theme.cache" ] && command -v gtk-update-icon-cache >/dev/null; then
    gtk-update-icon-cache -qtf "$data/icons/hicolor" || true
  fi
}

case "${1:-}" in
  "" | --app) ;;
  --uninstall)
    rm -f "$bin" "$entry" "$icon"
    refresh
    echo "Removed. The GNOME extension stays: gnome-extensions uninstall migu@mercen.net"
    exit ;;
  *) echo "Usage: $0 [--app | --uninstall]" >&2; exit 2 ;;
esac

cargo build --release --locked
install -D -m 755 "${CARGO_TARGET_DIR:-target}/release/migu" "$bin"
install -D -m 644 assets/icons/icon.png "$icon"
# The session may not search ~/.local/bin, so name the file in full.
mkdir -p "${entry%/*}"
sed "s|^Exec=migu|Exec=\"$bin\"|" "assets/linux/$id.desktop" > "$entry"
chmod 644 "$entry"
refresh
echo "Added Desktop Migu to your applications."

if [ "${1:-}" != --app ] && command -v gnome-shell >/dev/null; then
  sh tools/install-gnome.sh
fi
