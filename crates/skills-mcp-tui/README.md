# Skills & MCP Visualizer TUI

The TUI is a cross-platform Ratatui frontend for the sanitized v3 snapshot.
It invokes `skills-mcp-visualizer` once per refresh, consumes JSON plus JSONL
progress, and keeps filtering/rendering logic local to the terminal process.

## Run

```sh
cargo run -p skills-mcp-visualizer-tui -- --cli skills-mcp-visualizer
```

Install a release build into Cargo's user bin directory with:

```sh
cargo install --path crates/skills-mcp-tui --locked
skills-mcp-visualizer-tui --cli skills-mcp-visualizer
```

Use a saved snapshot without scanning:

```sh
cargo run -p skills-mcp-visualizer-tui -- \
  --cli "$HOME/.local/bin/skills-mcp-visualizer" \
  --input snapshot.json
```

## Launch focused on a record

The Omarchy plugin (or any launcher) can open the TUI on a specific view:

```sh
skills-mcp-visualizer-tui --kind mcp --owner plugin --search github --select github
```

| Flag | Values | Default |
| --- | --- | --- |
| `--kind` | `skill`, `mcp`, `plugin` | `skill` |
| `--owner` | `mine` (Yours), `plugin`, `harness` (Built-in), `distro`, `unknown` (Other), `inactive`, `all`; tab labels such as `Yours` or `Built-in` are accepted too | `mine` |
| `--search` | Any text; applied as the initial search | empty |
| `--select` | A record id (any location id of a grouped skill) or a name | none |

`--select` is applied once, after the first snapshot loads. If the requested
owner tab or search hides the record, the TUI switches to the record's own owner
tab and clears the search; if nothing matches, the status line says so.

## Owner groups and inspector

The Skills, MCP, Plugins, and All pages have owner tabs with counts, in the same
order and with the same labels as the plugin and `skills-mcp-visualizer ls`:
Yours, Plugins, Built-in, Distro, Other, Inactive, All. The TUI opens on
Skills + Yours. `o`/`i` cycle the owner forward, `I` backward, and `f` cycles
Skills → MCP → Plugins. Rows show the state (`● active`, `○ disabled`,
`◌ inactive`) and the owner. The All tab is sectioned by owner; the Plugins,
Built-in, and Inactive tabs are sectioned by plugin name and client. Identical
skill copies are grouped into one record and every location is listed.

The inspector matches the plugin's: state, description, OWNERSHIP (Installed
by, Can disable, Can remove, the exact `How` instruction, Controlled in),
CONNECTION for MCP servers (transport, endpoint, env key names, and a warning
when a literal secret is present; the value is never shown), CLIENTS, and
LOCATIONS with symlinks marked `link`. Paths under your home are shown with `~`.
See [docs/vocabulary.md](../../docs/vocabulary.md) for the shared terms.

## Scans and partial snapshots

Every scan shows an animated spinner plus the current step reported by the
CLI. A partial scan (exit 3) is newer evidence, so the TUI shows that partial
snapshot with a `PARTIAL` notice and its diagnostic count (page `0`) instead of
falling back to an older complete snapshot. Cancelled, timed-out, and failed
scans keep the previous snapshot and say so.

## Pages and keys

The browser is split into Overview, All, Skills, MCP, Plugins, Marketplaces,
Sources, Clients, Workspaces, and Diagnostics pages. Number keys `1`–`0`
select pages; the tab bar wraps at narrow terminal widths so every page stays
discoverable. `Tab`/`Shift-Tab` and `h/l` move between pages. `↑/↓` or `j/k`
navigate rows, `Home`/`End` jump to the bounds, `/` searches, `o`/`i`/`I`
cycle owner tabs, `f` cycles kinds, and `c`, `s`, `O`, `v`, and `t` cycle
client, scope, origin, status, and transport facets.
`C` clears the search, `x` clears facets, `Enter`/`R` refresh, and `Q`/`Ctrl-C`
quits. `Esc` cancels an active scan; cancellation and CLI timeouts are shown as
distinct states while retaining the previous snapshot. Active facets are
shown as explicit chips, and the selected-item inspector labels its content as
read-only evidence with redacted values. Rows use stable two-letter client
monograms (for example `[CX]` for Codex and `[CP]` for Copilot) plus
brand colors; this gives the same quick client distinction without relying on
terminal-specific inline image protocols. The status line stays focused on
scan state; counts live in the page/list and overview contexts where they help
navigation instead of repeating the same total at the top. When the selected
record has a source path, `y` copies it through a platform clipboard helper and
`e` opens it through the host file handler; both actions pass the path as an
argv/stdin value and remain unavailable for pathless coverage rows. The TUI is
read-only and never
executes discovered MCP commands or contacts endpoints.

The default CLI name is resolved through `PATH`; pass `--cli` for a nonstandard
install such as `$HOME/.local/bin/skills-mcp-visualizer`. Ratatui 0.29 is used
because it supports the repository's Rust 1.85 minimum, and the lockfile pins
its transitive proc-macro dependencies to Rust-1.85-compatible releases. The
TUI does not require a graphical desktop, Omarchy, or the macOS app.

## Framework decision

The TUI uses Ratatui because the scanner/core are Rust already: the UI shares
the workspace's minimum Rust 1.85 toolchain, ships as one native binary, and
keeps discovery and redaction in the shared crates. Ratatui renders through
`crossterm`, so the same input and resize path works on Linux terminals, macOS
Terminal/iTerm2, SSH, and tmux without a JavaScript runtime. OpenTUI remains a
reasonable alternative for a future TypeScript surface, but would add a
second language/runtime, packaging path, and contract adapter for this product.

Accessibility is handled through plain text labels, semantic status words, and
keyboard-first navigation rather than color-only cues; terminal screen-reader
behavior still depends on the user's terminal emulator.
