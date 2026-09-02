# macOS app boundary

The native Swift package intentionally remains at the repository root for the
0.x line. `Package.swift`, `Sources/`, `Tests/`, `script/build_and_run.sh`, and
`script/package_release.sh` are the stable macOS entry points used by existing
contributors and CI.

This directory is the reserved home for macOS-only assets that should not be
imported by the shared inventory core. A future major release may move the
Swift package here after updating the compatibility scripts in one change.
