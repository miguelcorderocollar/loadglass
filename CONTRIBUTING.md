# Contributing

Loadglass has one shared, read-only Rust inventory CLI and several
surfaces that consume its versioned snapshot: the Omarchy plugin, the TUI,
the GPUI desktop app, and the parked macOS app and Raycast integration. Issues and pull requests should make that
boundary explicit.

## Issue titles

Use one of these prefixes at the start of the title:

- `[CLI]` — shared Rust CLI, parser, resolver, progress events, diagnostics, or snapshot schema.
- `[MACOS]` — native macOS app behavior or presentation.
- `[OMARCHY]` — Omarchy/Quickshell plugin behavior or packaging.
- `[TUI]` — terminal interface behavior.
- `[DESKTOP]` — GPUI desktop app behavior or packaging.
- `[RAYCAST]` — Raycast integration.
- `[CROSS-SURFACE]` — a shared CLI contract and two or more consumers.
- `[BUG]` — incorrect or regressed behavior.
- `[RESEARCH]` — investigation or design decision before implementation.
- `[DOCS]` / `[CI]` — documentation or automation-only work.

Use the most specific prefix. If an issue starts from a surface request but
requires the shared snapshot or CLI to change, use `[CROSS-SURFACE]` and call
out the CLI contract explicitly.

## Issue best practices

1. Keep one issue focused on one user outcome. Split unrelated cleanup or
   platform work into separate issues.
2. State the problem before the proposed implementation. Include concrete
   commands, source paths, fixture names, or a minimal reproduction when
   possible.
3. Define acceptance criteria that can be tested. Include empty, loading,
   partial, error, cancellation, and success states for multi-step work.
4. Describe scope and non-goals. Note whether the change affects the shared
   CLI, the snapshot schema, one surface, or several surfaces.
5. Never paste credentials, tokens, private URLs, raw configuration, or
   unredacted local paths into an issue. Use sanitized output and fixtures.
6. For discovery work, preserve provenance and explain what was checked,
   skipped, unavailable, or only inferred. Do not turn a read-only scan into
   installation, command execution, or network access without an explicit
   opt-in design.
7. For network or scan work, require visible progress and actionable errors;
   a static `Loading…` or an empty result is not sufficient.

## Development expectations

Keep client-specific parsing and security policy in the shared CLI where
possible. Surfaces should consume the snapshot and progress contracts rather
than reimplementing discovery. Add fixtures and tests with behavior changes,
run the relevant Swift and Rust checks, and keep generated output and local
configuration out of commits.

Before opening a pull request, summarize the changed surface(s), tests run,
security/privacy impact, and any follow-up issue. Preserve unrelated working
tree changes.

## Adding a client

Add client-owned source paths to `crates/inventory-core/src/registry.rs` and
keep only dynamic cases, such as profile enumeration or environment path lists,
in `discovery.rs`. Verify each path in first-party documentation or an
authoritative client path table, then add a sanitized fixture and a focused
scanner test. Extend MCP parsing only for the documented configuration shape,
and keep secret values redacted. Update the supported clients table in
`docs/cli.md`. Missing paths must remain absent from `sources[]` so the registry
does not imply that a client is installed.
