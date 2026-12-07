# Installing on Linux and Omarchy

`install.sh` installs two things:

- the `loadglass` CLI and `loadglass-tui` to `~/.local/bin` (or `<prefix>/bin`)
- the Omarchy plugin to `~/.config/omarchy/plugins/miguelcorderocollar.loadglass/`

If `omarchy` is installed, it then runs `omarchy plugin validate`,
`omarchy-shell shell rescanPlugins`, and `omarchy plugin enable`. Otherwise
it skips those steps and says so. The script never uses `sudo`, never edits
shell rc files, and never touches other plugins.

## Upgrading from skills-mcp-visualizer

The product was renamed to Loadglass (ADR-020). For one release the installer
keeps the old names working and moves an existing install over:

- `skills-mcp-visualizer` and `skills-mcp-visualizer-tui` become symlinks to
  `loadglass` and `loadglass-tui` (the release tarball ships the same links).
  The plugin, the TUI, and the desktop app look for `loadglass` first and fall
  back to `skills-mcp-visualizer`; `LOADGLASS_CLI` replaces
  `SKILLS_MCP_VISUALIZER_CLI` / `SKILLS_MCP_CLI`, which still work.
- On Omarchy, after the new plugin validates, the installer copies
  `~/.config/omarchy/shell.json` to `shell.json.pre-loadglass-<timestamp>`,
  re-keys the bar entry and settings of `miguelcorderocollar.skills-mcp-visualizer`
  to `miguelcorderocollar.loadglass` (with `jq`), reloads the shell config,
  removes the old plugin folder, and enables the new plugin. Running it again
  changes nothing. The plugin's launcher entry becomes `loadglass.desktop`; the
  old `skills-mcp-visualizer.desktop` is removed only if the plugin made it.
- `loadglass diff --baseline` reads `~/.local/state/skills-mcp-visualizer/baseline.json`
  until a new baseline is saved, and the desktop app reads
  `~/.config/skills-mcp-visualizer/desktop.toml` until it first saves settings.

## From a release (default)

Read the script before you run it:

```sh
curl -fsSL https://raw.githubusercontent.com/miguelcorderocollar/loadglass/main/install.sh -o install.sh
less install.sh
sh install.sh                    # latest release
sh install.sh --version 0.1.0    # a specific release
```

The script detects `x86_64` or `aarch64` and downloads the CLI tarball and the
plugin tarball from the GitHub Release. Before it installs anything, it checks
each file against its `.sha256` file. If a checksum does not match, it stops
and changes nothing. It uses the same conventions as the rustup, uv, and
starship installers: curl over HTTPS only (wget as fallback), and
`sha256sum` or `shasum`.

## From source

```sh
git clone https://github.com/miguelcorderocollar/loadglass
cd loadglass
sh install.sh --from-source
```

This runs `cargo build --release --locked` and packages `apps/omarchy` with
`tools/package_omarchy_plugin.sh`. It needs Rust 1.85 or later.

## Options

| Flag | Effect |
| --- | --- |
| `--version <v>` | Release to install (default `latest`) |
| `--prefix <dir>` | CLI install prefix (default `~/.local`, binary goes to `<dir>/bin`) |
| `--from-source` | Build from the checkout instead of downloading |
| `--no-activate` | Skip the `omarchy` validate, rescan, and enable steps |
| `--dry-run` | Print every step and command without changing anything |
| `--uninstall` | Disable and remove this plugin and the CLI binaries only, including the `skills-mcp-visualizer` links and an old plugin folder |

Each step prints a numbered line, such as `[3/6] Verifying checksums`. If a
step fails, the script prints an `error:` line and a `fix:` hint, then exits
with a non-zero status. After installing, it compares
`loadglass --version` with the plugin's `manifest.json` version
and warns if they differ.

## Uninstall

```sh
sh install.sh --uninstall
```

## Troubleshooting

- **The CLI is not on PATH.** The installer warns when `~/.local/bin` is not on
  `PATH`. Add it in your shell profile, or set the plugin's `cliPath` setting
  to the absolute path that the installer printed. The Omarchy shell often
  does not inherit your interactive shell's `PATH`.
- **The versions differ.** Reinstall the CLI and the plugin from the same
  release, or run `--from-source` from a single checkout.
- **The panel still shows old QML.** A rescan does not reload a panel that is
  already open. Close and reopen the panel, or run `omarchy restart shell`.
- **The platform is not supported.** Prebuilt binaries are Linux-only. On
  other systems, use `--from-source`.

## Releases

Pushing a `v*` tag runs `.github/workflows/release.yml`. The workflow builds:

- `loadglass-<v>-x86_64-unknown-linux-gnu.tar.gz` and its `.sha256`
- `loadglass-<v>-aarch64-unknown-linux-gnu.tar.gz` and its `.sha256`
- `loadglass-omarchy-<v>.tar.gz` and its `.sha256`

The tag must match the version in `apps/omarchy/manifest.json`.
