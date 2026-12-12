//! `scan --save-baseline` and `diff`: what changed between two snapshots.
//!
//! Records are matched by their stable `id`. Field comparison works on the
//! serialized v3 JSON so every contract field (including ones added later) is
//! covered, with nested objects flattened to dotted camelCase paths such as
//! `control.state`. Values come from the already-redacted snapshot; nothing
//! is read from disk beyond the two snapshots.

use crate::args::DiffArgs;
use crate::commands::{read_snapshot, scan_for_cli};
use crate::human::{Style, out, pad, plural, short_path, truncate, truncate_path, width};
use crate::util::atomic_write;
use inventory_core::InventorySnapshot;
use serde::Serialize;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;
use std::path::{Path, PathBuf};

const EXIT_CHANGES: i32 = 1;

/// Record collections compared, in display order.
const KINDS: [&str; 4] = ["skill", "mcp", "plugin", "marketplace"];

/// Fields that never count as a change. `id` is the match key,
/// `contentFingerprint` is salted per scan, and `fingerprint` is an opaque
/// digest of fields that are compared individually.
const IGNORED_FIELDS: [&str; 3] = ["id", "fingerprint", "contentFingerprint"];

// ---------------------------------------------------------------- baseline

/// `$XDG_STATE_HOME/loadglass/baseline.json`, falling back to
/// `~/.local/state/...` when the variable is unset or not absolute.
pub(crate) fn default_baseline_path() -> Result<PathBuf, String> {
    Ok(state_dir()?.join("loadglass").join("baseline.json"))
}

/// The baseline written before the Loadglass rename (ADR-020), read when no
/// new baseline exists yet. Kept for one release.
fn legacy_baseline_path() -> Option<PathBuf> {
    state_dir()
        .ok()
        .map(|state| state.join("skills-mcp-visualizer").join("baseline.json"))
}

fn state_dir() -> Result<PathBuf, String> {
    std::env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| {
            std::env::var_os("HOME")
                .map(PathBuf::from)
                .filter(|path| path.is_absolute())
                .map(|home| home.join(".local").join("state"))
        })
        .ok_or_else(|| {
            "could not locate a state directory: set XDG_STATE_HOME or HOME, \
             or pass a path to --save-baseline"
                .to_owned()
        })
}

pub(crate) fn save_baseline(
    snapshot: &InventorySnapshot,
    path: Option<&Path>,
) -> Result<(), String> {
    let path = match path {
        Some(path) => path.to_path_buf(),
        None => default_baseline_path()?,
    };
    let data = serde_json::to_vec_pretty(snapshot).map_err(|e| e.to_string())?;
    atomic_write(&path, &data)
        .map_err(|error| format!("could not save baseline to {}: {error}", path.display()))?;
    if snapshot.scan.status == "partial" {
        eprintln!(
            "loadglass: warning: the scan was partial; a later diff may \
             report records it missed as added"
        );
    }
    println!(
        "Saved baseline to {} ({}, {}, {}, {})",
        path.display(),
        plural(snapshot.skills.len(), "skill"),
        plural(snapshot.mcps.len(), "MCP server"),
        plural(snapshot.plugins.len(), "plugin"),
        plural(snapshot.marketplaces.len(), "marketplace"),
    );
    Ok(())
}

// ---------------------------------------------------------------- model

#[derive(Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SnapshotDiff {
    pub(crate) old: SnapshotInfo,
    pub(crate) new: SnapshotInfo,
    pub(crate) summary: DiffSummary,
    pub(crate) added: Vec<RecordRef>,
    pub(crate) removed: Vec<RecordRef>,
    pub(crate) changed: Vec<ChangedRecord>,
    pub(crate) diagnostics: DiagnosticChanges,
    pub(crate) warnings: Vec<String>,
}

#[derive(Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SnapshotInfo {
    /// The path given on the command line, `baseline`, or `fresh scan`.
    pub(crate) source: String,
    pub(crate) status: String,
    pub(crate) completed_at: String,
}

#[derive(Debug, Default, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct DiffSummary {
    pub(crate) added: usize,
    pub(crate) removed: usize,
    pub(crate) changed: usize,
    pub(crate) new_diagnostics: usize,
    pub(crate) resolved_diagnostics: usize,
}

impl DiffSummary {
    pub(crate) fn is_empty(&self) -> bool {
        self.added + self.removed + self.changed + self.new_diagnostics + self.resolved_diagnostics
            == 0
    }
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct RecordRef {
    pub(crate) kind: &'static str,
    pub(crate) id: String,
    pub(crate) name: String,
    pub(crate) client: String,
    pub(crate) scope: String,
    pub(crate) path: String,
}

#[derive(Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ChangedRecord {
    #[serde(flatten)]
    pub(crate) record: RecordRef,
    pub(crate) fields: Vec<FieldChange>,
}

#[derive(Debug, Serialize, PartialEq, Eq)]
pub(crate) struct FieldChange {
    pub(crate) field: String,
    pub(crate) old: Value,
    pub(crate) new: Value,
}

#[derive(Debug, Default, Serialize, PartialEq, Eq)]
pub(crate) struct DiagnosticChanges {
    pub(crate) new: Vec<DiagnosticRef>,
    pub(crate) resolved: Vec<DiagnosticRef>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct DiagnosticRef {
    pub(crate) path: String,
    pub(crate) code: String,
    pub(crate) severity: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) client: Option<String>,
}

// ---------------------------------------------------------------- compare

pub(crate) fn diff_snapshots(
    old: &InventorySnapshot,
    old_source: &str,
    new: &InventorySnapshot,
    new_source: &str,
) -> Result<SnapshotDiff, String> {
    let old_records = records(old)?;
    let new_records = records(new)?;
    let mut added = Vec::new();
    let mut removed = Vec::new();
    let mut changed = Vec::new();
    for ((kind, id), new_value) in &new_records {
        match old_records.get(&(*kind, id.clone())) {
            None => added.push(record_ref(kind, id, new_value)),
            Some(old_value) => {
                let fields = changed_fields(old_value, new_value);
                if !fields.is_empty() {
                    changed.push(ChangedRecord {
                        record: record_ref(kind, id, new_value),
                        fields,
                    });
                }
            }
        }
    }
    for ((kind, id), old_value) in &old_records {
        if !new_records.contains_key(&(*kind, id.clone())) {
            removed.push(record_ref(kind, id, old_value));
        }
    }
    added.sort_by(record_order);
    removed.sort_by(record_order);
    changed.sort_by(|a, b| record_order(&a.record, &b.record));

    let old_diagnostics = diagnostic_set(old);
    let new_diagnostics = diagnostic_set(new);
    let diagnostics = DiagnosticChanges {
        new: new_diagnostics
            .iter()
            .filter(|(key, _)| !old_diagnostics.contains_key(*key))
            .map(|(_, diagnostic)| diagnostic.clone())
            .collect(),
        resolved: old_diagnostics
            .iter()
            .filter(|(key, _)| !new_diagnostics.contains_key(*key))
            .map(|(_, diagnostic)| diagnostic.clone())
            .collect(),
    };

    let mut warnings = Vec::new();
    for (label, snapshot) in [("old", old), ("new", new)] {
        if snapshot.scan.status != "complete" {
            warnings.push(format!(
                "the {label} snapshot is {}; records it missed appear as {}",
                snapshot.scan.status,
                if label == "old" { "added" } else { "removed" }
            ));
        }
    }
    if old.scan.workspaces != new.scan.workspaces {
        warnings.push(
            "the snapshots cover different workspaces; some additions or removals \
             reflect scan scope, not changes"
                .to_owned(),
        );
    }

    Ok(SnapshotDiff {
        old: info(old, old_source),
        new: info(new, new_source),
        summary: DiffSummary {
            added: added.len(),
            removed: removed.len(),
            changed: changed.len(),
            new_diagnostics: diagnostics.new.len(),
            resolved_diagnostics: diagnostics.resolved.len(),
        },
        added,
        removed,
        changed,
        diagnostics,
        warnings,
    })
}

fn info(snapshot: &InventorySnapshot, source: &str) -> SnapshotInfo {
    SnapshotInfo {
        source: source.to_owned(),
        status: snapshot.scan.status.clone(),
        completed_at: snapshot.scan.completed_at.clone(),
    }
}

type RecordMap = BTreeMap<(&'static str, String), Value>;

/// Every comparable record keyed by `(kind, id)`. A duplicate id keeps its
/// first occurrence so the result does not depend on later noise.
fn records(snapshot: &InventorySnapshot) -> Result<RecordMap, String> {
    fn insert<T: Serialize>(
        map: &mut RecordMap,
        kind: &'static str,
        items: &[T],
    ) -> Result<(), String> {
        for item in items {
            let value = serde_json::to_value(item).map_err(|e| e.to_string())?;
            let id = value
                .get("id")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned();
            map.entry((kind, id)).or_insert(value);
        }
        Ok(())
    }
    let mut map = RecordMap::new();
    insert(&mut map, KINDS[0], &snapshot.skills)?;
    insert(&mut map, KINDS[1], &snapshot.mcps)?;
    insert(&mut map, KINDS[2], &snapshot.plugins)?;
    insert(&mut map, KINDS[3], &snapshot.marketplaces)?;
    Ok(map)
}

fn record_ref(kind: &'static str, id: &str, value: &Value) -> RecordRef {
    let text = |key: &str| {
        value
            .get(key)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned()
    };
    let client = match value.get("primaryClient").and_then(Value::as_str) {
        Some(client) => client.to_owned(),
        None => text("client"),
    };
    RecordRef {
        kind,
        id: id.to_owned(),
        name: text("name"),
        client,
        scope: text("scope"),
        path: text("path"),
    }
}

fn kind_rank(kind: &str) -> usize {
    KINDS.iter().position(|k| *k == kind).unwrap_or(KINDS.len())
}

/// Kind, then case-insensitive name, then id: deterministic and readable.
fn record_order(a: &RecordRef, b: &RecordRef) -> std::cmp::Ordering {
    kind_rank(a.kind)
        .cmp(&kind_rank(b.kind))
        .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
        .then_with(|| a.id.cmp(&b.id))
}

/// Flattened field paths whose values differ, sorted by field path. Absent
/// and `null` are the same: optional fields are omitted when unset.
fn changed_fields(old: &Value, new: &Value) -> Vec<FieldChange> {
    let mut old_fields = BTreeMap::new();
    let mut new_fields = BTreeMap::new();
    flatten("", old, &mut old_fields);
    flatten("", new, &mut new_fields);
    let keys: BTreeSet<&String> = old_fields.keys().chain(new_fields.keys()).collect();
    keys.into_iter()
        .filter_map(|key| {
            let before = old_fields.get(key).cloned().unwrap_or(Value::Null);
            let after = new_fields.get(key).cloned().unwrap_or(Value::Null);
            (before != after).then(|| FieldChange {
                field: key.clone(),
                old: before,
                new: after,
            })
        })
        .collect()
}

fn flatten(prefix: &str, value: &Value, out: &mut BTreeMap<String, Value>) {
    match value {
        Value::Object(map) => {
            for (key, child) in map {
                if prefix.is_empty() && IGNORED_FIELDS.contains(&key.as_str()) {
                    continue;
                }
                let path = if prefix.is_empty() {
                    key.clone()
                } else {
                    format!("{prefix}.{key}")
                };
                flatten(&path, child, out);
            }
        }
        Value::Null => {}
        // Arrays compare as a whole: `compatibleClients` is one field.
        other => {
            out.insert(prefix.to_owned(), other.clone());
        }
    }
}

/// Diagnostics keyed by `(path, code)`; ids, messages, and ordering are
/// ignored so reworded or reordered diagnostics are not reported.
fn diagnostic_set(snapshot: &InventorySnapshot) -> BTreeMap<(String, String), DiagnosticRef> {
    let mut set = BTreeMap::new();
    for diagnostic in &snapshot.diagnostics {
        set.entry((diagnostic.path.clone(), diagnostic.code.clone()))
            .or_insert_with(|| DiagnosticRef {
                path: diagnostic.path.clone(),
                code: diagnostic.code.clone(),
                severity: diagnostic.severity.clone(),
                client: diagnostic.client.clone(),
            });
    }
    set
}

// ---------------------------------------------------------------- command

pub(crate) fn run_diff(args: DiffArgs) -> Result<(), String> {
    let (old_path, new_path, old_label) = if args.baseline {
        if args.new.is_some() {
            return Err(
                "diff --baseline takes at most one snapshot (NEW); the baseline is OLD".to_owned(),
            );
        }
        let mut path = default_baseline_path()?;
        if !path.exists() {
            if let Some(legacy) = legacy_baseline_path().filter(|legacy| legacy.exists()) {
                path = legacy;
            }
        }
        if !path.exists() {
            return Err(format!(
                "no baseline at {}; run `loadglass scan --save-baseline` first",
                path.display()
            ));
        }
        (path, args.old.clone(), "baseline".to_owned())
    } else {
        let Some(old) = args.old.clone() else {
            return Err(
                "diff needs an OLD snapshot: `diff OLD.json [NEW.json]` or `diff --baseline`"
                    .to_owned(),
            );
        };
        let label = old.display().to_string();
        (old, args.new.clone(), label)
    };
    if old_path == Path::new("-") && new_path.as_deref() == Some(Path::new("-")) {
        return Err("only one snapshot can be read from stdin (`-`)".to_owned());
    }
    crate::validate::or_exit(crate::validate::common(&args.common));
    let mut old = read_snapshot(&old_path).map_err(|e| snapshot_error("old", &e))?;
    let (mut new, new_label) = match new_path.as_deref() {
        Some(path) => (
            read_snapshot(path).map_err(|e| snapshot_error("new", &e))?,
            path.display().to_string(),
        ),
        None => (
            scan_for_cli(&args.common, &args.controls, args.progress)?,
            "fresh scan".to_owned(),
        ),
    };
    // Hide the same agents on both sides, so changing the preference never
    // shows up as added or removed records.
    crate::config::apply_visibility(&mut old, &args.common, &[]);
    crate::config::apply_visibility(&mut new, &args.common, &[]);
    // The terminal view prints snapshot strings, and a baseline file can
    // hold anything; the JSON view escapes them and stays exact.
    if !args.json {
        old = crate::util::clean_snapshot(old);
        new = crate::util::clean_snapshot(new);
    }
    let home = new
        .scan
        .home
        .clone()
        .or_else(|| old.scan.home.clone())
        .or_else(|| std::env::var("HOME").ok())
        .unwrap_or_default();
    let diff = diff_snapshots(&old, &old_label, &new, &new_label)?;
    if args.json {
        let text = serde_json::to_string_pretty(&diff).map_err(|e| e.to_string())?;
        out!("{text}");
    } else {
        for line in render_in_home(&diff, &Style::detect(), width(), &home) {
            out!("{line}");
        }
    }
    if args.exit_code && !diff.summary.is_empty() {
        std::process::exit(EXIT_CHANGES);
    }
    Ok(())
}

fn snapshot_error(which: &str, error: &str) -> String {
    format!(
        "{which} snapshot: {error}; pass a file written by `loadglass scan \
         --output` or `scan --save-baseline`"
    )
}

// ---------------------------------------------------------------- render

const KIND_WIDTH: usize = 12;
const NAME_WIDTH: usize = 28;
const CLIENT_WIDTH: usize = 9;
const SCOPE_WIDTH: usize = 10;

/// Render with paths shortened against `$HOME`.
pub(crate) fn render(diff: &SnapshotDiff, style: &Style, columns: usize) -> Vec<String> {
    let home = std::env::var("HOME").unwrap_or_default();
    render_in_home(diff, style, columns, &home)
}

/// `home` shortens paths to `~`; long paths keep their start and their end.
pub(crate) fn render_in_home(
    diff: &SnapshotDiff,
    style: &Style,
    columns: usize,
    home: &str,
) -> Vec<String> {
    let mut lines = vec![style.dim(&format!(
        "{} ({}) → {} ({})",
        diff.old.source,
        or_unknown(&diff.old.completed_at),
        diff.new.source,
        or_unknown(&diff.new.completed_at)
    ))];
    for warning in &diff.warnings {
        lines.push(style.warn(&format!("! {warning}")));
    }
    if diff.summary.is_empty() {
        lines.push(String::new());
        lines.push(style.bold("No changes."));
        return lines;
    }
    let sections: [(&str, &str, &str, &[RecordRef]); 2] = [
        ("Added", "+", "32", &diff.added),
        ("Removed", "-", "31", &diff.removed),
    ];
    for (title, mark, color, records) in sections {
        if records.is_empty() {
            continue;
        }
        lines.push(String::new());
        lines.push(format!(
            "{} {}",
            style.bold(title),
            style.dim(&format!("({})", records.len()))
        ));
        for record in records {
            lines.push(record_line(
                style,
                &style.paint(color, mark),
                record,
                columns,
                home,
            ));
        }
    }
    if !diff.changed.is_empty() {
        lines.push(String::new());
        lines.push(format!(
            "{} {}",
            style.bold("Changed"),
            style.dim(&format!("({})", diff.changed.len()))
        ));
        let field_width = diff
            .changed
            .iter()
            .flat_map(|record| record.fields.iter().map(|f| f.field.chars().count()))
            .max()
            .unwrap_or(0)
            .min(32);
        for record in &diff.changed {
            lines.push(record_line(
                style,
                &style.warn("~"),
                &record.record,
                columns,
                home,
            ));
            let value_width = columns.saturating_sub(6 + field_width + 5).max(16) / 2;
            for field in &record.fields {
                lines.push(format!(
                    "      {}  {} {} {}",
                    pad(&field.field, field_width),
                    style.error(&fit_value(&field.old, value_width, home)),
                    style.dim("→"),
                    style.paint("32", &fit_value(&field.new, value_width, home)),
                ));
            }
        }
    }
    let diagnostics = &diff.diagnostics;
    if !diagnostics.new.is_empty() || !diagnostics.resolved.is_empty() {
        lines.push(String::new());
        lines.push(format!(
            "{} {}",
            style.bold("Diagnostics"),
            style.dim(&format!(
                "({} new, {} resolved)",
                diagnostics.new.len(),
                diagnostics.resolved.len()
            ))
        ));
        for (mark, color, list) in [
            ("+", "31", &diagnostics.new),
            ("-", "32", &diagnostics.resolved),
        ] {
            for diagnostic in list {
                let head = format!("{} {}", diagnostic.severity, diagnostic.code);
                let room = columns.saturating_sub(4 + 24 + 2).max(16);
                lines.push(format!(
                    "  {} {}  {}",
                    style.paint(color, mark),
                    pad(&head, 24),
                    style.dim(&truncate_path(
                        &short_path(&diagnostic.path, home, &[]),
                        room
                    ))
                ));
            }
        }
    }
    lines.push(String::new());
    lines.push(summary_line(&diff.summary));
    lines
}

fn record_line(
    style: &Style,
    mark: &str,
    record: &RecordRef,
    columns: usize,
    home: &str,
) -> String {
    let used = 4 + KIND_WIDTH + NAME_WIDTH + CLIENT_WIDTH + SCOPE_WIDTH + 4;
    let room = columns.saturating_sub(used);
    let path = if room >= 12 {
        style.dim(&truncate_path(&short_path(&record.path, home, &[]), room))
    } else {
        String::new()
    };
    format!(
        "  {mark} {} {} {} {} {path}",
        pad(record.kind, KIND_WIDTH),
        pad(&truncate(&record.name, NAME_WIDTH), NAME_WIDTH),
        pad(&truncate(&record.client, CLIENT_WIDTH), CLIENT_WIDTH),
        pad(&truncate(&record.scope, SCOPE_WIDTH), SCOPE_WIDTH),
    )
    .trim_end()
    .to_owned()
}

/// One line in the spirit of `git diff --stat` and `terraform plan`.
pub(crate) fn summary_line(summary: &DiffSummary) -> String {
    let mut text = format!(
        "{} added, {} removed, {} changed",
        summary.added, summary.removed, summary.changed
    );
    if summary.new_diagnostics + summary.resolved_diagnostics > 0 {
        text.push_str(&format!(
            "; diagnostics: {} new, {} resolved",
            summary.new_diagnostics, summary.resolved_diagnostics
        ));
    }
    text.push('.');
    text
}

fn or_unknown(value: &str) -> &str {
    if value.is_empty() {
        "unknown time"
    } else {
        value
    }
}

/// A changed value fitted to `width`: an absolute path is shortened to `~`
/// and cut in the middle, anything else is cut at the end.
fn fit_value(value: &Value, width: usize, home: &str) -> String {
    match value {
        Value::String(text) if text.starts_with('/') && !text.contains(' ') => {
            truncate_path(&short_path(text, home, &[]), width)
        }
        other => truncate(&display_value(other), width),
    }
}

fn display_value(value: &Value) -> String {
    match value {
        Value::Null => "(none)".to_owned(),
        Value::String(text) if text.is_empty() => "\"\"".to_owned(),
        Value::String(text) => text.clone(),
        other => other.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snapshot(body: &str) -> InventorySnapshot {
        let text = format!(
            r#"{{
              "schemaVersion": 3,
              "producer": {{"name":"skills-mcp","version":"0.1.0","os":"linux","arch":"x86_64"}},
              "scan": {{"status":"complete","startedAt":"2026-01-01T00:00:00Z","completedAt":"2026-01-01T00:00:01Z","cwd":"/tmp","workspaces":[],"limits":{{"maxFileBytes":2000000,"maxEntriesPerSource":20000,"maxDepth":16,"timeoutMs":30000}},"scannedSources":1}},
              "sources": [],
              {body}
            }}"#
        );
        serde_json::from_str(&text).expect("fixture snapshot should decode")
    }

    fn skill(id: &str, name: &str, summary: &str, content: &str, state: &str) -> String {
        format!(
            r#"{{"id":"{id}","name":"{name}","summary":"{summary}","primaryClient":"codex","compatibleClients":["codex"],"scope":"global","status":"available","path":"/fixture/{name}/SKILL.md","canonicalPath":"/fixture/{name}/SKILL.md","isSymlink":false,"origin":"native","sourcePrecedence":100,"fingerprint":"fp-{content}","contentFingerprint":"{content}","control":{{"installedBy":"user","state":"{state}","canDisable":"no","canRemove":"yes"}}}}"#
        )
    }

    fn mcp(id: &str, endpoint: &str) -> String {
        format!(
            r#"{{"id":"{id}","name":"{id}","client":"claude","scope":"global","status":"configured","transport":"http","endpoint":"{endpoint}","path":"/fixture/mcp.json","environmentKeys":[],"headerKeys":[],"queryKeys":[],"hasSecretRisk":false,"origin":"native","sourcePrecedence":100,"fingerprint":"x"}}"#
        )
    }

    fn diagnostic(id: &str, code: &str, path: &str) -> String {
        format!(
            r#"{{"id":"{id}","severity":"warning","code":"{code}","message":"m {id}","path":"{path}"}}"#
        )
    }

    fn pair() -> (InventorySnapshot, InventorySnapshot) {
        let old = snapshot(&format!(
            r#""skills": [{}, {}], "mcps": [{}, {}], "plugins": [], "marketplaces": [],
               "diagnostics": [{}, {}]"#,
            skill("skill-keep", "keep", "Same", "salt-a", "active"),
            skill("skill-change", "change", "Old summary", "salt-a", "active"),
            mcp("mcp-gone", "https://old.test"),
            mcp("mcp-move", "https://old.test"),
            diagnostic("d1", "parse", "/fixture/a.json"),
            diagnostic("d2", "read", "/fixture/b"),
        ));
        let new = snapshot(&format!(
            r#""skills": [{}, {}, {}], "mcps": [{}], "plugins": [], "marketplaces": [],
               "diagnostics": [{}, {}]"#,
            skill(
                "skill-change",
                "change",
                "New summary",
                "salt-b",
                "disabled"
            ),
            skill("skill-keep", "keep", "Same", "salt-b", "active"),
            skill("skill-new", "Added", "Fresh", "salt-b", "active"),
            mcp("mcp-move", "https://new.test"),
            diagnostic("d9", "parse", "/fixture/a.json"),
            diagnostic("d3", "symlink", "/fixture/c"),
        ));
        (old, new)
    }

    #[test]
    fn reports_added_removed_and_changed_fields() {
        let (old, new) = pair();
        let diff = diff_snapshots(&old, "old.json", &new, "new.json").unwrap();
        let ids = |list: &[RecordRef]| list.iter().map(|r| r.id.clone()).collect::<Vec<_>>();
        assert_eq!(ids(&diff.added), ["skill-new"]);
        assert_eq!(ids(&diff.removed), ["mcp-gone"]);
        let changed: Vec<(String, Vec<String>)> = diff
            .changed
            .iter()
            .map(|c| {
                (
                    c.record.id.clone(),
                    c.fields.iter().map(|f| f.field.clone()).collect(),
                )
            })
            .collect();
        assert_eq!(
            changed,
            [
                (
                    "skill-change".to_owned(),
                    vec!["control.state".to_owned(), "summary".to_owned()]
                ),
                ("mcp-move".to_owned(), vec!["endpoint".to_owned()]),
            ]
        );
        assert_eq!(diff.changed[0].fields[0].old, Value::from("active"));
        assert_eq!(diff.changed[0].fields[0].new, Value::from("disabled"));
    }

    #[test]
    fn ignores_volatile_fields_and_record_order() {
        let (old, _) = pair();
        let mut new = old.clone();
        new.scan.started_at = "2030-01-01T00:00:00Z".into();
        new.scan.completed_at = "2030-01-01T00:00:09Z".into();
        new.skills.reverse();
        new.diagnostics.reverse();
        for skill in &mut new.skills {
            skill.content_fingerprint = Some("another-salt".into());
            skill.fingerprint = "another-digest".into();
        }
        new.diagnostics[0].id = "renumbered".into();
        new.diagnostics[0].message = "reworded".into();
        let diff = diff_snapshots(&old, "a", &new, "b").unwrap();
        assert!(diff.summary.is_empty(), "{diff:?}");
        assert!(diff.warnings.is_empty());
        let text = render_in_home(&diff, &Style { color: false }, 100, "/home/u").join("\n");
        assert!(text.ends_with("No changes."), "{text}");
    }

    #[test]
    fn reports_new_and_resolved_diagnostics_by_code_and_path() {
        let (old, new) = pair();
        let diff = diff_snapshots(&old, "a", &new, "b").unwrap();
        let keys = |list: &[DiagnosticRef]| {
            list.iter()
                .map(|d| format!("{}:{}", d.code, d.path))
                .collect::<Vec<_>>()
        };
        assert_eq!(keys(&diff.diagnostics.new), ["symlink:/fixture/c"]);
        assert_eq!(keys(&diff.diagnostics.resolved), ["read:/fixture/b"]);
    }

    #[test]
    fn json_output_is_stable_and_sorted() {
        let (old, new) = pair();
        let first = serde_json::to_string(&diff_snapshots(&old, "a", &new, "b").unwrap()).unwrap();
        let mut shuffled = new.clone();
        shuffled.skills.reverse();
        shuffled.diagnostics.reverse();
        let second =
            serde_json::to_string(&diff_snapshots(&old, "a", &shuffled, "b").unwrap()).unwrap();
        assert_eq!(first, second);
        let value: Value = serde_json::from_str(&first).unwrap();
        assert_eq!(
            value["summary"],
            serde_json::json!({"added":1,"removed":1,"changed":2,"newDiagnostics":1,"resolvedDiagnostics":1})
        );
        // Changed records: skills before MCP servers, fields sorted by path.
        assert_eq!(value["changed"][0]["kind"], "skill");
        assert_eq!(value["changed"][0]["fields"][0]["field"], "control.state");
        assert_eq!(value["changed"][1]["kind"], "mcp");
        assert!(!first.contains("contentFingerprint"));
    }

    #[test]
    fn human_output_groups_sections_with_counts_and_summary() {
        let (old, new) = pair();
        let diff = diff_snapshots(&old, "old.json", &new, "new.json").unwrap();
        let text = render_in_home(&diff, &Style { color: false }, 100, "/home/u").join("\n");
        assert!(!text.contains('\x1b'), "no colour without a terminal");
        assert!(text.contains("Added (1)"));
        assert!(text.contains("Removed (1)"));
        assert!(text.contains("Changed (2)"));
        assert!(text.contains("control.state  active → disabled"), "{text}");
        assert!(text.contains("Diagnostics (1 new, 1 resolved)"));
        assert!(text.ends_with("1 added, 1 removed, 2 changed; diagnostics: 1 new, 1 resolved."));
        let added = text.find("Added").unwrap();
        let removed = text.find("Removed").unwrap();
        let changed = text.find("Changed").unwrap();
        assert!(added < removed && removed < changed);
    }

    #[test]
    fn partial_snapshots_and_scope_changes_are_flagged() {
        let (old, mut new) = pair();
        new.scan.status = "partial".into();
        new.scan.workspaces = vec!["/fixture/ws".into()];
        let diff = diff_snapshots(&old, "a", &new, "b").unwrap();
        assert_eq!(diff.warnings.len(), 2);
        assert!(diff.warnings[0].contains("new snapshot is partial"));
    }

    #[test]
    fn default_baseline_path_uses_state_directory() {
        let path = default_baseline_path().unwrap();
        assert!(path.ends_with("loadglass/baseline.json"));
        assert!(path.is_absolute());
    }

    #[test]
    fn diff_arguments_parse() {
        use crate::args::{Cli, Command};
        use clap::Parser;
        let cli = Cli::try_parse_from(["loadglass", "diff", "--baseline", "--json", "--exit-code"])
            .unwrap();
        let Command::Diff(args) = cli.command else {
            panic!("expected diff");
        };
        assert!(args.baseline && args.json && args.exit_code && args.old.is_none());

        let cli = Cli::try_parse_from(["loadglass", "scan", "--save-baseline"]).unwrap();
        let Command::Scan(args) = cli.command else {
            panic!("expected scan");
        };
        assert_eq!(args.save_baseline, Some(None));
        let cli = Cli::try_parse_from(["loadglass", "scan", "--save-baseline", "/fixture/b.json"])
            .unwrap();
        let Command::Scan(args) = cli.command else {
            panic!("expected scan");
        };
        assert_eq!(
            args.save_baseline,
            Some(Some(PathBuf::from("/fixture/b.json")))
        );
    }
}
