//! Desktop settings, kept in `$XDG_CONFIG_HOME/loadglass/desktop.toml`
//! (`~/.config/...` when unset). Before the first save it reads the
//! pre-rename `skills-mcp-visualizer/desktop.toml` instead. The read is bounded and tolerant: a bad
//! value falls back to its default without discarding the rest, and an
//! unreadable file means defaults. Writes go through a temp file + rename.

use crate::model::{Kind, Owner};
use crate::theme::ThemeId;
use crate::zoom;
use std::io::Read;
use std::path::PathBuf;

/// Larger files are ignored (the real one is a few hundred bytes).
const MAX_BYTES: u64 = 64 * 1024;
/// Remembered search text is capped like the plugin's.
const MAX_QUERY: usize = 200;

/// Browse state restored on launch when `remember` is on.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Saved {
    pub kind: Option<Kind>,
    pub owner: Option<Owner>,
    pub client: Option<String>,
    pub query: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub zoom: f32,
    pub default_kind: Kind,
    pub default_owner: Owner,
    pub remember: bool,
    /// Saved by id; the pre-registry `omarchy` reads as Terminal.
    pub theme: ThemeId,
    /// `""` follows LANG / LC_MESSAGES; else a catalog code.
    pub language: String,
    /// The first-run welcome was finished or skipped. Files written before
    /// it existed read as `false`, so the welcome shows once after updating.
    pub welcome_seen: bool,
    /// Keycaps on buttons and the key line under the panes. Off by default: the app
    /// is for people who click; Settings → Keyboard turns them on.
    pub show_key_hints: bool,
    pub saved: Saved,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            zoom: zoom::DEFAULT,
            default_kind: Kind::Skill,
            default_owner: Owner::Mine,
            remember: false,
            theme: ThemeId::System,
            language: String::new(),
            welcome_seen: false,
            show_key_hints: false,
            saved: Saved::default(),
        }
    }
}

pub fn path() -> Option<PathBuf> {
    Some(config_dir()?.join("loadglass").join("desktop.toml"))
}

/// `$XDG_CONFIG_HOME/skills-mcp-visualizer/desktop.toml`, the pre-rename location.
fn legacy_path() -> Option<PathBuf> {
    Some(
        config_dir()?
            .join("skills-mcp-visualizer")
            .join("desktop.toml"),
    )
}

fn config_dir() -> Option<PathBuf> {
    std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| {
            std::env::var_os("HOME")
                .map(PathBuf::from)
                .filter(|p| p.is_absolute())
                .map(|home| home.join(".config"))
        })
}

fn is_client_id(value: &str) -> bool {
    (1..=64).contains(&value.len())
        && value
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

impl Settings {
    pub fn load() -> Self {
        let Some(path) = path() else {
            return Self::default();
        };
        // Until the first save under the new name, read the settings written
        // before the Loadglass rename (ADR-020).
        let file = std::fs::File::open(&path)
            .or_else(|_| std::fs::File::open(legacy_path().ok_or(std::io::ErrorKind::NotFound)?));
        let Ok(file) = file else {
            return Self::default();
        };
        let mut text = String::new();
        if file.take(MAX_BYTES + 1).read_to_string(&mut text).is_err()
            || text.len() as u64 > MAX_BYTES
        {
            return Self::default();
        }
        Self::parse(&text)
    }

    /// Tolerant parse: unknown keys are ignored, bad values keep defaults.
    pub fn parse(text: &str) -> Self {
        let mut settings = Self::default();
        let Ok(table) = text.parse::<toml::Table>() else {
            return settings;
        };
        let str_of =
            |t: &toml::Table, key: &str| t.get(key).and_then(|v| v.as_str()).map(str::to_owned);
        if let Some(z) = table
            .get("zoom")
            .and_then(|v| v.as_float().or_else(|| v.as_integer().map(|i| i as f64)))
        {
            settings.zoom = zoom::clamp(z as f32);
        }
        if let Some(kind) = str_of(&table, "default_kind").and_then(|v| Kind::parse(&v)) {
            settings.default_kind = kind;
        }
        if let Some(owner) = str_of(&table, "default_owner").and_then(|v| Owner::parse(&v)) {
            settings.default_owner = owner;
        }
        if let Some(remember) = table.get("remember").and_then(|v| v.as_bool()) {
            settings.remember = remember;
        }
        if let Some(theme) = str_of(&table, "theme").and_then(|v| ThemeId::parse(&v)) {
            settings.theme = theme;
        }
        if let Some(language) = str_of(&table, "language") {
            let language = language.trim();
            if language.is_empty() || language == "auto" {
                settings.language = String::new();
            } else if crate::i18n::LANGUAGES.contains(&language) {
                settings.language = language.to_owned();
            }
        }
        if let Some(seen) = table.get("welcome_seen").and_then(|v| v.as_bool()) {
            settings.welcome_seen = seen;
        }
        if let Some(hints) = table.get("show_key_hints").and_then(|v| v.as_bool()) {
            settings.show_key_hints = hints;
        }
        if let Some(saved) = table.get("saved").and_then(|v| v.as_table()) {
            settings.saved.kind = str_of(saved, "kind").and_then(|v| Kind::parse(&v));
            settings.saved.owner = str_of(saved, "owner").and_then(|v| Owner::parse(&v));
            settings.saved.client = str_of(saved, "client").filter(|c| is_client_id(c));
            settings.saved.query = str_of(saved, "query")
                .map(|q| {
                    q.chars()
                        .filter(|c| !c.is_control())
                        .take(MAX_QUERY)
                        .collect()
                })
                .unwrap_or_default();
        }
        settings
    }

    pub fn to_toml(&self) -> String {
        let mut root = toml::Table::new();
        root.insert(
            "zoom".into(),
            toml::Value::Float(f64::from(zoom::percent(self.zoom)) / 100.0),
        );
        root.insert("default_kind".into(), self.default_kind.id().into());
        root.insert("default_owner".into(), self.default_owner.id().into());
        root.insert("remember".into(), self.remember.into());
        root.insert("theme".into(), self.theme.id().into());
        root.insert(
            "language".into(),
            if self.language.is_empty() {
                "auto".to_owned()
            } else {
                self.language.clone()
            }
            .into(),
        );
        root.insert("welcome_seen".into(), self.welcome_seen.into());
        root.insert("show_key_hints".into(), self.show_key_hints.into());
        if self.remember {
            let mut saved = toml::Table::new();
            if let Some(kind) = self.saved.kind {
                saved.insert("kind".into(), kind.id().into());
            }
            if let Some(owner) = self.saved.owner {
                saved.insert("owner".into(), owner.id().into());
            }
            if let Some(client) = &self.saved.client {
                saved.insert("client".into(), client.clone().into());
            }
            if !self.saved.query.is_empty() {
                saved.insert("query".into(), self.saved.query.clone().into());
            }
            root.insert("saved".into(), saved.into());
        }
        format!(
            "# Loadglass desktop settings. Edited by the app; safe to delete.\n{}",
            toml::to_string(&root).unwrap_or_default()
        )
    }

    pub fn save(&self) -> Result<PathBuf, String> {
        let path = path().ok_or_else(|| crate::i18n::t("desktop.settingsNoHome"))?;
        let dir = path
            .parent()
            .ok_or_else(|| crate::i18n::t("desktop.settingsNoParent"))?;
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        let temp = dir.join(".desktop.toml.tmp");
        std::fs::write(&temp, self.to_toml()).map_err(|e| format!("{}: {e}", temp.display()))?;
        std::fs::rename(&temp, &path).map_err(|e| format!("{}: {e}", path.display()))?;
        Ok(path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_or_broken_files_give_defaults() {
        assert_eq!(Settings::parse(""), Settings::default());
        assert_eq!(Settings::parse("this is = = not toml"), Settings::default());
    }

    #[test]
    fn bad_values_fall_back_one_by_one() {
        let s = Settings::parse(
            "zoom = 9.5\ndefault_kind = \"nope\"\ndefault_owner = \"plugins\"\n\
             remember = \"yes\"\ntheme = \"light\"\nlanguage = \"xx\"\nextra = 1\n",
        );
        assert_eq!(s.zoom, zoom::MAX);
        assert_eq!(s.default_kind, Kind::Skill);
        assert_eq!(s.default_owner, Owner::Plugin);
        assert!(!s.remember);
        assert_eq!(s.theme, ThemeId::Daylight);
        assert_eq!(s.language, "");
        assert_eq!(Settings::parse("zoom = 1").zoom, 1.0);
    }

    #[test]
    fn round_trips() {
        let s = Settings {
            zoom: 1.3,
            default_kind: Kind::Mcp,
            default_owner: Owner::All,
            remember: true,
            theme: ThemeId::Porthole,
            language: "pt-BR".into(),
            welcome_seen: true,
            show_key_hints: true,
            saved: Saved {
                kind: Some(Kind::Plugin),
                owner: Some(Owner::Harness),
                client: Some("codex".into()),
                query: "git hub".into(),
            },
        };
        assert_eq!(Settings::parse(&s.to_toml()), s);
    }

    #[test]
    fn theme_values_from_before_the_registry_still_load() {
        for (old, id) in [
            ("auto", ThemeId::System),
            ("omarchy", ThemeId::Terminal),
            ("light", ThemeId::Daylight),
            ("dark", ThemeId::Nightfall),
            ("paper", ThemeId::Paper),
            ("bogus", ThemeId::System),
        ] {
            assert_eq!(Settings::parse(&format!("theme = \"{old}\"\n")).theme, id);
        }
        let s = Settings {
            theme: ThemeId::Terminal,
            ..Settings::default()
        };
        assert!(s.to_toml().contains("theme = \"terminal\""));
    }

    #[test]
    fn welcome_seen_defaults_off_for_older_files() {
        // A file from before the welcome existed: the welcome shows once.
        let old = Settings::parse("zoom = 1.2\ntheme = \"paper\"\n");
        assert!(!old.welcome_seen);
        assert_eq!(old.theme, ThemeId::Paper);
        assert!(!Settings::parse("welcome_seen = \"yes\"\n").welcome_seen);
        let seen = Settings {
            welcome_seen: true,
            ..Settings::default()
        };
        assert!(seen.to_toml().contains("welcome_seen = true"));
        assert!(Settings::parse(&seen.to_toml()).welcome_seen);
    }

    #[test]
    fn key_hints_default_off() {
        assert!(!Settings::default().show_key_hints);
        assert!(!Settings::parse("zoom = 1.2\n").show_key_hints);
        assert!(!Settings::parse("show_key_hints = 1\n").show_key_hints);
        assert!(Settings::parse("show_key_hints = true\n").show_key_hints);
    }

    #[test]
    fn saved_values_are_sanitized() {
        let s = Settings::parse("[saved]\nclient = \"../etc\"\nquery = \"a\\u0007b\"\n");
        assert_eq!(s.saved.client, None);
        assert_eq!(s.saved.query, "ab");
        // Forgetting browse state drops it from the file.
        let mut s = Settings::default();
        s.saved.query = "x".into();
        assert!(!s.to_toml().contains("[saved]"));
    }
}
