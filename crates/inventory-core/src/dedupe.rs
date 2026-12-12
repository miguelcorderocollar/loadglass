//! Rules for "keep one copy of a skill, link the others to it" (ADR-024).
//!
//! The scanner uses them to mark, from snapshot evidence alone, which copies
//! can be kept (`group.canKeep`), so every surface offers the action only
//! where it does something. `loadglass manage dedupe` uses the same rules to
//! plan, and adds the disk checks (real folders, nothing changed since).

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use crate::model::SkillRecord;

/// Agents documented to load a skill folder that is a symlink to a folder
/// elsewhere (checked 2026-12-08; evidence in ADR-024). A copy read by any
/// other agent is replaced only when that agent also reads the kept copy
/// directly, so linking never hides a skill from an agent.
pub const FOLLOWS_SYMLINKS: &[&str] = &[
    "claude",        // code.claude.com/docs/en/skills
    "cline-cli",     // cline SDK user-instruction-config-loader.ts
    "codex",         // Codex skills docs; folder links, not a linked SKILL.md
    "copilot",       // github/copilot-cli#1090 (fixed 2026-04)
    "crush",         // charmbracelet/crush internal/skills (fastwalk Follow)
    "factory-droid", // Factory-AI/factory#48
    "gemini-cli",    // `gemini skills link` creates folder symlinks
    "opencode",      // anomalyco/opencode#27027 (followSymlinks; not Windows)
    "pi",            // pi coding-agent core/skills.ts
    "qwen-code",     // QwenLM/qwen-code#2415, PR #3915
];

/// One distinct real folder holding a copy, with every record that reaches it.
pub struct Copy<'a> {
    pub folder: PathBuf,
    pub records: Vec<&'a SkillRecord>,
}

impl Copy<'_> {
    /// The record found at the folder itself, else the first mount.
    pub fn primary(&self) -> &SkillRecord {
        self.records
            .iter()
            .find(|r| !r.is_symlink)
            .copied()
            .unwrap_or(self.records[0])
    }

    /// The agents whose folders hold this copy or a link to it.
    pub fn clients(&self) -> Vec<String> {
        self.records
            .iter()
            .map(|r| r.primary_client.clone())
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect()
    }

    /// Every agent that loads this folder, directly or through a mount.
    pub fn readers(&self) -> BTreeSet<&str> {
        clients_of(self.records.iter().copied())
    }

    /// Agents that load this folder at its own path, not through a link.
    pub fn direct_readers(&self) -> BTreeSet<&str> {
        clients_of(self.records.iter().copied().filter(|r| !r.is_symlink))
    }

    /// Who installed the copy: a tool's claim on any mount wins over `user`.
    pub fn installed_by(&self) -> &str {
        self.records
            .iter()
            .filter_map(|r| r.control.as_ref())
            .map(|c| c.installed_by.as_str())
            .find(|by| *by != "user" && *by != "unknown")
            .or_else(|| {
                self.primary()
                    .control
                    .as_ref()
                    .map(|c| c.installed_by.as_str())
            })
            .unwrap_or("unknown")
    }
}

fn clients_of<'r>(records: impl Iterator<Item = &'r SkillRecord>) -> BTreeSet<&'r str> {
    records
        .flat_map(|r| std::iter::once(&r.primary_client).chain(&r.compatible_clients))
        .map(String::as_str)
        .filter(|c| *c != "shared")
        .collect()
}

pub fn folder_of(path: &str) -> Option<PathBuf> {
    Path::new(path).parent().map(Path::to_path_buf)
}

/// `None` for a global record; the scanned workspace root (else the
/// workspace name) for a project record.
pub fn workspace_of(record: &SkillRecord, workspaces: &[String]) -> Option<String> {
    if record.scope != "workspace" {
        return None;
    }
    workspaces
        .iter()
        .filter(|root| Path::new(&record.path).starts_with(root))
        .max_by_key(|root| root.len())
        .cloned()
        .or_else(|| record.workspace_name.clone())
        .or_else(|| Some(String::new()))
}

fn inactive(record: &SkillRecord) -> bool {
    record
        .control
        .as_ref()
        .is_some_and(|c| c.state == "inactive")
}

fn same_group(a: &SkillRecord, b: &SkillRecord) -> bool {
    match (a.group.as_ref(), b.group.as_ref()) {
        (Some(x), Some(y)) => x.id == y.id,
        _ => a.name.eq_ignore_ascii_case(&b.name),
    }
}

/// The active copies of `kept`'s skill, one per real folder.
pub fn copies_of<'a>(skills: &'a [SkillRecord], kept: &SkillRecord) -> Vec<Copy<'a>> {
    let mut by_folder: BTreeMap<PathBuf, Vec<&SkillRecord>> = BTreeMap::new();
    for record in skills {
        if !same_group(record, kept) || inactive(record) {
            continue;
        }
        if let Some(folder) = folder_of(&record.canonical_path) {
            by_folder.entry(folder).or_default().push(record);
        }
    }
    by_folder
        .into_iter()
        .map(|(folder, records)| Copy { folder, records })
        .collect()
}

/// Why a copy cannot be the one the others link to: its owner (`plugin`,
/// `harness`, `sync`), whose folder moves or is replaced on update.
pub fn keep_blocker<'a>(copy: &'a Copy<'_>) -> Option<&'a str> {
    let owner = copy.installed_by();
    matches!(owner, "plugin" | "harness" | "sync").then_some(owner)
}

/// Why `other` is left alone when `kept` is kept.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Blocker {
    /// `other` is a project copy and the kept one global.
    ProjectCopy,
    /// `other` is global and the kept one a project copy.
    GlobalCopy,
    /// Both are project copies, in different projects.
    OtherProject,
    /// A tool would re-create it: its `installedBy`.
    Owner(String),
    /// An agent reads it that may not follow links and does not read the kept copy.
    Reader(String),
    /// One folder is inside the other.
    Nested,
}

pub fn replace_blocker(
    kept: &Copy<'_>,
    other: &Copy<'_>,
    workspaces: &[String],
) -> Option<Blocker> {
    let kept_ws = workspace_of(kept.primary(), workspaces);
    let other_ws = workspace_of(other.primary(), workspaces);
    if kept_ws != other_ws {
        return Some(match (kept_ws, other_ws) {
            (None, Some(_)) => Blocker::ProjectCopy,
            (Some(_), None) => Blocker::GlobalCopy,
            _ => Blocker::OtherProject,
        });
    }
    let owner = other.installed_by();
    if matches!(
        owner,
        "skills-cli" | "plugin" | "harness" | "sync" | "distro"
    ) {
        return Some(Blocker::Owner(owner.to_owned()));
    }
    let kept_readers = kept.direct_readers();
    if let Some(reader) = other
        .readers()
        .into_iter()
        .find(|r| !FOLLOWS_SYMLINKS.contains(r) && !kept_readers.contains(r))
    {
        return Some(Blocker::Reader(reader.to_owned()));
    }
    if kept.folder.starts_with(&other.folder) || other.folder.starts_with(&kept.folder) {
        return Some(Blocker::Nested);
    }
    None
}

/// Mark `group.canKeep` on each record whose copy can be kept with at least
/// one other copy to link. Snapshot evidence only; the CLI re-checks disk.
pub(crate) fn mark_keepable(skills: &mut [SkillRecord], workspaces: &[String]) {
    let mut keepable: BTreeSet<String> = BTreeSet::new();
    for record in skills.iter() {
        let several = record.group.as_ref().is_some_and(|g| g.copy_count > 1);
        if !several || record.is_symlink || inactive(record) {
            continue;
        }
        let copies = copies_of(skills, record);
        let Some(kept) = folder_of(&record.canonical_path)
            .and_then(|folder| copies.iter().find(|c| c.folder == folder))
        else {
            continue;
        };
        if keep_blocker(kept).is_some() {
            continue;
        }
        let any = copies
            .iter()
            .filter(|c| c.folder != kept.folder)
            .any(|other| replace_blocker(kept, other, workspaces).is_none());
        if any {
            keepable.insert(record.id.clone());
        }
    }
    for record in skills.iter_mut() {
        if let Some(group) = record.group.as_mut() {
            group.can_keep = keepable.contains(&record.id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{ControlRecord, SkillGroupRecord};

    fn skill(
        id: &str,
        path: &str,
        client: &str,
        readers: &[&str],
        by: &str,
        scope: &str,
    ) -> SkillRecord {
        let mut record: SkillRecord = serde_json::from_value(serde_json::json!({
            "id": id, "name": "grill-me", "summary": "", "primaryClient": client,
            "compatibleClients": readers, "scope": scope, "status": "available",
            "path": path, "canonicalPath": path, "isSymlink": false,
            "origin": "native", "sourcePrecedence": 0, "fingerprint": "f"
        }))
        .unwrap();
        record.control = Some(ControlRecord {
            installed_by: by.into(),
            group: None,
            linked_from: None,
            installer: None,
            state: "active".into(),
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
        record.group = Some(SkillGroupRecord {
            id: "g".into(),
            mount_count: 1,
            copy_count: 2,
            drift: "content".into(),
            can_keep: false,
        });
        record
    }

    fn keepable(skills: &mut [SkillRecord], workspaces: &[String]) -> Vec<String> {
        mark_keepable(skills, workspaces);
        skills
            .iter()
            .filter(|s| s.group.as_ref().is_some_and(|g| g.can_keep))
            .map(|s| s.id.clone())
            .collect()
    }

    #[test]
    fn only_copies_with_something_to_link_can_be_kept() {
        // The skills CLI copy can be kept; the hand-made one cannot, because
        // the only other copy belongs to the skills CLI.
        let mut skills = vec![
            skill(
                "shared",
                "/h/.agents/skills/g/SKILL.md",
                "shared",
                &["claude", "cursor"],
                "skills-cli",
                "global",
            ),
            skill(
                "claude",
                "/h/.claude/skills/g/SKILL.md",
                "claude",
                &["claude", "cursor"],
                "user",
                "global",
            ),
        ];
        assert_eq!(keepable(&mut skills, &[]), ["shared"]);
    }

    #[test]
    fn scope_and_readers_limit_what_links() {
        let mut skills = vec![
            skill(
                "claude",
                "/h/.claude/skills/g/SKILL.md",
                "claude",
                &["claude", "amp"],
                "user",
                "global",
            ),
            skill(
                "codex",
                "/h/.codex/skills/g/SKILL.md",
                "codex",
                &["codex"],
                "user",
                "global",
            ),
            skill(
                "proj",
                "/w/.claude/skills/g/SKILL.md",
                "claude",
                &["claude"],
                "user",
                "workspace",
            ),
        ];
        // Keeping Codex would hide the skill from Amp; the project copy has
        // no other copy in its project.
        assert_eq!(keepable(&mut skills, &["/w".into()]), ["claude"]);
        let kept = copies_of(&skills, &skills[1]);
        let (codex, claude) = (&kept[1], &kept[0]);
        assert_eq!(
            replace_blocker(codex, claude, &[]),
            Some(Blocker::Reader("amp".into()))
        );
    }

    #[test]
    fn plugin_copies_are_never_kept() {
        let mut skills = vec![
            skill(
                "plugin",
                "/h/.claude/plugins/p/skills/g/SKILL.md",
                "claude",
                &["claude"],
                "plugin",
                "global",
            ),
            skill(
                "user",
                "/h/.codex/skills/g/SKILL.md",
                "codex",
                &["codex"],
                "user",
                "global",
            ),
        ];
        assert!(keepable(&mut skills, &[]).is_empty());
    }
}
