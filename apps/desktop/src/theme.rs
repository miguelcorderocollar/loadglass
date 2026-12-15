//! Themes: a registry of complete token sets (colors, fonts, radius,
//! density, weight), picked in Settings → Theme and saved as `theme` in
//! `desktop.toml`.
//!
//! | id | Look | UI font |
//! | --- | --- | --- |
//! | `auto` (default) | Daylight or Nightfall, following the OS | Inter |
//! | `light` | Daylight: cool off-white, periwinkle accent | Inter |
//! | `dark` | Nightfall: soft blue-grey dark | Inter |
//! | `porthole` | The Loadglass mark: navy, periwinkle, peach | IBM Plex Sans |
//! | `paper` | Warm paper, terracotta accent | IBM Plex Sans |
//! | `contrast` | High contrast, larger text, follows the OS | Inter |
//! | `terminal` | The Omarchy plugin's look (its palette when present) | monospace |
//!
//! Paths, commands and code use the monospace family in every theme.
//! Inter and IBM Plex Sans are bundled (SIL OFL 1.1, `assets/fonts/`), so
//! the look does not depend on what the system has installed.
//!
//! Omarchy writes the current theme's palette to
//! `~/.local/state/omarchy/current/theme/colors.toml` (older installs:
//! `~/.config/omarchy/current/theme/colors.toml`). Only plain `#rrggbb`
//! values are read; anything else falls back to the Terminal default.

use gpui::{FontWeight, Hsla, Rems, rems, rgb};
use std::borrow::Cow;
use std::path::PathBuf;

/// A theme choice, as saved in `desktop.toml`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThemeId {
    /// Daylight or Nightfall, following the OS appearance.
    System,
    Daylight,
    Nightfall,
    Porthole,
    Paper,
    /// High contrast; light or dark following the OS.
    Contrast,
    /// Monospace and the Omarchy palette, like the plugin and the TUI.
    Terminal,
}

impl ThemeId {
    /// Picker order, grouped by [`Mode`]: themes that follow the system
    /// first (the default leads), then the light ones, then the dark ones.
    pub const ALL: [ThemeId; 7] = [
        ThemeId::System,
        ThemeId::Contrast,
        ThemeId::Terminal,
        ThemeId::Daylight,
        ThemeId::Paper,
        ThemeId::Nightfall,
        ThemeId::Porthole,
    ];

    /// Whether the theme is always light, always dark, or follows the OS.
    /// The picker groups by this so nobody picks a light theme by surprise.
    pub fn mode(self) -> Mode {
        match self {
            ThemeId::System | ThemeId::Contrast | ThemeId::Terminal => Mode::System,
            ThemeId::Daylight | ThemeId::Paper => Mode::Light,
            ThemeId::Nightfall | ThemeId::Porthole => Mode::Dark,
        }
    }

    pub fn id(self) -> &'static str {
        match self {
            ThemeId::System => "auto",
            ThemeId::Daylight => "light",
            ThemeId::Nightfall => "dark",
            ThemeId::Porthole => "porthole",
            ThemeId::Paper => "paper",
            ThemeId::Contrast => "contrast",
            ThemeId::Terminal => "terminal",
        }
    }

    /// Saved ids, plus the names used before the theme registry:
    /// `omarchy` is now Terminal; `auto`, `light` and `dark` keep their ids.
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "omarchy" => Some(ThemeId::Terminal),
            "system" => Some(ThemeId::System),
            other => Self::ALL.into_iter().find(|t| t.id() == other),
        }
    }

    /// The Settings label and one-line description keys.
    pub fn label_key(self) -> String {
        format!("desktop.theme.{}", self.id())
    }

    pub fn hint_key(self) -> String {
        format!("desktop.theme.{}.hint", self.id())
    }
}

/// How a theme picks light or dark; the theme picker's groups.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    System,
    Light,
    Dark,
}

impl Mode {
    pub const ALL: [Mode; 3] = [Mode::System, Mode::Light, Mode::Dark];

    pub fn label_key(self) -> &'static str {
        match self {
            Mode::System => "desktop.themeGroup.system",
            Mode::Light => "desktop.themeGroup.light",
            Mode::Dark => "desktop.themeGroup.dark",
        }
    }
}

/// The family for interface text. Code and paths always use the monospace
/// family the app picked at startup.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UiFont {
    Inter,
    Plex,
    Mono,
}

/// Font families resolved once at startup: the monospace family found on
/// the system, and an optional `LOADGLASS_FONT` override for interface text.
#[derive(Clone, Copy, Debug)]
pub struct Fonts {
    pub mono: &'static str,
    pub ui_override: Option<&'static str>,
}

pub const INTER: &str = "Inter";
pub const PLEX: &str = "IBM Plex Sans";

/// The bundled interface fonts (regular and semibold of each family).
pub fn bundled_fonts() -> Vec<Cow<'static, [u8]>> {
    macro_rules! font {
        ($path:literal) => {
            Cow::Borrowed(
                &include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/assets/fonts/", $path))[..],
            )
        };
    }
    vec![
        font!("inter/Inter-Regular.ttf"),
        font!("inter/Inter-SemiBold.ttf"),
        font!("ibm-plex-sans/IBMPlexSans-Regular.ttf"),
        font!("ibm-plex-sans/IBMPlexSans-SemiBold.ttf"),
    ]
}

impl Fonts {
    /// Monospace candidates, the plugin's look first.
    const MONO: [&'static str; 8] = [
        "JetBrainsMono Nerd Font",
        "JetBrains Mono",
        "SF Mono",
        "Menlo",
        "Cascadia Mono",
        "Consolas",
        "DejaVu Sans Mono",
        "Liberation Mono",
    ];

    pub fn detect(available: &[String], ui_override: Option<String>) -> Self {
        let mono = Self::MONO
            .iter()
            .find(|c| available.iter().any(|a| a == *c))
            .copied()
            .unwrap_or("monospace");
        Fonts {
            mono,
            // Leaked once at startup so `Theme` stays `Copy`.
            ui_override: ui_override
                .filter(|f| !f.trim().is_empty())
                .map(|f| &*Box::leak(f.into_boxed_str())),
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Theme {
    pub id: ThemeId,
    pub dark: bool,
    /// Window background.
    pub background: Hsla,
    /// Cards: the inspector, sheets, the TO DISABLE box.
    pub panel: Hsla,
    /// Selected tabs and chips.
    pub surface: Hsla,
    pub foreground: Hsla,
    pub accent: Hsla,
    /// Selected list row.
    pub selection: Hsla,
    pub warning: Hsla,
    pub urgent: Hsla,
    pub ok: Hsla,
    /// Text opacity floor: `fg(0.4)` (the faintest text) maps to this.
    pub text_floor: f32,
    /// Multiplier for hairlines and tinted fills (`fg` below 0.4).
    pub line_boost: f32,
    /// Corner radius multiplier (1 = the plugin's 2 px corners).
    pub radius: f32,
    /// Padding multiplier for rows and panels.
    pub density: f32,
    /// Text size multiplier, applied through the window's rem size.
    pub text_scale: f32,
    /// Weight for titles, selected tabs and section labels.
    pub strong: FontWeight,
    /// Draw the list and inspector as rounded cards.
    pub cards: bool,
    pub ui: &'static str,
    pub mono: &'static str,
    pub from_omarchy: bool,
    /// Token colours for the skill reader's code and Markdown.
    pub syntax: Syntax,
}

/// Colours for the reader's token classes (`inventory_core::reader::TokenClass`).
/// Operators, punctuation, emphasis and strong use the foreground.
#[derive(Clone, Copy, Debug)]
pub struct Syntax {
    pub keyword: Hsla,
    pub string: Hsla,
    pub comment: Hsla,
    pub number: Hsla,
    pub function: Hsla,
    pub kind: Hsla,
    pub key: Hsla,
    pub heading: Hsla,
    pub link: Hsla,
}

/// A [`Syntax`] in plain hex.
struct SyntaxPalette {
    keyword: u32,
    string: u32,
    comment: u32,
    number: u32,
    function: u32,
    kind: u32,
    key: u32,
    heading: u32,
    link: u32,
}

impl SyntaxPalette {
    fn build(&self) -> Syntax {
        let hex = |n: u32| -> Hsla { rgb(n).into() };
        Syntax {
            keyword: hex(self.keyword),
            string: hex(self.string),
            comment: hex(self.comment),
            number: hex(self.number),
            function: hex(self.function),
            kind: hex(self.kind),
            key: hex(self.key),
            heading: hex(self.heading),
            link: hex(self.link),
        }
    }
}

const DAYLIGHT_SYNTAX: SyntaxPalette = SyntaxPalette {
    keyword: 0x8a2bb5,
    string: 0x166e36,
    comment: 0x5c6272,
    number: 0x9c4700,
    function: 0x2547b8,
    kind: 0x0d6b76,
    key: 0x9a2b5a,
    heading: 0x4a4fc0,
    link: 0x4a4fc0,
};

const NIGHTFALL_SYNTAX: SyntaxPalette = SyntaxPalette {
    keyword: 0xd0a2f7,
    string: 0x9fd8a0,
    comment: 0x9ca2b8,
    number: 0xf3b37a,
    function: 0x8fb8ff,
    kind: 0x7fd6d0,
    key: 0xf59fbf,
    heading: 0xa5a9f6,
    link: 0xa5a9f6,
};

const PORTHOLE_SYNTAX: SyntaxPalette = SyntaxPalette {
    keyword: 0xc4a7ff,
    string: 0xa9dc9a,
    comment: 0x9a9fc6,
    number: 0xffb38a,
    function: 0x9ec3ff,
    kind: 0x8adfd6,
    key: 0xffa3c0,
    heading: 0x9ea2f2,
    link: 0x9ea2f2,
};

const PAPER_SYNTAX: SyntaxPalette = SyntaxPalette {
    keyword: 0x7d2a8a,
    string: 0x365f1d,
    comment: 0x665c4e,
    number: 0x96390f,
    function: 0x22548a,
    kind: 0x1c6262,
    key: 0x8a2c4a,
    heading: 0x9a3d17,
    link: 0x9a3d17,
};

const CONTRAST_DARK_SYNTAX: SyntaxPalette = SyntaxPalette {
    keyword: 0xe0b8ff,
    string: 0xa8f0a8,
    comment: 0xc8c8c8,
    number: 0xffc890,
    function: 0xb0d4ff,
    kind: 0x90f0e8,
    key: 0xffb8d6,
    heading: 0x8cc8ff,
    link: 0x8cc8ff,
};

const CONTRAST_LIGHT_SYNTAX: SyntaxPalette = SyntaxPalette {
    keyword: 0x6a00a0,
    string: 0x005c1e,
    comment: 0x404040,
    number: 0x7a3300,
    function: 0x0037b3,
    kind: 0x00575c,
    key: 0x8a0040,
    heading: 0x0037b3,
    link: 0x0037b3,
};

const TERMINAL_DARK_SYNTAX: SyntaxPalette = SyntaxPalette {
    keyword: 0xc49ec0,
    string: 0xa3be8c,
    comment: 0x8a92a3,
    number: 0xd99a80,
    function: 0x88c0d0,
    kind: 0x8fbcbb,
    key: 0x9cb4d6,
    heading: 0x9ea2f0,
    link: 0x9ea2f0,
};

const TERMINAL_LIGHT_SYNTAX: SyntaxPalette = SyntaxPalette {
    keyword: 0x8b3fa8,
    string: 0x2d7530,
    comment: 0x62677a,
    number: 0x955000,
    function: 0x1f5fa8,
    kind: 0x0f6868,
    key: 0x9a2b5a,
    heading: 0x4b55c8,
    link: 0x4b55c8,
};

/// A palette in plain hex, turned into a [`Theme`] by [`Theme::build`].
struct Palette {
    background: u32,
    panel: u32,
    surface: u32,
    foreground: u32,
    accent: u32,
    selection: u32,
    warning: u32,
    urgent: u32,
    ok: u32,
}

const DAYLIGHT: Palette = Palette {
    background: 0xf6f7f9,
    panel: 0xffffff,
    surface: 0xe9ebf2,
    foreground: 0x1a1d29,
    accent: 0x4a4fc0,
    selection: 0xe8e9fb,
    warning: 0x8a5000,
    urgent: 0xc0272d,
    ok: 0x18744a,
};

const NIGHTFALL: Palette = Palette {
    background: 0x14161d,
    panel: 0x1b1e27,
    surface: 0x272b38,
    foreground: 0xe6e8ef,
    accent: 0xa5a9f6,
    selection: 0x2c3150,
    warning: 0xf0c46a,
    urgent: 0xff8d85,
    ok: 0x74d394,
};

/// The porthole mark (`site/assets/loadglass.svg`): navy #060b1e,
/// periwinkle ring #7d82d9, peach #ffcead, with the site's surfaces.
const PORTHOLE: Palette = Palette {
    background: 0x060b1e,
    panel: 0x0c1430,
    surface: 0x18224a,
    foreground: 0xffcead,
    accent: 0x9ea2f2,
    selection: 0x222c5a,
    warning: 0xedc35e,
    urgent: 0xff8584,
    ok: 0x9ccc8c,
};

const PAPER: Palette = Palette {
    background: 0xf4eee2,
    panel: 0xfbf8f1,
    surface: 0xe7dcc6,
    foreground: 0x2a241c,
    accent: 0x9a3d17,
    selection: 0xecdcbf,
    warning: 0x7e4c00,
    urgent: 0xa6231b,
    ok: 0x3a6620,
};

const CONTRAST_DARK: Palette = Palette {
    background: 0x000000,
    panel: 0x0b0b0b,
    surface: 0x2a2a2a,
    foreground: 0xffffff,
    accent: 0x8cc8ff,
    selection: 0x16336b,
    warning: 0xffd75e,
    urgent: 0xff9d9d,
    ok: 0x72e6a0,
};

const CONTRAST_LIGHT: Palette = Palette {
    background: 0xffffff,
    panel: 0xffffff,
    surface: 0xdcdcdc,
    foreground: 0x000000,
    accent: 0x0037b3,
    selection: 0xd4e3ff,
    warning: 0x6b4000,
    urgent: 0xa1001c,
    ok: 0x00602a,
};

/// The Terminal look without an Omarchy palette (the app's original colors).
const TERMINAL_DARK: Palette = Palette {
    background: 0x0f1115,
    panel: 0x0f1115,
    surface: 0x1a1d24,
    foreground: 0xd8dee9,
    accent: 0x7d82d9,
    selection: 0x262b3a,
    warning: 0xe9bb4f,
    urgent: 0xed5b5a,
    ok: 0x8fbf7f,
};

const TERMINAL_LIGHT: Palette = Palette {
    background: 0xf7f7f5,
    panel: 0xf7f7f5,
    surface: 0xe6e7ec,
    foreground: 0x1f2330,
    accent: 0x4b55c8,
    selection: 0xdfe2f5,
    warning: 0x9a6700,
    urgent: 0xc4302b,
    ok: 0x2f7d32,
};

impl Theme {
    fn build(
        id: ThemeId,
        dark: bool,
        p: &Palette,
        syntax: &SyntaxPalette,
        ui: UiFont,
        fonts: Fonts,
    ) -> Self {
        let hex = |n: u32| -> Hsla { rgb(n).into() };
        let friendly = ui != UiFont::Mono;
        let mut theme = Theme {
            id,
            dark,
            background: hex(p.background),
            panel: hex(p.panel),
            surface: hex(p.surface),
            foreground: hex(p.foreground),
            accent: hex(p.accent),
            selection: hex(p.selection),
            warning: hex(p.warning),
            urgent: hex(p.urgent),
            ok: hex(p.ok),
            text_floor: if friendly { 0.62 } else { 0.4 },
            line_boost: 1.0,
            radius: if friendly { 3.0 } else { 1.0 },
            density: if friendly { 1.2 } else { 1.0 },
            text_scale: 1.0,
            strong: if friendly {
                FontWeight::SEMIBOLD
            } else {
                FontWeight::BOLD
            },
            cards: friendly,
            ui: match ui {
                UiFont::Inter => INTER,
                UiFont::Plex => PLEX,
                UiFont::Mono => fonts.mono,
            },
            mono: fonts.mono,
            from_omarchy: false,
            syntax: syntax.build(),
        };
        if let Some(family) = fonts.ui_override {
            theme.ui = family;
        }
        theme
    }

    /// The tokens for a theme choice and the OS appearance.
    pub fn resolve(id: ThemeId, os_dark: bool, fonts: Fonts) -> Self {
        match id {
            ThemeId::System => {
                let concrete = if os_dark {
                    ThemeId::Nightfall
                } else {
                    ThemeId::Daylight
                };
                Theme {
                    id,
                    ..Self::resolve(concrete, os_dark, fonts)
                }
            }
            ThemeId::Daylight => {
                let mut t =
                    Self::build(id, false, &DAYLIGHT, &DAYLIGHT_SYNTAX, UiFont::Inter, fonts);
                t.text_floor = 0.66;
                t
            }
            ThemeId::Nightfall => Self::build(
                id,
                true,
                &NIGHTFALL,
                &NIGHTFALL_SYNTAX,
                UiFont::Inter,
                fonts,
            ),
            ThemeId::Porthole => {
                let mut t = Self::build(id, true, &PORTHOLE, &PORTHOLE_SYNTAX, UiFont::Plex, fonts);
                t.text_floor = 0.66;
                t
            }
            ThemeId::Paper => {
                let mut t = Self::build(id, false, &PAPER, &PAPER_SYNTAX, UiFont::Plex, fonts);
                t.radius = 2.0;
                t.density = 1.15;
                t.text_floor = 0.7;
                t
            }
            ThemeId::Contrast => {
                let palette = if os_dark {
                    &CONTRAST_DARK
                } else {
                    &CONTRAST_LIGHT
                };
                let syntax = if os_dark {
                    &CONTRAST_DARK_SYNTAX
                } else {
                    &CONTRAST_LIGHT_SYNTAX
                };
                let mut t = Self::build(id, os_dark, palette, syntax, UiFont::Inter, fonts);
                t.text_floor = 0.86;
                t.line_boost = 2.2;
                t.text_scale = 1.1;
                t.strong = FontWeight::BOLD;
                t
            }
            ThemeId::Terminal => {
                let palette = if os_dark {
                    &TERMINAL_DARK
                } else {
                    &TERMINAL_LIGHT
                };
                let syntax = if os_dark {
                    &TERMINAL_DARK_SYNTAX
                } else {
                    &TERMINAL_LIGHT_SYNTAX
                };
                let base = Self::build(id, os_dark, palette, syntax, UiFont::Mono, fonts);
                Self::load_omarchy(base)
            }
        }
    }

    /// The Omarchy palette over `base`; `base` unchanged when there is none.
    pub fn load_omarchy(base: Theme) -> Self {
        let mut theme = base;
        let Some(table) = palette_paths()
            .into_iter()
            .find_map(|path| std::fs::read_to_string(path).ok())
            .and_then(|text| text.parse::<toml::Table>().ok())
        else {
            return theme;
        };
        let color = |key: &str| table.get(key).and_then(|v| v.as_str()).and_then(parse_hex);
        let mut set = |slot: &mut Hsla, keys: &[&str]| {
            if let Some(c) = keys.iter().find_map(|k| color(k)) {
                *slot = c;
                theme.from_omarchy = true;
            }
        };
        set(&mut theme.background, &["background"]);
        set(&mut theme.panel, &["background"]);
        set(&mut theme.surface, &["lighter_background", "selection"]);
        set(&mut theme.foreground, &["foreground"]);
        set(&mut theme.accent, &["accent", "blue"]);
        set(&mut theme.selection, &["selection"]);
        set(&mut theme.warning, &["yellow"]);
        set(&mut theme.urgent, &["red"]);
        set(&mut theme.ok, &["green"]);
        // Token colours from the same palette's ANSI names.
        let mut syntax = theme.syntax;
        let tint = |slot: &mut Hsla, keys: &[&str]| {
            if let Some(c) = keys.iter().find_map(|k| color(k)) {
                *slot = c;
            }
        };
        tint(&mut syntax.keyword, &["magenta"]);
        tint(&mut syntax.string, &["green"]);
        tint(&mut syntax.number, &["yellow"]);
        tint(&mut syntax.function, &["blue"]);
        tint(&mut syntax.kind, &["cyan"]);
        tint(&mut syntax.key, &["blue"]);
        tint(&mut syntax.heading, &["accent", "blue"]);
        tint(&mut syntax.link, &["accent", "blue"]);
        if let Some(fg) = color("foreground") {
            syntax.comment = Hsla { a: 0.62, ..fg };
        }
        theme.syntax = syntax;
        theme.dark = luminance(theme.background) < 0.2;
        theme
    }

    /// Foreground at a given emphasis, the plugin's way of muting text.
    ///
    /// Values from 0.4 up are text: they are lifted to the theme's
    /// `text_floor` so the faintest text still meets its contrast target
    /// (WCAG AA in the friendly themes). Values below 0.4 are hairlines and
    /// tinted fills, scaled by `line_boost`.
    pub fn fg(&self, alpha: f32) -> Hsla {
        let a = if alpha >= 0.4 {
            let floor = self.text_floor.max(0.4);
            floor + (alpha.min(1.0) - 0.4) / 0.6 * (1.0 - floor)
        } else {
            (alpha * self.line_boost).min(0.6)
        };
        Hsla {
            a,
            ..self.foreground
        }
    }

    /// Hairline borders and dividers.
    pub fn border(&self) -> Hsla {
        self.fg(if self.cards { 0.1 } else { 0.12 })
    }

    /// A corner radius: `base` is the plugin's size in px at 100 %.
    pub fn round(&self, base: f32) -> Rems {
        rems(base * self.radius / crate::zoom::BASE_REM)
    }

    /// Padding scaled by the theme's density.
    pub fn space(&self, base: f32) -> Rems {
        rems(base * self.density / crate::zoom::BASE_REM)
    }
}

fn palette_paths() -> Vec<PathBuf> {
    let Some(home) = std::env::var_os("HOME").map(PathBuf::from) else {
        return Vec::new();
    };
    vec![
        home.join(".local/state/omarchy/current/theme/colors.toml"),
        home.join(".config/omarchy/current/theme/colors.toml"),
    ]
}

fn parse_hex(value: &str) -> Option<Hsla> {
    let hex = value.trim().strip_prefix('#')?;
    if hex.len() != 6 {
        return None;
    }
    let n = u32::from_str_radix(hex, 16).ok()?;
    Some(rgb(n).into())
}

/// WCAG 2.x relative luminance of an opaque color.
pub fn luminance(color: Hsla) -> f32 {
    let rgba = color.to_rgb();
    let lin = |c: f32| {
        if c <= 0.039_28 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * lin(rgba.r) + 0.7152 * lin(rgba.g) + 0.0722 * lin(rgba.b)
}

/// `top` (possibly translucent) composited over an opaque `bottom`.
#[cfg(test)]
pub fn over(top: Hsla, bottom: Hsla) -> Hsla {
    let (t, b) = (top.to_rgb(), bottom.to_rgb());
    let mix = |x: f32, y: f32| x * t.a + y * (1.0 - t.a);
    gpui::Rgba {
        r: mix(t.r, b.r),
        g: mix(t.g, b.g),
        b: mix(t.b, b.b),
        a: 1.0,
    }
    .into()
}

/// WCAG contrast ratio of `text` (alpha composited) on an opaque `bg`.
#[cfg(test)]
pub fn contrast(text: Hsla, bg: Hsla) -> f32 {
    let (a, b) = (luminance(over(text, bg)), luminance(bg));
    let (hi, lo) = if a > b { (a, b) } else { (b, a) };
    (hi + 0.05) / (lo + 0.05)
}

#[cfg(test)]
mod tests {
    use super::*;

    const FONTS: Fonts = Fonts {
        mono: "DejaVu Sans Mono",
        ui_override: None,
    };

    #[test]
    fn parses_hex() {
        assert!(parse_hex("#060B1E").is_some());
        assert!(parse_hex("060B1E").is_none());
        assert!(parse_hex("#fff").is_none());
    }

    #[test]
    fn ids_round_trip_and_old_names_map() {
        for id in ThemeId::ALL {
            assert_eq!(ThemeId::parse(id.id()), Some(id));
        }
        assert_eq!(ThemeId::parse("omarchy"), Some(ThemeId::Terminal));
        assert_eq!(ThemeId::parse("auto"), Some(ThemeId::System));
        assert_eq!(ThemeId::parse("light"), Some(ThemeId::Daylight));
        assert_eq!(ThemeId::parse("dark"), Some(ThemeId::Nightfall));
        assert_eq!(ThemeId::parse("Dark "), Some(ThemeId::Nightfall));
        assert_eq!(ThemeId::parse("neon"), None);
    }

    #[test]
    fn contrast_math_matches_wcag() {
        let black: Hsla = rgb(0x000000).into();
        let white: Hsla = rgb(0xffffff).into();
        assert!((contrast(black, white) - 21.0).abs() < 0.01);
        assert!((contrast(white, white) - 1.0).abs() < 0.001);
        // #767676 on white is the classic 4.54:1.
        let grey: Hsla = rgb(0x767676).into();
        assert!((contrast(grey, white) - 4.54).abs() < 0.02);
    }

    /// Every bundled palette (not Terminal, whose palette may come from
    /// Omarchy) meets WCAG AA for body text, including the faintest text
    /// the app draws, on every surface text sits on. High contrast meets
    /// AAA (7:1) for regular and muted text.
    #[test]
    fn friendly_themes_meet_wcag_aa() {
        let mut report = Vec::new();
        for os_dark in [false, true] {
            for id in ThemeId::ALL {
                if id == ThemeId::Terminal {
                    continue;
                }
                let t = Theme::resolve(id, os_dark, FONTS);
                let surfaces = [
                    ("background", t.background),
                    ("panel", t.panel),
                    ("surface", t.surface),
                    ("selection", t.selection),
                ];
                let body = if id == ThemeId::Contrast { 7.0 } else { 4.5 };
                for (sname, bg) in surfaces {
                    let checks = [
                        ("foreground", t.foreground, body),
                        ("muted fg(0.55)", t.fg(0.55), body),
                        ("faint fg(0.4)", t.fg(0.4), 4.5),
                        ("accent", t.accent, 4.5),
                        ("ok", t.ok, 4.5),
                        ("warning", t.warning, 4.5),
                        ("urgent", t.urgent, 4.5),
                        ("keyword", t.syntax.keyword, 4.5),
                        ("string", t.syntax.string, 4.5),
                        ("comment", t.syntax.comment, 4.5),
                        ("number", t.syntax.number, 4.5),
                        ("function", t.syntax.function, 4.5),
                        ("type", t.syntax.kind, 4.5),
                        ("key", t.syntax.key, 4.5),
                        ("heading", t.syntax.heading, 4.5),
                        ("link", t.syntax.link, 4.5),
                    ];
                    for (name, color, min) in checks {
                        let ratio = contrast(color, bg);
                        if ratio < min {
                            report.push(format!(
                                "{id:?} (os_dark={os_dark}) {name} on {sname}: {ratio:.2} < {min}"
                            ));
                        }
                    }
                }
                // Non-text: the focus/selection accent against the page (1.4.11).
                assert!(contrast(t.accent, t.background) >= 3.0);
            }
        }
        assert!(report.is_empty(), "{}", report.join("\n"));
    }

    /// `cargo test contrast_table -- --ignored --nocapture` prints the
    /// minimum ratio of each text role over all surfaces, per theme.
    #[test]
    #[ignore]
    fn contrast_table() {
        println!("| Theme | Body | Muted | Faintest | Accent | OK | Warning | Error |");
        println!("| --- | --- | --- | --- | --- | --- | --- | --- |");
        for (id, os_dark) in [
            (ThemeId::Daylight, false),
            (ThemeId::Nightfall, true),
            (ThemeId::Porthole, true),
            (ThemeId::Paper, false),
            (ThemeId::Contrast, false),
            (ThemeId::Contrast, true),
            (ThemeId::Terminal, true),
        ] {
            let t = Theme::resolve(id, os_dark, FONTS);
            let surfaces = [t.background, t.panel, t.surface, t.selection];
            let min = |c: Hsla| {
                surfaces
                    .iter()
                    .map(|s| contrast(c, *s))
                    .fold(f32::MAX, f32::min)
            };
            println!(
                "| {id:?}{} | {:.1} | {:.1} | {:.1} | {:.1} | {:.1} | {:.1} | {:.1} |",
                if id == ThemeId::Contrast {
                    if os_dark { " dark" } else { " light" }
                } else {
                    ""
                },
                min(t.foreground),
                min(t.fg(0.55)),
                min(t.fg(0.4)),
                min(t.accent),
                min(t.ok),
                min(t.warning),
                min(t.urgent)
            );
        }
    }

    #[test]
    fn system_follows_the_os_and_terminal_is_monospace() {
        let light = Theme::resolve(ThemeId::System, false, FONTS);
        let dark = Theme::resolve(ThemeId::System, true, FONTS);
        assert_eq!(light.id, ThemeId::System);
        assert!(!light.dark && dark.dark);
        assert_eq!(light.ui, INTER);
        assert_eq!(Theme::resolve(ThemeId::Porthole, false, FONTS).ui, PLEX);
        let term = Theme::resolve(ThemeId::Terminal, true, FONTS);
        assert_eq!(term.ui, FONTS.mono);
        assert_eq!(term.mono, FONTS.mono);
        // Terminal keeps the plugin's text alphas and 2 px corners.
        assert!((term.fg(0.55).a - 0.55).abs() < 1e-6);
        assert!((term.radius - 1.0).abs() < 1e-6);
        // Every theme keeps monospace for code.
        for id in ThemeId::ALL {
            assert_eq!(Theme::resolve(id, true, FONTS).mono, FONTS.mono);
        }
    }

    #[test]
    fn ui_font_override_applies_everywhere() {
        let fonts = Fonts {
            mono: "DejaVu Sans Mono",
            ui_override: Some("Noto Sans"),
        };
        assert_eq!(Theme::resolve(ThemeId::Paper, false, fonts).ui, "Noto Sans");
        assert_eq!(
            Theme::resolve(ThemeId::Paper, false, fonts).mono,
            "DejaVu Sans Mono"
        );
    }

    #[test]
    fn text_alphas_are_lifted_to_the_floor() {
        let t = Theme::resolve(ThemeId::Daylight, false, FONTS);
        assert!((t.fg(0.4).a - t.text_floor).abs() < 1e-6);
        assert!((t.fg(1.0).a - 1.0).abs() < 1e-6);
        assert!(t.fg(0.55).a > t.fg(0.4).a);
        assert!((t.fg(0.1).a - 0.1).abs() < 1e-6);
    }
}
