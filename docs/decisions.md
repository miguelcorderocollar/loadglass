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

Status: accepted for the review slice.

The first executable is a native SwiftPM macOS app named `SkillsMCPVisualizer` with bundle identifier `com.skillsmcpvisualizer.app`, targeting macOS 14+. It uses Foundation, SwiftUI, Observation, and OSLog only. Swift 6 strict concurrency checking is enabled by the package toolchain.

The scanner reads known global and explicit-workspace locations for Codex, Claude Code, GitHub Copilot, VS Code, Cursor, and OpenCode. It recognizes `SKILL.md` frontmatter plus JSON, JSONC, and a deliberately limited TOML MCP subset. It does not execute commands or make network requests. The review build now includes representative parser fixtures, environment overrides, client-specific static precedence, adapter loadability diagnostics, and sanitized deterministic fingerprints; it still labels its role as inventory rather than authoritative runtime state.

## ADR-015: Marketplace refresh is a separate opt-in catalog reader

Status: accepted.

Local scanning remains offline. A separate catalog service can be enabled explicitly from Settings to fetch only registered `marketplace.json` metadata. Public URL/GitHub sources use read-only HTTP; private GitHub sources use `gh api` only when the user selects an already-active `gh` account. Account discovery uses `gh auth status --json hosts`, and the app never reads or persists a token, changes `gh` authentication state, clones a repository, installs a package, or executes plugin code. Refreshed catalog entries are merged into the sanitized snapshot as catalog-only evidence.

## ADR-014: Skill compatibility is a client relationship, not a scope

Status: accepted.

Each discovered `SKILL.md` path is represented once, even when several clients recognize it. Its native directory determines a primary client, while clients that also recognize that directory are attached as compatible clients. The UI emphasizes the primary client and presents compatible clients secondarily.

Scope remains independent and answers only where the skill lives: global or workspace. Client filters include both primary and compatible availability.
