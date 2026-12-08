# Repository workflow

- After completing and verifying a feature, commit all changes belonging to that feature with a focused commit message, then push the commit to the current branch's configured upstream and verify that the remote contains `HEAD`.
- Preserve unrelated user changes and keep them out of the feature commit.
- On macOS hosts, after the commit succeeds, relaunch the freshly built macOS app with `./script/build_and_run.sh --verify` so the user can immediately inspect the result. On non-macOS hosts, skip all macOS/Swift build, launch, and relaunch steps and verify only the relevant surface.
- After every push or PR merge to `main` on a Linux host, refresh the owner's local installs from `main` so they always match it, then report what was updated:
  - CLI and TUI: `cargo build --release -j 4 --locked`, then `install -m 755 target/release/loadglass target/release/loadglass-tui ~/.local/bin/`, and check `loadglass --version`.
  - Desktop app: `sh apps/desktop/packaging/install-local.sh` (updates `~/.local/bin/loadglass-desktop` and the "Loadglass Desktop" launcher entry).
  - Omarchy plugin: sync `apps/omarchy/` into the installed plugin as described in the next rule, even when the merge did not touch it, and confirm `diff -rq` finds no differences.
  - Skip a surface only if its build fails, and report the failure instead of leaving an older install silently in place.
- For Omarchy plugin changes, sync the checked-in `apps/omarchy/` files into the local review install at `~/.config/omarchy/plugins/miguelcorderocollar.loadglass/`, run `omarchy-shell shell rescanPlugins`, and verify the installed changed files match the repository before handoff. A rescan does not replace QML already loaded by an open panel: close and reopen the plugin panel, or run `omarchy restart shell` and summon it again, then verify the refreshed UI.
- On macOS hosts, do not report a feature as complete until the commit and verified relaunch have succeeded, or clearly report the blocker if either step fails. On non-macOS hosts, the macOS relaunch is not a required completion step.
- Every loading or network/scan state must show visible motion, such as an indeterminate spinner or progress indicator, alongside its status text; never leave a static “Loading…” or “Refreshing…” message without animation.
- Multi-step operations must expose their current step, progress, successful/partial completion, and actionable errors; never hide command or network failures behind an empty result or an indefinite loading state.

## GitHub issue workflow

- Use the issue templates in `.github/ISSUE_TEMPLATE/` and follow `CONTRIBUTING.md` for title prefixes, scope, acceptance criteria, provenance, and sanitized evidence.
- Keep the shared Rust CLI and snapshot contract as the source of truth for every surface. Use `[CLI]` for core changes and `[CROSS-SURFACE]` when a CLI contract change affects multiple consumers; use `[MACOS]`, `[OMARCHY]`, `[TUI]`, or `[RAYCAST]` for surface-specific work.
- New discovery or network work must preserve the repository defaults: read-only, bounded, redacted, and offline unless explicit opt-in is designed. Issues must describe visible progress, partial results, cancellation, and actionable errors for multi-step operations.
- Do not include credentials, tokens, private URLs, raw configuration, or unredacted local paths in GitHub issues, pull requests, fixtures, or logs.

## Parallel sub-agents

- Use parallel sub-agents only for work that can proceed independently without shared mutable state or ordering dependencies.
- Give each sub-agent a disjoint, explicit write scope, such as separate files or non-overlapping sections, and state the files it must not change.
- The coordinator owns the final review and integration. Check each result against the task and repository rules, resolve conflicts, run the relevant verification, and integrate only the needed changes.
- Use a shared worktree when sub-agents must edit the same files, depend on each other's uncommitted changes, or need coordinated cross-file changes that cannot be cleanly split.
