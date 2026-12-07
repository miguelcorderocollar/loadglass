#!/usr/bin/env sh
set -eu

# Portable smoke test for Linux and macOS developer machines. It uses only
# Cargo, the checked-in synthetic fixtures, and Python's standard library.
repo_root=$(CDPATH='' cd -- "$(dirname -- "$0")/.." && pwd)
cd "$repo_root"

cargo test --workspace
cargo build -p skills-mcp-visualizer-cli

tmp_dir=$(mktemp -d 2>/dev/null || mktemp -d -t skills-mcp-visualizer)
trap 'rm -rf "$tmp_dir"' EXIT INT TERM
fixture_home="$repo_root/fixtures/inventory/fake-home"
fixture_workspace="$repo_root/fixtures/inventory/fake-workspace"
export XDG_CONFIG_HOME="$fixture_home/.config"

target/debug/skills-mcp-visualizer scan \
  --home "$fixture_home" \
  --workspace "$fixture_workspace" \
  --progress off \
  --output "$tmp_dir/snapshot.json"

# Prove the binary does not need Node, Bun, Swift, or any client CLI at
# runtime. The workspace and home paths are explicit so this remains portable.
env -i \
  HOME="$fixture_home" \
  XDG_CONFIG_HOME="$fixture_home/.config" \
  PATH="/usr/bin:/bin" \
  "$repo_root/target/debug/skills-mcp-visualizer" scan \
    --home "$fixture_home" \
    --workspace "$fixture_workspace" \
    --progress off \
    --output "$tmp_dir/clean-path-snapshot.json"

target/debug/skills-mcp-visualizer query \
  --input "$tmp_dir/snapshot.json" \
  --kind mcps \
  --transport http \
  --progress off \
  --output "$tmp_dir/http-mcps.json"

python3 - "$tmp_dir/snapshot.json" <<'PY'
import json
import pathlib
import sys

path = pathlib.Path(sys.argv[1])
data = json.loads(path.read_text())
expectations = json.loads(pathlib.Path("fixtures/inventory/golden-expectations.json").read_text())
assert data["schemaVersion"] == 3
assert data["producer"]["name"] == "skills-mcp"
assert expectations["schemaVersion"] == data["schemaVersion"]
assert all(source["kind"] in {"skill", "mcp", "plugin", "marketplace"} for source in data["sources"])
assert all("sourcePrecedence" in source for source in data["sources"])
assert {skill["name"] for skill in data["skills"]} >= set(expectations["skills"])
assert any(mcp["name"] == "fixture" and mcp["transport"] == "stdio" for mcp in data["mcps"])
assert any(mcp["name"] == "fixture-http" and "[redacted]" in mcp["endpoint"] for mcp in data["mcps"])
for expected in expectations["mcp"]:
    matches = [mcp for mcp in data["mcps"] if mcp["name"] == expected["name"] and mcp["transport"] == expected["transport"]]
    assert matches, expected
    if expected.get("environmentKeys"):
        assert matches[0]["environmentKeys"] == expected["environmentKeys"]
    if expected.get("redactedEndpoint"):
        assert "[redacted]" in matches[0]["endpoint"]
assert {plugin["name"] for plugin in data["plugins"]} >= set(expectations["plugins"])
assert {marketplace["name"] for marketplace in data["marketplaces"]} >= set(expectations["marketplaces"])
encoded = path.read_text()
assert "not-a-secret" not in encoded
query = json.loads(pathlib.Path(sys.argv[1]).with_name("http-mcps.json").read_text())
assert query["skills"] == []
assert query["mcps"]
assert all(mcp["transport"] == "http" for mcp in query["mcps"])
print("CLI fixture smoke test passed")
PY
