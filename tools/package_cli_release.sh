#!/usr/bin/env sh
set -eu

# Build one host/target archive. Signing/notarization remains a platform
# release-job concern; this helper only stages under dist/.
repo_root=$(CDPATH='' cd -- "$(dirname -- "$0")/.." && pwd)
version=${1:-0.1.0}
target=${2:-}
if [ -z "$target" ]; then
    target=$(rustc -vV | awk '/^host: / {print $2}')
fi
dist_dir="$repo_root/dist"
staging="$dist_dir/loadglass-$version-$target"
archive="$dist_dir/loadglass-$version-$target.tar.gz"

cd "$repo_root"
mkdir -p "$dist_dir"
rm -rf "$staging" "$archive" "$archive.sha256"
cargo build --release -p loadglass-cli -p loadglass-tui --target "$target"
mkdir -p "$staging"
for bin in loadglass loadglass-tui; do
    cp "target/$target/release/$bin" "$staging/$bin"
    chmod +x "$staging/$bin"
done
# Pre-rename command names, kept for one release (ADR-020).
ln -s loadglass "$staging/skills-mcp-visualizer"
ln -s loadglass-tui "$staging/skills-mcp-visualizer-tui"
cat > "$staging/README.txt" <<README
loadglass $version ($target)

Loadglass: see what your agents actually load. skills-mcp-visualizer and
skills-mcp-visualizer-tui are links to the same binaries under their names
from before the rename; they will be dropped in a later release.

These binaries (CLI and terminal UI) perform a local, read-only inventory. They do not execute MCP
commands or contact MCP endpoints. Verify the published checksum before use.
README
(cd "$dist_dir" && tar -czf "$(basename "$archive")" "$(basename "$staging")")
# Record the bare file name so `sha256sum -c` works next to the download.
(
    cd "$dist_dir"
    if command -v shasum >/dev/null 2>&1; then
        shasum -a 256 "$(basename "$archive")" > "$(basename "$archive").sha256"
    else
        sha256sum "$(basename "$archive")" > "$(basename "$archive").sha256"
    fi
)
rm -rf "$staging"
printf 'Created %s\n' "$archive"
printf 'Created %s\n' "$archive.sha256"
