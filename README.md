<p align="center">
  <img src="assets/icon.svg" width="76" height="76" alt="Loadglass porthole mark">
</p>

<h1 align="center">Loadglass</h1>

<p align="center">
  See what your coding agents actually load. Every <b>skill</b>, <b>MCP server</b>
  and <b>plugin</b> across Claude Code, Codex, Cursor, OpenCode, GitHub Copilot,
  VS Code and more, in one place: who installed it, which agents read it, what
  it costs in context, and exactly where to turn it off.
</p>

![The Loadglass desktop app: skills grouped by owner, with grill-me selected and its two drifted copies shown in the inspector](docs/images/readme/desktop.png)

Loadglass answers the questions that matter:

- Which skills did **I** install, and which come with a plugin, a client, or my distro?
- Which ones are active, turned off for one agent, or just stale cache that nothing loads?
- Can I turn this off, and exactly where?
- Is the same skill copied (or drifted) across several clients, and which copy should stay?

Everything is read-only and local: the scanner reads configuration, plugin
manifests, lockfiles, and `SKILL.md` metadata, never executes plugin or MCP
code, never contacts MCP endpoints, and redacts secret values.

## One quiet inspector, one actions menu

Every surface shows the same simple detail view: the name, `Skill · Global`
and its state, the description, then a row of **agent logos** for the agents
that read it. A logo is faded when the item is **off for that agent**; click
it to turn it on or off there, or use the dashed `+` to add it to another
agent. Below that, only the facts that have a value: Source, Updated, Context
cost, Copies, and Location.

Actions live in one **`⋯` menu** at the inspector's top right (also `.`, or
right-click a row): update, add to agent, turn on or off for an agent,
**keep one copy** when a skill exists in several places, open or copy the
path, and remove.

![Right-clicking a grill-me row in the desktop app opens the actions menu at the pointer](docs/images/readme/desktop-menu.png)

**Remove asks where.** When several agents read the same folder, the sheet
says so and offers to turn it off for just one agent instead. Nothing changes
until you confirm the plan.

![The remove sheet for grill-me: the agents that share the folder, the backup it makes, and "Only turn it off for Claude Code instead"](docs/images/readme/desktop-remove.png)

The Omarchy plugin panel shows the same view in the shell's theme:

![The Omarchy plugin panel with grill-me selected: agent logos, Source, Updated, Context, Copies and Location](docs/images/readme/plugin.png)

## Try it on a demo machine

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

![The terminal UI in foot, with real agent logos in each row and grill-me's readers, source and copies in the inspector](docs/images/readme/tui.png)

*The terminal UI (`sh tools/demo.sh tui`) in foot. Agent logos are real images
in Sixel and Kitty-graphics terminals (foot, Ghostty, Kitty, WezTerm), Nerd
Font marks on Omarchy, and two-letter badges elsewhere; an agent that has the
item off shows its logo faded.*

## Surfaces

| Surface | Where | Status |
| --- | --- | --- |
| CLI (`loadglass`) | Linux, macOS | Source of truth: `ls`, `show`, `doctor`, `diff`, `scan`, `query`, `manage` |
| Omarchy plugin | [apps/omarchy](apps/omarchy) | Bar widget + app window for Omarchy 4.5+ |
| Terminal UI (`loadglass-tui`) | [crates/skills-mcp-tui](crates/skills-mcp-tui) | Ratatui browser on the same snapshot |
| macOS app | [apps/macos](apps/macos) | SwiftUI app on the shared CLI (parked) |
| Desktop app | [apps/desktop](apps/desktop) | GPUI app: macOS download on [Releases](https://github.com/miguelcorderocollar/loadglass/releases/latest), Linux from source; Windows planned ([#68](https://github.com/miguelcorderocollar/loadglass/issues/68)) |
| Raycast | [apps/raycast](apps/raycast) | Parked, not started |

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
- **Remove from where you mean.** `manage skills remove NAME --from CLIENT`
  removes one agent's copy; when agents share a folder, the apps offer
  turning it off for one agent instead.
- **Same actions everywhere.** The desktop app and the Omarchy plugin
  (`+ Add` and the `⋯` menu) and the TUI (`.` for the actions menu, or `a`,
  `M`, `L`, `U`, `T`, `u`, `D`, `K`, `A`) offer install, add MCP server, add
  to another agent, turn on or off per agent, keep one copy, update, remove,
  check, and update all. Each opens the CLI's dry-run plan and runs only
  after you confirm.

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
- Parked macOS app: macOS 14 or later and the Swift 6 toolchain

## Build and test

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

The Omarchy plugin lives in [apps/omarchy](apps/omarchy) and is
validated with `omarchy plugin validate` plus `qmllint` on an Omarchy host.

The parked macOS SwiftUI app builds separately; see
[apps/macos/README.md](apps/macos/README.md).

## Project documentation

Detailed product, architecture, UX, and security notes live in [docs](docs/README.md).

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md) for issue-title prefixes, issue-writing
best practices, shared-CLI boundaries, and privacy/security expectations. Avoid
committing credentials, local configuration, or generated build output.

## License

Licensed under the [Apache License 2.0](LICENSE).
