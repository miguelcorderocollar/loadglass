//! Colours. On Omarchy the TUI reads the current theme's `colors.toml` (the
//! same palette the plugin uses) and renders in truecolor; elsewhere it uses
//! the terminal's 16 ANSI colours so it follows the terminal theme. `NO_COLOR`
//! always wins and leaves only bold, dim, and reverse.

use ratatui::style::{Color, Modifier, Style};
use std::path::{Path, PathBuf};

/// Largest `colors.toml` the TUI reads; real ones are about 1 KiB.
const MAX_THEME_BYTES: u64 = 64 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ThemeChoice {
    /// Omarchy theme when present, else ANSI.
    #[default]
    Auto,
    /// Always the terminal's ANSI palette.
    Ansi,
}

impl ThemeChoice {
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "auto" | "omarchy" => Some(Self::Auto),
            "ansi" | "terminal" => Some(Self::Ansi),
            _ => None,
        }
    }
}

/// Omarchy theme colours, resolved to RGB.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ThemeColors {
    pub accent: Color,
    pub selection: Color,
    pub muted: Color,
    pub background: Color,
    pub dark_background: Color,
    pub lighter_background: Color,
    pub foreground: Color,
    pub dark_foreground: Color,
    pub red: Color,
    pub yellow: Color,
    pub green: Color,
    pub orange: Color,
    pub magenta: Color,
    pub cyan: Color,
    pub blue: Color,
}

fn hex(value: &str) -> Option<Color> {
    let digits = value.trim().strip_prefix('#')?;
    if digits.len() != 6 || !digits.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let channel = |at: usize| u8::from_str_radix(&digits[at..at + 2], 16).ok();
    Some(Color::Rgb(channel(0)?, channel(2)?, channel(4)?))
}

impl ThemeColors {
    /// Parses `colors.toml`. Invalid or missing values fall back to related
    /// keys; without `accent`, `foreground`, and `background` there is no
    /// usable theme.
    pub fn parse(text: &str) -> Option<Self> {
        let table: toml::Table = text.parse().ok()?;
        let get = |key: &str| table.get(key).and_then(|v| v.as_str()).and_then(hex);
        let accent = get("accent")?;
        let foreground = get("foreground")?;
        let background = get("background")?;
        let lighter_background = get("lighter_background").unwrap_or(background);
        let muted = get("muted")
            .or_else(|| get("dark_foreground"))
            .unwrap_or(foreground);
        Some(Self {
            accent,
            selection: get("selection").unwrap_or(lighter_background),
            muted,
            background,
            dark_background: get("dark_background").unwrap_or(background),
            lighter_background,
            foreground,
            dark_foreground: get("dark_foreground").unwrap_or(muted),
            red: get("red").unwrap_or(Color::Red),
            yellow: get("yellow").unwrap_or(Color::Yellow),
            green: get("green").unwrap_or(Color::Green),
            orange: get("orange")
                .or_else(|| get("yellow"))
                .unwrap_or(Color::Yellow),
            magenta: get("magenta").unwrap_or(Color::Magenta),
            cyan: get("cyan").unwrap_or(accent),
            blue: get("blue").unwrap_or(accent),
        })
    }

    /// Reads a bounded `colors.toml`; any error means "no theme".
    pub fn load(path: &Path) -> Option<Self> {
        let metadata = std::fs::metadata(path).ok()?;
        if !metadata.is_file() || metadata.len() > MAX_THEME_BYTES {
            return None;
        }
        Self::parse(&std::fs::read_to_string(path).ok()?)
    }
}

/// `$XDG_STATE_HOME/omarchy/current/theme/colors.toml`, defaulting the state
/// directory to `~/.local/state`.
pub fn omarchy_theme_path() -> Option<PathBuf> {
    let state = std::env::var_os("XDG_STATE_HOME")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME")
                .filter(|value| !value.is_empty())
                .map(|home| PathBuf::from(home).join(".local/state"))
        })?;
    Some(state.join("omarchy/current/theme/colors.toml"))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
    Plain,
    Ansi,
    True,
}

/// Every colour the renderer uses. `Plain` (`NO_COLOR`) maps colours to
/// modifiers; backgrounds are only filled in truecolor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Palette {
    mode: Mode,
    fg: Color,
    accent: Color,
    warn: Color,
    error: Color,
    muted: Color,
    orange: Color,
    hues: [Color; 6],
    /// List pane and frame.
    pub base_bg: Color,
    /// Header and footer strips.
    pub strip_bg: Color,
    /// Inspector pane, overlays, and the search field.
    pub panel_bg: Color,
    /// Selected row.
    pub selection_bg: Color,
    /// Inset card inside the inspector.
    pub card_bg: Color,
}

impl Palette {
    pub fn plain() -> Self {
        Self {
            mode: Mode::Plain,
            fg: Color::Reset,
            accent: Color::Reset,
            warn: Color::Reset,
            error: Color::Reset,
            muted: Color::Reset,
            orange: Color::Reset,
            hues: [Color::Reset; 6],
            base_bg: Color::Reset,
            strip_bg: Color::Reset,
            panel_bg: Color::Reset,
            selection_bg: Color::Reset,
            card_bg: Color::Reset,
        }
    }

    pub fn ansi() -> Self {
        Self {
            mode: Mode::Ansi,
            fg: Color::Reset,
            accent: Color::Cyan,
            warn: Color::Yellow,
            error: Color::Red,
            muted: Color::DarkGray,
            orange: Color::LightRed,
            hues: [
                Color::Cyan,
                Color::Green,
                Color::Magenta,
                Color::Blue,
                Color::Yellow,
                Color::LightCyan,
            ],
            base_bg: Color::Reset,
            strip_bg: Color::Reset,
            panel_bg: Color::Reset,
            selection_bg: Color::Reset,
            card_bg: Color::Reset,
        }
    }

    pub fn themed(colors: &ThemeColors) -> Self {
        Self {
            mode: Mode::True,
            fg: colors.foreground,
            accent: colors.accent,
            warn: colors.yellow,
            error: colors.red,
            muted: colors.muted,
            orange: colors.orange,
            hues: [
                colors.cyan,
                colors.green,
                colors.magenta,
                colors.blue,
                colors.yellow,
                colors.accent,
            ],
            base_bg: colors.background,
            strip_bg: colors.dark_background,
            panel_bg: colors.lighter_background,
            selection_bg: colors.selection,
            card_bg: colors.background,
        }
    }

    /// `NO_COLOR` wins; then `--theme ansi`; then the Omarchy theme.
    pub fn detect(no_color: bool, choice: ThemeChoice) -> Self {
        if no_color {
            return Self::plain();
        }
        if choice == ThemeChoice::Auto {
            if let Some(colors) = omarchy_theme_path().and_then(|path| ThemeColors::load(&path)) {
                return Self::themed(&colors);
            }
        }
        Self::ansi()
    }

    /// Backgrounds are painted (truecolor theme).
    pub fn filled(self) -> bool {
        self.mode == Mode::True
    }

    pub fn is_plain(self) -> bool {
        self.mode == Mode::Plain
    }

    fn fg_or(self, color: Color, plain: Modifier) -> Style {
        if self.mode == Mode::Plain {
            Style::default().add_modifier(plain)
        } else {
            Style::default().fg(color)
        }
    }

    pub fn text(self) -> Style {
        if self.mode == Mode::True {
            Style::default().fg(self.fg)
        } else {
            Style::default()
        }
    }

    pub fn accent(self) -> Style {
        self.fg_or(self.accent, Modifier::BOLD)
    }

    pub fn warn(self) -> Style {
        self.fg_or(self.warn, Modifier::empty())
    }

    pub fn error(self) -> Style {
        self.fg_or(self.error, Modifier::BOLD)
    }

    pub fn muted(self) -> Style {
        self.fg_or(self.muted, Modifier::DIM)
    }

    pub fn bg(self, color: Color) -> Style {
        if self.mode == Mode::True {
            Style::default().bg(color)
        } else {
            Style::default()
        }
    }

    /// Stable colour per client: Claude in orange, the rest from the theme.
    pub fn client(self, client: &str) -> Style {
        if self.mode == Mode::Plain {
            return Style::default();
        }
        let value = client.to_ascii_lowercase();
        let color = if value.contains("claude") {
            self.orange
        } else if value.contains("codex") {
            self.fg_or_reset()
        } else {
            let index = value.bytes().fold(0usize, |sum, byte| {
                sum.wrapping_mul(31).wrapping_add(byte as usize)
            });
            self.hues[index % self.hues.len()]
        };
        Style::default().fg(color)
    }

    fn fg_or_reset(self) -> Color {
        if self.mode == Mode::True {
            self.fg
        } else {
            Color::Reset
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const OMARCHY: &str = r##"
mode = "dark"
accent = "#7d82d9"
selection = "#252e56"
muted = "#6d7db6"
background = "#060B1E"
dark_background = "#040816"
lighter_background = "#131a3a"
foreground = "#ffcead"
red = "#ED5B5A"
yellow = "not a colour"
orange = "#eb8b54"
"##;

    #[test]
    fn parses_omarchy_colors_and_ignores_invalid_values() {
        let colors = ThemeColors::parse(OMARCHY).expect("theme");
        assert_eq!(colors.accent, Color::Rgb(0x7d, 0x82, 0xd9));
        assert_eq!(colors.selection, Color::Rgb(0x25, 0x2e, 0x56));
        assert_eq!(colors.background, Color::Rgb(0x06, 0x0b, 0x1e));
        assert_eq!(colors.yellow, Color::Yellow, "invalid value falls back");
        assert_eq!(colors.orange, Color::Rgb(0xeb, 0x8b, 0x54));
        assert!(ThemeColors::parse("accent = \"#123456\"").is_none());
        assert!(ThemeColors::parse("not toml [").is_none());
    }

    #[test]
    fn loads_bounded_files_only() {
        let dir = std::env::temp_dir().join(format!("smv-theme-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("temp dir");
        let good = dir.join("colors.toml");
        std::fs::write(&good, OMARCHY).expect("write theme");
        assert!(ThemeColors::load(&good).is_some());
        let huge = dir.join("huge.toml");
        std::fs::write(&huge, "#".repeat(MAX_THEME_BYTES as usize + 1)).expect("write");
        assert!(
            ThemeColors::load(&huge).is_none(),
            "oversized files are ignored"
        );
        assert!(ThemeColors::load(&dir.join("missing.toml")).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn no_color_wins_and_ansi_override_skips_the_theme() {
        assert!(Palette::detect(true, ThemeChoice::Auto).is_plain());
        assert_eq!(Palette::detect(false, ThemeChoice::Ansi), Palette::ansi());
        assert_eq!(ThemeChoice::parse("ANSI"), Some(ThemeChoice::Ansi));
        assert_eq!(ThemeChoice::parse("omarchy"), Some(ThemeChoice::Auto));
        assert_eq!(ThemeChoice::parse("neon"), None);
    }

    #[test]
    fn client_colours_are_stable() {
        let palette = Palette::themed(&ThemeColors::parse(OMARCHY).expect("theme"));
        assert_eq!(
            palette.client("claude").fg,
            Some(Color::Rgb(0xeb, 0x8b, 0x54))
        );
        assert_eq!(palette.client("cursor"), palette.client("cursor"));
        assert_eq!(Palette::plain().client("claude"), Style::default());
    }
}
