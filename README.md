# Skills MCP Visualizer

See every AI-agent **skill**, **MCP server**, and **plugin** on your machine in
one place — across Claude Code, Codex, Cursor, OpenCode, GitHub Copilot, VS Code,
and more — and answer the questions that matter:

- Which skills did **I** install, and which come with a plugin, a client, or my distro?
- Which ones are active, disabled, or just stale cache that nothing loads?
- Can I turn this off, and exactly where?
- Is the same skill copied (or drifted) across several clients?

Everything is read-only and local: the scanner reads configuration, plugin
manifests, lockfiles, and `SKILL.md` metadata, never executes plugin or MCP
code, never contacts MCP endpoints, and redacts secret values.

## Surfaces

| Surface | Where | Status |
| --- | --- | --- |
| CLI (`skills-mcp-visualizer`) | Linux, macOS | Source of truth: `ls`, `show`, `doctor`, `scan`, `query` |
| Omarchy plugin | [apps/omarchy](apps/omarchy) | Bar widget + panel for Omarchy Quattro |
| Terminal UI | `crates/skills-mcp-tui` | Ratatui browser on top of the CLI |
| macOS app | [apps/macos](apps/macos) | Native SwiftUI app on the shared CLI |
| Raycast | [apps/raycast](apps/raycast) | Parked |

Installing and updating skills is already solved by
[`npx skills`](https://github.com/vercel-labs/skills) and
[`npx add-mcp`](https://github.com/neon-solutions/add-mcp); this project
focuses on seeing and understanding what is installed. See the roadmap in
[docs/06-roadmap.md](docs/06-roadmap.md).

## Install (Linux / Omarchy)

Download the installer and read it before you run it:

```sh
curl -fsSL https://raw.githubusercontent.com/miguelcorderocollar/skills-mcp-visualizer/main/install.sh -o install.sh
less install.sh
sh install.sh
```

This installs the CLI to `~/.local/bin`, checks the release checksums, and
installs and enables the Omarchy plugin when `omarchy` is present. From a
checkout, run `sh install.sh --from-source`. To remove both, run
`sh install.sh --uninstall`. If the panel cannot find the CLI, add
`~/.local/bin` to `PATH` or set the plugin's `cliPath` setting. See
[docs/install.md](docs/install.md) for every flag and more troubleshooting.

## Quick start (CLI)

```sh
cargo run -p skills-mcp-visualizer-cli -- ls
cargo run -p skills-mcp-visualizer-cli -- show <skill-name>
cargo run -p skills-mcp-visualizer-cli -- doctor
```

## Requirements

- CLI and TUI: Rust 1.85+ (Linux or macOS)
- macOS app: macOS 14 or later and the Swift 6 toolchain

## Build and test

```sh
swift build --package-path apps/macos
swift test --package-path apps/macos
```

The shared read-only inventory CLI is built independently of the macOS app:

```sh
cargo test --workspace
cargo run -p skills-mcp-visualizer-cli -- scan --format summary
```

For a saved, machine-readable snapshot and focused lookups:

```sh
skills-mcp-visualizer scan --progress off --output snapshot.json
skills-mcp-visualizer query --input snapshot.json --kind mcps --transport http --format table
```

See [docs/cli.md](docs/cli.md) for cross-platform paths, output contracts,
redaction guarantees, progress, cancellation, and release guidance.

The initial terminal surface is available as a separate binary:

```sh
cargo run -p skills-mcp-visualizer-tui -- --cli skills-mcp-visualizer
```

The Omarchy Quattro surface lives in [apps/omarchy](apps/omarchy) and is
validated with `omarchy plugin validate` plus `qmllint` on an Omarchy host.

To launch the debug build:

```sh
./script/build_and_run.sh
```

To package a universal beta download for macOS 14 or later:

```sh
./script/package_release.sh 0.1.0-beta.1
```

## Project documentation

Detailed product, architecture, UX, and security notes live in [docs](docs/README.md).

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md) for issue-title prefixes, issue-writing
best practices, shared-CLI boundaries, and privacy/security expectations. Avoid
committing credentials, local configuration, or generated build output.

## License

Licensed under the [Apache License 2.0](LICENSE).
