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

The browser is split into Overview, All, Skills, MCP, Plugins, Marketplaces,
Sources, Clients, Workspaces, and Diagnostics pages. All shows discovered
artifacts, while Sources keeps the folders and configuration files checked for
provenance. Number keys `1`–`0`
select pages; the tab bar wraps at narrow terminal widths so every page stays
discoverable. `Tab`/`Shift-Tab` and `h/l` move between pages. `↑/↓` or `j/k`
navigate rows, `Home`/`End` jump to the bounds, `/` searches, and `c`, `s`,
`o`, `v`, and `t` cycle client, scope, origin, status, and transport facets.
`C` clears the search, `x` clears facets, `Enter`/`R` refresh, and `Q`/`Ctrl-C`
quits. `Esc` cancels an active scan; cancellation and CLI timeouts are shown as
distinct states while retaining the last complete snapshot. Active facets are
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
