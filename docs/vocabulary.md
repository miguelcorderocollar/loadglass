# Shared vocabulary

One set of terms for the CLI human output (`ls`, `show`, `doctor`), the TUI,
and the Omarchy plugin. The source of truth for values is the `control` object
in the v3 snapshot (its `group` field is the owner group below; agent names,
marks, and logos come from `scan.clients`) (see [cli.md](cli.md#ownership-and-control)); surfaces only
change presentation. When a term changes, update every surface and this table.

| Area | Term (id) | Label (TUI / plugin tab) | Title / sentence | Meaning |
| --- | --- | --- | --- | --- |
| Owner group | `mine` | Yours | Installed by you | `installedBy` is `user` or `skills-cli` |
| Owner group | `account` | Account | From your Claude account | `installedBy: sync`: synced from claude.ai (`~/.claude/skills/synced`) |
| Owner group | `plugin` | From plugins | From plugins | Comes with a plugin (`installedBy: plugin`) |
| Owner group | `harness` | Built-in | Built into clients | Ships with a client, such as Codex `.system` skills |
| Owner group | `distro` | Distro | From your distro | Installed by the OS distribution, such as Omarchy |
| Owner group | `unknown` | Other | Unknown origin | `installedBy: unknown` (no lock entry, link, plugin, or file ownership says who put it there; see the attribution rule in [cli.md](cli.md#who-put-it-there-attribution-rule)) or missing |
| Owner group | `inactive` | Inactive | Inactive: not loaded by any client | `state: inactive`, whatever the installer |
| Owner group | `all` | All | (owner titles as section headers) | Every owner except Inactive |
| State | `active` | Active (`●`) | — | Loaded by its client |
| State | `disabled` | Disabled (`○`) | — | A client config turns it off |
| State | `inactive` | Inactive (`◌`) | — | On disk, not registered or enabled |
| State | `installed` | Installed | — | Present; the client states no enabled flag |
| Can disable | `yes` / `via-plugin` / `per-client` / `no` / `unknown` | — | Yes / Only by disabling its plugin / Per client / No / Not known for this client | |
| Can remove | `yes` / `via-plugin` / `via-owner` / `no` | — | Yes / Only by uninstalling its plugin / Comes back when its owner (Omarchy) updates / No | |
| Inspector | `installedBy` + `installer` | Installed by | You · You, by hand (skills) · You, linked from ~/… · You, with the skills CLI (source) · Synced from … · The … plugin · …, built in · Omarchy · Unknown | |
| Inspector | `how` | How | The exact instruction, verbatim | |
| Inspector | `configPath` | Controlled in | Path, home shortened to `~` | |
| Inspector | locations | LOCATION / LOCATIONS · N LINKS TO ONE FILE / COPIES | Symlinks marked `link`; "Points to" the shared target | |
| Inspector | MCP | CONNECTION: Transport, Endpoint, Env keys, Warning | "A literal secret is written in this config (value hidden). Move it to an environment variable." | Values are never shown |
| Kinds | `skill` / `mcp` / `plugin` / `marketplace` / `diagnostic` | Skills / MCP / Plugins / Catalogs / Issues | Skill / MCP server / Plugin / Catalog / Issue | |
| List row | state word | (none) · disabled · inactive · not loaded · shadowed | — | No word when the record is loaded. "not loaded" and "shadowed" appear only with a client filter, for what that client skips |
| List row | warning | ⚠ secret | — | Shown apart from the state word, in the warning colour |
| List row | copies | ×N · ×N ≠ | — | N locations; `≠` when the copies' contents differ |
| List row | disambiguator | *installer* plugin · client name · leftover staging copy · *8 hex* | — | Leads the subtitle only when several records share a name |
| Inspector | readers | Read by | Client logo chips; placed-for clients that are not installed are dimmed with "· not installed" | |
| Inspector | manage | Manage | Add to *client* · Update · Remove… · Unlink from *client*… | Every action opens a dry run first (`manage`, then `--yes` after you confirm) |
| Empty list | issues | ✓ No issues | Every config the last scan read parsed cleanly | |
| Empty list | filtered | Nothing matches … | "N more here without the *client* filter · x clears filters" | |
| Scan | partial | PARTIAL | Newer partial snapshot shown with its diagnostics | Exit code 3 |

The CLI `ls` uses the titles as group headings; the TUI and plugin use the
labels as tabs and the titles as section headers on the All tab. A single
section gets no header. Tab counts follow the client, scope, and search
filters, and tabs with nothing in them stay in place, dimmed, except Account and Other, which appear only when something is in them. On the
From plugins, Built-in, and Inactive tabs, sections are "*plugin* plugin · *client*"
or the client name.

## Key bindings

| Action | TUI | Plugin |
| --- | --- | --- |
| Cycle owner tab | `o` / `i` (back: `I`) | `o` / `i` |
| Add skill / MCP server | `a` / `M` | `a` (sheet with both) |
| Link / unlink, update / remove | `L` / `U`, `u` / `D` | Inspector Manage row |
| Check / update all skills | `K` / `A` | Add sheet buttons |
| Cycle kind | `f` (also `1`–`0` pages, `Tab`) | `f` / `Tab` (back: `Shift+Tab`) / `←→` |
| Search | `/` | `/` |
| Client / scope facet | `c` / `s` | `c` / `s` |
| Origin / status / transport facet | `O` / `v` / `t` | — |
| Clear facets | `x` | `x` / `Delete` |
| Refresh | `r` / `Enter` | `r` / `Enter` |
| Copy path / open path | `y` / `e` | `y` / `e` |
| Move | `j` / `k` / arrows (wheel) | `j` / `k` / arrows (wheel) |
| Mouse | Click tabs, owner tabs, rows, client chips (again to clear), `x clears`, the search box, `+ Add`, `Rescan` | Click tabs, chips, rows, buttons |
| Key hints | Keycaps in the footer | Keycaps in the footer |
| Cancel scan / close | `Esc` / `q` | `Esc` clears search, then filters; closes the floating window and popup, not the app window |
| Settings | — | `,` |

## Handoff

The plugin can open the TUI on one record with
`loadglass-tui --kind <skill|mcp|plugin> --owner <group> --search <text> --select <id or name>`.
See the [TUI README](../crates/skills-mcp-tui/README.md#launch-focused-on-a-record).
