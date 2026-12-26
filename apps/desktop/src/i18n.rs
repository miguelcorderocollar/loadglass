//! Strings: the Omarchy plugin's catalogs (`apps/omarchy/i18n/*.json`),
//! embedded at build time. Same rules as the shell's `Translations`:
//! a missing string falls back from the region (`pt-BR`) to the base
//! language (`pt`), then English, then the key; plural entries are objects
//! keyed by CLDR category and pick their form by the layer's language
//! (`Plural.js`, the subset these catalogs need).
//!
//! Strings only the desktop app uses live in `apps/desktop/i18n/*.json`,
//! one catalog per language, merged over the plugin's.
//! Placeholders are Qt-style `%1`, `%2`, filled by [`fill`].

use serde_json::{Map, Value};
use std::sync::{Arc, OnceLock, RwLock};

macro_rules! catalog {
    ($code:literal) => {
        (
            $code,
            include_str!(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../omarchy/i18n/",
                $code,
                ".json"
            )),
        )
    };
}

const CATALOGS: [(&str, &str); 9] = [
    catalog!("en"),
    catalog!("de"),
    catalog!("es"),
    catalog!("fr"),
    catalog!("it"),
    catalog!("ja"),
    catalog!("ko"),
    catalog!("pt-BR"),
    catalog!("zh-CN"),
];

macro_rules! desktop_catalog {
    ($code:literal) => {
        (
            $code,
            include_str!(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/i18n/",
                $code,
                ".json"
            )),
        )
    };
}

/// Desktop-only strings that are translated (`apps/desktop/i18n/*.json`,
/// same language set as the plugin). Merged into each language's layer.
const DESKTOP_CATALOGS: [(&str, &str); 9] = [
    desktop_catalog!("en"),
    desktop_catalog!("de"),
    desktop_catalog!("es"),
    desktop_catalog!("fr"),
    desktop_catalog!("it"),
    desktop_catalog!("ja"),
    desktop_catalog!("ko"),
    desktop_catalog!("pt-BR"),
    desktop_catalog!("zh-CN"),
];

/// Language codes with a catalog, for the Settings sheet.
pub const LANGUAGES: [&str; 9] = ["en", "de", "es", "fr", "it", "ja", "ko", "pt-BR", "zh-CN"];

#[derive(Debug)]
struct Layer {
    code: String,
    strings: Map<String, Value>,
}

#[derive(Debug)]
pub struct Strings {
    pub language: String,
    /// Most specific first: language, base language, English.
    layers: Vec<Layer>,
}

fn parse(code: &str) -> Option<Layer> {
    let object = |raw: &str| match serde_json::from_str::<Value>(raw) {
        Ok(Value::Object(map)) => map,
        _ => Map::new(),
    };
    let raw = CATALOGS.iter().find(|(c, _)| *c == code)?.1;
    let mut strings = object(raw);
    if let Some((_, desktop)) = DESKTOP_CATALOGS.iter().find(|(c, _)| *c == code) {
        strings.extend(object(desktop));
    }
    Some(Layer {
        code: code.to_owned(),
        strings,
    })
}

impl Strings {
    pub fn new(language: &str) -> Self {
        let language = resolve(language);
        let base = language.split('-').next().unwrap_or("en").to_owned();
        let mut layers = Vec::new();
        for code in [language.as_str(), base.as_str(), "en"] {
            if layers.iter().any(|l: &Layer| l.code == code) {
                continue;
            }
            if let Some(layer) = parse(code) {
                layers.push(layer);
            }
        }
        Strings { language, layers }
    }

    pub fn t(&self, key: &str) -> String {
        for layer in &self.layers {
            match layer.strings.get(key) {
                Some(Value::String(s)) if !s.is_empty() => return s.clone(),
                Some(Value::Object(forms)) => {
                    if let Some(Value::String(s)) = forms.get("other") {
                        if !s.is_empty() {
                            return s.clone();
                        }
                    }
                }
                _ => {}
            }
        }
        key.to_owned()
    }

    /// The plural form for `count`, by the rules of the layer that has it.
    pub fn tn(&self, key: &str, count: usize) -> String {
        for layer in &self.layers {
            match layer.strings.get(key) {
                Some(Value::String(s)) if !s.is_empty() => return s.clone(),
                Some(Value::Object(forms)) => {
                    let category = plural_category(&layer.code, count);
                    let form = forms
                        .get(category)
                        .or_else(|| forms.get("other"))
                        .and_then(Value::as_str)
                        .filter(|s| !s.is_empty());
                    if let Some(form) = form {
                        return form.to_owned();
                    }
                }
                _ => {}
            }
        }
        self.t(key)
    }
}

/// The catalog to use for a requested code: exact (`pt-BR`), else the
/// first catalog with the same base language (`pt` → `pt-BR`, `zh-TW` →
/// `zh-CN`), else English.
pub fn resolve(code: &str) -> String {
    let code = normalize(code);
    if LANGUAGES.contains(&code.as_str()) {
        return code;
    }
    let base = code.split('-').next().unwrap_or_default();
    LANGUAGES
        .iter()
        .find(|l| l.split('-').next() == Some(base))
        .map_or_else(|| "en".to_owned(), |l| (*l).to_owned())
}

/// `es_ES.UTF-8` → `es-ES`, `zh_cn` → `zh-CN`, `C`/`POSIX` → `en`.
pub fn normalize(raw: &str) -> String {
    let raw = raw.split(['.', '@']).next().unwrap_or_default().trim();
    if raw.is_empty() || raw == "C" || raw == "POSIX" {
        return "en".into();
    }
    let mut parts = raw.split(['_', '-']);
    let lang = parts.next().unwrap_or_default().to_lowercase();
    match parts.next() {
        Some(region) if !region.is_empty() => format!("{lang}-{}", region.to_uppercase()),
        _ => lang,
    }
}

/// Language from the environment, POSIX order: LC_ALL, LC_MESSAGES, LANG
/// (LANGUAGE lists preferences; its first entry wins when set).
pub fn detect() -> String {
    let get = |key: &str| std::env::var(key).ok().filter(|v| !v.trim().is_empty());
    let raw = get("LANGUAGE")
        .and_then(|v| v.split(':').next().map(str::to_owned))
        .or_else(|| get("LC_ALL"))
        .or_else(|| get("LC_MESSAGES"))
        .or_else(|| get("LANG"))
        .unwrap_or_else(|| "en".into());
    resolve(&raw)
}

/// CLDR cardinal category for whole counts, as the shell's `Plural.js`
/// computes it for the catalogs shipped here.
pub fn plural_category(code: &str, count: usize) -> &'static str {
    let n = count;
    let millions = n != 0 && n % 1_000_000 == 0;
    match code {
        "ja" | "ko" | "zh-CN" | "zh-TW" => "other",
        "fr" | "pt-BR" => {
            if n <= 1 {
                "one"
            } else if millions {
                "many"
            } else {
                "other"
            }
        }
        "it" | "pt" | "ca" | "es-MX" => {
            if n == 1 {
                "one"
            } else if millions {
                "many"
            } else {
                "other"
            }
        }
        _ => {
            if n == 1 {
                "one"
            } else {
                "other"
            }
        }
    }
}

/// Qt-style placeholders: `%1` is `args[0]`, `%2` is `args[1]`, …
pub fn fill(template: &str, args: &[&str]) -> String {
    let mut out = String::with_capacity(template.len());
    let mut chars = template.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '%' {
            if let Some(d) = chars.peek().and_then(|d| d.to_digit(10)) {
                if d >= 1 && (d as usize) <= args.len() {
                    chars.next();
                    out.push_str(args[d as usize - 1]);
                    continue;
                }
            }
        }
        out.push(c);
    }
    out
}

fn current() -> &'static RwLock<Arc<Strings>> {
    static CURRENT: OnceLock<RwLock<Arc<Strings>>> = OnceLock::new();
    CURRENT.get_or_init(|| RwLock::new(Arc::new(Strings::new(&detect()))))
}

/// Switch the UI language; `""` or `auto` follows the environment.
pub fn set_language(code: &str) {
    let code = if code.is_empty() || code == "auto" {
        detect()
    } else {
        code.to_owned()
    };
    if let Ok(mut slot) = current().write() {
        *slot = Arc::new(Strings::new(&code));
    }
}

pub fn strings() -> Arc<Strings> {
    current()
        .read()
        .map(|s| s.clone())
        .unwrap_or_else(|_| Arc::new(Strings::new("en")))
}

pub fn language() -> String {
    strings().language.clone()
}

pub fn t(key: &str) -> String {
    strings().t(key)
}

/// `t(key)` with `%1`, `%2`, … filled.
pub fn tf(key: &str, args: &[&str]) -> String {
    fill(&t(key), args)
}

/// The plural form for `count`, with `%1` = the count and `%2…` = `rest`.
pub fn tn(key: &str, count: usize, rest: &[&str]) -> String {
    let number = count.to_string();
    let mut args = vec![number.as_str()];
    args.extend_from_slice(rest);
    fill(&strings().tn(key, count), &args)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_catalog_parses() {
        for (code, _) in CATALOGS {
            let layer = parse(code).expect("known code");
            assert!(layer.strings.len() > 100, "{code} looks empty");
        }
    }

    #[test]
    fn desktop_catalogs_match_english() {
        let keys = |raw: &str| -> Vec<String> {
            let Ok(Value::Object(map)) = serde_json::from_str::<Value>(raw) else {
                panic!("desktop catalog is not an object");
            };
            let mut keys: Vec<String> = map.keys().cloned().collect();
            keys.sort();
            keys
        };
        let english = keys(DESKTOP_CATALOGS[0].1);
        assert!(english.iter().any(|k| k == "desktop.theme.paper"));
        for (code, raw) in DESKTOP_CATALOGS {
            assert_eq!(keys(raw), english, "{code} has different keys");
            assert!(LANGUAGES.contains(&code));
        }
        for id in crate::theme::ThemeId::ALL {
            assert!(english.contains(&id.label_key()), "{id:?} label");
            assert!(english.contains(&id.hint_key()), "{id:?} hint");
        }
        assert_eq!(
            Strings::new("es").t("desktop.theme.contrast"),
            "Alto contraste"
        );
        assert_eq!(Strings::new("en").t("desktop.theme.auto"), "System");
    }

    #[test]
    fn normalizes_and_resolves_locale_names() {
        assert_eq!(normalize("es_ES.UTF-8"), "es-ES");
        assert_eq!(normalize("C"), "en");
        assert_eq!(normalize("de_DE@euro"), "de-DE");
        assert_eq!(resolve("es-ES"), "es");
        assert_eq!(resolve("pt_BR.UTF-8"), "pt-BR");
        assert_eq!(resolve("pt-PT"), "pt-BR");
        assert_eq!(resolve("zh_TW"), "zh-CN");
        assert_eq!(resolve("nl_NL"), "en");
    }

    #[test]
    fn falls_back_region_base_english_key() {
        let es = Strings::new("es-AR");
        assert_eq!(es.language, "es");
        assert_eq!(es.t("owner.tab.all"), "Todo");
        assert_eq!(es.t("header.rescan"), "Reescanear");
        let en = Strings::new("en");
        assert_eq!(en.t("header.rescan"), "Rescan");
        // Desktop-only strings, then the key itself.
        assert_eq!(en.t("desktop.zoom"), "Zoom %1%");
        assert_eq!(en.t("no.such.key"), "no.such.key");
        // A key missing from a translation falls back to English.
        let mut de = Strings::new("de");
        de.layers[0].strings.remove("header.rescan");
        assert_eq!(de.t("header.rescan"), "Rescan");
    }

    #[test]
    fn plural_rules_follow_plural_js() {
        assert_eq!(plural_category("en", 1), "one");
        assert_eq!(plural_category("en", 0), "other");
        assert_eq!(plural_category("fr", 0), "one");
        assert_eq!(plural_category("fr", 1_000_000), "many");
        assert_eq!(plural_category("pt-BR", 1), "one");
        assert_eq!(plural_category("it", 0), "other");
        assert_eq!(plural_category("ja", 1), "other");
        let en = Strings::new("en");
        assert_eq!(fill(&en.tn("count.skill", 1), &["1"]), "1 skill");
        assert_eq!(fill(&en.tn("count.skill", 3), &["3"]), "3 skills");
        // fr: 0 is singular.
        let fr = Strings::new("fr");
        assert_eq!(fr.tn("count.skill", 0), fr.tn("count.skill", 1));
        // A missing category falls back to "other".
        let ja = Strings::new("ja");
        assert!(!ja.tn("count.skill", 1).is_empty());
    }

    /// Every catalog key the desktop source names: the literal argument of
    /// `t(`, `tf(` or `tn(`, the labels in `keymap.rs`, and any other
    /// key-shaped literal in a catalog namespace (`detail.`, `menu.`, …), so
    /// a key kept in a table or tuple before it reaches `t()` is checked too.
    fn keys_in_source() -> std::collections::BTreeSet<(String, String)> {
        fn walk(dir: &std::path::Path, files: &mut Vec<std::path::PathBuf>) {
            for entry in std::fs::read_dir(dir).expect("src dir").flatten() {
                let path = entry.path();
                if path.is_dir() {
                    walk(&path, files);
                } else if path.extension().is_some_and(|e| e == "rs") {
                    files.push(path);
                }
            }
        }
        let is_key = |s: &str| {
            let mut parts = s.split('.');
            parts.next().is_some_and(|p| {
                p.chars().next().is_some_and(|c| c.is_ascii_lowercase())
                    && p.chars().all(|c| c.is_ascii_alphanumeric())
            }) && s.contains('.')
                && parts.all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_alphanumeric()))
        };
        // Namespaces the catalogs use; a literal in one of them is a key.
        let english = parse("en").expect("en");
        let namespaces: std::collections::BTreeSet<&str> = english
            .strings
            .keys()
            .map(String::as_str)
            .filter_map(|k| k.split('.').next())
            .collect();
        // File names such as `desktop.toml` share a namespace word.
        let file_name = |s: &str| {
            s.rsplit('.').next().is_some_and(|ext| {
                ["toml", "json", "svg", "png", "md", "desktop", "rs"].contains(&ext)
            })
        };
        let mut files = Vec::new();
        walk(
            &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
            &mut files,
        );
        let mut keys = std::collections::BTreeSet::new();
        for file in files {
            let text = std::fs::read_to_string(&file).expect("source");
            let name = file.display().to_string();
            if name.ends_with("i18n.rs") {
                continue; // its tests name made-up keys
            }
            let keymap = name.ends_with("keymap.rs");
            let mut at = 0;
            while let Some(found) = text[at..].find('"') {
                let start = at + found + 1;
                let Some(len) = text[start..].find('"') else {
                    break;
                };
                let literal = &text[start..start + len];
                at = start + len + 1;
                let before = text[..start - 1].trim_end_matches('&');
                let called = ["t(", "tf(", "tn("].iter().any(|call| {
                    before.ends_with(call)
                        && !before[..before.len() - call.len()]
                            .bytes()
                            .last()
                            .is_some_and(|b| b.is_ascii_alphanumeric() || b == b'_')
                });
                let namespaced = literal
                    .split('.')
                    .next()
                    .is_some_and(|ns| namespaces.contains(ns))
                    && !file_name(literal);
                if (called || keymap || namespaced) && is_key(literal) {
                    keys.insert((literal.to_owned(), name.clone()));
                }
            }
        }
        keys
    }

    #[test]
    fn every_key_the_source_uses_is_translated() {
        let english = parse("en").expect("en");
        let used = keys_in_source();
        assert!(
            used.iter().any(|(k, _)| k == "menu.openFolder"),
            "scanner finds keys"
        );
        let layers: Vec<Layer> = LANGUAGES.iter().filter_map(|code| parse(code)).collect();
        let mut missing = Vec::new();
        for (key, file) in &used {
            let file = file.rsplit("/src/").next().unwrap_or(file);
            if !english.strings.contains_key(key) {
                missing.push(format!("{key} ({file}): no English string"));
                continue;
            }
            for layer in &layers {
                if !layer.strings.contains_key(key) {
                    missing.push(format!("{key} ({file}): missing in {}", layer.code));
                }
            }
        }
        assert!(
            missing.is_empty(),
            "untranslated keys:\n{}",
            missing.join("\n")
        );
    }

    fn desktop_layers() -> Vec<(&'static str, Map<String, Value>)> {
        DESKTOP_CATALOGS
            .iter()
            .map(|(code, raw)| match serde_json::from_str::<Value>(raw) {
                Ok(Value::Object(map)) => (*code, map),
                _ => panic!("{code}: desktop catalog is not an object"),
            })
            .collect()
    }

    #[test]
    fn no_english_only_table_remains() {
        // Every desktop string lives in the nine catalogs; `t()` has no
        // English fallback table left to hide an untranslated key in.
        let source = include_str!("i18n.rs");
        let table = ["DESKTOP", "_EN"].concat();
        assert!(!source.contains(&table), "{table} is back");
        assert_eq!(
            Strings::new("de").t("desktop.no.such.key"),
            "desktop.no.such.key"
        );
        for key in [
            "desktop.planTitle",
            "desktop.step.rescan",
            "desktop.resultDone",
        ] {
            for code in LANGUAGES {
                let value = Strings::new(code).t(key);
                assert_ne!(value, key, "{code} lacks {key}");
            }
        }
    }

    #[test]
    fn desktop_translations_are_real_and_keep_placeholders() {
        let layers = desktop_layers();
        let english = &layers[0].1;
        let slots = |text: &str| {
            let mut found: Vec<String> = text
                .match_indices('%')
                .filter_map(|(at, _)| {
                    let digit = text[at + 1..].chars().next()?;
                    digit.is_ascii_digit().then(|| format!("%{digit}"))
                })
                .collect();
            found.sort();
            found
        };
        let mut problems = Vec::new();
        for (code, map) in layers.iter().skip(1) {
            for (key, value) in map {
                let Some(Value::String(translated)) = Some(value) else {
                    continue;
                };
                let Some(Value::String(original)) = english.get(key) else {
                    continue;
                };
                if slots(translated) != slots(original) {
                    problems.push(format!("{code} {key}: placeholders differ from English"));
                }
                // Short labels can be identical (`Zoom`, `Client`, `Link`);
                // a whole sentence left in English is a missed translation.
                if translated == original && original.split_whitespace().count() >= 3 {
                    problems.push(format!("{code} {key}: still English"));
                }
            }
        }
        assert!(problems.is_empty(), "{}", problems.join("\n"));
    }

    /// The flows the desktop shows errors from (scan, dry run, validation,
    /// effective reasons, settings) must not hold an English sentence of
    /// their own: it goes through `t()` and the catalogs. Log lines and
    /// matchers for the CLI's own English are listed here on purpose.
    #[test]
    fn no_english_sentences_in_ui_code() {
        const ALLOWED: &[&str] = &[
            "h  ←  Shift+Tab",
            "Ctrl+=  Ctrl+−  Ctrl+0",
            "$ loadglass manage {}",
            // Matchers for the CLI's own (English) messages.
            "`npx` was not found",
            "timed out",
            "network error",
            "could not read",
            // clap's errors from a CLI that predates `loadglass update`.
            "unrecognized subcommand",
            "unexpected argument",
            // A shell command to paste, not prose.
            "curl -fsSL https://raw.githubusercontent.com/miguelcorderocollar/loadglass/main/install.sh -o install.sh && sh install.sh",
            // The native language name, never translated.
            "Português (Brasil)",
            // Capability ids from the snapshot, not display text.
            "MCP servers",
            // Written into the settings file, not shown.
            "# Loadglass desktop settings. Edited by the app; safe to delete.\\n{}",
            // launchctl's own output label, matched and never shown.
            "last exit code",
            // Font family names.
            "IBM Plex Sans",
            "JetBrainsMono Nerd Font",
            "JetBrains Mono",
            "SF Mono",
            "Cascadia Mono",
            "DejaVu Sans Mono",
            "Liberation Mono",
        ];
        let mut files = Vec::new();
        fn walk(dir: &std::path::Path, files: &mut Vec<std::path::PathBuf>) {
            for entry in std::fs::read_dir(dir).expect("src dir").flatten() {
                let path = entry.path();
                if path.is_dir() {
                    walk(&path, files);
                } else if path.extension().is_some_and(|e| e == "rs") {
                    files.push(path);
                }
            }
        }
        walk(
            &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
            &mut files,
        );
        let mut found = Vec::new();
        for file in files {
            let name = file.display().to_string();
            // This file and `tests.rs` name English in tests; `main.rs` is
            // the command line (stderr), `fixture.rs` is demo data.
            if ["i18n.rs", "main.rs", "fixture.rs", "/tests.rs"]
                .iter()
                .any(|skip| name.ends_with(skip))
            {
                continue;
            }
            let text = std::fs::read_to_string(&file).expect("source");
            let code = text
                .find("#[cfg(test)]\nmod tests {")
                .map_or(text.as_str(), |end| &text[..end]);
            for (number, line) in code.lines().enumerate() {
                let trimmed = line.trim_start();
                if trimmed.starts_with("//") || line.contains(".expect(") {
                    continue;
                }
                let mut parts = line.split('"');
                parts.next();
                // Odd segments of a `"`-split are the literals.
                for literal in parts.step_by(2) {
                    let bare: String = {
                        let mut depth = 0;
                        literal
                            .chars()
                            .filter(|c| match c {
                                '{' => {
                                    depth += 1;
                                    false
                                }
                                '}' => {
                                    depth -= 1;
                                    false
                                }
                                _ => depth == 0,
                            })
                            .collect()
                    };
                    let words = bare
                        .split(|c: char| !c.is_ascii_alphabetic())
                        .filter(|w| w.len() >= 2)
                        .count();
                    if literal.contains(' ')
                        && words >= 2
                        && !literal.starts_with("[timing]")
                        && !ALLOWED.contains(&literal)
                    {
                        let file = name.rsplit("/src/").next().unwrap_or(&name);
                        found.push(format!("{file}:{}: {literal}", number + 1));
                    }
                }
            }
        }
        assert!(
            found.is_empty(),
            "English text in the UI code; put it in apps/desktop/i18n/*.json and call t():\n{}",
            found.join("\n")
        );
    }

    #[test]
    fn fills_qt_placeholders() {
        assert_eq!(fill("%2 loads %1", &["3", "Codex"]), "Codex loads 3");
        assert_eq!(fill("100%", &[]), "100%");
        assert_eq!(fill("Zoom %1%", &["120"]), "Zoom 120%");
        assert_eq!(fill("%3 stays", &["a"]), "%3 stays");
    }
}
