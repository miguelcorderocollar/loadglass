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

## Layout

The screen follows the Omarchy plugin. There is no box drawing: with an
Omarchy theme the header and footer sit on a darker strip, the list on the
theme background, and the inspector on a lighter pane (see Themes below).

- **Title line**: `✦ Skills & MCP`, and on the right either a spinner plus
  the CLI's current step while scanning, or `Scanned HH:MM · N shown · ~T
  tokens always loaded` (plus `some sources had issues` for a partial scan).
- **Kind tabs**: Skills / MCP / Plugins / Catalogs / Issues with counts
  (`←→`, `Tab`, or `1`–`5`).
- **Owner tabs** on owned kinds: Yours / Plugins / Built-in / Distro / Other /
  Inactive / All with counts; empty groups are hidden except Yours and All
  (`o`/`i` forward, `I` back). The TUI opens on Skills + Yours.
- **Search and facets**: `/ query`, active facets as chips (`x` clears), and
  the latest message.
- **List**: one line per record. A state mark (`●` active, `○` disabled, `◌`
  inactive or not loaded), the name, then right-aligned badges and client
  monograms (`CL`, `CX`, `CP`…; at most three plus `+N`). Badges appear only
  when something is notable: `disabled`, `inactive`, `shadowed`, `not
  loaded`, `secret`, `N copies ≠` (same-named copies whose content differs;
  those rows also show the folder each copy lives in), `×N` (several paths to
  one file). Client marks are small chips in a stable colour per client
  (Claude orange, the rest from the theme). The selected row is a
  full-width `selection`-coloured bar with an accent `▌` on its left edge and
  normal text; wide terminals add a dim summary under it. The list title counts what is shown and what is
  actually active, or loaded by the chosen client.
- **Inspector**: the name with a state pill, then OWNERSHIP (Installed by,
  State, Can disable, Can remove, Controlled in, `Manage: u update · D
  remove` for skills the skills CLI installed, and the How instruction in a
  subtle card), CONNECTION for MCP servers (transport, endpoint, env
  key names, literal-secret warning; values are never shown), CLIENTS, and
  LOCATION(S). CLIENTS adds, when they apply: `For <client>` (the effective
  view below), `Context` (`~N tokens always loaded · ~M when used`),
  `Source` and `Lockfile` from the skills lockfile, and `Copies` with drift.
  Paths use `~` for the scanned home, `<project>/…` for scanned workspaces,
  and shorten long hash folders in plugin caches to `3f9a1c…e2d0`.
- **Footer**: six to eight hints for the current context. `?` opens the full
  keymap.

Empty lists explain themselves: scanning (with spinner and step), a failed
scan (with the error and what to do), a search with no match (`Found
elsewhere: 2 skills.` when it matches another kind or owner group), or an
empty owner group.

### Effective view

Choosing a client with `c` shows what that client actually loads, using the
same rules as `skills-mcp-visualizer ls --for <client>`: workspace beats
global, the client's own folder beats the shared `~/.agents` root, disabled
and stale copies never load, and the rest are shadowed by the winner. Rows
are badged `shadowed` / `not loaded` / `disabled`, the inspector says
`For Claude Code  Loaded · from the shared ~/.agents root` (or `Shadowed by
…`, `Disabled: …`), and the list title counts what is loaded. The resolver
lives in `src/effective.rs`; the CLI keeps its copy private to its binary, so
the TUI test mirrors the CLI test case for case.

### Plugins and their contents

Plugins are containers (ADR-019); the kind tabs stay primary. A plugin row
summarizes what it brings like the CLI's `ls plugins`: `7 skills · 1 MCP
server · LSP servers · commands` (zero counts are left out), then its
marketplace and description. Its inspector adds CONTENTS: that summary and
each skill and MCP server it contains with its state. A skill or MCP server
that came with a plugin shows `Part of  <plugin>` in OWNERSHIP, and `p` jumps
to that plugin (switching to the Plugins tab and the plugin's owner group;
the footer offers `p plugin` only then). Relationships come only from
`control.pluginId`, never from matching names.

### Narrow terminals

Below 100 columns the inspector collapses: `Enter` opens it full screen
(`↑↓` scroll, `Enter`/`Esc` back). 80x24 stays usable.

### Themes

On Omarchy the TUI reads the current theme's
`$XDG_STATE_HOME/omarchy/current/theme/colors.toml` (default
`~/.local/state/omarchy/current/theme/colors.toml`), the same palette the
plugin uses, and renders in truecolor: `background` for the list,
`dark_background` for the header and footer strips, `lighter_background` for
the inspector, `selection` for the selected row and overlays, `accent`,
`muted`, `foreground`, and `red` / `yellow` / `orange` for errors, warnings,
and Claude. The file is read once at start, must be under 64 KiB, and
invalid colour values fall back to related keys.

Without that file, or with `--theme ansi` (also `SMV_TUI_THEME=ansi`), the TUI
uses only the terminal's ANSI slots (accent cyan, warnings yellow, errors
red, muted dark gray) and paints no backgrounds, so it follows the terminal
theme; panes are separated by thin rules instead. `NO_COLOR` always wins and
leaves only bold, dim, and reverse.

### Update or remove skills

For skills the [skills CLI](https://github.com/vercel-labs/skills) installed
(`control.installer == "skills"`), `u` updates and `D` removes, like the
plugin's inspector buttons. The TUI leaves the alternate screen and runs
`skills-mcp-visualizer manage skills update|remove NAME` (plus `--global`
when the lockfile scope is global) as a dry run, asks `Run it now? [y/N]`,
reruns with `--yes` only on `y`, waits for Enter, then restores the screen,
rescans, and shows the outcome in the status line. Names must match
`^[A-Za-z0-9._-]{1,100}$` (falling back to the skill's folder name) and are
passed as argv, never through a shell.

### Other views

`g` opens a menu of secondary views: `o` Overview, `a` All records, `s`
Sources, `c` Clients, `w` Workspaces (`k` back to Skills).

## Scans and partial snapshots

Every scan shows an animated spinner plus the current step reported by the
CLI. A partial scan (exit 3) is newer evidence, so the TUI shows that partial
snapshot with a notice and its issue count instead of falling back to an
older complete snapshot. Cancelled, timed-out, and failed scans keep the
previous snapshot and say so.

## Keys

| Key | Action |
| --- | --- |
| `↑↓` `j` `k`, `PgUp` `PgDn`, `Home` `End`/`G` | Move |
| `←→` `h` `l` `Tab`, `1`–`5` | Switch kind |
| `o` `i` / `I`, `f` | Next / previous owner group; cycle Skills → MCP → Plugins |
| `Enter` | Inspector (narrow terminals) |
| `p` | Jump from a skill or MCP server to its plugin |
| `/`, `C`, `Esc` | Search; clear search; Esc closes an overlay, cancels a scan, or clears the search |
| `c` `s` `O` `v` `t`, `x` | Client, scope, origin, status, transport facets; clear facets |
| `y`, `e` | Copy / open the selected source path (argv/stdin only) |
| `u`, `D` | Update / remove a skill the skills CLI installed; `D` also removes an MCP server you added (dry run, then asks) |
| `L`, `U` | Link the skill into another installed client; unlink a skill you linked |
| `a`, `M` | Install skills from a source; add an MCP server (form with client checkboxes) |
| `K`, `A` | Check skills for updates; update all global skills |
| `r` | Rescan |
| `g`, `?`, `q` | Other views, help, quit |

Apart from the confirmed manage actions, the TUI is read-only; it never
executes discovered MCP commands or contacts endpoints. The default CLI name is resolved through `PATH`; pass `--cli` for
a nonstandard install such as `$HOME/.local/bin/skills-mcp-visualizer`.
Ratatui 0.29 is used because it supports the repository's Rust 1.85 minimum.
The TUI does not require a graphical desktop, Omarchy, or the macOS app.

## Tests

`cargo test -p skills-mcp-visualizer-tui` renders the list, inspector, help
overlay, empty search, and scanning states into a `TestBackend` at 160x45 and
80x24 and compares them with `snapshots/*.txt`. After an intended change,
rerun with `UPDATE_SNAPSHOTS=1` and review the diff.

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
