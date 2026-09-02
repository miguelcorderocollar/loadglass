# Multi-surface repository architecture

This repository is a staged monorepo. The root Swift package remains the
canonical macOS app entrypoint for the 0.x release line; moving it under
`apps/macos/` is deferred until a coordinated major-version migration can keep
the existing scripts and user workflows stable.

## Boundaries

```text
apps/macos/       macOS-only notes/assets; root Package.swift remains stable
apps/omarchy/     Omarchy Quattro QML plugin boundary
apps/raycast/     Raycast TypeScript/React extension boundary
packages/         generated/shared contracts only; no UI dependencies
crates/           Rust inventory core, CLI, and TUI
schemas/          versioned cross-surface JSON schemas
fixtures/         synthetic homes/workspaces and golden snapshots
tools/            build, verification, and release orchestration
Sources/          existing SwiftUI application implementation
```

The dependency direction is one-way:

```text
filesystem/config -> inventory-core -> skills-mcp-visualizer -> snapshot contract
                                      -> macOS adapter
                                      -> Omarchy adapter
                                      -> Raycast adapter
                                      -> TUI adapter (`skills-mcp-visualizer-tui`)
```

No frontend imports another frontend or parser implementation. The sanitized
snapshot and progress-event schemas are the integration boundary.
The macOS target also contains a small `SharedInventorySnapshotV3` Codable
adapter and contract test, so Swift can consume the CLI payload without
coupling the Rust core to SwiftPM.

## Rust module layout

The Rust crates keep their entrypoints intentionally thin:

```text
crates/inventory-core/src/
├── lib.rs        public API and module wiring
├── model.rs      snapshot records, scan options, and errors
├── discovery.rs  platform/workspace source resolution
├── scanner.rs    bounded traversal and record construction
├── parser.rs     config parsing and secret redaction
└── util.rs       deterministic IDs, timing, cancellation, and diagnostics

crates/skills-mcp-cli/src/
├── main.rs       process entrypoint and command dispatch
├── args.rs       Clap command/argument definitions
├── commands.rs   scan, query, source, and schema orchestration
├── query.rs      snapshot filtering semantics
├── output.rs     JSON, table, summary, and progress output
└── util.rs       CLI-only filesystem and duration helpers
```

Add scanner behavior to `scanner.rs`, source paths to `discovery.rs`, and
format/config handling to `parser.rs`; keep `lib.rs` and `main.rs` focused on
public wiring. This separation keeps each file reviewable and gives future
surface adapters stable, narrow seams to call.

## Hybrid delivery workflow

The shared CLI/core is the bottom dependency and each product surface remains
independently reviewable:

```text
main
└── feat/cli-monorepo       shared schema/core/CLI foundation
    ├── feat/omarchy-plugin Linux/QML surface
    ├── feat/tui            terminal surface (`crates/skills-mcp-tui`)
    ├── feat/raycast        Raycast surface
    └── feat/macos-cli      macOS provider integration
```

Use draft pull requests for the parallel branches and stack only genuinely
dependent work. The existing CLI PR remains the foundation; do not rename it
to `v2` after review has started. For an all-at-once beta, use the integration
`v2` branch from the accepted foundation, target the surface PRs at `v2`, and
promote `v2` to `main` only after the complete wave passes cross-surface
verification. This keeps `main` stable while preserving focused review diffs.

The remote `v2` branch is currently a pointer to the CLI foundation so that
surface work has a stable starting point; it intentionally has no empty draft
PRs. Once the foundation is accepted, branch each real surface change from
`v2` and open its draft PR against `v2`.

## Release ownership

- macOS app releases own the root SwiftPM package and `script/` entrypoints.
- CLI releases own `crates/` and publish platform archives/checksums.
- Raycast releases stage `apps/raycast/` as a standalone extension artifact.
- Omarchy releases stage `apps/omarchy/` into an archive with `manifest.json` at
  its root, because Omarchy discovers plugins from a root manifest. A future
  dedicated mirror repository is allowed, but the runtime plugin never assumes
  it is inside this monorepo.
- Shared changes are reviewed against `schemas/` and `fixtures/` first. CI runs
  independent Swift and Rust jobs (Rust on Ubuntu and macOS) so one runtime
  cannot mask another failure.

This arrangement keeps the current app working while making the CLI a stable
base for the Linux panel, Raycast command, and future terminal UI.
