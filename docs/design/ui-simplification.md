# UI simplification: quieter screens, one actions menu, simpler inspector

Status: proposed, 2026-12-09. Covers the desktop app (`apps/desktop`, GPUI), the
Omarchy plugin (`apps/omarchy`, QML) and, where it fits, the TUI. Written
against `main` (a379098) plus the three PRs that merge first: #80
(`feat/plugin-manage`, plugin remove/disable/enable), #83
(`feat/agent-toggles`, per-agent on/off) and #79 (`feat/fix-duplicates`, keep
one copy). Nothing here changes the CLI contract, except the two optional
fields in slice C.

The desktop app is for a general user, not a power user. The inspector shows
**information**. **Actions** go in one menu. Keyboard hints are opt-in.

## Decisions

| # | Decision |
|---|---|
| D1 | Keycaps and the footer key row are **hidden by default**. Settings → Keyboard → "Show keyboard hints" (off) brings them back. "Keyboard shortcuts…" in Settings, or `?`, opens a list of every binding. |
| D2 | Each inspector has one **`⋯` actions button** at the top right. Every secondary action goes in it: update, add to agent, on/off per agent, keep this copy, open folder or file, copy path, remove. The inspector body keeps no action buttons. `.` opens the menu on every surface. |
| D3 | **Remove** is the last item in the menu, set apart, in danger red. It always opens a sheet that asks **where to remove from** (agent or copy) and confirms. The sheet repeats the effect ("also removes 3 skills from Claude Code"). |
| D4 | Agents show as **icons only**, 20 px, with a tooltip naming each one, in the filter bar, list rows and inspector. Hit target 32 px, gap 8 px. "All agents" stays as text. |
| D5 | An agent with the item **off** (#83) shows **faded** (35 % opacity, grayscale). Its tooltip reads "Codex · off". The inspector adds an "Off in Codex" line. |
| D6 | Yes/no and state values become **subtle badges**: green-tinted ✓, muted ✕, amber ⚠. No bare "Yes"/"No" text. |
| D7 | The order stays **alphabetical**. No cheap, honest cross-agent "most used" signal exists (see Agents). |
| D8 | **Claude Desktop** keeps the Claude mark plus a small window badge in the bottom-right corner. Its tooltip reads "Claude Desktop (app)". |
| D9 | Settings scrolls with a **visible scrollbar** and fade edges. It is grouped into Appearance · Start-up · Agents · Keyboard. |
| D10 | Loading uses **skeletons at final size**, with a shimmer and a footer progress line. A rescan keeps the current data on screen: no layout jumps. |
| D11 | In the Add sheet, **the whole agent chip is the toggle**. The selected state is clear: accent border, tinted fill and a 16 px check. |

## Screens: current → proposed

Current state, headless sandbox, demo home, default theme:

| Skill inspector | MCP inspector |
|---|---|
| ![skill](../images/ui-simplification/desktop-skill.png) | ![mcp](../images/ui-simplification/desktop-mcp.png) |
| **Add sheet** | **Settings, short window (1100×560)** |
| ![add](../images/ui-simplification/desktop-add.png) | ![settings](../images/ui-simplification/desktop-settings-short.png) |

After the merges, the inspector also has: per-agent on/off on the Read-by chips
(#83), Update and Remove… buttons plus a "Removing X also removes…" line (#80),
Disable/Enable on plugins (#80), and "Keep this one `S`" beside each copy's
location (#79). See `docs/images/{agent-toggles,plugin-manage,dedupe}/` once
they merge.

### Header and filter bar

| Current | Proposed |
|---|---|
| Kind tabs · owner tabs · a row of agent chips with icon and name ("Claude Code", "Cursor / Grok Build" …) | The same tabs. The agent row shows icons only with tooltips (D4). The selected agent gets an accent underline and a tinted circle. "All agents" stays as text. The row has a fixed height, so it never wraps. |
| Search placeholder ends in a `/` keycap | `/` appears only when hints are on |

### Inventory list rows

| Current | Proposed |
|---|---|
| `● name` · `×2 ≠` · `disabled` text · icon stack · description, or `~/path — description` for duplicates | `● name`. On the right: a status badge only when it adds something: **Off** (muted), **2 copies ≠** (amber), ⚠ secret (amber). Then the agent icons (16 px, gap 6, faded when off, D5). The second line is unchanged. |
| `×2` when the copies are identical | Dropped from the row. Identical mounts are not news; the inspector still says "2 copies (same)". |

### Inspector: shared layout

```
name                                                        [⋯]
Skill · Global · v1.4                                   ● Active
One-line description (two lines max, then "More")

[✳] [◐] [◆] [◌]  [+]        ← agents that read it; faded = off; + = add to agent
Off in Codex                ← only when something is off

Source       You · skills CLI · mattpocock/skills
Updated      3 days ago                      (needs slice C)
Context      ~15 tokens always · ~45 when used
Copies       ⚠ 2 copies, contents differ
Location     ~/.agents/skills/grill-me/SKILL.md          (click copies)
```

- There are no section headings ("OWNERSHIP", "CLIENTS") for fewer than three
  rows. Labels are muted and values regular. Only rows with a value appear.
- The `+` at the end of the agents row is the old "Add to" row. It opens the
  agent picker (link).
- Clicking an agent icon opens a small popover: "Codex · On · [Turn off]" and
  why it reads the item ("via the shared ~/.agents folder"). This replaces the
  #83 chip toggles and the "Via" row.
- When no command can change something, the "TO DISABLE" instruction card
  moves out of the body. It becomes a menu item, "How to turn it off…", that
  shows the instruction with Copy. When commands exist, it is gone (agreed in
  the #80 review).

### Information per kind

**Skill**

| Show (in this order) | Cut | Add |
|---|---|---|
| name, kind · scope · version, state badge | "Installed by / Can disable / Can remove" rows: the menu already shows what is possible | `Updated`: the skills-CLI lock has `updatedAt`, which the snapshot drops (slice C) |
| description | the "TO DISABLE" card (D2 above) | `version` in the subtitle: already in the snapshot, not shown today |
| agents row + "Off in …" | the "Manage / Add to" row (it becomes `+`) | the lock hash status as a badge: ✓ "matches source" / ⚠ "edited locally" |
| Source: `You · skills CLI · owner/repo` (merges Installed by and Source) | the "Via" row (it moves into the agent popover) | |
| Context cost | the path-action buttons (they move to the menu) | |
| Copies: only when > 1. "2 copies (same)" or ⚠ "contents differ"; clicking lists them in a sheet with "Keep this one" | the "Keep this one `S`" link next to the location (it moves to the menu or the copies sheet) | |
| Location (one line, click copies) | | |

**MCP server**

| Show | Cut | Add |
|---|---|---|
| name, `MCP server · stdio · Global`, state badge | the "Can disable: Unknown: this client does not record an on/off switch" sentence: hide the menu item instead | ⚠ "Secret in config" badge under the title, only when `hasSecretRisk` |
| agents row (usually one) | the Transport row (it is in the subtitle) | Env / header / query keys as chips. When there are more than 4: "6 env keys ▸", which expands. Values are never shown. |
| Command or URL (endpoint, monospace, one line, ellipsis, full text in a tooltip) | "Controlled in" (it equals Location for MCP) | |
| Source: `You` / `Plugin superpowers` (link) / `Built-in` | the CONNECTION heading | |
| Location (config file) | | |

**Plugin**

| Show | Cut | Add |
|---|---|---|
| name, `Plugin · Claude Code · v2.1`, state badge (✓ Enabled / ✕ Disabled) | the "TO DISABLE" card when Disable/Enable exist | — |
| description | the "Removing X also removes …" line in the body (it moves into the Remove sheet) | |
| Contents: "3 skills · 1 MCP server" plus chips that link to each item | the Can disable / Can remove rows | |
| agents row | | |
| Source: marketplace name (+ `source` when it is not the marketplace) | | |
| Location | | |

**Catalog**: name, owner, plugin count with chips, ✓ Registered / ✓ Loaded
badges, source, location. **Issue**: severity badge, message, fix (with
Copy), path. Neither has editable state; their menus hold only Open and Copy.

### The `⋯` menu, per kind

Items appear only when they apply (snapshot evidence: `manageActions`,
`toggleFor`, `canKeep`, `canRemove`, `installedBy`). Shortcuts show on the
right only when hints are on. The groups are split by separators.

| Kind | Group 1: change | Group 2: open | Group 3: danger |
|---|---|---|---|
| Skill | Update (skills-CLI owned) · Add to agent… (link) · Turn on/off for an agent… (`toggleFor`) · Keep this copy… (`canKeep`) · How to turn it off… (only when no command) | Open folder · Open file · Copy path | **Remove…** (red) |
| MCP server | Turn on/off for an agent… (`toggleFor`) · How to turn it off… (only when no command) | Open config file · Copy path · Copy command/URL | **Remove…** (red, when `canRemove` = yes) |
| Plugin | Disable / Enable (only the one that applies, `manageActions`) · How to … (only when no command) | Open folder · Copy path | **Remove…** (red, `manageActions` ∋ remove) |
| Catalog / Issue | — | Open file · Copy path · (Issue) Copy fix | — |

"Turn on/off for an agent…" opens a small sheet with one row per agent in
`toggleFor` (icon, name, switch). Each flip goes through the existing
plan → confirm flow.

### Remove: choose where

The Remove sheet lists the places the item lives, one row each, with a
checkbox and the method that will be used:

```
Remove grill-me
  ☑ [✳] Claude Code   ~/.claude/skills/grill-me     link — unlink only
  ☐ [◐] Codex         via ~/.agents/skills          skills CLI — removes for every agent reading this folder
  ☐ [◆] Cursor        (same folder as Codex)
  —  [◌] Gemini       can't remove here: Gemini's own /extensions menu
                                               [Cancel]  [Remove from 1 place]  (red)
```

- Each row maps to an existing command: `unlink --from` for a symlink,
  `skills remove` for a skills-CLI install, `mcp remove --agent` for MCP,
  `manage plugin remove` for a plugin. Rows that share one folder are checked
  together, and the sheet says so.
- A reversible alternative sits right in the sheet: "Only turn it off for
  Codex instead" when `toggleFor` has that agent.
- Removing one diverged copy that no tool owns has no command yet. That row is
  disabled with a reason. Slice C proposes `manage skills remove --from`.
- Then the existing plan view and confirm run. The confirm button is red.

### Add sheet

| Current | Proposed |
|---|---|
| Agent chips with a 9 px `☑` glyph before the icon | The whole chip (36 px tall) toggles. **Selected**: accent 1.5 px border, 12 % accent fill, a 16 px ✓ in a circle at the leading edge. **Unselected**: neutral border, muted label, empty 16 px circle. Space or click toggles. "Select all · None" sits as quiet links after "Install for". |
| `Review the plan ↵` · `Check for updates K` · `Update all A` side by side | The primary filled button is "Review the plan". "Check for updates" and "Update all skills" become quiet text buttons on the left of the footer, since they are not "Add". |
| "Tab next field · Space toggles…" hint line | Shown only when hints are on |

### Settings

- The body is scrollable, with a visible thin scrollbar whenever content
  overflows. 16 px fade masks top and bottom show that more is there. The
  title and close stay sticky.
- Groups: **Appearance** (Theme, Zoom, Language), **Start-up** (Opens on, Owner
  group, Remember search), **Agents** (Agents shown, icon chips with the new
  selected state), **Keyboard** ("Show keyboard hints" switch, off by default;
  "Keyboard shortcuts…" opens the bindings list).
- The bindings list is a read-only table, grouped Browse / Filter / Act /
  Window. It comes from the same table the key handler uses, so it cannot
  drift.
- The `Ctrl = − 0` keycap next to Zoom becomes a tooltip.

### Loading states

| State | Proposed |
|---|---|
| First scan, no data | The real chrome renders at once (tabs with skeleton counts). The list shows 8 skeleton rows at the exact row height (name bar, description bar, 3 icon dots). The inspector shows a title bar and 3 lines. A 1.2 s shimmer sweeps them, or an opacity pulse under reduced motion. The footer reads "Reading 12 of 40 sources", with an indeterminate bar. |
| Rescan with data | The data stays. The footer shows a spinner, the step and the count. Results are applied in place, keeping the selection and the scroll position. No empty state flashes. |
| Inspector async parts (effective view, context) | The row height is reserved, with a skeleton line until the value arrives |
| Manage run | The existing step list (plan → run → rescan → done/failed), with a spinner on the current step |
| Scan failed | The empty state with the error and Retry; partial results stay listed with a warning banner |

## Agents

- **Claude Code vs Claude Desktop.** They are separate clients with separate
  files. Claude Desktop reads only MCP servers from
  `~/.config/Claude/claude_desktop_config.json`. Claude Code reads skills,
  plugins and MCP from `~/.claude*`. Both map to `claude.svg`
  (`logos.rs:37`, `InventoryModel.qml`). They must stay separate, because an
  MCP server in one is not in the other. Tell them apart with D8: same mark,
  plus a window badge for Desktop, and full names in tooltips.
- **"Most used".** Claude Code alone records usage, in `~/.claude.json`
  (`skillUsage` and `pluginUsage`: `usageCount`, `lastUsedAt`), and the format
  is undocumented. No other agent records usage. Counting session folders per
  agent would mean reading private history, unbounded. So no honest
  cross-agent order exists: keep alphabetical. **Option:** show "Last used in
  Claude Code · 3 days ago" on Claude skills (CLI field plus an ADR; open
  question Q2).
- "Cursor / Grok Build" (filter bar) vs "Cursor" (Settings) is the same client
  labelled two ways. Use one label. Tooltips make the longer one affordable.

## Per surface

- **Desktop (GPUI).** Use `.tooltip()` for the icon tooltips. The menu is an
  anchored popover overlay. The shimmer uses `with_animation`. `keycap()`
  calls go through one `hint(key)` helper that returns nothing while hints are
  off.
- **Omarchy plugin (QML).** The panel is keyboard-first, but it follows the
  same default (hints off, Q1). Use `ToolTip` on `AgentIcon`, a `Popup` for the
  menu, and `ScrollBar.vertical.policy: AsNeeded`, visible on overflow, on the
  Settings `Flickable`. The footer `KeyCap` repeater shows only when hints are
  on. Keep the panel width: icon-only chips free about 40 % of the filter row.
- **TUI.** It keeps all its direct keys and its help. It adopts the
  information hierarchy (the same rows, order and cuts as above), `·` badges
  as `✓`/`✕`/`⚠` glyphs, faded agents as dim style, and `.` for an actions
  menu listing the same items with their keys. Remove gets the same
  "where" list. It keeps two-letter agent codes; icons do not apply.

## Implementation plan

Line numbers move after the merges. Re-read the files on `main` first. Slice 0
lands first; the rest run in parallel, with disjoint files, and the
coordinator integrates.

| Slice | Owns (only these files) | Does |
|---|---|---|
| **0 Scaffold** (first, small) | `apps/desktop/i18n/*.json`, `apps/omarchy/i18n/*.json`, `apps/desktop/src/settings.rs`, `apps/omarchy/Settings.js`, `apps/omarchy/Panel.qml`, new `apps/desktop/src/app/widgets.rs`, new `apps/omarchy/{Badge,AgentIcon}.qml`, the `Overlay` enum and `.`/`?` keys in `apps/desktop/src/app.rs` | All new strings for every slice. The `show_key_hints` setting (default false). `badge()`, `agent_icon()` (tooltip, faded, Desktop badge) and `hint()` helpers. Empty `Overlay::{Actions, Remove, Shortcuts, Toggles}` variants. Plugin sheet wiring in Panel.qml. |
| **A Desktop chrome** | `apps/desktop/src/app.rs` (header, client chips, rows, footer, empty and loading states), new `app/skeleton.rs` | D4, D5 in rows, list badges, footer hints, D10 skeletons and in-place rescan |
| **B Desktop inspector + menu** | `apps/desktop/src/app/inspector.rs`, new `app/menu.rs` | The new hierarchy per kind, the agents row with popover, the `⋯` menu |
| **D Desktop sheets** | `apps/desktop/src/app/overlays.rs`, new `app/remove_sheet.rs` | Settings scroll and groups, the shortcuts list, Add chips (D11), the Remove-where sheet, the toggles sheet |
| **E Plugin chrome** | `InventoryHeader.qml`, `InventoryList.qml`, `InventorySurface.qml`, `ClientLogoStack.qml` | The same as A |
| **F Plugin inspector + menu** | `InventoryDetail.qml`, `InventoryField.qml`, `PathActions.qml`, new `ActionsMenu.qml` | The same as B |
| **G Plugin sheets** | `AddSheet.qml`, `SettingsSheet.qml`, new `RemoveSheet.qml`, new `TogglesSheet.qml` | The same as D |
| **H TUI** | `crates/skills-mcp-tui/src/{ui.rs,app.rs}`, new `menu.rs`, its snapshots | The TUI notes above |
| **C CLI** (optional, independent) | `crates/inventory-core/src/{scanner.rs,model.rs}`, schema, `crates/skills-mcp-cli/src/manage/*`, `docs/cli.md` | `lockfileProvenance.updatedAt`/`installedAt`. `manage skills remove NAME --from CLIENT`, which routes to unlink or to `skills remove --agent`. Surfaces show "Updated" only when the field exists. |

Each slice is verified with tests plus headless-sandbox captures of its own
screens, default theme only. The coordinator runs the full gate and refreshes
the local installs after the merge.

## Open questions for Miguel

1. **Q1:** Should keyboard hints be off by default in the Omarchy plugin too,
   or on there only, since its panels are keyboard-driven? This spec says off
   everywhere for consistency.
2. **Q2:** Show "Last used in Claude Code" from Claude's undocumented
   `skillUsage`? It is Claude-only, so it is not used for ordering.
3. **Q3:** Remove-where for a diverged copy that no tool owns: add
   `manage skills remove --from` (slice C), or leave that row disabled with
   "delete the folder yourself" plus Open folder?
4. **Q4:** "Check for updates" and "Update all skills" sit in the Add footer as
   quiet buttons. Do they belong somewhere else (a header overflow), or is
   that fine?
