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

# The oldest Rust that builds the app.
new_enough() {
  echo "$1" | awk -F. '{ exit !($1 > 1 || ($1 == 1 && $2 >= 95)) }'
}
has() {
  command -v "$1" >/dev/null
}
# A Rust installed a moment ago is only in the PATH of the next login.
cargo_home="${CARGO_HOME:-$HOME/.cargo}/bin"
check() {
  missing=
  for tool in git cc pkg-config; do
    has "$tool" || missing="$missing $tool"
  done
  for library in alsa x11 wayland-client xkbcommon; do
    pkg-config --exists "$library" 2>/dev/null || missing="$missing $library"
  done
  rust=$(cargo --version 2>/dev/null | cut -d' ' -f2) || rust=
  if ! new_enough "$rust" && [ -x "$cargo_home/cargo" ]; then
    PATH="$cargo_home:$PATH"
    rust=$(cargo --version 2>/dev/null | cut -d' ' -f2) || rust=
  fi
  new_enough "$rust" || missing="$missing rust-1.95"
}
check
if [ -n "$missing" ]; then
  echo "These are needed first:$missing"
  id=$(. /etc/os-release 2>/dev/null && echo "${ID:-} ${ID_LIKE:-}") || id=
  # Systems with a read-only base install packages in their own ways.
  [ ! -e /run/ostree-booted ] || id=
  # Rustup keeps its own Rust. Only this build uses the one it adds here.
  rustup=
  case "$missing" in
    *rust*) ! has rustup || rustup=1 ;;
    *) rustup=0 ;;
  esac
  refresh=
  packages=
  case " $id " in
    *" arch "*)
      packages="sudo pacman -S --needed --noconfirm git base-devel alsa-lib libx11 wayland libxkbcommon"
      [ -n "$rustup" ] || packages="$packages rust"
      ;;
    *" debian "* | *" ubuntu "*)
      refresh="sudo apt-get update"
      # Installing rustup removes an older Rust package. Let apt ask about it.
      yes=" -y"
      if [ -z "$rustup" ]; then
        offered=$(LC_ALL=C apt-cache policy cargo 2>/dev/null | sed -n 's/^ *Candidate: //p')
        if new_enough "$offered"; then
          rust=cargo
        else
          rust=rustup
          rustup=1
          ! has cargo || yes=
        fi
      else
        rust=
      fi
      packages="sudo apt-get install$yes git build-essential pkg-config libasound2-dev libx11-dev libwayland-dev libxkbcommon-dev${rust:+ $rust}"
      ;;
    *" fedora "*)
      packages="sudo dnf install -y git gcc pkgconf-pkg-config alsa-lib-devel libX11-devel wayland-devel libxkbcommon-devel"
      [ -n "$rustup" ] || packages="$packages cargo"
      ;;
  esac
  toolchain=
  [ "$rustup" != 1 ] || toolchain="rustup toolchain install stable --profile minimal"
  if [ -n "$packages" ]; then
    [ -z "$refresh" ] || echo "  $refresh"
    echo "  $packages"
    [ -z "$toolchain" ] || echo "  $toolchain"
    if [ -t 0 ]; then
      printf 'Install them now? Your password may be needed. [Y/n] '
      read -r answer || answer=n
      case "$answer" in
        "" | [Yy]*)
          $refresh
          $packages
          if [ -n "$toolchain" ]; then
            $toolchain
            export RUSTUP_TOOLCHAIN=stable
          fi
          check
          ;;
      esac
    fi
  fi
  if [ -n "$missing" ]; then
    echo "Still needed:$missing" >&2
    case "$missing" in
      *rust*) echo "Rust: https://rustup.rs" >&2 ;;
    esac
    echo "Then run this again: sh '$0'" >&2
    exit 1
  fi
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
