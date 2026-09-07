# macOS app boundary

The native Swift package intentionally remains at the repository root for the
0.x line. `Package.swift`, `Sources/`, `Tests/`, `script/build_and_run.sh`, and
`script/package_release.sh` are the stable macOS entry points used by existing
contributors and CI.

This directory is the reserved home for macOS-only assets that should not be
imported by the shared inventory core. A future major release may move the
Swift package here after updating the compatibility scripts in one change.

The app consumes the shared v3 snapshot through a process provider. A build
places `skills-mcp-visualizer` in `Contents/Helpers`, and the UI starts one
read-only `scan --format json --progress jsonl` process per refresh. Swift
still owns cache persistence, local filtering and indexes, marketplace network
refresh, previews, resolution explanations, and file watching because those
capabilities are not part of the current v3 CLI contract.

This keeps the migration boundary explicit: Rust owns discovery, bounded
parsing, redaction, diagnostics, and snapshot production; Swift owns app
orchestration and presentation.
