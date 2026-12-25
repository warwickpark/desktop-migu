#!/bin/sh
# Install the GNOME Shell extension from the source tree for the current user.
set -eu
cd "$(dirname "$0")/.."
exec ./packaging/linux/install-gnome.sh
