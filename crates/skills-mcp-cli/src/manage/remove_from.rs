//! `manage skills remove NAME --from CLIENT`: remove one agent's copy of a
//! skill, with whatever owns that copy.
//!
//! - A copy the skills CLI installed (its folder or its link) →
//!   `npx skills remove NAME --agent ID`, so its lock stays right
//!   (`shared`, the `~/.agents/skills` folder every agent reads, is removed
//!   for every agent).
//! - A link you made in the agent's global skills folder → `unlink` (only
//!   the link goes; the folder it points to stays).
//! - A real folder no tool owns → moved to the dated backup folder `dedupe`
//!   uses, never deleted; `undo-dedupe` moves it back.
//! - Anything a tool would re-create (a plugin, the agent itself, a sync,
//!   the OS) is refused with what to do instead.

use super::{
    Plan, Registry, Tool, delegated, link, npx, owned_by_skills_cli, quote, skills_named,
    validate_client, validate_name,
};
use inventory_core::dedupe::folder_of;
use inventory_core::{InventorySnapshot, SkillRecord};
use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

/// The folder every agent reading `~/.agents/skills` shares.
const SHARED: &str = "shared";

pub(super) fn plan(
    name: &str,
    from: &str,
    global: bool,
    registry: &Registry,
    snapshot: &InventorySnapshot,
) -> Result<Plan, String> {
    let name = validate_name("skill name", name)?;
    let home = registry.home.display().to_string();
    // Paths in messages use `~`, like the rest of `manage`.
    let t = |path: &Path| super::run::tilde(&path.display().to_string(), Some(&home));
    let from = if from == SHARED {
        SHARED
    } else {
        validate_client(registry, from)?
    };
    let named: Vec<&SkillRecord> = skills_named(snapshot, name)
        .into_iter()
        .filter(|r| !global || r.scope == "global")
        .collect();
    if named.is_empty() {
        return Err(format!(
            "no active {}skill named `{name}` in the current scan; check `loadglass ls`",
            if global { "global " } else { "" }
        ));
    }
    let here: Vec<&SkillRecord> = named
        .iter()
        .copied()
        .filter(|r| r.primary_client == from)
        .collect();
    let folders: BTreeSet<String> = here
        .iter()
        .filter_map(|r| folder_of(&r.path))
        .map(|f| t(&f))
        .collect();
    let record = match (here.as_slice(), folders.len()) {
        ([], _) => return Err(not_here(name, from, global, &named, &t)),
        (_, 1) => here[0],
        _ => {
            return Err(format!(
                "`{name}` is in {} folders of {from}: {}; add --global for the global one",
                folders.len(),
                folders.into_iter().collect::<Vec<_>>().join(", ")
            ));
        }
    };
    let folder = folder_of(&record.path).unwrap_or_default();

    if owned_by_skills_cli(record) {
        let lock_global = record
            .lockfile_provenance
            .as_ref()
            .and_then(|l| l.lock_scope.as_deref())
            == Some("global");
        let mut args = vec!["remove".to_owned(), name.to_owned()];
        let explanation = if from == SHARED {
            format!(
                "Remove `{name}` with the skills CLI; it lives in the shared ~/.agents/skills folder, so every agent reading that folder loses it."
            )
        } else {
            args.push("--agent".to_owned());
            args.push(registry.agent_for(from, Tool::Skills)?.to_owned());
            format!("Remove `{name}` from {from} with the skills CLI; other agents keep it.")
        };
        if lock_global || record.scope == "global" {
            args.push("--global".to_owned());
        }
        args.push("--yes".to_owned());
        let mut plan = delegated("skills.remove", explanation, npx(Tool::Skills, args));
        if from != SHARED {
            plan.notes.push(format!(
                "Turning it off instead keeps it installed: `loadglass manage skills disable {name} --client {from}`."
            ));
        }
        return Ok(plan);
    }

    // The entry itself, not an ancestor: `~/.claude/skills` may be a link
    // into a dotfiles repository while the skill folder in it is real.
    if is_link(&folder) {
        let in_dir = registry
            .skill_dir(from)
            .is_some_and(|dir| folder.parent() == Some(dir));
        if !in_dir {
            return Err(format!(
                "{} is a link outside {from}'s global skills folder; remove it yourself with `rm {}`",
                t(&folder),
                quote(&t(&folder))
            ));
        }
        let mut plan = link::plan_unlink(name, from, registry, snapshot)?;
        plan.notes.push(format!(
            "{} in {from} is a link, so only the link is removed.",
            t(&folder)
        ));
        return Ok(plan);
    }

    let owner = record
        .control
        .as_ref()
        .map_or("unknown", |c| c.installed_by.as_str());
    if let Some(reason) = recreated_by(owner, record) {
        return Err(format!("refusing to remove `{name}` from {from}: {reason}"));
    }
    if !fs::symlink_metadata(&folder).is_ok_and(|m| m.is_dir()) {
        return Err(format!(
            "{} is not a folder on disk any more; rescan and try again",
            t(&folder)
        ));
    }
    // Links other agents made to this folder would dangle.
    let real = folder_of(&record.canonical_path).unwrap_or_else(|| folder.clone());
    let linked: BTreeSet<&str> = named
        .iter()
        .filter(|r| r.id != record.id)
        .filter(|r| folder_of(&r.path).is_some_and(|f| is_link(&f)))
        .filter(|r| folder_of(&r.canonical_path).as_deref() == Some(real.as_path()))
        .map(|r| r.primary_client.as_str())
        .collect();
    if !linked.is_empty() {
        let list = linked.into_iter().collect::<Vec<_>>();
        return Err(format!(
            "refusing to remove {}: {} link to it and would lose the skill; unlink them first (`loadglass manage unlink {name} --from {}`)",
            t(&folder),
            list.join(", "),
            list[0]
        ));
    }
    let readers: Vec<String> = std::iter::once(&record.primary_client)
        .chain(&record.compatible_clients)
        .filter(|c| !c.is_empty() && *c != SHARED)
        .cloned()
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    let mut plan = super::dedupe::plan_remove(name, record, &folder, readers.clone(), registry);
    if readers.len() > 1 || from == SHARED {
        // Agents that read the folder directly are not blocked, only named.
        plan.explanation.push_str(&format!(
            " Every agent reading this folder loses it: {}.",
            readers.join(", ")
        ));
        plan.notes.push(format!(
            "{} read this folder directly, so removing it here removes it for them too; to keep it for them, turn it off only for {from} with `loadglass manage skills disable {name} --client {from}`.",
            readers.join(", ")
        ));
    }
    Ok(plan)
}

/// Whether the entry at `path` is itself a symlink (ancestors not counted).
fn is_link(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_symlink())
}

/// Why a tool would put the folder back, for owners other than you.
fn recreated_by(owner: &str, record: &SkillRecord) -> Option<String> {
    let installer = record
        .control
        .as_ref()
        .and_then(|c| c.installer.as_deref())
        .unwrap_or("");
    let how = record
        .control
        .as_ref()
        .and_then(|c| c.how.as_deref())
        .map(|how| format!(" {how}"))
        .unwrap_or_default();
    match owner {
        "user" | "unknown" | "" => None,
        "plugin" => Some(format!(
            "it comes with the plugin `{installer}`, which would restore it; disable or remove the plugin instead.{how}"
        )),
        "harness" => Some(format!(
            "it ships with the agent itself and comes back on update.{how}"
        )),
        "sync" => Some(format!(
            "it is synced from your account and comes back on the next sync.{how}"
        )),
        "distro" => Some(format!(
            "it is installed by the OS ({}) and comes back on update.{how}",
            if installer.is_empty() {
                "a system package"
            } else {
                installer
            }
        )),
        other => Some(format!(
            "it is managed by {other}{}, which would put it back; change it there.{how}",
            if installer.is_empty() {
                String::new()
            } else {
                format!(" ({installer})")
            }
        )),
    }
}

/// `from` has no copy of its own: say who has one, and how `from` reads it.
fn not_here(
    name: &str,
    from: &str,
    global: bool,
    named: &[&SkillRecord],
    t: &dyn Fn(&Path) -> String,
) -> String {
    let flag = if global { " --global" } else { "" };
    if let Some(shared) = named
        .iter()
        .find(|r| r.compatible_clients.iter().any(|c| c == from))
    {
        let folder = folder_of(&shared.path).map(|f| t(&f)).unwrap_or_default();
        return format!(
            "{from} has no copy of its own; it reads `{name}` from {}'s copy at {folder}, which other agents read too. \
             Remove it for every agent with `loadglass manage skills remove {name} --from {}{flag}`, \
             or turn it off only for {from} with `loadglass manage skills disable {name} --client {from}`",
            shared.primary_client, shared.primary_client
        );
    }
    let holders: BTreeSet<&str> = named.iter().map(|r| r.primary_client.as_str()).collect();
    format!(
        "{from} has no copy of `{name}`; it is in: {}",
        holders.into_iter().collect::<Vec<_>>().join(", ")
    )
}
