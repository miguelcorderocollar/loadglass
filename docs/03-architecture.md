# Architecture

> **Historical.** This document describes the original SwiftUI macOS design, which has been removed from the repository. The current architecture is the shared Rust CLI and snapshot contract consumed by each surface; see [monorepo.md](monorepo.md) and [cli.md](cli.md).

## Recommended platform shape

- Native macOS SwiftUI application.
- Proposed deployment target: macOS 14 or later, confirmed during scaffolding.
- Swift 6 concurrency checking enabled.
- `WindowGroup` for the primary library window and a dedicated `Settings` scene.
- `NavigationSplitView` for stable sidebar selection, detail content, and an optional inspector.
- Developer ID distribution without App Sandbox for the first read-only beta; keep filesystem access behind protocols so a sandboxed/bookmark-based edition remains possible.
- Swift Package Manager or an Xcode project may host the app, but the repository must expose one stable `script/build_and_run.sh` entrypoint and `.codex/environments/environment.toml` Run action.

## Architectural goals

- Client-specific behavior is isolated in adapters.
- Scanning is deterministic, cancellable, incremental, and off the main actor.
- Raw occurrences are immutable inputs; effective state is derived.
- Parsing never launches client CLIs or MCP commands.
- UI reads a single snapshot model and does not own discovery logic.
- Persistence contains only sanitized, rebuildable state.
- Test fixtures can exercise the full pipeline without reading the developer’s actual home folder.

## System overview

```mermaid
flowchart LR
    UI["SwiftUI library, matrix, details, diagnostics"]
    Store["InventoryStore @MainActor"]
    Coordinator["ScanCoordinator actor"]
    Registry["ClientAdapterRegistry"]
    Sources["Source locators"]
    Parsers["Skill, JSON/JSONC, TOML, manifest parsers"]
    Resolver["ResolutionEngine"]
    Security["Redactor and safety policy"]
    Cache["Sanitized index and file fingerprint cache"]
    FS["Filesystem and selected workspaces"]
    Probe["Optional MCP capability probe"]

    UI <--> Store
    Store --> Coordinator
    Coordinator --> Registry
    Registry --> Sources
    Sources --> FS
    Sources --> Parsers
    Parsers --> Security
    Security --> Resolver
    Resolver --> Store
    Coordinator <--> Cache
    Store -. explicit consent only .-> Probe
    Probe -. timestamped runtime observation .-> Store
```

## Module boundaries

### AppShell

Owns scenes, commands, settings, top-level dependency construction, and app lifecycle. No parser or filesystem logic.

### Domain

Pure value types and rules:

- clients, workspaces, profiles, scopes, origins;
- skill and MCP occurrences;
- normalized transports and endpoints;
- resolution results and diagnostics;
- sanitized snapshots and export models.

Domain code must not import SwiftUI.

### Discovery

Coordinates known source locations and file enumeration.

- `ClientAdapter` declares source locators and precedence behavior.
- `WorkspaceLocator` validates user-selected roots and Git boundaries.
- `GlobalSourceLocator` expands safe known paths and environment overrides.
- `PluginSourceLocator` handles installed plugin/extension registries.
- `FileEnumerator` follows symlinks under explicit rules, enforces limits, and emits file candidates.
- `FileFingerprintCache` avoids reparsing unchanged content.

### Parsing

Stateless parsers return occurrences plus diagnostics:

- `SkillParser` for YAML frontmatter and `SKILL.md` metadata.
- `SkillsLockParser` for `skills-lock.json` provenance.
- `JSONMCPParser` for strict JSON.
- `JSONCMCPParser` for comments and trailing commas without corrupting strings.
- `TOMLMCPParser` for Codex.
- `PluginManifestParser` for Claude/Copilot/VS Code/OpenCode/Codex plugin variants.
- `ClientSettingsParser` for approval, disabled state, custom locations, and profile metadata.

Dependency choice for YAML/TOML/JSONC is a Phase 1 spike. Selection criteria: maintained Swift package, no network/runtime dependency, deterministic parsing, useful source locations in errors, acceptable license, and preservation of unknown fields.

### Resolution

Pure algorithms that consume occurrences and produce views:

- normalize paths and names;
- resolve canonical symlink targets;
- group identical definitions without deleting occurrences;
- apply client-specific precedence;
- deep-merge only for clients whose semantics require it, notably OpenCode;
- calculate effective, shadowed, disabled, blocked, invalid, and ambiguous states;
- create human-readable explanations.

### Persistence

Stores:

- workspace bookmarks/paths and display names;
- user preferences and last selected filters;
- adapter verification metadata;
- sanitized occurrence summaries, content fingerprints, and scan timestamps;
- optional timestamped runtime capability summaries with no tool-call results.

Never stores raw environment values, authorization headers, bearer tokens, OAuth tokens, or full unredacted config text.

The index is a cache. Deleting it must never delete source configuration.

### MCPProbe (post-MVP, separately gated)

Implements only protocol initialization and capability listing. It must not share an API with ordinary discovery that makes accidental execution easy.

Separate interfaces:

```swift
protocol InventoryScanning { /* inert filesystem discovery */ }
protocol MCPProbing { /* explicit command/network execution */ }
```

The UI must call `MCPProbing` only from a dedicated confirmation flow.

## Client adapter contract

Each adapter should provide:

- stable client ID, display name, icon, and supported surfaces;
- detection signals and optional version probes;
- global/user/admin source locators;
- project source locators and traversal boundary rules;
- profile discovery rules;
- skill directory rules;
- MCP config parser mapping;
- plugin/extension source rules;
- scope precedence and duplicate matching rules;
- enabled/trust/policy interpretation when statically observable;
- links to primary documentation and a `lastVerifiedAt` value;
- fixture suite identifiers.

No adapter should directly update SwiftUI state.

## Scan pipeline

1. Build a `ScanRequest` from selected clients, explicit workspaces, and settings.
2. Snapshot environment overrides relevant to path discovery without persisting their values.
3. Resolve installed client/profile signals.
4. Ask each adapter for source descriptors.
5. Deduplicate identical source paths while retaining which clients requested them.
6. Enumerate bounded candidates and collect file metadata.
7. Reuse cached parse output when size, modification date, file ID, and content hash policy allow it.
8. Parse changed candidates in task groups with bounded concurrency.
9. Redact sensitive values before any occurrence leaves the parsing boundary.
10. Join skill occurrences to lockfile provenance and symlink targets.
11. Run per-client resolution for every `(client, workspace, profile)` context.
12. Publish an immutable `InventorySnapshot` on the main actor.
13. Persist only the sanitized cache.
14. Update watched paths after a successful scan.

Cancellation must leave the last complete snapshot visible and mark the attempted scan as cancelled rather than partially replacing state.

## Workspace discovery policy

The app tracks explicit workspaces and can discover Git repositories below `~/Developer` when the user enables the Discovery setting. The setting defaults on when that folder exists and remains user-controlled. Discovered repository sources are workspace-scoped and read-only.

For each selected path:

- resolve standardized and symlink-aware path forms;
- identify whether it is inside a Git worktree;
- retain both selected directory and worktree root;
- let each adapter choose whether to scan only the root, CWD-to-root ancestors, or nested sources;
- when Developer-root discovery is enabled, recursively inspect repository markers below that root while skipping generated and dependency directories such as `node_modules`, `dist`, and `.build`;
- support multi-root VS Code workspaces as a later source type.

## Filesystem and symlink safety

- Use `FileManager`/resource values, not shell `find`, in production.
- Never follow a symlink outside an approved global root or selected workspace without recording and applying an explicit external-path policy.
- Detect loops using file resource identifiers and resolved canonical URLs.
- Cap file count, individual file size, directory depth, and total bytes read per scan.
- Treat unreadable files as diagnostics, not fatal scan errors.
- Read files atomically where practical and tolerate replacement during scan.
- Never read arbitrary supporting skill files during inventory; index only metadata and file names/sizes. Load a selected preview on demand.

## Change observation

- Watch only successfully scanned roots.
- Coalesce file events for approximately 300–750 ms.
- Convert events into targeted source invalidations, then run a small rescan.
- Fall back to a full manual rescan when directory moves or watcher overflow make the event set ambiguous.
- Do not watch every repository under the home directory.

## State ownership

| State | Owner |
| --- | --- |
| Current immutable inventory snapshot | `InventoryStore` on `@MainActor` |
| Active scan, cancellation, progress | `ScanCoordinator` actor |
| Selected sidebar item and inspector visibility | scene-scoped state / `@SceneStorage` |
| Workspaces and app preferences | settings/persistence service |
| Search/filter state | scene-scoped, optionally restored |
| Parser caches and file fingerprints | persistence actor |
| Probe process/network sessions | isolated `MCPProbeCoordinator` actor |

## Proposed packaging

Start as one app target plus internal Swift packages/targets if that keeps tests fast:

- `SkillsMCPVisualizerApp`
- `VisualizerDomain`
- `VisualizerDiscovery`
- `VisualizerParsing`
- `VisualizerResolution`
- `VisualizerPersistence`
- `VisualizerUI`
- unit/fixture test targets for each non-UI module

If an Xcode project is used, preserve the same logical boundaries with groups and target membership. Avoid one large `ContentView` or a single service that knows every client format.

## Observability

Use Apple unified logging with privacy annotations and categories such as `scan`, `parse`, `resolution`, `watch`, and `probe`. Logs must contain stable occurrence IDs, client IDs, redacted paths where appropriate, durations, and error categories—but never raw config bodies or secret-bearing values.

Add lightweight signposts around full scan, source enumeration, parse batches, resolution, and snapshot publication. Telemetry must remain local and opt-in if product analytics are ever added.
