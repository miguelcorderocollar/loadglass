# Shared inventory CLI

The `loadglass` binary is the read-only integration boundary for
every surface in this repository (apart from the opt-in, dry-run-first
`manage` command). It is implemented in Rust so the same parser and
security rules can run on Linux (including Omarchy) and macOS without a
client-specific runtime, Node package manager, or shell command.

The v3 snapshot intentionally keeps `producer.name` as `skills-mcp` for
compatibility with snapshots created before the executable was renamed.

## Commands

For people, start with the three human commands:

```sh
loadglass ls                 # skills grouped by who installed them
loadglass ls --owner mine    # only what you installed
loadglass ls plugins         # plugins: yours, built in, inactive (--all)
loadglass ls mcps            # MCP servers, with disabled state and secret warnings
loadglass show <name>        # owner, state, how to disable/remove, every path
loadglass files <skill>      # the files in a skill's folder (see Skill reader)
loadglass read <skill> [path] # one file of a skill, SKILL.md by default, secrets masked
loadglass doctor             # diagnostics, literal secrets, drifted copies, stale caches, leftover staging folders
loadglass manage ...         # opt-in, dry-run-first management (see Manage)
loadglass agents             # every agent, installed first; hide the ones you do not use
loadglass version            # CLI version and the snapshot schema it writes (--json)
loadglass update             # new-version notice: off until you turn it on (see below)
```

`ls` groups records as **Installed by you** (you, the `skills` CLI, or account
sync), **From plugins** (collapsed to one line per plugin; `--expand` lists
them), **Built into clients**, and **From your distro**. Inactive records
(stale plugin caches, plugins not enabled) are hidden unless `--all` is given.
Skills that resolve to the same file through several folders appear once with
a `×N` mount count. `ls`, `show`, and `doctor` accept `--json`, `--input`
(a saved snapshot), and the scan flags below. `doctor` exits with status 1 when
it finds errors. It also notes folders a client left behind after an atomic
install or update (`<name>.staging-<id>`, also `.tmp-`, `.bak-`, `.old-` with
a hex id), which otherwise show up as duplicate catalogs, plugins, or skills;
it never deletes them. On an interactive terminal, scans show one animated status
line on stderr; in pipes they stay silent unless `--progress human|jsonl` is
given.

For tools and surfaces:

```sh
cargo run -p loadglass-cli -- scan --format json --output snapshot.json
cargo run -p loadglass-cli -- scan --workspace ~/src/project --progress jsonl
loadglass sources --client codex,claude
loadglass sources --format table
loadglass schema > inventory-snapshot-v3.schema.json
loadglass schema reader > skill-reader-v1.schema.json
```

`scan` writes the v3 `InventorySnapshot` contract. JSON goes to stdout unless
`--output` is supplied; file output is written to a sibling temporary file and
renamed atomically. `--format summary` is intended for a human-facing shell or
TUI status line. Progress and diagnostics are always on stderr, so stdout is
safe to pipe to another surface.

`sources` defaults to JSON and accepts `--format table` for quick path/status
diagnostics in a terminal.

`query` filters a saved snapshot without rescanning, or runs a scan when
`--input` is omitted. JSON output is still the complete v3 snapshot shape with
non-selected records removed, so every surface can keep one decoder. Use
`--input -` to read a snapshot from stdin:

```sh
loadglass scan --progress off \
  | loadglass query --input - --kind mcps --transport http --format table
loadglass query --input snapshot.json --kind skills \
  --search deploy --client codex --scope workspace
```

The query filters are `--kind` (`sources`, `skills`, `mcps`, `plugins`,
`marketplaces`, or `diagnostics`), `--search`, repeated `--id`, and the exact
`--client`, `--scope`, `--status`, `--origin`, `--workspace-name`, and
`--transport` filters. The command is intended as a shell/Raycast convenience;
the macOS app, Omarchy panel, and TUI should normally scan once and filter the
in-memory snapshot locally.

Query defaults to `--evidence important`, which keeps user and workspace
artifacts plus actionable diagnostics. Use `--evidence system` for bundled,
managed, and system records, `--evidence catalog` for marketplace/catalog
records, or `--evidence all` for the complete snapshot. `user` remains an alias
for `important`. A `scan` always writes the complete snapshot; evidence
filtering is a view operation applied by `query`.

## Evidence and status

The snapshot keeps source coverage separate from parsed artifact state. Use
`sources[]` to see which expected locations were inspected, the artifact arrays
to see what the scanner parsed, and `diagnostics[]` to explain access or parse
failures. A status in one array must not be copied into another array.

### Source records

`SourceRecord.status` is a coarse source-level result. Current scans handle the
values as follows:

| Status | Current meaning |
| --- | --- |
| `present` | The candidate path exists as a regular file or directory. |
| `inaccessible` | Filesystem metadata reported a permission error. The source row remains so the denied location is visible. Traversal or file-read failures also produce a diagnostic. |
| `unsupported` | The path exists, but it is not a file or directory that this source adapter can inspect. |
| `invalid` | A readable source was found, but its document could not be parsed. The source row and parse diagnostic remain. |
| `missing` | The expected candidate path was not found. Current scans omit this row rather than presenting an empty or missing artifact. |

The v3 schema retains `missing` so older snapshots can still be decoded.
`query` removes legacy synthetic `missing` rows before filtering or printing a
saved snapshot. Absence from `sources[]` is therefore not evidence that a
client has no configuration. It means this scan did not retain a source
candidate for that path. Permission-denied failures remain visible through
source rows, while traversal and file-read failures remain visible through
diagnostics.

### Supported clients

The registry lists expected paths, but `sources[]` includes a row only when
the path exists or access is denied. Shared `.agents/skills` locations remain
neutral `shared` records because their files do not establish which client
owns them.

| Client | Global skill paths | Workspace skill paths | MCP configuration paths |
| --- | --- | --- | --- |
| Claude Code | `~/.claude/skills` (`$CLAUDE_CONFIG_DIR/skills` when set) | `.claude/skills` | `~/.claude.json` (`$CLAUDE_CONFIG_DIR/.claude.json` when set), `.mcp.json`; with `--include-system`: `/etc/claude-code/managed-mcp.json`, macOS `/Library/Application Support/ClaudeCode/managed-mcp.json` |
| Claude Desktop | — | — | Linux `$XDG_CONFIG_HOME/Claude/claude_desktop_config.json`, macOS `~/Library/Application Support/Claude/claude_desktop_config.json` |
| Codex | `$CODEX_HOME/skills` or `~/.codex/skills` | `.codex/skills`, `.codex/config.toml` | `$CODEX_HOME/config.toml` or `~/.codex/config.toml` |
| GitHub Copilot | `~/.copilot/skills` | `.github/skills` | `$COPILOT_HOME/mcp-config.json`, `.mcp.json`, `.github/mcp.json` |
| Grok Build (Cursor), the desktop app (also read by Grok Bot) | `~/.cursor/skills`, plugins in `~/.cursor/plugins` | `.cursor/skills` | `~/.cursor/mcp.json`, `.cursor/mcp.json` (also read by the Grok Build TUI) |
| OpenCode | `$XDG_CONFIG_HOME/opencode/skills` | `.opencode/skills` | `$XDG_CONFIG_HOME/opencode/opencode.json` or `opencode.jsonc`, workspace `opencode.json` or `opencode.jsonc` |
| Gemini CLI | `~/.gemini/skills` (`$GEMINI_CLI_HOME/.gemini/skills` when set) | Shared `.agents/skills` | `~/.gemini/settings.json` (`$GEMINI_CLI_HOME/.gemini/settings.json` when set), `.gemini/settings.json`; extension manifests `~/.gemini/extensions/<name>/gemini-extension.json` and `.gemini/extensions/<name>/gemini-extension.json` (reported as plugins) |
| Pi | `$PI_CODING_AGENT_DIR/skills` or `~/.pi/agent/skills` | `.pi/skills` | `$PI_CODING_AGENT_DIR/mcp.json` or `~/.pi/agent/mcp.json`, `.pi/mcp.json` |
| Windsurf | `~/.codeium/windsurf/skills` | `.windsurf/skills` | `~/.codeium/windsurf/mcp_config.json` |
| Grok Build TUI (`grok`) | `~/.grok/skills`, built-in `$GROK_HOME/bundled/skills`; also reads shared `~/.agents/skills` | `.grok/skills`; also reads `.cursor/skills` and `.claude/skills` | `$GROK_HOME/config.toml` or `~/.grok/config.toml`, `.grok/config.toml`; also reads `~/.cursor/mcp.json` and `.cursor/mcp.json` |
| Zed | Shared `~/.agents/skills` | Shared `.agents/skills` | `$XDG_CONFIG_HOME/zed/settings.json`, `.zed/settings.json` |
| Kiro CLI | `~/.kiro/skills` | `.kiro/skills` | `~/.kiro/settings/mcp.json`, `.kiro/settings/mcp.json` |
| Cline | `~/.cline/skills` | `.cline/skills`, `.clinerules/skills` | `~/.cline/data/settings/cline_mcp_settings.json`, `$CLINE_MCP_SETTINGS_PATH` |
| Factory Droid | `~/.factory/skills` | `.factory/skills` | `~/.factory/mcp.json`, `.factory/mcp.json` |
| Qwen Code | Shared `~/.agents/skills` | `.qwen/skills` | `~/.qwen/settings.json`, `.qwen/settings.json` |
| Crush | `$XDG_CONFIG_HOME/crush/skills` | `.crush/skills` | `$XDG_CONFIG_HOME/crush/crush.json`, `$CRUSH_GLOBAL_CONFIG/crush.json`, `.crush.json`, `crush.json` (legacy JSON, `mcp` key) |
| Amp | `~/.config/amp/skills` | Shared `.agents/skills` | `~/.config/amp/settings.json` or `settings.jsonc`, `.amp/settings.json` or `settings.jsonc` (`amp.mcpServers` key) |
| Junie | `~/.junie/skills` | `.junie/skills` | `~/.junie/mcp/mcp.json`, `.junie/mcp/mcp.json` |
| Kilo Code | — | — | `~/.config/kilo/kilo.json` or `kilo.jsonc`, `kilo.json`, `kilo.jsonc`, `.kilo/kilo.json`, `.kilo/kilo.jsonc` (`mcp` key) |
| Antigravity | `~/.gemini/config/skills`, `~/.gemini/antigravity-cli/skills`, legacy `~/.gemini/antigravity/skills` | Shared `.agents/skills` | `~/.gemini/config/mcp_config.json`, `.agents/mcp_config.json` |
| Roo Code | — | — | `.roo/mcp.json` |
| VS Code | — | — | Linux `$XDG_CONFIG_HOME/Code/User/mcp.json`, macOS `~/Library/Application Support/Code/User/mcp.json`, `.vscode/mcp.json` |

**Grok Build, Cursor, and Grok Bot (2026-12).** On 2026-11-30 the Cursor
desktop app became the Grok Build desktop app
([announcement](https://grok.com/news/cursor-is-now-grok-build),
[Engadget](https://www.engadget.com/2331630/cursor-has-been-officially-grok-ified/));
`cursor-agent` is its legacy CLI and shares `~/.cursor`. The client id
`cursor` is kept for the snapshot contract and labeled "Grok Build (Cursor)"
with the Cursor cube. `grok-build` is the `grok` terminal app (`~/.grok`),
labeled "Grok Build TUI" with the xAI mark. Grok Bot, xAI's separate desktop
agent, bundles the same agent runtime and keeps its data under `~/.cursor`
(verified in its app bundle), so plugins it installs land in
`~/.cursor/plugins` and global `~/.cursor` skills and plugins list `grok-bot`
as a reader; it shows the Grok mark. Which of the two apps installed a plugin
in `~/.cursor/plugins` is not recorded on disk, so its `control.installer`
says "Grok Build or Grok Bot" and the inventory never guesses.

What the Grok Build TUI reads besides `~/.grok`, per
[Agents window → Skills](https://docs.grok.com/build/agents-window/skills)
("Where each surface looks for skills": the Terminal UI reads `~/.grok/skills`
and `~/.agents/skills`, and "`~/.agents/skills/` is the only directory both
surfaces read"),
[MCP](https://docs.grok.com/build/agents-window/mcp) ("`~/.cursor/mcp.json`
… for tools in every project you open in the editor or the Grok Build TUI"),
and the [settings reference](https://docs.grok.com/build/settings/reference)
(the `.cursor/` and Claude compatibility scanners, on by default:
`GROK_CURSOR_SKILLS_ENABLED`, `GROK_CURSOR_MCPS_ENABLED`,
`GROK_CLAUDE_SKILLS_ENABLED`):

- shared `~/.agents/skills` (not a project's `.agents/skills`);
- a project's `.cursor/skills` and `.claude/skills`. Not `~/.cursor/skills`
  or `~/.claude/skills`: the docs say only `~/.agents/skills` is read by both
  the desktop app and the TUI;
- `~/.cursor/mcp.json` and `.cursor/mcp.json`: Cursor MCP servers list
  `grok-build` in `identity.compatibleClients`.

The Codex compatibility folders on the Agents window page apply to the
desktop app, which already reads them; the TUI's Claude MCP scanner is not
mapped, because the docs do not name the file.

**Cursor and Claude Code plugins.** With "Include third-party Plugins, Skills,
and other configs" on, Cursor imports Claude Code plugins
([forum](https://forum.cursor.com/t/need-granular-control-over-imported-third-party-plugins-allow-disabling-mcp-import-while-keeping-skills-rules/159799),
[hooks report](https://forum.cursor.com/t/cursor-agent-imported-claude-code-plugin-hooks-get-a-cursor-shaped-payload-so-pretooluse-gates-fail-open/173171)),
but only the user-scope entries of `~/.claude/plugins/installed_plugins.json`
that are `true` in `enabledPlugins`
([reverse-engineered](https://github.com/atralice/skillLib/pull/18); Cursor's
docs are silent). Skills of a Claude plugin that is turned off or stale
therefore do not list `cursor` as a reader: Cursor does not see them at all,
so they are neither loaded nor "disabled" for it. When both harnesses have
the plugin enabled, Cursor's own copy wins by name and the Claude copy shows
as shadowed.

The added paths follow the [Agent Skills client directory table](https://github.com/vercel-labs/skills/blob/main/docs/agents.md), [Gemini CLI settings documentation](https://github.com/google-gemini/gemini-cli/blob/main/docs/reference/configuration.md), [Pi configuration documentation](https://github.com/earendil-works/pi/blob/main/packages/coding-agent/docs/configuration.md), [Grok Build configuration documentation](https://docs.grok.com/build/settings/reference), [Kiro CLI configuration table](https://kiro.dev/docs/cli/chat/configuration/), [Zed settings file locations](https://zed.dev/docs/configuring-zed#settings-files), [Zed context server settings](https://zed.dev/docs/reference/all-settings#context-servers), and the [add-mcp supported agent path table](https://github.com/neon-solutions/add-mcp#supported-agents). Zed's `context_servers` object is parsed from its settings file. Pi's MCP path is read as a config file even when the optional `pi-mcp-adapter` is not installed; the scanner does not infer that the MCP entries are active.

The harnesses added for full main-harness coverage cite their current
official documentation:
[Claude Desktop](https://modelcontextprotocol.io/docs/develop/connect-local-servers),
[Claude Code managed MCP](https://code.claude.com/docs/en/managed-mcp),
[Claude Code `CLAUDE_CONFIG_DIR`](https://code.claude.com/docs/en/claude-directory),
[Cline MCP](https://docs.cline.bot/mcp/configuring-mcp-servers) and
[skills](https://docs.cline.bot/features/skills),
[Factory Droid MCP](https://docs.factory.ai/cli/configuration/mcp) and
[skills](https://docs.factory.ai/cli/configuration/skills),
[Qwen Code settings](https://qwenlm.github.io/qwen-code-docs/en/users/configuration/settings/) and
[MCP](https://qwenlm.github.io/qwen-code-docs/en/users/features/mcp/),
[Crush configuration](https://crush.charm.land/configuration/index),
[MCP](https://crush.charm.land/integrations/mcps) and
[skills](https://crush.charm.land/integrations/skills),
[Amp settings](https://ampcode.com/docs/cli/settings) and
[skills](https://ampcode.com/manual/agent-skills.md),
[Junie MCP](https://junie.jetbrains.com/docs/junie-cli-mcp-configuration.html) and
[skills](https://junie.jetbrains.com/docs/agent-skills.html),
[Kilo Code](https://kilo.ai/docs/automate/mcp/using-in-kilo-code) and
[Kilo CLI](https://kilo.ai/docs/automate/mcp/using-in-cli),
[Antigravity MCP](https://antigravity.google/docs/mcp) and
[skills](https://antigravity.google/docs/skills),
[Roo Code MCP](https://docs.roocode.com/features/mcp/using-mcp-in-roo), and
[Gemini CLI extensions](https://geminicli.com/docs/extensions/reference.md).
Factory Droid, Amp, Junie, Crush, and the Grok Build TUI document
`~/.agents/skills`, so shared skills list them as compatible clients. A path override environment variable
with a relative value is resolved against the scan's working directory.

Not read, by design or for lack of a documented path:

- **Goose** (`config.yaml`) and **Continue** (`config.yaml`) store MCP
  servers in YAML. The CLI has no YAML parser and does not add one for this.
- **Crush `crushrc`** is a Bash script; only the legacy JSON files are read.
- **Roo Code, Cline, and Kilo Code VS Code extensions**: their global MCP
  settings live in VS Code extension `globalStorage`, which their docs do not
  give as a path. Only documented workspace and CLI files are read.
- **Qwen Code `~/.qwen/skills`**: not stated verbatim in the current docs.

### Edge cases

Every MCP source is bounded by `--max-file-bytes` and read without running
anything. An empty or BOM-only file is a clean skip. JSONC comments, trailing
commas, a UTF-8 BOM, and CRLF line endings are accepted. A syntax error or
non-UTF-8 bytes mark the source `invalid` with `invalid-mcp-config`; an
unreadable file marks it `inaccessible` with `mcp-inaccessible`; a non-object
top level, container, or server entry produces `mcp-invalid-root`,
`mcp-invalid-container`, or `mcp-invalid-entry` while valid siblings are
kept. A dangling symlink or a symlink cycle inside a skill, plugin, or
marketplace directory produces `symlink-unresolved` and is skipped; a cycle
back to an ancestor directory is stopped without a diagnostic. The same
server name in different files or scopes stays a separate record.

TOML syntax errors are reported on one line with their position
(`TOML syntax error at line 3, column 9: invalid table header; expected `.`, `]``).

#### Skills

`SKILL.md` frontmatter is read with a small, strict YAML subset: top-level
`name`, `description`, and `version` as plain, single-quoted, double-quoted,
folded (`>`), or literal (`|`) scalars, with `# comments` after a value
ignored (`name: pdf # note` is `pdf`; as in YAML, ` #` starts a comment, so
`description: Fix issue #123` reads as `Fix issue`, while `C#` and `issue#4`
are kept). Double-quoted values decode the YAML escapes (`\n`, `\"`,
`\xNN`, `\uNNNN`, `\UNNNNNNNN`). Nested maps such as `metadata:` never
override those keys. Frontmatter that cannot be read produces an informational
`skill-frontmatter-invalid` diagnostic (it does not make the scan partial) naming the problem (an unterminated quote
or `[`, a line that is not `key: value`, or no closing `---`, in which case
body text is never mistaken for fields) and the skill stays listed, with the
unreadable fields falling back to the folder name and the first body line.
A `SKILL.md` over `--max-file-bytes` is still listed, named after its folder
with the summary `Too large to read`, next to the `file-too-large` warning,
because an agent would still load it. Its context cost is not estimated.

#### Literal secrets

`hasSecretRisk` and `doctor` judge values, never key names. A value under a
secret-looking key (`token`, `secret`, `password`, `api key`, `authorization`,
`credential`, and similar, in `env`, `headers`, URL query strings, or flags
such as `--token VALUE`, `--api-key=VALUE`, and `-H "Authorization: Bearer
VALUE"`) is a literal secret unless it is a reference or placeholder:
`${API_KEY}`, `$TOKEN`, `{{ token }}`, `{env:TOKEN}`, `%TOKEN%`,
`<your-token>`, `your-token-here`, or a path such as
`GOOGLE_APPLICATION_CREDENTIALS=/etc/key.json`, a boolean, or a plain number.
Names ending in `key`, `pat`, `pwd`, or `dsn`, or containing
`connectionstring`, count as secret-looking; settings about a credential do
not (`…_PORT`, `…_HOST`, `…_TYPE`, `…_MODE`, `…_NAME`, `…_DOMAIN`,
`MAX_TOKENS`, `--tokenizer`, `GIT_AUTHOR_*`). A URL with a password is a
secret under any name (`DATABASE_URL=postgres://u:pw@host/db`), as is a
`Password=…` pair in a connection string and `Bearer <literal>` in any header.
Anything flagged is also redacted in the printed command. Well-known token shapes
(GitHub `ghp_`/`github_pat_`, Slack `xox*-`, `sk-` keys, AWS `AKIA`, JSON Web
Tokens, and similar) are flagged anywhere in `env`, headers, arguments, or the
URL, and so is a password in URL user info (`https://user:pass@host`).
`env_http_headers` holds variable names, so it is never a secret. The values
themselves are still never printed or exported.

#### MCP configuration shapes

Each client's servers are read only from the container it documents:
`mcpServers` (Claude Code, Copilot CLI, Cursor, Gemini CLI, Pi, Windsurf,
Kiro, Cline), `servers` (VS Code), `mcp.servers` or v1 `mcp` (OpenCode),
`context_servers` (Zed), and `[mcp_servers.<name>]` (Codex and Grok Build
TOML). Copilot per-repository `.mcp.json` and `.github/mcp.json` files may
also be a bare top-level map of server names, as the
[Copilot CLI documentation](https://docs.github.com/en/copilot/how-tos/copilot-cli/customize-copilot/add-mcp-servers#adding-per-repository-mcp-servers)
allows.

The transport comes from the documented `type` when present and is otherwise
inferred from the fields: `command` is stdio, a URL is HTTP, Gemini CLI `url`
is SSE and `httpUrl` is Streamable HTTP. A `type` value the client does not
document, a missing `command` or `url` for the declared type, a missing
`type` where the client requires one (OpenCode, and URL-only entries in
Claude Code, which reads an untyped entry as stdio), or an unreadable
container or entry produces a diagnostic, and an `error` diagnostic marks the
record `invalid`. Contradictory fields produce a warning. `disabled: true` and
`enabled: false` both mark a record `disabled`. These are static
configuration checks; they never claim that a server connects or fails.

### Artifact records

`skills[]`, `mcps[]`, `plugins[]`, and `marketplaces[]` describe records that
the scanner retained from a source. Their `status` describes parsing or
artifact state, not whether the source path exists. A successfully parsed
record is normally `available`. The schema also permits `invalid`,
`inaccessible`, and `unknown` where an adapter has that evidence. When a
source or individual file cannot be read, the current scanner may have no
artifact row to show. Use the retained source row and linked diagnostic as the
evidence for that failure.

The current CLI does not claim effective resolution or runtime connectivity.
`query` is occurrence-oriented, so a record being present or available does
not mean it wins a client precedence rule, is enabled, or is connected to an
MCP server.

Skill and MCP records may also carry an additive `identity` object. Its
`nativeClient` is optional because a shared path may not establish ownership;
`discoveredBy` records the adapter/source evidence, `compatibleClients` records
format or location compatibility, and `runtimeAvailability` remains
`unobserved` in a static scan. Consumers should keep this object separate from
the physical path, origin, resolution state, and installation state.

`scan.clients` is the one agent list every surface reads: for each agent
id, its `label`, a fixed two-letter `mark` (unique, so badges never
collide), a `logo` key (the file stem of `apps/omarchy/assets/clients/*.svg`;
each surface keeps its own copy of the images), and whether `manage` can
target it: `skillsTarget` (the skills CLI has an `--agent` for it) and
`mcpTarget` (add-mcp does). It is a catalog: it also lists agents that are
not installed or are hidden. Rust surfaces link the same table
(`inventory_core::AGENTS`) and fall back to it for snapshots written before
the field existed.

`scan.detectedClients` lists the clients installed on the scanned machine.
The evidence is a present config, plugin, or marketplace source; a skill
folder holding something the distro did not put there; or a data folder the
client writes when it runs. A folder of distro-placed skills alone proves
nothing: Omarchy seeds `~/.pi/agent/skills` and `~/.gemini/config/skills`
whether or not Pi or Antigravity is installed, so Pi counts only once
`~/.pi/agent/sessions` or `auth.json` exists, and Antigravity once
`~/.gemini/antigravity` does. Grok Bot has no source of its own because it
reads `~/.cursor`, so `~/.grokbot` or `~/.config/Grok Bot` identifies it.
Records placed for a client that is not installed stay in the inventory and
are labelled "(not installed)" rather than given that client's mark. The shared
`~/.agents` root is a location, not a client, and never appears. Surfaces show
client icons and offer client filters only for these, so a skill that Amp or
Crush could read does not show their marks on a machine without them. The
field is additive; older snapshots omit it, and surfaces fall back to the
clients of present sources.

### Hidden agents

Agents you have installed but do not care about can be hidden from every view
(ADR-021). The preference is one TOML file shared by every surface:
`$XDG_CONFIG_HOME/loadglass/config.toml` (`~/.config/loadglass/config.toml`;
`LOADGLASS_CONFIG` overrides the path).

```sh
loadglass agents                 # AGENT, ID, INSTALLED, SHOWN for every agent
loadglass agents --json          # configPath, hiddenClients, agents[{id,name,detected,hidden}]
loadglass agents hide cursor,zed # saved; every surface stops showing them
loadglass agents unhide cursor   # or: unhide --all
loadglass ls --show-hidden       # one run with nothing hidden
```

`agents --json --input SNAPSHOT` takes the installed agents from a snapshot
instead of scanning (surfaces pipe theirs over stdin); `hide` refuses ids that
are not agents. Nothing is hidden by default.

What hiding does, applied by the CLI to every snapshot it prints (`scan`,
`query`, `ls`, `show`, `doctor`, `diff`, and `sources`):

- A record goes when a hidden agent owns or reads it and no visible
  *installed* agent reads it. A record in a visible agent's own folder always
  stays, so hiding Cursor never removes a Codex skill. A `~/.claude/skills`
  skill stays while an installed, visible agent that reads that folder
  (Copilot, VS Code, Cursor, OpenCode, …) remains.
- Shared `~/.agents` skills stay until every installed agent that reads them
  is hidden.
- Records that stay lose the hidden agents from `compatibleClients`, so no
  logo, `+N` count, filter, or per-client count names them.
- Sources and diagnostics of a hidden agent are dropped: you said you do not
  care about that agent. `--show-hidden` brings them back.
- `scan.detectedClients` and `scan.clientSkillDirs` drop hidden agents and
  `scan.hiddenClients` lists the detected agents that were hidden, so a
  surface can say so and offer them in its settings.
- Settings in the plugin and desktop app list only installed agents (plus any
  still hidden), since an agent that is not installed has nothing to show.
- Explicit requests win: `--client x` and `ls --for x` show a hidden `x`.
- `scan --save-baseline` saves the complete scan and `diff` hides the same
  agents on both sides, so changing the preference never shows up as added or
  removed records. `manage` always works on the complete scan.
- A config that cannot be read hides nothing and adds a `config` warning
  diagnostic (the scan is `partial`) naming the file and the fix.

### Ownership and control

Skill, MCP, and plugin records carry an additive `control` object that answers
"who put this here, is it active, and how do I turn it off?":

| Field | Values |
| --- | --- |
| `installedBy` | `user` (you), `skills-cli` (`npx skills` lockfile), `sync` (synced from your account, such as claude.ai), `plugin` (comes with a plugin), `harness` (ships with a client such as Codex `.system` skills or bundled plugins), `distro` (installed by the OS distribution, such as Omarchy symlinks), `unknown` |
| `installer` | The concrete plugin, client, distro, or sync source (`claude.ai`; `Grok Build or Grok Bot` for `~/.cursor/plugins`; `nix` for a `/nix/store` link) |
| `group` | The owner group surfaces list it under: `mine`, `account`, `plugin`, `harness`, `distro`, `unknown`, `inactive` (see [vocabulary](vocabulary.md)). Every surface reads it instead of re-deriving it; older snapshots omit it and surfaces apply the same rule |
| `linkedFrom` | For a skill reached through a symlink you own: the folder it points into, home shortened to `~` |
| `state` | `active`, `disabled`, `installed` (present, no enabled flag stated), `inactive` (on disk but not registered or enabled: stale plugin cache, cache-only Codex plugin) |
| `enabled` | Only set when a client configuration states it |
| `canDisable` / `canRemove` | `yes`, `via-plugin`, `per-client`, `via-owner`, `in-client` (only inside the agent's own app or menu; no command exists, for example Cursor marketplace plugins), `no`, `unknown` |
| `manageActions` | Plugins only: the `manage plugin` actions available now (`remove`, `disable`, `enable`), each delegated to the agent's own command. Absent when the agent has none |
| `how`, `configPath` | The exact place to change it |
| `disabledFor` | Only on a `disabled` record: the clients the disable applies to, because they read the config it lives in (for example `["codex"]` for `[[skills.config]]` in `~/.codex/config.toml`, or `["claude"]` for a project server in `disabledMcpjsonServers`). A shared skill can be off for some readers and on for others. Absent means every client that reads the record honours it: plugin disables, in-file MCP flags, and snapshots written before the field existed |
| `toggleFor` | The readers with a documented per-agent switch that `manage skills\|mcp disable\|enable NAME --client CLIENT` can flip (see Manage → Per-agent switches). Absent for plugin contents and for records no reader can switch |

#### Who put it there (attribution rule)

A skill is only "yours" with evidence. In order, the first match wins:

1. It comes with a plugin: `plugin` (or `harness` for a client's bundled
   plugin).
2. Its real file is in a distro root (Omarchy's `default/agents/skills`), or
   it is a symlink into `/usr/share`, `/opt`, or `/nix/store`: `distro`
   (installer `omarchy`, `nix`, or none). A target in `/opt` that you own
   (you put it there) falls through to rule 6 instead.
3. The client ships it (Codex `skills/.system`, Grok Build
   `bundled/skills`): `harness`. A system-scope source: `distro`.
4. A skills CLI lock entry covers it: `skills-cli`; surfaces show the lock's
   source next to it ("You, with the skills CLI (owner/repo)").
5. It is in `~/.claude/skills/synced/`: `sync` from `claude.ai`, in its own
   **From your Claude account** group, whether you uploaded it or Anthropic
   pushed it to every account.
6. A real folder in `~/.agents/skills` (the skills CLI's install root) with
   no lock entry, or a symlink that resolves into one (such as
   `~/.claude/skills/norte -> ../../.agents/skills/norte`): `user` when you
   own the folder (same owner as the home folder). You copied it there, or a
   repo's install script did it for you, so it is listed under **Yours** as
   "You, by hand". The link only says how a client reaches the shared folder,
   so it gets no `linkedFrom`. A folder there that someone else owns is
   `unknown`.
7. Any other symlink whose target you own: `user`, with `linkedFrom` naming
   the skill folder ("You, linked from ~/src/skills/deploy"), or the file
   itself when the link resolves to a file not named `SKILL.md`. The home
   folder being a link itself (`/home` -> `/var/home`) does not count, and
   paths stay under `~`. A symlink to someone else's file is `unknown`.
8. Anything else (a real folder in a client's own skill folder such as
   `~/.claude/skills` or `~/.codex/skills`, a project's skill folders, a
   `--skill-root`, or another shared root such as `~/.cloud/skills`):
   `user`. That is where people write skills by hand, and no tool we know
   drops skills there without a lock entry or a plugin, so a hand-written
   skill is never called unknown.

Surfaces label a `user` skill with no `linkedFrom` and no lock source
"You, by hand". Distro, plugin and client skills match an earlier rule, so
they never reach rules 6 to 8 and never show under **Yours**.

MCP servers in your own or your project's config files are `user`: whoever
typed the entry, it is your configuration. Servers from a plugin follow the
plugin, and system-scope (managed) files are `distro`.

Evidence used: Claude `plugins/installed_plugins.json`, `enabledPlugins`,
`skillOverrides` (`"off"`) and `permissions.deny` `Skill(name)` rules in
`settings.json`/`settings.local.json`; Gemini CLI and Qwen Code
`skills.disabled` and `mcp.excluded`; Crush `options.disabled_skills`;
Codex `[plugins."name@marketplace"]` and `[[skills.config]]` in `config.toml`;
OpenCode `permission.skill`. Client tombstone folders (`.trash`, `.staging`)
are never scanned.

`query --evidence mine` lists what you installed (`user`, `skills-cli`,
`sync`; account-synced skills count here even though `ls` shows them in
their own group); the default `important` evidence hides `harness`, `distro`, and
`inactive` records. `--installed-by` and `--state` filter directly, and the
summary prints a per-owner skill count.

For Codex, marketplace discovery follows local `[marketplaces.*]` entries in
`$CODEX_HOME/config.toml` and the CLI-managed marketplace roots below
`$CODEX_HOME/.tmp/`. The scanner reads those local manifests without fetching
or upgrading a marketplace. Installed plugin manifests are scanned together
with plugin-root `SKILL.md` files and `.mcp.json` declarations, so bundled
child artifacts remain visible as static evidence while commands and MCP
endpoints are never executed.

Plugin records are occurrence records for installed/cache roots only. Each one
sets `isInstalled: true`, and `marketplaceName` identifies a local cache or
marketplace namespace when the path establishes one. A marketplace checkout is
catalog evidence: its `marketplace.json` is retained, but plugin entries from
that catalog are not promoted to installed plugins. If one physical plugin
ships several client-specific manifest variants, the scanner emits one record
and scans its bundled skills and MCP configuration once. Child records use the
`plugin` origin for user/plugin bundles and `managed` for client-managed
bundles, so consumers can explain both ownership and installation state
without treating a catalog entry as installed.

Skill records also carry an optional `contentFingerprint`. It is salted for the
current scan and is intended only for grouping byte-identical `SKILL.md`
occurrences in a frontend; it is not stable across scans and must not be used
as a persisted identity. `isSymlink` is true when the file itself or any
parent path component is a symlink. A frontend can therefore collapse records
with the same content fingerprint, retain every `path` as location evidence,
and warn only when those locations resolve to different canonical targets.

Useful flags include `--home` for fixture/sandbox testing (with `--home`,
`XDG_CONFIG_HOME`, `XDG_STATE_HOME`, `XDG_CACHE_HOME`, `XDG_DATA_HOME`, and
the client path variables such as `CODEX_HOME` and `CLAUDE_CONFIG_DIR` are
ignored unless they point inside that home, and the hidden-agents preference
is read from `<home>/.config/loadglass/config.toml`; `LOADGLASS_CONFIG`
still names a file explicitly. So a sandbox scan never reads your real
configuration, skills lock, or hidden agents), repeated
`--workspace` for multi-root projects, `--client` to filter clients,
repeated `--skill-root` for authorized Cowork skill folders,
and repeated `--workspace-client PATH=client[,client]` to preserve per-workspace
client enablement,
`--include-system`, `--no-global`, `--timeout 30s`, and bounded traversal flags
(`--max-file-bytes`, `--max-entries`, and `--max-depth`). `--progress jsonl`
provides a small machine-readable event stream; `--progress off` is quiet.

The process exits 0 for a complete snapshot, 3 when recoverable diagnostics
make the snapshot partial, and 4 when cancelled or timed out. "Partial"
means the scan could not read something. Informational diagnostics, currently
`skills.lock.entry.not_installed` and `skill-frontmatter-invalid`, are listed in `diagnostics` (severity
`warning`) but never make a snapshot partial; `doctor` shows them as notes. A cancelled scan
never replaces an existing output file.

### Exit codes

| Code | Meaning |
| --- | --- |
| 0 | Success. `ls`, `show`, and `doctor` also exit 0 when the scan was partial, because they still list everything they found; `ls` prints `partial scan: N problems, run `loadglass doctor`` on stderr so a short list is never a mystery. |
| 1 | Failure: unreadable or invalid input, a name `show` cannot find (with `--json` too: an `error` object `{code: "not-found", message, query}` on stdout beside the empty `skills`, `mcps`, and `plugins` arrays), `doctor` found errors, or `diff --exit-code` found changes. |
| 2 | Usage error: a filter names a value no record can have. `--client`, `--for`, `--workspace-client`, `query --installed-by`, `--state`, `--transport`, `--scope`, and `ls --owner` are checked, and the message lists the valid values. An unknown value never silently returns an empty list. |
| 3 | `scan` and `query` finished with a partial snapshot. |
| 4 | Cancelled or timed out. |

### Effective per-client view

`ls --for <client> [--workspace PATH] [mcps] [--json] [--all]` answers "what
does this client actually load here?". For each case-insensitive name:

1. Candidates are the client's own records plus shared `~/.agents` skills it is
   compatible with. Stale caches never load (listed with `--all`).
2. Workspace beats global; the client's own folder beats the shared root; then
   higher source precedence; then path order. Symlinks to the winning file are
   folded into it.
3. Disabled candidates do not load; the first enabled one is `effective`, the
   rest are `shadowed`. A disable counts only for the clients in its
   `control.disabledFor`: a skill turned off in Codex's `config.toml` or by a
   Claude `Skill(name)` deny rule still loads in Cursor, Copilot, VS Code,
   OpenCode, and the other clients that read the same folder but never read
   that config. Its reason then ends in
   `disabled only for codex (~/.codex/config.toml)`. A turned-off plugin's
   skills stay disabled for every client that reads the plugin.

Each row carries a stable, home-relative `reason`, for example
`effective · workspace overrides global`, `effective · via plugin figma`,
`shadowed by the global copy at ~/.claude/skills/x/SKILL.md`,
`disabled in ~/.codex/config.toml`, or `disabled: plugin figma is turned off`.
One workspace is resolved at a time.

### Context cost

Harnesses that follow the Agent Skills format use progressive disclosure: every
available skill's `name` and `description` stay in the model's context so it
can decide when to use one, while the rest of `SKILL.md` loads only when the
skill is used. Bundled scripts and reference files load later still, if at all.

Each skill carries an **estimate** of both costs:

| Field | Meaning |
| --- | --- |
| `alwaysOnTokens` | Frontmatter `name` + `description` characters / 4, rounded up |
| `fullTokens` | Whole `SKILL.md` characters / 4, rounded up |
| `method` | `chars/4` |

This is a heuristic, not a tokenizer: real counts vary by model and by how a
harness formats its skill list. It reuses the text the scan already read, so
it is bounded by `--max-file-bytes`; bundled resources are not counted. MCP
servers carry no estimate: their tool lists are only known at runtime, so the
cost is `unobserved` in static scans.

`show` prints `Context: ~N tokens always loaded, ~M when used (estimate)`.
`ls --for <client>` ends with `Always-on context for <client>: ~N tokens across
K skills (estimate)`, summing effective skills only, and its `--json` rows
carry `alwaysOnTokens`. The plugin shows the same as a "Context" line in the
inspector.

### Mounts, copies, and drift

Every skill carries a `group` summary for all skills that share its name
(case-insensitive):

| Field | Meaning |
| --- | --- |
| `id` | Stable across scans for the name |
| `mountCount` | Paths, including symlinks, that reach this record's real file |
| `copyCount` | Distinct real files with this name that a client loads (inactive caches excluded) |
| `drift` | `version` when declared versions differ, `content` when files differ, else `none` |
| `canKeep` | Present and `true` when `manage dedupe` could keep this copy and link at least one other copy to it (snapshot evidence; the CLI re-checks the disk). Surfaces show "Keep this one" only here |

`ls` prints `×N` for mounts and `N copies (differ)` for diverged copies; `show`
lists the other copies with the verdict. The plugin shows the same as a
`N copies ≠` badge and a "Copies" line in the inspector, and every surface
offers "Keep this one" on copies with `canKeep` (see Duplicate copies).

### skills CLI lockfile provenance

Skills installed with the [`skills`](https://github.com/vercel-labs/skills) CLI
carry `lockfileProvenance` and `control.installedBy = "skills-cli"`:

- **Global lock** — `$XDG_STATE_HOME/skills/.skill-lock.json`, else
  `~/.agents/.skill-lock.json` (v3). It applies only to global skills whose real
  path is under `~/.agents/skills` (or entries with `installMode: "copy"`), so a
  hand-made skill that happens to share a name is not attributed to the CLI.
  `lockScope` is `global`; `source`, `sourceURL` (redacted), `reference`,
  `commit`, and `skillPath` are copied, and `installedAt` / `updatedAt` when the
  lock records them as RFC 3339 times (anything else is dropped). The global
  `skillFolderHash` is a GitHub tree SHA and is intentionally not reported as
  `contentHash`.
- **Project lock** — `skills-lock.json` next to, or up to two levels above, a
  skills root (v1 and v2). `lockScope` is `project`. For v2, the scanner
  recomputes the portable folder hash offline (same algorithm as the `skills`
  CLI) and sets `hashStatus` to `match`, `modified` (files edited since
  install; `doctor` reports a note), or `unknown`.
- Malformed locks produce a `skills.lock.invalid` diagnostic; the skills are
  still listed. A lock entry whose skill is not installed in any scanned
  folder produces an informational `skills.lock.entry.not_installed`
  diagnostic (``The lock file lists `name` but it is not installed``). It does
  not make the scan partial or change any exit code. No network is used — "update available" is M3 work.

Human views (`ls`, `show`, `doctor`, `diff`, and `query --format table`)
print home-relative paths as `~/…`, and strip control characters, escape
sequences, and bidirectional overrides from every snapshot string, so a hand-edited
baseline or a hostile file name cannot write to your terminal. `--json` keeps
the exact values (the serializer escapes them).

`show <name>` prints the source, ref, commit, lock status, and the day it was
last updated (`Updated: 2026-12-01 (installed 2026-11-02)`) when the lock has it;
`control.how` reads, for example, ``Remove with `npx skills remove -g name` ``.

## Skill reader

`files` lists the files in one skill's folder and `read` returns one typed
file. Both are read-only, and both select a skill the same way `manage link`
does: by name, folder name, or record id. When copies with different content
exist in different folders, the command stops and asks for `--from <client>`
(`shared` for `~/.agents/skills`). They take the scan flags (`--home`,
`--workspace`, …) and `--input` to reuse a saved snapshot instead of scanning.

```sh
loadglass files pdf-tools                 # the tree, human
loadglass read pdf-tools                  # SKILL.md, coloured on a terminal
loadglass read pdf-tools scripts/run.py --json
loadglass read twin --from codex --json   # one of two differing copies
loadglass scan --progress off > snap.json
loadglass read pdf-tools reference/api.md --input snap.json --json
```

Opening a skill means its `SKILL.md`. A folder without one (or whose
`SKILL.md` is a link that leads nowhere) is not a valid skill: the error says
so (`invalid-skill`) instead of showing an empty view.

The reader's folder is the one the skill is installed in: the folder holding
the scanned `SKILL.md`, resolved to its real path (so a skill folder that is
a link into a dotfiles repository works). It is never the folder a linked
`SKILL.md` points into. When `SKILL.md` itself is a link to a file outside
that folder, `files` lists the folder with `SKILL.md` as a `link` with
`inside: false`, and `read` refuses it with `outside-folder` like any other
escaping link; nothing beside the link's target is listed or read. (`manage
link` still links the folder `SKILL.md` really lives in.)

The file is opened once, without following a final link and without waiting
on a pipe (`O_NOFOLLOW | O_NONBLOCK` on Unix), and the opened handle is
checked: it must be a regular file, and on Linux and macOS its real path must
still be inside the folder. A path swapped for a link or a pipe between the
check and the open is refused, not followed.

**Bounds.** Every path is resolved and must stay inside the skill's real
folder: `../`, absolute paths elsewhere, and links whose target is outside are
refused (`outside-folder`, with the link target). The tree stops at 2,000
entries (`truncated: true`) and 8 levels (deeper folders are listed with
`depthLimited: true`), never lists `.git`, collapses `node_modules` to a
count, and lists every symlink as a `link` with its target and whether that
target is `inside` the folder, without following it. Text is capped at 512 KB
(`truncated: true`; `size` is always the whole file); files over 20 MB are
never opened (`too_large`). Text that is not UTF-8, or holds NUL bytes, is
`binary`. Fonts, PDFs, archives, and notebooks get no preview (a notebook is
shown as JSON code).

**Secrets.** Literal secrets are found with the same detector the scanner
uses for MCP configuration (token shapes, values under secret-looking names,
`Bearer …`, URL passwords and secret query values), plus the body lines of
PEM private keys (`-----BEGIN … PRIVATE KEY-----` to `-----END …`; the
marker lines stay visible), and masked by default: each
secret byte becomes `*`, so lengths and offsets do not change, and the segment
carries `"secret": true`. The plain value is only in the output with
`--reveal`. `secretCount` says how many there are either way.

**Human output.** `files` prints an indented tree with sizes. `read` prints the
text (token colours on a colour terminal, never in a pipe) and notes on stderr
when the text was truncated or secrets were masked; images, binaries, and
large files print one metadata line.

### Reader JSON contract

`loadglass schema reader` prints the JSON Schema
([`schemas/skill-reader-v1.schema.json`](../schemas/skill-reader-v1.schema.json)).
It is versioned separately from the inventory snapshot, which these commands
do not change. Both commands add `skill` (the name as asked for).

`files --json`:

```json
{
  "skill": "kitchen-sink",
  "root": "~/.claude/skills/kitchen-sink",
  "entries": [
    { "path": "SKILL.md", "name": "SKILL.md", "depth": 0, "kind": "file", "size": 302 },
    { "path": "scripts", "name": "scripts", "depth": 0, "kind": "folder" },
    { "path": "scripts/run.py", "name": "run.py", "depth": 1, "kind": "file", "size": 261 },
    { "path": "node_modules", "name": "node_modules", "depth": 0, "kind": "collapsed", "count": 5 },
    { "path": "escape", "name": "escape", "depth": 0, "kind": "link", "target": "../../outside", "inside": false }
  ],
  "truncated": false,
  "maxEntries": 2000,
  "maxDepth": 8
}
```

Entries are depth-first, folders before files, with `SKILL.md` first. `path`
is what `read` takes.

`read --json` returns `path`, `size`, and `kind`, plus fields per kind:

| `kind` | Fields |
| --- | --- |
| `markdown` | `frontmatter` (when the file starts with a `---` block: `fields` with `name`/`description`/`version`, `problem`, `bodyLine`), then the text fields |
| `code` | `language` (the grammar name: `Python`, `TOML`, `TypeScript`, `Bourne Again Shell (bash)`, …), then the text fields |
| `text` | the text fields |
| `image` | `format` (`png`, `jpeg`, `gif`, `webp`, `bmp`, `ico`, `svg`), `width`, `height`, `file` (the real absolute path, inside the folder) |
| `binary` | `mime` |
| `too_large` | `mime`, `limit` (20971520) |

The text fields are `truncated`, `highlighted`, `secretCount`,
`secretsRevealed`, and `lines`. Each line is an array of segments, and the
segments' `text` joined is the line (without its line break), so a surface in
any language renders a line by concatenating them. A segment has `text`, an
optional `class`, and `secret: true` when it is part of a literal secret:

```json
{
  "path": "config/app.toml", "size": 69, "kind": "code", "language": "TOML",
  "truncated": false, "highlighted": true, "secretCount": 0, "secretsRevealed": false,
  "lines": [
    [{ "text": "# App settings", "class": "comment" }],
    [{ "text": "[", "class": "punctuation" }, { "text": "server", "class": "type" }, { "text": "]", "class": "punctuation" }],
    [{ "text": "host", "class": "key" }, { "text": " " }, { "text": "=", "class": "punctuation" }, { "text": " " }, { "text": "\"127.0.0.1\"", "class": "string" }]
  ]
}
```

Token classes are semantic, never colours; each surface maps them to its own
theme. The set is part of the contract and stays small: `keyword`, `string`,
`comment`, `number`, `function`, `type`, `constant`, `key`, `operator`,
`punctuation`, `heading`, `link`, `emphasis`, `strong`, `code`. Highlighting
uses syntect with two-face's grammars (syntect's defaults plus TOML,
TypeScript, Dockerfile, and others) on a pure-Rust regex engine; a Markdown
frontmatter block is highlighted as YAML. Only the first 128 KB of a file get
classes (the grammars cost about 6 ms per KB; a full 512 KB file would take
seconds), so later lines of a longer file come back as plain segments while
`highlighted` stays true. Files with a line over 16 KB, or a
grammar error, come back with `highlighted: false` and no classes. `read
--no-highlight` skips it.

Errors are an object on stdout with exit status 1 (the same shape as
`show --json`); the message is actionable and paths in it are relative to the
skill folder or shortened to `~`:

```json
{ "error": { "code": "outside-folder", "skill": "kitchen-sink", "path": "escape-file.txt",
  "target": "../../outside/private.txt",
  "message": "escape-file.txt is a link to ../../outside/private.txt, outside the skill folder; Loadglass does not follow it" } }
```

Codes: `not-found` (no such skill when there is no `path`, no such file when there is), `ambiguous` (add
`--from`), `invalid-skill` (no `SKILL.md`), `outside-folder`, `hidden`
(inside `.git`), `is-folder`, `permission-denied`, `io-error`, `scan-failed`.

**In-process API.** The desktop app and the TUI call
`inventory_core::reader` directly instead of the CLI: `SkillFolder::open(path)`
(a skill folder or its `SKILL.md`), then `list_files()` and
`read(path, &ReadOptions)`. In Rust, `TextBody` keeps the text and byte
ranges: each `Line` has a `range` and `Span`s (`range`, `class`, `secret`)
that cover it exactly, and `span_text`/`line_text` slice them. Highlighting is
the `highlight` cargo feature of `inventory-core` (on by default); without it,
grammars are not loaded, so code is typed as `text` and nothing carries a
class.

## Baseline and diff

Save a snapshot once, then ask what changed since:

```sh
loadglass scan --save-baseline            # default baseline location
loadglass diff --baseline                 # baseline vs a fresh scan
loadglass diff old.json new.json          # two saved snapshots
loadglass diff old.json --json            # baseline file vs fresh scan, JSON
loadglass diff --baseline --exit-code     # exit 1 when anything changed
```

`scan --save-baseline [PATH]` writes the complete v3 snapshot atomically
(temporary file plus rename) and prints where it was saved instead of printing
the JSON. Without `PATH` it uses
`$XDG_STATE_HOME/loadglass/baseline.json`, or
`~/.local/state/loadglass/baseline.json` when `XDG_STATE_HOME` is
unset or relative; the directory is created when needed. `diff --baseline` falls
back to the pre-rename `skills-mcp-visualizer/baseline.json` there until a
new baseline is saved. `--output` still
writes its own copy.

`diff OLD [NEW]` compares two snapshots; without `NEW` it runs a fresh scan with
the same scan flags as `ls` (`--workspace`, `--client`, `--timeout`, ...).
`diff --baseline [NEW]` uses the default baseline as `OLD`. Either snapshot may
be `-` to read it from stdin.

Skills, MCP servers, plugins, and marketplaces are matched by stable `id` and
reported as **Added**, **Removed**, or **Changed**. A changed record lists every
differing field as a dotted camelCase path from the snapshot contract, such as
`summary`, `version`, `endpoint`, `transport`, `enabled`, `path`,
`control.state`, or `control.installedBy`, with the old and new values. An
absent optional field and `null` are equal. Volatile data never counts as a
change: scan metadata and timestamps, the per-scan salted
`contentFingerprint`, the `fingerprint` digest (its inputs are compared
directly), and record or diagnostic ordering. Diagnostics are compared by
`(path, code)` and reported as new or resolved; their ids and wording are
ignored.

The human output groups records with counts and ends with a one-line summary
such as `1 added, 0 removed, 2 changed; diagnostics: 1 new, 0 resolved.`
Colour is used only on a terminal and never when `NO_COLOR` is set. A warning
is shown when either snapshot is partial (missed records would look added or
removed) or when the snapshots cover different workspaces.

`--json` prints a stable structure: `old` and `new` (`source`, `status`,
`completedAt`), `summary` counts, `added`, `removed`, and `changed` records
(`kind`, `id`, `name`, `client`, `scope`, `path`, plus `fields[]` of
`{field, old, new}` for changes), `diagnostics.new` / `diagnostics.resolved`
(`path`, `code`, `severity`, `client`), and `warnings`. Records are sorted by
kind (skill, mcp, plugin, marketplace), then name, then id; fields by path;
diagnostics by path, then code. Values come from the already-redacted snapshot.

`diff` shortens home to `~` and truncates long paths in the middle, so the
folder at the start and the file at the end both stay visible. A snapshot with
an unsupported `schemaVersion` is rejected by version (and told to update
Loadglass when it is newer) before any field is read.

`diff` exits 0 whether or not anything changed. With `--exit-code` it exits 1
when there are changes, like `git diff --exit-code`. Unreadable, missing, or
invalid snapshots (wrong schema or producer) fail with a message naming which
snapshot was rejected; a missing default baseline asks you to run
`scan --save-baseline` first.

## Manage (opt-in)

The inventory commands never change anything. `manage` is the explicit,
opt-in exception: it delegates to the upstream `skills` CLI
(vercel-labs/skills) and `add-mcp`, plus one native, non-destructive link
operation and per-agent on/off switches. See ADR-018, ADR-022 and ADR-023 in
`docs/decisions.md`.

```sh
loadglass manage skills check                      # npx skills check --global
loadglass manage skills update [NAME] [--global]   # npx skills update
loadglass manage skills add owner/repo --skill web --agent claude --global
loadglass manage skills remove web --global        # only skills-CLI-owned skills
loadglass manage skills remove web --from codex    # one agent's copy, by its owner
loadglass manage mcp add https://mcp.example.test/mcp --name demo --agent cursor
loadglass manage mcp remove demo --agent cursor
loadglass manage link web --to codex               # symlink into another client
loadglass manage unlink web --from codex           # remove only that symlink
loadglass manage plugin remove superpowers         # the agent's own uninstall
loadglass manage plugin disable superpowers [--client claude]
loadglass manage plugin enable superpowers
loadglass manage skills disable web --client codex  # off for one agent (ADR-023)
loadglass manage mcp enable demo --client codex     # back on for one agent
loadglass manage dedupe web --keep ~/.agents/skills/web  # keep one copy, link the others
loadglass manage undo-dedupe                       # put the last dedupe's folders back
```

`unlink` is the undo for `link` and the uninstall for a skill you linked by
hand: it removes the entry in the client's global skills directory only when
that entry is a symlink, and leaves the folder it points to alone. A real
folder is refused with a message naming the tool that should remove it.

`skills remove NAME --from CLIENT` removes one agent's copy with whatever
owns it (`--global` picks the global copy when there is also a project one):

- a copy the skills CLI installed, its folder or its link, runs `npx skills
  remove NAME --agent <id>` (plus `--global` for the global lock) so the lock
  stays right; `--from shared` (`~/.agents/skills`) removes it for every agent
  reading that folder, and the plan says so;
- a link you made runs `unlink`;
- a real folder no tool owns is **moved** to the backup folder `dedupe` uses
  (`~/.local/state/loadglass/backups/<UTC time>/`), never deleted;
  `undo-dedupe` moves it back. When several agents read that folder (or
  `--from shared`), the plan says that every one of them loses the skill;
  agents that read it directly are named, not blocked. It is refused while
  another agent links to it (the link would dangle), and a copy a plugin, the
  agent itself, an account sync, the OS or another tool would re-create is
  refused with what to do instead. Whether a copy is a link is decided by the
  entry itself, so an agent skills folder that is a link into a dotfiles
  repository still has real folders in it;
- an agent with no copy of its own (it reads another agent's folder) is
  refused with the `--from` that reaches that folder, and `skills disable
  NAME --client CLIENT` to turn it off only there.

The plan's action is `skills.remove`, `unlink`, or `skills.remove-copy`
(`plan.dedupe.operation` = `remove`; `result.copies[].status` = `removed`).
Paths in the plan, the run's result lines, the diff, the `Undo:` line and
progress messages use `~`; `--json` keeps absolute paths.

Every action is a **dry run** unless `--yes` (`-y`) is given. The dry run
prints the exact command, the environment it adds, why, and whether it uses the
network, then exits 0:

```text
Dry run: nothing was executed.
  Action:   skills.add
  Command:  npx --yes skills@1 add owner/repo --skill web --agent claude-code --global --yes
  Env:      DISABLE_TELEMETRY=1 DO_NOT_TRACK=1
  Why:      Install skills from `owner/repo` with the skills CLI (global).
  Network:  yes, only when executed: npx downloads the tool from the npm registry, ...
Run the same command with --yes to execute it.
```

With `--yes` the command runs, its output streams through, and the CLI then
rescans and prints the same diff as `diff` (added, removed, and changed
records). `--json` prints `{dryRun, plan, result?}` on stdout, where `plan`
holds `action`, `explanation`, `command` (`program`, `argv`, `env`, `network`)
or `link` (`source`, `target`, `createsParent`, `undo`), and `notes`; an
executed run adds `result` (`status`, `exitCode`, `message`, `diff`). In JSON
mode the tool's own output goes to stderr. `--progress jsonl` streams
`{phase, status, message}` events for the steps `plan`, `check-tool`, `run`,
`rescan`, `diff`, and `done` or `failed`. `--home` and `--workspace` scope the
before/after scan and `link` targets.

Safety model:

- No shell: the argv is spawned directly. The child gets
  `DISABLE_TELEMETRY=1` and `DO_NOT_TRACK=1`, no stdin, its own process group,
  and a timeout (`--timeout`, default `120s`); on timeout or Ctrl-C the group
  is stopped and the rescan still shows any partial change.
- Upstream packages are pinned to the verified major (`skills@1`, verified on
  1.10.1; `add-mcp@2`, verified on 2.6.1). The upstream `--yes` is always
  passed so nothing prompts.
- Inputs are validated first: names match `^[A-Za-z0-9._-]{1,100}$`; clients
  must be registry ids (see Supported clients) and are translated to each
  tool's agent id (`claude` → `claude-code`, `copilot` → `github-copilot` for
  skills or `github-copilot-cli` for add-mcp, ...); sources are `owner/repo`,
  an `https://` URL, or an existing local path; values starting with `-` are
  refused. URLs with credentials or a query string are refused because they
  often carry tokens; headers and environment values are never passed, so
  secrets stay in the client's own configuration.
- `skills remove` checks the current scan first and refuses skills the skills
  CLI did not install, naming the owner and the `How:` guidance from `show`.
- `skills check` exits 1 upstream when updates or local changes exist; that is
  reported as a completed run, not a failure. It changes nothing, so `--yes`
  skips the before/after scan (steps `plan`, `check-tool`, `run`, `parse`).
  With `--json`, `result.check` is
  `{checkedAt, updates: [{name}], newInSources: [{source, count, names}],
  failedSources?, sourceCount?, warnings?, raw}` (`raw` is the tool's output,
  ANSI stripped, carriage-return redraws split into lines, and bounded).
  `failedSources` names sources the tool could not check (a failed
  "deleted skills" pass for an otherwise checked source is only a warning),
  and `sourceCount` is how many it fetched; `warnings` notes a total ("N skill(s) can be
  updated") that disagrees with the names read, or names that cannot reach an
  argv, which are left out. Stopping the check (Ctrl-C or SIGINT) reports
  `status: "cancelled"` with "Check cancelled"; it only reads, so nothing is
  left half done.
- The check always runs `npx skills check --global`. Without it skills@1
  checks the *project* in the current directory when that has a
  `skills-lock.json` ("No project skills to update"), which would be shown as
  global. The cache is therefore the global check, and only a successful
  `skills update --global` (or `update NAME --global`) prunes it; pass
  `--global` for global skills (the surfaces do).
- A check ends in one of three states, in human and `--json` mode alike:
  - `done`: every source was checked.
  - `partial` (exit 0): some sources failed (`failedSources`); the rest is in
    `result.check`, cached, and the human run prints "Partial result: …".
    What the previous cached check found for the failed sources (updates, by
    the global lock's source for each skill, and new-in-source entries) is
    kept, with a warning, rather than dropped.
  - `failed` (exit 1): nothing could be checked. `result.errorCode` is a
    stable word the surfaces translate, `result.message` is the English
    detail (home folder as `~`), and `result.output` holds the tool's output
    from both streams (stdout, then stderr without npm's upgrade notices),
    with the home folder shown as `~` like the message.
    The codes are `npx-missing` (no `npx` on PATH), `timeout`, `network`
    (npm or the tool could not reach the registry or GitHub: `ENOTFOUND`,
    `EAI_AGAIN`, `EADDRNOTAVAIL` in an offline sandbox, `ECONNREFUSED`,
    `ECONNRESET`, `ETIMEDOUT`, `ENETUNREACH`, …), `lock-invalid` (the skills
    CLI refused a corrupt global lock file; the message is its own `Error:
    [SKILLS_INVALID_GLOBAL_LOCK] … Fix or delete the file` line),
    `tool-error` (any other `Error:` line or non-zero exit; the message
    carries the tool's own words or its last stderr lines), `parse` (no line
    we recognise: `↑ NAME has an update`, `… can be updated`, `… up to
    date`; `output` holds the raw text rather than an empty list), and
    `sources-failed` (the tool ran, but every fetched source failed, so
    "all up to date" would be false; `result.check.failedSources` lists
    them). `errorCode` is absent on `done`, `partial` and `cancelled`.
  The last good result is cached at `$XDG_CACHE_HOME/loadglass/skill-updates.json`
  (`~/.cache/…`; inside `--home` when given) so the surfaces can show it after
  a restart; nothing checks in the background. A `failed` check never
  overwrites it: the cache keeps the last good result and gains
  `lastFailure: {at, errorCode, message}` until the next successful or
  partial check replaces it (no cache yet: nothing is written). A successful
  `skills update NAME --yes` (or `skills update --yes`) removes NAME (or
  every skill) from that cache.
- `link` creates exactly one symlink from the skill's folder into the target
  client's global skills directory (creating that directory if needed). It
  refuses when the target exists, never overwrites, and prints the undo:
  `rm <target>`.
- Errors are actionable: `npx` missing from PATH, a non-zero exit with the last
  stderr lines, a timeout, or a refused input.

### Per-agent switches

```sh
loadglass manage skills disable grill-me --client codex   # off for Codex only
loadglass manage skills enable grill-me --client codex    # back on
loadglass manage mcp disable supabase --client codex
loadglass manage mcp enable docs --client claude --workspace ~/src/app
```

These turn one skill or MCP server off (or back on) for one agent, by writing
the setting that agent documents, and nothing else. Other agents that read
the same folder or server keep loading it. It is the one place `manage` edits
client configuration itself (ADR-023), so the edit is deliberately small:

| Agent | Skill switch | MCP server switch |
| --- | --- | --- |
| Codex | `[[skills.config]] path = ".../SKILL.md"`, `enabled = false` in `$CODEX_HOME/config.toml`; enable removes that entry | `enabled = false` under `[mcp_servers.NAME]`; enable removes it |
| Claude Code | `skillOverrides["NAME"] = "off"` in `~/.claude/settings.json`; enable also drops a `Skill(NAME)` deny rule in the user settings files | project `.mcp.json` only: `disabledMcpjsonServers` in `.claude/settings.local.json` |
| Gemini CLI | `skills.disabled` in `~/.gemini/settings.json` | `mcp.excluded` in the settings file that defines the server |
| Qwen Code | `skills.disabled` in `~/.qwen/settings.json` | `mcp.excluded` in the settings file that defines the server |
| Crush | `options.disabled_skills` in `crush.json` | none documented |
| OpenCode | (rule format changed in v2; read only) | `enabled: false` (v1 `mcp.NAME`) or `disabled: true` (v2 `mcp.servers.NAME`) |
| Kiro CLI, Roo Code, Factory Droid, Antigravity | none documented | `"disabled": true` in the server entry |

Other agents document no per-item switch Loadglass can write (some only have
an in-app toggle whose storage is not documented); the command refuses and
`show`'s `How:` line stays the guidance. Plugin contents are refused: turn the
plugin off instead. `control.toggleFor` in the snapshot lists exactly the
agents this command accepts for a record, so every surface offers the same set.

The dry run prints the file and a unified diff of the edit (lines that may hold
secrets, such as `env` or long minified lines, are hidden), the undo command,
and `Network: no`. Safety:

- Format-preserving: TOML is edited with `toml_edit`; JSON and JSONC with a
  span-splicing editor that keeps comments, key order, indentation, and
  trailing commas. Each edit must re-parse and equal the original value with
  exactly that one change, or it is refused. Turning something back on
  removes the key (and an object or list it leaves empty), so a
  disable/enable round trip restores the file byte for byte.
- A file that does not parse is refused with its line number; nothing is
  written.
- `--yes` re-reads the file and refuses if it changed since the plan, copies
  the previous contents to `<file>.loadglass.bak`, and replaces the real file
  atomically (symlinked dotfiles stay links; permissions are kept; new files
  are created owner-only). Then it rescans and prints the diff, like every
  `manage` run.
- A name matching several config files of the same agent asks for
  `--file PATH`.

### Plugins

`manage plugin remove|disable|enable NAME [--client CLIENT]` never deletes or
edits plugin files: it runs the agent's own command, the same dry run first,
`--yes`, rescan, and diff as every other action (ADR-022). NAME is resolved
against the current scan; when several agents have a plugin with that name,
`--client` picks one. Uninstalling a plugin also removes the skills and MCP
servers it bundles, and the plan says how many.

| Agent | Remove | Disable / enable | Source |
| --- | --- | --- | --- |
| Claude Code | `claude plugin uninstall NAME@MARKET --scope user` | `claude plugin disable\|enable NAME@MARKET --scope user` | [CLI reference](https://code.claude.com/docs/en/plugins/cli-reference) |
| GitHub Copilot CLI | `copilot plugin uninstall NAME[@MARKET]` | `copilot plugin disable\|enable NAME[@MARKET]` | [plugin reference](https://docs.github.com/en/copilot/reference/copilot-cli-reference/cli-plugin-reference) |
| Codex | `codex plugin remove NAME@MARKET` (codex-cli 0.174.0 `--help`) | none: `/plugins` menu, or `enabled = false` under `[plugins."NAME@MARKET"]` | [Codex plugins](https://developers.openai.com/codex/plugins) |
| Gemini CLI | `gemini extensions uninstall NAME` | `gemini extensions disable\|enable NAME --scope user` | [extensions reference](https://geminicli.com/docs/extensions/reference) |
| Cursor (marketplace) | none: Settings → Plugins, or `/plugins` in `cursor-agent` | none: Settings → Plugins | forum reports only; `canRemove`/`canDisable` are `in-client` |
| VS Code, OpenCode local plugins | none | none | steps in the refusal |

Only user-scope Claude Code installs get a command; project and local
installs belong to one project. Plugins that ship with an agent (Codex
`openai-bundled`) cannot be removed. An enable is only offered while the
plugin is off, and a disable otherwise, including when its state cannot be
read (Gemini's `extension-enablement.json`, Copilot's `config.json`
`installedPlugins`). Asking for the state a plugin is already in prints
"already on/off. Nothing to do." Everything else is refused before anything
runs, exits 1, and prints numbered steps for doing it in the agent itself.

### Duplicate copies: `dedupe`

`dedupe SKILL --keep COPY` resolves duplicate and drifted copies (the `×2` and
`2 copies (differ)` badges): it keeps one copy and replaces each other copy
with a symlink to it, the layout the skills CLI itself uses. `COPY` is the
kept copy's folder or `SKILL.md` path (`~/` works) or its record id from
`scan --format json`.

The dry run lists the kept folder, each folder it would replace with the
agents that read it, which files differ (`differs:`, `only in this copy`,
`only in the kept copy`; names only, never contents), the copies it leaves
alone and why, and where backups go. With `--yes`, each replaced folder is
**moved** to `~/.local/state/loadglass/backups/<UTC time>/` (`$XDG_STATE_HOME`
when set; inside `--home` when that is given), never deleted, and only then
replaced by the link. Each move is recorded in a `manifest.json` there
before it happens (if that write fails, the copy is not touched), so even an
interrupted run can be undone. The undo command repeats `--home` when it was
given. Then the CLI rescans and prints the diff and the undo:

```text
  ✓ ~/.claude/skills/web — backed up to ~/.local/state/loadglass/backups/20261208T101500Z/01-claude-skills-web
Undo: loadglass manage undo-dedupe ~/.local/state/loadglass/backups/20261208T101500Z
```

`undo-dedupe [BACKUP]` (dry run first, like every action) removes those links
and moves the folders back; without an argument it picks the most recent
backup with something left to restore. A link or folder changed since is left
alone and reported.

Copies are left alone, with the reason, when:

- a tool would put them back: the skills CLI lock (keep that copy instead, or
  `manage skills remove NAME` first), a plugin, an agent's bundled skills, an
  account sync, or the OS;
- they are in another scope. A global copy only replaces other global
  copies, and a project copy only other copies in the same project: projects
  keep their own skills on purpose, and a link inside a repository would point
  into one person's home;
- an agent that reads them is not documented to load linked skill folders
  (Claude Code, Codex, Copilot CLI, Gemini CLI, OpenCode, Pi, Qwen Code, Crush,
  Cline and Factory Droid are) and does not read the kept copy directly, so
  linking never hides a skill from an agent;
- they are already a link, or nested in the kept copy.

A copy that changes between the plan and the run (for example it became a
link) fails on its own; the others still run, and the result is `partial`
with the undo for the ones that changed. `--json` adds `plan.dedupe`
(`operation`, `skill`, `keep`, `replace[]` with `folder`, `clients`,
`backup`, `linkTo`, `differences`, `skipped[]`, `backup`, `undo`) and, when
executed, `result.copies[]` (`folder`, `status`: `linked`, `restored`,
`removed` (`skills remove --from`), `failed` or `not-run`, `message`),
`result.backup`, and `result.undo`.
Progress uses the link steps (`plan`, `run`, `rescan`, `diff`), with one
`run` event per backup and link (`1/2 Backing up …`). See ADR-024.

`show` adds a `Manage:` line with the suggested command: `manage skills
update/remove NAME` for skills the skills CLI owns, otherwise `manage link
NAME --to <CLIENT>`, plus `manage dedupe NAME --keep <PATH>` when the skill
has several copies; for a plugin, its `manage plugin …` commands, or the
agent where it can be changed by hand.

Upstream gaps: `add-mcp` 2.6.1 does not update servers; re-run `mcp add` to
replace one. `skills` has no per-agent `update`. Agents the upstream tools do
not support (for example `cowork`, or `vscode` for skills) are refused with
the supported list.

## New versions (opt-in)

```sh
loadglass update --enable-check   # turn on the daily check (saved for every surface)
loadglass update --check          # check now if the last check is a day old, else the cached answer
loadglass update                  # the saved state, offline
loadglass update --skip 0.3.0     # never mention 0.3.0 again (--unskip forgets it)
loadglass update --disable-check
loadglass version --json          # {"version": "0.3.0", "schemaVersion": 3}
```

The check is **off by default** and only tells you; it never downloads a
release, replaces a file, or runs anything (signed self-update is a later
phase of #103). When on, `update --check` makes one HTTPS request for the
static release asset
`https://github.com/miguelcorderocollar/loadglass/releases/latest/download/loadglass-latest.json`
(not the rate-limited REST API), at most once a day, with a 5 s timeout, a
64 KiB size cap, and the User-Agent `loadglass/<version>` and nothing else.
The outcome is cached in `$XDG_CACHE_HOME/loadglass/update.json`
(`~/.cache/…`; inside `--home` when given, and the preference is then
`<home>/.config/loadglass/config.toml` even when `LOADGLASS_CONFIG` is set),
which is what the surfaces read. A failed check (no network, a 404 before a release has a manifest, a
timeout, a bad or oversized manifest) is cached as "couldn't check" with a
stable `errorCode` (`network`, `timeout`, `http`, `tooLarge`, `malformed`,
`unsupported`), exits 0, and is retried an hour later after `network` or
`timeout`, a day later otherwise. Turning the check on
clears that cache, so the first check runs at once.

A version is offered only when it is newer than the running one (semver;
never a downgrade, the same version, or a prerelease) and the release
manifest lists an asset for this platform (`linux-x86_64`, `linux-aarch64`,
or `macos-universal`), so Mac users hear about a release only once its zip
is attached. Links are only ever this repository's GitHub pages.

The preference lives in the shared `config.toml` beside the hidden agents:

```toml
[update]
check = true
skip_version = "0.3.0"
```

Off switches, strongest first: a build made with
`LOADGLASS_UPDATE_EXPLANATION="Updated by <package manager>"` set at compile
time (for packagers; the text is shown instead and `--enable-check` is
refused), the environment variable `LOADGLASS_NO_UPDATE_CHECK=1`, and the
preference. `LOADGLASS_UPDATE_MANIFEST_URL` points the check at another
manifest (HTTPS, or plain HTTP to a loopback test server).

The report (`--json`) names how this copy was installed and the one command
or link that updates it: `installScript` (the `install.sh` command, with
`--prefix` when it is not `~/.local`), `pacman` (from `pacman -Qo` on the
binary, read-only; `sudo pacman -Syu`, or the AUR helper for an AUR
package), `homebrew` (`brew upgrade loadglass`), `source` (a binary in a
cargo `target/` folder: `git pull` and rebuild), `macosApp` (the bundled CLI:
a download link), or `unknown`. When the CLI did not come from `install.sh`
but the Omarchy plugin is a git clone, `install.pluginCommand` is
`omarchy plugin update miguelcorderocollar.loadglass`.

```json
{
  "currentVersion": "0.2.0", "schemaVersion": 3, "enabled": true,
  "status": "available", "checkedNow": true, "checkedAt": "2026-12-12T10:00:00Z",
  "latestVersion": "0.3.0",
  "notesUrl": "https://github.com/miguelcorderocollar/loadglass/releases/tag/v0.3.0",
  "platform": "linux-x86_64",
  "install": {"method": "installScript", "command": "curl -fsSL … -o install.sh && sh install.sh"},
  "configPath": "…/config.toml", "cachePath": "…/update.json"
}
```

`status` is `disabled` (with `disabledReason`: `preference`, `environment`,
or `packager`, plus `explanation`), `never`, `upToDate`, `available`,
`skipped`, or `error` (with `errorCode` and `error`). The desktop app and the
Omarchy plugin call `update --check --json` and show one quiet line ("Loadglass
0.3.0 is available · What's new · Copy command · Skip this version"), with the
toggle under Settings › Updates; the TUI shows a footer hint from the cache.
None of them sends a desktop notification.

`schemaVersion` (also in `version --json` and every snapshot) lets a surface
tell a CLI from another release apart from a broken one: the plugin and the
desktop app then say which side is too old and how to update it, even with
the check off.

The release workflow writes the manifest with `tools/release_manifest.py`:
`{version, tag, notesUrl, schemaVersion, assets: [{platform, name, sha256}]}`.

## Surface call contract

The first call for every frontend should be a single `scan --format json`
invocation. Keep that sanitized snapshot in memory and implement search,
filtering, counts, list/detail views, and redacted copy/open actions locally.
The snapshot contains occurrence IDs, source paths, client/scope/origin,
workspace names, source precedence, redacted MCP fields, fingerprints,
per-scan skill content identities, and diagnostics, so these views do not need
client-specific parsers.

| Surface | Primary call | Optional convenience call |
| --- | --- | --- |
| macOS app | `scan --format json --progress jsonl` | `query` for shell/debug export |
| Omarchy bar | `scan --include-system --format summary --progress jsonl` | `scan --include-system --format json` for the panel |
| TUI | `scan --format json --progress jsonl` | `query` for saved-snapshot workflows; see `crates/skills-mcp-tui/README.md` |
| Raycast | `scan --format json --progress off` | `query --input` for quick filtered commands |

`sources` is the coverage/permission view, and `schema` lets an adapter check
the contract before decoding. `query` is deliberately occurrence-oriented;
it does not claim that a definition is runtime-connected or effective.

The next shared capability is a resolution/explanation contract that can be
implemented once in the core and consumed by all surfaces. It should expose
effective, shadowed, disabled, invalid, and unknown states for a selected
`client + workspace + profile` context, plus field-level precedence evidence.
Until that resolver is extracted from the macOS implementation, frontends must
not invent their own precedence rules. Runtime probing, mutation/install, and a
long-running `watch` command are also intentionally deferred; frontends can
repeat scans and use the progress/cancellation contract in the meantime.

## Portability and trust

Home/config resolution uses `HOME`, `XDG_CONFIG_HOME`, and client-specific
overrides (`CODEX_HOME`, `CLAUDE_CONFIG_DIR`, `COPILOT_HOME`, `OPENCODE_CONFIG`,
`COPILOT_SKILLS_DIRS`, `GEMINI_CLI_HOME`, `PI_CODING_AGENT_DIR`, and
`GROK_HOME`). macOS VS Code locations and Linux XDG locations are both
considered. Current scans omit source candidates whose paths are missing,
retain permission-denied candidates as `inaccessible`, and attach diagnostics
when a present source cannot be traversed or read.

The CLI does not crawl `~/Documents/Cowork/skills` or cloud-storage folders by
default. The macOS app passes Cowork folders only after the user authorizes the
exact folder under Discovery, using `--skill-root` at the CLI boundary. This is
an intentional privacy change from the legacy macOS scanner.

The engine only reads metadata and bounded text. It never invokes discovered
commands, starts a client, opens an MCP endpoint, or stores secret-bearing
values. URLs lose credentials and query values, command arguments are
redacted when they look secret-bearing (a long argument that is a plain
filesystem path stays readable), and only environment/header/query key
names are exported.

The binary has no UI dependencies. The desktop app, Omarchy QML plugin, Raycast
extension, and future TUI should depend on the snapshot and progress contracts,
not on one another or on client parser code.

## Building release artifacts

`cargo build --release -p loadglass-cli` produces the host binary.
The installed command is `loadglass`. Release
automation should cross-compile the supported triples, archive each binary,
publish SHA-256 checksums, and sign/notarize only in the platform-specific
release job. Rust's target support list is the source of truth for the matrix;
the CLI itself does not require elevated privileges or install files outside
the user's chosen destination.

For a local archive, `tools/package_cli_release.sh 0.1.0 <target-triple>`
creates a tarball and checksum under `dist/`. Developer ID signing and
notarization are intentionally not attempted by this helper; unsigned
artifacts must be labeled and verified in the platform release job.

The Omarchy adapter is packaged independently with
`tools/package_omarchy_plugin.sh 0.1.0`; it produces a root-manifest archive
and checksum without requiring Omarchy on the packaging host. The TUI is a
normal Rust binary and can be distributed with `cargo install --path
crates/skills-mcp-tui --locked` or the same target-matrix process as the CLI.
The workspace lockfile pins Ratatui's transitive dependencies to releases that
also build with the repository's Rust 1.85 minimum.
