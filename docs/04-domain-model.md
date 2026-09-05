# Domain model and resolution

## Modeling rule

Never collapse data while discovering it. Every artifact first becomes an occurrence with a precise origin. Grouping, deduplication, and “effective” state are derived views that retain links to all occurrences.

## Core identifiers

All IDs must be stable across rescans when the source is unchanged.

| Identifier | Construction |
| --- | --- |
| `ClientID` | Stable adapter string such as `codex`, `claude-code`, `cursor`, `vscode`, `github-copilot`, `opencode` |
| `WorkspaceID` | Persisted UUID associated with a standardized selected path/bookmark |
| `ProfileID` | Hash of client ID plus stable profile location/provider ID |
| `SourceID` | Hash of client, source kind, scope, profile/workspace context, and standardized source URL/provider ID |
| `OccurrenceID` | Hash of source ID, artifact kind, declared key/name, and source location within the document |
| `DefinitionFingerprint` | Content-derived, secret-insensitive canonical representation |
| `CanonicalTargetID` | File resource identity or standardized resolved target URL for symlink grouping |

File path alone is not a sufficient occurrence ID: one file can define many MCP servers, and the same file can be interpreted for multiple clients.

## Primary types

### Client

- ID and display name.
- Surfaces: desktop, editor, CLI, cloud.
- Detection state: installed, configured-only, not detected, inaccessible, unknown.
- Detected versions and application/CLI paths.
- Adapter version and last verified date.
- Primary documentation links.

### Workspace

- Persisted ID and display name.
- Selected root URL.
- Standardized/canonical URL.
- Git worktree root, if any.
- Security bookmark, if the distribution model needs it.
- Enabled clients and last successful scan.
- Accessibility state: available, moved, permission denied, missing.

### Profile

- Client owner.
- Stable provider/profile key.
- Display name.
- Root/config URL if visible.
- Local/remote classification.
- Whether the profile can be inspected on this Mac.

### SourceDescriptor

- Client(s) that requested the source.
- Scope and origin kind.
- Workspace/profile association.
- URL or runtime provider ID.
- Expected parser/manifest type.
- Precedence rank or merge layer supplied by the adapter.
- Read/trust/managed flags.
- Discovery explanation.

`SourceDescriptor` records discovery evidence, not artifact ownership. Its
client relationship answers which adapter requested or recognized the source.
It must not be used as a native-owner field unless the adapter has separate
evidence for that claim.

## Identity and provenance

These dimensions are independent and should remain independent in snapshots,
filters, and views:

| Dimension | Question it answers | Current model or evidence | What it does not prove |
| --- | --- | --- | --- |
| Physical occurrence | What concrete file, directory, or provider evidence was observed? | `OccurrenceID`, source path, canonical target, and source links. Copies are separate occurrences; symlinks retain both path and target. | That the artifact has one native client owner. |
| Source provenance | How and where did discovery find it? | `SourceID`, requesting client relationship, scope, origin, workspace/profile context, source precedence, and discovery explanation. | That the client which scanned the path owns or loads every artifact there. |
| Native identity | Does the evidence establish a client owner? | A verified client identity when supported. Use `primaryClient: shared` for a neutral skill record when no single owner is established. | A client installation, enabled state, or runtime connection. |
| Compatibility | Which clients recognize the location or format? | `compatibleClients` for skills and adapter/source evidence elsewhere in the current v3 model. | Current availability, selected client, precedence winner, or connection. |
| Resolution | Which occurrence is effective for a complete context? | Derived from client, workspace, profile, version, and adapter precedence rules. Losing occurrences can be marked `shadowed` or linked as evidence. | Filesystem presence or successful parsing by itself. |
| Runtime connection | Did a supported runtime interface observe a connection? | Timestamped runtime observation with method, outcome, and expiry. | Any static configuration claim when no observation exists. |

`shared` is a neutral identity value, not another client. Surfaces should
render it without a client logo and keep compatible-client filters available.
When an artifact kind does not yet have a first-class native-owner or
compatibility field, consumers must preserve the existing evidence and avoid
deriving one from `client`, `origin`, or the path alone. A future field or
schema change must be additive and versioned.

## Source accessibility and artifact status

Source accessibility and artifact status describe different stages of the
pipeline. A source can be present but invalid, or inaccessible and therefore
produce no artifact row. A parsed artifact can be available without being the
effective winner for any context.

For the current CLI contract:

- Source rows retain permission-denied locations as `inaccessible` and retain
  readable-but-invalid sources as `invalid`, with diagnostics explaining the
  failure. Missing source candidates are omitted from current scans.
- Artifact status describes the retained occurrence, for example
  `available`, `invalid`, `inaccessible`, or `unknown` where the adapter emits
  those values. It must not be used as a substitute for source coverage.
- Effective and `shadowed` are resolution results. They require a selected
  context and must not be inferred from a path, origin, or source precedence
  number alone.
- Compatibility is a relationship to a client parser or location rule. It is
  not a runtime observation.
- `connected` and `unreachable` belong only to fresh, timestamped runtime
  observations. Without one, static records remain unverified.

This separation gives the UI a plain-language filter model. Source coverage
can explain what was checked and what was denied. Artifact filters can explain
what was parsed or invalid. Resolution and runtime filters can stay advanced
until their evidence exists. Empty, partial, cancelled, and error states must
keep their scan diagnostics and must not be rendered as an empty inventory.

### SkillOccurrence

- Occurrence/source/client/scope identifiers.
- Declared name, description, and optional supported metadata.
- Directory and `SKILL.md` URLs.
- Canonical symlink target and broken-link state.
- Content fingerprint and file summary.
- Frontmatter validation diagnostics.
- Provenance from `skills-lock.json`: source, source URL, source type, ref, skill path, computed hash, plugin name when present.
- Availability modifiers: disabled, permission-denied pattern, internal/hidden, client-incompatible, unknown.
- A shared or client-agnostic source uses `primaryClient: shared`; this is a
  neutral discovery identity, not a client owner. `compatibleClients` remains
  the independent list of clients that can consume the skill.
- Never persist the full Markdown body in the main index.

### MCPServerOccurrence

- Occurrence/source/client/scope identifiers.
- Declared server name.
- Declared and normalized transport.
- Normalized launch/endpoint descriptor.
- Enabled/disabled value if explicitly declared.
- Trust/approval/policy state if statically observable.
- Startup/tool timeouts and tool filters when present.
- Source location inside the file for diagnostics.
- Unknown fields preserved as redacted shape metadata, enabling forward-compatible diagnostics.
- Secret findings contain only category and location, never the value.

### RuntimeObservation

Optional and never inferred from a file:

- Observation ID and timestamp.
- Client or probe implementation/version.
- Server occurrence/effective server association.
- Connection outcome and duration.
- Negotiated protocol version and server implementation metadata.
- Advertised capability categories.
- Counts and sanitized names/descriptions of tools, prompts, resources, and templates if the user opted to enumerate them.
- Error category and redacted summary.
- Expiration/staleness state.

## Scope vocabulary

Use shared labels in the UI, while preserving client-native names:

| Normalized scope | Examples |
| --- | --- |
| `session` | Copilot `--additional-mcp-config` |
| `workspacePrivate` | Claude local scope stored in `~/.claude.json` for one project |
| `workspaceShared` | `.mcp.json`, `.vscode/mcp.json`, `.cursor/mcp.json`, project `opencode.json` |
| `workspaceAncestor` | Skills discovered between CWD and repository root |
| `profile` | VS Code user profile MCP config |
| `user` | Home/config-directory definitions |
| `plugin` | Installed agent plugin |
| `extension` | VS Code/Cursor extension provider |
| `organization` | Remote defaults/connectors/enterprise skills |
| `managed` | MDM/admin-enforced configuration |
| `admin` | Machine-wide filesystem locations such as `/etc/codex/skills` |
| `builtIn` | Client-bundled skills or MCP servers |
| `system` | Tool-bundled definitions not owned by a user/workspace |

Every occurrence also retains `nativeScopeLabel` so “local” can mean Claude’s private project scope without being confused with an ordinary project file.

## Normalized endpoint model

### Stdio

- Executable as declared and, only when safe, resolved executable path.
- Ordered arguments with secret-bearing segments replaced by typed placeholders.
- Environment variable names; values replaced by `present`, `missing`, `literal-secret-risk`, or `reference` states.
- Working directory as a standardized path with home/workspace abbreviation for display.
- The app must never concatenate these fields into a shell command for execution.

### Remote

- Transport (`http`, `sse`, `webSocket`).
- Scheme, normalized host, port, and path.
- Query keys with values redacted.
- Header names with values classified/redacted.
- OAuth/auth mode metadata without tokens.

### In-process/runtime

- Provider client and extension/plugin/built-in identifier.
- Optional manifest location.
- No fabricated command or URL.

## Secret detection and redaction

Redaction happens before parsed data crosses into the domain snapshot.

Detect at minimum:

- keys matching token/key/secret/password/authorization/cookie patterns;
- `Authorization` and other authentication headers;
- URL user info and sensitive query parameters;
- long bearer-like literal values;
- environment values embedded directly instead of variable references;
- command arguments following known secret flags.

Represent a redacted value as metadata:

- redaction category;
- whether it was a literal, environment reference, input variable, or managed reference;
- optional safe suffix length/count, but no literal prefix or suffix by default;
- source range for the warning.

Hashing must not leak a secret through a reusable unsalted hash. Definition fingerprints should replace secret values with typed placeholders before canonicalization.

## Definition fingerprinting

### Skills

Use two fingerprints:

- Metadata fingerprint: normalized name, description, and supported frontmatter.
- Folder fingerprint: relative file paths plus file contents, matching `skills-lock.json` semantics where practical.

The metadata fingerprint supports fast grouping. The folder fingerprint distinguishes copies that share metadata but contain different scripts/references.

### MCP servers

Canonicalize:

- normalized transport;
- executable and ordered args, with secret placeholders;
- URL scheme/host/port/path and query-key shape;
- environment/header key names and reference categories;
- non-secret behavior fields such as cwd, enabled, timeout, and tool filters.

Keep separate fingerprints for endpoint equivalence and full behavior equivalence. Two definitions can point to the same endpoint while using different timeouts or tool filters.

## Resolution contexts

Effective state is always calculated for a complete context:

```text
ResolutionContext = client + workspace? + profile? + detected client version? + runtime environment?
```

A global-only inventory can show occurrences without inventing a workspace-specific effective state.

## Resolution algorithm

1. Select occurrences the client adapter can load in the context.
2. Exclude or mark invalid definitions that fail required schema validation.
3. Apply explicit disabled, permission, trust, or managed-policy status.
4. Match duplicates according to client semantics, usually declared name; plugins/connectors may match endpoint.
5. Apply the adapter’s ordered precedence.
6. For replacement semantics, select the entire highest-precedence occurrence.
7. For merge semantics, preserve layers and derive a merged effective entry field by field.
8. Attach shadow/override edges from every losing occurrence to the effective result.
9. Keep each physical skill occurrence singular, then attach its primary and compatible client relationships.
10. Produce a concise explanation and an ordered evidence list.

## Client-specific rules

### Claude Code

- Local/private project > project-shared > user > plugin > connector for duplicate MCP entries.
- Replace whole MCP entry; do not merge fields across those scopes.
- Respect project trust and approval states when visible.
- Skill precedence differs from MCP and includes enterprise > personal > project, with namespaced plugin skills and nested variants.

### GitHub Copilot CLI

- Session override > plugin > workspace/repository > user for named MCP definitions.
- Session overrides appear only with runtime/session evidence.
- Workspace files are searched upward to Git root.
- Built-in servers retain a built-in origin and may be disabled by flags or policy.

### VS Code

- Evaluate workspace and selected user profile sources.
- Record enable/disable and trust separately from server definition when observable.
- Extension and plugin providers remain distinct origins.
- Imported discovery must link to its original source to avoid double-counting.

### Codex

- Evaluate user and trusted project TOML sources using Codex config semantics.
- Project definitions must not be considered active for an untrusted workspace.
- Treat native `~/.agents/skills` and installer-specific `$CODEX_HOME/skills` as different source paths until evidence shows the active client loads both.

### Cursor

- Evaluate global and project MCP files, then plugin/built-in/runtime providers when supported.
- Record editor and CLI observations independently when their discovery behavior differs.
- Adapter rules are versioned because skills and plugin behavior are evolving.

### OpenCode

- Preserve every config layer.
- Deep-merge layers in documented load order; later sources override conflicting keys without dropping unrelated keys.
- Apply managed settings as enforced constraints.
- Then extract effective MCP entries from the merged config.
- Skill availability also considers `permission.skill` patterns.

## Status vocabulary

| Status | Meaning |
| --- | --- |
| `effective` | Expected winner for the chosen context |
| `available` | Loadable and not shadowed, where winner semantics do not apply |
| `shadowed` | Lower-precedence occurrence replaced by another |
| `merged` | Contributed one or more fields to an effective merged definition |
| `disabled` | Explicitly disabled by definition/settings |
| `blocked` | Denied by policy or permission |
| `pendingApproval` | Client requires trust/approval before use |
| `rejected` | Client approval state explicitly rejects it |
| `invalid` | Parse/schema/frontmatter failure prevents use |
| `incompatibleLocation` | Exists on disk but this client does not load this location |
| `missingDependency` | Referenced executable/env/input/provider is unavailable |
| `configuredUnverified` | Static definition exists; runtime connection not observed |
| `connected` | Fresh timestamped runtime observation succeeded |
| `unreachable` | Explicit runtime probe failed |
| `runtimeOnly` | Observed from runtime/provider with no readable filesystem definition |
| `unknown` | Adapter cannot safely decide |

## Diagnostics

Diagnostics contain severity, stable code, client/source/occurrence links, safe message, optional source range, suggested next step, and documentation URL.

Initial diagnostic families:

- malformed JSON/JSONC/TOML/YAML;
- missing required skill frontmatter;
- skill directory/name mismatch;
- broken or escaping symlink;
- duplicate name with different content;
- shadowed MCP entry;
- unsupported/unknown transport;
- URL present with missing transport where a client requires it;
- command missing or unresolved;
- literal secret risk;
- missing environment reference;
- untrusted or pending project source;
- plugin manifest points to a missing path;
- client adapter rule is older than detected client version;
- source unreadable or outside approved roots;
- runtime observation stale.

Diagnostics should explain what the app knows and how it knows it. They must not claim a client bug unless runtime evidence supports that conclusion.
