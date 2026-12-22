#!/bin/sh
# Print the extension's install script for the current commit, so that the app
# it builds always matches the extension.
set -eu
cd "$(dirname "$0")/.."
sed "s/^revision=.*/revision=$(git rev-parse HEAD)/" gnome/install.sh
