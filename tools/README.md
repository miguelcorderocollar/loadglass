# Repository tools

Tools here orchestrate builds, fixture generation, release staging, and
cross-surface verification. They may invoke the Rust build system,
but inventory discovery itself remains inside `inventory-core` and never
executes discovered MCP commands or contacts MCP endpoints.

| Script | Checks |
| --- | --- |
| `check_cli.sh` | CLI smoke test against the synthetic fixtures (Linux and macOS) |
| `check_client_icons.sh` | Every client has a logo that Qt's SVG renderer can draw |
| `release_manifest.py` | Writes `loadglass-latest.json` (the manifest `loadglass update --check` reads) from a release's `*.sha256` files; `release_manifest_test.py` checks it against `fixtures/update/loadglass-latest.json` |
| `check_omarchy_api.sh` | Every `modelRoot.X` the plugin's views call exists in `Panel.qml`, and every file using `qs.Ui` types imports it (`qmllint` misses both; at runtime they leave the panel blank). Also checks the translation catalogs: every key the QML uses is in `i18n/en.json`, and every other catalog uses only those keys, with the same placeholders and plural forms |
