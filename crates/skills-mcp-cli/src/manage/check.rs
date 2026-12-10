//! `manage skills check --yes`: read the skills CLI's `check` output into a
//! structured result, and cache it so the surfaces can show it after a
//! restart without checking again (issue #106).
//!
//! The skills CLI has no machine-readable `check`, so this parses its text
//! (skills 1.10.1 wording, see the fixtures in the tests). When the text has
//! none of the lines we know, parsing fails with the raw output attached,
//! never with an empty list that would read as "everything is up to date".

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// The raw output kept in the result and the cache, at most.
const MAX_RAW: usize = 64 * 1024;
/// Names per source kept in `newInSources`.
const MAX_NAMES: usize = 50;

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CheckReport {
    pub(crate) checked_at: String,
    /// Installed skills with a newer upstream version.
    pub(crate) updates: Vec<SkillUpdate>,
    /// Skills in tracked sources that are not installed yet.
    pub(crate) new_in_sources: Vec<NewInSource>,
    /// Sources the tool could not check (`✗ Failed to check skills from …`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) failed_sources: Vec<String>,
    /// Things the parser noticed but could not reconcile, such as the
    /// tool's own count disagreeing with the names read.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) warnings: Vec<String>,
    /// The tool's output, ANSI stripped and bounded.
    pub(crate) raw: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub(crate) struct SkillUpdate {
    pub(crate) name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub(crate) struct NewInSource {
    pub(crate) source: String,
    pub(crate) count: usize,
    /// The names the tool listed (it shortens long lists to "…, and N more").
    pub(crate) names: Vec<String>,
}

impl CheckReport {
    /// One line for the result message.
    pub(crate) fn summary(&self) -> String {
        let mut line = match self.updates.len() {
            0 => "all checked skills are up to date".to_owned(),
            1 => "1 skill can be updated".to_owned(),
            n => format!("{n} skills can be updated"),
        };
        let new: usize = self.new_in_sources.iter().map(|s| s.count).sum();
        if new > 0 {
            line.push_str(&format!("; {new} new in tracked sources"));
        }
        if !self.failed_sources.is_empty() {
            line.push_str(&format!(
                "; could not check {}",
                self.failed_sources.join(", ")
            ));
        }
        for warning in &self.warnings {
            line.push_str(&format!("; warning: {warning}"));
        }
        line
    }
}

/// Removes ANSI escape sequences (CSI, OSC). A carriage return (a spinner
/// redraw) becomes a line break, so the text after it is its own line.
pub(crate) fn strip_ansi(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\x1b' => match chars.peek() {
                Some('[') => {
                    chars.next();
                    // Parameters and intermediates, then one final byte.
                    for c in chars.by_ref() {
                        if ('@'..='~').contains(&c) {
                            break;
                        }
                    }
                }
                Some(']') => {
                    chars.next();
                    // OSC ends with BEL or ESC \.
                    while let Some(c) = chars.next() {
                        if c == '\x07' {
                            break;
                        }
                        if c == '\x1b' && chars.peek() == Some(&'\\') {
                            chars.next();
                            break;
                        }
                    }
                }
                _ => {
                    chars.next();
                }
            },
            '\r' => {
                if chars.peek() != Some(&'\n') {
                    out.push('\n');
                }
            }
            c if c.is_control() && c != '\n' && c != '\t' => {}
            c => out.push(c),
        }
    }
    out
}

/// `text` cut to [`MAX_RAW`] bytes on a character boundary.
pub(crate) fn bounded(text: &str) -> String {
    if text.len() <= MAX_RAW {
        return text.to_owned();
    }
    let mut end = MAX_RAW;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}\n… (output cut at {} KiB)", &text[..end], MAX_RAW / 1024)
}

fn is_name(value: &str) -> bool {
    super::validate_name("skill name", value).is_ok()
}

/// Parses `skills check` output. `raw` may contain ANSI colours.
pub(crate) fn parse(raw: &str, checked_at: String) -> Result<CheckReport, String> {
    let text = strip_ansi(raw);
    let mut report = CheckReport {
        checked_at,
        raw: bounded(text.trim()),
        ..CheckReport::default()
    };
    let mut understood = false;
    let mut current_source: Option<String> = None;
    // The tool's own total (`3 skill(s) can be updated`) and names it
    // listed that cannot reach an argv.
    let mut expected: Option<usize> = None;
    let mut rejected: Vec<String> = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if let Some(source) = line.strip_prefix("Checking skills from source:") {
            current_source = Some(source.trim().to_owned());
        } else if let Some(rest) = line.strip_prefix('↑') {
            let Some(name) = rest.trim().strip_suffix(" has an update") else {
                continue;
            };
            let name = name.trim();
            understood = true;
            if !is_name(name) {
                if !rejected.iter().any(|r| r == name) {
                    rejected.push(name.chars().take(100).collect());
                }
            } else if !report.updates.iter().any(|u| u.name == name) {
                report.updates.push(SkillUpdate {
                    name: name.to_owned(),
                });
            }
        } else if line.contains("can be updated") || line.contains("up to date") {
            if line.contains("can be updated") {
                expected = line
                    .split_whitespace()
                    .next()
                    .and_then(|count| count.parse().ok());
            }
            // `3 skill(s) can be updated; …`, `✓ All global skills are up to
            // date`, `2 project skill(s) already up to date`.
            understood = true;
        } else if line.starts_with("No global skills") {
            understood = true;
        } else if let Some(source) = line
            .strip_prefix("✗ Failed to check skills from ")
            .or_else(|| line.strip_prefix("✗ Failed to check for deleted skills from "))
        {
            let source = source.split(':').next().unwrap_or(source).trim().to_owned();
            if !source.is_empty() && !report.failed_sources.contains(&source) {
                report.failed_sources.push(source);
            }
        } else if let Some(new) = parse_new_skills(line, current_source.as_deref()) {
            report.new_in_sources.push(new);
        }
    }
    if !rejected.is_empty() {
        report.warnings.push(format!(
            "ignored {} update(s) with a name Loadglass cannot pass to the skills CLI: {}",
            rejected.len(),
            rejected.join(", ")
        ));
    }
    if let Some(expected) = expected {
        if expected != report.updates.len() {
            report.warnings.push(format!(
                "the skills CLI said {expected} skill(s) can be updated, but Loadglass read {}; \
                 its output may have changed",
                report.updates.len()
            ));
        }
    }
    if understood {
        Ok(report)
    } else {
        Err(
            "could not read the skills CLI's check output: it has no \"has an update\", \
             \"can be updated\" or \"up to date\" line (its wording may have changed)"
                .into(),
        )
    }
}

/// `3 new skills available from owner/repo: a, b, c`,
/// `19 new skills available from owner/repo: a, b, and 14 more`,
/// `1 new skill available from owner/repo: a`, or the older
/// `2 new skill(s) available from this source: a, b` (source from the
/// preceding `Checking skills from source:` line).
fn parse_new_skills(line: &str, current_source: Option<&str>) -> Option<NewInSource> {
    let (count, rest) = line.split_once(' ')?;
    let count: usize = count.parse().ok()?;
    let rest = [
        "new skills available from ",
        "new skill available from ",
        "new skill(s) available from ",
    ]
    .iter()
    .find_map(|prefix| rest.strip_prefix(prefix))?;
    let (source, names) = match rest.split_once(':') {
        Some((source, names)) => (source.trim(), names.trim()),
        None => (rest.trim(), ""),
    };
    let source = if source == "this source" {
        current_source?.to_owned()
    } else {
        source.to_owned()
    };
    let names = names
        .split(", ")
        .map(str::trim)
        .map(|name| name.strip_prefix("and ").unwrap_or(name))
        .filter(|name| !name.ends_with(" more"))
        .filter(|name| is_name(name))
        .take(MAX_NAMES)
        .map(str::to_owned)
        .collect();
    Some(NewInSource {
        source,
        count,
        names,
    })
}

/// Words in the tool's output or npm's errors that mean the network failed.
pub(crate) fn looks_like_network_error(text: &str) -> bool {
    const MARKERS: [&str; 10] = [
        "ENOTFOUND",
        "EAI_AGAIN",
        "ECONNREFUSED",
        "ECONNRESET",
        "ETIMEDOUT",
        "ENETUNREACH",
        "getaddrinfo",
        "network request",
        "fetch failed",
        "Could not resolve host",
    ];
    MARKERS.iter().any(|marker| text.contains(marker))
}

/// `$XDG_CACHE_HOME/loadglass/skill-updates.json`, else `~/.cache/…`.
/// With `--home`, always inside that home, like the dedupe backups.
pub(crate) fn cache_path(home: &Path, home_given: bool) -> PathBuf {
    std::env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .filter(|path| !home_given && path.is_absolute())
        .unwrap_or_else(|| home.join(".cache"))
        .join("loadglass/skill-updates.json")
}

/// Writes the cache atomically (temp file, then rename).
pub(crate) fn write_cache(path: &Path, report: &CheckReport) -> Result<(), String> {
    let parent = path
        .parent()
        .ok_or_else(|| "cache path has no parent".to_owned())?;
    std::fs::create_dir_all(parent)
        .map_err(|e| format!("could not create {}: {e}", parent.display()))?;
    let text = serde_json::to_string_pretty(report).map_err(|e| e.to_string())?;
    let temp = path.with_extension("json.tmp");
    std::fs::write(&temp, text).map_err(|e| format!("could not write {}: {e}", temp.display()))?;
    std::fs::rename(&temp, path).map_err(|e| format!("could not write {}: {e}", path.display()))
}

/// After `skills update [NAME]` succeeded: drop NAME (or, with no name,
/// every skill) from the cached updates. No cache, nothing to do.
pub(crate) fn forget_updates(path: &Path, name: Option<&str>) -> Result<(), String> {
    let Ok(text) = std::fs::read_to_string(path) else {
        return Ok(());
    };
    let mut report: CheckReport = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    let before = report.updates.len();
    match name {
        Some(name) => report.updates.retain(|u| u.name != name),
        None => report.updates.clear(),
    }
    if report.updates.len() == before {
        return Ok(());
    }
    write_cache(path, &report)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `npx --yes skills@1 check` with skills 1.10.1, 2026-12-10.
    const REAL: &str = "Checking for skill updates…

Fetching 4 sources…
Checking skills from source: miguelcorderocollar/personal-skills
  3 new skills available from miguelcorderocollar/personal-skills: ai-video-studio, html-video-renderer, youtube-thumbnails
    Tip: To install new skills, run npx skills update -g --discover
Checking skills from source: anthropics/skills
  19 new skills available from anthropics/skills: template, academy-guide, algorithmic-art, brand-guidelines, canvas-design, and 14 more
    Tip: To install new skills, run npx skills update -g --discover
Checking skills from source: shadcn/ui
  1 new skill available from shadcn/ui: migrate-radix-to-base
    Tip: To install new skills, run npx skills update -g --discover
↑ frontend-design has an update
↑ shadcn has an update
↑ unslop has an update

3 skill(s) can be updated; run npx skills update to install
";

    fn names(report: &CheckReport) -> Vec<&str> {
        report.updates.iter().map(|u| u.name.as_str()).collect()
    }

    fn colour(text: &str) -> String {
        // The tool's TEXT/DIM/BOLD wrappers and a spinner's clear-line.
        text.lines()
            .map(|line| {
                if line.starts_with('↑') || line.contains("can be updated") {
                    format!("\x1b[38;5;145m{line}\x1b[0m")
                } else if line.trim_start().starts_with(char::is_numeric) {
                    format!("  \x1b[2m{}\x1b[0m", line.trim_start())
                } else {
                    format!("\x1b[2K\r\x1b[1m{line}\x1b[22m")
                }
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    #[test]
    fn reads_the_real_output() {
        let report = parse(REAL, "2026-12-10T10:00:00Z".into()).expect("parsed");
        assert_eq!(names(&report), ["frontend-design", "shadcn", "unslop"]);
        assert_eq!(report.new_in_sources.len(), 3);
        let personal = &report.new_in_sources[0];
        assert_eq!(personal.source, "miguelcorderocollar/personal-skills");
        assert_eq!(personal.count, 3);
        assert_eq!(
            personal.names,
            [
                "ai-video-studio",
                "html-video-renderer",
                "youtube-thumbnails"
            ]
        );
        let anthropic = &report.new_in_sources[1];
        assert_eq!(
            (anthropic.source.as_str(), anthropic.count),
            ("anthropics/skills", 19)
        );
        assert_eq!(anthropic.names.len(), 5);
        assert_eq!(anthropic.names[4], "canvas-design");
        assert_eq!(report.new_in_sources[2].count, 1);
        assert_eq!(report.new_in_sources[2].names, ["migrate-radix-to-base"]);
        assert!(report.failed_sources.is_empty());
        assert!(report.raw.starts_with("Checking for skill updates…"));
        assert_eq!(
            report.summary(),
            "3 skills can be updated; 23 new in tracked sources"
        );
    }

    #[test]
    fn reads_coloured_output_the_same() {
        let coloured = colour(REAL);
        assert!(coloured.contains('\x1b'));
        let plain = parse(REAL, "t".into()).expect("plain");
        let report = parse(&coloured, "t".into()).expect("coloured");
        assert_eq!(names(&report), names(&plain));
        assert_eq!(report.new_in_sources, plain.new_in_sources);
        assert!(!report.raw.contains('\x1b'));
    }

    #[test]
    fn up_to_date_is_an_empty_list_not_a_failure() {
        let text = "Checking for skill updates…\n\n\x1b[38;5;145m✓ All global skills are up to date\x1b[0m\n\n";
        let report = parse(text, "t".into()).expect("parsed");
        assert!(report.updates.is_empty());
        assert_eq!(report.summary(), "all checked skills are up to date");
        let none = parse(
            "Checking for skill updates…\n\nNo global skills tracked in lock file.\n",
            "t".into(),
        )
        .expect("parsed");
        assert!(none.updates.is_empty());
    }

    #[test]
    fn unknown_wording_fails_with_a_reason() {
        let error = parse("Checking for skill updates…\n\nsomething new\n", "t".into())
            .expect_err("unreadable");
        assert!(error.contains("could not read"));
        assert!(parse("", "t".into()).is_err());
    }

    #[test]
    fn failed_sources_and_the_older_new_skills_line() {
        let text = "Checking skills from source: owner/one
  2 new skill(s) available from this source: alpha, beta
  ✗ Failed to check skills from owner/two
↑ gamma has an update
↑ -bad has an update
2 skill(s) can be updated; run npx skills update to install
";
        let report = parse(text, "t".into()).expect("parsed");
        // Names that could not reach an argv are dropped, with a warning.
        assert_eq!(names(&report), ["gamma"]);
        assert_eq!(report.warnings.len(), 2, "{:?}", report.warnings);
        assert!(report.warnings[0].contains("-bad"));
        assert!(report.warnings[1].contains("said 2"));
        assert_eq!(report.new_in_sources[0].source, "owner/one");
        assert_eq!(report.new_in_sources[0].names, ["alpha", "beta"]);
        assert_eq!(report.failed_sources, ["owner/two"]);
        assert!(report.summary().contains("could not check owner/two"));
    }

    #[test]
    fn strips_escape_sequences_and_bounds_output() {
        assert_eq!(
            strip_ansi("\x1b[1mA\x1b[0m\r\n\x1b]8;;u\x07B\x1b]8;;\x1b\\"),
            "A\nB"
        );
        assert_eq!(
            strip_ansi("⠋ Checking\r↑ a has an update"),
            "⠋ Checking\n↑ a has an update"
        );

        let long = "é".repeat(MAX_RAW);
        let cut = bounded(&long);
        assert!(cut.len() < long.len());
        assert!(cut.ends_with("KiB)"));
    }

    #[test]
    fn spinner_redraw_on_the_same_line_still_parses() {
        let text = "Checking for skill updates…\n\x1b[2K⠋ Checking 3 skills\r\x1b[2K↑ alpha has an update\r⠙ Checking\r↑ beta has an update\n2 skill(s) can be updated; run npx skills update to install\n";
        let report = parse(text, "t".into()).expect("parsed");
        assert_eq!(names(&report), ["alpha", "beta"]);
        assert!(report.warnings.is_empty(), "{:?}", report.warnings);
    }

    #[test]
    fn a_count_that_disagrees_with_the_names_is_a_warning_not_a_drop() {
        let text =
            "↑ alpha has an update\n3 skill(s) can be updated; run npx skills update to install\n";
        let report = parse(text, "t".into()).expect("parsed");
        assert_eq!(names(&report), ["alpha"]);
        assert_eq!(report.warnings.len(), 1);
        assert!(report.warnings[0].contains("said 3"));
        assert!(report.warnings[0].contains("read 1"));
        assert!(report.summary().contains("warning:"));
    }

    #[test]
    fn network_markers() {
        assert!(looks_like_network_error("npm ERR! code ENOTFOUND"));
        assert!(looks_like_network_error("TypeError: fetch failed"));
        assert!(!looks_like_network_error("3 skill(s) can be updated"));
    }

    #[test]
    fn cache_round_trip_and_location() {
        let dir = std::env::temp_dir().join(format!("lg-check-{}", std::process::id()));
        let path = cache_path(&dir, true);
        assert!(path.ends_with(".cache/loadglass/skill-updates.json"));
        let report = parse(REAL, "2026-12-10T10:00:00Z".into()).expect("parsed");
        write_cache(&path, &report).expect("written");
        let back: CheckReport =
            serde_json::from_str(&std::fs::read_to_string(&path).expect("read")).expect("json");
        assert_eq!(back, report);
        forget_updates(&path, Some("shadcn")).expect("pruned");
        let read = |p: &Path| -> CheckReport {
            serde_json::from_str(&std::fs::read_to_string(p).expect("read")).expect("json")
        };
        assert_eq!(names(&read(&path)), ["frontend-design", "unslop"]);
        forget_updates(&path, None).expect("cleared");
        let cleared = read(&path);
        assert!(cleared.updates.is_empty());
        assert_eq!(cleared.new_in_sources, report.new_in_sources);
        // No cache yet: nothing to prune, no error.
        forget_updates(&dir.join("missing.json"), None).expect("no cache");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
