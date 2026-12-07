# Shared vocabulary

One set of terms for the CLI human output (`ls`, `show`, `doctor`), the TUI,
and the Omarchy plugin. The source of truth for values is the `control` object
in the v3 snapshot (see [cli.md](cli.md#ownership-and-control)); surfaces only
change presentation. When a term changes, update every surface and this table.

| Area | Term (id) | Label (TUI / plugin tab) | Title / sentence | Meaning |
| --- | --- | --- | --- | --- |
| Owner group | `mine` | Yours | Installed by you | `installedBy` is `user`, `skills-cli`, or `sync` |
| Owner group | `plugin` | Plugins | From plugins | Comes with a plugin (`installedBy: plugin`) |
| Owner group | `harness` | Built-in | Built into clients | Ships with a client, such as Codex `.system` skills |
| Owner group | `distro` | Distro | From your distro | Installed by the OS distribution, such as Omarchy |
| Owner group | `unknown` | Other | Unknown origin | Any other or missing `installedBy` |
| Owner group | `inactive` | Inactive | Inactive: not loaded by any client | `state: inactive`, whatever the installer |
| Owner group | `all` | All | Everything | Every owner except Inactive |
| State | `active` | Active (`●`) | — | Loaded by its client |
| State | `disabled` | Disabled (`○`) | — | A client config turns it off |
| State | `inactive` | Inactive (`◌`) | — | On disk, not registered or enabled |
| State | `installed` | Installed | — | Present; the client states no enabled flag |
| Can disable | `yes` / `via-plugin` / `per-client` / `no` / `unknown` | — | Yes / Only by disabling its plugin / Per client / No / Not known for this client | |
| Can remove | `yes` / `via-plugin` / `via-owner` / `no` | — | Yes / Only by uninstalling its plugin / Comes back when its owner (Omarchy) updates / No | |
| Inspector | `installedBy` + `installer` | Installed by | You · You, with the skills CLI · Synced from … · The … plugin · …, built in · Omarchy | |
| Inspector | `how` | How | The exact instruction, verbatim | |
| Inspector | `configPath` | Controlled in | Path, home shortened to `~` | |
| Inspector | locations | LOCATION / LOCATIONS · N LINKS TO ONE FILE / COPIES | Symlinks marked `link`; "Points to" the shared target | |
| Inspector | MCP | CONNECTION: Transport, Endpoint, Env keys, Warning | "A literal secret is written in this config (value hidden). Move it to an environment variable." | Values are never shown |
| Kinds | `skill` / `mcp` / `plugin` / `marketplace` / `diagnostic` | Skills / MCP / Plugins / Catalogs / Issues | Skill / MCP server / Plugin / Catalog / Issue | |
| Scan | partial | PARTIAL | Newer partial snapshot shown with its diagnostics | Exit code 3 |

The CLI `ls` uses the titles as group headings; the TUI and plugin use the
labels as tabs and the titles as section headers on the All tab. On the
Plugins, Built-in, and Inactive tabs, sections are "*plugin* plugin · *client*"
or the client name.

## Key bindings

| Action | TUI | Plugin |
| --- | --- | --- |
| Cycle owner tab | `o` / `i` (back: `I`) | `o` / `i` |
| Cycle kind | `f` (also `1`–`0` pages, `Tab`) | `f` / `Tab` |
| Search | `/` | `/` |
| Client / scope facet | `c` / `s` | `c` / `s` |
| Origin / status / transport facet | `O` / `v` / `t` | — |
| Clear facets | `x` | `x` / `Delete` |
| Refresh | `r` / `Enter` | `r` / `Enter` |
| Copy path / open path | `y` / `e` | `y` / `e` |
| Move | `j` / `k` / arrows | `j` / `k` / arrows |
| Cancel scan / close | `Esc` / `q` | `Esc` |

## Handoff

The plugin can open the TUI on one record with
`skills-mcp-visualizer-tui --kind <skill|mcp|plugin> --owner <group> --search <text> --select <id or name>`.
See the [TUI README](../crates/skills-mcp-tui/README.md#launch-focused-on-a-record).
