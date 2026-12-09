# Loadglass — Omarchy plugin

This directory contains the Omarchy surface. It uses the shared
`loadglass` CLI and renders a bar widget plus a searchable
inventory. Discovery, parsing, redaction, and schema validation stay in the
CLI.

Browsing is read-only: scan, search, filter, and inspect redacted details. It
never runs discovered MCP commands or contacts MCP endpoints. Changing
anything (install, link, unlink, update, remove, turn off for one agent) is opt-in and always goes
through `loadglass manage` in a terminal, which prints the exact
command and asks before running it. Notifications are off unless you turn them
on.

## Open it

By default it opens **like any other app**: an ordinary window titled
"Loadglass" that tiles, follows your Hyprland window rules, and closes with
your close-window key (`Super+W`). Open it from:

- the app launcher: search for "Loadglass" (see `launcherEntry` below);
- the bar icon;
- a keybinding, for example in `~/.config/hypr/bindings.lua`:
  `o.bind("SUPER + SHIFT + K", "Loadglass", { panel = "miguelcorderocollar.loadglass" })`;
- the command line: `omarchy-shell miguelcorderocollar.loadglass toggle`
  (see [Command target](#command-target-ipc) for every method).

Every route opens the same window with the same search and filters. In the app
window, `Esc` clears the search, then the filters; it does not close the app.

Two other presentations are a setting away: a floating window centered on the
screen (`window`, closed by `Esc` too), or a panel that drops from the bar icon
(`popup`). All three share the same browse, search, keyboard, and pointer
behavior. The bar icon is the porthole mark, the Nerd Font glyph `md-circle_half_full`
turned a quarter, and turns into a spinner while a scan runs.

## Settings

Press `,` (or the cog in the header) for the Settings sheet. It saves straight
to this plugin's entry in `~/.config/omarchy/shell.json`, and changes apply at
once. Omarchy's Settings app does not show plugin settings yet. From a
terminal, use `omarchy bar set miguelcorderocollar.loadglass <key> <value>`:

| Key | Default | Values |
| --- | --- | --- |
| `presentation` | `app` | `app` (normal window), `window` (floating, centered), `popup` (bar panel) |
| `launcherEntry` | `true` | Keep `~/.local/share/applications/loadglass.desktop`. The plugin writes the file, marks it as its own, and deletes only that file when you turn this off. It also removes the pre-rename `skills-mcp-visualizer.desktop` it made. It never touches a hand-made file with the same name |
| `defaultKind` | `skill` | `skill`, `mcp`, `plugin`, `marketplace`, `diagnostic` |
| `defaultEvidence` | `mine` | `mine`, `plugin`, `harness`, `distro`, `all` |
| `refreshIntervalSec` | `300` | Seconds between background rescans; `0` turns them off. It still scans at startup, when opened, and on Rescan |
| `notifyNewItems`, `notifyDiagnostics` | `false` | One coalesced notification per scan for new items or new issues |
| `browseStateRetention` | `1 minute` | How long search and filters survive a close: `never`, `1 minute`, `5 minutes`, `15 minutes`, `always` |
| `windowWidth`, `windowHeight` | `1100`, `760` | Floating window size, capped to the screen |
| `popupWidth`, `popupHeight` | `960`, `640` | Bar panel size |
| `cliPath`, `timeoutSec` | `""`, `30` | CLI location (else `$LOADGLASS_CLI`, else `loadglass` on `PATH`, falling back to the pre-rename `skills-mcp-visualizer` for one release) and the per-scan time limit |
| `welcomeSeen` | `false` | Set when the first-run welcome is finished or skipped; `false` shows it on the next open. Settings → Welcome → Show welcome again opens it any time |

If you remove the plugin, also delete the launcher entry:
`sh ~/.config/omarchy/plugins/miguelcorderocollar.loadglass/launcher-entry.sh remove`
(run it before removing the plugin), or delete the `.desktop` file.

## First-run welcome

The first time the window opens without a requested view, a short welcome
covers it (screenshots: [`docs/images/welcome/`](../../docs/images/welcome/)):

1. **Welcome to Loadglass**: the scan with its step, spinner, and progress
   bar, then the agents found (with logos), the number of skills, MCP
   servers, plugins, and issues in use, and the always-loaded token
   estimate, all from the snapshot. A failed scan shows the reason and the
   next step (CLI not found or not startable: install it or set `cliPath`; the
   scan stops instead of spinning), with Rescan
   (`r`) and Settings buttons; a partial or empty scan says so.
2. **What you can do**: see what each agent loads (`c`), find out how to
   turn something off, share a skill with another agent. Then Start.

`Enter`/`→` next, `←` back, `Esc` skips. Finishing or skipping saves
`welcomeSeen`. Reopen it from Settings → Welcome or with
`omarchy-shell miguelcorderocollar.loadglass welcome`. It follows the
Omarchy theme and language; its fades and scale use `Style.duration`, so
they stop when animations are off.

## How it works

A keep-loaded `Service.qml` owns the process, schedule, snapshot cache, and
notification baseline. The panel and optional bar widget consume that shared
state, so moving or hiding the widget does not start a competing scan.

The QML is split by responsibility: `Service.qml` owns scanning and cache
state; `InventoryModel.qml` normalizes and filters snapshots;
`BrowseState.qml` persists browse controls; `PathActions.qml` owns copy/open
commands; `ActionToast.qml` shows the running, done or failed state of an action; `Panel.qml` coordinates settings and presentation;
`ConfigEntry.qml` watches this plugin's entry in `shell.json` (with
`Settings.js` for lookups) so saved settings apply at once; `SettingsSheet.qml`,
`AddSheet.qml` and `WelcomeSheet.qml` (with `Welcome.js` for its numbers) are the overlay sheets; and `launcher-entry.sh` writes or
removes the app-launcher entry. The bar icon, keybindings, the launcher, and
`shell summon` all reach the shell-owned panel, so there is one window.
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
| From plugins | Shipped inside a plugin; disable the plugin to remove them |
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
that do not read it yet. In "Read by", an agent with a documented per-item
switch (`control.toggleFor`) shows a dot before its name: filled is on,
hollow and struck through is off; click it to turn the skill or MCP server
off or on for that agent only (`loadglass manage skills|mcp disable|enable
NAME --client CLIENT`). A hollow dot without a click means its plugin is
turned off. Other agents' chips do not change. Every action opens a terminal running
`loadglass manage …`, which prints the exact plan and asks before
running it; the panel rescans when the terminal closes. Records with a source
path expose copy/open actions; these pass the path as a direct argument and
never evaluate it as shell code. Keys: `↑↓`/`j k` move, `Enter` (or `Space`) opens the selected
record's file, like any Omarchy panel acting on its selected item (same as
`e`), `←→`/`f`/`Tab` switch
type, `o`/`i` switch owner, `c`/`s` cycle client/scope facets, `x` clear the
client and scope filters and the search (the type and owner tabs stay),
`/` search, `,` settings, `y` copy, `e` open, `t` open the record in the terminal UI
(`loadglass-tui --kind … --owner … --select <id>`, found next to
`cliPath` or on `PATH`), `p` jump to the selected item's plugin, `r` rescan, `Esc` clear search and
filters (in the floating window and popup, then close). `Tab`/`Shift+Tab`
switch type. The footer draws the keys that apply right now as a keycap
legend (a small key pill and its label; `↵ open` only when the selected record
has a file, `p plugin` only for plugin content), dropping the least useful
ones with an ellipsis when the window is narrow. Empty states name the filter
or search that hides results and offer it as a button (Clear filters, Clear
search) next to its key. The footer always shows
the scan step with a spinner while scanning (for example
`Reading sources 3/19 · ~/.codex/skills`) and the scan time and counts after.
Cross-surface
rationale lives in [`docs/design-principles.md`](../../docs/design-principles.md).
The Loadglass mark is a porthole: a round window filled to the load line.
`assets/loadglass.svg` is the launcher icon; the bar shows the same shape as
the Nerd Font glyph `md-circle_half_full` turned a quarter left, so it follows
the bar font and color.
When the floating window is shown on Hyprland, the panel adds a session-only
rule (class `org.quickshell`, title "Loadglass panel") and centers the
window by title; other compositors keep their normal placement. The app window
gets no rule.

Discovery notifications are quiet by default. Turn on `notifyNewItems` and/or
`notifyDiagnostics` in Settings to opt in. The first complete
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
dest="$HOME/.config/omarchy/plugins/miguelcorderocollar.loadglass"
mkdir -p "$dest/assets/clients"
mkdir -p "$dest/i18n"
cp apps/omarchy/i18n/*.json "$dest/i18n/"
cp apps/omarchy/manifest.json apps/omarchy/*.qml apps/omarchy/*.js apps/omarchy/*.sh \
  apps/omarchy/README.md apps/omarchy/LICENSE "$dest/"
cp apps/omarchy/assets/loadglass.svg apps/omarchy/assets/omarchy.png "$dest/assets/"
cp apps/omarchy/assets/clients/*.svg apps/omarchy/assets/clients/README.md "$dest/assets/clients/"
omarchy-shell shell rescanPlugins
omarchy plugin enable miguelcorderocollar.loadglass
```

For a distributable archive (with `manifest.json` at its root), run:

```sh
tools/package_omarchy_plugin.sh 0.1.0
```

Extract the resulting `dist/loadglass-omarchy-0.1.0.tar.gz` into a
plugin directory before running the validation and enable steps above.

If the widget is enabled, place it with:

```sh
omarchy bar move miguelcorderocollar.loadglass --section right
```

The panel can also be summoned through the plugin id:

```sh
omarchy-shell shell summon miguelcorderocollar.loadglass '{}'
# open straight to a view; every key is optional and unknown values are ignored.
# A key left out keeps what you had; an empty string ("client":"", "search":"")
# clears that filter.
# With "client", the panel shows what that client actually loads (resolved by
# `loadglass ls --for`): shadowed and stale copies are dimmed and
# the inspector explains why.
omarchy-shell shell summon miguelcorderocollar.loadglass \
  '{"kind":"skill","owner":"all","client":"claude","search":"pdf"}'
# {"settings": true} opens the Settings sheet; a payload that asks for a view
# closes a sheet left open.
```

## Command target (IPC)

The plugin answers its own IPC target, `miguelcorderocollar.loadglass`.
It is served by the keep-loaded service and goes through the shell's own
summon/hide/toggle, so every method reaches the one shell-owned window; it
never creates a second panel. Each method prints `ok` or an `error: …` line
saying what was wrong.

| Method | What it does |
| --- | --- |
| `toggle` | Open the window, or close it when it is open |
| `open` / `close` | Open (or focus) / close the window |
| `rescan` | Scan now (the window does not need to be open) |
| `search TEXT` | Open with that search; `""` clears it. Control characters are dropped and the text is cut at 200 characters |
| `show "KIND [OWNER [CLIENT]]"` | Open on a view. KIND: `skill`, `mcp`, `plugin`, `marketplace`, `diagnostic`. OWNER: `mine`, `plugin`, `harness`, `distro`, `unknown`, `inactive`, `all`, or `-` to keep it. CLIENT: a client id such as `claude` or `codex`, `all` to clear it, or `-` to keep it |
| `settings` | Open with the Settings sheet |
| `welcome` | Open with the first-run welcome (to see it again or test it) |

`show` takes one argument (quote it), because the shell matches IPC methods by
their exact argument count. Unknown kinds, owners, and malformed client ids are
refused with an error instead of being ignored.

```sh
omarchy-shell miguelcorderocollar.loadglass toggle
omarchy-shell miguelcorderocollar.loadglass search pdf
omarchy-shell miguelcorderocollar.loadglass show "mcp all claude"
omarchy-shell miguelcorderocollar.loadglass show "skill - all"
omarchy-shell miguelcorderocollar.loadglass rescan
```

Keybindings take the target and method joined by a dot, in
`~/.config/hypr/bindings.lua`:

```lua
o.bind("SUPER + SHIFT + K", "Loadglass", { ipc = "miguelcorderocollar.loadglass.toggle" })
o.bind("SUPER + SHIFT + ALT + K", "Loadglass: rescan", { ipc = "miguelcorderocollar.loadglass.rescan" })
```

## Translations

The plugin follows the language picked under Setup > Region > Language, live,
without a shell restart. Its strings live in `i18n/<code>.json` (one flat
catalog per Omarchy language code) and are read through
`Commons.Translations`; a missing string falls back to the base language
(`es-MX` uses `es.json`), then to English. It ships English, Spanish, French,
German, Brazilian Portuguese, Italian, Japanese, Simplified Chinese, and
Korean. Brand and client names, keys, commands, and paths stay as they are,
and text from the CLI (disable instructions, effective-view reasons, scan
errors) is shown as the CLI wrote it. Numbers use the language's separators
and the scan time the language's clock format. IPC replies stay English.

To add a language, copy `i18n/en.json` to `i18n/<code>.json` (codes are in
`$OMARCHY_PATH/default/i18n/locales.json`), translate the values, keep every
`%1`, and give plural entries the CLDR categories that language uses.
`sh tools/check_omarchy_api.sh` checks that every key the QML uses is in
`en.json` and that every catalog only uses `en.json` keys with the same
placeholders.

## CLI discovery

The plugin runs `loadglass scan --include-system --format json
--progress jsonl` as an argument array. It first uses the manifest `cliPath` setting, then
`LOADGLASS_CLI` (or the older `SKILLS_MCP_VISUALIZER_CLI`), then `loadglass`
from `PATH`, or the pre-rename `skills-mcp-visualizer` when only that is
installed. A typical
user install is `$HOME/.local/bin/loadglass`; set an absolute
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

On an Omarchy host, run the manifest, QML, and plugin API/translation checks:

```sh
omarchy plugin validate apps/omarchy
qmllint -I "$OMARCHY_PATH/shell" apps/omarchy/*.qml
sh tools/check_omarchy_api.sh
```

Plugins execute unsandboxed inside the long-lived `omarchy-shell` process. Read
the source before enabling it and remove it with:

```sh
omarchy plugin remove miguelcorderocollar.loadglass
```

The plugin must never import Rust internals or duplicate discovery logic.
