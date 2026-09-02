# Inventory fixtures

Cross-platform fake homes and workspaces belong here. Fixtures should encode
only synthetic values, including secret canaries used to prove redaction.
Golden snapshots are consumed by the Rust core and decoded by the macOS app.

The `fake-home` and `fake-workspace` trees exercise XDG/OpenCode JSONC,
Codex TOML, workspace `.agents` skills, plugin/marketplace manifests, and
secret-shaped values. They contain no usable credentials and are safe to
commit or use as `skills-mcp scan --home ... --workspace ...` inputs.
