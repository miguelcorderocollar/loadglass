# Skills MCP Visualizer

A native macOS app for inspecting locally installed AI-client skills and MCP configuration in a single, privacy-conscious inventory.

The app reads local configuration, plugin manifests/catalogs, and `SKILL.md` metadata. It never executes plugin or MCP code or persists raw secret values. Marketplace catalog refresh is a separate, opt-in read-only action in Settings.

## Requirements

- macOS 14 or later
- Swift 6 toolchain

## Build and test

```sh
swift build --package-path apps/macos
swift test --package-path apps/macos
```

The shared read-only inventory CLI is built independently of the macOS app:

```sh
cargo test --workspace
cargo run -p skills-mcp-visualizer-cli -- scan --format summary
```

For a saved, machine-readable snapshot and focused lookups:

```sh
skills-mcp-visualizer scan --progress off --output snapshot.json
skills-mcp-visualizer query --input snapshot.json --kind mcps --transport http --format table
```

See [docs/cli.md](docs/cli.md) for cross-platform paths, output contracts,
redaction guarantees, progress, cancellation, and release guidance.

The initial terminal surface is available as a separate binary:

```sh
cargo run -p skills-mcp-visualizer-tui -- --cli skills-mcp-visualizer
```

The Omarchy Quattro surface lives in [apps/omarchy](apps/omarchy) and is
validated with `omarchy plugin validate` plus `qmllint` on an Omarchy host.

To launch the debug build:

```sh
./script/build_and_run.sh
```

To package a universal beta download for macOS 14 or later:

```sh
./script/package_release.sh 0.1.0-beta.1
```

## Project documentation

Detailed product, architecture, UX, and security notes live in [docs](docs/README.md).

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md) for issue-title prefixes, issue-writing
best practices, shared-CLI boundaries, and privacy/security expectations. Avoid
committing credentials, local configuration, or generated build output.

## License

Licensed under the [Apache License 2.0](LICENSE).
