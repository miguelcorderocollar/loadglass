# Loadglass desktop app (GPUI)

A native Loadglass window for your skills, MCP servers and plugins, built with
[GPUI](https://www.gpui.rs/) (Zed's Rust UI framework). It links
`inventory-core` in-process for the inventory and shows it with the Omarchy
plugin's layout and wording (its translation catalogs included). Manage
actions go through the `loadglass` CLI, dry run first, like the
TUI. Milestone M5 (issue #68).

This crate is its **own Cargo workspace** (`[workspace]` in `Cargo.toml`). It is
not a member of the root workspace, so `cargo test --workspace` at the
repository root never compiles GPUI.

## Build and run

Linux needs the Wayland, xkbcommon, and Vulkan development libraries (plus
`libxcb` for the X11 backend).

```sh
cd apps/desktop
cargo build --release -j 4
./target/release/loadglass-desktop
```

Options (`--help` lists them):

| Flag / variable | Effect |
| --- | --- |
| `--kind skill\|mcp\|plugin\|automation\|catalog\|issue` | Kind tab to open on (default: Settings → Opens on, else `skill`) |
| `--owner yours\|plugins\|builtin\|distro\|other\|inactive\|all` | Owner tab to open on (default `yours`) |
| `--client ID` | Filter to one client and show what it loads (`codex`, `claude`, …) |
| `--search TEXT` / `--select ID_OR_NAME` | Start with a search / select a record once the scan is in |
| `--zoom FACTOR` | Zoom, 0.6–2.0 in 10 % steps (overrides the saved zoom for this run, not saved) |
| `--lang CODE` | UI language for this run (`en de es fr it ja ko pt-BR zh-CN`) |
| `--theme ID` | Theme for this run, not saved (`auto light dark porthole paper contrast terminal`; `omarchy` = `terminal`) |
| `--open settings\|install\|add-mcp\|update\|remove\|link\|unlink\|check\|update-all\|read\|switch:CLIENT` | Open a sheet or the reader (`read`: the selected skill), or start a manage action, after the first scan (`switch:codex` = clicking the selected record's Codex chip in "Read by"). Manage actions only reach the dry-run plan; running still needs a confirmation |
| `--settings` | Same as `--open settings` |
| `--welcome` / `--welcome-step N` | Show the first-run welcome again (on step N, 1–3, for captures). Settings → Welcome → Show welcome again (or `w` in Settings) does the same |
| `--no-welcome` | Do not show the first-run welcome at launch |
| `--prefill TEXT` | First field of the install / add-MCP form |
| `--cli PATH` or `LOADGLASS_CLI` | The `loadglass` used for manage (default: the bundled CLI on macOS, `loadglass` on `PATH`, or the pre-rename `skills-mcp-visualizer`) |
| `--timing` or `LOADGLASS_DESKTOP_TIMING=1` | Print startup, scan, and first-frame timings to stderr |
| `LOADGLASS_FONT=<family>` | Override the interface font in every theme. Paths and commands keep the monospace family: the first installed of JetBrainsMono Nerd Font, JetBrains Mono, SF Mono, Menlo, Cascadia Mono, Consolas, DejaVu Sans Mono, Liberation Mono |
| `LOADGLASS_DESKTOP_SLOW_SCAN_MS=<ms>` | Dev aid: sleep this long per scanned source, to check the progress UI |

`cargo test` runs the unit tests (model, zoom math, settings parse, i18n
fallback and plurals, effective view, manage argv, plan/progress/report
parsing, text-field word jumps).

## Build a local macOS app

On macOS with Rust and Xcode installed, run this from the repository root:

```sh
./apps/desktop/packaging/package-macos.sh
open "dist/Loadglass Desktop.app"
```

The local debug bundle includes the Loadglass icon and the CLI used for manage
actions (add `--release` for an optimised one). It compiles Metal shaders at runtime and uses ad hoc signing. You can
move the bundle into Applications. The macOS icon (`packaging/AppIcon.icns`)
is generated from [the porthole SVG](../../assets/icon.svg).

## Install for your user (Linux)

```sh
sh apps/desktop/packaging/install-local.sh              # build, install, add launcher entry
sh apps/desktop/packaging/install-local.sh --uninstall
```

It installs `~/.local/bin/loadglass-desktop` and an app-launcher entry named
**Loadglass Desktop** (window class `loadglass-desktop`), so it sits beside the
Omarchy plugin's **Loadglass** entry. No sudo; it writes only those files and
the icon. Rerun it after pulling to update.

## Themes

Settings → Theme lists the themes as small chips (a swatch of each theme's
background and accent, plus its name). A click applies and saves one; `t` /
`T` step to the next or previous theme while Settings is open. Paths, commands, keys and code stay monospace in every
theme. Screenshots: [`docs/images/themes/`](../../docs/images/themes/).

| `theme =` | Name | Interface font | Notes |
| --- | --- | --- | --- |
| `auto` (default) | System | Inter | Daylight or Nightfall, following the OS appearance live |
| `light` | Daylight | Inter | Cool off-white, periwinkle accent, white cards |
| `dark` | Nightfall | Inter | Soft blue-grey dark |
| `porthole` | Porthole | IBM Plex Sans | The mark's navy, periwinkle and peach |
| `paper` | Paper | IBM Plex Sans | Warm paper, terracotta accent |
| `contrast` | High contrast | Inter | Light or dark following the OS; text ≥ 7:1, larger text, stronger lines |
| `terminal` | Terminal | monospace | The plugin's look; the Omarchy palette when present |

Every theme except Terminal (whose palette can come from Omarchy) is checked
by `cargo test` against WCAG 2.2 AA (4.5:1) for all text colors on every
surface text sits on, including the faintest hint text; High contrast is
checked at AAA (7:1). White client logos are drawn in a dark ink on light
themes.

**Fonts.** Inter 4.1 (Regular, SemiBold) and IBM Plex Sans 3.006 (Regular,
SemiBold) are bundled under `assets/fonts/` with their SIL Open Font
License 1.1 texts, unmodified, and registered at startup with
`cx.text_system().add_fonts` (as Zed does). They add about 1.2 MB to the
binary. If loading fails, GPUI falls back to a system font.

## First-run welcome

The first launch opens a short welcome over the window (screenshots:
[`docs/images/welcome/`](../../docs/images/welcome/)):

1. **Welcome to Loadglass**: the first scan runs right away with its step,
   spinner, and progress bar; then the agents found (with logos) and the
   number of skills, MCP servers, plugins, and issues in use, plus the
   always-loaded token estimate. A failed, partial, or empty scan says so
   and offers Rescan (`r`).
2. **What you can do**: see what each agent loads, find out how to turn
   something off, share a skill with another agent.
3. **Make it yours**: the theme chips from Settings, applied live (`↑`/`↓`
   to try them); the current theme stays selected.

`Enter`/`→` next, `←` back, `Esc` skips from any step. Numbers come only
from the scan snapshot. Finishing or skipping saves `welcome_seen = true`
in `desktop.toml` (files from before it read as not seen, so the welcome
shows once after updating). A launch flag that asks for a view (`--open`,
`--settings`, `--select`, `--kind`, `--owner`, `--client`, `--search`)
skips it. There is no decorative motion: only
the scan spinner and progress bar move.

## Inspector, actions menu, hints

The inspector shows information only: name, kind · scope · version with a
state badge (✓ green, ✕ muted, ⚠ amber), the description, the agents that
read it as icons (faded when it is off for that agent or the agent is not
installed; a click opens a small popover with its on/off switch; `+` adds it
to another agent), then Source, Context, Copies, Location (a click copies
it). MCP servers show their command or URL and env keys (collapsed past
four, values never shown).

A plugin's row is one line: its name, a skills badge and an MCP badge (an
icon and a count; hover for "7 skills") and the agent icons. Its
description, version and source are in the inspector, which lists its
skills and MCP servers in a "Contents" list that scrolls past a fixed
height. Clicking an entry (or `→`/Enter, then ↑↓ and Enter) opens it in the
**side panel**: its description, context, location (or URL and env keys)
and "Show in list". The side panel is a generic pane (`src/app/side_panel.rs`:
open with content, title, close) that also holds the skill reader.

**Skill reader.** **Read** in a skill's inspector (or a plugin skill's side
panel), or Space, opens the skill's installed folder on `SKILL.md` in the
side panel's place; a folder without one says "This skill is invalid:
SKILL.md is missing". Markdown is rendered, with the frontmatter as a
key/value card; **Source** (`m`) shows the text. Links to files in the skill
open in the reader, web links in the browser. Code and text are highlighted
with the theme's token colours, with line numbers, in a virtualized list.
Images are previewed; other files show their type and size with Open and
Reveal, and text past 512 KB says so with Open in editor. Secrets stay
masked until clicked (rendered Markdown: Show). The file tree is a rail
(shown when wide, `t` toggles it), or a picker in the reader's header in one
column; `[` / `]` step through the files, ↑↓ in the list move the reader to
the next skill, ✕ or Esc closes it. Reading goes through
`inventory_core::reader` off the UI thread, with a spinner and the file
name while it loads, and Retry and Open folder when it fails.

Every action sits in the `⋯` menu at the inspector's top right (`.`, or
right-click a list row to select it and open the menu at the pointer):
update, add to agent, turn on/off for an agent, keep this copy, how to turn
it off (only when no command can), open folder/file, copy path, copy
command/URL/fix. **Remove…** is last and red; it opens a sheet that lists
each place the item lives (a link, a skills-CLI install shared by every
agent reading that folder, an MCP config, a plugin) with the method, offers
"Only turn it off for X instead" where that agent has a switch, and runs
the usual dry run → confirm. Removing a skills-CLI install says which
agents' own links into that folder it would break. Places no command can
change are listed, disabled, with the reason.

Sheets work from the keyboard: in the on/off, copies and remove sheets ↑↓
moves between rows (agents, copies that can be kept, places and their
"turn it off instead" links) and Space/Enter flips or acts; other sheets
scroll with ↑↓, PgUp/PgDn, Home/End. Esc closes. Clicking `⋯` or an agent
icon again closes what it opened.

Keycaps on buttons and a quiet key line under the panes are **off by default**.
Settings → Keyboard → "Show keyboard hints" turns them on (`show_key_hints`
in `desktop.toml`); "Keyboard shortcuts…" (or `?`) lists every key from the
same table the key handler uses.

The first scan shows skeleton rows at their final size with a slow pulse,
and a toast in the bottom-right corner with a turning spinner, "Reading 12
of 40 sources", a progress bar and Cancel; a rescan keeps the current data
on screen. There is no footer: the header's clock button (a spinner while a
scan runs; Cancel is only in the toast) shows when the last scan ran (hover for what it found; amber when some sources had
issues, red when the last scan failed) and rescans on click.

Below 56 rems of content width (about 950 px at 100 % zoom) the window
shows one pane: the list, the selected record full width after a click or
Enter, or the side panel over it. ✕ or Esc goes back one step. From 56 rems
the side panel takes the inspector's place beside the list; from 90 rems
(about 1500 px) it is a third pane beside the inspector. The breakpoints
live in `src/app/layout.rs`.

## Automations (macOS)

The **Automations** tab lists the scheduled jobs in `~/Library/LaunchAgents`
that run a script from your home folder: where and when each one runs, its last
result and last log line. It only shows them; it cannot start, stop or change
one. Updaters installed by apps are left out.

A job is flagged when its last exit code is not 0, or when its last log line
reads like a failure (scripts can log an error and still exit 0). Secrets in
that line are masked, and environment variables and arguments are never shown.

Names and a short "how it works" are optional and stay on your machine, in
`~/.config/loadglass/automations.toml`:

```toml
["com.example.backup"]
name = "Backup"
via = "Shell script on this Mac"
how = "Copies the folder to the cloud drive."
```

## Keys

Same letters as the TUI where the two overlap. `?` lists them in the app.

| Key | Action |
| --- | --- |
| `Ctrl+=` / `Ctrl++` / keypad `+` | Zoom in (10 % steps, up to 200 %) |
| `Ctrl+-` / keypad `-` | Zoom out (down to 60 %) |
| `Ctrl+0` | Reset zoom to 100 % |
| `Ctrl` + scroll wheel | Zoom in / out |
| `j`/`k`, `↑`/`↓`, `PgUp`/`PgDn`, `g`/`Home`, `G`/`End` | Move |
| `l`/`h`, `→`/`←`, `Tab`/`Shift+Tab` | Next / previous kind (on Plugins, `→` moves into the plugin's contents) |
| `→` / `Enter` (Plugins) | Move into the plugin's contents list; ↑↓ move, `Enter` opens the entry in the side panel, `Esc` closes it, then goes back to the list |
| `Space` (skills) | Open or close the skill reader |
| `t` / `[` / `]` / `m` (reader) | File tree (or picker) / previous file / next file / rendered or source Markdown |
| `o` / `O` (also `i` / `I`) | Next / previous owner group |
| `/` or `Ctrl+F` | Search (Enter or ↓ returns to the list, Esc clears, then leaves) |
| `x` | Clear the client filter and search; `C` clears only the search |
| `y` | Copy the source path |
| `e` / `Enter` / double-click | Open the folder (xdg-open, `open`, `explorer`) |
| `E` | Open the file itself |
| `p` | Jump to the plugin a skill or MCP server belongs to |
| `a` / `M` | Install skill / add MCP server form |
| `.` | Actions menu for the selected item |
| `u` | Update (skills the skills CLI installed) |
| `D` | Remove…: the "remove from where" sheet |
| `T` | Disable / enable the selected plugin |
| `S` | Keep this copy: link the other copies to it |
| `L` / `U` | Link the skill into another client / unlink it |
| `K` / `A` | Check skills for updates / update all global skills |
| `,` | Settings |
| `?` | Keyboard shortcuts |
| `r` | Rescan (the header button cancels a running scan) |
| `Esc` | Close a sheet, clear filters, then close the window |
| `Ctrl+Q` | Quit |

In the search and form fields: caret, `←`/`→`, `Ctrl+←`/`→` by word,
`Home`/`End`, `Shift`+arrows and mouse drag to select, `Ctrl+A`,
`Backspace`/`Delete`, `Ctrl+C`/`X`/`V` (and `Shift+Insert`), and IME
composition. Everything can also be clicked.

## Architecture

```text
src/main.rs        arguments, window (title "Loadglass", app id loadglass-desktop), key bindings
src/scan.rs        inventory_core::scan on a background thread (include_system, 30 s timeout,
                   cancellation); progress written to a shared Mutex
src/automations.rs  the user's launchd jobs: schedule in words, last result, notes
src/model.rs       pure snapshot → records: ownership buckets, labels, sentences, filters, counts,
                   sections, duplicate labels, staging roots (mirrors apps/omarchy/InventoryModel.qml)
src/effective.rs   what one client loads (`ls --for`), the TUI's resolver with its CLI-mirroring test
src/manage.rs      which manage actions a record offers and their exact argv (the TUI's builders and
                   validation, with its tests case for case)
src/runner.rs      runs `loadglass manage …` off the UI thread: dry run → plan, then
                   `--yes --json --progress jsonl` → steps, report, diff summary
src/settings.rs    desktop.toml (bounded, tolerant read; temp-file + rename write)
src/i18n.rs        the plugin's catalogs (include_str!), region → base → en → key, CLDR plurals
src/zoom.rs        zoom steps, keystroke and scroll-wheel mapping
src/input.rs       single-line text field (EntityInputHandler: caret, selection, clipboard, IME)
src/theme.rs       theme registry (tokens, bundled fonts, WCAG contrast tests); Omarchy palette for Terminal
src/logos.rs       the plugin's client SVGs, embedded with include_bytes!
src/app.rs         the view: header, tabs, chips, virtualized list, panes, keys, polling
src/app/layout.rs     which panes fit: one column, two, or wide, with or without the side panel (tested)
src/app/side_panel.rs the side panel (open / title / close) and a plugin's contents list
src/app/reader_pane.rs the skill reader: tree rail or picker, Markdown, code, images, states
src/reader.rs      the reader's logic without a window: folder choice, Markdown, links (tested)
src/app/status.rs     the header's scan clock, bottom-right toasts, the opt-in key line
src/app/inspector.rs  the inspector (information only)
src/app/menu.rs       the inspector's `⋯` actions menu
src/app/keymap.rs     the key table: dispatch and the shortcuts list
src/app/widgets.rs    tooltips, badges, agent icons, key hints, skeleton bars
src/app/skeleton.rs   first-scan placeholder rows and the indeterminate bar
src/app/remove_sheet.rs  Remove: choose where
src/app/sheets.rs     how to turn it off, copies, per-agent toggles, shortcuts
src/app/overlays.rs   Settings, install/add-MCP form, link/unlink picker, manage dialog
src/app/welcome.rs    first-run welcome: scan + numbers, what you can do, theme
```

- **Zoom** is GPUI's rem size: every length in the view is `r(px)` (rems of a
  16 px base) and the window's rem size is `16 px × zoom`, so text, padding,
  logos, and row heights scale together. A zoom change resets the
  virtualized list so rows are measured again. A toast shows "Zoom 120%"
  for a moment, and the zoom is saved.
- **Scanning** mirrors `skills-mcp scan --include-system`. One 80 ms loop
  polls the scan and any manage job and drives the scan toast: a turning
  spinner, the "Reading n of N sources" step, a progress bar and Cancel.
  While a rescan runs, the previous results stay on screen. A partial scan
  turns the header clock amber and says so in its tooltip. A failed scan
  shows the reason and a Rescan button (in the list on the first scan, in
  a toast after that).
- **Manage** (ADR-018) never runs anything before you confirm:
  1. `manage ARGS --json --progress off` (dry run). The sheet shows the
     action, the exact command (or link and undo), why, whether it touches
     the network, and the CLI's notes. A refused plan shows the CLI's reason.
  2. Run it (`Enter`, `y`, or the button): `manage ARGS --yes --json
     --progress jsonl`. The sheet shows "Step n of N" (plan, finding the tool,
     running, rescanning, comparing), a progress bar, elapsed seconds, and
     a Stop button (SIGINT to that CLI process only; the CLI stops its child
     process group).
  3. Result: done, partial ("failed, but some records changed"), failed, or
     stopped, with the CLI's message, exit code, `+added −removed ~changed`,
     and the tool's last lines. The app then rescans.
  Free text is validated before it reaches an argv; nothing goes through a
  shell.
- **Per-agent switches** (ADR-023) live on the inspector's "Read by" chips,
  nowhere else. A chip whose agent is in `control.toggleFor` gets a fixed
  state mark (● on, ○ off and muted, a spinner while it changes) and a hover
  hint; clicking it runs `manage skills|mcp disable|enable NAME --client ID`
  through the same dry-run sheet, which shows the file, the exact diff, the
  backup, and the undo command. Chips of plugin contents whose plugin is off
  stay muted and say so, without a click. Other agents' chips are unchanged.
- **Settings** live in `$XDG_CONFIG_HOME/loadglass/desktop.toml`
  (`~/.config/…` when unset; until the first save the app reads the
  pre-rename `skills-mcp-visualizer/desktop.toml`): `zoom`, `default_kind`, `default_owner`,
  `remember` (with a `[saved]` table of kind, owner, client, and search),
  `theme` (see Themes below; the old `omarchy` value reads as `terminal`),
  `language` (`auto` or a code), and `welcome_seen`. The read is capped at 64 KiB; a bad value falls back to its default
  on its own.
- **Translations** reuse `apps/omarchy/i18n/*.json`, embedded at build time.
  The language comes from Settings, else `LANGUAGE`/`LC_ALL`/`LC_MESSAGES`/
  `LANG`. Missing strings fall back region → base language → English → key.
  Plural forms follow the shell's `Plural.js` rules for these languages.
  Strings only the desktop app has (zoom, the manage dialog) are English.
- **Redaction**: the app only displays values from the snapshot that
  `inventory-core` already redacts (environment and header *keys*, never
  values; `hasSecretRisk` as a warning). Paths under home are shown with `~`,
  also in plans and CLI messages. No network access of its own; manage
  actions that need the network say so in the plan.

## Parity (2026-12-07)

| Feature | Plugin | TUI | Desktop |
| --- | --- | --- | --- |
| Kind / owner tabs with counts, client chips, sections | ✓ | ✓ | ✓ |
| Search | ✓ field | ✓ | ✓ field: caret, selection, clipboard, IME |
| "Matches elsewhere", hidden-by-filter hints, Clear filters / Clear search | ✓ | ✓ | ✓ |
| Inspector: ownership, TO DISABLE (+ copy instruction), Controlled in | ✓ | ✓ | ✓ |
| Part of (plugin) / plugin contents with jump chips | ✓ | ✓ (`p`) | ✓ (contents list, side panel, `p`) |
| Mounts, copies, drift, Points to | ✓ | ✓ | ✓ |
| Per-client effective view (`ls --for`) | ✓ (via CLI) | ✓ | ✓ (dimmed rows, badges, "For <client>", count in the scan tooltip) |
| Staging-folder notes | label | – | label + inspector note (same rule as `doctor`) |
| Copy path / open folder | ✓ | ✓ (`y`, `e`) | ✓ (`y`, `e`, `E` file, double-click) |
| Install skill / add MCP / check / update all | ✓ (terminal) | ✓ | ✓ (form, in-app plan + progress) |
| Update / remove / link / unlink | ✓ (terminal) | ✓ | ✓ (in-app plan + progress) |
| Settings | ✓ (opens on, remember, launcher, notify, rescan) | – | ✓ (zoom, opens on, remember, theme, language) |
| Translations | ✓ 9 languages | – | ✓ same catalogs |
| Zoom | shell scale | terminal font | ✓ Ctrl+= / − / 0, Ctrl+wheel, saved |
| Themes | Omarchy theme | Omarchy / ANSI | 7 choices (below); System follows OS light/dark live |
| Open in terminal UI (`t`) | ✓ | n/a | – |
| Scope / origin / status / transport facets | scope | ✓ (`s`, `O`, `v`, `t`) | – |
| Background rescan, notifications, bar widget | ✓ | – | – |
| Help overlay (`?`) | – | ✓ | ✓ (`?` shortcuts sheet; opt-in key line) |
| Accessibility (screen readers) | ✓ (Qt) | terminal | – (no API in GPUI 0.2.2) |

### Remaining gaps

- **Not checked live on screen yet.** The session was locked during this
  pass, so no screenshots or injected keys were taken (by rule). The build,
  tests, clippy, and launches against a throwaway HOME passed; a manual pass
  of zoom, the search field, sheets, and mouse handling is still due.
- Accessibility: GPUI 0.2.2 exposes no accessibility tree.
- Scope/origin/status/transport facets, background rescan, notifications,
  and "open in terminal UI" are not ported.
- Desktop-only strings (zoom, manage dialog, theme/language settings) are
  English in every language until they are added to the catalogs.
- MCP removal for project-scoped servers works only when the app was
  started in that project (add-mcp edits the current directory), as in the
  TUI.
- Fonts: CJK language names in Settings rely on system font fallback.

## Spike findings (2026-12-07)

Host: Omarchy (Arch), Hyprland on Wayland, AMD GPU with Vulkan, 12 threads,
rustc 1.100.1. Builds used `-j 4`.

**GPUI source: crates.io `gpui = "0.2.2"`.** It is the newest crates.io release
and builds on stable Rust without a git dependency, so the build is reproducible
from the lockfile. A pinned zed-industries/zed git revision was not needed.
0.2.2 lags Zed `main`, so the upgrade path is tracked as a follow-up below.

**Lockfile pin (important):** with the newest dependency versions, the build
fails in `xattr 0.2.3` (pulled in by `gpui_http_client` → `zed-async-tar`).
`libc 0.2.190+` no longer has `ENOATTR` on Linux. `Cargo.lock` therefore pins
`libc 0.2.189`, together with the older releases that allow it: `mio 1.2.4`,
`uuid 1.18.1`, and `getrandom 0.4.0`. Keep `Cargo.lock` committed, and
do not `cargo update` blindly.

| Measure | Result |
| --- | --- |
| Clean debug build (full app, `-j 4`) | 2 min 21 s; debug binary 541 MB; target dir 3.2 GB |
| Clean release build (`-j 4`) | 6 min 06 s |
| Incremental rebuild after an app edit | 2–5 s (debug and release) |
| Release binary size | 29.8 MB, 22.1 MB stripped (the CLI is 2.2 MB) |
| Dynamic libs (Linux) | libxcb, libxkbcommon(-x11), libc/libm/libgcc_s; Vulkan and Wayland are loaded at runtime |
| Startup to first frame (release, warm) | 87–110 ms (first launch after a build: 0.84–1.04 s, cold cache) |
| Scan, in-process (release) | 220–330 ms for 330 records (debug: ~400–550 ms) |
| Process start to populated window (release, warm) | ~345–450 ms |
| First populated frame (layout and paint) | 16–83 ms; the 157-row "All skills" list took 418 ms before virtualization |
| Idle CPU after load | ~0 (2 ticks in 3 s) |

**Rendering on Wayland (Hyprland):** native Wayland window (not XWayland),
Vulkan via Blade, crisp HiDPI text at 1.6× scaling. Tiles like a normal app.
Screenshots of every view match the Omarchy plugin closely (kind and owner tabs
with counts, client chips with logos, owner sections, inspector with the state
pill, Ownership fields, the TO DISABLE card, Read by, Context, Location/Points
to, Connection with the secret warning). GPUI 0.2.2 problems found and worked
around:

1. `TitlebarOptions::title` is ignored on Wayland, so the window had no title.
   Fixed with `window.set_window_title` after open.
2. `img(Image::from_bytes(ImageFormat::Svg, ..))` skips the RGBA→BGRA swap (the
   orange Claude logo came out blue) and rasterizes at 1×. Logos are served
   through an `AssetSource` as `Resource::Embedded` instead, which is correct
   and sharp. The `svg()` element draws a one-color mask, so it is not usable
   for brand logos.
3. `truncate()` (nowrap + ellipsis) caches the text measured before the width
   is known, so long subtitles were clipped without "…". `line_clamp(1)` plus
   `text_ellipsis()` re-measures per width and works.
4. A non-virtualized list of ~150 two-line rows is slow: seconds per frame in a
   debug build (the main thread stays pegged), and 418 ms in release. The list
   uses GPUI's virtualized `list()`/`ListState` (variable heights, owner
   section headers carried inside the row).
5. No text input widget ships in GPUI. Solved in the parity pass with
   `src/input.rs`, adapted from GPUI's own `examples/input.rs`
   (`EntityInputHandler`: caret, selection, clipboard, IME).

**Not verified here:** keyboard navigation was implemented, but no keystrokes
were injected (in the spike or the parity pass); it was checked by launching
with flags (`--kind`, `--owner`, `--open`, `--zoom`). Mouse and key handling
should get a manual pass.

**macOS and Windows (untested here):**

- macOS: GPUI's most mature backend (Metal). Needs an `.app` bundle,
  `Info.plist`, an icon, signing and notarization, and a check of the
  font fallback (`SF Mono`/`Menlo` are in the candidate list) and the
  `~/Library/...` client paths that inventory-core reports.
- Windows: GPUI's newest backend (DirectX 11). `gpui 0.2.2` enables
  `windows-manifest` by default. Needs a build on a Windows runner (MSVC),
  checks of font fallback (`Cascadia Mono`/`Consolas`), path display (`~`
  shortening assumes `/`), and an installer (MSIX or WiX).
- Both: the theme should follow the OS light/dark setting (the Omarchy palette
  only applies on Linux). The libc pin above is Linux-only in effect, but the
  lockfile applies to every platform.

## Proposed follow-up issues

1. **[CROSS-SURFACE] M5 spike on macOS and Windows**: CI matrix (Linux,
   macOS, Windows) building `apps/desktop` in release, with size and
   startup recorded per OS.
2. **[CROSS-SURFACE] Desktop packaging**: `.app` plus notarization, Windows
   installer, Linux desktop entry and PKGBUILD/AppImage, release artifacts.
3. ~~Desktop parity with the plugin~~, ~~dry-run-first manage~~, and ~~a
   real search field~~: done in the parity pass (see the table above);
   remaining gaps are listed there.
4. **[CROSS-SURFACE] Theme**: live reload when the Omarchy theme changes
   (OS light/dark is followed live).
5. **[CROSS-SURFACE] GPUI upgrade path**: track a newer crates.io `gpui` (or a
   pinned Zed rev) that fixes the Wayland title and SVG color issues, and drop
   the libc pin.
6. **[CLI] Structured scan progress**: `ProgressEvent` reports the total only
   inside the `message` string ("3/25"). A `total: Option<usize>` field would
   let surfaces show progress without parsing text.
7. **[CROSS-SURFACE] Accessibility**: no accessibility API was found in
   GPUI 0.2.2. Assess screen reader support before replacing any surface.
