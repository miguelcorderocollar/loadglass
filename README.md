# Loadglass

**See what your agents actually load.**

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

![The Omarchy panel listing skills grouped by who installed them](docs/images/omarchy-skills.png)

*The Omarchy panel on the synthetic demo machine: skills grouped into yours,
from plugins, and built into clients, with drifted copies, disabled items, and
the always-loaded context cost in the footer.*

## Try it in 10 seconds

No install and no risk to your own setup: `tools/demo.sh` builds a synthetic
home directory and project, stocked with real, popular skills, MCP servers, and
plugins ([sources](docs/demo-data.md)) and fake secrets (to show redaction), and
runs the CLI or TUI against it.

```sh
cargo build --release
export PATH="$PWD/target/release:$PATH"
sh tools/demo.sh ls                    # everything, grouped by who installed it
sh tools/demo.sh ls skills --for claude  # what Claude Code actually loads here
sh tools/demo.sh doctor                # secrets in configs, drifted copies, stale caches
sh tools/demo.sh tui                   # browse it in the terminal UI
```

```text
$ sh tools/demo.sh ls skills --for claude
What claude loads in workspace acme-web

Loaded (12)
  ● brainstorming                    via plugin superpowers
  ● emil-design-eng                  from the shared ~/.agents root
  ● find-skills                      from the shared ~/.agents root
  ● frontend-design
  ● grill-me
  ● pdf                              workspace overrides global
  ● supabase-postgres-best-practices from the shared ~/.agents root
  ● systematic-debugging             via plugin superpowers
  ● tdd                              from the shared ~/.agents root
  ● vercel-react-best-practices      from the shared ~/.agents root
  ● web-design-guidelines            from the shared ~/.agents root
  ● writing-plans                    via plugin superpowers

Disabled (3)
  ○ interrogate                      disabled: plugin pstack is turned off
  ○ poteto-mode                      disabled: plugin pstack is turned off
  ○ webapp-testing                   disabled in ~/.claude/settings.json

Shadowed by another copy (2)
  ◌ grill-me                         shadowed by the global copy at ~/.claude/skills/grill-me/SKILL.md
  ◌ pdf                              shadowed by the workspace copy at acme-web/.claude/skills/pdf/SKILL.md

Always-on context for claude: ~299 tokens across 12 skills (estimate)
```

![The terminal UI showing a plugin and the skills it contains](docs/images/tui-plugins.png)

*The terminal UI (`sh tools/demo.sh tui`) in the Omarchy theme: a plugin, the
skills it contains, and the one setting that turns them all off.*

## Surfaces

| Surface | Where | Status |
| --- | --- | --- |
| CLI (`loadglass`) | Linux, macOS | Source of truth: `ls`, `show`, `doctor`, `diff`, `scan`, `query`, `manage` |
| Omarchy plugin | [apps/omarchy](apps/omarchy) | Floating window + bar widget for Omarchy |
| Terminal UI (`loadglass-tui`) | [crates/skills-mcp-tui](crates/skills-mcp-tui) | Ratatui browser on the same snapshot |
| macOS app | [apps/macos](apps/macos) | SwiftUI app on the shared CLI (parked) |
| Desktop app | [#68](https://github.com/miguelcorderocollar/loadglass/issues/68) | Planned: one GPUI app for macOS, Windows, and Linux |
| Raycast | [apps/raycast](apps/raycast) | Parked |

## How it works

```text
 client configs, plugin caches,           inventory-core (Rust)
 lockfiles, SKILL.md files       ──▶  discovery → parse → ownership/control
 (read-only, bounded)                  → effective view → redaction
                                                   │
                                     snapshot v3 (JSON schema, versioned)
                                                   │
              ┌──────────────────────┬─────────────┴──────────┬──────────────┐
              ▼                      ▼                        ▼              ▼
     CLI: ls / show / doctor   Omarchy plugin (QML)   TUI (ratatui)   macOS app
          diff / manage
```

- **One contract.** Every surface renders the same versioned snapshot
  ([schema](schemas/inventory-snapshot-v3.schema.json)); no surface parses
  client configs itself.
- **Ownership first.** Each item says who put it there (you, the skills CLI,
  a plugin, a client, or the distro), whether it is active, and the exact
  setting that disables it.
- **Tested per client.** Golden fixtures in `fixtures/golden/` pin the snapshot
  for 23 clients, including Claude Code and Claude Desktop, Codex, Cursor,
  OpenCode, Gemini CLI, Copilot, VS Code, Windsurf, Zed, Cline, Roo Code,
  Kilo Code, Qwen Code, Amp, Crush, and Kiro.

## Managing skills and MCP servers (opt-in)

Installing and updating is already solved by
[`npx skills`](https://github.com/vercel-labs/skills) and
[`npx add-mcp`](https://github.com/neon-solutions/add-mcp), so `manage`
delegates to them instead of reimplementing them
([ADR-018](docs/decisions.md#adr-018-opt-in-management-is-delegated-dry-run-first)):

![A skills-CLI skill in the panel with Update and Remove actions](docs/images/omarchy-manage.png)

- **Dry run by default.** `manage` prints the exact command, the network it
  needs, and what it changes. Nothing runs without `--yes`.
- **No shell.** Commands run as an argv list with telemetry off, in their own
  process group, with a timeout and step-by-step progress.
- **Ownership guard.** `update NAME` and `remove NAME` refuse skills the skills
  CLI did not install.
- **Verified result.** After a run the CLI rescans and prints a diff of what
  actually changed.
- **Native and reversible.** `manage link SKILL --to CLIENT` symlinks an
  existing skill into another client and prints the undo command;
  `manage unlink SKILL --from CLIENT` removes only such a symlink.
- **Same actions everywhere.** The Omarchy plugin (`+ Add`, the inspector's
  Manage row) and the TUI (`a`, `M`, `L`, `U`, `u`, `D`, `K`, `A`) offer
  install, add MCP server, link to another installed client, unlink, update,
  remove, check, and update all. Each opens the CLI's dry-run plan and runs
  only after you answer `y`.

## Install (Linux / Omarchy)

Download the installer and read it before you run it:

```sh
curl -fsSL https://raw.githubusercontent.com/miguelcorderocollar/loadglass/main/install.sh -o install.sh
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
cargo run -p loadglass-cli -- ls
cargo run -p loadglass-cli -- show <skill-name>
cargo run -p loadglass-cli -- doctor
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
cargo run -p loadglass-cli -- scan --format summary
```

For a saved, machine-readable snapshot and focused lookups:

```sh
loadglass scan --progress off --output snapshot.json
loadglass query --input snapshot.json --kind mcps --transport http --format table
```

See [docs/cli.md](docs/cli.md) for cross-platform paths, output contracts,
redaction guarantees, progress, cancellation, and release guidance.

The initial terminal surface is available as a separate binary:

```sh
cargo run -p loadglass-tui -- --cli loadglass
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
