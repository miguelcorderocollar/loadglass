//! "Keep this one" on a copy in the inspector's Location list: keep that
//! copy of a skill and link the skill's other copies to it
//! (`loadglass manage dedupe NAME --keep PATH`). Offered only where the scan
//! says it does something (`group.canKeep`); the CLI's dry run is the
//! confirm dialog, and the CLI repeats every check.

use crate::i18n::{t, tf};
use crate::manage::{ManageRequest, manage_name};
use crate::model::{Kind, Location, Owner, Record};
use inventory_core::InventorySnapshot;
use serde::Deserialize;

/// `plan.dedupe` from `manage dedupe` / `manage undo-dedupe --json`.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DedupePlan {
    #[serde(default)]
    pub operation: String,
    #[serde(default)]
    pub skill: String,
    #[serde(default)]
    pub keep: Kept,
    #[serde(default)]
    pub replace: Vec<Replacement>,
    #[serde(default)]
    pub skipped: Vec<Skipped>,
    #[serde(default)]
    pub backup: String,
    #[serde(default)]
    pub undo: String,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Kept {
    #[serde(default)]
    pub folder: String,
    #[serde(default)]
    pub clients: Vec<String>,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Replacement {
    #[serde(default)]
    pub folder: String,
    #[serde(default)]
    pub clients: Vec<String>,
    #[serde(default)]
    pub backup: String,
    #[serde(default)]
    pub differences: Option<Differences>,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Differences {
    #[serde(default)]
    pub changed: Vec<String>,
    #[serde(default)]
    pub only_here: Vec<String>,
    #[serde(default)]
    pub only_kept: Vec<String>,
    #[serde(default)]
    pub more: usize,
    #[serde(default)]
    pub incomplete: bool,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Skipped {
    #[serde(default)]
    pub folder: String,
    #[serde(default)]
    pub reason: String,
}

/// Whether "Keep this one" belongs on `location` of `rec`.
pub fn can_keep(rec: &Record, location: &Location, snapshot: &InventorySnapshot) -> bool {
    rec.kind == Kind::Skill
        && rec.copy_count > 1
        && rec.owner != Owner::Inactive
        && !location.is_symlink
        && location.path.starts_with('/')
        && manage_name(rec).is_some()
        && snapshot
            .skills
            .iter()
            .find(|s| s.id == location.id)
            .is_some_and(|s| !s.is_symlink && s.group.as_ref().is_some_and(|g| g.can_keep))
}

/// `manage dedupe NAME --keep PATH` for `location`, when it can be kept.
pub fn keep_request(
    rec: &Record,
    location: &Location,
    snapshot: &InventorySnapshot,
) -> Option<ManageRequest> {
    if !can_keep(rec, location, snapshot) {
        return None;
    }
    let name = manage_name(rec)?;
    Some(ManageRequest {
        label: tf("manage.dedupeRun", &[&name]),
        args: vec![
            "dedupe".into(),
            name,
            "--keep".into(),
            location.path.clone(),
        ],
    })
}

/// `S`: the copy the inspector shows first (the record's own file), else
/// any copy that can be kept.
pub fn keep_selected(rec: &Record, snapshot: &InventorySnapshot) -> Option<ManageRequest> {
    keep_selected_location(rec, snapshot).and_then(|l| keep_request(rec, l, snapshot))
}

/// The copy `S` keeps: the record's own row when it can be kept, else the
/// first copy that can. Only that row shows the `S` keycap.
pub fn keep_selected_location<'a>(
    rec: &'a Record,
    snapshot: &InventorySnapshot,
) -> Option<&'a Location> {
    let own = rec.locations.iter().find(|l| l.path == rec.path);
    own.into_iter()
        .chain(rec.locations.iter())
        .find(|location| can_keep(rec, location, snapshot))
}

/// Rows for the confirm dialog: `(label, value, monospace)`. File names
/// only; the CLI never sends contents.
pub fn plan_rows(plan: &DedupePlan, short: &dyn Fn(&str) -> String) -> Vec<(String, String, bool)> {
    let mut rows = Vec::new();
    let with_clients = |folder: &str, clients: &[String]| {
        if clients.is_empty() {
            short(folder)
        } else {
            format!("{}  ({})", short(folder), clients.join(", "))
        }
    };
    if plan.operation == "undo" {
        rows.push((t("desktop.planBackup"), short(&plan.backup), true));
        for item in &plan.replace {
            rows.push((t("desktop.planRestore"), short(&item.folder), true));
        }
    } else {
        rows.push((
            t("desktop.planKeep"),
            with_clients(&plan.keep.folder, &plan.keep.clients),
            true,
        ));
        for item in &plan.replace {
            rows.push((
                t("desktop.planReplace"),
                with_clients(&item.folder, &item.clients),
                true,
            ));
            rows.push((String::new(), t("desktop.planReplaceHow"), false));
            if let Some(diff) = &item.differences {
                for line in difference_lines(diff) {
                    rows.push((String::new(), line, false));
                }
            }
        }
        rows.push((
            t("desktop.planBackup"),
            format!("{}/…", short(&plan.backup)),
            false,
        ));
    }
    for item in &plan.skipped {
        rows.push((
            t("desktop.planSkip"),
            format!("{} — {}", short(&item.folder), item.reason),
            false,
        ));
    }
    if !plan.undo.is_empty() {
        // Paths inside the command are shortened word by word (`~/…`).
        let undo: Vec<String> = plan.undo.split(' ').map(short).collect();
        rows.push((t("desktop.planUndo"), undo.join(" "), false));
    }
    rows
}

fn difference_lines(diff: &Differences) -> Vec<String> {
    let identical = diff.changed.is_empty()
        && diff.only_here.is_empty()
        && diff.only_kept.is_empty()
        && diff.more == 0
        && !diff.incomplete;
    if identical {
        return vec![t("desktop.planIdentical")];
    }
    let mut lines = Vec::new();
    if !diff.changed.is_empty() {
        lines.push(tf("desktop.planDiffers", &[&diff.changed.join(", ")]));
    }
    if !diff.only_here.is_empty() {
        lines.push(tf("desktop.planOnlyHere", &[&diff.only_here.join(", ")]));
    }
    if !diff.only_kept.is_empty() {
        lines.push(tf("desktop.planOnlyKept", &[&diff.only_kept.join(", ")]));
    }
    if diff.more > 0 {
        lines.push(tf("desktop.planMoreFiles", &[&diff.more.to_string()]));
    }
    if diff.incomplete {
        lines.push(t("desktop.planIncomplete"));
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn snapshot(can_keep: bool) -> InventorySnapshot {
        serde_json::from_value(json!({
            "schemaVersion": 3,
            "producer": {"name":"loadglass","version":"0.1.0","os":"linux","arch":"x86_64"},
            "scan": {"status":"complete","startedAt":"","completedAt":"","cwd":"/tmp","workspaces":[],
                     "limits":{"maxFileBytes":1,"maxEntriesPerSource":1,"maxDepth":1,"timeoutMs":1},
                     "scannedSources":0},
            "sources": [], "mcps": [], "plugins": [], "marketplaces": [], "diagnostics": [],
            "skills": [{
                "id": "s", "name": "grill-me", "summary": "", "primaryClient": "shared",
                "compatibleClients": [], "scope": "global", "status": "available",
                "path": "/h/.agents/skills/grill-me/SKILL.md",
                "canonicalPath": "/h/.agents/skills/grill-me/SKILL.md", "isSymlink": false,
                "origin": "shared", "sourcePrecedence": 100, "fingerprint": "f",
                "group": {"id": "g", "mountCount": 1, "copyCount": 2, "drift": "content",
                          "canKeep": can_keep}
            }]
        }))
        .unwrap()
    }

    fn record(copies: usize) -> (Record, Location) {
        let location = Location {
            id: "s".into(),
            path: "/h/.agents/skills/grill-me/SKILL.md".into(),
            canonical_path: "/h/.agents/skills/grill-me/SKILL.md".into(),
            is_symlink: false,
        };
        let mut rec = Record::new(Kind::Skill, "s", "grill-me", None);
        rec.path = location.path.clone();
        rec.copy_count = copies;
        rec.locations = vec![location.clone()];
        (rec, location)
    }

    #[test]
    fn keep_is_offered_only_where_the_scan_allows_it() {
        let (rec, location) = record(2);
        let request = keep_request(&rec, &location, &snapshot(true)).expect("offered");
        assert_eq!(
            request.args,
            [
                "dedupe",
                "grill-me",
                "--keep",
                "/h/.agents/skills/grill-me/SKILL.md"
            ]
        );
        assert_eq!(keep_selected(&rec, &snapshot(true)), Some(request));
        assert!(keep_request(&rec, &location, &snapshot(false)).is_none());
        let (single, location) = record(1);
        assert!(keep_request(&single, &location, &snapshot(true)).is_none());
    }

    #[test]
    fn plan_rows_name_files_not_contents() {
        let plan: DedupePlan = serde_json::from_value(json!({
            "operation": "dedupe", "skill": "grill-me",
            "keep": {"folder": "/h/.agents/skills/grill-me", "clients": ["shared"]},
            "replace": [{"folder": "/h/.claude/skills/grill-me", "clients": ["claude"],
                         "backup": "01-claude-skills-grill-me", "linkTo": "/h/.agents/skills/grill-me",
                         "differences": {"changed": ["SKILL.md"], "onlyHere": ["notes.md"],
                                         "onlyKept": [], "more": 0, "incomplete": false}}],
            "skipped": [{"folder": "/w/.claude/skills/grill-me", "clients": ["claude"],
                         "reason": "a project copy"}],
            "backup": "/h/.local/state/loadglass/backups",
            "undo": "loadglass manage undo-dedupe"
        }))
        .unwrap();
        let rows = plan_rows(&plan, &|p: &str| p.replace("/h/", "~/"));
        let text: Vec<String> = rows.iter().map(|(l, v, _)| format!("{l}|{v}")).collect();
        assert_eq!(text[0], "Keep|~/.agents/skills/grill-me  (shared)");
        assert!(text.iter().any(|r| r.contains("SKILL.md")));
        assert!(text.iter().any(|r| r.contains("notes.md")));
        assert!(text.iter().any(|r| r.contains("a project copy")));
        assert!(text.last().unwrap().contains("undo-dedupe"));
    }
}
