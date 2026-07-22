# Product scope

## Vision

Create a trustworthy map of the local agent-tooling ecosystem: which clients are installed, which skills and MCP servers each client can see, where every definition came from, which definition wins when names collide, and what is misconfigured or duplicated.

The app should answer questions that are currently tedious and error-prone:

- “Which skills are available to Codex in this workspace, and which are only installed for Claude?”
- “Why does this MCP server show up in Cursor but not VS Code?”
- “Is this skill copied five times or symlinked from one canonical directory?”
- “Which project definition overrides my global definition?”
- “Does this config contain a literal credential?”
- “Which MCP servers are configured but disabled, untrusted, shadowed, or unverified?”

## Target users

- Developers who use several coding-agent clients on one Mac.
- Tool authors testing cross-client Agent Skills or MCP compatibility.
- Teams auditing checked-in workspace customizations.
- Power users migrating configuration between clients.

The primary persona understands files and configuration but should not need to remember every client’s directory layout or precedence rules.

## Supported client families

| Client family | Skills | Static MCP config | Plugin/extension sources | Effective precedence | Runtime verification |
| --- | --- | --- | --- | --- | --- |
| GitHub Copilot CLI/local | MVP | MVP | Phase 6 | MVP | Optional later |
| VS Code + Copilot | MVP | MVP | Phase 6 | MVP | Optional later |
| Claude Code | MVP | MVP | Phase 6 | MVP | Optional later |
| Codex | MVP | MVP | Phase 6 | MVP | Optional later |
| Cursor | MVP | MVP | Phase 6 | MVP | Optional later |
| OpenCode | MVP | MVP | Phase 6 | MVP | Optional later |

“MVP” means the app can discover, parse, normalize, attribute, and explain the source. It does not mean the app starts the server or mutates the configuration.

## Product modes

### 1. Global inventory

Scan known user, profile, admin, plugin, and system locations for supported clients. Show only paths that exist and clearly label paths that are merely expected.

### 2. Workspace inventory

For each workspace explicitly added by the user:

- identify the Git/worktree root when present;
- inspect client-specific project files and skill directories;
- apply parent-directory traversal rules where the client supports them;
- retain workspace-local/private entries stored in a user file, such as Claude’s per-project entries in `~/.claude.json`;
- compare workspace definitions with global, profile, plugin, and managed definitions.

The app must not recursively crawl the entire home directory looking for repositories.

### 3. Effective client view

Given a client, workspace, and optional profile, calculate what that client is expected to expose. Every row must retain a link to the underlying occurrence and an explanation such as:

- Effective: project definition overrides user definition by name.
- Shadowed: lower-precedence occurrence remains on disk.
- Available to this client through a skill whose primary client is different.
- Present but disabled by configuration.
- Present but not in this client’s discovery paths.
- Parse failed; effectiveness is unknown.
- Runtime-only source; filesystem definition unavailable.

### 4. Relationship visualization

Offer two complementary views:

- A matrix optimized for exact comparison: artifact rows × client columns.
- A relationship graph optimized for provenance: client → scope/source → skill or MCP server.

The matrix ships before the graph because it is easier to verify, keyboard-navigate, and make accessible.

## Core user journeys

### First launch

1. App scans supported global locations without launching commands.
2. App detects likely installed clients using application bundles, config roots, and optional CLI paths.
3. App presents a summary and asks the user to add one or more workspaces.
4. App explains that all server commands remain inert until an explicit future health check.

### Investigate a skill

1. Search by skill name or description.
2. Open the skill detail.
3. See all occurrences, clients, scopes, canonical/symlink relationships, frontmatter diagnostics, and source metadata from `skills-lock.json` when available.
4. Open the containing folder or redacted source preview.

### Investigate an MCP server

1. Search by server name, command/package, or remote host.
2. See every definition grouped by client and scope.
3. Compare normalized transport and endpoint without exposing credentials.
4. See which definition is effective for a chosen workspace and why.
5. Optionally, in a later phase, run a consented capability probe.

### Diagnose a mismatch

1. Select two clients and a workspace.
2. Filter to “different availability” or “conflicts.”
3. Inspect a generated explanation: missing directory, unsupported location, shadowed name, parse error, disabled state, untrusted project, or runtime-only installation.

## MVP functional requirements

- Detect the six supported client families without requiring every CLI to be installed.
- Add, remove, rename, and rescan explicit workspace roots.
- Scan standard global, profile, admin, and project locations.
- Parse `SKILL.md` frontmatter and retain the Markdown body as an on-demand, non-indexed preview.
- Parse JSON, JSONC, and TOML MCP configuration variants used by supported clients.
- Read `skills-lock.json` provenance without making it authoritative over the filesystem.
- Follow symlinks safely, detect broken links, and group occurrences by resolved target.
- Normalize skill and MCP occurrences into shared domain types.
- Compute client-specific precedence and explain every effective/shadowed outcome.
- Search and filter by client, workspace, scope, status, artifact kind, transport, and diagnostics.
- Show redacted source previews and open source locations in Finder or the user’s editor.
- Watch already-approved roots for changes and support manual rescan.
- Persist workspaces, UI preferences, and a sanitized rebuildable index.
- Export a sanitized inventory as JSON and Markdown in a later MVP milestone if time permits.

## Explicit non-goals for the first release

- Installing, removing, updating, copying, or relinking skills.
- Editing MCP or skill configuration.
- Automatically importing configuration between clients.
- Automatically starting stdio servers or contacting remote MCP endpoints.
- Calling MCP tools.
- Capturing or managing OAuth tokens.
- Crawling every directory under the user’s home folder.
- Reimplementing the `npx skills` marketplace/search/install workflow.
- Claiming the runtime state of clients whose dynamic/plugin APIs cannot be inspected statically.
- Supporting Windows or Linux in the macOS UI target, although parsers and fixtures should remain platform-neutral.

## Success criteria

### Correctness

- All fixture-backed scope/precedence scenarios produce the expected effective view.
- A scan never changes discovered files or launches discovered commands.
- Secrets are absent from persisted index data, logs, diagnostics, and exports.
- Every visible artifact can be traced to a source path, runtime provider, or explicit “unknown” origin.

### Usability

- A user can answer “where is this loaded?” in no more than three selections from search results.
- Global vs workspace vs profile vs plugin state is visible without opening raw files.
- Duplicate, shadowed, disabled, invalid, and unverified states are distinguishable without relying on color alone.
- The matrix and detail views are fully keyboard accessible.

### Performance

- Cold scan of typical global locations plus five workspaces completes without blocking the main thread.
- Repeated scans reuse file metadata/content hashes and parse only changed files.
- File events are debounced and coalesced.

## Product risks

| Risk | Impact | Mitigation |
| --- | --- | --- |
| Client formats and paths change frequently | Incorrect inventory | Versioned client adapters, source links, fixtures, and a “last verified” date |
| Static files do not reveal runtime-only plugins or built-ins | Incomplete inventory | Distinguish static, declared, dynamic, built-in, and runtime-verified origins |
| Config files contain credentials | Privacy/security incident | Parse in memory, redact before logging/persistence, never show raw values by default |
| Probing stdio launches arbitrary code | Host compromise | No execution in MVP; explicit consent and exact command display in later opt-in probe |
| Duplicate names have client-specific semantics | Wrong effective view | Preserve occurrences and run per-client resolution adapters |
| macOS sandbox blocks config roots | Missing data | Developer ID distribution with read-only access for MVP; evaluate sandbox/bookmarks separately |
| Huge skill folders or malformed configs | UI stall or memory pressure | File limits, streaming/hash metadata, cancellation, background actors, diagnostics |

## Open product questions

These do not block the read-only MVP:

- Final product name and icon.
- Whether the first public distribution targets Developer ID only or also the Mac App Store.
- Whether sanitized export belongs in the first public beta.
- Whether “GitHub Copilot app” should also include remote/cloud-only skills and enterprise sources that are not materialized locally.
- Whether future management actions should call each client’s CLI or edit files through a lossless syntax tree.
