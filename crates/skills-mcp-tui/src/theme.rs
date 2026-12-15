//! Colours. On Omarchy the TUI reads the current theme's `colors.toml` (the
//! same palette the plugin uses) and renders in truecolor, picking up theme
//! switches while it runs. Truecolor terminals without an Omarchy theme get
//! a built-in palette in the same style; the rest use the terminal's 16 ANSI
//! colours so they follow the terminal theme. `NO_COLOR` always wins and
//! leaves only bold, dim, and reverse.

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

    /// Built-in palette (the default Omarchy look) for truecolor terminals
    /// without an Omarchy theme.
    pub fn builtin() -> Self {
        Self::parse(BUILTIN).expect("built-in theme parses")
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

const BUILTIN: &str = r##"
accent = "#7d82d9"
selection = "#252e56"
muted = "#6d7db6"
background = "#060B1E"
dark_background = "#040816"
lighter_background = "#131a3a"
foreground = "#ffcead"
dark_foreground = "#6d7db6"
red = "#ED5B5A"
yellow = "#E9BB4F"
orange = "#eb8b54"
green = "#92a593"
cyan = "#a3bfd1"
blue = "#7d82d9"
magenta = "#c89dc1"
"##;

/// Whether the terminal renders 24-bit colour (`COLORTERM`, or a terminal
/// known to).
pub fn truecolor_terminal() -> bool {
    let var = |key: &str| std::env::var(key).unwrap_or_default().to_ascii_lowercase();
    matches!(var("COLORTERM").as_str(), "truecolor" | "24bit")
        || var("TERM").contains("kitty")
        || var("TERM").contains("ghostty")
        || matches!(
            var("TERM_PROGRAM").as_str(),
            "ghostty" | "wezterm" | "iterm.app"
        )
}

/// `a` blended towards `b` by `t` (0–1); non-RGB colours return `a`.
pub fn mix(a: Color, b: Color, t: f32) -> Color {
    match (a, b) {
        (Color::Rgb(r1, g1, b1), Color::Rgb(r2, g2, b2)) => {
            let blend =
                |x: u8, y: u8| (f32::from(x) + (f32::from(y) - f32::from(x)) * t).round() as u8;
            Color::Rgb(blend(r1, r2), blend(g1, g2), blend(b1, b2))
        }
        _ => a,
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
    /// Inset card inside the inspector, keycaps, and chips.
    pub card_bg: Color,
    /// Hairlines: the search field border, buttons, and the pane divider.
    pub line: Color,
    /// Accent-tinted fill of the state pill and the selected tab.
    pub tint_bg: Color,
    /// Rounded pill ends (Powerline half circles) for keycaps and pills;
    /// only in terminals known to draw them.
    pub rounded: bool,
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
            line: Color::Reset,
            tint_bg: Color::Reset,
            rounded: false,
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
            line: Color::DarkGray,
            tint_bg: Color::Reset,
            rounded: false,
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
            card_bg: colors.lighter_background,
            line: mix(colors.lighter_background, colors.muted, 0.45),
            tint_bg: mix(colors.background, colors.accent, 0.28),
            rounded: false,
        }
    }

    /// `NO_COLOR` wins; then `--theme ansi`; then the Omarchy theme; then
    /// the built-in palette on truecolor terminals.
    pub fn detect(no_color: bool, choice: ThemeChoice) -> Self {
        Self::resolve(
            no_color,
            choice,
            omarchy_theme_path().and_then(|path| ThemeColors::load(&path)),
            truecolor_terminal(),
        )
    }

    /// [`Palette::detect`] with its inputs spelled out, for tests.
    pub fn resolve(
        no_color: bool,
        choice: ThemeChoice,
        omarchy: Option<ThemeColors>,
        truecolor: bool,
    ) -> Self {
        if no_color {
            return Self::plain();
        }
        if choice == ThemeChoice::Auto {
            if let Some(colors) = omarchy {
                return Self::themed(&colors);
            }
            if truecolor {
                return Self::themed(&ThemeColors::builtin());
            }
        }
        Self::ansi()
    }

    /// The same palette with rounded pill ends.
    pub fn with_rounded(mut self, rounded: bool) -> Self {
        self.rounded = rounded && self.mode == Mode::True;
        self
    }

    /// Hairline style (borders, dividers).
    pub fn line(self) -> Style {
        match self.mode {
            Mode::Plain => Style::default(),
            _ => Style::default().fg(self.line),
        }
    }

    /// Foreground in the given colour, when colours are used.
    pub fn fg(self, color: Color) -> Style {
        if self.mode == Mode::Plain {
            Style::default()
        } else {
            Style::default().fg(color)
        }
    }

    /// The raw accent colour (for underline colours and tints).
    pub fn accent_color(self) -> Color {
        self.accent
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

    /// Style of a reader token class: theme hues for code, modifiers for
    /// Markdown emphasis; modifiers only under `NO_COLOR`.
    pub fn token(self, class: inventory_core::reader::TokenClass) -> Style {
        use inventory_core::reader::TokenClass as T;
        let plain = |modifier| Style::default().add_modifier(modifier);
        if self.mode == Mode::Plain {
            return match class {
                T::Keyword | T::Heading | T::Strong => plain(Modifier::BOLD),
                T::Comment => plain(Modifier::DIM),
                T::Link => plain(Modifier::UNDERLINED),
                T::Emphasis => plain(Modifier::ITALIC),
                _ => Style::default(),
            };
        }
        let fg = |color| Style::default().fg(color);
        match class {
            T::Keyword => fg(self.hues[2]),
            T::String => fg(self.hues[1]),
            T::Comment => fg(self.muted).add_modifier(Modifier::ITALIC),
            T::Number | T::Constant | T::Code => fg(self.orange),
            T::Function => fg(self.hues[3]),
            T::Type => fg(self.hues[0]),
            T::Key => fg(self.accent),
            T::Operator => self.text(),
            T::Punctuation => fg(self.muted),
            T::Heading => fg(self.accent).add_modifier(Modifier::BOLD),
            T::Link => fg(self.hues[3]).add_modifier(Modifier::UNDERLINED),
            T::Emphasis => self.text().add_modifier(Modifier::ITALIC),
            T::Strong => self.text().add_modifier(Modifier::BOLD),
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

/// Watches the Omarchy `colors.toml` so a theme switch repaints the TUI
/// without a restart. Checked on the event loop's tick, at most once a
/// second.
pub struct ThemeWatcher {
    path: Option<PathBuf>,
    stamp: Option<std::time::SystemTime>,
    last_check: std::time::Instant,
    no_color: bool,
    choice: ThemeChoice,
}

impl ThemeWatcher {
    pub fn new(no_color: bool, choice: ThemeChoice) -> Self {
        let path = omarchy_theme_path();
        Self {
            stamp: path.as_deref().and_then(modified),
            path,
            last_check: std::time::Instant::now(),
            no_color,
            choice,
        }
    }

    /// A new palette when the theme file changed since the last check.
    pub fn poll(&mut self) -> Option<Palette> {
        if self.no_color || self.choice == ThemeChoice::Ansi {
            return None;
        }
        if self.last_check.elapsed() < std::time::Duration::from_secs(1) {
            return None;
        }
        self.last_check = std::time::Instant::now();
        let path = self.path.as_deref()?;
        let stamp = modified(path);
        if stamp == self.stamp {
            return None;
        }
        self.stamp = stamp;
        Some(Palette::resolve(
            self.no_color,
            self.choice,
            ThemeColors::load(path),
            truecolor_terminal(),
        ))
    }
}

fn modified(path: &Path) -> Option<std::time::SystemTime> {
    // `current/theme` is a symlink that Omarchy repoints on a switch; the
    // file's own mtime changes with it.
    std::fs::metadata(path).and_then(|m| m.modified()).ok()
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
    fn missing_theme_falls_back_to_the_builtin_palette_on_truecolor() {
        let builtin = Palette::resolve(false, ThemeChoice::Auto, None, true);
        assert!(builtin.filled());
        assert_eq!(builtin.base_bg, Color::Rgb(0x06, 0x0b, 0x1e));
        assert_eq!(builtin.selection_bg, Color::Rgb(0x25, 0x2e, 0x56));
        assert_eq!(builtin.card_bg, Color::Rgb(0x13, 0x1a, 0x3a));
        assert_eq!(builtin.text().fg, Some(Color::Rgb(0xff, 0xce, 0xad)));
        assert_eq!(
            Palette::resolve(false, ThemeChoice::Auto, None, false),
            Palette::ansi(),
            "no truecolor: the terminal's own palette"
        );
        let custom = ThemeColors::parse(OMARCHY).expect("theme");
        assert_eq!(
            Palette::resolve(false, ThemeChoice::Auto, Some(custom), false),
            Palette::themed(&custom),
            "an Omarchy theme wins"
        );
        assert!(Palette::resolve(true, ThemeChoice::Auto, Some(custom), true).is_plain());
        assert!(
            !Palette::ansi().with_rounded(true).rounded,
            "only in truecolor"
        );
    }

    #[test]
    fn mix_blends_rgb_only() {
        assert_eq!(
            mix(Color::Rgb(0, 0, 0), Color::Rgb(200, 100, 50), 0.5),
            Color::Rgb(100, 50, 25)
        );
        assert_eq!(mix(Color::Cyan, Color::Rgb(1, 2, 3), 0.5), Color::Cyan);
    }

    #[test]
    fn watcher_reports_a_changed_theme_once() {
        let dir = std::env::temp_dir().join(format!("smv-watch-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("temp dir");
        let path = dir.join("colors.toml");
        std::fs::write(&path, OMARCHY).expect("write theme");
        let mut watcher = ThemeWatcher {
            path: Some(path.clone()),
            stamp: modified(&path),
            last_check: std::time::Instant::now() - std::time::Duration::from_secs(5),
            no_color: false,
            choice: ThemeChoice::Auto,
        };
        assert!(watcher.poll().is_none(), "unchanged");
        watcher.stamp = None;
        watcher.last_check -= std::time::Duration::from_secs(5);
        let palette = watcher.poll().expect("changed theme");
        assert_eq!(palette.base_bg, Color::Rgb(0x06, 0x0b, 0x1e));
        assert!(watcher.poll().is_none(), "checked at most once a second");
        let _ = std::fs::remove_dir_all(&dir);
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
