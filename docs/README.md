# Loadglass — planning index

Status: review slice implemented; broader roadmap remains in progress.
Research snapshot: 2026-07-22
Product name: **Loadglass** (formerly Skills MCP Visualizer; see ADR-020 in `decisions.md`)

This directory is the build plan for a native macOS app that inventories and visualizes agent skills and MCP server configurations across clients, user/global scopes, selected workspaces, profiles, plugins, and managed sources.

## Documents

1. [Product scope](./01-product-scope.md) — product goals, supported clients, user journeys, MVP boundary, and success criteria.
2. [Client and format research](./02-client-research.md) — current skill and MCP discovery behavior, configuration locations, precedence, and known gaps.
3. [Architecture](./03-architecture.md) — macOS architecture, modules, discovery pipeline, parser/adaptor boundaries, persistence, and filesystem access.
4. [Domain model and resolution](./04-domain-model.md) — normalized models, identity rules, deduplication, effective-state calculation, diagnostics, and redaction.
5. [UX and visualization](./05-ux.md) — navigation model, primary screens, matrix and graph views, desktop interactions, accessibility, and empty/error states.
6. [Implementation roadmap](./06-roadmap.md) — ordered phases, proposed source tree, dependencies, deliverables, and definitions of done.
7. [Testing, privacy, and security](./07-testing-security.md) — test matrix, fixture strategy, threat model, secret handling, and safe optional MCP probing.
8. [Progress tracker](./TRACKER.md) — the canonical checkbox list for implementation and `/goal` execution.
9. [Architecture decisions](./decisions.md) — decisions already made and decisions deliberately deferred to implementation spikes.
10. [Shared inventory CLI](./cli.md) — commands, portability, security, and release boundaries for the cross-surface binary.
11. [Design principles](./design-principles.md) — lean information architecture, keyboard-first behavior, evidence boundaries, and planned safe actions.

## How to use this plan with `/goal`

Use [TRACKER.md](./TRACKER.md) as the canonical execution state. A `/goal` run should:

1. Pick the first unchecked phase whose prerequisites are complete.
2. Mark only one substantial task as in progress in the active task plan.
3. Implement and verify the smallest coherent vertical slice.
4. Check an item only after its acceptance evidence exists: tests, build output, a verified UI state, or a documented decision.
5. Update the phase gate before moving to the next phase.
6. Record scope changes in the relevant plan document rather than silently changing the tracker.

Suggested initial goal:

> Build Phase 0 and Phase 1 from `docs/TRACKER.md`: scaffold the native macOS app and implement fixture-driven discovery/parsing foundations. Keep the app read-only and do not launch any discovered MCP server.

## Planning principles

- Inventory first, management later.
- Preserve every occurrence before computing an effective view.
- Never equate “a file exists” with “this client will load it.”
- Model precedence independently for each client.
- Never execute discovered MCP commands during ordinary scanning.
- Never persist raw secrets in the app index, logs, crash reports, or exports.
- Make uncertainty visible as a diagnostic instead of guessing.
- Treat client formats as versioned adapters, not a single universal schema.

## Baseline product decision

The first useful release is a local, read-only inspector for six client families:

- GitHub Copilot CLI/local client
- Visual Studio Code with GitHub Copilot
- Claude Code
- Codex (ChatGPT desktop, CLI, and IDE configuration on the same host)
- Cursor (editor and CLI)
- OpenCode

The code should allow more clients to be registered later without changing the domain model or UI architecture.
