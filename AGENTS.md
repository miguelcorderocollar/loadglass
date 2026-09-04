# Repository workflow

- After completing and verifying a feature, commit all changes belonging to that feature with a focused commit message.
- Preserve unrelated user changes and keep them out of the feature commit.
- After the commit succeeds, relaunch the freshly built macOS app with `./script/build_and_run.sh --verify` so the user can immediately inspect the result.
- Do not report a feature as complete until the commit and verified relaunch have succeeded, or clearly report the blocker if either step fails.
- Every loading or network/scan state must show visible motion, such as an indeterminate spinner or progress indicator, alongside its status text; never leave a static “Loading…” or “Refreshing…” message without animation.
- Multi-step operations must expose their current step, progress, successful/partial completion, and actionable errors; never hide command or network failures behind an empty result or an indefinite loading state.

## GitHub issue workflow

- Use the issue templates in `.github/ISSUE_TEMPLATE/` and follow `CONTRIBUTING.md` for title prefixes, scope, acceptance criteria, provenance, and sanitized evidence.
- Keep the shared Rust CLI and snapshot contract as the source of truth for every surface. Use `[CLI]` for core changes and `[CROSS-SURFACE]` when a CLI contract change affects multiple consumers; use `[MACOS]`, `[OMARCHY]`, `[TUI]`, or `[RAYCAST]` for surface-specific work.
- New discovery or network work must preserve the repository defaults: read-only, bounded, redacted, and offline unless explicit opt-in is designed. Issues must describe visible progress, partial results, cancellation, and actionable errors for multi-step operations.
- Do not include credentials, tokens, private URLs, raw configuration, or unredacted local paths in GitHub issues, pull requests, fixtures, or logs.
