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
Sources, Clients, Workspaces, and Diagnostics pages. Number keys `1`–`0`
select pages; `Tab`/`Shift-Tab` and `h/l` move between pages. `↑/↓` or `j/k`
navigate rows, `Home`/`End` jump to the bounds, `/` searches, and `c`, `s`,
`o`, `v`, and `t` cycle client, scope, origin, status, and transport facets.
`C` clears the search, `x` clears facets, `Enter`/`R` refresh, and `Q`/`Ctrl-C`
quits. `Esc` cancels an active scan; cancellation and CLI timeouts are shown as
distinct states while retaining the last complete snapshot. The TUI is
read-only and never executes discovered MCP commands or contacts endpoints.

The default CLI name is resolved through `PATH`; pass `--cli` for a nonstandard
install such as `$HOME/.local/bin/skills-mcp-visualizer`. Ratatui 0.29 is used
because it supports the repository's Rust 1.85 minimum, and the lockfile pins
its transitive proc-macro dependencies to Rust-1.85-compatible releases. The
TUI does not require a graphical desktop, Omarchy, or the macOS app.
