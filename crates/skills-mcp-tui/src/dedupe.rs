//! `S` in the inspector's Location list: keep the selected copy of a skill
//! that has several copies and link the others to it
//! (`loadglass manage dedupe NAME --keep PATH`). The CLI's dry run shows the
//! exact plan, which files differ, and the backups; nothing runs before you
//! confirm, and the CLI repeats every check made here.

use crate::manage::{ManageRequest, manage_name};
use crate::model::Row;
use inventory_core::InventorySnapshot;

/// The path `S` keeps: the row's own file, when the scan says this copy can
/// be kept with at least one other copy to link (`group.canKeep`).
pub fn keep_path(row: &Row, snapshot: &InventorySnapshot) -> Option<String> {
    if row.kind != "skill" || row.copy_count < 2 || row.owner == "inactive" {
        return None;
    }
    manage_name(row)?;
    let record = snapshot.skills.iter().find(|r| r.path == row.path)?;
    let keepable = !record.is_symlink && record.group.as_ref().is_some_and(|g| g.can_keep);
    (keepable && row.path.starts_with('/')).then(|| row.path.clone())
}

pub fn request(row: &Row, snapshot: &InventorySnapshot) -> Option<ManageRequest> {
    let path = keep_path(row, snapshot)?;
    let name = manage_name(row)?;
    Some(ManageRequest {
        label: format!("keep this one: link the other copies of {name} to it"),
        args: vec!["dedupe".into(), name, "--keep".into(), path],
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn snapshot(can_keep: bool, symlink: bool) -> InventorySnapshot {
        serde_json::from_value(json!({
            "schemaVersion": 3,
            "producer": {"name":"loadglass","version":"0.1.0","os":"linux","arch":"x86_64"},
            "scan": {"status":"complete","startedAt":"","completedAt":"","cwd":"/tmp","workspaces":[],
                     "limits":{"maxFileBytes":1,"maxEntriesPerSource":1,"maxDepth":1,"timeoutMs":1},
                     "scannedSources":0},
            "sources": [], "mcps": [], "plugins": [], "marketplaces": [], "diagnostics": [],
            "skills": [{
                "id": "s", "name": "grill-me", "summary": "", "primaryClient": "claude",
                "compatibleClients": [], "scope": "global", "status": "available",
                "path": "/h/.claude/skills/grill-me/SKILL.md",
                "canonicalPath": "/h/.claude/skills/grill-me/SKILL.md", "isSymlink": symlink,
                "origin": "native", "sourcePrecedence": 100, "fingerprint": "f",
                "group": {"id": "g", "mountCount": 1, "copyCount": 2, "drift": "content",
                          "canKeep": can_keep}
            }]
        }))
        .unwrap()
    }

    fn row(copies: usize) -> Row {
        Row {
            kind: "skill".into(),
            name: "grill-me".into(),
            path: "/h/.claude/skills/grill-me/SKILL.md".into(),
            owner: "user".into(),
            copy_count: copies,
            ..Row::default()
        }
    }

    #[test]
    fn offered_only_for_a_real_keepable_copy_among_several() {
        let request = request(&row(2), &snapshot(true, false)).expect("offered");
        assert_eq!(
            request.args,
            [
                "dedupe",
                "grill-me",
                "--keep",
                "/h/.claude/skills/grill-me/SKILL.md"
            ]
        );
        assert!(request.args.iter().all(|a| a != "--yes"));
        assert!(keep_path(&row(1), &snapshot(true, false)).is_none());
        assert!(keep_path(&row(2), &snapshot(false, false)).is_none());
        assert!(keep_path(&row(2), &snapshot(true, true)).is_none());
    }
}
