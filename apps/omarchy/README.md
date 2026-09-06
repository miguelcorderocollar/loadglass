# Skills & MCP Visualizer — Omarchy plugin

This directory contains the read-only Omarchy surface. It uses the shared
`skills-mcp-visualizer` CLI and renders one compact bar widget plus a searchable
inventory surface. Discovery, parsing, redaction, and schema validation remain
owned by the CLI.

The plugin is intentionally read-only: scan, progress, search, kind and facet
filtering, status, and redacted source details. It does not execute
discovered MCP commands, contact MCP endpoints, mutate configs, or send
notifications. The default presentation is a spacious, centered, resizable
`FloatingWindow`; the manifest also exposes an anchored popup mode for users
who prefer a denser bar-attached panel. Both modes share the same browse,
search, facet, keyboard, and pointer behavior.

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
The browse surface is deliberately list-first: aggregate record totals and
dashboard cards are omitted, while the selected item keeps explicit client,
scope, origin, workspace, transport, status, path, and summary evidence in the
inspector. The centered window measures the header, list, inspector, and key
help so the selected record is visible by default; the list remains scrollable
for smaller windows or verbose summaries. Records with a source path also expose
small copy/open actions in the inspector header; these pass the sanitized path
as a direct argument and never evaluate it as shell code. Opening a file reveals
its containing folder, while opening a directory reveals that directory. The
same actions are available from the panel key catcher as `y` (copy) and `e`
(open). Client marks use only the known bundled assets, remain compact, and show
up to five supported clients followed by a `+N` overflow marker. Cross-surface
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

The default browse mode is one record type, `skill`, with `User-installed only`
evidence. This keeps the first view focused on user-installed skills and
workspace records while hiding low-signal source candidates, client-bundled,
installer-provided system skills, managed/system records, and catalog-only
entries. The complete snapshot stays
available through the `All evidence` control, and the manifest settings
`defaultKind` and `defaultEvidence` can change the initial type and evidence
scope. `Clear filters` returns to those configured defaults. The service asks the CLI for `--include-system`
so Omarchy's bundled skills can be inspected in `All evidence`; an `OM` badge
appears only when a skill's canonical path is verified inside
`$OMARCHY_PATH/default/agents/skills` (or `/usr/share/omarchy/default/agents/skills`)
and the detail view explains that evidence. Copies, name matches, broken links,
and paths outside that root are not marked with the Omarchy logo.

The Skills list groups occurrences with the same per-scan CLI content identity
into one row. The inspector keeps every discovered location, including the
client, origin, and symlink evidence. An exact copy that resolves to a
different canonical target gets a yellow warning with a hover explanation;
multiple paths that resolve to the same target are treated as symlink aliases
and do not get the copy warning.

## Install from a staged plugin repository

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
