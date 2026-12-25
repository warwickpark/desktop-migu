#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
for icon in assets/icons/icon-256.png assets/icons/icon-512.png; do
  if [ ! -s "$icon" ]; then
    echo "Missing $icon" >&2
    exit 1
  fi
done
. ./tools/release-env.sh
MIGU_VERSION=$(migu_version)
export MIGU_VERSION
cargo rustc --locked --release --bin migu -- -C strip=symbols

target_dir=${CARGO_TARGET_DIR:-target}
arch=$(uname -m)
case "$arch" in
  x86_64) arch=x64 ;;
  aarch64|arm64) arch=arm64 ;;
esac
name="Desktop-Migu-Linux-$arch"
mkdir -p dist
work=$(mktemp -d dist/.linux.XXXXXX)
trap 'rm -rf "$work"' EXIT
package="$work/$name"
mkdir -p "$package"
install -m 755 "$target_dir/release/migu" "$package/migu"
install -m 644 LICENSE CREDITS.md assets/fonts/MiguRound-LICENSE.txt "$package/"
install -m 644 packaging/linux/net.mercen.migu.desktop "$package/net.mercen.migu.desktop"
install -m 644 packaging/linux/70-migu-mouse.rules "$package/70-migu-mouse.rules"
install -m 644 assets/icons/icon-256.png "$package/net.mercen.migu-256.png"
install -m 644 assets/icons/icon-512.png "$package/net.mercen.migu-512.png"
install -m 755 packaging/linux/install.sh "$package/install.sh"
install -m 755 packaging/linux/install-gnome.sh "$package/install-gnome.sh"
mkdir "$package/migu@mercen.net"
install -m 644 gnome/migu@mercen.net/metadata.json gnome/migu@mercen.net/extension.js \
  "$package/migu@mercen.net/"

# Stage under the temporary directory so a previous dist/ tree cannot become
# part of a fresh archive.
tar -C "$work" -czf "$work/$name.tar.gz" "$name"
mv -f "$work/$name.tar.gz" "dist/$name.tar.gz"
tar -tzf "dist/$name.tar.gz" >/dev/null
