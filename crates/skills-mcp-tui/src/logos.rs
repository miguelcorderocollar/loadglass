//! Client logos as terminal images, like the plugin's logo chips.
//!
//! The SVGs in `apps/omarchy/assets/clients/` are embedded and rasterised
//! at the terminal's cell size. The UI always draws a logo as two cells
//! holding the Kitty Unicode placeholder `U+10EEEE` (with diacritics for the
//! cell's row and column, and the image id in the foreground colour), so
//! ratatui diffs and redraws logos like any other text. Then:
//!
//! - **Kitty** (Kitty, Ghostty): the images are uploaded once as *virtual
//!   placements* and the terminal draws them in the placeholder cells.
//! - **Sixel** (foot, WezTerm, Konsole…): [`LogoBackend`] swaps each logo's
//!   first placeholder cell for Sixel data as it is written and drops the
//!   second, so the diff still sees two one-column cells.
//! - **Glyphs**: no graphics; the Nerd Font mark in the client's colour
//!   where one exists ([`glyph`]), else the badge.
//! - **Badges**: two-letter badges (tests, `NO_COLOR`, and the default
//!   outside Omarchy when the terminal shows no images).

use base64::Engine;
use ratatui::backend::{Backend, ClearType, WindowSize};
use ratatui::buffer::Cell;
use ratatui::layout::{Position, Size};
use ratatui::style::{Color, Style};
use ratatui::text::Span;
use std::collections::HashMap;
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

/// The Nerd Font mark of a client (Nerd Fonts 3.4), for terminals without
/// graphics. Only marks that exist in the font; everything else keeps the
/// badge.
pub fn glyph(client: &str) -> Option<char> {
    match logo_file(client)? {
        "claude" => Some('\u{EC82}'),  // cod-claude
        "codex" => Some('\u{EC81}'),   // cod-openai
        "copilot" => Some('\u{EC1E}'), // cod-copilot
        "vscode" => Some('\u{E8DA}'),  // dev-vscode
        "junie" => Some('\u{E808}'),   // dev-jetbrains
        _ => None,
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

/// How client logos are drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// Kitty graphics protocol with Unicode placeholders.
    Kitty,
    /// Sixel images written in place of the placeholder cells.
    Sixel,
    /// Nerd Font marks in the client's colour, badges for the rest.
    Glyphs,
    /// Two-letter badges only.
    Badges,
}

impl Mode {
    pub fn images(self) -> bool {
        matches!(self, Self::Kitty | Self::Sixel)
    }
}

/// Client logos to show; `None` on the app means badges (the default, and
/// always in tests).
#[derive(Debug, Clone)]
pub struct Logos {
    mode: Mode,
    /// Pixel size of one terminal cell (images only).
    cell: (u32, u32),
    /// Chip colour behind each logo (the theme background).
    chip: Color,
}

impl Logos {
    /// Image logos (`Mode::Kitty` or `Mode::Sixel`) at a cell size.
    pub fn new(mode: Mode, cell: (u32, u32), chip: Color) -> Self {
        Self { mode, cell, chip }
    }

    /// Nerd Font marks, no images.
    pub fn glyphs() -> Self {
        Self::new(Mode::Glyphs, (0, 0), Color::Reset)
    }

    pub fn mode(&self) -> Mode {
        self.mode
    }

    /// Placeholder cells for a client's logo, or `None` when it has no
    /// bundled logo or logos are not images.
    pub fn span(&self, client: &str) -> Option<Span<'static>> {
        if !self.mode.images() {
            return None;
        }
        let file = logo_file(client)?;
        let index = ASSETS.iter().position(|(stem, _)| *stem == file)?;
        let id = image_id(index);
        let color = Color::Rgb((id >> 16) as u8, (id >> 8) as u8, id as u8);
        Some(Span::styled(placeholder_text(), Style::default().fg(color)))
    }

    /// The client's Nerd Font mark in glyph mode.
    pub fn glyph(&self, client: &str) -> Option<char> {
        (self.mode == Mode::Glyphs).then(|| glyph(client)).flatten()
    }

    /// Sends what the terminal needs before the first frame: the Kitty
    /// images, or the Sixel cursor mode. Nothing for text modes.
    pub fn upload(&self, out: &mut impl Write) -> io::Result<()> {
        match self.mode {
            Mode::Kitty => self.upload_kitty(out),
            // Keep the cursor beside a Sixel image instead of below it, so
            // a logo on the last row never scrolls the screen.
            Mode::Sixel => {
                write!(out, "\x1b[?8452h")?;
                out.flush()
            }
            Mode::Glyphs | Mode::Badges => Ok(()),
        }
    }

    /// Sixel encoder for [`LogoBackend`], in Sixel mode.
    pub fn sixels(&self) -> Option<Sixels> {
        (self.mode == Mode::Sixel).then(|| Sixels {
            cell: self.cell,
            chip: self.chip,
            cache: HashMap::new(),
        })
    }

    /// Kitty commands that (re)transmit every logo as a virtual placement
    /// of `LOGO_COLS`×1 cells. Responses are suppressed (`q=2`) so nothing
    /// reaches the key reader.
    fn upload_kitty(&self, out: &mut impl Write) -> io::Result<()> {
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

    /// Frees every Kitty logo image and resets the Sixel cursor mode (on
    /// exit). Terminals ignore whichever does not apply.
    pub fn delete(out: &mut impl Write) -> io::Result<()> {
        for index in 0..ASSETS.len() {
            write!(out, "\x1b_Ga=d,d=I,q=2,i={}\x1b\\", image_id(index))?;
        }
        write!(out, "\x1b[?8452l")?;
        out.flush()
    }

    pub fn cell(&self) -> (u32, u32) {
        self.cell
    }
}

/// Sixel data per logo, encoded on first use for each background colour
/// it sits on, so a logo on the selected row gets that row's colour around
/// its chip (Sixel has no partial transparency).
#[derive(Debug, Clone)]
pub struct Sixels {
    cell: (u32, u32),
    chip: Color,
    cache: HashMap<(usize, Color), String>,
}

impl Sixels {
    fn get(&mut self, index: usize, bg: Color) -> Option<&str> {
        let (cw, ch) = self.cell;
        let (_, svg) = ASSETS.get(index)?;
        let bg = match bg {
            Color::Rgb(..) => bg,
            _ => self.chip,
        };
        if !self.cache.contains_key(&(index, bg)) {
            let data = encode_sixel(svg, cw * u32::from(LOGO_COLS), ch, self.chip, bg)?;
            self.cache.insert((index, bg), data);
        }
        self.cache.get(&(index, bg)).map(String::as_str)
    }
}

/// A logo as a Sixel image: the chip composited onto `bg`.
fn encode_sixel(svg: &[u8], width: u32, height: u32, chip: Color, bg: Color) -> Option<String> {
    let rgba = rasterize(svg, width, height, chip)?;
    let Color::Rgb(r, g, b) = bg else {
        return None;
    };
    let rgb = rgba
        .chunks(4)
        .flat_map(|px| {
            let a = u32::from(px[3]);
            [(px[0], r), (px[1], g), (px[2], b)]
                .map(|(c, under)| ((u32::from(c) * a + u32::from(under) * (255 - a)) / 255) as u8)
        })
        .collect::<Vec<_>>();
    icy_sixel::sixel_string(
        &rgb,
        width as i32,
        height as i32,
        icy_sixel::PixelFormat::RGB888,
        icy_sixel::DiffusionMethod::None,
        icy_sixel::MethodForLargest::Auto,
        icy_sixel::MethodForRep::Auto,
        icy_sixel::Quality::HIGH,
    )
    .ok()
}

/// Logo index and column of a placeholder cell the UI drew.
fn placeholder_cell(cell: &Cell) -> Option<(usize, usize)> {
    let mut chars = cell.symbol().chars();
    if chars.next()? != PLACEHOLDER || chars.next()? != DIACRITICS[0] {
        return None;
    }
    let column = chars.next()?;
    let col = DIACRITICS.iter().position(|d| *d == column)?;
    let Color::Rgb(r, g, b) = cell.fg else {
        return None;
    };
    let id = (u32::from(r) << 16) | (u32::from(g) << 8) | u32::from(b);
    let index = id.checked_sub(image_id(0))? as usize;
    (index < ASSETS.len()).then_some((index, col))
}

/// The terminal backend. With Sixel logos on, it writes each logo's first
/// placeholder cell as Sixel data and drops the second (the image covers
/// it); otherwise it passes everything through. Doing this at write time,
/// not in the buffer, keeps ratatui's diff on one-column cells (a Sixel
/// string in a cell would count as hundreds of columns wide).
pub struct LogoBackend<B> {
    inner: B,
    sixels: Option<Sixels>,
}

impl<B> LogoBackend<B> {
    pub fn new(inner: B) -> Self {
        Self {
            inner,
            sixels: None,
        }
    }

    pub fn set_sixels(&mut self, sixels: Option<Sixels>) {
        self.sixels = sixels;
    }
}

impl<B: Write> Write for LogoBackend<B> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.inner.write(buf)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.inner.flush()
    }
}

impl<B: Backend> Backend for LogoBackend<B> {
    fn draw<'a, I>(&mut self, content: I) -> io::Result<()>
    where
        I: Iterator<Item = (u16, u16, &'a Cell)>,
    {
        let Some(sixels) = self.sixels.as_mut() else {
            return self.inner.draw(content);
        };
        let mut cells = Vec::new();
        for (x, y, cell) in content {
            match placeholder_cell(cell) {
                Some((index, 0)) => {
                    let mut cell = cell.clone();
                    if let Some(data) = sixels.get(index, cell.bg) {
                        cell.set_symbol(data);
                    }
                    cells.push((x, y, cell));
                }
                Some(_) => {}
                None => cells.push((x, y, cell.clone())),
            }
        }
        self.inner
            .draw(cells.iter().map(|(x, y, cell)| (*x, *y, cell)))
    }

    fn append_lines(&mut self, n: u16) -> io::Result<()> {
        self.inner.append_lines(n)
    }

    fn hide_cursor(&mut self) -> io::Result<()> {
        self.inner.hide_cursor()
    }

    fn show_cursor(&mut self) -> io::Result<()> {
        self.inner.show_cursor()
    }

    fn get_cursor_position(&mut self) -> io::Result<Position> {
        self.inner.get_cursor_position()
    }

    fn set_cursor_position<P: Into<Position>>(&mut self, position: P) -> io::Result<()> {
        self.inner.set_cursor_position(position)
    }

    fn clear(&mut self) -> io::Result<()> {
        self.inner.clear()
    }

    fn clear_region(&mut self, clear_type: ClearType) -> io::Result<()> {
        self.inner.clear_region(clear_type)
    }

    fn size(&self) -> io::Result<Size> {
        self.inner.size()
    }

    fn window_size(&mut self) -> io::Result<WindowSize> {
        self.inner.window_size()
    }

    fn flush(&mut self) -> io::Result<()> {
        Backend::flush(&mut self.inner)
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

/// The logo setting: `LOADGLASS_TUI_LOGOS=auto|kitty|sixel|glyphs|badges`,
/// else the older `SMV_TUI_IMAGES` (`0` = badges, `1` = auto that asks the
/// terminal even inside tmux or screen), else auto.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Setting {
    Auto { force_query: bool },
    Fixed(Mode),
}

pub fn setting() -> Setting {
    let var = |key| std::env::var(key).ok();
    parse_setting(
        var("LOADGLASS_TUI_LOGOS").as_deref(),
        var("SMV_TUI_IMAGES").as_deref(),
    )
}

fn parse_setting(logos: Option<&str>, images: Option<&str>) -> Setting {
    let logos = logos.map(|value| value.trim().to_ascii_lowercase());
    match logos.as_deref() {
        Some("auto") => return Setting::Auto { force_query: false },
        Some("kitty") => return Setting::Fixed(Mode::Kitty),
        Some("sixel") => return Setting::Fixed(Mode::Sixel),
        Some("glyphs" | "glyph") => return Setting::Fixed(Mode::Glyphs),
        Some("badges" | "badge" | "off" | "none") => return Setting::Fixed(Mode::Badges),
        _ => {}
    }
    match images.map(str::trim) {
        Some("0" | "off" | "false" | "no") => Setting::Fixed(Mode::Badges),
        Some("1" | "on" | "true" | "yes") => Setting::Auto { force_query: true },
        _ => Setting::Auto { force_query: false },
    }
}

/// Graphics protocol a terminal reported.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Graphics {
    Kitty,
    Sixel,
}

/// Picks the logo mode. Auto asks the terminal (`query`) unless it runs
/// inside tmux or screen, which do not pass images through; with no
/// graphics it falls back to text.
pub fn choose(
    setting: Setting,
    multiplexed: bool,
    omarchy: bool,
    query: impl FnOnce() -> Option<Graphics>,
) -> Mode {
    match setting {
        Setting::Fixed(mode) => mode,
        Setting::Auto { force_query } => {
            match (force_query || !multiplexed).then(query).flatten() {
                Some(Graphics::Kitty) => Mode::Kitty,
                Some(Graphics::Sixel) => Mode::Sixel,
                None => text_mode(omarchy),
            }
        }
    }
}

/// The text fallback: a terminal cannot report its font, so Nerd Font
/// glyphs are the default only on Omarchy, which configures one in every
/// terminal it ships. Elsewhere badges, so nobody sees missing glyphs.
pub fn text_mode(omarchy: bool) -> Mode {
    if omarchy { Mode::Glyphs } else { Mode::Badges }
}

/// Running on Omarchy: `OMARCHY_PATH` is set or an Omarchy theme exists.
pub fn on_omarchy() -> bool {
    std::env::var_os("OMARCHY_PATH").is_some_and(|value| !value.is_empty())
        || crate::theme::omarchy_theme_path().is_some_and(|path| path.is_file())
}

/// Inside tmux or screen.
pub fn multiplexed() -> bool {
    let term = std::env::var("TERM")
        .unwrap_or_default()
        .to_ascii_lowercase();
    std::env::var_os("TMUX").is_some() || term.starts_with("screen") || term.starts_with("tmux")
}

/// Kitty and Ghostty, which also draw rounded Powerline ends well.
pub fn candidate_terminal() -> bool {
    let var = |key: &str| std::env::var(key).unwrap_or_default().to_ascii_lowercase();
    if multiplexed() {
        return false;
    }
    var("TERM").contains("kitty")
        || var("TERM").contains("ghostty")
        || var("TERM_PROGRAM") == "ghostty"
        || std::env::var_os("KITTY_WINDOW_ID").is_some()
        || std::env::var_os("GHOSTTY_RESOURCES_DIR").is_some()
}

/// Asks the terminal (in raw mode) which graphics it shows: a Kitty query
/// image followed by a device-attributes request (DA1), which every
/// terminal answers. An `OK` for the query means Kitty; otherwise a `4`
/// among the DA1 parameters means Sixel. Gives up after `timeout`.
pub fn query_graphics(timeout: Duration) -> Option<Graphics> {
    let mut tty = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open("/dev/tty")
        .ok()?;
    tty.write_all(b"\x1b_Gi=5459537,s=1,v=1,a=q,t=d,f=24;AAAA\x1b\\\x1b[c")
        .and_then(|()| tty.flush())
        .ok()?;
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
    let reply = receiver.recv_timeout(timeout).ok()?;
    if graphics_ok(&reply) {
        Some(Graphics::Kitty)
    } else if da1_has_sixel(&reply) {
        Some(Graphics::Sixel)
    } else {
        None
    }
}

/// The DA1 reply lists `4` (Sixel graphics) among its parameters.
fn da1_has_sixel(reply: &[u8]) -> bool {
    let text = String::from_utf8_lossy(reply);
    let Some(start) = text.find("\x1b[?") else {
        return false;
    };
    let rest = &text[start + 3..];
    let Some(end) = rest.find('c') else {
        return false;
    };
    rest[..end].split(';').any(|param| param == "4")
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
        let logos = Logos::new(Mode::Kitty, (10, 20), Color::Rgb(0, 0, 0));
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

    #[test]
    fn da1_reports_sixel() {
        // foot
        assert!(da1_has_sixel(b"\x1b[?62;4;22c"));
        assert!(da1_has_sixel(b"\x1b[?65;1;2;4;6;9;15;22c"));
        // Alacritty, Ghostty without the `4`
        assert!(!da1_has_sixel(b"\x1b[?6c"));
        assert!(!da1_has_sixel(b"\x1b[?62;22;42c"));
        assert!(!da1_has_sixel(b"\x1b_Gi=5459537;OK\x1b\\"));
    }

    #[test]
    fn settings_and_mode_choice() {
        let auto = Setting::Auto { force_query: false };
        assert_eq!(parse_setting(None, None), auto);
        assert_eq!(
            parse_setting(Some(" Sixel "), None),
            Setting::Fixed(Mode::Sixel)
        );
        assert_eq!(
            parse_setting(Some("kitty"), Some("0")),
            Setting::Fixed(Mode::Kitty)
        );
        assert_eq!(
            parse_setting(Some("glyphs"), None),
            Setting::Fixed(Mode::Glyphs)
        );
        assert_eq!(
            parse_setting(Some("badges"), None),
            Setting::Fixed(Mode::Badges)
        );
        assert_eq!(
            parse_setting(Some("bogus"), Some("0")),
            Setting::Fixed(Mode::Badges)
        );
        assert_eq!(
            parse_setting(None, Some("1")),
            Setting::Auto { force_query: true }
        );

        let kitty = || Some(Graphics::Kitty);
        let sixel = || Some(Graphics::Sixel);
        let nothing = || None;
        assert_eq!(choose(auto, false, false, kitty), Mode::Kitty);
        assert_eq!(choose(auto, false, false, sixel), Mode::Sixel);
        assert_eq!(choose(auto, false, true, nothing), Mode::Glyphs);
        assert_eq!(choose(auto, false, false, nothing), Mode::Badges);
        // tmux: no query unless forced.
        assert_eq!(choose(auto, true, true, sixel), Mode::Glyphs);
        let forced = Setting::Auto { force_query: true };
        assert_eq!(choose(forced, true, false, sixel), Mode::Sixel);
        let fixed = Setting::Fixed(Mode::Badges);
        assert_eq!(
            choose(fixed, false, true, || panic!("no query")),
            Mode::Badges
        );
    }

    #[test]
    fn glyphs_only_in_glyph_mode() {
        assert_eq!(glyph("claude-code"), Some('\u{EC82}'));
        assert_eq!(glyph("codex"), Some('\u{EC81}'));
        assert_eq!(glyph("github-copilot"), Some('\u{EC1E}'));
        assert_eq!(glyph("gemini-cli"), None);
        let glyphs = Logos::glyphs();
        assert_eq!(glyphs.glyph("claude"), Some('\u{EC82}'));
        assert!(glyphs.span("claude").is_none());
        let kitty = Logos::new(Mode::Kitty, (10, 20), Color::Rgb(0, 0, 0));
        assert!(kitty.glyph("claude").is_none());
        assert!(kitty.sixels().is_none());
    }

    #[test]
    fn sixel_backend_swaps_placeholders_for_images() {
        use ratatui::Terminal;
        use ratatui::backend::TestBackend;
        use ratatui::text::Line;
        use ratatui::widgets::Paragraph;

        let bg = Color::Rgb(6, 11, 30);
        let logos = Logos::new(Mode::Sixel, (9, 20), bg);
        let mut out = Vec::new();
        logos.upload(&mut out).expect("upload");
        assert_eq!(out, b"\x1b[?8452h");
        let line = Line::from(vec![
            logos.span("codex").expect("codex"),
            Span::raw(" codex"),
        ]);
        let draw = |backend: LogoBackend<TestBackend>| {
            let mut terminal = Terminal::new(backend).expect("terminal");
            terminal
                .draw(|frame| {
                    frame.render_widget(
                        Paragraph::new(line.clone()).style(Style::default().bg(bg)),
                        frame.area(),
                    );
                })
                .expect("draw");
            terminal.backend().inner.buffer().clone()
        };
        // Passthrough without Sixel: the placeholders reach the terminal.
        let plain = draw(LogoBackend::new(TestBackend::new(12, 1)));
        assert!(plain[(0, 0)].symbol().starts_with(PLACEHOLDER));
        assert!(plain[(1, 0)].symbol().starts_with(PLACEHOLDER));
        // Sixel: the first cell carries the image, the second is left out,
        // and the text after the logo is still written.
        let mut backend = LogoBackend::new(TestBackend::new(12, 1));
        backend.set_sixels(logos.sixels());
        let buffer = draw(backend);
        let first = buffer[(0, 0)].symbol();
        assert!(first.starts_with("\x1bP"), "{first:?}");
        assert!(first.ends_with("\x1b\\"), "{first:?}");
        assert_eq!(buffer[(1, 0)].symbol(), " ");
        assert_eq!(buffer[(3, 0)].symbol(), "c");
        assert_eq!(buffer[(7, 0)].symbol(), "x");
    }
}
