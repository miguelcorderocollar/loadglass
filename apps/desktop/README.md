# Skills & MCP desktop app (GPUI spike)

A native desktop window for the Skills & MCP inventory, built with
[GPUI](https://www.gpui.rs/) (Zed's Rust UI framework). It links
`inventory-core` in-process and shows the same read-only inventory as the
Omarchy plugin, with the same layout and wording. Milestone M5, steps 1–2
(issue #68).

This crate is its **own Cargo workspace** (`[workspace]` in `Cargo.toml`). It is
not a member of the root workspace, so `cargo test --workspace` at the
repository root never compiles GPUI.

## Build and run

Linux needs the Wayland, xkbcommon, and Vulkan development libraries (plus
`libxcb` for the X11 backend).

```sh
cd apps/desktop
cargo build --release -j 4
./target/release/skills-mcp-desktop
```

Options:

| Flag / variable | Effect |
| --- | --- |
| `--kind skill\|mcp\|plugin\|catalog\|issue` | Kind tab to open on (default `skill`) |
| `--owner yours\|plugins\|builtin\|distro\|other\|inactive\|all` | Owner tab to open on (default `yours`) |
| `--timing` or `SKILLS_MCP_DESKTOP_TIMING=1` | Print startup, scan, and first-frame timings to stderr |
| `SKILLS_MCP_FONT=<family>` | Override the font (default: first installed of JetBrainsMono Nerd Font, JetBrains Mono, SF Mono, Menlo, Cascadia Mono, Consolas, DejaVu Sans Mono) |
| `SKILLS_MCP_DESKTOP_SLOW_SCAN_MS=<ms>` | Dev aid: sleep this long per scanned source, to check the progress UI |

Keys: `j`/`k` or `↑`/`↓` move, `←`/`→` (or `h`/`l`, `Tab`) switch kind, `o`
cycles the owner group, `/` searches (type to filter, `Enter` done, `Esc`
clears), `x` clears the client filter, `r` rescans, `Esc` clears filters, then
closes, and `Ctrl+Q` quits. Everything can also be clicked.

`cargo test` runs the model's unit tests.

## Architecture

```text
src/main.rs   arguments, window (title "Skills & MCP", app id skills-mcp-desktop), asset source
src/scan.rs   inventory_core::scan on a background thread (include_system, 30 s timeout,
              cancellation on window close); progress written to a shared Mutex
src/model.rs  pure snapshot → records: ownership buckets, labels, sentences, filters,
              counts, sections, duplicate labels (mirrors apps/omarchy/InventoryModel.qml)
src/app.rs    the GPUI view: header + search, kind/owner tabs with counts, client chips,
              virtualized list grouped by owner, inspector, footer, empty/loading/error states
src/theme.rs  Omarchy palette from ~/.local/state/omarchy/current/theme/colors.toml, else dark default
src/logos.rs  the plugin's client SVGs (apps/omarchy/assets/clients), embedded with include_bytes!
```

- **Scanning** mirrors `skills-mcp scan --include-system`: `ScanOptions::new`
  with `include_system = true` and the CLI's 30 s default timeout. The UI polls
  the shared progress every 80 ms. That poll also drives the braille spinner, the
  "Source n/N · ~/path" step text, and a progress bar. While a rescan runs, the
  previous results stay on screen. A partial scan (diagnostics present) says
  so in the footer. A failed scan shows an actionable message with `r` to retry.
- **Redaction**: the app only displays values from the snapshot that
  `inventory-core` already redacts (environment and header *keys*, never values;
  `hasSecretRisk` as a warning). Paths under home are shown with `~`. No
  network access, no process execution, no writes.
- **Read-only**: there are no manage actions. They are meant to come later
  through the CLI's dry-run-first `manage` path (ADR-018).

## Spike findings (2026-12-07)

Host: Omarchy (Arch), Hyprland on Wayland, AMD GPU with Vulkan, 12 threads,
rustc 1.100.1. Builds used `-j 4`.

**GPUI source: crates.io `gpui = "0.2.2"`.** It is the newest crates.io release
and builds on stable Rust without a git dependency, so the build is reproducible
from the lockfile. A pinned zed-industries/zed git revision was not needed.
0.2.2 lags Zed `main`, so the upgrade path is tracked as a follow-up below.

**Lockfile pin (important):** with the newest dependency versions, the build
fails in `xattr 0.2.3` (pulled in by `gpui_http_client` → `zed-async-tar`).
`libc 0.2.190+` no longer has `ENOATTR` on Linux. `Cargo.lock` therefore pins
`libc 0.2.189`, together with the older releases that allow it: `mio 1.2.4`,
`uuid 1.18.1`, and `getrandom 0.4.0`. Keep `Cargo.lock` committed, and
do not `cargo update` blindly.

| Measure | Result |
| --- | --- |
| Clean debug build (full app, `-j 4`) | 2 min 21 s; debug binary 541 MB; target dir 3.2 GB |
| Clean release build (`-j 4`) | 6 min 06 s |
| Incremental rebuild after an app edit | 2–5 s (debug and release) |
| Release binary size | 29.8 MB, 22.1 MB stripped (the CLI is 2.2 MB) |
| Dynamic libs (Linux) | libxcb, libxkbcommon(-x11), libc/libm/libgcc_s; Vulkan and Wayland are loaded at runtime |
| Startup to first frame (release, warm) | 87–110 ms (first launch after a build: 0.84–1.04 s, cold cache) |
| Scan, in-process (release) | 220–330 ms for 330 records (debug: ~400–550 ms) |
| Process start to populated window (release, warm) | ~345–450 ms |
| First populated frame (layout and paint) | 16–83 ms; the 157-row "All skills" list took 418 ms before virtualization |
| Idle CPU after load | ~0 (2 ticks in 3 s) |

**Rendering on Wayland (Hyprland):** native Wayland window (not XWayland),
Vulkan via Blade, crisp HiDPI text at 1.6× scaling. Tiles like a normal app.
Screenshots of every view match the Omarchy plugin closely (kind and owner tabs
with counts, client chips with logos, owner sections, inspector with the state
pill, Ownership fields, the TO DISABLE card, Read by, Context, Location/Points
to, Connection with the secret warning). GPUI 0.2.2 problems found and worked
around:

1. `TitlebarOptions::title` is ignored on Wayland, so the window had no title.
   Fixed with `window.set_window_title` after open.
2. `img(Image::from_bytes(ImageFormat::Svg, ..))` skips the RGBA→BGRA swap (the
   orange Claude logo came out blue) and rasterizes at 1×. Logos are served
   through an `AssetSource` as `Resource::Embedded` instead, which is correct
   and sharp. The `svg()` element draws a one-color mask, so it is not usable
   for brand logos.
3. `truncate()` (nowrap + ellipsis) caches the text measured before the width
   is known, so long subtitles were clipped without "…". `line_clamp(1)` plus
   `text_ellipsis()` re-measures per width and works.
4. A non-virtualized list of ~150 two-line rows is slow: seconds per frame in a
   debug build (the main thread stays pegged), and 418 ms in release. The list
   uses GPUI's virtualized `list()`/`ListState` (variable heights, owner
   section headers carried inside the row).
5. No text input widget ships in GPUI. Search is a key-capture field (append,
   backspace, Esc) with no caret movement, selection, paste, or IME yet.

**Not verified here:** keyboard navigation was implemented, but no keystrokes
were injected during the spike; it was checked by launching on specific tabs
(`--kind`/`--owner`). Mouse and key handling should get a manual pass.

**macOS and Windows (untested here):**

- macOS: GPUI's most mature backend (Metal). Needs an `.app` bundle,
  `Info.plist`, an icon, signing and notarization, and a check of the
  font fallback (`SF Mono`/`Menlo` are in the candidate list) and the
  `~/Library/...` client paths that inventory-core reports.
- Windows: GPUI's newest backend (DirectX 11). `gpui 0.2.2` enables
  `windows-manifest` by default. Needs a build on a Windows runner (MSVC),
  checks of font fallback (`Cascadia Mono`/`Consolas`), path display (`~`
  shortening assumes `/`), and an installer (MSIX or WiX).
- Both: the theme should follow the OS light/dark setting (the Omarchy palette
  only applies on Linux). The libc pin above is Linux-only in effect, but the
  lockfile applies to every platform.

## Proposed follow-up issues

1. **[CROSS-SURFACE] M5 spike on macOS and Windows**: CI matrix (Linux,
   macOS, Windows) building `apps/desktop` in release, with size and
   startup recorded per OS.
2. **[CROSS-SURFACE] Desktop packaging**: `.app` plus notarization, Windows
   installer, Linux desktop entry and PKGBUILD/AppImage, release artifacts.
3. **[CROSS-SURFACE] Desktop parity with the plugin**: plugin contents in the
   inspector, mounts/copies/drift, per-client effective view (`ls --for`),
   copy path, open in editor or terminal, Settings, and "matches elsewhere"
   hints for every filter.
4. **[CROSS-SURFACE] Dry-run-first manage from the desktop app**: delegate to
   the CLI `manage` path, show the plan, progress, and result diff.
5. **[CROSS-SURFACE] A real search field**: implement `EntityInputHandler`
   (caret, selection, paste, IME) or adopt a vetted component.
6. **[CROSS-SURFACE] Theme**: OS light/dark, and live reload when the Omarchy
   theme changes.
7. **[CROSS-SURFACE] GPUI upgrade path**: track a newer crates.io `gpui` (or a
   pinned Zed rev) that fixes the Wayland title and SVG color issues, and drop
   the libc pin.
8. **[CLI] Structured scan progress**: `ProgressEvent` reports the total only
   inside the `message` string ("3/25"). A `total: Option<usize>` field would
   let surfaces show progress without parsing text.
9. **[CROSS-SURFACE] Accessibility**: no accessibility API was found in
   GPUI 0.2.2. Assess screen reader support before replacing any surface.
