# Repository workflow

- After completing and verifying a feature, commit all changes belonging to that feature with a focused commit message.
- Preserve unrelated user changes and keep them out of the feature commit.
- After the commit succeeds, relaunch the freshly built macOS app with `./script/build_and_run.sh --verify` so the user can immediately inspect the result.
- Do not report a feature as complete until the commit and verified relaunch have succeeded, or clearly report the blocker if either step fails.
- Every loading or network/scan state must show visible motion, such as an indeterminate spinner or progress indicator, alongside its status text; never leave a static “Loading…” or “Refreshing…” message without animation.
- Multi-step operations must expose their current step, progress, successful/partial completion, and actionable errors; never hide command or network failures behind an empty result or an indefinite loading state.

## Parallel sub-agents

- Use parallel sub-agents only for work that can proceed independently without shared mutable state or ordering dependencies.
- Give each sub-agent a disjoint, explicit write scope, such as separate files or non-overlapping sections, and state the files it must not change.
- The coordinator owns the final review and integration. Check each result against the task and repository rules, resolve conflicts, run the relevant verification, and integrate only the needed changes.
- Use a shared worktree when sub-agents must edit the same files, depend on each other's uncommitted changes, or need coordinated cross-file changes that cannot be cleanly split.
