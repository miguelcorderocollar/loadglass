# Architecture decisions

## ADR-001: Read-only inventory before management

Status: accepted.

The first release discovers, parses, compares, explains, and exports. It does not install, edit, remove, enable, disable, migrate, or relink source configuration.

Why:

- Client formats and precedence differ.
- Lossless editing of JSONC/TOML plus plugin-managed state is a separate problem.
- MCP definitions and skill scripts can execute arbitrary code.
- A trustworthy inventory is useful on its own and creates the test corpus needed for safe management later.

## ADR-002: Adapter-driven discovery and resolution

Status: accepted.

Each client owns path discovery, parsing mappings, precedence, merge/replacement semantics, trust interpretation, and documentation metadata through a stable adapter contract.

The shared domain model does not hardcode one universal scope order.

## ADR-003: Preserve occurrences, derive effective state

Status: accepted.

The app stores every parsed occurrence. Deduplicated definitions and effective winners are derived and always link back to evidence.

This supports auditing, conflict explanation, symlink grouping, and future client behavior changes without rescanning raw source merely to recover discarded data.

## ADR-004: No discovered command or endpoint runs during scanning

Status: accepted.

Filesystem discovery and parsing cannot call an execution interface. Optional MCP probing is a separate post-MVP module requiring explicit consent.

## ADR-005: Secret-free persistent index

Status: accepted.

Secret values are replaced with typed placeholders at the parser boundary. The app does not persist raw config bodies, environment values, header values, URL query values, or OAuth credentials.

## ADR-006: Known global paths plus configurable Developer-root workspace discovery

Status: accepted.

Global known paths are scanned automatically. The app also scans Git repositories below `~/Developer` when the Discovery setting is enabled, which is the default when that folder exists. Users can turn the scan off or add explicit workspaces. Discovered repository sources retain `Workspace` scope and are read-only.

## ADR-007: Matrix before graph

Status: accepted.

The comparison matrix is the first visualization because its correctness, performance, keyboard behavior, and accessibility can be verified directly. A deterministic relationship graph follows once domain resolution is stable.

## ADR-008: Developer ID, non-sandboxed first beta

Status: proposed; confirm before packaging.

Scanning multiple clients’ user configuration roots is materially simpler outside App Sandbox. The app remains read-only and follows least-privilege source rules. An App Store/sandboxed edition would need explicit directory selection, security-scoped bookmarks, and possibly a helper architecture.

Before confirming:

- test all required paths under hardened runtime;
- document privacy expectations;
- decide whether Mac App Store distribution is a product requirement;
- confirm that no entitlement/helper is needed for ordinary user-readable config.

## ADR-009: Dependency-free parser boundary for static inventory

Status: accepted for the current release scope.

Swift has strong JSON support but client files also use JSONC, TOML, and YAML frontmatter. The current release keeps a dependency-free, bounded parser boundary because it only needs normalized read-only evidence:

- source-range diagnostics and lossless syntax-tree editing are deferred;
- unknown fields are ignored or redacted at the normalized boundary;
- malformed-input behavior and JSONC comments/trailing commas are covered by fixtures;
- bounded reads keep large-file behavior explicit;
- Foundation types avoid transitive dependency and concurrency risk.

If lossless editing or source-range diagnostics enter scope, revisit this decision before adding a parser dependency.

## ADR-010: Sanitized cache technology

Status: accepted.

The first cache uses a compact versioned JSON snapshot plus source fingerprint records behind `InventoryCachePersisting`. It lives in the app-owned Application Support directory, restores only normalized/redacted values, and can be cleared exactly by the app. The source records retain file metadata and content hashes but never raw file contents.

Decision criteria:

- deterministic migration/testing;
- easy cache deletion/rebuild;
- query speed for matrix/search;
- no accidental raw-value persistence;
- stable background-actor behavior.

The repository remains replaceable if query scale later justifies SQLite or SwiftData; the current cache is intentionally simple and rebuildable.

## ADR-011: Client CLI introspection is optional evidence, not a dependency

Status: accepted.

The app should work when Node, `npx`, or a particular client CLI is absent. Structured CLI output may be used in development tests or explicit runtime verification, but production static inventory comes from documented sources and adapters.

## ADR-012: Runtime state expires

Status: accepted for future probe work.

Connection/capability observations are timestamped evidence and become stale. They do not overwrite static definitions, and a failed probe does not mean the configuration should be deleted.

## ADR-013: First review build uses dependency-free SwiftPM discovery

Status: superseded. The SwiftUI app was removed from the repository; the Rust CLI, desktop (GPUI), TUI, and Omarchy plugin are the surfaces. Kept as history.

The first executable was a native SwiftPM macOS app named `SkillsMCPVisualizer` with bundle identifier `com.skillsmcpvisualizer.app`, targeting macOS 14+. It uses Foundation, SwiftUI, Observation, and OSLog only. Swift 6 strict concurrency checking is enabled by the package toolchain.

The scanner reads known global and explicit-workspace locations for Codex, Claude Code, GitHub Copilot, VS Code, Cursor, and OpenCode. It recognizes `SKILL.md` frontmatter plus JSON, JSONC, and a deliberately limited TOML MCP subset. It does not execute commands or make network requests. The review build now includes representative parser fixtures, environment overrides, client-specific static precedence, adapter loadability diagnostics, and sanitized deterministic fingerprints; it still labels its role as inventory rather than authoritative runtime state.

## ADR-015: Marketplace refresh is a separate opt-in catalog reader

Status: accepted.

Local scanning remains offline. A separate catalog service can be enabled explicitly from Settings to fetch only registered `marketplace.json` metadata. Public URL/GitHub sources use read-only HTTP; private GitHub sources use `gh api` only when the user selects an already-active `gh` account. Account discovery uses `gh auth status --json hosts`, and the app never reads or persists a token, changes `gh` authentication state, clones a repository, installs a package, or executes plugin code. Refreshed catalog entries are merged into the sanitized snapshot as catalog-only evidence.

## ADR-014: Skill compatibility is a client relationship, not a scope

Status: accepted.

Each discovered `SKILL.md` path is represented once, even when several clients recognize it. Its native directory determines a primary client, while clients that also recognize that directory are attached as compatible clients. The UI emphasizes the primary client and presents compatible clients secondarily.

Scope remains independent and answers only where the skill lives: global or workspace. Client filters include both primary and compatible availability.

## ADR-017: Default views prioritize user-controlled evidence

Status: accepted for the Omarchy plugin and CLI query output.

The scanner retains the complete sanitized snapshot. Human-facing default views
show evidence that a user can act on, while secondary evidence remains
available through an explicit control.

| Evidence | Default view | Reason |
| --- | --- | --- |
| Native, compatibility, installer-specific, authorized, shared, and unknown artifacts | Show | These records may represent user or workspace-controlled files and can need review. |
| Workspace artifacts | Show | A selected or repository-backed workspace is explicit user context. |
| Managed, system, built-in, runtime-only, remote, catalog, and marketplace evidence | Hide | These records are useful context but do not imply that the user installed them. |
| Diagnostics | Show | A warning or error is actionable even when its source is secondary. |

`query` applies this policy with `--evidence important` by default. `--evidence
system` and `--evidence catalog` isolate the secondary classes, while
`--evidence all` restores every retained occurrence and source record. `scan`
never applies the presentation filter, so filtering cannot delete provenance,
diagnostics, or bundled relationships from the stored snapshot. The Omarchy
panel follows the same policy with a cycling evidence control; its default
evidence setting is configurable and browse-state retention expires stale
filters.

Catalog availability, installation state, enabled state, origin, and scope
remain separate fields. A marketplace or catalog record is not an installed
plugin. An ambiguous origin stays visible in the all-evidence view and is not
promoted to user-controlled evidence from its path alone.

## ADR-016: Keep identity, source evidence, resolution, and runtime state separate

Status: accepted for the current v3 documentation and follow-up design.

An inventory record can answer several different questions, but no single
field answers all of them. The model keeps these facts separate:

- A physical occurrence identifies the file, directory, or provider evidence
  that was observed. Copies are separate occurrences. Symlinks retain their
  source path and may also point to a shared canonical target.
- Source provenance explains how the scanner found the occurrence: source
  path, requesting adapter/client, scope, workspace or profile, origin, and
  precedence evidence. A path scanned for a client is not proof that the
  artifact belongs to that client.
- Native ownership is a client identity only when the source or manifest
  supports it. Otherwise a skill may use `primaryClient: shared`. `shared`
  means that no single client owner was established. It is not a client, logo,
  installation state, or runtime claim.
- Compatibility lists clients that recognize or can load the occurrence's
  location or format. Compatibility does not prove that a client is installed,
  selected, enabled, or connected.
- Effective and shadowed state require a complete client, workspace, and
  profile resolution context. They are derived relationships between
  occurrences, not properties of a source path.
- Runtime connection state requires a timestamped observation from a supported
  runtime interface. Static configuration remains unverified when no such
  observation exists.

The CLI remains read-only and keeps the existing redaction boundary. It does
not execute discovered commands, connect to MCP endpoints, or infer ownership
from a logo or a path. The v3 skill and MCP records expose an additive,
optional `identity` object alongside their existing fields. Its native owner
is optional, shared discovery remains neutral, and runtime availability is
`unobserved` for static scans. Other artifact records retain their existing
fields until a consumer need justifies an additive, versioned extension.

Omarchy and other surfaces should expose source accessibility as source
coverage, not as an artifact status filter. The default inventory view can
filter by kind, client relationship, scope, and parsed artifact status.
Effective/shadowed and runtime views stay advanced and only appear when the
required evidence exists. Missing source candidates are omitted from current
scans, while permission-denied sources and actionable diagnostics remain
visible.

For variable-length metadata, detail views use a measured label column and a
wrapping or eliding value column. Paths remain copyable and redacted in the
snapshot. Keyboard focus and accessible labels must expose the artifact,
client relationship, scope, and status without relying on color. Theme-aware
semantic colors may reinforce these states, but must not be their only cue.

## ADR-018: Opt-in management is delegated, dry-run first

Status: accepted (M3, issue #55). Narrows ADR-001: the inventory stays
read-only; `manage` is a separate, explicit command.

Decision:

- Install, update, and remove are delegated to upstream tools: `npx skills`
  (vercel-labs/skills: `add`, `check`, `update`, `remove`) and `npx add-mcp`
  (neon add-mcp: add, `remove`). We never reimplement install logic and never
  edit secret-bearing client configuration ourselves. Packages are pinned to
  the major version whose flags were verified (`skills@1`, verified against
  1.10.1; `add-mcp@2`, verified against 2.6.1; checked 2026-12-07).
- Every `manage` action is a dry run by default: it prints the exact argv, the
  environment it adds, a one-line explanation, and whether running it uses the
  network, then exits 0. Only `--yes` executes. `--json` prints a structured
  plan (and, when executed, the result and diff).
- Execution spawns an argv vector with no shell, adds `DISABLE_TELEMETRY=1` and
  `DO_NOT_TRACK=1`, runs in its own process group with a timeout (default
  120s, `--timeout`), passes the upstream `--yes` so it never prompts, streams
  the child's output, and emits `--progress jsonl` steps (`plan`,
  `check-tool`, `run`, `rescan`, `diff`, `done`/`failed`). Errors are
  actionable: npx missing, non-zero exit with the last stderr lines, timeout.
  Network use happens only in executed actions.
- After a run (successful or not) the CLI rescans and prints the snapshot diff,
  so the user sees exactly which records were added, removed, or changed,
  including partial changes from a failed run.
- Every user-provided value is validated before it reaches an argv: names
  match `^[A-Za-z0-9._-]{1,100}$`; clients must be registry ids and are
  translated to each tool's agent id; sources are `owner/repo`, an `https://`
  URL without credentials or query string, or an existing local path
  (canonicalized); anything starting with `-` is refused.
- `manage skills remove` resolves the name against the current scan and refuses
  skills the skills CLI does not own (`control.installer != "skills"`), naming
  the owner and its `control.how` guidance.
- The one native write is `manage link SKILL --to CLIENT`: a single symlink
  from an existing skill folder into the client's registry skills directory.
  It refuses an existing target, never overwrites, and prints the `rm` undo.
  `manage unlink SKILL --from CLIENT` is its inverse: it removes that entry
  only when it is a symlink, so a real skill folder can never be deleted
  through the native path.

Why: upstream tools already solve installation across many agents and keep
their own lockfiles; duplicating them would diverge. Dry-run-first with an
exact argv keeps the user in control and makes every surface able to show the
command before anything changes.

## ADR-019: Plugins are containers; kind views stay primary

Status: accepted (2026-12-07)

Skills, MCP servers, and plugins are related only sometimes: a plugin can bring
skills, MCP servers, LSP servers, commands, agents, and hooks, while most skills
and MCP servers stand alone. A skill and an MCP server with the same name (a
`context7` skill and a `context7` server) may or may not belong together.

Decision:

- The views stay organized by kind (Skills, MCP, Plugins), because the common
  question is per kind: "which skills does Claude load?" Owner groups inside a
  kind keep plugin-provided items together under "From plugins".
- A plugin is the owner and the on/off switch for what it contains. Its
  inspector lists its contents (skills and MCP servers as links, plus the parts
  its folders or manifest declare: LSP servers, commands, agents, hooks), and
  each contained item shows "Part of" with a link back. `ls plugins` and
  `show <plugin>` print the same contents.
- Relationships come only from real containment (`control.pluginId`, set when
  an item lives inside a plugin's install directory or is declared by its
  manifest). Items are never linked by matching names or endpoints.
- A plugin with no manifest of its own (a Claude Code `strict: false`
  marketplace entry, such as an LSP plugin) is still listed from
  `installed_plugins.json`, described by its marketplace entry.

Why: a single nested tree would hide stand-alone items and make per-kind
questions harder; flat lists alone would hide the fact that disabling one
plugin turns off many items. Containment links give both without guessing.

## ADR-020: The product is named Loadglass

Status: accepted (2026-12-07, chosen by the maintainer; #71)

"Skills MCP Visualizer" was long, named one protocol, and undersold the
per-client view, doctor, context cost, and management. Four agents (two Claude
Opus, GPT Sol, Claude Fable) proposed and debated names over three rounds, with
availability checked on crates.io, npm, AUR, Arch, GitHub, and the Omarchy
plugins. The maintainer picked **Loadglass**: "see what your agents actually
load".

Decision:

- Brand: Loadglass. Binaries `loadglass`, `loadglass-tui`, `loadglass-desktop`.
  Omarchy plugin id `miguelcorderocollar.loadglass`. Repository
  `miguelcorderocollar/loadglass` (GitHub redirects the old URL).
- The old binary names stay as compatibility links for one release.

Rejected, with reasons: Loadout, Larder, Haversack, Panoply, Kitbash (existing
tools doing the same job); Kitroll, Pannier, Dunnage, Kitbill, Mochila (the
debate's other finalists). On 2026-12-07 `loadglass` was free on crates.io,
npm, AUR, and GitHub, and was not an existing command or Omarchy plugin.

## ADR-021: Hidden agents are one shared preference the CLI applies

Status: accepted (2026-12-08)

People install agents they do not use (an editor's bundled agent, a tool they
tried once). Their skills, MCP servers, logos, and filters crowd every view.

Decision:

- One preference file, `$XDG_CONFIG_HOME/loadglass/config.toml`
  (`hidden_clients = ["cursor"]`, `LOADGLASS_CONFIG` overrides the path),
  owned by `inventory_core::preferences`. `loadglass agents [hide|unhide]` is
  the interface for surfaces that shell out (the Omarchy plugin, the TUI);
  the desktop app, which links the core, calls the same functions. Hiding an
  agent in one surface hides it in all of them. Nothing is hidden by default.
- Hiding is presentation, not discovery: the scan still reads every source,
  and the CLI applies the preference to the snapshot it prints
  (`inventory_core::hide_clients`). Explicit `--client`/`--for` and
  `--show-hidden` see everything; baselines are saved complete and `diff`
  hides both sides; `manage` ignores the preference.
- A record disappears only when a hidden agent is involved and no visible
  installed agent reads it; one in a visible agent's own folder always stays.
  Surviving records lose the hidden agents from their client lists. Sources
  and diagnostics of hidden agents are dropped.
- The snapshot gains an optional `scan.hiddenClients` (detected agents that
  were hidden). Hidden agents leave `detectedClients`, so surfaces that only
  read that field already stop drawing them. Schema v3 stays: the field is
  additive, and every golden fixture is unchanged.
- An unreadable config hides nothing and becomes a warning diagnostic, so a
  typo never empties the inventory.
- Writes are read-modify-write with an atomic rename and no lock: two
  surfaces saving at the same moment is last-writer-wins. It is one person's
  preference changed by hand, so a lock is not worth its failure modes.
- `ls` and `doctor` end with one line naming the hidden agents and the undo,
  so a shorter list is never a mystery.

Rejected: a per-surface setting (the Omarchy shell.json or desktop.toml),
which would make the same agent hidden in one app and visible in another;
skipping hidden agents at discovery (`--client` style), which would make
"is it installed?" unanswerable and break `--show-hidden` without a rescan;
counting not-installed readers as visible, which would keep every
`~/.claude/skills` skill on screen after hiding Claude Code because Copilot
and VS Code could, in principle, read it.

## ADR-022: Plugins are removed by their agent, never by deleting files

Status: accepted (2026-12-08). Extends ADR-018 to plugins.

A plugin is a container (ADR-019): its skills and MCP servers come and go with
it. Each agent keeps its own registry of installed plugins, and some
(reportedly Cursor) download a deleted cache folder again, so deleting files
would either fail silently or corrupt the agent's state.

Decision:

- `manage plugin remove|disable|enable NAME [--client CLIENT]` runs the
  agent's own official, non-interactive command: `claude plugin`,
  `copilot plugin`, `codex plugin remove`, `gemini extensions`. The argv is
  built in `inventory_core::plugin_manage` and runs through the ADR-018
  machinery (dry run first, `--yes`, timeout, progress, rescan, diff).
- The scan says what is possible: plugin `control.manageActions` lists the
  actions with a command, and `canRemove`/`canDisable` gain `in-client` for
  agents where the only way is the agent's own app or menu (Cursor
  marketplace plugins). Surfaces show buttons only for `manageActions`, and
  numbered manual steps otherwise. The schema stays v3: both are additive.
  Only one toggle is offered: enable while the agent says the plugin is off,
  disable otherwise (also when its state cannot be read).
- Everything without a command is refused before anything runs, with exit 1
  and the exact steps. Claude Code gets `--scope user` explicitly; project
  and local installs are left to that project.
- Where an agent ships a command its docs do not list yet (`codex plugin
  remove`, verified on codex-cli 0.174.0 `--help`), a failed run surfaces the
  agent's own error and the rescan shows nothing changed.

Rejected: deleting plugin folders (Cursor's cache comes back, and Claude Code
and Codex keep stale registry entries); editing `settings.json` or
`config.toml` to disable (ADR-018: we never edit client configuration);
interactive menus driven through a pseudo-terminal (fragile, unverifiable).
## ADR-023: Per-agent on/off switches edit the agent's own config

Status: proposed (2026-12-08). Extends ADR-018, which kept `manage` from
editing client configuration.

Loadglass answers "what does each agent load, and what can I turn off?", but
users could only read where the switch lives. Several agents document a
per-skill or per-server switch that leaves the item installed: Codex
`[[skills.config]]` and `[mcp_servers.NAME] enabled`, Claude Code
`skillOverrides` and `disabledMcpjsonServers`, Gemini CLI and Qwen Code
`skills.disabled`/`mcp.excluded`, Crush `options.disabled_skills`, OpenCode
`enabled`/`disabled`, and a `disabled` flag in Kiro CLI, Roo Code, Factory
Droid, and Antigravity server entries.

Decision:

- `loadglass manage skills|mcp disable|enable NAME --client CLIENT` flips
  exactly that agent's documented switch and nothing else; other agents that
  read the same folder or server are untouched. Agents whose only switch is
  an in-app toggle with undocumented storage, or whose format is in flux
  (OpenCode skill rules), are refused with the existing `How:` text. Plugin
  contents are refused: the plugin is their switch (ADR-019).
- No agent exposes a non-interactive CLI for these switches that is
  documented to write a setting the scan can read back (Gemini's `/skills
  disable` is a slash command; the docs for `gemini mcp disable` and
  `copilot skill|mcp disable` do not say where they keep the state), so
  Loadglass writes the documented key itself. A switch the scan cannot read
  back is never offered.
- The scan is the contract: `control.toggleFor` names the readers that can be
  switched, and `control.disabledFor` (now computed for every reader, not just
  the owner) says which have it off. Surfaces render one chip per reader from
  those two fields and run the same command.
- Edits are minimal and verified: `toml_edit` for TOML, a span-splicing
  editor for JSON/JSONC that keeps comments and order; the result must
  re-parse to the original value with only that change. Dry run first with a
  redacted diff; `--yes` refuses a file that changed since the plan, writes
  `<file>.loadglass.bak`, and replaces the real file atomically. Enabling
  removes the key it added, so a round trip restores the file exactly.

Why: writing one documented key is the smallest change that does what the
user asked, it shows up in the next scan, and it can be read and reverted by
hand. Delegating to the agent's own CLI would be preferable where one exists
and writes a readable setting; none does today, so this is revisited when one
does.

## ADR-024: Duplicate copies are resolved by linking to one kept copy

Status: accepted (2026-12-08). Extends ADR-018's one native write (`link`).

Loadglass shows duplicate (`×2`), drifted (`2 copies (differ)`), and shadowed
copies of a skill, but people could not fix them without a shell.

Decision:

- `loadglass manage dedupe SKILL --keep COPY` keeps one copy and replaces
  every other copy's folder with a symlink to it. That is the layout the
  skills CLI already creates (`npx skills add` installs into `~/.agents/skills`
  and links agent folders to it), so a deduplicated machine looks like a
  skills-CLI one. The link is absolute, like `manage link`.
- Replacing is never deleting. Like Home Manager's `backupFileExtension` and
  dotbot's `backup`, and unlike `npx skills add` (which removes whatever is at
  the agent path), each replaced folder is moved first to
  `<state>/loadglass/backups/<UTC time>/`, recorded in a `manifest.json`
  before each move (a failed write stops that copy);
  `manage undo-dedupe` reverses it. Backups live outside
  every skills folder, so no agent loads them as skills. Across filesystems
  the move copies, checks, and only then removes the original.
- Dry run first (ADR-018): the plan names the kept folder, every folder to
  replace, the agents that read it, which files differ (names only, bounded
  walk, contents never printed), and the copies left alone with the reason.
  Every check runs again right before each change; a copy that changed fails
  alone and the run reports `partial` with the undo.
- Copies a tool would re-create are refused with that tool's own fix: the
  skills CLI lock (`npx skills update` would rewrite it; keep that copy, or
  `manage skills remove` first), plugins, agent bundles, account syncs, OS
  packages. A plugin, bundled, or synced copy cannot be the kept one either,
  because its folder moves on update.
- Scope rule: global copies link only to global copies, and project copies
  only to copies in the same project. A project copy is usually an
  intentional override (it already wins over the global one), and a link in a
  repository would point into one person's home.
- An agent must not lose a skill. A copy is replaced only when every agent
  that reads it is documented to load symlinked skill folders, or also reads
  the kept copy directly. Documented (checked 2026-12-08): Claude Code
  (code.claude.com/docs/en/skills), Codex (skills docs; folder links only,
  a linked `SKILL.md` file is not loaded: openai/codex#15756), Copilot CLI
  (github/copilot-cli#1090, fixed 2026-04), Gemini CLI (`gemini skills link`
  creates folder links), OpenCode (anomalyco/opencode#27027, not on
  Windows), Pi (core/skills.ts follows links), Qwen Code
  (QwenLM/qwen-code#2415, PR #3915), Crush (internal/skills follows links),
  Cline (SDK config loader), Factory Droid (Factory-AI/factory#48). Not
  documented or known broken: Cursor (fixed in 2.5, regressions reported
  since), VS Code Copilot (microsoft/vscode#315979), Kiro, Antigravity,
  Windsurf, Amp, Junie, Grok Build. The list lives in
  `FOLLOWS_SYMLINKS` (`skills-mcp-cli/src/manage/dedupe.rs`).
- Surfaces add no new view: the action sits on each real-folder row of the
  inspector's Location list, only when the skill has two or more copies, and
  runs through the existing manage confirm flow.

Addendum (2026-12-09): `manage skills remove NAME --from CLIENT` reuses
this backup for the one case no tool covers, removing a real folder nobody
owns (for example one diverged copy). The folder is moved to the same dated
backup with a manifest entry that has no link, so `undo-dedupe` restores it.
Skills-CLI installs still go through `npx skills remove --agent`, links you
made through `unlink`, and a folder another agent links to is refused.

Rejected: deleting the other copies (no undo, and an agent that does not
read the kept folder would lose the skill); merging contents (the user is the
only one who knows which edits matter); relative links (they break when a
skills folder is itself a link into a dotfiles repository); in-place
`*.bak` backups (an agent would load the backup folder as a skill).
