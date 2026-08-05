# Repository workflow

- After completing and verifying a feature, commit all changes belonging to that feature with a focused commit message.
- Preserve unrelated user changes and keep them out of the feature commit.
- After the commit succeeds, relaunch the freshly built macOS app with `./script/build_and_run.sh --verify` so the user can immediately inspect the result.
- Do not report a feature as complete until the commit and verified relaunch have succeeded, or clearly report the blocker if either step fails.
- Every loading or network/scan state must show visible motion, such as an indeterminate spinner or progress indicator, alongside its status text; never leave a static “Loading…” or “Refreshing…” message without animation.
- Multi-step operations must expose their current step, progress, successful/partial completion, and actionable errors; never hide command or network failures behind an empty result or an indefinite loading state.
