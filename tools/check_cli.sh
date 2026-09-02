#!/usr/bin/env sh
set -eu

# Portable smoke test for Linux and macOS developer machines. It uses only
# Cargo, the checked-in synthetic fixtures, and Python's standard library.
repo_root=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
cd "$repo_root"

cargo test --workspace
cargo build -p skills-mcp-cli

tmp_dir=$(mktemp -d 2>/dev/null || mktemp -d -t skills-mcp)
trap 'rm -rf "$tmp_dir"' EXIT INT TERM
fixture_home="$repo_root/fixtures/inventory/fake-home"
fixture_workspace="$repo_root/fixtures/inventory/fake-workspace"
export XDG_CONFIG_HOME="$fixture_home/.config"

target/debug/skills-mcp scan \
  --home "$fixture_home" \
  --workspace "$fixture_workspace" \
  --progress off \
  --output "$tmp_dir/snapshot.json"

python3 - "$tmp_dir/snapshot.json" <<'PY'
import json
import pathlib
import sys

path = pathlib.Path(sys.argv[1])
data = json.loads(path.read_text())
assert data["schemaVersion"] == 3
assert any(skill["name"] == "Fixture Demo" for skill in data["skills"])
assert any(mcp["name"] == "fixture" and mcp["transport"] == "stdio" for mcp in data["mcps"])
assert any(mcp["name"] == "fixture-http" and "[redacted]" in mcp["endpoint"] for mcp in data["mcps"])
encoded = path.read_text()
assert "not-a-secret" not in encoded
print("CLI fixture smoke test passed")
PY
