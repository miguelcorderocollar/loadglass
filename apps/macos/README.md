# macOS app

The macOS Swift package lives here. Build and test it from the repository root
with `swift build --package-path apps/macos` and
`swift test --package-path apps/macos`, or use the stable root entry points
`script/build_and_run.sh` and `script/package_release.sh`.

The app consumes the shared v3 snapshot through a process provider. A build
places `loadglass` in `Contents/Helpers`, and the UI starts one
read-only `scan --format json --progress jsonl` process per refresh. Swift
still owns cache persistence, local filtering and indexes, marketplace network
refresh, previews, resolution explanations, and file watching because those
capabilities are not part of the current v3 CLI contract.

This keeps the migration boundary explicit: Rust owns discovery, bounded
parsing, redaction, diagnostics, and snapshot production; Swift owns app
orchestration and presentation.

The CLI path intentionally does not crawl `Documents/Cowork/skills` or cloud
storage. The app adds those folders with `--skill-root` only after the user
authorizes the exact location under Discovery. This differs from the legacy
scanner, which discovered those folders automatically.

The app shows as **Loadglass** (ADR-020). The Swift package, target, and
executable keep the `SkillsMCPVisualizer` name, and the stored preference keys
keep their `skills-mcp-visualizer.` prefix, so existing settings carry over.
