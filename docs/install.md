# Installing on Linux and Omarchy

`install.sh` installs two things:

- the `skills-mcp-visualizer` CLI to `~/.local/bin` (or `<prefix>/bin`)
- the Omarchy plugin to `~/.config/omarchy/plugins/miguelcorderocollar.skills-mcp-visualizer/`

If `omarchy` is installed, it then runs `omarchy plugin validate`,
`omarchy-shell shell rescanPlugins`, and `omarchy plugin enable`. Otherwise
it skips those steps and says so. The script never uses `sudo`, never edits
shell rc files, and never touches other plugins.

## From a release (default)

Read the script before you run it:

```sh
curl -fsSL https://raw.githubusercontent.com/miguelcorderocollar/skills-mcp-visualizer/main/install.sh -o install.sh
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
git clone https://github.com/miguelcorderocollar/skills-mcp-visualizer
cd skills-mcp-visualizer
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
| `--uninstall` | Disable and remove this plugin and the CLI binary only |

Each step prints a numbered line, such as `[3/6] Verifying checksums`. If a
step fails, the script prints an `error:` line and a `fix:` hint, then exits
with a non-zero status. After installing, it compares
`skills-mcp-visualizer --version` with the plugin's `manifest.json` version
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

- `skills-mcp-visualizer-<v>-x86_64-unknown-linux-gnu.tar.gz` and its `.sha256`
- `skills-mcp-visualizer-<v>-aarch64-unknown-linux-gnu.tar.gz` and its `.sha256`
- `skills-mcp-visualizer-omarchy-<v>.tar.gz` and its `.sha256`

The tag must match the version in `apps/omarchy/manifest.json`.
