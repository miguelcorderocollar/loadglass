//! Client logos as terminal images, like the plugin's logo chips.
//!
//! The SVGs in `apps/omarchy/assets/clients/` are embedded, rasterised once
//! per cell size, and sent to the terminal with the Kitty graphics protocol
//! as *virtual placements*. The screen then shows a logo through ordinary
//! cells holding the Unicode placeholder `U+10EEEE` (with diacritics for the
//! cell's row and column, and the image id in the foreground colour), so
//! ratatui diffs and redraws logos like any other text. Kitty and Ghostty
//! support this; everything else, tests, and `NO_COLOR` get the two-letter
//! badges instead.

use base64::Engine;
use ratatui::style::{Color, Style};
use ratatui::text::Span;
use std::io::{self, Read, Write};
use std::time::Duration;

/// Cells a logo takes: two columns, one row (about square).
pub const LOGO_COLS: u16 = 2;

/// `(file stem, SVG)` for every bundled logo.
const ASSETS: &[(&str, &[u8])] = &[
    (
        "antigravity",
        include_bytes!("../../../apps/omarchy/assets/clients/antigravity.svg"),
    ),
    (
        "claude",
        include_bytes!("../../../apps/omarchy/assets/clients/claude.svg"),
    ),
    (
        "cline",
        include_bytes!("../../../apps/omarchy/assets/clients/cline.svg"),
    ),
    (
        "codex",
        include_bytes!("../../../apps/omarchy/assets/clients/codex.svg"),
    ),
    (
        "copilot",
        include_bytes!("../../../apps/omarchy/assets/clients/copilot.svg"),
    ),
    (
        "cursor",
        include_bytes!("../../../apps/omarchy/assets/clients/cursor.svg"),
    ),
    (
        "factory",
        include_bytes!("../../../apps/omarchy/assets/clients/factory.svg"),
    ),
    (
        "gemini",
        include_bytes!("../../../apps/omarchy/assets/clients/gemini.svg"),
    ),
    (
        "grok",
        include_bytes!("../../../apps/omarchy/assets/clients/grok.svg"),
    ),
    (
        "junie",
        include_bytes!("../../../apps/omarchy/assets/clients/junie.svg"),
    ),
    (
        "kilo-code",
        include_bytes!("../../../apps/omarchy/assets/clients/kilo-code.svg"),
    ),
    (
        "kiro",
        include_bytes!("../../../apps/omarchy/assets/clients/kiro.svg"),
    ),
    (
        "microsoft-copilot",
        include_bytes!("../../../apps/omarchy/assets/clients/microsoft-copilot.svg"),
    ),
    (
        "opencode",
        include_bytes!("../../../apps/omarchy/assets/clients/opencode.svg"),
    ),
    (
        "pi",
        include_bytes!("../../../apps/omarchy/assets/clients/pi.svg"),
    ),
    (
        "qwen",
        include_bytes!("../../../apps/omarchy/assets/clients/qwen.svg"),
    ),
    (
        "vscode",
        include_bytes!("../../../apps/omarchy/assets/clients/vscode.svg"),
    ),
    (
        "windsurf",
        include_bytes!("../../../apps/omarchy/assets/clients/windsurf.svg"),
    ),
    (
        "xai",
        include_bytes!("../../../apps/omarchy/assets/clients/xai.svg"),
    ),
    (
        "zed",
        include_bytes!("../../../apps/omarchy/assets/clients/zed.svg"),
    ),
];

/// The logo file for a client id, mirroring `clientIcon` /
/// `normalizedClient` in `apps/omarchy/InventoryList.qml`.
pub fn logo_file(client: &str) -> Option<&'static str> {
    let value = client.trim().to_ascii_lowercase();
    let exact = match value.as_str() {
        "copilot" | "github-copilot" => Some("copilot"),
        "cowork" => Some("microsoft-copilot"),
        "claude" | "claude-code" | "claude-desktop" => Some("claude"),
        "codex" => Some("codex"),
        "cursor" => Some("cursor"),
        "opencode" => Some("opencode"),
        "vscode" => Some("vscode"),
        "gemini-cli" | "gemini" => Some("gemini"),
        "pi" => Some("pi"),
        "windsurf" => Some("windsurf"),
        // Grok Bot shows the Grok mark, the Grok Build CLI the xAI mark.
        "grok-bot" | "grok" => Some("grok"),
        "grok-build" | "xai" => Some("xai"),
        "kiro-cli" | "kiro" => Some("kiro"),
        "zed" => Some("zed"),
        "cline-cli" | "cline" => Some("cline"),
        "factory-droid" | "factory" => Some("factory"),
        "qwen-code" | "qwen" => Some("qwen"),
        "junie" => Some("junie"),
        "kilo-code" => Some("kilo-code"),
        "antigravity" => Some("antigravity"),
        _ => None,
    };
    if exact.is_some() {
        return exact;
    }
    if value.contains("cowork") {
        Some("microsoft-copilot")
    } else if value.contains("copilot") {
        Some("copilot")
    } else if value.contains("claude") {
        Some("claude")
    } else if value.contains("codex") {
        Some("codex")
    } else if value.contains("cursor") {
        Some("cursor")
    } else if value.contains("opencode") || value == "open code" {
        Some("opencode")
    } else if value.contains("vscode") || value.contains("visual studio code") {
        Some("vscode")
    } else {
        None
    }
}

/// Kitty image id of a logo: a fixed, unlikely prefix plus its index, so
/// it fits a 24-bit foreground colour and never collides with ids other
/// programs pick (they usually count from 1).
fn image_id(index: usize) -> u32 {
    0x53_4D_00 | (index as u32 + 1)
}

/// Row/column diacritics from the Kitty spec (`rowcolumn-diacritics.txt`);
/// a logo needs only the first two.
const DIACRITICS: [char; 2] = ['\u{0305}', '\u{030D}'];
const PLACEHOLDER: char = '\u{10EEEE}';

/// Text of a logo's cells: one placeholder per column, each naming row 0
/// and its column.
pub fn placeholder_text() -> String {
    (0..LOGO_COLS as usize)
        .map(|col| format!("{PLACEHOLDER}{}{}", DIACRITICS[0], DIACRITICS[col]))
        .collect()
}

/// Bundled logos ready to show, or `None` when the terminal cannot show
/// images (the default, and always in tests).
#[derive(Debug, Clone)]
pub struct Logos {
    /// Pixel size of one terminal cell.
    cell: (u32, u32),
    /// Chip colour behind each logo (the theme background).
    chip: Color,
}

impl Logos {
    pub fn new(cell: (u32, u32), chip: Color) -> Self {
        Self { cell, chip }
    }

    /// Placeholder cells for a client's logo, or `None` when it has no
    /// bundled logo.
    pub fn span(&self, client: &str) -> Option<Span<'static>> {
        let file = logo_file(client)?;
        let index = ASSETS.iter().position(|(stem, _)| *stem == file)?;
        let id = image_id(index);
        let color = Color::Rgb((id >> 16) as u8, (id >> 8) as u8, id as u8);
        Some(Span::styled(placeholder_text(), Style::default().fg(color)))
    }

    /// Kitty commands that (re)transmit every logo as a virtual placement
    /// of `LOGO_COLS`×1 cells. Responses are suppressed (`q=2`) so nothing
    /// reaches the key reader.
    pub fn upload(&self, out: &mut impl Write) -> io::Result<()> {
        let (cw, ch) = self.cell;
        let width = cw * u32::from(LOGO_COLS);
        let height = ch;
        for (index, (_, svg)) in ASSETS.iter().enumerate() {
            let Some(rgba) = rasterize(svg, width, height, self.chip) else {
                continue;
            };
            let id = image_id(index);
            let data = base64::engine::general_purpose::STANDARD.encode(rgba);
            let chunks = data.as_bytes().chunks(4096).collect::<Vec<_>>();
            for (n, chunk) in chunks.iter().enumerate() {
                let more = u8::from(n + 1 < chunks.len());
                let chunk = std::str::from_utf8(chunk).unwrap_or_default();
                if n == 0 {
                    write!(
                        out,
                        "\x1b_Ga=T,U=1,q=2,f=32,s={width},v={height},i={id},c={LOGO_COLS},r=1,m={more};{chunk}\x1b\\"
                    )?;
                } else {
                    write!(out, "\x1b_Gq=2,m={more};{chunk}\x1b\\")?;
                }
            }
        }
        out.flush()
    }

    /// Frees every logo image (on exit).
    pub fn delete(out: &mut impl Write) -> io::Result<()> {
        for index in 0..ASSETS.len() {
            write!(out, "\x1b_Ga=d,d=I,q=2,i={}\x1b\\", image_id(index))?;
        }
        out.flush()
    }

    pub fn cell(&self) -> (u32, u32) {
        self.cell
    }
}

/// Renders an SVG into a `width`×`height` RGBA image: a round chip in
/// `chip` colour with the logo centred in it, like the plugin's logo marks.
pub fn rasterize(svg: &[u8], width: u32, height: u32, chip: Color) -> Option<Vec<u8>> {
    use resvg::tiny_skia::{FillRule, Paint, PathBuilder, Pixmap, Transform};
    use resvg::usvg;
    let tree = usvg::Tree::from_data(svg, &usvg::Options::default()).ok()?;
    let mut pixmap = Pixmap::new(width.max(1), height.max(1))?;
    let diameter = height as f32 * 0.94;
    let (cx, cy) = (width as f32 / 2.0, height as f32 / 2.0);
    if let Color::Rgb(r, g, b) = chip {
        let mut paint = Paint::default();
        paint.set_color_rgba8(r, g, b, 255);
        paint.anti_alias = true;
        if let Some(circle) = PathBuilder::from_circle(cx, cy, diameter / 2.0) {
            pixmap.fill_path(
                &circle,
                &paint,
                FillRule::Winding,
                Transform::identity(),
                None,
            );
        }
    }
    let size = tree.size();
    let target = diameter * 0.8;
    let scale = target / size.width().max(size.height());
    let transform = Transform::from_translate(
        cx - size.width() * scale / 2.0,
        cy - size.height() * scale / 2.0,
    )
    .pre_scale(scale, scale);
    resvg::render(&tree, transform, &mut pixmap.as_mut());
    // Kitty wants straight (not premultiplied) alpha.
    Some(
        pixmap
            .pixels()
            .iter()
            .flat_map(|pixel| {
                let c = pixel.demultiply();
                [c.red(), c.green(), c.blue(), c.alpha()]
            })
            .collect(),
    )
}

/// How to decide whether to show logos: `SMV_TUI_IMAGES=0` turns them off,
/// `=1` forces them on; otherwise the terminal is asked.
pub fn wanted() -> Option<bool> {
    match std::env::var("SMV_TUI_IMAGES").ok()?.trim() {
        "0" | "off" | "false" | "no" => Some(false),
        "1" | "on" | "true" | "yes" => Some(true),
        _ => None,
    }
}

/// Terminals worth asking: Kitty and Ghostty draw Unicode placeholders.
/// tmux and screen do not pass the protocol through.
pub fn candidate_terminal() -> bool {
    let var = |key: &str| std::env::var(key).unwrap_or_default().to_ascii_lowercase();
    if std::env::var_os("TMUX").is_some() || var("TERM").starts_with("screen") {
        return false;
    }
    var("TERM").contains("kitty")
        || var("TERM").contains("ghostty")
        || var("TERM_PROGRAM") == "ghostty"
        || std::env::var_os("KITTY_WINDOW_ID").is_some()
        || std::env::var_os("GHOSTTY_RESOURCES_DIR").is_some()
}

/// Asks the terminal (in raw mode) whether it speaks the Kitty graphics
/// protocol: a query image followed by a device-attributes request, which
/// every terminal answers. An `OK` for the query before that answer means
/// yes. Gives up after `timeout`.
pub fn query_support(timeout: Duration) -> bool {
    let Ok(mut tty) = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open("/dev/tty")
    else {
        return false;
    };
    if tty
        .write_all(b"\x1b_Gi=5459537,s=1,v=1,a=q,t=d,f=24;AAAA\x1b\\\x1b[c")
        .and_then(|()| tty.flush())
        .is_err()
    {
        return false;
    }
    let (sender, receiver) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut seen = Vec::new();
        let mut buf = [0u8; 64];
        // Read until the device-attributes reply (`ESC [ ? … c`) ends.
        while let Ok(n) = tty.read(&mut buf) {
            if n == 0 {
                break;
            }
            seen.extend_from_slice(&buf[..n]);
            if da1_complete(&seen) || seen.len() > 4096 {
                break;
            }
        }
        let _ = sender.send(seen);
    });
    receiver
        .recv_timeout(timeout)
        .is_ok_and(|reply| graphics_ok(&reply))
}

fn da1_complete(seen: &[u8]) -> bool {
    let text = String::from_utf8_lossy(seen);
    text.find("\x1b[?")
        .is_some_and(|start| text[start..].contains('c'))
}

fn graphics_ok(reply: &[u8]) -> bool {
    let text = String::from_utf8_lossy(reply);
    text.contains("_Gi=5459537;OK")
}

/// Pixel size of one cell, from the terminal's reported window size.
pub fn cell_size() -> Option<(u32, u32)> {
    let size = crossterm::terminal::window_size().ok()?;
    if size.width == 0 || size.height == 0 || size.columns == 0 || size.rows == 0 {
        return None;
    }
    Some((
        u32::from(size.width) / u32::from(size.columns),
        u32::from(size.height) / u32::from(size.rows),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clients_map_to_the_plugins_logos() {
        assert_eq!(logo_file("claude"), Some("claude"));
        assert_eq!(logo_file("claude-desktop"), Some("claude"));
        assert_eq!(logo_file("grok-bot"), Some("grok"));
        assert_eq!(logo_file("grok-build"), Some("xai"));
        assert_eq!(logo_file("gemini-cli"), Some("gemini"));
        assert_eq!(logo_file("GitHub Copilot"), Some("copilot"));
        assert_eq!(logo_file("amp"), None);
        for (stem, _) in ASSETS {
            assert!(
                logo_file(stem).is_some() || *stem == "microsoft-copilot",
                "{stem}"
            );
        }
    }

    #[test]
    fn every_bundled_logo_rasterises() {
        for (stem, svg) in ASSETS {
            let rgba = rasterize(svg, 20, 10, Color::Rgb(6, 11, 30)).expect(stem);
            assert_eq!(rgba.len(), 20 * 10 * 4, "{stem}");
            // Something besides the chip was drawn in the middle.
            assert!(rgba.chunks(4).any(|px| px[3] > 0), "{stem} is empty");
        }
    }

    #[test]
    fn placeholders_encode_row_column_and_image_id() {
        let logos = Logos::new((10, 20), Color::Rgb(0, 0, 0));
        let span = logos.span("codex").expect("codex logo");
        let chars = span.content.chars().collect::<Vec<_>>();
        assert_eq!(
            chars,
            [
                '\u{10EEEE}',
                '\u{0305}',
                '\u{0305}',
                '\u{10EEEE}',
                '\u{0305}',
                '\u{030D}'
            ]
        );
        let Some(Color::Rgb(r, g, b)) = span.style.fg else {
            panic!("image id in the foreground");
        };
        let id = (u32::from(r) << 16) | (u32::from(g) << 8) | u32::from(b);
        let index = ASSETS
            .iter()
            .position(|(s, _)| *s == "codex")
            .expect("codex");
        assert_eq!(id, image_id(index));
        assert!(logos.span("amp").is_none());
        let mut out = Vec::new();
        logos.upload(&mut out).expect("upload");
        let text = String::from_utf8(out).expect("ascii");
        assert!(text.contains(&format!("a=T,U=1,q=2,f=32,s=20,v=20,i={id},c=2,r=1")));
    }

    #[test]
    fn query_reply_parsing() {
        assert!(graphics_ok(b"\x1b_Gi=5459537;OK\x1b\\\x1b[?62;22c"));
        assert!(!graphics_ok(b"\x1b[?62;22c"));
        assert!(da1_complete(b"\x1b[?62;22c"));
        assert!(!da1_complete(b"\x1b_Gi=5459537;OK\x1b\\"));
    }
}
