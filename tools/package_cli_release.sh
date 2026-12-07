#!/usr/bin/env sh
set -eu

# Build one host/target archive. Signing/notarization remains a platform
# release-job concern; this helper only stages under dist/.
repo_root=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
version=${1:-0.1.0}
target=${2:-}
if [ -z "$target" ]; then
    target=$(rustc -vV | awk '/^host: / {print $2}')
fi
dist_dir="$repo_root/dist"
staging="$dist_dir/.skills-mcp-visualizer-$version-$target"
archive="$dist_dir/skills-mcp-visualizer-$version-$target.tar.gz"

cd "$repo_root"
mkdir -p "$dist_dir"
rm -rf "$staging" "$archive" "$archive.sha256"
cargo build --release -p skills-mcp-visualizer-cli --target "$target"
mkdir -p "$staging"
cp "target/$target/release/skills-mcp-visualizer" "$staging/skills-mcp-visualizer"
chmod +x "$staging/skills-mcp-visualizer"
cat > "$staging/README.txt" <<README
skills-mcp-visualizer $version ($target)

This binary performs a local, read-only inventory. It does not execute MCP
commands or contact MCP endpoints. Verify the published checksum before use.
README
(cd "$dist_dir" && tar -czf "$(basename "$archive")" "$(basename "$staging")")
if command -v shasum >/dev/null 2>&1; then
    shasum -a 256 "$archive" > "$archive.sha256"
else
    sha256sum "$archive" > "$archive.sha256"
fi
rm -rf "$staging"
printf 'Created %s\n' "$archive"
printf 'Created %s\n' "$archive.sha256"
