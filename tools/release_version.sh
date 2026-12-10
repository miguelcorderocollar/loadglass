#!/usr/bin/env sh
# Prints the version a release build should use: the pushed tag without its
# "v" ($VERSION from the release workflow), or else the plugin manifest's
# version, so dry runs package exactly what the next tag would.
set -eu
if [ -n "${VERSION:-}" ]; then
    printf '%s\n' "${VERSION#v}"
    exit 0
fi
repo_root=$(CDPATH='' cd -- "$(dirname -- "$0")/.." && pwd)
sed -n 's/.*"version"[[:space:]]*:[[:space:]]*"\([^"]*\)".*/\1/p' "$repo_root/apps/omarchy/manifest.json" | head -n 1
