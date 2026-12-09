//! Native operation: keep one copy of a skill and replace the other copies
//! with a symlink to it (`manage dedupe`), and its inverse
//! (`manage undo-dedupe`). See ADR-024.
//!
//! Safety rules, all checked while planning and again right before each
//! change:
//!
//! - Only real folders are replaced; each is *moved* to a dated backup
//!   (`<state>/loadglass/backups/<UTC time>/`), never deleted, and a
//!   `manifest.json` written after every step makes a partial run undoable.
//! - Copies a tool would re-create (the skills CLI lock, a plugin, a client's
//!   bundled skills, an account sync, the OS) are skipped with the command
//!   that should change them instead.
//! - Global and project copies never link to each other: a global copy keeps
//!   other global copies; a project copy keeps copies in the same project.
//! - A copy read by an agent that does not follow symlinked skill folders is
//!   skipped, so linking never hides a skill from an agent.
//! - The content comparison lists file names only, never contents.

use super::{Plan, Registry, home_flag, quote, skills_named, validate_name};
use inventory_core::dedupe::{Blocker, Copy, copies_of, folder_of, keep_blocker, replace_blocker};
use inventory_core::{InventorySnapshot, SkillRecord};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

/// Most names listed per difference kind; the rest are counted.
const MAX_LISTED: usize = 8;
/// Bounds for the comparison walk, so a huge folder cannot stall a plan.
const MAX_ENTRIES: usize = 2_000;
const MAX_DEPTH: usize = 12;
const MAX_COMPARE_BYTES: u64 = 64 * 1024 * 1024;

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct DedupePlan {
    /// `dedupe` or `undo`.
    pub(crate) operation: &'static str,
    pub(crate) skill: String,
    /// The copy every replaced folder will link to (for `undo`, the copy the
    /// links point at).
    pub(crate) keep: KeptCopy,
    /// Folders to change, in order.
    pub(crate) replace: Vec<Replacement>,
    /// Other copies left alone, each with the reason.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub(crate) skipped: Vec<Skipped>,
    /// `dedupe`: the folder backups go under (a dated folder is created in
    /// it). `undo`: the backup folder being restored.
    pub(crate) backup: String,
    pub(crate) undo: String,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct KeptCopy {
    #[serde(skip_serializing_if = "String::is_empty")]
    pub(crate) id: String,
    pub(crate) folder: String,
    pub(crate) clients: Vec<String>,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub(crate) installed_by: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Replacement {
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub(crate) id: String,
    /// The folder that becomes a link (for `undo`, the link that is removed).
    pub(crate) folder: String,
    #[serde(default)]
    pub(crate) clients: Vec<String>,
    /// Where the folder is moved to (for `undo`, where it comes back from).
    pub(crate) backup: String,
    /// The kept folder the link points at.
    pub(crate) link_to: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) differences: Option<Differences>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Differences {
    /// Files in both copies whose contents differ (relative paths).
    pub(crate) changed: Vec<String>,
    /// Files only in this copy: they stay in the backup, not in the kept copy.
    pub(crate) only_here: Vec<String>,
    /// Files only in the kept copy.
    pub(crate) only_kept: Vec<String>,
    /// Files beyond the listed ones, across all three lists.
    pub(crate) more: usize,
    /// The folders were too large to compare completely.
    pub(crate) incomplete: bool,
}

impl Differences {
    pub(crate) fn identical(&self) -> bool {
        self.changed.is_empty()
            && self.only_here.is_empty()
            && self.only_kept.is_empty()
            && self.more == 0
            && !self.incomplete
    }
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Skipped {
    pub(crate) folder: String,
    pub(crate) clients: Vec<String>,
    pub(crate) reason: String,
}

/// What happened to one planned folder.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CopyOutcome {
    pub(crate) folder: String,
    /// `linked`, `restored`, `failed`, or `not-run` (stopped before it).
    pub(crate) status: &'static str,
    pub(crate) message: String,
}

// ---------------------------------------------------------------- planning

/// Resolve `--keep`: a record id, or a folder/`SKILL.md` path (absolute,
/// `~/…`, or relative to `cwd`), matched by where it is or what it reaches.
fn find_kept<'a>(
    candidates: &[&'a SkillRecord],
    keep: &str,
    home: &Path,
    cwd: &Path,
) -> Option<&'a SkillRecord> {
    if let Some(record) = candidates.iter().find(|r| r.id == keep) {
        return Some(record);
    }
    let path = match keep.strip_prefix("~/") {
        Some(rest) => home.join(rest),
        None => crate::util::absolutize(Path::new(keep), cwd),
    };
    let path = if path.file_name().is_some_and(|n| n == "SKILL.md") {
        path.parent().map(Path::to_path_buf).unwrap_or(path)
    } else {
        path
    };
    let real = fs::canonicalize(&path).ok();
    let at = |r: &&&SkillRecord| folder_of(&r.path).as_deref() == Some(path.as_path());
    let reaches = |r: &&&SkillRecord| {
        let canonical = folder_of(&r.canonical_path);
        canonical.as_deref() == Some(path.as_path())
            || (real.is_some() && canonical.as_deref() == real.as_deref())
    };
    candidates
        .iter()
        .find(at)
        .or_else(|| candidates.iter().find(reaches))
        .copied()
}

/// The reason a copy is left alone, with what to do instead.
fn blocker_reason(blocker: &Blocker, copy: &Copy<'_>, name: &str) -> String {
    let record = copy.primary();
    let installer = record
        .control
        .as_ref()
        .and_then(|c| c.installer.as_deref())
        .unwrap_or("");
    match blocker {
        Blocker::ProjectCopy => {
            "a project copy; projects keep their own skills, so a global copy never replaces one"
                .into()
        }
        Blocker::GlobalCopy => {
            "a global copy; a project copy never replaces one (the link would live in the repository)"
                .into()
        }
        Blocker::OtherProject => {
            "in another project; copies are only linked within one project".into()
        }
        Blocker::Owner(owner) => match owner.as_str() {
            "skills-cli" => {
                let global = record
                    .lockfile_provenance
                    .as_ref()
                    .and_then(|l| l.lock_scope.as_deref())
                    == Some("global");
                let flag = if global { " --global" } else { "" };
                format!(
                    "managed by the skills CLI, which would re-create it on its next update; \
                     keep this copy instead, or remove it first with \
                     `loadglass manage skills remove {name}{flag}`"
                )
            }
            "plugin" => format!(
                "comes with the plugin `{installer}`, which would restore it; \
                 keep this copy, or disable the plugin instead"
            ),
            "harness" => "ships with the agent itself and is restored on update".into(),
            "sync" => "synced from your account and restored on the next sync".into(),
            _ => format!(
                "installed by the OS ({}) and restored on update",
                if installer.is_empty() {
                    "a system package"
                } else {
                    installer
                }
            ),
        },
        Blocker::Reader(client) => format!(
            "read by {client}, which is not documented to load linked skill folders \
             and does not read the kept copy"
        ),
        Blocker::Nested => "nested inside the kept copy".into(),
    }
}

/// Why `kept` cannot be the copy the others link to.
fn keep_refusal(copy: &Copy<'_>) -> Option<String> {
    keep_blocker(copy).map(|owner| {
        match owner {
            "plugin" => {
                "it comes with a plugin, whose folder moves when the plugin updates; keep another copy"
            }
            "harness" => "it ships inside an agent and may move on update; keep another copy",
            _ => "it is synced from your account and may be replaced; keep another copy",
        }
        .to_owned()
    })
}

pub(crate) fn plan(
    skill: &str,
    keep: &str,
    registry: &Registry,
    snapshot: &InventorySnapshot,
    cwd: &Path,
) -> Result<Plan, String> {
    let name = validate_name("skill name", skill)?;
    if keep.chars().any(char::is_control) {
        return Err("--keep contains control characters".into());
    }
    let named = skills_named(snapshot, name);
    if named.is_empty() {
        return Err(format!(
            "no active skill named `{name}` in the current scan; check `loadglass ls`"
        ));
    }
    let kept = find_kept(&named, keep, &registry.home, cwd).ok_or_else(|| {
        let mut folders: Vec<String> = named
            .iter()
            .filter_map(|r| folder_of(&r.canonical_path))
            .map(|f| f.display().to_string())
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        folders.truncate(6);
        format!(
            "`{keep}` is not a copy of `{name}`; choose one of: {}",
            folders.join(", ")
        )
    })?;
    let all = copies_of(&snapshot.skills, kept);
    let kept_folder = folder_of(&kept.canonical_path).unwrap_or_default();
    let Some(kept_copy) = all.iter().find(|c| c.folder == kept_folder) else {
        return Err(format!("`{keep}` is not an active copy of `{name}`"));
    };
    if let Some(reason) = keep_refusal(kept_copy) {
        return Err(format!(
            "cannot keep {}: {reason}",
            kept_copy.folder.display()
        ));
    }
    if !is_real_dir(&kept_copy.folder) {
        return Err(format!(
            "the kept copy {} is not a folder on disk any more; rescan and try again",
            kept_copy.folder.display()
        ));
    }
    let workspaces = &snapshot.scan.workspaces;
    let mut replace = Vec::new();
    let mut skipped = Vec::new();
    for copy in all.iter().filter(|c| c.folder != kept_folder) {
        let folder = copy.folder.display().to_string();
        let skip = |reason: String| Skipped {
            folder: folder.clone(),
            clients: copy.clients(),
            reason,
        };
        if let Some(blocker) = replace_blocker(kept_copy, copy, workspaces) {
            skipped.push(skip(blocker_reason(&blocker, copy, name)));
            continue;
        }
        if !is_real_dir(&copy.folder) {
            skipped.push(skip("not a real folder (already a link?)".into()));
            continue;
        }
        replace.push(Replacement {
            id: copy.primary().id.clone(),
            folder: folder.clone(),
            clients: copy.clients(),
            backup: String::new(),
            link_to: kept_folder.display().to_string(),
            differences: Some(compare(&kept_folder, &copy.folder)),
        });
    }

    if replace.is_empty() {
        let mut message = format!(
            "nothing to link: `{name}` has no other copy that can be replaced by a link to {}",
            kept_folder.display()
        );
        for skip in &skipped {
            message.push_str(&format!("\n  {}: {}", skip.folder, skip.reason));
        }
        return Err(message);
    }
    let backups = registry.backups.display().to_string();
    for (index, replacement) in replace.iter_mut().enumerate() {
        replacement.backup = backup_entry_name(index, &replacement.folder);
    }
    Ok(Plan {
        action: "dedupe".into(),
        explanation: format!(
            "Keep one copy of `{name}` and replace {} other {} with a link to it; \
             each replaced folder is moved to a backup, not deleted.",
            replace.len(),
            if replace.len() == 1 { "copy" } else { "copies" }
        ),
        command: None,
        link: None,
        dedupe: Some(DedupePlan {
            operation: "dedupe",
            skill: name.to_owned(),
            keep: KeptCopy {
                id: kept_copy.primary().id.clone(),
                folder: kept_folder.display().to_string(),
                clients: kept_copy.clients(),
                installed_by: kept_copy.installed_by().to_owned(),
            },
            replace,
            skipped,
            backup: backups,
            // The dated folder is only named when the run starts.
            undo: format!(
                "loadglass manage undo-dedupe {}/<time of run>{}",
                quote(&registry.backups.display().to_string()),
                home_flag(registry.home_arg.as_deref())
            ),
        }),
        notes: Vec::new(),
        ..Plan::default()
    })
}

/// `manage skills remove NAME --from CLIENT` for a real folder no tool
/// owns: the same dated backup as `dedupe`, with no link made afterwards.
/// `undo-dedupe` moves it back.
pub(crate) fn plan_remove(
    name: &str,
    record: &SkillRecord,
    folder: &Path,
    clients: Vec<String>,
    registry: &Registry,
) -> Plan {
    let folder = folder.display().to_string();
    let backups = registry.backups.display().to_string();
    Plan {
        action: "skills.remove-copy".into(),
        explanation: format!(
            "Remove this copy of `{name}`: its folder is moved to a backup, not deleted, and no tool re-creates it."
        ),
        dedupe: Some(DedupePlan {
            operation: "remove",
            skill: name.to_owned(),
            keep: KeptCopy {
                id: String::new(),
                folder: String::new(),
                clients: Vec::new(),
                installed_by: String::new(),
            },
            replace: vec![Replacement {
                id: record.id.clone(),
                backup: backup_entry_name(0, &folder),
                folder,
                clients,
                link_to: String::new(),
                differences: None,
            }],
            skipped: Vec::new(),
            undo: format!(
                "loadglass manage undo-dedupe {}/<time of run>{}",
                quote(&backups),
                home_flag(registry.home_arg.as_deref())
            ),
            backup: backups,
        }),
        ..Plan::default()
    }
}

/// `03-claude-grill-me`-style name for a backed-up folder: its position,
/// then the last two path parts, so the backup folder stays readable.
fn backup_entry_name(index: usize, folder: &str) -> String {
    let parts: Vec<&str> = Path::new(folder)
        .components()
        .rev()
        .take(3)
        .filter_map(|c| c.as_os_str().to_str())
        .collect();
    let readable: Vec<String> = parts
        .iter()
        .rev()
        .map(|p| {
            p.trim_start_matches('.')
                .chars()
                .map(|c| {
                    if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                        c
                    } else {
                        '-'
                    }
                })
                .collect()
        })
        .filter(|p: &String| !p.is_empty())
        .collect();
    format!("{:02}-{}", index + 1, readable.join("-"))
}

fn is_real_dir(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|m| m.is_dir())
}

// ---------------------------------------------------------------- comparing

/// Relative file paths under `root` (symlinks are compared by target),
/// bounded by `MAX_ENTRIES` and `MAX_DEPTH`. Returns `(files, complete)`.
fn walk(root: &Path) -> (BTreeMap<String, PathBuf>, bool) {
    let mut files = BTreeMap::new();
    let mut complete = true;
    let mut stack = vec![(root.to_path_buf(), 0usize)];
    while let Some((dir, depth)) = stack.pop() {
        let Ok(entries) = fs::read_dir(&dir) else {
            complete = false;
            continue;
        };
        for entry in entries.flatten() {
            if files.len() >= MAX_ENTRIES {
                return (files, false);
            }
            let path = entry.path();
            let Ok(meta) = fs::symlink_metadata(&path) else {
                complete = false;
                continue;
            };
            if meta.is_dir() {
                if depth + 1 >= MAX_DEPTH {
                    complete = false;
                } else {
                    stack.push((path, depth + 1));
                }
                continue;
            }
            let relative = path
                .strip_prefix(root)
                .map(|p| p.to_string_lossy().into_owned())
                .unwrap_or_default();
            files.insert(relative, path);
        }
    }
    (files, complete)
}

fn same_file(a: &Path, b: &Path, budget: &mut u64) -> Option<bool> {
    let (ma, mb) = (fs::symlink_metadata(a).ok()?, fs::symlink_metadata(b).ok()?);
    if ma.file_type().is_symlink() || mb.file_type().is_symlink() {
        return Some(
            ma.file_type().is_symlink() == mb.file_type().is_symlink()
                && fs::read_link(a).ok() == fs::read_link(b).ok(),
        );
    }
    if ma.len() != mb.len() {
        return Some(false);
    }
    if ma.len() > *budget {
        return None;
    }
    *budget -= ma.len();
    let (mut fa, mut fb) = (fs::File::open(a).ok()?, fs::File::open(b).ok()?);
    let (mut ba, mut bb) = ([0u8; 8192], [0u8; 8192]);
    loop {
        let n = fa.read(&mut ba).ok()?;
        if n == 0 {
            return Some(true);
        }
        fb.read_exact(&mut bb[..n]).ok()?;
        if ba[..n] != bb[..n] {
            return Some(false);
        }
    }
}

/// Which files differ between the kept folder and another copy. Names only.
pub(crate) fn compare(kept: &Path, other: &Path) -> Differences {
    let (kept_files, kept_complete) = walk(kept);
    let (other_files, other_complete) = walk(other);
    let mut out = Differences {
        incomplete: !(kept_complete && other_complete),
        ..Differences::default()
    };
    let mut budget = MAX_COMPARE_BYTES;
    let push = |list: &mut Vec<String>, more: &mut usize, name: &str| {
        if list.len() < MAX_LISTED {
            list.push(name.to_owned());
        } else {
            *more += 1;
        }
    };
    for (name, path) in &other_files {
        match kept_files.get(name) {
            None => push(&mut out.only_here, &mut out.more, name),
            Some(kept_path) => match same_file(kept_path, path, &mut budget) {
                Some(true) => {}
                Some(false) => push(&mut out.changed, &mut out.more, name),
                None => out.incomplete = true,
            },
        }
    }
    for name in kept_files.keys() {
        if !other_files.contains_key(name) {
            push(&mut out.only_kept, &mut out.more, name);
        }
    }
    out
}

// ---------------------------------------------------------------- undo

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Manifest {
    version: u32,
    skill: String,
    created_at: String,
    keep: String,
    entries: Vec<ManifestEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ManifestEntry {
    /// The original folder, now a link.
    folder: String,
    /// Absolute path of the backed-up folder.
    backup: String,
    link_to: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    restored_at: Option<String>,
}

const MANIFEST: &str = "manifest.json";

fn read_manifest(dir: &Path) -> Result<Manifest, String> {
    let path = dir.join(MANIFEST);
    let text =
        fs::read_to_string(&path).map_err(|e| format!("could not read {}: {e}", path.display()))?;
    serde_json::from_str(&text)
        .map_err(|e| format!("{} is not a dedupe manifest: {e}", path.display()))
}

fn write_manifest(dir: &Path, manifest: &Manifest) -> Result<(), String> {
    let text = serde_json::to_string_pretty(manifest).map_err(|e| e.to_string())?;
    let temp = dir.join(".manifest.json.tmp");
    fs::write(&temp, text + "\n")
        .and_then(|()| fs::rename(&temp, dir.join(MANIFEST)))
        .map_err(|e| {
            format!(
                "could not write the backup manifest in {}: {e}",
                dir.display()
            )
        })
}

/// The backup to undo: a folder path, a folder name under the backups root,
/// or (none given) the most recent one with something left to restore.
fn resolve_backup(
    registry: &Registry,
    backup: Option<&str>,
    cwd: &Path,
) -> Result<PathBuf, String> {
    let root = &registry.backups;
    if let Some(value) = backup {
        if value.starts_with('-') || value.chars().any(char::is_control) {
            return Err(format!("invalid backup `{value}`"));
        }
        let direct = crate::util::absolutize(Path::new(value), cwd);
        let named = root.join(value);
        let dir = if !value.contains('/') && named.join(MANIFEST).is_file() {
            named
        } else {
            direct
        };
        if !dir.join(MANIFEST).is_file() {
            return Err(format!(
                "`{value}` is not a dedupe backup; list them with `ls {}`",
                quote(&root.display().to_string())
            ));
        }
        return Ok(dir);
    }
    let mut dirs: Vec<PathBuf> = fs::read_dir(root)
        .map_err(|_| format!("no dedupe backups in {}", root.display()))?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.join(MANIFEST).is_file())
        .collect();
    dirs.sort();
    dirs.into_iter()
        .rev()
        .find(|dir| {
            read_manifest(dir).is_ok_and(|m| m.entries.iter().any(|e| e.restored_at.is_none()))
        })
        .ok_or_else(|| format!("no dedupe backup left to undo in {}", root.display()))
}

pub(crate) fn plan_undo(
    backup: Option<&str>,
    registry: &Registry,
    cwd: &Path,
) -> Result<Plan, String> {
    let dir = resolve_backup(registry, backup, cwd)?;
    let manifest = read_manifest(&dir)?;
    let mut replace = Vec::new();
    let mut skipped = Vec::new();
    for entry in &manifest.entries {
        if entry.restored_at.is_some() {
            continue;
        }
        let skip = |reason: &str| Skipped {
            folder: entry.folder.clone(),
            clients: Vec::new(),
            reason: reason.into(),
        };
        match check_undo(entry) {
            Ok(()) => replace.push(Replacement {
                id: String::new(),
                folder: entry.folder.clone(),
                clients: Vec::new(),
                backup: entry.backup.clone(),
                link_to: entry.link_to.clone(),
                differences: None,
            }),
            Err(reason) => skipped.push(skip(&reason)),
        }
    }
    if replace.is_empty() {
        let mut message = format!("nothing to undo in {}", dir.display());
        for skip in &skipped {
            message.push_str(&format!("\n  {}: {}", skip.folder, skip.reason));
        }
        return Err(message);
    }
    Ok(Plan {
        action: "undo-dedupe".into(),
        explanation: if manifest.keep.is_empty() {
            format!(
                "Move the removed `{}` folder back from the backup.",
                manifest.skill
            )
        } else {
            format!(
                "Remove {} link{} made by dedupe and move the backed-up {} back.",
                replace.len(),
                if replace.len() == 1 { "" } else { "s" },
                if replace.len() == 1 {
                    "folder"
                } else {
                    "folders"
                }
            )
        },
        command: None,
        link: None,
        dedupe: Some(DedupePlan {
            operation: "undo",
            skill: manifest.skill.clone(),
            keep: KeptCopy {
                id: String::new(),
                folder: manifest.keep.clone(),
                clients: Vec::new(),
                installed_by: String::new(),
            },
            replace,
            skipped,
            backup: dir.display().to_string(),
            undo: if manifest.keep.is_empty() {
                // A `remove --from` backup: nothing was kept or linked.
                format!(
                    "loadglass manage skills remove {} --from <agent>{}",
                    manifest.skill,
                    home_flag(registry.home_arg.as_deref())
                )
            } else {
                format!(
                    "loadglass manage dedupe {} --keep {}{}",
                    manifest.skill,
                    quote(&manifest.keep),
                    home_flag(registry.home_arg.as_deref())
                )
            },
        }),
        notes: Vec::new(),
        ..Plan::default()
    })
}

fn check_undo(entry: &ManifestEntry) -> Result<(), String> {
    let folder = Path::new(&entry.folder);
    let link = fs::symlink_metadata(folder).map(|m| m.file_type().is_symlink());
    match link {
        Ok(true) => {}
        Ok(false) => return Err("is a real folder again; left alone".into()),
        Err(_) => {
            if !Path::new(&entry.backup).exists() {
                return Err("the backup is gone".into());
            }
            // The link was removed by hand: restoring is still safe.
            return Ok(());
        }
    }
    if fs::read_link(folder).ok().as_deref() != Some(Path::new(&entry.link_to)) {
        return Err("the link now points somewhere else; left alone".into());
    }
    if !is_real_dir(Path::new(&entry.backup)) {
        return Err("the backup is gone".into());
    }
    Ok(())
}

// ---------------------------------------------------------------- execution

/// Per-step progress: `(index, total, message)`.
pub(crate) type Report<'a> = &'a dyn Fn(usize, usize, &str);

/// Replace each planned folder: move it to the backup, then link it. Stops
/// before the next folder when `cancelled` returns true. Returns the backup
/// folder and one outcome per planned folder.
pub(crate) fn execute(
    plan: &DedupePlan,
    report: Report<'_>,
    cancelled: &dyn Fn() -> bool,
) -> Result<(PathBuf, Vec<CopyOutcome>), String> {
    if plan.operation == "undo" {
        return Ok((
            PathBuf::from(&plan.backup),
            execute_undo(plan, report, cancelled),
        ));
    }
    let root = Path::new(&plan.backup);
    let dir = new_backup_dir(root)?;
    let keep = Path::new(&plan.keep.folder);
    let mut manifest = Manifest {
        version: 1,
        skill: plan.skill.clone(),
        created_at: utc_now(false),
        keep: plan.keep.folder.clone(),
        entries: Vec::new(),
    };
    write_manifest(&dir, &manifest)?;
    let total = plan.replace.len();
    let mut outcomes = Vec::new();
    for (index, item) in plan.replace.iter().enumerate() {
        let folder = Path::new(&item.folder);
        if cancelled() {
            outcomes.push(CopyOutcome {
                folder: item.folder.clone(),
                status: "not-run",
                message: "stopped before this copy".into(),
            });
            continue;
        }
        let fail = |message: String| CopyOutcome {
            folder: item.folder.clone(),
            status: "failed",
            message,
        };
        let removing = plan.operation == "remove";
        if !removing && !is_real_dir(keep) {
            outcomes.push(fail(format!(
                "the kept copy {} is gone; nothing was changed here",
                keep.display()
            )));
            continue;
        }
        if !is_real_dir(folder) {
            outcomes.push(fail(
                "is no longer a real folder; nothing was changed here".into(),
            ));
            continue;
        }
        let backup = dir.join(&item.backup);
        report(index + 1, total, &format!("Backing up {}", item.folder));
        // Recorded before the move, so a crash never leaves a backup that
        // `--undo` cannot find. No record, no move.
        manifest.entries.push(ManifestEntry {
            folder: item.folder.clone(),
            backup: backup.display().to_string(),
            link_to: plan.keep.folder.clone(),
            restored_at: None,
        });
        if let Err(error) = write_manifest(&dir, &manifest) {
            manifest.entries.pop();
            outcomes.push(fail(format!("{error}; nothing was changed here")));
            continue;
        }
        if let Err(error) = move_dir(folder, &backup) {
            // A complete copy left in the backup stays recorded for undo.
            if fs::symlink_metadata(&backup).is_err() {
                manifest.entries.pop();
                let _ = write_manifest(&dir, &manifest);
            }
            outcomes.push(fail(format!("could not move it to the backup: {error}")));
            continue;
        }
        if removing {
            outcomes.push(CopyOutcome {
                folder: item.folder.clone(),
                status: "removed",
                message: format!("moved to {}", backup.display()),
            });
            continue;
        }
        report(
            index + 1,
            total,
            &format!("Linking {} → {}", item.folder, plan.keep.folder),
        );
        match symlink(keep, folder) {
            Ok(()) => outcomes.push(CopyOutcome {
                folder: item.folder.clone(),
                status: "linked",
                message: format!("backed up to {}", backup.display()),
            }),
            Err(error) => {
                // Put the folder back so the agent does not lose the skill.
                let restored = move_dir(&backup, folder).is_ok();
                if restored {
                    manifest.entries.pop();
                    let _ = write_manifest(&dir, &manifest);
                }
                outcomes.push(fail(format!(
                    "could not create the link: {error}; {}",
                    if restored {
                        "the folder was put back".to_owned()
                    } else {
                        format!("the folder is in the backup at {}", backup.display())
                    }
                )));
            }
        }
    }
    if manifest.entries.is_empty() {
        // Nothing was moved: leave no empty backup behind.
        let _ = fs::remove_file(dir.join(MANIFEST));
        let _ = fs::remove_dir(&dir);
    }
    Ok((dir, outcomes))
}

fn execute_undo(
    plan: &DedupePlan,
    report: Report<'_>,
    cancelled: &dyn Fn() -> bool,
) -> Vec<CopyOutcome> {
    let dir = Path::new(&plan.backup);
    let mut manifest = read_manifest(dir).ok();
    let total = plan.replace.len();
    let mut outcomes = Vec::new();
    for (index, item) in plan.replace.iter().enumerate() {
        if cancelled() {
            outcomes.push(CopyOutcome {
                folder: item.folder.clone(),
                status: "not-run",
                message: "stopped before this copy".into(),
            });
            continue;
        }
        let entry = ManifestEntry {
            folder: item.folder.clone(),
            backup: item.backup.clone(),
            link_to: item.link_to.clone(),
            restored_at: None,
        };
        let fail = |message: String| CopyOutcome {
            folder: item.folder.clone(),
            status: "failed",
            message,
        };
        if let Err(reason) = check_undo(&entry) {
            outcomes.push(fail(reason));
            continue;
        }
        report(index + 1, total, &format!("Restoring {}", item.folder));
        let folder = Path::new(&item.folder);
        if fs::symlink_metadata(folder).is_ok() {
            if let Err(error) = fs::remove_file(folder) {
                outcomes.push(fail(format!("could not remove the link: {error}")));
                continue;
            }
        }
        match move_dir(Path::new(&item.backup), folder) {
            Ok(()) => {
                if let Some(manifest) = manifest.as_mut() {
                    if let Some(saved) = manifest
                        .entries
                        .iter_mut()
                        .find(|e| e.folder == item.folder && e.restored_at.is_none())
                    {
                        saved.restored_at = Some(utc_now(false));
                    }
                    let _ = write_manifest(dir, manifest);
                }
                outcomes.push(CopyOutcome {
                    folder: item.folder.clone(),
                    status: "restored",
                    message: "the original folder is back".into(),
                });
            }
            Err(error) => {
                let relinked = symlink(Path::new(&item.link_to), folder).is_ok();
                outcomes.push(fail(format!(
                    "could not move the backup back: {error}; {}",
                    if relinked {
                        "the link was put back"
                    } else {
                        "the backup is untouched"
                    }
                )));
            }
        }
    }
    outcomes
}

/// A new, empty, dated folder under `root` (`20261208T101500Z`, then `-2`…).
fn new_backup_dir(root: &Path) -> Result<PathBuf, String> {
    fs::create_dir_all(root)
        .map_err(|e| format!("could not create the backup folder {}: {e}", root.display()))?;
    let stamp = utc_now(true);
    for n in 1..100 {
        let name = if n == 1 {
            stamp.clone()
        } else {
            format!("{stamp}-{n}")
        };
        let dir = root.join(name);
        match fs::create_dir(&dir) {
            Ok(()) => return Ok(dir),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(format!("could not create {}: {e}", dir.display())),
        }
    }
    Err(format!(
        "could not pick a new backup folder in {}",
        root.display()
    ))
}

/// Move a folder. Within one filesystem this is a rename; across
/// filesystems the tree is copied, checked, and only then removed.
fn move_dir(from: &Path, to: &Path) -> Result<(), String> {
    if fs::symlink_metadata(to).is_ok() {
        return Err(format!("{} already exists", to.display()));
    }
    if let Some(parent) = to.parent() {
        fs::create_dir_all(parent).map_err(|e| io_message(&e, parent))?;
    }
    match fs::rename(from, to) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::CrossesDevices => {
            let copied = copy_tree(from, to);
            let complete = copied.is_ok() && {
                let (a, _) = walk(from);
                let (b, _) = walk(to);
                a.keys().eq(b.keys())
            };
            if !complete {
                // The original is untouched; drop the partial copy.
                let _ = fs::remove_dir_all(to);
                return Err(match copied {
                    Err(e) => format!(
                        "copying to {} on another drive failed: {}; the original was kept",
                        to.display(),
                        io_message(&e, to)
                    ),
                    Ok(()) => format!(
                        "the copy at {} on another drive was incomplete; the original was kept",
                        to.display()
                    ),
                });
            }
            fs::remove_dir_all(from).map_err(|e| {
                format!(
                    "copied to {}, but could not remove the original: {}",
                    to.display(),
                    io_message(&e, from)
                )
            })
        }
        Err(e) => Err(io_message(&e, from.parent().unwrap_or(from))),
    }
}

/// An I/O error, with a hint when it is a permission problem.
fn io_message(error: &std::io::Error, path: &Path) -> String {
    if error.kind() == std::io::ErrorKind::PermissionDenied {
        format!(
            "{error}; check that you own {} and can write to it",
            path.display()
        )
    } else {
        error.to_string()
    }
}

fn copy_tree(from: &Path, to: &Path) -> std::io::Result<()> {
    fs::create_dir(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let (src, dst) = (entry.path(), to.join(entry.file_name()));
        let meta = fs::symlink_metadata(&src)?;
        if meta.file_type().is_symlink() {
            symlink(&fs::read_link(&src)?, &dst)?;
        } else if meta.is_dir() {
            copy_tree(&src, &dst)?;
        } else {
            fs::copy(&src, &dst)?;
        }
    }
    Ok(())
}

#[cfg(unix)]
fn symlink(source: &Path, target: &Path) -> std::io::Result<()> {
    std::os::unix::fs::symlink(source, target)
}

#[cfg(not(unix))]
fn symlink(_source: &Path, _target: &Path) -> std::io::Result<()> {
    Err(std::io::Error::new(
        std::io::ErrorKind::Unsupported,
        "manage dedupe is only supported on Unix hosts",
    ))
}

/// Current UTC time: `20261208T101500Z` (compact) or RFC 3339.
fn utc_now(compact: bool) -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let (days, rem) = (secs / 86_400, secs % 86_400);
    let (h, m, s) = (rem / 3600, rem % 3600 / 60, rem % 60);
    // Civil date from days since 1970-01-01 (Howard Hinnant's algorithm).
    let z = days as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let mo = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(mo <= 2);
    if compact {
        format!("{y:04}{mo:02}{d:02}T{h:02}{m:02}{s:02}Z")
    } else {
        format!("{y:04}-{mo:02}-{d:02}T{h:02}:{m:02}:{s:02}Z")
    }
}

#[cfg(test)]
mod tests;
