# Golden-snapshot fixtures

One synthetic `home/` and `workspace/` per supported client. The test
`crates/skills-mcp-cli/tests/golden.rs` runs the built CLI against each with
`scan` and `ls [mcps] --for <client> --all --json`, normalizes the output, and
compares it with `<client>/expected.json`.

Secret-shaped values use the canary `sk-test-REDACT-ME`; the test fails if it
appears in any output. See `docs/07-testing-security.md` for the workflow.
