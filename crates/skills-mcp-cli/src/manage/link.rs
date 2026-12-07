//! Native safe operation: symlink an existing skill folder into another
//! client's global skills directory. It never overwrites, never follows the
//! target, and prints how to undo.

use super::{Plan, Registry, quote, skills_named, validate_client, validate_name};
use inventory_core::InventorySnapshot;
use serde::Serialize;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct LinkPlan {
    /// The existing skill folder (the directory holding `SKILL.md`).
    pub(crate) source: String,
    /// The symlink to create.
    pub(crate) target: String,
    /// Whether the client's skills directory must be created first.
    pub(crate) creates_parent: bool,
    pub(crate) undo: String,
}

pub(super) fn plan(
    skill: &str,
    to: &str,
    from: Option<&str>,
    registry: &Registry,
    snapshot: &InventorySnapshot,
) -> Result<Plan, String> {
    let skill = validate_name("skill name", skill)?;
    let client = validate_client(registry, to)?;
    let Some(dir) = registry.skill_dir(client) else {
        return Err(format!(
            "client `{client}` has no global skills directory in the registry; nothing to link into"
        ));
    };
    let folders: BTreeSet<PathBuf> = skills_named(snapshot, skill)
        .into_iter()
        .filter(|r| from.is_none_or(|from| r.primary_client == from))
        .filter_map(|r| Path::new(&r.canonical_path).parent().map(Path::to_path_buf))
        .collect();
    let source = match folders.len() {
        0 => {
            return Err(format!(
                "no active skill named `{skill}` in the current scan; check `skills-mcp-visualizer ls`"
            ));
        }
        1 => folders.into_iter().next().expect("one folder"),
        _ => {
            let candidates: Vec<String> = skills_named(snapshot, skill)
                .into_iter()
                .map(|r| r.primary_client.clone())
                .collect::<BTreeSet<_>>()
                .into_iter()
                .collect();
            return Err(format!(
                "`{skill}` exists in {} different folders; choose one with --from {}",
                folders.len(),
                candidates.join(" | ")
            ));
        }
    };
    if source.starts_with(dir) {
        return Err(format!(
            "`{skill}` already lives in {client}'s skills directory"
        ));
    }
    let folder_name = source
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| "skill folder has no usable name".to_owned())?;
    validate_name("skill folder name", folder_name)?;
    let target = dir.join(folder_name);
    refuse_existing(&target)?;
    let target_text = target.display().to_string();
    Ok(Plan {
        action: "link".into(),
        explanation: format!(
            "Symlink the `{skill}` folder into {client}'s global skills directory; nothing is copied or overwritten."
        ),
        command: None,
        link: Some(LinkPlan {
            source: source.display().to_string(),
            undo: format!("rm {}", quote(&target_text)),
            target: target_text,
            creates_parent: !dir.exists(),
        }),
        notes: Vec::new(),
    })
}

fn refuse_existing(target: &Path) -> Result<(), String> {
    // `symlink_metadata` sees dangling links too.
    if std::fs::symlink_metadata(target).is_ok() {
        return Err(format!(
            "refusing to link: {} already exists; remove it yourself first if you want to replace it",
            target.display()
        ));
    }
    Ok(())
}

/// Create the planned link. Re-checks the target so a race cannot overwrite.
pub(crate) fn create(plan: &LinkPlan) -> Result<(), String> {
    let target = Path::new(&plan.target);
    refuse_existing(target)?;
    if let Some(parent) = target.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("could not create {}: {e}", parent.display()))?;
    }
    symlink(Path::new(&plan.source), target)
        .map_err(|e| format!("could not create link {}: {e}", target.display()))
}

#[cfg(unix)]
fn symlink(source: &Path, target: &Path) -> std::io::Result<()> {
    std::os::unix::fs::symlink(source, target)
}

#[cfg(not(unix))]
fn symlink(_source: &Path, _target: &Path) -> std::io::Result<()> {
    Err(std::io::Error::new(
        std::io::ErrorKind::Unsupported,
        "manage link is only supported on Unix hosts",
    ))
}
