# Inventory fixtures

Cross-platform fake homes and workspaces belong here. Fixtures should encode
only synthetic values, including secret canaries used to prove redaction.
Golden snapshots are consumed by the Rust core and decoded by the macOS app.

The `fake-home` and `fake-workspace` trees exercise XDG/OpenCode JSONC,
Codex TOML, shared `.agents` and `.cloud` skills, plugin/marketplace manifests,
and secret-shaped values. They contain no usable credentials and are safe to
commit or use as `skills-mcp-visualizer scan --home ... --workspace ...` inputs.

`golden-expectations.json` records the portable semantic assertions used by
`tools/check_cli.sh`; absolute paths, timestamps, and content fingerprints are
intentionally excluded so the same expectations hold on Linux and macOS.
