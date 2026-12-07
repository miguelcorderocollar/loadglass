# Skills & MCP Visualizer — Omarchy plugin

This directory contains the read-only Omarchy surface. It uses the shared
`skills-mcp-visualizer` CLI and renders one compact bar widget plus a searchable
inventory surface. Discovery, parsing, redaction, and schema validation remain
owned by the CLI.

The plugin is intentionally read-only: scan, progress, search, type, evidence,
client, scope, and origin filtering, plus redacted source details. It does not execute
discovered MCP commands, contact MCP endpoints, mutate configs, or send
notifications. The default presentation is a real desktop window: a themed
`FloatingWindow` titled "Skills & MCP Visualizer" that Hyprland floats and
centers through a session-only window rule. It is resizable and closes like
any other window (`Super+W`, Esc, or the bar icon). Set `presentation` to
`popup` for the anchored `KeyboardPanel` under the bar icon instead. Both modes
share the same browse, search, facet, keyboard, and pointer behavior. The bar
icon is a Nerd Font glyph (`md-book_open_page_variant`), like the built-in
widgets, and turns into a spinner while a scan runs.

A keep-loaded `Service.qml` owns the process, schedule, snapshot cache, and
notification baseline. The panel and optional bar widget consume that shared
state, so moving or hiding the widget does not start a competing scan.

The QML is split by responsibility: `Service.qml` owns scanning and cache
state; `InventoryModel.qml` normalizes and filters snapshots;
`BrowseState.qml` persists browse controls; `PathActions.qml` owns copy/open
commands; and `Panel.qml` coordinates settings and presentation.
`InventorySurface.qml` composes the reusable `InventoryHeader.qml`,
`InventoryList.qml`, and `InventoryDetail.qml` views. This keeps the popup and
centered window aligned while making changes local to one component. Browse
search and filters persist only for the configured `browseStateRetention`
window. It defaults to one minute, so quickly reopening either presentation
keeps the latest browse context while stale state returns to defaults. Choose
`always` or `never` in the plugin settings when a different policy is preferred.
The browse surface answers one question first: **who put this here, and can I
turn it off?** The header holds search, record-type tabs (Skills, MCP, Plugins,
Catalogs, Issues) and owner tabs, each with a live count:

| Tab | Meaning |
| --- | --- |
| Yours | Installed by you (skills folders, `skills` CLI, your own MCP entries and plugins) |
| Plugins | Shipped inside a plugin; disable the plugin to remove them |
| Built-in | Bundled with a client (Codex `.system`, bundled plugin marketplaces) |
| Distro | Installed by the OS distribution (Omarchy's default agent skills) |
| Inactive | Caches, stale plugin copies, or entries the client no longer loads |
| All | Everything, grouped by owner |

Owner and state come from the CLI's `control` record, so every surface agrees.
On wide panels the list and inspector sit side by side; narrow panels stack
them. List rows show a state dot (filled = active, hollow = disabled or
inactive), the name, a one-line summary (transport and endpoint for MCP
servers, child counts for plugins), badges for `disabled`, `inactive`,
`secret`, or `×N` mounts, and the client marks. Plugin- and built-in views are
sectioned by plugin and client.

The inspector shows the state pill, the full description, an **Ownership**
block (installed by, can disable, can remove), the exact disable instruction in
a copyable card, the config file that controls it, connection details for MCP
servers (with a warning when a literal secret is present — the value is never
shown), clients, and every location with symlink targets. Plugins are the
owner and the on/off switch for what they bring: a plugin's **Contents** lists
its skills and MCP servers as links (plus LSP servers, commands, agents, and
hooks it declares), and each of those links back with **Part of**. Items are
related only by real containment, never by matching names. Under the tabs, a
filter bar shows one logo chip per client installed on this machine (the
snapshot's `detectedClients`) plus a scope toggle when records come from more
than one scope; picking a client asks the CLI what that client reads
(`ls --for`), shared-root copies included, and shows a spinner while it
resolves. Clients that are only compatible, such as Amp on a machine without
Amp, get neither a chip nor a mark on rows.

**Manage.** `+ Add` (or `a`) opens a sheet to install skills from
`owner/repo`, an https URL, or a local folder, or to add an MCP server from an
https URL or npm package, for the installed clients you tick; it also has
Check for updates and Update all. The inspector's Manage row offers what
applies to the selected item: Update and Remove for skills the skills CLI
installed, Unlink for a skill you linked into a client, Remove for an MCP
server you added, and "Add to" chips that link a skill into installed clients
that do not read it yet. Every action opens a terminal running
`skills-mcp-visualizer manage …`, which prints the exact plan and asks before
running it; the panel rescans when the terminal closes. Records with a source
path expose copy/open actions; these pass the path as a direct argument and
never evaluate it as shell code. Keys: `↑↓`/`j k` move, `←→`/`f`/`Tab` switch
type, `o`/`i` switch owner, `c`/`s` cycle client/scope facets, `x` clear,
`/` search, `y` copy, `e` open, `t` open the record in the terminal UI
(`skills-mcp-visualizer-tui --kind … --owner … --select <id>`, found next to
`cliPath` or on `PATH`), `p` jump to the selected item's plugin, `r` rescan, `Esc` close. The footer always shows
the scan step with a spinner while scanning (for example
`Reading sources 3/19 · ~/.codex/skills`) and the scan time and counts after.
Cross-surface
rationale lives in [`docs/design-principles.md`](../../docs/design-principles.md).
The bar widget uses the transparent `assets/skills-mcp-visualizer.svg` mark: a
closed book with a four-point sparkle, matching the macOS app artwork while
letting Omarchy tint it with the active bar foreground color.
When the centered window is shown on Hyprland, the panel asks the compositor to
center the newly mapped floating window; other compositors simply keep their
normal placement.

Discovery notifications are quiet by default. Enable `notifyNewItems` and/or
`notifyDiagnostics` in the manifest settings to opt in. The first complete
scan establishes a baseline; later complete scans coalesce new-item counts and
representative names into one notification, persist only bounded redacted IDs,
and include a safe action that summons the panel focused on the new item.
Partial, failed, cancelled, and schema-incompatible scans never notify.

The default view is `Skills` + `Yours`. The manifest settings `defaultKind` and
`defaultEvidence` (`mine`, `plugin`, `harness`, `distro`, `all`) change the
initial view; older saved values (`important`, `system`, `catalog`) are mapped
to the new owner tabs. The service asks the CLI for `--include-system` so
built-in and distro skills can be inspected in their own tabs.

## Install

From the repository root, run `sh install.sh --from-source`. To install a
release, run `sh install.sh`. The installer validates, rescans, and enables the
plugin. See [docs/install.md](../../docs/install.md).

### Manual install from a staged plugin repository

Omarchy expects `manifest.json` at the plugin repository root. Until this
directory is published as its own repository, validate and stage it manually:

```sh
omarchy plugin validate apps/omarchy
mkdir -p "$HOME/.config/omarchy/plugins/miguelcorderocollar.skills-mcp-visualizer/assets"
mkdir -p "$HOME/.config/omarchy/plugins/miguelcorderocollar.skills-mcp-visualizer/assets/clients"
cp apps/omarchy/{manifest.json,Service.qml,BarWidget.qml,Panel.qml,InventoryModel.qml,BrowseState.qml,PathActions.qml,InventorySurface.qml,InventoryHeader.qml,InventoryList.qml,ClientLogoStack.qml,InventoryDetail.qml,README.md,LICENSE} \
  "$HOME/.config/omarchy/plugins/miguelcorderocollar.skills-mcp-visualizer/"
cp apps/omarchy/InventoryField.qml \
  "$HOME/.config/omarchy/plugins/miguelcorderocollar.skills-mcp-visualizer/"
cp apps/omarchy/assets/{skills-mcp-visualizer.svg,omarchy.png} \
  "$HOME/.config/omarchy/plugins/miguelcorderocollar.skills-mcp-visualizer/assets/"
cp apps/omarchy/assets/clients/*.svg apps/omarchy/assets/clients/README.md \
  "$HOME/.config/omarchy/plugins/miguelcorderocollar.skills-mcp-visualizer/assets/clients/"
omarchy-shell shell rescanPlugins
omarchy plugin enable miguelcorderocollar.skills-mcp-visualizer
```

For a distributable archive (with `manifest.json` at its root), run:

```sh
tools/package_omarchy_plugin.sh 0.1.0
```

Extract the resulting `dist/skills-mcp-visualizer-omarchy-0.1.0.tar.gz` into a
plugin directory before running the validation and enable steps above.

If the widget is enabled, place it with:

```sh
omarchy bar move miguelcorderocollar.skills-mcp-visualizer --section right
```

The panel can also be summoned through the plugin id:

```sh
omarchy-shell shell summon miguelcorderocollar.skills-mcp-visualizer '{}'
# open straight to a view; every key is optional and unknown values are ignored.
# A key left out keeps what you had; an empty string ("client":"", "search":"")
# clears that filter.
# With "client", the panel shows what that client actually loads (resolved by
# `skills-mcp-visualizer ls --for`): shadowed and stale copies are dimmed and
# the inspector explains why.
omarchy-shell shell summon miguelcorderocollar.skills-mcp-visualizer \
  '{"kind":"skill","owner":"all","client":"claude","search":"pdf"}'
```

## CLI discovery

The plugin runs `skills-mcp-visualizer scan --include-system --format json
--progress jsonl` as an argument array. It first uses the manifest `cliPath` setting, then
`SKILLS_MCP_VISUALIZER_CLI`, then `skills-mcp-visualizer` from `PATH`. A typical
user install is `$HOME/.local/bin/skills-mcp-visualizer`; set an absolute
`cliPath` when the shell does not inherit that PATH entry.

The panel keeps the last complete snapshot visible during refresh and when a
partial scan or CLI error occurs. The animated spinner and JSONL phase text
make the scan state visible without inventing a percentage. `presentation`,
`windowWidth`, `windowHeight`, `popupWidth`, `popupHeight`, and `timeoutSec`
can be adjusted from plugin settings; dimensions and the scan budget are
clamped to safe values for small and large displays. While a scan is active,
the panel exposes an explicit Cancel action; cancellation never changes the
persisted discovery baseline.
The panel also resolves these inline settings when summoned through Omarchy's
generic panel loader, so the popup/window choice remains effective for
panel-only use and when the bar widget is hidden.
In that panel-only popup case, the surface is centered along the active top bar
instead of being placed at the screen's top-left corner; bar-triggered popups
remain anchored to their actual widget.
The browse-state retention setting is resolved through the same manifest and
inline settings path, so it applies consistently to both the anchored popup and
centered window.

## Validate QML

On an Omarchy host, run both the manifest and QML checks:

```sh
omarchy plugin validate apps/omarchy
qmllint -I "$OMARCHY_PATH/shell" apps/omarchy/BarWidget.qml apps/omarchy/Panel.qml \
  apps/omarchy/Service.qml apps/omarchy/InventoryModel.qml \
  apps/omarchy/BrowseState.qml apps/omarchy/PathActions.qml \
  apps/omarchy/InventorySurface.qml \
  apps/omarchy/InventoryHeader.qml apps/omarchy/InventoryList.qml \
  apps/omarchy/InventoryDetail.qml apps/omarchy/InventoryField.qml
```

Plugins execute unsandboxed inside the long-lived `omarchy-shell` process. Read
the source before enabling it and remove it with:

```sh
omarchy plugin remove miguelcorderocollar.skills-mcp-visualizer
```

The plugin must never import Rust internals or duplicate discovery logic.
