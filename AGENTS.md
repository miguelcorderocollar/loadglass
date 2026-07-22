# Repository workflow

- After completing and verifying a feature, commit all changes belonging to that feature with a focused commit message.
- Preserve unrelated user changes and keep them out of the feature commit.
- After the commit succeeds, relaunch the freshly built macOS app with `./script/build_and_run.sh --verify` so the user can immediately inspect the result.
- Do not report a feature as complete until the commit and verified relaunch have succeeded, or clearly report the blocker if either step fails.
