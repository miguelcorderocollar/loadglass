# Progress tracker

This is the canonical implementation tracker for `/goal` runs.

Last updated: 2026-12-07
Current status: typed parsing, client source discovery, plugin/marketplace evidence, installed-vs-catalog filtering, multi-version plugin deduplication with retained installation evidence, opt-in catalog refresh with step-by-step outcomes, narrow client-managed origin classification, grouped bundled skills, marketplace membership, bundled child-artifact relationships, fixture diagnostics, lockfile provenance, OpenCode field-level merge evidence, animated loading states, and a static client-adapter loadability registry are now in place; policy coverage, graph, and runtime probing remain in progress or intentionally deferred.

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

Entries below are the earlier macOS-era research log, kept for history.

## Plugin and marketplace research — 2026-08-05

Research used current first-party documentation and local macOS evidence. The scanner remains read-only by default: it parses local manifests, catalogs, settings, and plugin filenames; it does not execute plugin code, install packages, clone repositories, or call marketplace APIs unless the user explicitly enables the separate catalog-refresh setting. “Installed” means a local installed/cache source was found. A plugin listed only by a marketplace catalog is shown as a catalog entry.

| Client | Local evidence and support strategy | Marketplace behavior and explicit gap |
| --- | --- | --- |
| Codex | Parse `.codex-plugin/plugin.json` from known local plugin roots and bundled component markers (`skills/`, `.mcp.json`, `agents/`, `commands/`, `hooks.json`, `.app.json`). Scan the personal/workspace `.agents/plugins/marketplace.json` catalog and resolve safe relative local sources without treating them as installed. | Local catalogs are supported; the explicit refresh action tries `.agents/plugins/marketplace.json` and `api_marketplace.json` from registered GitHub sources. The hosted Plugin Directory, workspace role availability, app permissions, and refresh/publish state remain remote or managed evidence. Evidence: [OpenAI plugin help](https://help.openai.com/en/articles/20001256-plugins-in-codex/) and [OpenAI plugin examples](https://github.com/openai/plugins#readme). |
| Claude Code | Parse local marketplace clones under `~/.claude/plugins/marketplaces`, installed plugin cache manifests under `~/.claude/plugins/cache`, workspace `.claude-plugin/marketplace.json`, and `.claude-plugin/plugin.json` manifests. Preserve catalog-only versus local-installed state. | Support GitHub, Git, URL, npm, and local source descriptors as safe catalog strings; the explicit refresh action fetches URL sources and GitHub catalog paths only. Managed/seed marketplaces, enabled scopes, cache refresh, and plugin activation state are only shown when local evidence exists. Evidence: [discover plugins](https://code.claude.com/docs/en/discover-plugins), [marketplace schema](https://code.claude.com/docs/en/plugin-marketplaces), [plugin reference](https://code.claude.com/docs/en/plugins-reference). |
| GitHub Copilot CLI | Parse `~/.copilot/installed-plugins/<marketplace>/<plugin>` and supported cross-tool manifests (`plugin.json`, `.github/plugin/plugin.json`, `.claude-plugin/plugin.json`, `.cursor-plugin/plugin.json`). Read local marketplace catalogs when present and safe registration refs from settings. | Marketplace names, `marketplace.json` entries, local/Git/GitHub/npm source kinds, and enabled/disabled settings are supported as static evidence; the explicit refresh action tries GitHub catalog paths for registered sources. Enterprise plugin standards and session-only state remain out of scope. Evidence: [Copilot plugins](https://docs.github.com/en/copilot/concepts/agents/about-plugins) and [CLI plugin reference](https://docs.github.com/en/copilot/reference/copilot-cli-reference/cli-plugin-reference). |
| VS Code + Copilot | Parse `chat.pluginLocations` and `chat.plugins.marketplaces` from the local user settings file, workspace marketplace files where present, and Copilot CLI-installed plugin roots shared with VS Code. Preserve a separately configured disabled local plugin. | Registered marketplace refs are shown as “not fetched” until the explicit refresh action tries the GitHub catalog paths; extension-contributed providers, remote profiles, enterprise restrictions, and Marketplace API state are not fabricated. Evidence: [VS Code agent plugins](https://code.visualstudio.com/docs/agent-customization/agent-plugins). |
| Cursor | Record the official remote Marketplace as a client capability/limitation only. Do not crawl Cursor extension folders or infer plugin semantics from ordinary extensions. | Cursor documents a remote Marketplace and plugin bundles, but this environment has no stable local plugin manifest/registration contract suitable for static indexing. Evidence: [Cursor plugins](https://cursor.com/blog/marketplace). |
| OpenCode | Parse local `.opencode/plugins/*.js|*.ts` and `~/.config/opencode/plugins`, plus `plugin`/`plugins` entries in `opencode.json(c)`. Represent local paths and npm package references without importing or installing them. | OpenCode documents local/npm loading and an ecosystem directory rather than a local marketplace registry. Ecosystem/remote organization catalogs and runtime plugin IDs are explicit gaps. Evidence: [OpenCode plugins](https://opencode.ai/docs/plugins/). |
| Cowork / ChatGPT-hosted Codex | Keep workspace-managed plugin availability and app permissions in the client detail limitation; no stable local Cowork plugin manifest is assumed from ordinary skill folders. | The Plugin Directory is remote/workspace-managed. No network catalog fetch or permission inference is performed. Evidence: [Plugins in ChatGPT and Codex](https://help.openai.com/en/articles/20001256-plugins-in-codex/). |

### Catalog refresh and origin policy — 2026-08-05

The refresh design is intentionally narrow: read catalog metadata, merge it into the current evidence snapshot, and never install, clone, import, or execute a plugin. Claude documents GitHub/Git/URL/npm/local marketplace sources and `.claude-plugin/marketplace.json`; VS Code documents shorthand GitHub, HTTPS, SSH, and file marketplace registrations; OpenAI’s plugin examples document `.agents/plugins/marketplace.json`; GitHub’s Contents API provides bounded file reads. Evidence: [Claude marketplace docs](https://code.claude.com/docs/en/plugin-marketplaces), [VS Code agent plugins](https://code.visualstudio.com/docs/agent-customization/agent-plugins), [OpenAI plugin examples](https://github.com/openai/plugins#readme), and [GitHub Contents API](https://docs.github.com/en/rest/repos/contents).

| Concern | Decision | Rationale |
| --- | --- | --- |
| Permission | Add a Settings toggle, off by default, plus an explicit “Refresh known catalogs” action. | A local inventory scan remains offline and predictable; network access is an intentional user choice. |
| Public sources | Fetch a direct URL with read-only `URLSession`; resolve public GitHub `owner/repo` sources through raw catalog URLs. | No credential is needed for public metadata, and only the catalog file is fetched. |
| Private GitHub | Settings can discover accounts with `gh auth status --json hosts` and let the user select one. A selected account must already be the active `gh` account; the app uses `gh api` only for the catalog contents call and never reads, stores, or displays a token. | `gh auth status` exposes account identity without token material, while `gh api` reuses the CLI credential store. The app does not mutate global `gh` authentication with `gh auth switch`. Evidence: [gh auth status](https://cli.github.com/manual/gh_auth_status), [gh api](https://cli.github.com/manual/gh_api), and [gh auth login](https://cli.github.com/manual/gh_auth_login). |
| Git/SSH/npm sources | Keep the source visible as unsupported for the first refresh slice rather than cloning or installing. | A catalog reader should not silently broaden into repository checkout or package execution. |
| Per-client catalog paths | Try the registering client's stable convention first, then probe the other known repository conventions: Codex `.agents/plugins/marketplace.json`/`api_marketplace.json`, Claude `.claude-plugin/marketplace.json`, Copilot/VS Code `.github/plugin/marketplace.json` or `.github/plugins/marketplace.json`, then root `marketplace.json`. | A VS Code or Copilot settings registration can point to a Claude or Codex marketplace repository, so the registration client cannot be treated as the repository layout. Missing paths remain a diagnostic rather than fabricated catalog data. |
| Client-managed artifacts | Classify installed Codex bundles under `$CODEX_HOME/plugins/cache/openai-bundled/<plugin>/<version>/` and `$CODEX_HOME/plugins/cache/openai-primary-runtime/<plugin>/<version>/` as `Client-managed`, including their bundled skills and MCP files. Keep `openai-curated` and other cache roots as `Plugin` evidence unless a future adapter finds explicit managed-policy provenance. | Both Codex OpenAI cache families are provisioned by Codex rather than manually installed by the user; the current rule is deliberately limited to those known names. Claude’s cache is also used for ordinary marketplace installs and Copilot’s installed-plugins directory is user-managed. Claude documents separate managed/seed settings; Copilot documents administrator-installed standards without making the local cache path itself proof of policy. Evidence: [Codex bundled-cache evidence](https://github.com/openai/codex/issues/21138), [Claude plugin caching and managed scope](https://code.claude.com/docs/en/plugins-reference), [Copilot plugin configuration](https://docs.github.com/en/copilot/reference/copilot-cli-reference/cli-config-dir-reference). |
| Loading motion | Show a visible indeterminate spinner beside catalog-refresh status and button text while network metadata is loading; keep the existing scan progress indicator for inventory scans. | A status message alone is ambiguous in a desktop UI; motion makes in-flight work and completion distinguishable. |
| Skill grouping | Group active bundled skills under their owning plugin and collapse every group by default; show ungrouped skills under “Standalone skills.” | This keeps managed/plugin-provided skill inventories understandable without hiding standalone skills or changing selection semantics. |

Implemented in this slice:

- [x] Add opt-in catalog refresh settings, GitHub CLI account discovery without token capture, selected-active-account handling, public URL/GitHub reads, client-specific catalog path candidates, and catalog-only snapshot/cache merging.
- [x] Add Codex client-managed cache discovery for versioned bundles without requiring a plugin manifest; classify their skills/MCP files as managed and preserve parent/child relationships.
- [x] Add origin filters and client-managed badges to plugin, skill, and MCP browsers; keep installed-only plugin browsing inclusive of managed bundles while allowing managed-only filtering.
- [x] Group plugin-bundled skills under collapsed-by-default plugin disclosure groups and leave standalone skills in a separate section.
- [x] Add Skills `All` / `Plugins` / `Standalone` segmented views, defaulting to `All`.
- [x] Cache the skill-to-active-plugin relationship index and prepare it off the main actor from startup cache and refreshed snapshots; show progress while the index is being prepared instead of blocking the first Skills render.
- [x] Add isolated fixtures for managed Codex cache classification, token-free GitHub account parsing, catalog source classification, and non-installed catalog merging.
- [x] Collapse same-name plugin installations across versions into one browser row while retaining every installed version, root, manifest, status, and active state for the detail pane and sanitized cache.
- [x] Normalize cached/catalog plugin evidence on restore and refresh so stale duplicate version rows collapse without requiring a full rescan.
- [x] Restrict the client-managed marker to Codex’s `openai-bundled` and `openai-primary-runtime` caches, downgrade other Codex cache roots to ordinary plugin evidence, and render one compact managed marker.
- [x] Add visible spinner motion to catalog-refresh loading states and record the rule in `AGENTS.md`.
- [x] Add transparent account-discovery and catalog-refresh progress: current step, GitHub CLI/auth result, per-source repository/catalog outcome, plugin counts, attempted paths, diagnostics, and bounded CLI timeout errors.
- [x] Validate the GitHub CLI approach against the local authenticated `gh` installation: `github/awesome-copilot` resolves through `.github/plugin/marketplace.json`, `Managed-Red-Bull-HQ/com.redbull.agent.marketplace` through `.claude-plugin/marketplace.json`, and `Managed-Red-Bull-HQ/com.redbull.stellar.designsystem.skills` through `.agents/plugins/marketplace.json` (also `.claude-plugin/marketplace.json`). Remote refresh now probes these repository conventions even when a different client registered the source.

Implemented in this slice:

- [x] Add normalized plugin and marketplace occurrences with client attribution, scope, source kind, version, enabled/installed state, capability markers, and secret-safe fingerprints.
- [x] Parse JSON/JSONC plugin manifests and marketplace catalogs with bounded reads and typed diagnostics.
- [x] Discover known local plugin roots and settings for Codex, Claude Code, Copilot CLI, VS Code, and OpenCode; preserve Cursor/Cowork remote-only limitations.
- [x] Add Plugins & Marketplaces UI, client-detail support notes, sanitized export, versioned cache round-trip, and fixture coverage.
- [x] Distinguish installed plugins from catalog-only entries by default, retain known catalog totals versus unfetched totals, and provide separate Plugins/Marketplaces/All views with client, scope, marketplace, capability, search, and catalog filters.
- [x] Match installed Claude/Copilot marketplace paths and show every catalog plugin inside its marketplace, including installed state.
- [x] Attribute local bundled `SKILL.md` and plugin MCP configuration occurrences to active installed plugins; show the relationship in both plugin details and skill/MCP details. Catalog-only entries never create active child occurrences.
- [x] Replace skill/MCP popups with conditional right-side details panes; the pane is absent until an item is selected, and nested browser lists use native inset styling so the root sidebar remains visible.

## 2026-08-04 execution note

Priority for this run was the safe, high-value path from local discovery to investigation. The app now exposes redacted MCP evidence and occurrences, bounded scan cancellation, source-aware detail views, review metrics, and a native inspector. These capabilities make the existing six-client static inventory useful before adding more unstable adapter surfaces.

- [x] Add isolated-home scanner fixtures and test environment/config-home overrides without reading the real user inventory.
- [x] Add Git-boundary ancestor discovery for selected workspace sources.
- [x] Add secret-key classification for command arguments, environment keys, headers, and URL query keys; never retain their values in MCP items.
- [x] Add MCP detail/source/occurrence evidence with configured/unverified status language.
- [x] Add scan cancellation that retains the last complete snapshot, scan duration, and native progress/cancel affordance.
- [x] Add overview review-signal counts and navigation, a native inspector, safe status badges, build metadata, and Advanced/privacy guidance.
- [x] Add fixture tests covering JSONC, isolated source discovery, flag-value redaction, URL query redaction, safe key evidence, and secret canaries.
- [x] Add origin metadata and deterministic secret-insensitive definition fingerprints to normalized skills and MCP items.
- [x] Add static resolution context/evidence for readable workspace-over-global candidates and sanitized JSON/Markdown export.
- [x] Add bounded known-root file watching with debounce, automatic-rescan feedback, cancellation-safe rescan requests, and an opt-out setting.
- [x] Add canonical skill targets and reject broken or escaping skill symlinks with diagnostics.
- [x] Add a typed parser boundary, six-client schema fixtures/diagnostics, client source registry, and sanitized `skills-lock.json` provenance joins.
- [x] Add an app-owned versioned sanitized cache with startup restoration, redacted summary handling, source metadata/content fingerprints, and an explicit clear action.
- [x] Reuse unchanged normalized occurrences by source fingerprint and map watcher events to bounded source invalidation paths.
- [x] Fix cancellation cleanup/propagation so worker scans stop cooperatively and the last complete snapshot remains visible.
- [x] Discover local VS Code profile `mcp.json` files under the stable macOS application-data layout; remote and extension providers remain explicit gaps.
- [x] Audit known local plugin/managed metadata roots; stable local plugin manifests/catalogs are indexed where available, while managed/runtime-only sources remain explicit limitations.
- [x] Add OpenCode layered MCP resolution with normalized field provenance and source-backed detail evidence.
- [x] Add typed source-level scan progress and OSLog signpost instrumentation while keeping scan work bounded and cancellation-safe.
- [x] Add a static client-adapter registry with expected JSON containers, documented transports, and safe unsupported/unknown transport or invalid-endpoint diagnostics.
- [x] Filter adapter-unknown and invalid MCP definitions out of the effective static result while retaining them as visible evidence.
- [x] Add workspace rename and per-client discovery enablement with backwards-compatible persistence and scanner fixtures.
- [x] Add an on-demand bounded SKILL.md preview that redacts recognizable secret values and is never persisted.
- [x] Add client detail evidence with static source rules, observed paths, version/runtime boundaries, suggested next steps, and official documentation links.
- [x] Add deterministic mid-scan cancellation coverage with a bounded fixture and progress gate; full UI automation remains blocked by the local accessibility bridge.

Reprioritized/deferred: runtime MCP probing remains Phase 8 and is intentionally deferred because it executes local commands or contacts remote services and is not required for core inventory. Profiles, managed policy, remote-only catalog contents, and graph remain deferred where stable local evidence or client-specific resolution is still missing; the implemented plugin surface labels those gaps rather than implying runtime support.

Remaining priority order:

1. Complete per-client loadability/replacement behavior and remaining source fixtures on top of the typed parser/source-registry baseline; local plugin/catalog and bundled-child evidence is implemented, while managed and remote-only state remains conditional on stable local manifests.
2. Verify cancellation consistency under UI automation; bounded sequential scanning, source progress, and signposts are implemented, while parallel task groups remain intentionally unnecessary for this read-only workload.
3. Finish formal accessibility acceptance checks and the remaining diagnostics/workspace interaction polish; the comparison matrix, diagnostics filters, and scene state persistence are implemented.
4. Add profile/managed sources only where stable local manifests provide evidence; keep runtime-only providers explicit.
5. Consider graph visualization after resolution evidence is complete; it is an analytical enhancement, not a prerequisite for the current list/detail/export workflow.
6. Keep Phase 8 probing outside the core release until its separate consent and process/network security review is approved.

## Current review slice — implemented and locally verified

This section records the usable app that exists today. It is intentionally separate from phase gates: the broader phases require additional per-client fixtures, precedence resolution, cache reuse/invalidation, and security test evidence that are not yet implemented.

- [x] Build a dependency-free native SwiftPM macOS app targeting macOS 14+.
- [x] Provide Overview, Skills, MCP Servers, Clients, Workspaces, Diagnostics, and Settings views.
- [x] Persist explicitly selected workspace folders and scan them read-only.
- [x] Discover skill directories and `SKILL.md` metadata at known global/workspace paths for Codex, Claude Code, GitHub Copilot, VS Code, Cursor, and OpenCode.
- [x] Discover common MCP JSON, JSONC, and Codex TOML configuration paths for those six clients.
- [x] Surface scan failures as diagnostics and bound individual configuration reads to 2 MB.
- [x] Do not execute discovered MCP commands or contact MCP endpoints during scans.
- [x] Apply baseline redaction to displayed MCP URLs, query strings, and recognizable secret-bearing arguments.
- [x] Build the app, package and launch a `.app`, and verify the process with `./script/build_and_run.sh --verify`.
- [x] Run the current Swift Testing domain test with `swift test --package-path apps/macos`.
- [x] Initialize Git and commit the review slice as `19fa132`.

## Tracker rules

- Check an item only after implementation and its acceptance evidence exist.
- Keep at most one substantial task in progress in the active execution plan.
- A phase gate is checked only when every required item in that phase is checked.
- Do not check optional/stretch items to declare the main phase complete unless the gate explicitly requires them.
- Update this file in the same change that completes work.
- Never use a nearly exhausted goal budget as a reason to mark unfinished work complete.

## Planning and research

- [x] Inspect the empty workspace and confirm there are no local repository instructions.
- [x] Read the macOS SwiftUI scene/layout guidance.
- [x] Read the macOS build/run/debug bootstrap guidance.
- [x] Research `vercel-labs/skills` README and current source behavior.
- [x] Record the inspected Skills CLI package version and commit.
- [x] Research current skill locations for required clients from primary sources.
- [x] Research current MCP config sources and precedence for Codex.
- [x] Research current MCP config sources and precedence for Claude Code.
- [x] Research current MCP config sources for Cursor.
- [x] Research current MCP config sources and profiles for VS Code.
- [x] Research current MCP config sources and precedence for GitHub Copilot CLI.
- [x] Research current MCP config sources and merge order for OpenCode.
- [x] Research MCP lifecycle and security requirements for optional probing.
- [x] Write product scope and success criteria.
- [x] Write adapter-driven architecture and domain model.
- [x] Write UX, testing/security, roadmap, and architecture decisions.
- [x] Create the canonical implementation tracker.

### Planning gate

- [x] Documentation set is sufficient to start Phase 0 without another product-design pass.

## Phase 0 — project bootstrap

### Repository and project choice

- [x] Confirm whether the directory is already inside a parent Git repository.
- [x] Initialize Git at this repository root if needed; do not create a nested repository.
- [x] Choose SwiftPM GUI app or Xcode project.
- [x] Record the project-system decision in `docs/decisions.md`.
- [x] Confirm product/module names and a provisional bundle identifier.
- [x] Confirm macOS deployment target.
- [x] Enable strict Swift concurrency checking.
- [x] Create `.gitignore` appropriate to the chosen project system.

### Source structure

- [x] Create app entrypoint folder/file.
- [x] Create Domain module/folder.
- [x] Create Discovery module/folder and adapter/source/filesystem subfolders.
- [x] Create Parsing module/folder.
- [x] Create Resolution module/folder.
- [x] Create Persistence module/folder.
- [x] Create UI feature folders.
- [x] Create unit, fixture, and UI test targets/folders.
- [x] Ensure no monolithic root view contains service/parser logic.

### Build and run

- [x] Create project-local `script/build_and_run.sh` using the macOS skill bootstrap contract.
- [x] Implement stop-existing-process behavior.
- [x] Implement build behavior.
- [x] Implement correct `.app` bundle/launch behavior for the chosen project type.
- [x] Implement `--verify` process verification.
- [x] Implement `--logs` unified log streaming.
- [x] Implement `--telemetry` category-filtered streaming.
- [x] Implement or document `--debug` behavior.
- [x] Make the script executable.
- [x] Create `.codex/environments/environment.toml` after the script exists.
- [x] Point the Codex Run action at `./script/build_and_run.sh`.
- [x] Run `./script/build_and_run.sh --verify` successfully.

### App shell

- [x] Add primary `WindowGroup` and app activation behavior.
- [x] Add dedicated `Settings` scene.
- [x] Add `NavigationSplitView` root with stable selection.
- [x] Add Overview, Skills, MCP Servers, Clients, Workspaces, and Diagnostics placeholders.
- [x] Add native app commands/menu placeholders.
- [x] Add toolbar and inspector toggle placeholder.
- [x] Use system-adaptive colors/materials.
- [x] Add unified logging subsystem and categories.
- [x] Add build/version info service.

### Tests and CI

- [x] Add one passing domain unit test.
- [x] Add one launch/smoke UI test or documented app smoke test.
- [x] Add a single local command that runs non-UI tests.
- [x] Add macOS CI build and non-UI test workflow.
- [ ] Verify a clean checkout/build path.

### Phase 0 gate

- [x] App builds, launches, and verifies through the project-local script.
- [ ] Main window and Settings scene work.
- [ ] Non-UI tests pass locally and in CI.
- [x] Source/module boundaries match the architecture plan for the current read-only scope.

## Phase 1 — domain, parsers, redaction, and fixtures

Review-slice audit: typed parser results, bounded reads, malformed-input diagnostics, redaction canaries, and representative six-client fixtures are implemented and exercised locally. Lossless syntax-tree editing and richer typed privacy containers remain intentionally out of scope for this read-only build.

### Domain foundation

The original ID/profile model checklist is intentionally reduced for this release: `AgentClient`, `Workspace`, UUID-backed occurrences, and `ResolutionContext` provide the needed identity boundaries without introducing unused profile/source ID wrappers before stable profile manifests exist.

- [ ] Implement `ClientID`, `WorkspaceID`, `ProfileID`, `SourceID`, and `OccurrenceID`.
- [x] Implement client surface/source profile metadata; installation and version detection are intentionally not probed.
- [x] Implement workspace/source descriptors; profile descriptors remain deferred until stable profile manifests are available.
- [x] Implement normalized scopes with native scope labels.
- [x] Implement origin kinds.
- [x] Implement skill occurrence model.
- [x] Implement MCP server occurrence model.
- [x] Implement normalized transport and endpoint models.
- [x] Implement status and diagnostic models.
- [x] Implement immutable inventory snapshot.
- [ ] Implement runtime observation model without enabling probes.

### Privacy types

The current normalized models store redacted strings and safe key names rather than a generic typed redacted scalar/container graph. That richer representation is deferred unless lossless editing or richer schema inspection becomes a release requirement.

- [x] Implement sensitive-key classification at the parser boundary.
- [x] Implement header/query/env/argument secret classification.
- [ ] Implement typed redacted scalar/container representation.
- [ ] Ensure domain occurrence types cannot store raw secret-bearing values.
- [ ] Add privacy-safe debug descriptions.
- [x] Add secret-insensitive canonicalization/fingerprinting.
- [ ] Add canary-based unit tests for every redaction position; representative command, URL query, header, environment, preview, cache, and export canaries pass, while exhaustive generated-position coverage remains a hardening task.

### Parser dependency spike

- [x] Create representative YAML frontmatter fixtures.
- [x] Create representative TOML fixtures.
- [x] Create representative JSONC fixtures.
- [ ] Evaluate source-range diagnostics.
- [x] Evaluate malformed-input behavior and memory bounds.
- [ ] Evaluate concurrency safety, maintenance, license, and transitive dependencies.
- [x] Select a dependency-free Foundation parser strategy for the read-only review build.
- [x] Record the parser strategy in `docs/decisions.md` (ADR-013; lossless syntax-tree dependencies remain deferred).

### Parser implementation

- [x] Implement parser protocol and result type.
- [x] Implement bounded file reader.
- [x] Implement strict JSON parser helper.
- [x] Implement JSONC parser helper.
- [x] Implement TOML parser helper.
- [x] Implement YAML frontmatter extraction.
- [x] Implement skill validation and safe metadata extraction.
- [x] Implement `skills-lock.json` parser.
- [x] Implement lockfile provenance join rules.
- [x] Implement client-schema extraction helpers.
- [ ] Preserve safe unknown-field type shapes; unknown fields are ignored/redacted at the normalized boundary until a client-specific schema requires typed preservation.
- [x] Emit safe source-aware diagnostics.

### Fixture harness

- [x] Create isolated fake-home fixture helpers in scanner tests.
- [x] Create selected-workspace and Git-root fixtures.
- [x] Inject environment/config-home overrides through scanner instances without mutating process-global state.
- [x] Create symlink, broken-link, and escaping-link fixtures; loop-specific coverage remains a hardening task.
- [ ] Create unreadable/missing/moving-file fixtures; missing sources are covered, while permission/move races remain a hardening task.
- [ ] Create file size/count/depth limit fixtures; the 2 MB file bound is implemented, while count/depth limits are not product requirements for the current bounded source catalogue.
- [x] Add sanitized cache/export snapshot round-trip support.
- [x] Ensure tests never read actual home/client configuration.

### Phase 1 gate

- [x] Valid and malformed JSON, JSONC, TOML, and skill YAML fixtures pass.
- [x] Serialized cache/export snapshots contain no secret canaries; UI/log canaries are covered by the same redaction boundary and remain a hardening suite target.
- [x] Fingerprints are deterministic and secret-insensitive; occurrence UUIDs remain intentionally per-snapshot identity rather than stable cross-scan IDs.
- [x] Parser failures are diagnostics, not crashes.

## Phase 2 — skill discovery

Review-slice audit: the checked source locations are direct known-path scans only. Ancestor walking, environment overrides, symlink policy, lockfile provenance, and fixture coverage remain open.

### Shared discovery

- [x] Implement `ClientAdapter` protocol and static registry.
- [x] Inject `FileManager` into scanner/cache services; a broader filesystem protocol is unnecessary for the current dependency-free scope.
- [x] Implement safe path/environment expansion for documented home/config overrides.
- [x] Implement bounded directory enumeration for known roots and 2 MB file reads; unbounded recursive crawling remains unsupported.
- [x] Implement symlink canonicalization and escape policy; loop-specific fixtures remain open.
- [x] Implement skill candidate recognition.
- [x] Implement canonical/agent-specific skill occurrence grouping through primary/compatible clients and canonical symlink targets.
- [x] Implement source path deduplication without losing client attribution; MCP occurrences remain preserved for resolution evidence.
- [x] Implement explicit workspace registry and Git boundary resolution.

### Cowork skills review slice

- [x] Discover Cowork skills at `~/Documents/Cowork/skills`, immediate `~/Library/CloudStorage/*/Documents/Cowork/skills` roots, and selected-workspace `Cowork/skills`.
- [x] Attribute discovered Cowork skills distinctly in inventory, filters, and client counts.
- [x] Add an Authorized Cowork Folders setting that reopens the native folder picker, persists selected roots, exposes readability state, and rescans them without a broad home-folder crawl.
- [x] Add a privacy/settings recovery route for macOS cloud-folder access and make the scan-on-launch setting effective.
- [ ] Add Cowork-specific fixtures, configuration discovery, ancestor policy, and provenance semantics; standard/authorized-folder behavior is implemented, but additional Cowork configuration formats have no stable local manifest in this environment.

### Codex skills adapter

- [x] Discover `.agents/skills` from an explicit workspace through its Git boundary.
- [x] Discover `~/.agents/skills` native user source.
- [x] Discover `$CODEX_HOME/skills` installer-specific source.
- [x] Discover `/etc/codex/skills` when readable.
- [x] Represent system/installer origins when evidence exists; plugin sources remain deferred.
- [x] Label native vs installer-specific path discrepancy through origin/source hints.
- [x] Add duplicate/symlink/disabled fixture coverage.

### Claude Code skills adapter

- [x] Discover project `.claude/skills` and parent-to-root sources.
- [x] Discover nested skill roots through bounded relevant-ancestor policy.
- [x] Discover `$CLAUDE_CONFIG_DIR/skills` / `~/.claude/skills`.
- [ ] Discover plugin skill manifests/paths when available.
- [ ] Implement enterprise/personal/project and plugin namespace semantics.
- [ ] Add nested variant and precedence fixtures.

### GitHub Copilot skills adapter

- [x] Discover project `.github/skills`, `.agents/skills`, and `.claude/skills`.
- [x] Discover parent `.github/skills` behavior.
- [x] Discover `~/.copilot/skills` and `~/.agents/skills`.
- [x] Discover `COPILOT_SKILLS_DIRS` safely.
- [ ] Represent plugin, built-in, and remote organization origins.
- [ ] Implement documented duplicate priority.
- [ ] Add fixtures for every source kind.

### VS Code skills adapter

- [x] Reuse project/personal Copilot-compatible sources with distinct VS Code attribution.
- [ ] Parse `chat.agentSkillsLocations` from relevant settings scopes; VS Code settings formats are not stable enough in the current static source catalogue.
- [ ] Represent user profile association.
- [ ] Parse extension-contributed `chatSkills` manifests.
- [ ] Distinguish local and remote profile sources.
- [ ] Add workspace/profile/extension fixtures.

### Cursor skills adapter

- [x] Discover `.cursor/skills` project sources.
- [x] Discover compatible `.agents/skills` project sources.
- [x] Discover `~/.cursor/skills` and other verified shared sources.
- [ ] Record detected Cursor editor/CLI versions; version probing is intentionally disabled.
- [ ] Emit adapter-freshness/uncertainty diagnostics.
- [ ] Add editor/CLI-version fixtures.

### OpenCode skills adapter

- [x] Discover project `.opencode/skills` up to worktree boundary.
- [x] Discover project `.claude/skills` and `.agents/skills` compatibility sources.
- [x] Discover global OpenCode, Claude-compatible, and agent-compatible sources.
- [ ] Parse `permission.skill` patterns affecting availability; policy files are not treated as authoritative without a stable local manifest.
- [ ] Add ancestor, duplicate, permission, and compatibility fixtures.

### Development oracle and UI slice

- [ ] Add optional development-only comparison against `npx skills ls --json`.
- [ ] Document known output/version differences without parsing human output.
- [x] Publish skill occurrences in inventory snapshot.
- [x] Add minimal searchable Skills list.
- [x] Add skill detail with occurrences, canonical target, provenance, and diagnostics.
- [x] Add redacted/on-demand preview and Reveal in Finder.

### Phase 2 gate

- [ ] All six client families have global and workspace skill fixtures.
- [ ] Copies, symlinks, broken links, duplicates, invalid frontmatter, and lock provenance are explained.
- [ ] Native vs compatibility/installer-specific availability is visible.
- [ ] Skill scanning executes no scripts or CLIs in production.

## Phase 3 — static MCP discovery

Review-slice audit: the checked MCP work is a typed, common-schema, read-only implementation with client adapter metadata, loadability diagnostics, source precedence, and OpenCode merge evidence. Lossless syntax-tree editing, plugin/managed sources, and runtime-only providers remain deferred.

### Shared MCP parsing

- [ ] Implement client schema adapters over JSON/JSONC/TOML syntax trees; the current registry supplies schema metadata and diagnostics, while lossless syntax-tree editing is out of scope for read-only inventory.
- [x] Normalize stdio/HTTP/SSE/WebSocket/unknown transports; in-process providers remain runtime-only and are intentionally not represented as static endpoints.
- [x] Normalize secret-redacted command and remote endpoint descriptors.
- [x] Capture enabled/disabled and timeout metadata plus safe header/environment/query-key evidence; tool filters/trust remain adapter-dependent.
- [x] Implement secret-insensitive endpoint/normalized-definition fingerprints; full client behavior fingerprints remain deferred.
- [x] Add transport-default and invalid-combination diagnostics for unknown/unsupported transports and missing endpoints; richer client-specific combinations remain adapter work.

### Codex MCP adapter

- [x] Locate `$CODEX_HOME/config.toml` / `~/.codex/config.toml`.
- [x] Locate trusted-workspace `.codex/config.toml` through explicit workspace ancestors.
- [x] Parse `[mcp_servers.<name>]` stdio entries.
- [x] Parse Streamable HTTP/auth/header entries into redacted normalized fields; auth values are never retained.
- [x] Parse enabled/timeouts and safe key evidence; tool filters and unknown shapes remain adapter-dependent.
- [ ] Add trusted/untrusted project fixtures.
- [ ] Attribute shared ChatGPT desktop/CLI/IDE host configuration correctly.

### Claude Code MCP adapter

- [x] Parse user-scoped entries in `~/.claude.json`.
- [x] Parse private per-project/local entries keyed by project path from readable `.claude.json` project objects.
- [x] Parse project `.mcp.json`.
- [ ] Parse plugin-root `.mcp.json` and inline `plugin.json` entries.
- [ ] Parse known approval/rejection/disabled settings without exposing secrets.
- [ ] Represent connector and managed origins.
- [ ] Add local/project/user/plugin/connector/approval fixtures.

### Cursor MCP adapter

- [x] Parse global `~/.cursor/mcp.json`.
- [x] Parse workspace `.cursor/mcp.json`.
- [x] Normalize documented transports and fields.
- [ ] Represent plugin/built-in/runtime-only origins when evidence exists.
- [ ] Track editor vs CLI observation/adapter behavior.
- [ ] Add global/project/version fixtures.

### VS Code MCP adapter

- [x] Resolve default local user profile MCP config through the stable macOS application-data layout.
- [x] Resolve additional local profile MCP configs.
- [x] Parse workspace `.vscode/mcp.json` server definitions; inputs/sandbox values remain safe unknown-shape gaps.
- [x] Parse user/profile MCP configs.
- [ ] Parse `devcontainer.json` MCP declarations.
- [ ] Parse plugin `.mcp.json` / inline `mcpServers` declarations.
- [ ] Represent extension definition providers as static or runtime-only based on manifest evidence.
- [ ] Interpret separately stored enable/disable/trust state when safely readable.
- [ ] Distinguish local and remote user configs.
- [ ] Add workspace/profile/devcontainer/plugin/extension fixtures.

### GitHub Copilot MCP adapter

- [x] Parse `$COPILOT_HOME/mcp-config.json` / `~/.copilot/mcp-config.json`.
- [x] Discover `.mcp.json` upward to Git root.
- [x] Discover `.github/mcp.json` upward to Git root.
- [ ] Parse plugin-provided MCP declarations.
- [ ] Represent documented built-in MCP servers.
- [ ] Parse managed allow/deny policy when safely readable.
- [ ] Model session override as runtime-only unless explicit session evidence exists.
- [ ] Add user/workspace/plugin/built-in/policy fixtures.

### OpenCode MCP adapter

- [ ] Parse remote organization config shape when locally cached/explicitly provided; do not fetch silently.
- [x] Parse global `opencode.json` and `.jsonc` variants.
- [x] Parse `OPENCODE_CONFIG` custom file.
- [x] Parse project `opencode.json`/`.jsonc` up to Git root.
- [ ] Parse `.opencode` plugin declarations.
- [ ] Represent `OPENCODE_CONFIG_CONTENT` only as runtime evidence; never persist raw content.
- [ ] Parse macOS managed file/preference sources when readable.
- [x] Extract `mcp` entries from each preserved layer.
- [x] Add local/enabled/disabled and custom-layer fixtures; remote/managed fixtures remain deferred until stable local manifests are available.

### Minimal MCP UI slice

- [x] Publish static MCP occurrences in inventory snapshot.
- [x] Add searchable MCP server table.
- [x] Add normalized redacted MCP detail.
- [x] Add source occurrence list and diagnostics.
- [x] Ensure all static statuses say configured/unverified rather than connected.

### Phase 3 gate

- [ ] All documented static sources for six client families have fixtures.
- [x] Every normalized occurrence retains source and client evidence.
- [ ] Literal-secret canary scan passes across snapshots/logs/UI/export stubs.
- [x] Static discovery launches no MCP process and makes no remote request.

## Phase 4 — resolution, cache, scan coordination, and watching

Review-slice audit: sanitized cache persistence, source fingerprint reuse, bounded watcher invalidation, main-actor publication, OpenCode field-level merge evidence, source progress/signposts, and static client-adapter diagnostics are implemented. Client loadability filtering, policy semantics, adapter verification metadata, and full scan-coordinator guarantees remain open.

### Resolution engine

- [x] Implement resolution context `(client, workspace, profile, version, environment)`.
- [x] Implement client-loadability filtering; invalid definitions are non-effective and unsupported/unknown transports remain explicitly unknown.
- [x] Implement duplicate matching by name for the static resolver; endpoint-specific/client-specific matching remains open.
- [x] Implement replacement resolution with whole-entry semantics.
- [x] Implement per-field merge result/provenance for OpenCode.
- [x] Implement skill precedence/compatibility resolution independently from MCP using native/compatible clients, workspace scope, and readable occurrence evidence.
- [ ] Implement managed/policy/trust/permission constraints.
- [x] Implement effective/shadowed/disabled/invalid/unknown states for the static resolver; merged/blocked/policy states remain adapter-dependent.
- [x] Implement ordered human-readable evidence explanations for the static resolver.
- [x] Add determinism and occurrence-preservation tests for the static resolver.

### Persistence and cache

- [x] Select sanitized cache technology and record decision.
- [x] Implement persistence repository protocol.
- [x] Persist workspaces and display preferences.
- [x] Persist sanitized occurrence summaries/fingerprints/timestamps.
- [ ] Persist adapter verification/version metadata.
- [x] Exclude raw bodies/secret-bearing values by schema.
- [x] Add migration/versioning strategy.
- [x] Implement exact app-owned cache clear/rebuild.
- [x] Add persistence secret-canary and migration tests.

### Scan coordinator

- [x] Implement actor-owned scan lifecycle.
- [ ] Implement bounded concurrency/task groups; the current scanner is intentionally sequential to bound filesystem pressure and preserve deterministic source order.
- [x] Implement source-level progress reporting.
- [x] Implement cancellation.
- [x] Retain last complete snapshot on cancellation/failure.
- [x] Implement file metadata/content fingerprint reuse.
- [x] Reparse only changed sources.
- [x] Publish immutable snapshots on `@MainActor`.
- [x] Add scan duration/signpost instrumentation.

### File watching

- [x] Watch only successfully scanned known/selected roots.
- [x] Debounce/coalesce events.
- [x] Map events to source invalidations.
- [x] Handle moves/deletes/replacements through bounded source invalidation plus full-rescan fallback.
- [ ] Handle watcher overflow with manual/full rescan fallback.
- [x] Stop/rebuild watchers when workspace is removed or watching is disabled.
- [x] Add watcher lifecycle and targeted-reuse/invalidation coverage.

### Phase 4 gate

- [x] Every visible effective result has source-backed resolution evidence.
- [x] OpenCode merge provenance and replacement-client precedence fixtures pass.
- [x] Warm and one-file scans reuse cache correctly.
- [ ] Cancellation and watcher tests retain consistent published snapshots; scanner cancellation and watcher reuse/invalidation are covered, while a stable UI-level assertion that the previous snapshot remains visible is still blocked by native accessibility automation.
- [x] Cache clear removes only app-owned data and source configs remain untouched.

## Phase 5 — complete macOS inventory UI

Review-slice audit: the native UI now includes client totals, skill × client comparison, diagnostics filtering, scene-restored navigation/filter/inspector state, and explicit VoiceOver labels. Formal keyboard/contrast/VoiceOver acceptance runs and deeper resolution workflows remain open.

### Shared shell/components

- [x] Implement production navigation sidebar with lightweight native rows.
- [x] Implement toolbar, search, inspector, and scan progress/cancel affordances.
- [x] Implement reusable status badges with icon/text/accessibility labels.
- [ ] Implement client/scope/workspace filter controls; client/scope filters are implemented, while workspace selection remains an explicit scan scope rather than a list filter.
- [ ] Implement sortable table/list components.
- [x] Implement source link/reveal/copy-safe-value actions.
- [x] Implement loading, empty, partial-error, permission-diagnostic, and cancelled states through scan status, empty states, and diagnostics; a richer permission-specific recovery surface remains optional.
- [x] Preserve per-window selection/filter/inspector state.

### Review-slice interactions

- [x] Add client, scope, and favorites filters above Skills and MCP Servers.
- [x] Add persistent favorites that sort to the top of Skills and MCP Servers.
- [x] Add Copy Path/Endpoint and Reveal in Finder actions for discovered sources.
- [x] Add confirmed, recoverable Trash action for skill folders; MCP configuration deletion remains intentionally unsupported pending lossless config editing.
- [x] Add skill detail view with declared version, metadata, location, actions, and a bounded folder outline.
- [x] Keep Skills as a standard single-pane list and open skill details in a separate native sheet.
- [x] Bundle and render verified client SVG logos locally from the `svgl-logo-fetch` catalogue: GitHub Copilot, VS Code, Claude AI, Codex, Cursor, OpenCode, and Microsoft Copilot for Cowork.
- [x] Bundle and render the Model Context Protocol SVG in the MCP navigation, overview, and server list.
- [x] Copy the SwiftPM resource bundle into the packaged app so branded SVGs resolve at runtime.
- [x] Normalize the Codex and MCP SVG intrinsic canvases to prevent cropped/deformed AppKit rendering.
- [x] Render fixed-size PNG display variants from the verified Codex and MCP SVG source assets for reliable AppKit presentation.

### App identity

- [x] Convert the supplied macOS iconset archive into `AppIcon.icns` and bundle it with the review app.
- [x] Declare `AppIcon` in the packaged app's `Info.plist`.

### Overview

- [x] Add detected/configured client metric.
- [x] Add workspace and artifact counts.
- [x] Add invalid/disabled/secret-risk/diagnostic counts.
- [x] Make metrics navigate to results, including redacted MCP filtering.
- [x] Add scan time/duration/accessibility summary.
- [x] Add Add Workspace/Rescan/Review Diagnostics actions.

### Skills experience

- [x] Implement skill × client comparison matrix.
- [x] Implement skill list fallback/compact layout.
- [x] Implement skill search/sort/filter.
- [x] Implement detail summary and occurrence grouping.
- [x] Implement canonical/symlink/provenance sections; content drift comparison remains a history-dependent follow-up.
- [x] Implement diagnostics and supporting-file outline.
- [x] Implement on-demand redacted preview.

### MCP experience

- [x] Implement MCP table with transport/endpoint/client/scope/status columns.
- [x] Implement effective configuration summary with static-only boundary language.
- [x] Implement occurrence precedence/merge view, including non-effective adapter states and OpenCode field evidence.
- [x] Implement resolution evidence view.
- [x] Implement safe env/header/query-key display.
- [ ] Implement trust/policy/approval evidence.
- [ ] Reserve runtime section for timestamped observations only; runtime probing is deferred and static detail views explicitly label runtime state as unverified.

### Clients, workspaces, diagnostics

- [x] Implement client detail with detection/version/source rules/docs; client installation/version probing remains intentionally disabled.
- [ ] Implement client adapter freshness warnings; version metadata is intentionally not probed, so freshness cannot be claimed safely.
- [x] Implement workspace add/rename/remove/rescan/per-client enablement.
- [x] Confirm removing workspace never deletes source files.
- [x] Implement diagnostics list/group/filter/detail.
- [x] Add safe suggested next steps and documentation links.

### Menus, settings, accessibility

- [x] Implement app commands and resolve final shortcuts.
- [x] Add a visible native Settings toolbar button and document active keybindings in Settings.
- [ ] Provide pointer and keyboard/menu route for every primary action.
- [x] Implement General settings.
- [x] Implement Discovery settings.
- [x] Implement Privacy & Safety settings.
- [x] Implement Advanced/log/cache settings.
- [ ] Add localization catalog and move user-facing strings.
- [ ] Test keyboard-only navigation; static labels/keyboard shortcuts are present, but native UI automation is blocked by the local accessibility bridge closing for this app.
- [x] Add VoiceOver labels/values for matrix and status controls.
- [ ] Test increased contrast, Dynamic Type, Dark Mode, and Reduce Motion; requires a stable native UI automation session.

### Phase 5 gate

The implemented review slice covers the primary list/detail journeys and static accessibility labels. Full first-launch, keyboard-only, appearance, responsiveness, and cancellation-retention acceptance remains open because the local native accessibility bridge closes when queried for this app.

- [ ] First-launch/add-workspace journey passes.
- [ ] Skill investigation journey passes within three selections from search.
- [ ] MCP mismatch/shadow explanation journey passes.
- [ ] Main UI remains responsive during cold and incremental scan.
- [ ] Accessibility acceptance checks pass without color-only meaning.

## Phase 6 — plugin, extension, profile, and managed coverage

This phase is partially implemented. Stable local plugin manifests/catalogs now produce static package evidence, installed-vs-catalog filtering, marketplace membership, and local bundled skill/MCP relationships; profile registries, managed policy, and runtime-only providers remain explicit follow-ups.

- [ ] Resolve VS Code profile registry paths through stable local metadata.
- [ ] Show per-profile skills/MCP and local-vs-remote state.
- [ ] Parse VS Code extension-contributed skills.
- [x] Represent VS Code dynamic MCP providers honestly as an explicit runtime/remote limitation.
- [x] Locate Copilot installed plugin registry.
- [x] Parse Copilot plugin manifests, marketplace catalogs, source kinds, and enabled state when local settings expose it.
- [x] Locate Claude local marketplace clones and installed plugin cache roots.
- [x] Parse Claude plugin/marketplace manifests, version, catalog-only state, and local source descriptors.
- [x] Investigate Cursor plugin/built-in on-disk sources and record the remote-only limitation.
- [x] Represent Cursor plugin/Marketplace support as an explicit runtime/remote gap.
- [x] Investigate Codex plugin/app mapping manifests and local marketplace roots.
- [x] Implement Codex local plugin manifest/catalog indexing and explicit workspace/runtime gaps.
- [x] Parse OpenCode local plugin files and config package references; record that its ecosystem is not a local marketplace registry.
- [x] Keep catalog-only plugins out of the default installed view while exposing the catalog total and marketplace membership when known.
- [x] Show local bundled skill/MCP relationships for active installed plugins in both directions; catalog-only entries do not create active child occurrences.
- [ ] Parse readable enterprise/admin restrictions for each client.
- [ ] Mark enforced sources non-editable.
- [x] Add plugin catalog-only/installed/disabled/version fixtures.
- [ ] Add profile remote/inaccessible fixtures.

### Phase 6 gate

- [x] Every supported plugin occurrence identifies package, version, manifest/provider, and enabled state when available.
- [x] Runtime-only sources are visible as limitations, not silently omitted or fabricated.
- [x] Installed-vs-catalog state, marketplace plugin membership, and conditional list/detail panes are visible in the static UI.
- [ ] Profiles and managed policy influence effective state correctly.

## Phase 7 — graph and sanitized export

Graph work is reprioritized behind the comparison matrix, source-backed resolution, and export workflow. The current list/detail/matrix views provide the lower-risk analytical surface; graph implementation should begin only after plugin/profile/policy evidence is stable.

### Graph

- [ ] Implement deterministic client → source → artifact layout.
- [ ] Implement node/edge aggregation limits.
- [ ] Implement effective/shadowed/blocked edge styles with non-color cues.
- [ ] Synchronize graph and list selection by domain ID.
- [ ] Implement isolate/filter/explain-path interactions.
- [ ] Implement keyboard focus and accessibility-equivalent outline.
- [ ] Add graph performance and snapshot tests.

### Export

- [x] Define versioned sanitized export schema.
- [x] Implement JSON export.
- [x] Implement Markdown summary export.
- [x] Add explicit destination selection; preview remains open for a later UX pass.
- [x] Export only from sanitized snapshot models.
- [x] Run secret-canary scans over export fixtures.
- [ ] Add optional snapshot comparison/diff design.
- [ ] Implement snapshot diff only if accepted into release scope.

### Phase 7 gate

- [ ] Every graph relation has source evidence and an accessible text equivalent.
- [x] Export contains no raw secret values or unredacted config bodies.
- [ ] Large graph fixtures remain usable within documented limits.

## Phase 8 — optional MCP capability probe

This phase is intentionally outside the core release. Probing would execute local processes or contact remote endpoints and requires a separate threat model, consent UX, and security review; static inventory remains fully useful without it.

### Safety gate before implementation

- [ ] Re-review MCP specification lifecycle and current security guidance.
- [ ] Approve a dedicated process/network threat model.
- [ ] Confirm feature remains off by default.
- [ ] Confirm probes are not required for core inventory functionality.
- [ ] Approve consent UX and definition-fingerprint invalidation.

### Probe implementation

- [ ] Create isolated `MCPProbing` protocol/module unavailable to discovery code.
- [ ] Implement per-server consent with exact executable/args/cwd/env-key names or remote URL.
- [ ] Never construct or run a shell command string.
- [ ] Implement minimal environment policy.
- [ ] Implement stdio process lifecycle and newline JSON-RPC framing.
- [ ] Implement stdout/stderr/message/total byte limits.
- [ ] Implement initialize/initialized/version/capability negotiation.
- [ ] Implement bounded paginated `tools/list`.
- [ ] Implement bounded paginated `resources/list` and templates list.
- [ ] Implement bounded paginated `prompts/list`.
- [ ] Prohibit tools/call, resources/read, sampling, elicitation, and prompt execution.
- [ ] Implement cancellation, graceful close, terminate, force-kill, and child-process policy.
- [ ] Implement Streamable HTTP TLS/redirect/auth-header safeguards.
- [ ] Defer OAuth token capture/storage behind a separate design.
- [ ] Persist sanitized timestamped observations only.
- [ ] Invalidate/stale observations when definition changes or age threshold passes.

### Probe test servers and verification

- [ ] Add benign stdio test server.
- [ ] Add noisy stdout/stderr test server.
- [ ] Add malformed JSON-RPC test server.
- [ ] Add oversized response test server.
- [ ] Add slow/non-terminating/child-process test server.
- [ ] Add protocol-version mismatch test server.
- [ ] Add paginated capability test server.
- [ ] Add local HTTP redirect/TLS/auth leakage tests.
- [ ] Verify probe failure never changes static inventory.
- [ ] Verify no test leaves a process running.

### Phase 8 gate

- [ ] Independent security review approves execution, network, logging, redaction, and process cleanup.
- [ ] No probe starts without valid consent for the current definition fingerprint.
- [ ] Forbidden MCP operations are structurally unavailable from the probe API.
- [ ] Probe observations are timestamped, sanitized, expiring evidence.

## Phase 9 — hardening, packaging, and beta release

Release hardening and notarization are later delivery work. The current objective is the trustworthy local visualizer; no release gate is claimed until clean-checkout, distribution, and accessibility environments are available.

### Hardening

- [ ] Profile cold scan with 1/10/50 workspaces.
- [ ] Profile large skills/MCP inventory fixtures.
- [ ] Profile incremental scan and graph layout.
- [ ] Fix main-thread stalls and unbounded concurrency.
- [ ] Run parser/path/symlink fuzz suites.
- [ ] Run secret-canary suite across logs/store/UI/export.
- [ ] Run accessibility audit and UI automation.
- [x] Verify no production scan dependency on Node or client CLI.

### Distribution

- [ ] Confirm Developer ID vs App Sandbox decision.
- [ ] Add required hardened-runtime entitlements only.
- [ ] Configure signing identities/settings.
- [ ] Create archive/package script or documented workflow.
- [ ] Notarize and staple a release candidate.
- [ ] Verify Gatekeeper on a clean Mac/user account.
- [ ] Test config access and workspace permissions on clean installation.
- [ ] Test app upgrade, cache migration, and rollback/rebuild behavior.

### Product release assets

- [ ] Finalize name, icon, bundle ID, and About window.
- [ ] Add acknowledgements and dependency licenses.
- [ ] Write privacy/data handling document.
- [ ] Write user guide and limitations for static/runtime-only sources.
- [ ] Write changelog and release notes.
- [ ] Define support/debug report workflow with redaction.
- [ ] Confirm crash/log policy captures no content by default.

### Final release gate

- [ ] All required gates through Phase 7 pass; Phase 8 passes only if probing ships.
- [ ] Build/test/secret/security/accessibility suites pass from a clean checkout.
- [ ] Notarized app passes clean-machine smoke test.
- [ ] Documentation matches actual supported clients, paths, and limitations.
- [ ] No known critical data-loss, secret-leak, arbitrary-execution, or incorrect-resolution issue remains.
- [ ] Tag and publish beta release.

## Post-beta backlog

- [ ] Add safe source comparison/diff history.
- [ ] Add more clients through the adapter registry.
- [ ] Explore import/migration previews between clients.
- [ ] Design lossless config editing with backup/undo/atomic writes.
- [ ] Design skill install/update/remove around client CLIs or a reviewed library.
- [ ] Explore sandboxed/Mac App Store architecture with security-scoped bookmarks.
- [ ] Explore signed adapter metadata updates without remote code execution.
- [ ] Add team policy/reporting features only after privacy review.
