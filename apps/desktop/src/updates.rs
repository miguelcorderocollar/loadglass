//! Which skills have updates (issue #106): the result of the last
//! `manage skills check --yes --json`, kept by the CLI in
//! `$XDG_CACHE_HOME/loadglass/skill-updates.json` (`~/.cache/…`).
//!
//! The app only reads it: at launch (no network) and after a manage run.
//! Nothing here ever starts a check; that is the user's click.

use crate::i18n::tn;
use serde::Deserialize;
use std::collections::BTreeSet;
use std::path::PathBuf;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SkillUpdates {
    /// `YYYY-MM-DDTHH:MM:SSZ`, when the check ran.
    pub checked_at: String,
    /// Skills the skills CLI can update.
    pub names: BTreeSet<String>,
    /// Skills in tracked sources that are not installed yet.
    pub new_in_sources: usize,
    /// Sources the skills CLI could not check; their skills may be stale.
    pub failed_sources: Vec<String>,
    /// Cache only: a later check failed and this is the last good result.
    pub last_failed: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Report {
    #[serde(default)]
    checked_at: String,
    #[serde(default)]
    updates: Vec<Update>,
    #[serde(default)]
    new_in_sources: Vec<NewInSource>,
    #[serde(default)]
    failed_sources: Vec<String>,
    #[serde(default)]
    last_failure: Option<serde_json::Value>,
}

#[derive(Deserialize)]
struct Update {
    name: String,
}

#[derive(Deserialize)]
struct NewInSource {
    #[serde(default)]
    count: usize,
}

impl SkillUpdates {
    /// A `check` object from the CLI's JSON (the report's `result.check`,
    /// or the whole cache file).
    pub fn from_value(value: serde_json::Value) -> Option<Self> {
        let report: Report = serde_json::from_value(value).ok()?;
        Some(Self {
            checked_at: report.checked_at,
            names: report.updates.into_iter().map(|u| u.name).collect(),
            new_in_sources: report.new_in_sources.iter().map(|s| s.count).sum(),
            failed_sources: report.failed_sources,
            last_failed: report.last_failure.is_some(),
        })
    }

    /// "2 sources couldn't be checked" (the result is partial), and "Last
    /// check failed" when this is an older result kept after a failure.
    pub fn failed_line(&self) -> Option<String> {
        let mut parts = Vec::new();
        if !self.failed_sources.is_empty() {
            parts.push(tn("updates.failedCount", self.failed_sources.len(), &[]));
        }
        if self.last_failed {
            parts.push(crate::i18n::t("updates.lastFailed"));
        }
        (!parts.is_empty()).then(|| parts.join(" · "))
    }

    /// "Checked 5 min ago", for `now` in seconds since the epoch.
    pub fn checked_ago(&self, now: i64) -> Option<String> {
        let seconds = (now - epoch_seconds(&self.checked_at)?).max(0) as usize;
        Some(match seconds {
            0..60 => crate::i18n::t("desktop.updates.checkedNow"),
            60..3600 => tn("desktop.updates.checkedMinutes", seconds / 60, &[]),
            3600..86400 => tn("desktop.updates.checkedHours", seconds / 3600, &[]),
            _ => tn("desktop.updates.checkedDays", seconds / 86400, &[]),
        })
    }
}

/// Where the CLI caches the last check (same rule as the CLI without
/// `--home`).
pub fn cache_path() -> Option<PathBuf> {
    let base = std::env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".cache")))?;
    Some(base.join("loadglass/skill-updates.json"))
}

/// The cached result, if a check ever ran. Bounded read; no network.
pub fn load() -> Option<SkillUpdates> {
    let path = cache_path()?;
    let meta = std::fs::metadata(&path).ok()?;
    if meta.len() > 4 * 1024 * 1024 {
        return None;
    }
    let text = std::fs::read_to_string(path).ok()?;
    SkillUpdates::from_value(serde_json::from_str(&text).ok()?)
}

/// Seconds since the epoch for `YYYY-MM-DDTHH:MM:SSZ`.
pub fn epoch_seconds(text: &str) -> Option<i64> {
    let (date, time) = text.trim_end_matches('Z').split_once('T')?;
    let mut d = date.splitn(3, '-').map(|p| p.parse::<u32>().ok());
    let (y, m, day) = (d.next()??, d.next()??, d.next()??);
    let mut t = time.splitn(3, ':').map(|p| p.parse::<u32>().ok());
    let (h, min, s) = (t.next()??, t.next()??, t.next()??);
    let at = chrono::NaiveDate::from_ymd_opt(y as i32, m, day)?.and_hms_opt(h, min, s)?;
    Some(at.and_utc().timestamp())
}

pub fn now_seconds() -> i64 {
    chrono::Utc::now().timestamp()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_cli_check_object() {
        let value = serde_json::json!({
            "checkedAt": "2026-12-10T10:00:00Z",
            "updates": [{"name": "frontend-design"}, {"name": "shadcn"}],
            "newInSources": [{"source": "a/b", "count": 3, "names": ["x"]},
                             {"source": "c/d", "count": 19, "names": []}],
            "failedSources": ["owner/two"],
            "raw": "…"
        });
        crate::i18n::set_language("en");
        let updates = SkillUpdates::from_value(value).expect("parsed");
        assert_eq!(updates.failed_sources, ["owner/two"]);
        assert!(updates.names.contains("shadcn"));
        assert_eq!(updates.names.len(), 2);
        assert_eq!(updates.new_in_sources, 22);
        assert_eq!(
            updates.failed_line().as_deref(),
            Some("1 source couldn't be checked")
        );
        let cached = SkillUpdates::from_value(serde_json::json!({
            "checkedAt": "t", "updates": [], "newInSources": [],
            "failedSources": ["a/b", "c/d"],
            "lastFailure": {"at": "t", "errorCode": "network", "message": "m"}
        }))
        .expect("cache");
        assert_eq!(
            cached.failed_line().as_deref(),
            Some("2 sources couldn't be checked · Last check failed")
        );
        assert!(SkillUpdates::from_value(serde_json::json!("nope")).is_none());
    }

    #[test]
    fn says_how_long_ago() {
        crate::i18n::set_language("en");
        let at = epoch_seconds("2026-12-10T10:00:00Z").expect("time");
        assert_eq!(epoch_seconds("2026-12-10T10:00:00"), Some(at));
        assert_eq!(epoch_seconds("yesterday"), None);
        let updates = SkillUpdates {
            checked_at: "2026-12-10T10:00:00Z".into(),
            ..SkillUpdates::default()
        };
        assert_eq!(
            updates.checked_ago(at + 10).as_deref(),
            Some("Checked just now")
        );
        assert_eq!(
            updates.checked_ago(at + 5 * 60).as_deref(),
            Some("Checked 5 min ago")
        );
        assert_eq!(
            updates.checked_ago(at + 3600).as_deref(),
            Some("Checked 1 hour ago")
        );
        assert_eq!(
            updates.checked_ago(at + 3 * 86400).as_deref(),
            Some("Checked 3 days ago")
        );
    }
}
