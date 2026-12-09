# Agent logos in the terminal UI

Research note, 2026-12-09. Prototype: `research/tui-logos-proto/` (standalone
crate, not part of the workspace).

## Verdict

Real logos in the TUI are possible. The TUI already shows them in Kitty and
Ghostty. The missing piece is **Sixel**, which covers foot, Omarchy 4's
default terminal, plus WezTerm, Konsole, iTerm2 and Windows Terminal. Adding
Sixel to the existing `logos.rs` takes about 150 lines, adds about 90 KB to
the binary (`icy_sixel`), and needs no changes to `ui.rs`. Alacritty has no
image protocol at all, so it gets a text fallback: a brand-coloured Nerd Font
glyph where one exists, otherwise today's badge.

## What the TUI does today

`crates/skills-mcp-tui/src/logos.rs` already embeds the SVGs, rasterises them
with resvg, and uploads them through the Kitty graphics protocol as virtual
placements. The UI draws `U+10EEEE` placeholder cells, so logos scroll and diff
like text. The query only runs when `TERM`, `TERM_PROGRAM` or the environment
names Kitty or Ghostty. Every other terminal gets two-letter badges.

The gap is that Omarchy 4 changed its default terminal:
`/usr/share/omarchy/default/xdg-terminal-exec/hyprland-xdg-terminals.list`
now lists `foot.desktop`, and `foot` is in `omarchy-base.packages`. As a
result, the stock Omarchy setup shows badges today.

## Per-terminal behaviour (tested here)

The prototype ran in a headless sway sandbox at 11 pt with JetBrains Mono
Nerd Font.

| Terminal (version here) | Protocol detected | Logos | Screenshot |
| --- | --- | --- | --- |
| foot 1.28 (Omarchy default) | Sixel (DA1 reports `4`) | Crisp at 2×1 cells; clean after scrolling and resizing | [foot-sixel.png](tui-logos/foot-sixel.png) |
| Ghostty 1.4 | Kitty | Crisp; the current TUI path already works | [ghostty-kitty.png](tui-logos/ghostty-kitty.png) |
| Alacritty 0.17 | none | Halfblocks reduce a 2×1 logo to 2×2 coloured pixels (unreadable) | [alacritty-halfblocks.png](tui-logos/alacritty-halfblocks.png) |
| Kitty (not installed) | Kitty | Same path as Ghostty (current TUI) | n/a |
| WezTerm (not installed) | Sixel and iTerm2; its Kitty support lacks Unicode placeholders (per its docs, untested here) | Sixel path | n/a |
| tmux / screen | n/a | Text fallback (no reliable passthrough) | n/a |

In the screenshots, column 1 is the logo through the protocol at 2×1 cells
(the row size the TUI uses). Columns 2–4 are the text-only candidates:
quadrant blocks, the Nerd Font glyph, and the badge. The lower box draws the
same logos at 6×3 cells.

![foot, Sixel, after scrolling three rows](tui-logos/foot-sixel.png)

## How OpenCode / OpenTUI does it

Loadglass does not use OpenTUI. The TUI is ratatui (see "Framework decision"
in `crates/skills-mcp-tui/README.md`). OpenTUI, which OpenCode uses, queries
Kitty and Sixel support (its capability struct has `kittyGraphics` and
`sixel`), but the `opencode` 2.0 binary does not send image data. It draws
pixels with `drawSuperSampleBuffer`, which renders 2×2 pixels per cell as
quadrant blocks. That is the "quadrants" column in the prototype. At logo-row
size (2×1 cells, so 4×2 pixels) it is unrecognisable in every terminal. At
6×3 cells, colourful marks like the Gemini star are recognisable, but
monochrome marks are not. It does not solve the problem; a graphics
protocol does.

## Fallback without graphics

![text fallback](tui-logos/text-fallback.png)

Halfblocks and quadrants are not worth it at list-row size. Instead:

1. **Nerd Font glyph in the brand colour** where Nerd Fonts 3.4 has the mark:
   `cod-claude` U+EC82 (Claude), `cod-openai` U+EC81 (Codex), `cod-copilot`
   U+EC1E (Copilot), `dev-vscode` U+E8DA (VS Code), `dev-jetbrains` U+E808
   (Junie). These are sharp in every terminal, including Alacritty. Omarchy
   configures JetBrains Mono Nerd Font in Alacritty, foot and Ghostty.
2. **Coloured badge** (today's two-letter chip) for everything else, and
   whenever glyphs are off.

A terminal cannot report which font it uses. Glyphs therefore default to on
only under Omarchy (`OMARCHY_PATH` set or the Omarchy theme file present),
with a setting to change that. Outside Omarchy the default stays the badge,
so nobody sees tofu.

**Forcing text:** add `LOADGLASS_TUI_LOGOS=auto|kitty|sixel|glyphs|badges`.
Keep `SMV_TUI_IMAGES=0/1` as an alias (`0` = `badges`, `1` = `auto` with
the query forced). `NO_COLOR` and tests keep producing badges, so the
snapshots don't change.

## Crate choice and size

Measured with a stripped release binary of a minimal ratatui 0.29 + resvg
0.45 program (1.64 MB):

| Option | Size added | Crates added | Notes |
| --- | --- | --- | --- |
| `icy_sixel` 0.1 directly | **+92 KB** | 1 | Pure-Rust Sixel encoder. Recommended |
| `ratatui-image` 8.x (last line for ratatui 0.29) | +444 KB | +25 (`image`, `rand`, `rustix`, `icy_sixel`, …) | Detection + Kitty/Sixel/iTerm2/halfblocks. Its Kitty path also uses placeholders, but it duplicates what `logos.rs` already does and writes escape sequences into cell symbols, which breaks `TestBackend` snapshots unless images are off |

ratatui-image was worth testing: the prototype's `auto` mode uses it, and its
detection chose correctly in all three terminals. For this codebase the
hand-rolled module is smaller and already handles the hard part (Kitty
placeholders, chip background, image ids). Only the Sixel encoder is missing.

**SVG at startup vs shipped PNGs:** keep rendering SVGs at startup. resvg is
already a dependency of the TUI, and SVGs are 1–10 KB each. Logos must match
the cell's pixel size (9×20 in foot here, 7×16 in Ghostty), which differs per
font and zoom, so pre-rendered PNGs would still need resampling and would add
an image decoder.

## Performance and redraw

- Query: 0–5 ms. The existing DA1 round trip can also detect Sixel (look for
  parameter `4` in the `ESC[?…c` reply), so no second query is needed.
- Encode: 5 Sixel logos in 0.8 ms; 10 logos at two sizes through
  ratatui-image in 1–2.6 ms. Encode once per cell size, and again only when a
  resize changes the cell's pixel size (font zoom).
- Scrolling: the prototype scrolls a 15-row list through a 10-row viewport.
  No smearing appeared with Kitty (Ghostty) or Sixel (foot). Kitty logos are
  text cells, so ratatui's diff handles them. With Sixel, a row whose logo
  changes rewrites the Sixel data, and foot erases image pixels under any
  text written over them.
- Resize: shrinking and regrowing the window in foot redrew cleanly, because
  ratatui clears and repaints on resize.
- Risk to watch: a Sixel image must never be written in the bottom-right
  cell, or the terminal scrolls. Logos sit at the left of rows, so this does
  not apply.

## Integration plan (after the current TUI UI work merges)

1. `logos.rs`: add `enum Graphics { Kitty, Sixel }`. Run the query for any
   terminal outside tmux/screen, not only Kitty/Ghostty. Kitty wins if it
   answers `OK`; otherwise use Sixel if DA1 contains `4`. Add a
   `da1_has_sixel` test next to `query_reply_parsing`.
2. Sixel: per logo, `rasterize()` (already composites onto the chip
   background) → RGB → `icy_sixel::sixel_string`, cached per cell size.
3. Keep `Logos::span()` unchanged. Add `Logos::post_pass(&mut Buffer)`, called
   in the draw closure after `ui::draw`. In Sixel mode it finds each
   `U+10EEEE` cell, reads the image id from its foreground colour, replaces
   the symbol with that logo's Sixel string, and marks the second cell
   `skip`. `ui.rs` does not change; the prototype's `LOGOS=icy` mode is this
   code path, shown in `foot-sixel.png`.
4. Text fallback: a `glyph()` table next to `logo_file()`, used where the
   badge is drawn today, behind the Omarchy check and the new env setting.
5. README "Client logos" section: document Sixel, glyphs, and
   `LOADGLASS_TUI_LOGOS`. Snapshots stay on badges.
6. Verify in headless sway with foot, Ghostty and Alacritty, as in this note.

## Running the prototype

```sh
cargo build --release -j 2 --manifest-path research/tui-logos-proto/Cargo.toml
research/tui-logos-proto/target/release/tui-logos-proto            # auto
LOGOS=icy  research/tui-logos-proto/target/release/tui-logos-proto  # proposed Sixel path
LOGOS=text research/tui-logos-proto/target/release/tui-logos-proto  # fallback
```

`LOGOS` also accepts `kitty`, `sixel` and `halfblocks`. `SCROLL_STEPS=n`
scrolls by itself and `EXIT_AFTER_MS=n` quits by itself. Keys: `j`/`k`, `q`.
