# Distribution

How each surface reaches users on each platform, what exists today, and what
is planned. Status as of 2026-12-07. Tracking issue: #70.

## Principles

- **One version number.** The CLI, TUI, Omarchy plugin, and desktop app ship
  together from one `v*` tag. Every surface refuses or warns on a CLI whose
  snapshot contract does not match (`skills-mcp-visualizer --version` vs the
  plugin's `manifest.json`).
- **The CLI ships with every surface.** Every UI is a consumer of the CLI
  snapshot, so every package either bundles the CLI or depends on it.
- **Verifiable artifacts.** Every downloadable file has a `.sha256`; release
  artifacts get GitHub build-provenance attestations
  (`actions/attest-build-provenance`) so users can run
  `gh attestation verify`.
- **No surprise privileges.** No installer uses `sudo`, edits shell rc files,
  or touches files it did not create. Package-manager installs follow that
  manager's conventions instead.
- **Prefer the platform's own channel** (Omarchy plugin manager, AUR,
  Homebrew, winget) over our script once the channel exists; `install.sh`
  stays as the fallback.

## Matrix

| Surface | Linux (Omarchy / Arch) | Linux (other) | macOS | Windows |
| --- | --- | --- | --- | --- |
| CLI `skills-mcp-visualizer` | ✅ Release tarball + `install.sh`; ⏳ AUR `-bin` | ✅ Release tarball + `install.sh`; ⏳ `cargo install` / `cargo binstall` | ⏳ Homebrew tap; `--from-source` today | ⏳ winget / Scoop zip |
| TUI `skills-mcp-visualizer-tui` | ✅ Same tarball as the CLI | ✅ Same tarball | ⏳ Same Homebrew formula | ⏳ Same zip |
| Omarchy plugin | ✅ Release tarball + `install.sh`; ⏳ `omarchy plugin add <mirror-repo>`; 🔜 Omarchy plugin marketplace | n/a | n/a | n/a |
| Desktop app (GPUI, M5) | ⏳ AUR + AppImage/tarball with `.desktop` file | ⏳ AppImage / Flatpak | ⏳ Signed, notarized `.dmg` via Homebrew cask | ⏳ Signed `.msi` via winget |
| macOS SwiftUI app | n/a | n/a | Parked (M4); `script/package_release.sh` builds a local bundle | n/a |
| Raycast extension | n/a | n/a | Parked (M4, #14); Raycast Store | n/a |

✅ available · ⏳ planned · 🔜 waiting on an external channel

## Per surface

### CLI and TUI

Today: pushing a `v*` tag runs `.github/workflows/release.yml`, which builds
`x86_64` and `aarch64` Linux tarballs (both binaries plus `.sha256`) and
attaches them to a GitHub Release. `install.sh` downloads, verifies, and
installs to `~/.local/bin` (see [install.md](install.md)).

Planned, in order:

1. **Publish the first tagged release** (blocked on CI billing; see M2).
2. **Build-provenance attestations** for every artifact.
3. **AUR `skills-mcp-visualizer-bin`**, generated from the release by a CI job
   that updates the PKGBUILD version and checksums (Omarchy is Arch-based, so
   this is the most natural Linux channel).
4. **crates.io + `cargo binstall` metadata**, so `cargo binstall
   skills-mcp-visualizer-cli` fetches the release tarball instead of building.
5. **macOS**: add `x86_64-apple-darwin` / `aarch64-apple-darwin` to the
   release matrix and a Homebrew tap formula (`brew install
   miguelcorderocollar/tap/skills-mcp-visualizer`).
6. **Windows**: add `x86_64-pc-windows-msvc` zip and a winget manifest
   (Scoop bucket optional). Needs the registry's Windows client paths first.

### Omarchy plugin

Today: release tarball, installed by `install.sh` together with the CLI, then
`omarchy plugin validate`, `rescanPlugins`, and `enable`.

Planned:

1. **`omarchy plugin add <git-url>`**. Omarchy's plugin manager clones a git
   repository and expects `manifest.json` at its root, so the plugin needs a
   dedicated mirror repository (for example
   `miguelcorderocollar/omarchy-skills-mcp-visualizer`). A release job pushes
   `apps/omarchy/` to that repository and tags it with the same version;
   `omarchy plugin update` then follows releases. The monorepo stays the
   source of truth; the mirror is never edited by hand.
2. **CLI bootstrap from the plugin.** A plugin installed through the plugin
   manager does not bring the CLI. The panel already shows an actionable
   "CLI not found" state; add a button that runs the same verified download as
   `install.sh` (with progress, checksum check, and a visible error), and
   document `cliPath`.
3. **Omarchy plugin marketplace**: submit the mirror repository once a
   marketplace exists. The website keeps a placeholder for it.

### Desktop app (GPUI)

Not distributed yet (M5 spike). Plan once it reaches parity (#68):

- Linux: tarball with `.desktop` file and icon in the release; AppImage;
  AUR package. Flatpak only if the sandbox can be granted read access to the
  client config folders without breaking the read-only promise.
- macOS: universal `.app`, signed with a Developer ID and notarized, shipped as
  `.dmg` and a Homebrew cask. Bundles the CLI in `Contents/Helpers`.
- Windows: `.msi` (cargo-wix or WiX), Authenticode-signed, on winget.
- Size budget: ~22 MB stripped today; track it in the release notes.

### Website

`site/` is a static page (no build step) for GitHub Pages. Deploy with a
Pages workflow that uploads `site/` on pushes to `main` that touch it, once
Pages is enabled for the repository.

## Release checklist

1. Bump versions: workspace `Cargo.toml`, `apps/omarchy/manifest.json`,
   `apps/desktop/Cargo.toml`.
2. `sh tools/check_cli.sh`, `sh tools/check_omarchy_api.sh`, `cargo test
   --workspace`, desktop `cargo test`.
3. Tag `vX.Y.Z` and push; the release workflow builds, checksums, attests,
   and publishes.
4. Channel jobs: AUR, plugin mirror, Homebrew, winget (as they land).
5. Smoke test `install.sh --version X.Y.Z` on a clean user, and
   `omarchy plugin add` from the mirror.
