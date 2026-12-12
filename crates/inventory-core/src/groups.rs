//! Mounts, copies, and drift for skills that share a name.
//!
//! - A *mount* is one path that reaches a skill file; symlinks make several
//!   mounts of one real file (Omarchy links one folder into many clients).
//! - A *copy* is a distinct real file with the same skill name.
//! - *Drift* compares the loaded copies (inactive caches are ignored):
//!   `version` when declared versions differ, `content` when the files differ,
//!   otherwise `none`.

use std::collections::{BTreeMap, BTreeSet};

use crate::model::{SkillGroupRecord, SkillRecord};
use crate::util::stable_id;

pub(crate) fn apply(skills: &mut [SkillRecord]) {
    let mut mounts: BTreeMap<String, usize> = BTreeMap::new();
    for skill in skills.iter() {
        *mounts.entry(skill.canonical_path.clone()).or_default() += 1;
    }

    #[derive(Default)]
    struct Copies<'a> {
        files: BTreeSet<&'a str>,
        contents: BTreeSet<&'a str>,
        versions: BTreeSet<&'a str>,
    }
    let mut by_name: BTreeMap<String, Copies<'_>> = BTreeMap::new();
    for skill in skills.iter() {
        let inactive = skill
            .control
            .as_ref()
            .is_some_and(|control| control.state == "inactive");
        if inactive {
            continue;
        }
        let entry = by_name.entry(skill.name.to_lowercase()).or_default();
        entry.files.insert(skill.canonical_path.as_str());
        if let Some(print) = skill.content_fingerprint.as_deref() {
            entry.contents.insert(print);
        }
        if let Some(version) = skill.version.as_deref() {
            entry.versions.insert(version);
        }
    }
    let summary: BTreeMap<String, (usize, &'static str)> = by_name
        .into_iter()
        .map(|(name, copies)| {
            let drift = if copies.versions.len() > 1 {
                "version"
            } else if copies.contents.len() > 1 {
                "content"
            } else {
                "none"
            };
            (name, (copies.files.len(), drift))
        })
        .collect();

    for skill in skills.iter_mut() {
        let key = skill.name.to_lowercase();
        let (copy_count, drift) = summary.get(&key).copied().unwrap_or((1, "none"));
        skill.group = Some(SkillGroupRecord {
            id: stable_id("skill-group", &key),
            mount_count: mounts.get(&skill.canonical_path).copied().unwrap_or(1),
            copy_count: copy_count.max(1),
            drift: drift.into(),
            can_keep: false,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::ControlRecord;

    fn skill(
        name: &str,
        canonical: &str,
        content: &str,
        version: Option<&str>,
        state: &str,
    ) -> SkillRecord {
        let mut record: SkillRecord = serde_json::from_value(serde_json::json!({
            "id": format!("{name}-{canonical}"), "name": name, "summary": "", "primaryClient": "claude",
            "compatibleClients": [], "scope": "global", "status": "available",
            "path": canonical, "canonicalPath": canonical, "isSymlink": false,
            "origin": "user", "sourcePrecedence": 0, "fingerprint": "f",
            "contentFingerprint": content
        }))
        .unwrap();
        record.version = version.map(str::to_owned);
        record.control = Some(ControlRecord {
            installed_by: "user".into(),
            group: None,
            linked_from: None,
            installer: None,
            state: state.into(),
            enabled: None,
            can_disable: "yes".into(),
            can_remove: "yes".into(),
            how: None,
            config_path: None,
            plugin_id: None,
            disabled_for: None,
            manage_actions: Vec::new(),
            toggle_for: None,
        });
        record
    }

    #[test]
    fn groups_count_mounts_copies_and_drift() {
        let mut skills = vec![
            // One real file reached through two paths (a symlink mount).
            skill("Shared", "/a/shared", "c1", None, "active"),
            skill("shared", "/a/shared", "c1", None, "active"),
            // Identical copy elsewhere.
            skill("shared", "/b/shared", "c1", None, "active"),
            // Diverged copy, and a stale cache that must not count.
            skill("edited", "/a/edited", "c2", None, "active"),
            skill("edited", "/b/edited", "c3", None, "active"),
            skill("edited", "/cache/edited", "c4", None, "inactive"),
            // Version drift wins over content drift.
            skill("versioned", "/a/v", "c5", Some("1.0"), "active"),
            skill("versioned", "/b/v", "c6", Some("2.0"), "active"),
            skill("alone", "/a/alone", "c7", None, "active"),
        ];
        apply(&mut skills);
        let g = |i: usize| skills[i].group.clone().unwrap();
        assert_eq!(g(0).mount_count, 2);
        assert_eq!(g(0).copy_count, 2);
        assert_eq!(g(0).drift, "none");
        assert_eq!(g(0).id, g(2).id, "case-insensitive name grouping");
        assert_eq!(g(3).copy_count, 2, "inactive cache excluded");
        assert_eq!(g(3).drift, "content");
        assert_eq!(g(6).drift, "version");
        assert_eq!(g(8).copy_count, 1);
        assert_eq!(g(8).drift, "none");
    }
}
