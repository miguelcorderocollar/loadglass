# Testing, privacy, and security plan

## Quality strategy

Most correctness lives below the UI: path selection, parsing, redaction, fingerprinting, precedence, and merge rules. These layers should be deterministic pure code with fixture coverage. UI tests cover the smaller set of critical journeys and accessibility behavior.

## Test pyramid

### Unit tests

- Stable identifiers and path normalization.
- Secret classification/redaction.
- JSON/JSONC/TOML/YAML parsing.
- Client schema extraction.
- Fingerprinting and endpoint equivalence.
- Per-client duplicate matching and precedence.
- OpenCode deep merge and field provenance.
- Diagnostic generation.
- Search indexing of safe fields only.

### Fixture integration tests

Run complete scan pipelines against fake homes/workspaces with injected environment and filesystem services.

Each fixture records:

- fake home and config roots;
- selected workspace/CWD and Git root;
- client versions/detection signals;
- source files and symlinks;
- expected occurrences;
- expected effective resolutions;
- expected diagnostics;
- expected sanitized snapshot.

### Golden snapshots per client

`fixtures/golden/<client>/` holds one tiny synthetic `home/` and `workspace/`
for every client id in `crates/inventory-core/src/registry.rs`. Each covers,
where the client supports it: a global and a workspace skill; an MCP server of
every documented transport (stdio, HTTP, SSE); a secret-bearing env, header,
or URL query value; a disabled entry; and a plugin or marketplace.

`crates/skills-mcp-cli/tests/golden.rs` runs the built binary against each
fixture with `scan --format json` and with `ls --for <client> --all --json` and
`ls mcps --for <client> --all --json`, then compares the normalized result with
`fixtures/golden/<client>/expected.json`. A mismatch prints a compact line
diff. The child process gets a cleared environment with `HOME` set to the
fixture home, so `XDG_*`, `CODEX_HOME`, `CLAUDE_CONFIG_DIR`, and other client
overrides on the developer machine never apply, and the real home is never
read or written.

The normalizer makes the goldens portable across machines and runs:

- the absolute fixture directory becomes `<FIXTURE>`;
- `startedAt`, `completedAt`, durations, and host details (`producer.version`,
  `os`, `arch`) become `<volatile>`;
- the per-scan salted `contentFingerprint` becomes `<per-scan>`;
- ids and fingerprints of the form `<prefix>-<32 hex>` hash absolute paths, so
  they become `<prefix>-#N` aliases numbered in document order, which keeps
  cross-references between records checkable;
- arrays of objects are sorted by their content with hashes masked. Arrays of
  strings keep the order the scanner produced.

The test also fails if the canary `sk-test-REDACT-ME` appears anywhere in
stdout or stderr of any command, or if any fixture produces no record for its
own client.

To update goldens after an intended behavior change:

```sh
UPDATE_GOLDEN=1 cargo test -p skills-mcp-visualizer-cli --test golden
git diff fixtures/golden
```

Review the diff before committing; a golden records current behavior, so a
scanner bug found while writing a fixture stays in the golden and is reported
as a separate issue rather than hidden.

To add a client fixture:

1. Add the client id to `CLIENTS` in `crates/skills-mcp-cli/tests/golden.rs`.
2. Create `fixtures/golden/<client>/home/` and `workspace/` with the paths the
   client documents (add a `.gitkeep` if one side is empty). Use only
   synthetic values and `sk-test-REDACT-ME` for anything secret-bearing.
3. Run the update command above and review the new `expected.json`.

### UI tests

- First launch with global results and no workspace.
- Add/remove/rescan workspace.
- Search skill and inspect all occurrences.
- Compare a skill across clients.
- Inspect a shadowed MCP server and its resolution evidence.
- Filter diagnostics and reveal a source.
- Cancel scan while retaining prior snapshot.
- Settings and cache clear confirmation.
- Keyboard-only traversal and main VoiceOver labels.

### Performance tests

- 1, 10, and 50 selected workspace fixtures.
- 100, 1,000, and 10,000 skill occurrences.
- 100, 1,000, and 5,000 MCP definitions.
- Large but bounded config/skill files.
- Symlink fan-out and duplicate copies.
- Cold scan, warm scan, one-file invalidation, and graph layout.

### Fuzz/property tests

- Malformed JSONC comments/trailing commas/strings.
- TOML keys and nested tables with unusual names.
- YAML frontmatter boundaries and aliases.
- Path traversal, Unicode normalization, case sensitivity, long names, and cycles.
- Redaction canaries embedded in every scalar position.
- Resolution invariants: preserving occurrences, deterministic winner, no cycles in override edges.

## Required fixture matrix

### Skills

- Valid minimal `SKILL.md`.
- Missing name, missing description, wrong types, malformed YAML.
- Optional metadata used by each client.
- Directory/name mismatch.
- Copy vs symlink vs broken symlink.
- Two locations pointing to one canonical target.
- Same name/same content and same name/different content.
- Project, parent, nested, global, admin, plugin, extension, and built-in origins.
- `skills-lock.json` valid, missing, corrupt, stale hash, normalized name mismatch, plugin grouping.
- Client-specific permission/disable state.
- Oversized body/supporting directory.
- Unreadable file and directory move during scan.

### MCP by transport

- stdio with command/args/env/cwd.
- Streamable HTTP with URL, headers, environment references, and OAuth metadata.
- SSE legacy.
- WebSocket where supported.
- In-process/plugin/extension provider.
- Missing/unknown transport and client-specific defaults.
- Disabled, pending approval, rejected, blocked, and managed.
- Duplicate name with equal and unequal endpoint fingerprints.
- Literal secrets in env, headers, URL, args, and nested unknown fields.
- Comments and trailing commas in JSONC.
- Empty/placeholder remote URL.
- Unicode server names and normalized tool naming edge cases.

### Client precedence

- Claude local > project > user > plugin > connector.
- Copilot session > plugin > workspace > user, plus built-ins/policy.
- VS Code workspace vs each profile and separately stored enable/trust state.
- Codex user vs trusted/untrusted project.
- Cursor project vs global and editor vs CLI observations.
- OpenCode remote → global → custom → project → directories → inline, with managed enforcement.
- Skills precedence and compatibility paths independently from MCP precedence.

## Parser acceptance requirements

- Never crash on malformed or adversarial input.
- Return partial valid definitions only when the client itself would reasonably do so; otherwise fail the source with a precise diagnostic.
- Preserve source/key location when parser support allows it.
- Preserve unknown-field names and type shapes after redaction.
- Enforce read limits before allocating entire oversized files.
- Never include a raw parser input in an error description.

## Threat model

### Protected assets

- Local credentials and tokens in agent configuration.
- Source code and private workspace paths.
- SSH keys, shell configuration, and other files reachable by malicious symlinks.
- Integrity of client configuration and skills.
- Host execution privileges.
- OAuth/session state owned by other clients.

### Trust boundaries

- User-selected workspace content may be untrusted after cloning a repository.
- Checked-in `.mcp.json`, `.codex/config.toml`, plugin manifests, and skill scripts are untrusted input.
- Installed plugins/extensions are code-bearing packages.
- Local stdio MCP definitions are arbitrary command execution descriptions.
- Remote MCP endpoints and their metadata are untrusted network peers.
- Logs, exports, clipboard, crash reports, and UI previews are exfiltration paths.

### Primary threats

- A malicious config tricks inventory into executing a command.
- A config or path leaks secrets into logs/index/UI/export.
- A symlink escapes an approved root to read sensitive files.
- Oversized/deep/cyclic content causes denial of service.
- A malformed parser payload causes a crash or unsafe allocation.
- A remote probe sends credentials to a redirected/untrusted host.
- A local probe leaves subprocesses running or accepts stdout that is not MCP protocol.
- An app action accidentally edits/deletes a user source.
- A stale runtime observation is presented as current truth.

## Mandatory MVP controls

- No process launch or network request from discovery/scanning modules.
- Catalog refresh is isolated from discovery/scanning, disabled by default, and limited to explicit read-only marketplace metadata requests.
- Source files opened read-only.
- Explicit bounded known roots and selected workspaces.
- Symlink resolution and escape diagnostics before reading targets.
- File count, size, depth, and total-byte limits.
- Structured redacted value types; avoid free-form dictionaries after parsing.
- Unified logs use private/safe fields and no config bodies.
- Persistence accepts only sanitized domain types.
- Export serializes from sanitized snapshots, never source files.
- Clipboard actions copy safe normalized values unless the user deliberately opens the original externally.
- No analytics/telemetry content collection.
- Cache deletion is the only destructive in-app operation in MVP and requires exact app-owned target validation.

## Secret-handling verification

Seed fixtures with unique canary strings in:

- environment values;
- HTTP headers;
- URL userinfo/query values;
- command arguments;
- TOML/JSON/YAML unknown fields;
- parse errors and comments;
- skill bodies/supporting file names;
- plugin manifests.

After every integration/UI/export test, scan:

- in-memory serialized snapshot;
- persistence store;
- test logs;
- diagnostic descriptions;
- rendered accessibility labels where inspectable;
- JSON/Markdown exports.

The test fails if any canary survives outside the isolated raw parser input fixture.

## Optional MCP probe controls

The [MCP security guidance](https://modelcontextprotocol.io/docs/tutorials/security/security_best_practices) treats local server definitions as arbitrary code execution risk. The probe phase must therefore satisfy these constraints:

### Consent

- Feature disabled by default.
- Per-target confirmation before first launch/contact under the current definition fingerprint.
- Show exact executable and arguments without truncation, cwd, environment key names, and remote endpoint.
- State that a local server runs with the app/user privileges.
- Definition fingerprint change invalidates prior consent.

### Local stdio

- Use `Process.executableURL` and ordered arguments; never `/bin/sh -c`.
- Do not evaluate shell expansions, command substitutions, pipes, redirects, or chained commands.
- Resolve executable explicitly and warn on package runners such as `npx`, `uvx`, or `docker` that may download/run code.
- Start with a minimal allowlisted environment plus explicitly referenced safe variables; do not dump the whole app environment.
- Limit stdout/stderr bytes and line/message size.
- Parse newline-delimited JSON-RPC only; stdout noise is a protocol diagnostic.
- Enforce initialize, request, and total session deadlines.
- On cancel/timeout, close stdin, then terminate, then force-kill after a bounded grace period; verify child process policy.

### Remote HTTP

- HTTPS required except explicit localhost development consent.
- Validate redirects and do not forward authorization across host changes.
- Apply connect/read/total timeouts and response size limits.
- Do not send stored tokens from another client.
- Initially support unauthenticated or user-supplied ephemeral header references only; defer OAuth storage.
- Respect negotiated protocol version headers.

### Protocol scope

Follow the MCP lifecycle: `initialize`, server response, `notifications/initialized`, then bounded list requests only. The official [MCP lifecycle specification](https://modelcontextprotocol.io/specification/2025-06-18/basic/lifecycle) requires capability negotiation and timeouts.

Allowed requests:

- `tools/list` with pagination;
- `resources/list` with pagination;
- `resources/templates/list` with pagination;
- `prompts/list` with pagination;
- ping/cancellation as needed.

Forbidden in the inventory app:

- `tools/call`;
- `resources/read`;
- `prompts/get` if it executes or expands remote content beyond safe metadata needs;
- sampling, elicitation, roots containing private paths, or any write action;
- automatic OAuth authorization.

### Runtime data retention

- Store server implementation name/version, protocol version, capability flags, sanitized item metadata/counts, timestamps, and redacted errors.
- Do not store full tool schemas until a separate need and privacy review justifies it.
- Mark observations stale after a configurable short interval or when the definition fingerprint changes.

## Destructive-operation policy

MVP does not modify source configuration. App-owned cache deletion must:

1. Resolve the exact app container/support directory.
2. Refuse broad/home/root/unresolved targets.
3. Stop active scan/watch tasks that reference the cache.
4. Delete only documented app-owned files.
5. Report what was removed and that source configuration was untouched.

Future management actions require separate ADRs, lossless parser/edit support, previews, backups, atomic writes, and undo/recovery.

## Release security gate

- Threat model reviewed against implementation.
- Secret canary suite passes.
- Parser fuzz suite has no crashes or unbounded allocations.
- Symlink escape/cycle tests pass.
- No scan module imports/calls process or network execution services.
- Persistence schema contains no raw-value fields.
- Logs sampled from real-world scans contain no secrets/config bodies.
- Hardened runtime and signing verification passes.
- If probing ships, it receives a separate process/network security review.
