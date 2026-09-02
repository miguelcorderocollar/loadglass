# Shared inventory CLI

The `skills-mcp` binary is the read-only integration boundary for every
surface in this repository. It is implemented in Rust so the same parser and
security rules can run on Linux (including Omarchy) and macOS without a
client-specific runtime, Node package manager, or shell command.

## Commands

```sh
cargo run -p skills-mcp-cli -- scan --format json --output snapshot.json
cargo run -p skills-mcp-cli -- scan --workspace ~/src/project --progress jsonl
skills-mcp sources --client codex,claude
skills-mcp sources --format table
skills-mcp schema > inventory-snapshot-v3.schema.json
```

`scan` writes the v3 `InventorySnapshot` contract. JSON goes to stdout unless
`--output` is supplied; file output is written to a sibling temporary file and
renamed atomically. `--format summary` is intended for a human-facing shell or
TUI status line. Progress and diagnostics are always on stderr, so stdout is
safe to pipe to another surface.

`sources` defaults to JSON and accepts `--format table` for quick path/status
diagnostics in a terminal.

Useful flags include `--home` for fixture/sandbox testing, repeated
`--workspace` for multi-root projects, `--client` to filter clients,
`--include-system`, `--no-global`, `--timeout 30s`, and bounded traversal flags
(`--max-file-bytes`, `--max-entries`, and `--max-depth`). `--progress jsonl`
provides a small machine-readable event stream; `--progress off` is quiet.

The process exits 0 for a complete snapshot, 3 when recoverable diagnostics
make the snapshot partial, and 4 when cancelled or timed out. A cancelled scan
never replaces an existing output file.

## Portability and trust

Home/config resolution uses `HOME`, `XDG_CONFIG_HOME`, and client-specific
overrides (`CODEX_HOME`, `CLAUDE_CONFIG_DIR`, `COPILOT_HOME`, `OPENCODE_CONFIG`,
and `COPILOT_SKILLS_DIRS`). macOS VS Code locations and Linux XDG locations are
both considered; absent paths are retained as `missing` source records so
frontends can explain what was checked.

The engine only reads metadata and bounded text. It never invokes discovered
commands, starts a client, opens an MCP endpoint, or stores secret-bearing
values. URLs lose credentials and query values, command arguments are
redacted when they look secret-bearing, and only environment/header/query key
names are exported.

The binary has no UI dependencies. The macOS app, Omarchy QML plugin, Raycast
extension, and future TUI should depend on the snapshot and progress contracts,
not on one another or on client parser code.

## Building release artifacts

`cargo build --release -p skills-mcp-cli` produces the host binary. Release
automation should cross-compile the supported triples, archive each binary,
publish SHA-256 checksums, and sign/notarize only in the platform-specific
release job. Rust's target support list is the source of truth for the matrix;
the CLI itself does not require elevated privileges or install files outside
the user's chosen destination.

For a local archive, `tools/package_cli_release.sh 0.1.0 <target-triple>`
creates a tarball and checksum under `dist/`. Developer ID signing and
notarization are intentionally not attempted by this helper; unsigned
artifacts must be labeled and verified in the platform release job.
