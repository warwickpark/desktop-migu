#!/bin/sh
# Pack the GNOME Shell extension into dist/ for "gnome-extensions install".
set -eu
cd "$(dirname "$0")/.."
uuid=migu@mercen.net
# The install script downloads this commit, so it has to be complete and public.
if [ -n "$(git status --porcelain)" ]; then
  echo "Commit your changes first." >&2
  exit 1
fi
if [ -z "$(git branch -r --contains HEAD)" ]; then
  echo "Push this commit first." >&2
  exit 1
fi
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
cp "gnome/$uuid/metadata.json" "gnome/$uuid/extension.js" "$work/"
cp assets/icons/icon.png "$work/icon.png"
sh tools/gnome-setup.sh > "$work/install.sh"
mkdir -p dist
gnome-extensions pack --force --extra-source=icon.png --extra-source=install.sh \
  --out-dir=dist "$work"
echo "Packed dist/$uuid.shell-extension.zip"
