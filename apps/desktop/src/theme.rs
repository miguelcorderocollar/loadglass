//! Colors: the Omarchy palette when present, else a light or dark default
//! that follows the OS appearance (Settings → Theme can pin one).
//!
//! Omarchy writes the current theme's palette to
//! `~/.local/state/omarchy/current/theme/colors.toml` (older installs:
//! `~/.config/omarchy/current/theme/colors.toml`). Only plain `#rrggbb`
//! values are read; anything else falls back to the default.

use crate::settings::ThemeMode;
use gpui::{Hsla, rgb};
use std::path::PathBuf;

#[derive(Clone, Copy, Debug)]
pub struct Theme {
    pub background: Hsla,
    pub surface: Hsla,
    pub foreground: Hsla,
    pub accent: Hsla,
    pub selection: Hsla,
    pub muted: Hsla,
    pub warning: Hsla,
    pub urgent: Hsla,
    pub ok: Hsla,
    pub from_omarchy: bool,
}

impl Theme {
    pub fn dark_default() -> Self {
        Theme {
            background: rgb(0x0f1115).into(),
            surface: rgb(0x1a1d24).into(),
            foreground: rgb(0xd8dee9).into(),
            accent: rgb(0x7d82d9).into(),
            selection: rgb(0x262b3a).into(),
            muted: rgb(0x7a8296).into(),
            warning: rgb(0xe9bb4f).into(),
            urgent: rgb(0xed5b5a).into(),
            ok: rgb(0x8fbf7f).into(),
            from_omarchy: false,
        }
    }

    pub fn light_default() -> Self {
        Theme {
            background: rgb(0xf7f7f5).into(),
            surface: rgb(0xe6e7ec).into(),
            foreground: rgb(0x1f2330).into(),
            accent: rgb(0x4b55c8).into(),
            selection: rgb(0xdfe2f5).into(),
            muted: rgb(0x6b7280).into(),
            warning: rgb(0x9a6700).into(),
            urgent: rgb(0xc4302b).into(),
            ok: rgb(0x2f7d32).into(),
            from_omarchy: false,
        }
    }

    /// The palette for a Settings mode and the OS appearance.
    pub fn resolve(mode: ThemeMode, os_dark: bool) -> Self {
        let fallback = if os_dark {
            Self::dark_default()
        } else {
            Self::light_default()
        };
        match mode {
            ThemeMode::Light => Self::light_default(),
            ThemeMode::Dark => Self::dark_default(),
            ThemeMode::Omarchy => Self::load_omarchy(Self::dark_default()),
            ThemeMode::Auto => Self::load_omarchy(fallback),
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
        set(&mut theme.surface, &["lighter_background", "selection"]);
        set(&mut theme.foreground, &["foreground"]);
        set(&mut theme.accent, &["accent", "blue"]);
        set(&mut theme.selection, &["selection"]);
        set(&mut theme.muted, &["muted", "dark_foreground"]);
        set(&mut theme.warning, &["yellow"]);
        set(&mut theme.urgent, &["red"]);
        set(&mut theme.ok, &["green"]);
        theme
    }

    /// Foreground at reduced opacity, the plugin's way of muting text.
    pub fn fg(&self, alpha: f32) -> Hsla {
        let mut c = self.foreground;
        c.a = alpha;
        c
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

#[cfg(test)]
mod tests {
    #[test]
    fn parses_hex() {
        assert!(super::parse_hex("#060B1E").is_some());
        assert!(super::parse_hex("060B1E").is_none());
        assert!(super::parse_hex("#fff").is_none());
    }
}
