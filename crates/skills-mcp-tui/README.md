# Loadglass TUI

The TUI is a cross-platform Ratatui frontend for the sanitized v3 snapshot.
It invokes `loadglass` once per refresh, consumes JSON plus JSONL
progress, and keeps filtering/rendering logic local to the terminal process.

## Run

```sh
cargo run -p loadglass-tui -- --cli loadglass
```

Install a release build into Cargo's user bin directory with:

```sh
cargo install --path crates/skills-mcp-tui --locked
loadglass-tui --cli loadglass
```

Use a saved snapshot without scanning:

```sh
cargo run -p loadglass-tui -- \
  --cli "$HOME/.local/bin/loadglass" \
  --input snapshot.json
```

## Launch focused on a record

The Omarchy plugin (or any launcher) can open the TUI on a specific view:

```sh
loadglass-tui --kind mcp --owner plugin --search github --select github
```

| Flag | Values | Default |
| --- | --- | --- |
| `--kind` | `skill`, `mcp`, `plugin` | `skill` |
| `--owner` | `mine` (Yours), `plugin` (From plugins), `harness` (Built-in), `distro`, `unknown` (Other), `inactive`, `all`; tab labels such as `Yours` or `Built-in` are accepted too | `mine` |
| `--search` | Any text; applied as the initial search | empty |
| `--select` | A record id (any location id of a grouped skill) or a name | none |

`--select` is applied once, after the first snapshot loads. If the requested
owner tab or search hides the record, the TUI switches to the record's own owner
tab and clears the search; if nothing matches, the status line says so.

## Layout

The screen follows the Omarchy plugin: one theme background everywhere,
rounded hairline boxes for the search field and buttons, raised fills for
the selected tab, chips, keycaps, and cards (see Themes below).

- **Header**: `◒ Loadglass` (the porthole mark), a rounded search field
  (`⌕ Search names, descriptions, paths…   /`), and `+ Add` / `Rescan` buttons (`Rescan`
  turns into a spinner while scanning). Below 30 rows the header is one row.
- **Kind tabs**: Skills / MCP / Plugins / Catalogs / Issues with counts
  (`←→`, `Tab`, `1`–`5`, or a click); the selected tab is one pill, bold on
  the accent tint (reversed without a theme), with no underline; the
  selected client chip uses the same state. While a search or facet hides records, counts
  read `matches/total` (`Skills 0/21`).
- **Owner tabs** on owned kinds: Yours / From plugins / Built-in / Distro /
  Other / Inactive / All with counts; groups with no records are hidden
  except Yours and All (`o`/`i` forward, `I` back, or a click), right-aligned
  on the kind tabs' row when they fit, else on the next row, left-aligned
  under the kinds. The TUI opens on Skills + Yours.
- **Client bar**: `All clients` and one chip per installed client (logo and
  name, or the logo only when the row is narrow); a click filters by that
  client (like `c`), a second click clears it. Other facets show on the
  right with `x clears`.
- **List**: two lines per record, the name and the description below it
  (spaced out on tall terminals); plugins take one line each (see Plugins
  below). A state mark (`●` loaded, `○` disabled, `◌`
  inactive or not loaded), the name, then right-aligned columns and client
  logos (at most four plus `+N`). The columns use
  the glossary shared with the Omarchy panel and appear only when something
  is notable: the state word (`inactive`, `not loaded` with a
  client facet, `shadowed`, `✕ off` for a disabled record; loaded records have none,
  and the Inactive tab does not repeat `inactive`), the warning (`⚠ secret`
  in the warning colour, never shared with `✕ off`), and `N copies ≠` when
  same-named copies differ (those rows also show the folder each copy lives
  in; identical copies and links are not marked in the list). An agent that
  has the record turned off shows its logo faded. Logos are the plugin's SVGs as
  real images in Kitty, Ghostty and Sixel terminals such as foot, or Nerd Font
  marks on Omarchy (see Client logos). Otherwise they are two-letter badges in a stable colour per client (`CL`, `CX`, `CP`…;
  Claude orange). The selected record is a full-width `selection`-coloured
  bar with a thin accent `▎` on its left edge. On All, group headers
  (`INSTALLED BY YOU`…) separate the owner groups.
- **Inspector**: information only, in the order the desktop app and the
  plugin use (docs/design/ui-simplification.md). The name; a state badge
  (`✓ Active`, `✕ Disabled`, a pill in a theme) with `Skill · Global · v1.4`
  (`MCP server · stdio · Global`, `Plugin · Claude Code · v2.1`); `⚠ Secret
  in config (value hidden)` for an MCP server with a literal secret; the
  description. Then label/value rows, each only when it has a value, with
  no section headings: `Read by` (installed clients that read the record,
  as logo + name chips; a reader with the record off is dimmed in place,
  and `Off in Codex` follows), `Placed for: X (not installed)`, `For
  <client>` (the effective view below), `Command` and `Env keys` for a stdio
  MCP server, `URL` and `Keys` (header and query names) for an HTTP one
  (names only, never values), `Contents` for plugins, `Source` (who put
  it here and where from: `You · skills CLI · acme/skills  ✓ matches
  source`, `⚠ edited locally` when the folder differs from the lock hash,
  `Plugin github`, `Codex, built in`), `Context` (`~N tokens always · ~M
  when used`), `Copies` (only when there are several: `2 copies (same)` or
  `⚠ 2 copies, contents differ`), and `Location` (or the file several links
  point to, then `Linked from`; copies that are separate folders are listed
  under `Locations`). Actions are in the `.` menu.
  Paths use `~` for the scanned home, `<project>/…` for scanned workspaces,
  and shorten long hash folders in plugin caches to `3f9a1c…e2d0`; MCP
  commands, scan steps, fix hints, and messages also show the home as `~`.
- **Actions menu** (`.`): every action the selected record offers, grouped
  change (Update, Add to agent…, Turn on or off for an agent… or a plugin's
  Disable/Enable, Keep this copy, link the others…, How to turn it off…
  when no command can: the instruction and the file to edit, `y` copies
  it), open (Go to
  plugin, Open folder or config file, Copy path), then danger in red
  (Unlink from agent…, Remove…). Each item shows its direct key, which
  still works without the menu; `↑↓` and `Enter`, or the key, run it.
- **Remove** (`D`) on a skill asks where when there is more than one
  place: `Unlink from Claude Code` for a link you made (the folder stays),
  `Remove for every agent (skills CLI)` for a skills-CLI install, and the
  reversible `Only turn off for Codex`, which is preselected; removals are
  red. One place runs as before. A skill that is only linked lists
  `Unlink from agent…` once in the menu, not also `Remove…`.
- **Footer**: the scan time on the left (`Scanned HH:MM`, amber after a
  partial, cancelled or timed-out scan, red after a failed one; the latest
  message first) and a few keycaps for the current context on the right,
  ending in `? keys` (`. actions` stands for every action of the selection;
  `?` opens the full keymap). Counts such as "N shown" are gone: the tabs
  already count, and the inspector shows each skill's context estimate.
- **Rescan overlay**: a rescan shows a bottom-right box with a turning
  spinner, `Scanning…`, the current step (`Step 12 of 40 · ~/.claude/skills`),
  a sliding progress bar and `Esc cancel`, over the list it keeps showing. A
  failed rescan shows the error there with `r rescan` and `Esc dismiss`.
  The first scan stays in the middle of the screen, with `Esc cancel scan`
  in the footer.
- **Overlays** (help, views, actions menu, pickers, add forms) are raised sheets with
  an accent border; the page behind them fades.

Empty lists explain themselves, centred with a glyph, a headline, and hints:
scanning (spinner, `Step 3 of 40 · ~/.claude/skills` shown only here, and a
sliding progress bar), a failed scan (with the error and what
to do), a search or facet with no match, naming it (`Nothing matches “x”
for Claude Code.` with `x clears filters`, and `Found elsewhere: 2 skills.`
when it matches another kind or owner group), an empty Issues tab (`No
issues · The last scan parsed every config.`), or an empty owner group.
With nothing selected the inspector says `Select a record to see who
installed it and how to turn it off.`

### Effective view

Choosing a client with `c` shows what that client actually loads, using the
same rules as `loadglass ls --for <client>`: workspace beats
global, the client's own folder beats the shared `~/.agents` root, disabled
and stale copies never load, and the rest are shadowed by the winner. Rows
are badged `shadowed` / `not loaded` / `✕ off`, the inspector says
`For Claude Code  Loaded · from the shared ~/.agents root` (or `Shadowed by
…`, `Disabled: …`). The resolver
lives in `src/effective.rs`; the CLI keeps its copy private to its binary, so
the TUI test mirrors the CLI test case for case.

### Plugins and their contents

Plugins are containers (ADR-019); the kind tabs stay primary. A plugin row
is one line, as in the desktop app: the name, `2 skills  1 MCP` (zero counts
left out), then the agents' logos. Nothing is nested under it. The
inspector's `Contents` row has the CLI's summary (`7 skills · 1 MCP server ·
LSP servers · commands`), then a list of the plugin's skills and MCP servers
under `SKILLS` and `MCP SERVERS`. `→` or `Enter` moves into that list (on a
narrow terminal, once the plugin's details are open), `↑↓` move within it
and the inspector scrolls to keep the cursor in view, and `Enter` (or a
click) shows that entry's details in the inspector's place. `Esc` (or `←`)
goes back one step each time: the entry, the list, the plugin. `Space` on a
skill in the list opens the reader. A skill or MCP server that came with a
plugin shows `Source  Plugin <plugin>`, and `p` (or `Go to plugin` in the
`.` menu) jumps to that plugin (switching to the Plugins tab and the
plugin's owner group). Relationships come only from `control.pluginId`,
never from matching names.

### Skill reader

`Space` on a skill opens its files in the inspector's place; from 120
columns the list stays beside it, below that it takes the whole width.
`Esc` (or `Space`) closes it. The reader goes through the core's bounded,
read-only reader (`inventory_core::reader`, the same code as `loadglass
files` / `loadglass read`) in-process: it opens the skill's installed folder
(a real folder before a link to one, like the CLI), lists at most 2,000
entries without following links, and reads each file on a worker thread
with a spinner meanwhile.

- It opens `SKILL.md`. A folder without one is shown as an invalid skill,
  with the core's message and what to do.
- A file column (from 100 columns) lists the folder, `SKILL.md` first,
  folders with a `/`, links with `↪` (a link outside the folder is listed,
  muted, never opened). Narrower terminals show `File 1 of 3` and `f`
  opens a picker. `[` and `]` go to the previous and next file.
- Markdown is styled: headings without their `#`s, `•` bullets, quotes with
  a bar, and fenced code in a box with the core's token colours. Code gets
  line numbers and token colours (keywords, strings, comments, functions…
  mapped to the theme; modifiers only under `NO_COLOR`).
- Images and binary files show their type, size and dimensions, and `e`
  opens them in the default app. A file over 512 KB says it shows only the
  first 512 KB; over 20 MB it is never opened.
- Secrets are always masked (`***`, in the warning colour) with a notice;
  the TUI never asks the core to reveal them.

### Narrow terminals

Below 100 columns one panel shows at a time: the list, then `Enter` opens
the record full screen (`↑↓` scroll, `Esc` back; changing kind or owner
goes back to the list too). The reader takes the whole width below 120
columns. 80x24 stays usable.

### Themes

On Omarchy the TUI reads the current theme's
`$XDG_STATE_HOME/omarchy/current/theme/colors.toml` (default
`~/.local/state/omarchy/current/theme/colors.toml`), the same palette the
plugin uses, and paints the whole screen in truecolor: `background`
everywhere, `dark_background` inside the search field, `lighter_background`
for cards, keycaps, the selected tab, and overlays, `selection` for the
selected row, an accent tint for the state pill and the selected client
chip, `accent`, `muted`, `foreground`, and `red` / `yellow` / `orange` for
errors, warnings, and Claude. The file must be under 64 KiB, and invalid
colour values fall back to related keys. It is checked about once a second,
so switching the Omarchy theme repaints the running TUI.

Truecolor terminals without that file (`COLORTERM=truecolor`, Kitty,
Ghostty, WezTerm, iTerm2) get a built-in palette in the default Omarchy
style. Otherwise, or with `--theme ansi` (also `SMV_TUI_THEME=ansi`), the
TUI uses only the terminal's ANSI slots (accent cyan, warnings yellow,
errors red, muted dark gray) and paints no backgrounds, so it follows the
terminal theme. `NO_COLOR` always wins and leaves only bold, dim, and
reverse. In Kitty and Ghostty keycaps and pills get rounded ends.

### Client logos

The client logos in `apps/omarchy/assets/clients/` are embedded in the
binary and rasterised with resvg at the terminal's cell size, as a round chip
in the theme background like the plugin. At start the TUI asks the terminal
which graphics it shows. It sends a Kitty graphics query and a
device-attributes request in one round trip, and waits half a second at
most. It never asks inside tmux or screen.

- **Kitty graphics** (Kitty, Ghostty): the logos are sent once as virtual
  placements, and the screen shows them through Unicode placeholder cells,
  so they redraw and scroll like text.
- **Sixel** (foot, Omarchy's default terminal, plus WezTerm, Konsole and
  others): the device-attributes reply lists `4`. The UI draws the same
  placeholder cells, and the terminal backend writes each logo's first cell
  as Sixel data. Each logo is encoded once per cell size and background
  colour. Each image is exactly one cell high, and the terminal crops its last
  Sixel band there, so nothing spills into the row below.
- **No graphics** (Alacritty, tmux): on Omarchy, which sets a Nerd Font in
  every terminal it ships, logos are Nerd Font marks in the client's colour
  (Claude, Codex, Copilot, VS Code, Junie). Other clients get two-letter
  badges. Outside Omarchy every client gets a badge, because a terminal
  cannot report its font.

A client that has the item turned off shows its logo faded: a dimmed image,
a dim Nerd Font mark, or a muted badge.

`LOADGLASS_TUI_LOGOS=auto|kitty|sixel|glyphs|badges` overrides the choice.
Any other value is ignored. The older `SMV_TUI_IMAGES` then applies: `0`
means badges, and `1` asks the terminal even inside tmux. With neither set,
the TUI uses auto. Without a truecolor theme, under `NO_COLOR`, and
in tests, logos are badges. Images are freed on exit.

### Mouse

Clicks select rows, kind and owner tabs, client chips, `x clears`, the
search field, and the `+ Add` (skill, or MCP server on the MCP tab) and
`Rescan` buttons. The wheel moves the selection over the list (and scrolls
the full-screen inspector on narrow terminals); a second click on the
selected row opens that inspector. A click outside help or the views menu
closes it; forms and pickers keep keyboard-only input. The terminal is
restored on exit and on a panic.

### Update or remove skills

For skills the [skills CLI](https://github.com/vercel-labs/skills) installed
(`control.installer == "skills"`), `u` updates and `D` removes, like the
plugin's inspector buttons. The TUI leaves the alternate screen and runs
`loadglass manage skills update|remove NAME` (plus `--global`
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
| `Enter`, `Esc` | Details (narrow terminals); on Plugins, the contents list and an entry; Esc goes back |
| `Space` | Read the selected skill's files (`[` `]` file, `f` file picker, `e` open, `Esc` close) |
| `p` | Jump from a skill or MCP server to its plugin |
| `/`, `C`, `Esc` | Search; clear search; Esc closes an overlay, cancels a scan, or clears the search |
| `c` `s` `O` `v` `t`, `x` | Client, scope, origin, status, transport facets; clear facets |
| `y`, `e` | Copy / open the selected source path (argv/stdin only) |
| `u`, `D` | Update / remove a skill the skills CLI installed; `D` also removes an MCP server you added (dry run, then asks) |
| `T`, `D` on a plugin | Disable or enable / remove it with the agent's own command (`loadglass manage plugin …`, dry run, then asks); agents with no command (Cursor) show steps in the inspector instead |
| `L`, `U` | Link the skill into another installed client; unlink a skill you linked |
| `T` | Turn the skill or MCP server off, or back on, for one agent in that agent's own config (`manage skills\|mcp disable\|enable NAME --client C`; asks which agent when several have a switch; plugin contents point at the plugin) |
| `a`, `M` | Add skill (install from a source); add MCP (form with client checkboxes) |
| `K`, `A` | Check skills for updates; update all global skills |
| `r` | Rescan |
| `g`, `?`, `q` | Other views, help, quit |
| Click, wheel | Select rows, tabs, client chips, buttons; move the selection |

Apart from the confirmed manage actions, the TUI is read-only; it never
executes discovered MCP commands or contacts endpoints. The default CLI name is resolved through `PATH`; pass `--cli` for
a nonstandard install such as `$HOME/.local/bin/loadglass`.
Ratatui 0.29 is used because it supports the repository's Rust 1.85 minimum.
The TUI does not require a graphical desktop, Omarchy, or the macOS app.

## Tests

`cargo test -p loadglass-tui` renders the list, inspector, help
overlay, empty search, scanning and rescan states, the plugins page and its
contents, and the reader (Markdown, code, an invalid skill) into a
`TestBackend` at 160x45 and 80x24 and compares them with `snapshots/*.txt` (logos are always badges
there), and checks theme parsing and fallback, keycaps, mouse hit-testing,
and logo placeholders. After an intended change,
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
