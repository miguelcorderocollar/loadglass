# Contributing

Loadglass has one shared, read-only Rust inventory CLI and several
surfaces that consume its versioned snapshot: the Omarchy plugin, the TUI,
the GPUI desktop app, and the parked macOS app and Raycast integration. Issues and pull requests should make that
boundary explicit.

## Issue titles

Use one of these prefixes at the start of the title:

- `[CLI]` — shared Rust CLI, parser, resolver, progress events, diagnostics, or snapshot schema.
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
run the relevant checks, and keep generated output and local
configuration out of commits.

Before opening a pull request, summarize the changed surface(s), tests run,
security/privacy impact, and any follow-up issue. Preserve unrelated working
tree changes.

## Branches and releases

`main` is the only long-lived branch. Merging to `main` publishes nothing:
`install.sh`, the website and the docs all point at the latest **release**,
never at `main`, so finished features can wait there until the next version.

1. **Features:** one branch and one pull request per feature, merged into
   `main` when its checks pass. Put the issue and the PR in the next
   version's milestone (for example `0.3.0`), which is the running list of
   what that release will contain.
2. **Release:** when the owner decides to ship, one pull request bumps the
   version in `Cargo.toml`, `apps/desktop/Cargo.toml` and
   `apps/omarchy/manifest.json` (plus both `Cargo.lock` files), with short
   release notes in its description. After it merges, push the tag
   `vX.Y.Z` on that commit. The Release workflow builds and publishes the
   Linux CLI and TUI, the Omarchy plugin, and then attaches the macOS zip.
   Close the milestone.
3. **Versions:** a new feature bumps the minor version (0.2.0 → 0.3.0), and a
   release that only contains fixes bumps the patch (0.2.0 → 0.2.1).
4. **Urgent fix to the released version** while `main` holds unreleased
   features: branch `release/X.Y.x` from the `vX.Y.Z` tag, fix there (and on
   `main`), tag `vX.Y.Z+1` from that branch, then delete it.
   That tag's release must not become GitHub's "Latest": the `latest/download`
   links (`install.sh`, the site, and the `loadglass-latest.json` manifest
   behind `loadglass update --check`) would move back to the older line. If
   a newer minor is already out, the Release workflow creates the patch
   release with `gh release create … --latest=false` itself; check on the
   Releases page that the newest version is still Latest, and if not, fix it
   with `gh release edit vX.Y.Z+1 --latest=false`. Clients never offer a
   downgrade either way. A tag with a `-` (`v0.4.0-rc.1`) is published as a
   prerelease and never becomes Latest.

A pull request that changes the release tooling runs every release build as a
dry run without publishing. GitHub's macOS runners can queue for a long time.
If the Mac job is cancelled, re-run only `macos` and `publish-macos`, since the
Linux release is already out.

## Adding a client

Add client-owned source paths to `crates/inventory-core/src/registry.rs` and
keep only dynamic cases, such as profile enumeration or environment path lists,
in `discovery.rs`. Verify each path in first-party documentation or an
authoritative client path table, then add a sanitized fixture and a focused
scanner test. Extend MCP parsing only for the documented configuration shape,
and keep secret values redacted. Update the supported clients table in
`docs/cli.md`. Missing paths must remain absent from `sources[]` so the registry
does not imply that a client is installed.
