# Client and format research

Research date: 2026-07-22. Client behavior changes quickly; every adapter must retain a last-verified date and fixtures for the assumptions listed here.

## Findings from `vercel-labs/skills`

The current [Vercel Labs Skills CLI](https://github.com/vercel-labs/skills) is the best available reference implementation for cross-client skill installation and listing. The inspected source snapshot was package version `1.5.20`, commit `c042b919289e113a419da93d4c0db9b4c91fe368`.

Useful behavior to adopt conceptually:

- An agent registry maps client IDs to project and global skill directories.
- A canonical directory is used for shared installations, with symlinks into agent-specific directories when needed.
- Listing scans the canonical directory and each detected agent directory.
- Symlinks to directories are followed.
- Results retain name, description, path, canonical path, scope, and linked agents.
- `skills-lock.json` provides source provenance and content hashes, but the filesystem remains the source of truth for what exists.
- The CLI’s JSON listing is useful as a development oracle, but the app should not require Node.js or shell out to `npx` in production.

Important implementation detail: behavior and documentation have changed over time. The inspected `list` implementation treats project and global listing as separate scopes, while public README examples have described combined listing. The app should port the discovery concepts into Swift and test them against fixtures instead of parsing human CLI output. Shared roots such as `.agents/skills` are evidence of a shared location, not ownership by Codex or another client.

## Skill discovery matrix

“Native” describes current client documentation. “Skills CLI target” describes the inspected `vercel-labs/skills` agent registry. Differences are intentional diagnostics, not facts to collapse.

| Client | Native project/repository sources | Native user/admin sources | `npx skills` target | Notes for the adapter |
| --- | --- | --- | --- | --- |
| GitHub Copilot CLI | `.github/skills/`, `.agents/skills/`, `.claude/skills/`, parent `.github/skills/` | `~/.copilot/skills/`, `~/.agents/skills/`, plugin, built-in, remote org sources, `COPILOT_SKILLS_DIRS` | `.agents/skills/`; `~/.copilot/skills/` | Preserve priority and origin. Built-ins/remote sources are not guaranteed to exist as ordinary folders. |
| VS Code + Copilot | `.github/skills/`, `.claude/skills/`, `.agents/skills/`; configured `chat.agentSkillsLocations` | `~/.copilot/skills/`, `~/.claude/skills/`, `~/.agents/skills/`; extension-contributed skills | Covered by GitHub Copilot target rather than a distinct Skills CLI agent | Profiles and extensions can add sources. Workspace settings may change discovery locations. |
| Claude Code | `.claude/skills/<name>/SKILL.md`; parent-to-repository and nested on-demand discovery; plugin skills | `~/.claude/skills/`; enterprise and bundled sources | `.claude/skills/`; `$CLAUDE_CONFIG_DIR/skills` or `~/.claude/skills/` | Same-name precedence is enterprise > personal > project; plugin skills are namespaced. Nested variants may remain simultaneously available. |
| Codex | `.agents/skills` from CWD through repository root | `~/.agents/skills`, `/etc/codex/skills`, system/bundled, plugins | `.agents/skills/`; `$CODEX_HOME/skills` or `~/.codex/skills/` | This is a documented path discrepancy. Scan both native and installer paths, then label whether each is native, compatibility, or installer-specific. |
| Cursor | `.cursor/skills/` and compatible `.agents/skills/` sources | `~/.cursor/skills/` and compatible shared locations | `.agents/skills/`; `~/.cursor/skills/` | Cursor skills are newer and editor/CLI behavior has changed. Treat path support as adapter-versioned and surface uncertainty. |
| OpenCode | `.opencode/skills/`, `.claude/skills/`, `.agents/skills/`, walking from CWD to worktree root | `~/.config/opencode/skills/`, `~/.claude/skills/`, `~/.agents/skills/` | `.agents/skills/`; `$XDG_CONFIG_HOME/opencode/skills/` | Native OpenCode sees more compatibility locations than the installer target alone. Skill permissions can make a discovered skill unavailable. |

Primary references:

- [`vercel-labs/skills` README and supported agents](https://github.com/vercel-labs/skills)
- [Codex skill locations and precedence](https://learn.chatgpt.com/docs/build-skills)
- [Claude Code skills](https://code.claude.com/docs/en/skills)
- [VS Code Agent Skills](https://code.visualstudio.com/docs/agent-customization/agent-skills)
- [GitHub Copilot CLI skill locations](https://docs.github.com/en/copilot/reference/copilot-cli-reference/cli-command-reference)
- [OpenCode Agent Skills](https://opencode.ai/docs/skills)
- [Cursor Agent Skills documentation](https://cursor.com/docs/context/skills)

## MCP configuration matrix

### Codex

| Scope/source | Location or provider | Format |
| --- | --- | --- |
| User | `$CODEX_HOME/config.toml`, normally `~/.codex/config.toml` | TOML tables under `[mcp_servers.<name>]` |
| Project | `.codex/config.toml` in trusted projects | Same TOML schema |
| Shared local clients | ChatGPT desktop, Codex CLI, and IDE extension on the same host | They share the Codex host configuration |
| Plugin/runtime | Installed Codex/ChatGPT plugins and hosted plugin tools | May not be represented only by `config.toml` |

Supported normalized transports include stdio and Streamable HTTP. Relevant fields include command/args/env/cwd, URL/auth/header variants, timeouts, enabled state, and tool allow/deny lists. The adapter must parse without resolving credential values into the index.

Reference: [Codex MCP documentation](https://learn.chatgpt.com/docs/extend/mcp?surface=cli).

### Claude Code

| Scope/source | Location or provider | Precedence |
| --- | --- | --- |
| Local/private per project | `~/.claude.json` under the canonical project path | Highest file-based scope |
| Project/shared | `<project>/.mcp.json` | Below local, above user |
| User | `~/.claude.json` | Below project |
| Plugin | Plugin-root `.mcp.json` or inline `plugin.json` | Below user for duplicate resolution |
| claude.ai connector | Account/organization source | Lowest documented source in local duplicate resolution |
| Managed | Managed MCP policy/configuration | Enterprise-controlled; model as enforced origin |

Claude resolves a duplicate server as a whole entry by name; it does not merge fields across local/project/user scopes. Project trust and approval can leave a discovered server pending or rejected. The app can statically infer configuration and known approval settings, but should label actual connection state as unverified unless obtained safely from a supported runtime interface.

Reference: [Claude Code MCP scopes and precedence](https://code.claude.com/docs/en/mcp).

### Cursor

| Scope/source | Location or provider | Format |
| --- | --- | --- |
| Project | `<project>/.cursor/mcp.json` | JSON, top-level `mcpServers` |
| Global | `~/.cursor/mcp.json` | Same schema |
| Plugin/built-in/runtime | Cursor plugins, extension API, built-in servers | May not be fully represented in the two files |

Cursor supports stdio, SSE, and Streamable HTTP. The static adapter should parse both documented config files, retain disabled/tool state when it is observable, and distinguish editor-vs-CLI runtime limitations from filesystem presence.

Reference: [Cursor MCP documentation](https://docs.cursor.com/context/model-context-protocol).

### Visual Studio Code

| Scope/source | Location or provider | Format |
| --- | --- | --- |
| Workspace | `<workspace>/.vscode/mcp.json` | JSONC-style document, top-level `servers`, optional `inputs` and `sandbox` |
| User profile | Profile-specific `mcp.json` opened by `MCP: Open User Configuration` | Same schema; one per VS Code profile |
| Remote user | Remote environment profile config | Not local unless the remote filesystem is mounted/accessible |
| Dev Container | `customizations.vscode.mcp` in `devcontainer.json`, materialized remotely | JSON/JSONC |
| Extension | `registerMcpServerDefinitionProvider` | Runtime-defined |
| Agent plugin | Plugin `.mcp.json` or inline `mcpServers` | Plugin schema uses top-level `mcpServers` |
| Imported discovery | Optional discovery from other applications | Source and enabled state may be stored separately |

VS Code keeps enable/disable and trust state separately from shared `mcp.json`. Multiple profiles matter: a “global” server is global to a profile, not automatically every profile. Extension-provided definitions require extension manifest/runtime inspection and must not be fabricated from config files.

References:

- [VS Code MCP server management](https://code.visualstudio.com/docs/agent-customization/mcp-servers)
- [VS Code MCP configuration reference](https://code.visualstudio.com/docs/agents/reference/mcp-configuration)
- [VS Code MCP extension API](https://code.visualstudio.com/api/extension-guides/ai/mcp)
- [VS Code agent plugins](https://code.visualstudio.com/docs/agent-customization/agent-plugins)

### GitHub Copilot CLI/local client

| Source | Location/provider | Priority (highest first) |
| --- | --- | --- |
| Session override | `--additional-mcp-config` | 1 |
| Plugin | Installed Copilot plugin | 2 |
| Workspace/repository | `.mcp.json` and `.github/mcp.json`, searched from working directory upward to Git root | 3 |
| User | `~/.copilot/mcp-config.json` or `$COPILOT_HOME/mcp-config.json` | 4 |
| Built-in | Built-in servers such as GitHub, Playwright, fetch, time, or computer use | Separate built-in origin |
| Enterprise policy | Server allowlist/managed settings | Can block otherwise configured servers |

Session-only overrides are not discoverable when the session is not running. The initial app should inventory persistent, workspace, plugin, and known built-in sources, while showing session state as out of scope. The user config uses a top-level `mcpServers` object.

References:

- [GitHub Copilot CLI command reference](https://docs.github.com/en/copilot/reference/copilot-cli-reference/cli-command-reference)
- [GitHub Copilot CLI configuration directory](https://docs.github.com/en/copilot/reference/copilot-cli-reference/cli-config-dir-reference)
- [Adding MCP servers for Copilot CLI](https://docs.github.com/en/copilot/how-tos/copilot-cli/customize-copilot/add-mcp-servers)

### OpenCode

OpenCode merges configuration sources; it does not simply replace lower-level files.

| Source | Location/provider | Load order |
| --- | --- | --- |
| Organization remote | `.well-known/opencode` | Earliest/default |
| Global | `~/.config/opencode/opencode.json` or `.jsonc` | Overrides remote conflicts |
| Custom file | `OPENCODE_CONFIG` | Overrides prior conflicts |
| Project | `opencode.json` or `.jsonc`, discovered from CWD toward Git root | Overrides standard earlier sources |
| `.opencode` directories | Agents, commands, plugins | Additional source |
| Inline | `OPENCODE_CONFIG_CONTENT` | Runtime override |
| Managed | `/Library/Application Support/opencode/` and macOS managed preferences | Enforced highest-priority tier |

MCP servers live under the top-level `mcp` object and may be local or remote. The resolution engine must deep-merge config sources according to OpenCode semantics before extracting effective MCP entries, while still preserving each original occurrence.

References:

- [OpenCode configuration and precedence](https://opencode.ai/docs/config/)
- [OpenCode MCP servers](https://opencode.ai/docs/mcp-servers/)

## Cross-client normalized transport model

The app should normalize client spellings into these values without discarding the declared spelling:

| Normalized value | Seen aliases/examples |
| --- | --- |
| `stdio` | missing type plus command, `stdio`, `local` |
| `http` | `http`, `streamable-http`, URL-based remote |
| `sse` | `sse`; deprecated in newer MCP guidance but still supported by clients |
| `webSocket` | `ws` in Claude Code |
| `inProcess` | extension/plugin/built-in provider without an external transport |
| `unknown` | preserved parseable definition that cannot be classified |

## Static truth vs runtime truth

Each result needs an origin kind:

- `filesystem`: parsed directly from a file or skill directory.
- `pluginManifest`: declared by an installed plugin manifest.
- `extensionManifest`: declared by an editor extension.
- `builtIn`: known client-bundled artifact for a version family.
- `managed`: administrator/MDM/enterprise definition or restriction.
- `remoteCatalog`: organization/account artifact advertised but not stored locally.
- `runtime`: returned by a supported client introspection command/API.
- `inferred`: expected from a known path but not confirmed; should normally appear only as a diagnostic.

The UI must not label static config as “connected.” Static states are `configured`, `disabled`, `shadowed`, `blocked`, `invalid`, `pending approval`, or `unverified`. “Connected” is reserved for a timestamped runtime observation.

## Known research gaps to close with implementation spikes

- Locate and parse every supported client’s installed plugin registry on macOS.
- Resolve exact VS Code profile filesystem paths through application metadata instead of hardcoded assumptions.
- Determine which Cursor plugin/built-in MCP definitions have stable on-disk manifests.
- Determine whether Codex plugin-provided skills/MCP mappings expose a stable local manifest API suitable for indexing.
- Validate current CLI JSON output for `codex mcp list`, `claude mcp list`, `copilot mcp list --json`, and Cursor/OpenCode equivalents without making those commands mandatory.
- Add version probes and record the client version that each adapter rule was verified against.
- Verify managed/admin configuration paths for every client and represent unavailable paths without requesting excessive privileges.
