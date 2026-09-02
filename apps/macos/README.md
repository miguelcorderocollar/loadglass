# macOS app boundary

The native Swift package intentionally remains at the repository root for the
0.x line. `Package.swift`, `Sources/`, `Tests/`, `script/build_and_run.sh`, and
`script/package_release.sh` are the stable macOS entry points used by existing
contributors and CI.

This directory is the reserved home for macOS-only assets that should not be
imported by the shared inventory core. A future major release may move the
Swift package here after updating the compatibility scripts in one change.

The app currently has a small v3 snapshot decoder and contract test, but its
live scanner and UI still use the native Swift implementation. A future
`feat/macos-cli` surface branch will add a provider abstraction so the app can
consume `skills-mcp-visualizer scan` without duplicating Rust discovery rules,
while retaining a safe native fallback during migration.
