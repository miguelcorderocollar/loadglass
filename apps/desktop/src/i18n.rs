//! Strings: the Omarchy plugin's catalogs (`apps/omarchy/i18n/*.json`),
//! embedded at build time. Same rules as the shell's `Translations`:
//! a missing string falls back from the region (`pt-BR`) to the base
//! language (`pt`), then English, then the key; plural entries are objects
//! keyed by CLDR category and pick their form by the layer's language
//! (`Plural.js`, the subset these catalogs need).
//!
//! Strings only the desktop app uses live in [`DESKTOP_EN`] (English only).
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

/// Desktop-only strings (not in the plugin's catalogs), English only.
/// Newer desktop strings live in [`DESKTOP_CATALOGS`] instead.
const DESKTOP_EN: &[(&str, &str)] = &[
    ("desktop.zoom", "Zoom %1%"),
    ("desktop.zoomLabel", "Zoom"),
    ("desktop.zoomReset", "Reset"),
    ("desktop.language", "Language"),
    ("desktop.languageAuto", "System"),
    ("desktop.ownerDefault", "Owner group"),
    (
        "desktop.settingsKeys",
        "Esc or , closes · t / T next or previous theme · Ctrl+= / Ctrl+- / Ctrl+0 zoom",
    ),
    (
        "desktop.settingsNoPath",
        "Not saved: set HOME or XDG_CONFIG_HOME to keep settings.",
    ),
    ("desktop.planning", "Preparing the plan"),
    (
        "desktop.planningDetail",
        "Asking loadglass what it would run (dry run, nothing changes)…",
    ),
    ("desktop.planTitle", "Review before running"),
    ("desktop.planDryRun", "Dry run: nothing was executed."),
    ("desktop.planAction", "Action"),
    ("desktop.planCommand", "Command"),
    ("desktop.planLink", "Link"),
    ("desktop.planRemoveLink", "Remove link"),
    ("desktop.planUndo", "Undo"),
    ("desktop.planWhy", "Why"),
    ("desktop.planNetwork", "Network"),
    (
        "desktop.planNetworkYes",
        "yes, only when run: npx downloads the tool from the npm registry, and the tool may contact GitHub or its own registry",
    ),
    ("desktop.planNetworkNo", "no"),
    ("desktop.planNote", "Note"),
    (
        "desktop.planCreatesParent",
        "creates the missing skills directory first",
    ),
    ("desktop.planRefused", "The plan was refused"),
    ("desktop.run", "Run it"),
    ("desktop.cancel", "Cancel"),
    ("desktop.close", "Close"),
    ("desktop.stop", "Stop"),
    ("desktop.running", "Running %1"),
    ("desktop.step", "Step %1 of %2 · %3"),
    ("desktop.step.plan", "Checking the plan and scanning"),
    ("desktop.step.check-tool", "Finding the tool"),
    ("desktop.step.run", "Running the command"),
    ("desktop.step.rescan", "Rescanning"),
    ("desktop.step.diff", "Comparing before and after"),
    ("desktop.step.done", "Done"),
    ("desktop.step.failed", "Failed"),
    ("desktop.resultDone", "%1 finished"),
    (
        "desktop.resultPartial",
        "%1 failed, but some records changed",
    ),
    ("desktop.resultFailed", "%1 did not complete"),
    (
        "desktop.resultCancelled",
        "%1 was stopped; it may have made partial changes",
    ),
    (
        "desktop.diffSummary",
        "+%1 added · −%2 removed · ~%3 changed",
    ),
    ("desktop.lastLines", "Last lines from the tool"),
    (
        "desktop.cliMissing",
        "loadglass was not found. Install it with install.sh, put it on PATH, or start the app with --cli PATH.",
    ),
    (
        "desktop.cliFailed",
        "loadglass exited %1 without a readable answer. Update it, or run the command in a terminal to see why.",
    ),
    ("desktop.pickLink", "Link %1 to…"),
    ("desktop.pickUnlink", "Unlink %1 from…"),
    (
        "desktop.pickHint",
        "↑↓ choose · Enter review the plan · Esc cancel",
    ),
    (
        "desktop.noLinkTargets",
        "Every installed client already reads this skill",
    ),
    (
        "desktop.noUnlink",
        "This skill has no link you made in a client's skills folder",
    ),
    (
        "desktop.cannotManage",
        "Only skills the skills CLI installed can be updated or removed here",
    ),
    (
        "desktop.formHint",
        "Tab next field · Space toggles a client · Enter review the plan · Esc cancel",
    ),
    ("desktop.reviewPlan", "Review the plan"),
    ("desktop.openFile", "Open file"),
    ("desktop.openedFile", "Opened the file"),
    ("desktop.note", "Note"),
    (
        "desktop.staging",
        "%1 left a staging folder behind: %2. Nothing loads it on purpose; quit %1 and delete the folder to tidy up.",
    ),
    ("desktop.loadsFor", "For %1"),
    (
        "desktop.resolvedFor",
        "%2 loads %1 of these; dimmed rows are disabled, shadowed, or not loaded by it",
    ),
    ("desktop.clientLabel", "Client"),
];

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
        DESKTOP_EN
            .iter()
            .find(|(k, _)| *k == key)
            .map_or_else(|| key.to_owned(), |(_, v)| (*v).to_owned())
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
            .chain(DESKTOP_EN.iter().map(|(k, _)| *k))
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
            if DESKTOP_EN.iter().any(|(k, _)| k == key) {
                continue;
            }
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

    #[test]
    fn fills_qt_placeholders() {
        assert_eq!(fill("%2 loads %1", &["3", "Codex"]), "Codex loads 3");
        assert_eq!(fill("100%", &[]), "100%");
        assert_eq!(fill("Zoom %1%", &["120"]), "Zoom 120%");
        assert_eq!(fill("%3 stays", &["a"]), "%3 stays");
    }
}
