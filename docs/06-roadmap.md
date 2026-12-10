# Implementation roadmap

> **Historical.** The phases below describe the original SwiftUI macOS app (`apps/macos/`, `script/build_and_run.sh`), which has been removed from the repository. The current plan is the M0–M5 roadmap below.

The roadmap favors vertical slices that can be verified with fixtures and a running macOS app. Phase numbers describe dependency order, not calendar promises.

## Current roadmap: M0–M5 (agreed 2026-12-07)

Direction: be the best cross-client **visualizer** of skills, MCP servers, and
plugins. The main question: *what did I install, what ships with a harness,
plugin, or distro, and what can I disable?* Management is an opt-in layer that
delegates to `npx skills` / `npx add-mcp` (M3). The shared Rust CLI snapshot is
the source of truth for every surface. Linux focus: CLI + Omarchy plugin, with
the TUI alongside. Live checklist: GitHub tracker issue #56.

| Milestone | Scope | Status (2026-12-07) |
| --- | --- | --- |
| M0 Consolidate | Merge v2, issue reorg, docs refresh, golden fixtures (#42) | Done |
| M1 CLI inventory | Ownership/control (#43), agent registry (#44), `ls`/`show`/`doctor` (#45), effective view `ls --for` (#46), mounts/copies/drift (#47), skills CLI lock provenance + offline hash check (#48), baseline/diff (#49), context cost (#50), diagnostics gaps (#21) | Done except #21 (open diagnostics gaps) |
| M2 Omarchy v1 + TUI | Panel redesign around ownership (#51), control/effective/drift in the plugin (#52), TUI parity + terminal handoff (#53), one-command install (#54) | Done; publishing the first tagged release waits on CI billing |
| M3 Manage (opt-in) | ADR-018 + delegated management via skills/add-mcp, native `manage link`, ownership guards, update/remove from the plugin (#55) | Done: install, add MCP, link/unlink, update, remove, check, update all in CLI, plugin, and TUI |
| M3.5 Omarchy as an app | Open like a normal app (tiled window, app-launcher entry, keybinding); in-app Settings saved to `shell.json`; best practices from the built-in plugins (one shell-owned window, close sync, kit state fills, `Commons.Color`, Tab) | Done; i18n catalogs and an IPC target are next |
| M4 Parked | Raycast (#14), host capabilities (#24), macOS parity, MCP runtime probe | Parked on Linux |
| M5 Desktop app | One cross-platform GPUI app (macOS, Windows, Linux) that links `inventory-core` and reaches parity with the Omarchy plugin (#68) | Linux parity pass done (`apps/desktop/`): browser-style zoom, dry-run-first manage through the CLI, effective per-client view, real search field, Settings, plugin translations; live visual check, macOS/Windows, packaging, accessibility open |

The phase plan below is the original macOS-first roadmap, kept for history.

## Proposed repository structure

```text
.
├── .codex/environments/environment.toml
├── apps/
│   └── macos/
│       ├── Package.swift
│       ├── Sources/
│       │   └── SkillsMCPVisualizer/
│       └── Tests/
│           └── SkillsMCPVisualizerTests/
├── crates/
├── fixtures/
├── docs/
└── script/build_and_run.sh
```

Keep the macOS sources, tests, and app-only resources inside `apps/macos/`; preserve responsibility boundaries and shared test fixtures as the surface grows.

## Phase 0 — project bootstrap

### Outcomes

- Git-backed native macOS repository.
- App builds and opens through one project-local command.
- Basic sidebar/detail shell and Settings scene.
- CI/test command and local logging foundation.

### Work

1. Initialize Git at the repository root if it is still not inside a repository.
2. Choose SwiftPM GUI app vs Xcode project and record the decision.
3. Set proposed deployment target and strict-concurrency settings.
4. Create app/module/test folder structure before substantive views.
5. Add `script/build_and_run.sh` with kill, build, bundle/launch, `--verify`, `--logs`, `--telemetry`, and optional debug behavior appropriate to the chosen project type.
6. Add `.codex/environments/environment.toml` with the Run action pointing to that script.
7. Add a primary `WindowGroup`, a separate `Settings` scene, native commands, and placeholder sidebar destinations.
8. Add unified logging categories and a local build/version info object.
9. Add unit-test and UI-test entrypoints.
10. Add basic CI that builds and runs non-UI tests on macOS.

### Definition of done

- `./script/build_and_run.sh --verify` builds, launches, and confirms the process.
- Unit test command passes from a clean checkout.
- Main window, sidebar selection, detail placeholder, and Settings window work.
- No production code has been placed in a monolithic `ContentView`.

## Phase 1 — domain, fixtures, and parser foundation

### Outcomes

- Stable sanitized domain model.
- Parser protocols and deterministic fixture harness.
- Chosen YAML/TOML/JSONC dependencies.
- Redaction before persistence/logging/UI boundaries.

### Work

1. Implement IDs, client/workspace/profile/source types, scopes, statuses, diagnostics, and immutable snapshot types.
2. Implement normalized endpoint/transport models.
3. Implement secret classification and redacted value types first.
4. Create parser result type containing occurrences and diagnostics.
5. Evaluate and select YAML frontmatter, TOML, and JSONC parser strategy using malformed and valid fixtures.
6. Implement strict JSON and client-schema extraction helpers.
7. Implement skill frontmatter parser and validation.
8. Implement `skills-lock.json` parser and provenance join model.
9. Implement canonical secret-insensitive fingerprinting.
10. Build fixture helpers that create isolated fake homes, workspaces, Git roots, symlinks, inaccessible paths, and environment overrides.
11. Add golden sanitized snapshot tests.

### Definition of done

- No parser result type can carry an unredacted secret-bearing scalar into the inventory snapshot.
- Valid and malformed examples for all required file formats have tests.
- Fingerprints are stable and secret-insensitive.
- Fixture tests never read actual user configuration.

## Phase 2 — skills discovery vertical slice

### Outcomes

- Global and workspace skills inventory for all six clients.
- Symlink/canonical-copy visualization data.
- Native vs compatibility path explanation.
- `npx skills` behavior available as an optional development oracle.

### Order

1. Shared filesystem enumerator and source descriptors.
2. Codex and Claude adapters to exercise differing native/global paths.
3. GitHub Copilot and VS Code adapter/profile distinction.
4. OpenCode parent-to-root compatibility discovery and permission interpretation.
5. Cursor versioned paths.
6. Plugin/built-in origins that have stable manifests; runtime-only placeholders otherwise.

### Definition of done

- Fixtures cover global, root, nested, ancestor, copied, symlinked, broken, duplicate-name, invalid-frontmatter, lockfile, and disabled/permission cases.
- The app can show a searchable Skills table and detail occurrences using real selected/global sources.
- The scanner launches no CLI or skill script.
- Comparison with `npx skills ls --json` is documented for representative development fixtures, without making it a runtime dependency.

## Phase 3 — static MCP discovery vertical slice

### Outcomes

- All supported static MCP files parse into normalized, redacted occurrences.
- Global, workspace, profile, local-private, managed, and plugin origins are represented.

### Order

1. Codex TOML user/project adapter.
2. Claude `~/.claude.json`, project `.mcp.json`, and plugin manifest adapter.
3. Cursor global/project JSON adapter.
4. VS Code workspace/profile JSONC adapter, then devcontainer declarations.
5. GitHub Copilot user/workspace/plugin/built-in adapter.
6. OpenCode remote/global/custom/project/inline-shape/managed merge layers, excluding unavailable runtime-only inline content.
7. Client/version detection and adapter freshness diagnostics.

### Definition of done

- At least one fixture per supported transport and client schema.
- Literal secrets generate warnings but never appear in snapshots, logs, or test failure output.
- Source locations and parse diagnostics lead to the defining file/key.
- UI uses “configured/unverified,” never “connected,” for static results.

## Phase 4 — resolution, caching, and incremental scanning

### Outcomes

- Effective client/workspace/profile views.
- Evidence-backed shadow/merge explanations.
- Fast repeat scans and safe change watching.

### Work

1. Implement adapter-provided precedence and duplicate matching.
2. Implement replacement resolution for Claude/Copilot and relevant clients.
3. Implement OpenCode layer merge with per-field provenance.
4. Implement skill compatibility/permission resolution.
5. Implement file metadata/content fingerprint cache.
6. Choose and implement sanitized persistence repository.
7. Implement scan coordinator actor, bounded task groups, cancellation, and progress.
8. Publish immutable snapshots on the main actor.
9. Add file watchers and debounced targeted invalidation.
10. Add cache clear/rebuild and schema migration tests.

### Definition of done

- Every effective/shadowed/merged state has an ordered evidence explanation.
- Cancelling a scan retains the last complete snapshot.
- Touching one known source reparses only the affected source in tests.
- Clearing the cache changes no source files and a full rescan reconstructs state.

## Phase 5 — complete native macOS inventory UI

### Outcomes

- Production-quality Overview, Skills, MCP Servers, Clients, Workspaces, Diagnostics, inspector, and Settings.

### Work

1. Implement shared table, badge, status, source-link, empty-state, and diagnostic components.
2. Implement Overview metrics as navigable filters.
3. Implement Skills matrix/list and detail/inspector.
4. Implement MCP table and detail/inspector.
5. Implement Clients and Workspaces views.
6. Implement Diagnostics browser.
7. Add `.searchable`, filters, sort descriptors, and scene restoration.
8. Add menus, toolbar, keyboard shortcuts, context menus, Finder/editor actions.
9. Add loading/progress/cancel/error flows while retaining the last snapshot.
10. Add accessibility labels, keyboard traversal, increased-contrast and Reduce Motion checks.
11. Add localization catalog.

### Definition of done

- The three core user journeys in the product scope pass UI acceptance tests.
- Matrix state is understandable without color.
- All primary actions are available through pointer and keyboard/menu routes.
- UI remains responsive during cold scan and rescan.

## Phase 6 — profiles, plugins, extensions, and managed sources

### Outcomes

- Broader “all installed” coverage beyond ordinary config files.

### Work

1. Resolve VS Code profiles through local application metadata and show local vs remote profiles.
2. Parse VS Code extension-contributed skill manifests and statically declared MCP providers where possible.
3. Parse installed Copilot and Claude plugin registries, manifests, enabled state, and bundled skills/MCPs.
4. Investigate Cursor plugin/built-in manifests and represent unavailable runtime providers honestly.
5. Investigate Codex plugin manifests/app mappings.
6. Parse OpenCode plugin declarations and managed macOS config.
7. Add admin/MDM restrictions and blocked-state diagnostics per client where readable.
8. Add runtime-only origin placeholders only when a stable provider ID/evidence exists.

### Definition of done

- Plugin/extension occurrences identify their package, version, manifest, and enabled state when statically available.
- Dynamic providers are labeled runtime-only/unknown instead of omitted silently or fabricated.
- Managed policy never gets presented as user-editable configuration.

## Phase 7 — visualization and sanitized export

### Outcomes

- Deterministic provenance graph.
- Shareable inventory that contains no secrets.

### Work

1. Implement layered graph layout and accessibility-equivalent outline.
2. Add focus/isolate/explain-path interactions.
3. Add graph performance limits and aggregation.
4. Define versioned sanitized export schema.
5. Export JSON and Markdown summaries.
6. Add export preview and automated secret scans.
7. Support comparison snapshots/diffs as a stretch goal.

### Definition of done

- Graph and list select the same domain IDs.
- Every graph relation has a source/evidence path.
- Export fixtures contain no raw secret canaries.

## Phase 8 — optional MCP capability probe

This phase is separate because it executes local commands or contacts remote services.

### Outcomes

- Explicit, safe, timestamped runtime capability observations.

### Work

1. Add master feature toggle, off by default.
2. Add per-server consent showing exact executable, arguments, cwd, environment key names, remote URL, and risks.
3. Spawn stdio with `Process` executable + argument array—never through a shell.
4. Add strict environment allow policy, output limits, timeouts, cancellation, and process-tree termination.
5. Implement MCP initialize/initialized lifecycle and negotiated capabilities.
6. Enumerate only `tools/list`, `resources/list`, `resources/templates/list`, and `prompts/list`, with pagination and limits.
7. Never call a tool, read a resource, or execute a prompt.
8. Implement Streamable HTTP with TLS, redirect, authorization, and protocol-version safeguards.
9. Do not implement OAuth token capture until a separate security design is approved.
10. Persist only sanitized observations with timestamp and expiry.
11. Add test MCP servers that are benign, noisy, slow, malformed, oversized, and non-terminating.

### Definition of done

- No probe can begin without per-target consent in the current safety model.
- Test servers cannot hang the app or leave child processes running.
- A probe failure changes runtime observation only; static inventory remains intact.
- Security review approves logging, redaction, process, and network behavior.

## Phase 9 — hardening, packaging, and release

### Outcomes

- Notarized, supportable beta with reproducible builds and a privacy story.

### Work

1. Performance profile cold/incremental scans and graph rendering.
2. Fuzz malformed parsers and symlink/path boundaries.
3. Run accessibility audit and UI automation.
4. Confirm Developer ID/App Sandbox decision.
5. Add hardened runtime, entitlements, signing, archive, notarization, and staple flow.
6. Add app icon, About, acknowledgements/licenses, version/changelog.
7. Add privacy policy/data handling documentation.
8. Add crash/log collection policy; no content capture by default.
9. Run clean-machine installation and upgrade/migration tests.
10. Tag a beta only after tracker release gate passes.

## Suggested `/goal` execution slices

Keep each run independently verifiable:

1. Bootstrap and run script.
2. Domain + redaction types.
3. Skill parser + fixtures.
4. JSON/JSONC/TOML MCP parsers + fixtures.
5. Codex skill/MCP adapter vertical slice.
6. Claude skill/MCP adapter vertical slice.
7. Copilot/VS Code vertical slice.
8. Cursor/OpenCode vertical slice.
9. Resolution engine.
10. Persistence/incremental scanning.
11. Skills UI.
12. MCP UI.
13. Client/workspace/diagnostics UI.
14. Plugins/profiles.
15. Graph/export.
16. Probe only after a separate safety checkpoint.
17. Packaging/release.
