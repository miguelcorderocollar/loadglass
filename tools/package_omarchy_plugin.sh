#!/usr/bin/env sh
set -eu

# Stage the Omarchy plugin as a root-manifest archive. Validation and
# installation stay host-specific; this helper only creates the portable
# artifact and checksum.
repo_root=$(CDPATH='' cd -- "$(dirname -- "$0")/.." && pwd)
version=${1:-0.1.0}
dist_dir="$repo_root/dist"
archive="$dist_dir/skills-mcp-visualizer-omarchy-$version.tar.gz"

cd "$repo_root"
mkdir -p "$dist_dir"
rm -f "$archive" "$archive.sha256"

(
    cd "$repo_root/apps/omarchy"
    tar -czf "$archive" manifest.json Service.qml BarWidget.qml Panel.qml \
        InventoryModel.qml BrowseState.qml PathActions.qml \
        InventorySurface.qml InventoryHeader.qml InventoryList.qml ClientLogoStack.qml \
        InventoryDetail.qml \
        InventoryField.qml \
        README.md LICENSE assets/skills-mcp-visualizer.svg assets/omarchy.png \
        assets/clients/*.svg \
        assets/clients/README.md
)

# Record the bare file name so `sha256sum -c` works next to the download.
(
    cd "$dist_dir"
    if command -v shasum >/dev/null 2>&1; then
        shasum -a 256 "$(basename "$archive")" > "$(basename "$archive").sha256"
    else
        sha256sum "$(basename "$archive")" > "$(basename "$archive").sha256"
    fi
)

printf 'Created %s\n' "$archive"
printf 'Created %s\n' "$archive.sha256"
