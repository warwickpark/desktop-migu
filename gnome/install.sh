#!/bin/sh
# Build the Desktop Migu app for this extension and install it for the current
# user. It needs no administrator rights.
set -eu
repo=https://github.com/warwickpark/desktop-migu-gnome.git
# The packaging script fills in the version that belongs to this extension.
revision=main

# The terminal may close as soon as this ends.
finish() {
  status=$?
  [ "$status" = 0 ] || echo "Desktop Migu was not installed." >&2
  if [ -t 0 ]; then
    printf 'Press Enter to close. '
    read -r _ || true
  fi
}
trap finish EXIT

missing=
for tool in git cargo cc pkg-config; do
  command -v "$tool" >/dev/null || missing="$missing $tool"
done
if command -v pkg-config >/dev/null; then
  for library in alsa x11 wayland-client xkbcommon; do
    pkg-config --exists "$library" || missing="$missing $library"
  done
fi
if [ -n "$missing" ]; then
  echo "These are needed first:$missing" >&2
  id=$(. /etc/os-release 2>/dev/null && echo "${ID:-} ${ID_LIKE:-}") || id=
  case " $id " in
    *" arch "*) echo "  sudo pacman -S --needed git rust base-devel alsa-lib libx11 wayland libxkbcommon" ;;
    *" debian "* | *" ubuntu "*) echo "  sudo apt install git build-essential pkg-config libasound2-dev libx11-dev libwayland-dev libxkbcommon-dev" ;;
    *" fedora "*) echo "  sudo dnf install git gcc pkgconf-pkg-config alsa-lib-devel libX11-devel wayland-devel libxkbcommon-devel" ;;
  esac >&2
  case "$missing" in
    *cargo*) echo "Rust: https://rustup.rs" >&2 ;;
  esac
  echo "Then run this again: sh '$0'" >&2
  exit 1
fi

# Keep the sources, so that the next version builds faster.
source="${XDG_CACHE_HOME:-$HOME/.cache}/desktop-migu"
mkdir -p "$source"
cd "$source"
[ -d .git ] || git init -q
echo "Downloading Desktop Migu…"
git fetch -q --depth 1 "$repo" "$revision"
git checkout -q --force --detach FETCH_HEAD
echo "Building. The first time takes a few minutes."
unset CARGO_TARGET_DIR
sh tools/install-linux.sh
