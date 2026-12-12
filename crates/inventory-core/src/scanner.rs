//! Read-only traversal and record construction.

use crate::discovery::discover_sources;
use crate::frontmatter::parse_frontmatter;
use crate::model::LockedSkill;
use crate::model::{
    ContextCostRecord, Diagnostic, IdentityRecord, InventorySnapshot, MarketplaceRecord, McpRecord,
    PRODUCER_NAME, PluginRecord, Producer, ProgressEvent, SCHEMA_VERSION, ScanError, ScanMetadata,
    ScanOptions, SkillLockProvenanceRecord, SkillRecord, SourceKind, SourceRecord, SourceSpec,
    WalkContext, source_kind_name,
};
use crate::parser::{
    McpDetails, McpIssue, compatible_clients, compatible_clients_for, first_content_line,
    mcp_details, parse_mcp_config, sanitize_source, sanitize_text, sanitize_url, strip_jsonc,
};
use crate::util::{
    absolutize, add_diag, emit, emit_cancelled, env_path, mark_source_status, now_rfc3339,
    path_contains_symlink, should_stop, sort_snapshot, source_status, stable_id, workspace_roots,
};
use serde_json::Value;
use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::time::Instant;

/// Diagnostic codes that report something found rather than something the
/// scan could not read (a lock entry whose folder is gone, malformed
/// SKILL.md frontmatter on a skill that was still listed). They stay in the
/// snapshot's `diagnostics` (their severity is still `warning`, the schema's
/// lowest), but they never make a scan `partial`, and `doctor` lists them as
/// notes.
const INFORMATIONAL_CODES: &[&str] = &[
    "skills.lock.entry.not_installed",
    // The skill was read and listed; only some fields fell back.
    "skill-frontmatter-invalid",
];

/// Whether `code` is informational: shown, but not a reason to call the scan
/// partial.
pub fn is_informational_diagnostic(code: &str) -> bool {
    INFORMATIONAL_CODES.contains(&code)
}

/// Scan all selected sources without ever executing a discovered command or
/// contacting a discovered endpoint.
pub fn scan(options: ScanOptions) -> Result<InventorySnapshot, ScanError> {
    let started = Instant::now();
    let start_time = now_rfc3339();
    let cwd = absolutize(&options.context.cwd, &options.context.cwd);
    let workspace_paths: Vec<String> = workspace_roots(&options)
        .iter()
        .map(|path| path.display().to_string())
        .collect();
    let mut walk = WalkContext {
        options: options.clone(),
        started,
        skill_fingerprint_salt: stable_id(
            "skill-fingerprint-salt",
            &format!("{}|{}|{}", start_time, std::process::id(), cwd.display()),
        ),
        diagnostics: Vec::new(),
        sources: Vec::new(),
        skills: Vec::new(),
        mcps: Vec::new(),
        plugins: Vec::new(),
        marketplaces: Vec::new(),
        lock_entries: Vec::new(),
    };
    let specs = discover_sources(&options);
    emit(
        &walk.options,
        ProgressEvent {
            phase: "discover".into(),
            status: "started".into(),
            path: None,
            message: Some(format!("{} source candidates", specs.len())),
            completed: Some(0),
        },
    );
    if should_stop(&walk) {
        emit_cancelled(&walk);
        return Err(ScanError::Cancelled);
    }
    for (index, spec) in specs.iter().enumerate() {
        if should_stop(&walk) {
            emit_cancelled(&walk);
            return Err(ScanError::Cancelled);
        }
        let status = source_status(&spec.path);
        if status == "missing" {
            continue;
        }
        let canonical = fs::canonicalize(&spec.path)
            .ok()
            .map(|p| p.display().to_string());
        walk.sources.push(SourceRecord {
            id: stable_id(
                "source",
                &format!("{}|{}|{}", spec.client, spec.scope, spec.path.display()),
            ),
            client: spec.client.clone(),
            scope: spec.scope.clone(),
            origin: spec.origin.clone(),
            kind: source_kind_name(spec.kind).into(),
            path: spec.path.display().to_string(),
            canonical_path: canonical,
            workspace_name: spec.workspace_name.clone(),
            source_precedence: spec.precedence,
            status: status.clone(),
            hint: spec.hint.clone(),
        });
        emit(
            &walk.options,
            ProgressEvent {
                phase: "scan".into(),
                status: status.clone(),
                path: Some(spec.path.display().to_string()),
                message: Some(format!("{}/{}", index + 1, specs.len())),
                completed: Some(index + 1),
            },
        );
        match spec.kind {
            SourceKind::Skill => scan_skill_source(&mut walk, spec),
            SourceKind::Mcp => scan_mcp_source(&mut walk, spec),
            SourceKind::Plugin => scan_plugin_source(&mut walk, spec),
            SourceKind::Marketplace => scan_marketplace_source(&mut walk, spec),
        }
    }
    report_missing_locked_skills(&mut walk);
    crate::control::apply(&mut walk);
    crate::groups::apply(&mut walk.skills);
    crate::dedupe::mark_keepable(&mut walk.skills, &workspace_paths);
    sort_snapshot(&mut walk);
    let status = if walk
        .diagnostics
        .iter()
        .any(|diagnostic| !is_informational_diagnostic(&diagnostic.code))
    {
        "partial"
    } else {
        "complete"
    };
    emit(
        &walk.options,
        ProgressEvent {
            phase: "scan".into(),
            status: status.into(),
            path: None,
            message: Some("scan complete".into()),
            completed: Some(specs.len()),
        },
    );
    let detected_clients = detect_clients(&walk);
    crate::control::settle_shared_state(&mut walk.skills, &detected_clients);
    crate::control::assign_groups(&mut walk);
    let client_skill_dirs = detected_clients
        .iter()
        .filter_map(|client| {
            crate::discovery::global_skill_dir(&walk.options.context, client)
                .map(|dir| (client.clone(), dir.display().to_string()))
        })
        .collect();
    Ok(InventorySnapshot {
        schema_version: SCHEMA_VERSION,
        producer: Producer {
            name: PRODUCER_NAME.into(),
            version: env!("CARGO_PKG_VERSION").into(),
            os: walk.options.context.os.clone(),
            arch: walk.options.context.arch.clone(),
        },
        scan: ScanMetadata {
            status: status.into(),
            started_at: start_time,
            completed_at: now_rfc3339(),
            cwd: cwd.display().to_string(),
            home: Some(walk.options.context.home.display().to_string()),
            workspaces: workspace_paths,
            limits: walk.options.limits.clone(),
            scanned_sources: walk.sources.len(),
            detected_clients,
            client_skill_dirs,
            hidden_clients: Vec::new(),
            clients: crate::agents::client_catalog(),
        },
        sources: walk.sources,
        skills: walk.skills,
        mcps: walk.mcps,
        plugins: walk.plugins,
        marketplaces: walk.marketplaces,
        diagnostics: walk.diagnostics,
    })
}

/// Clients installed on this machine, sorted. Evidence, strongest first:
///
/// - a present config, plugin, or marketplace source (written by the client
///   or by you, never seeded by a distro);
/// - a skill folder holding something the distro did not put there; Omarchy
///   seeds `~/.pi/agent/skills` and `~/.gemini/config/skills` with symlinks
///   whether or not Pi or Antigravity is installed, so a folder of
///   distro-only skills proves nothing;
/// - a data folder the client itself writes when it runs (Grok Bot has no
///   source of its own because it reads `~/.cursor`).
///
/// `shared` is a location, not a client, so it never appears.
fn detect_clients(walk: &WalkContext) -> Vec<String> {
    let context = &walk.options.context;
    let mut clients = std::collections::BTreeSet::new();
    for source in &walk.sources {
        if source.status == "present" && source.kind != "skill" {
            clients.insert(source.client.clone());
        }
    }
    for skill in &walk.skills {
        let placed_by_distro = skill
            .control
            .as_ref()
            .is_some_and(|control| control.installed_by == "distro");
        if !placed_by_distro {
            clients.insert(skill.primary_client.clone());
        }
    }
    let config = crate::util::xdg_config(context);
    let home = &context.home;
    let markers: [(&str, Vec<PathBuf>); 3] = [
        (
            "grok-bot",
            vec![home.join(".grokbot"), config.join("Grok Bot")],
        ),
        (
            "pi",
            vec![
                home.join(".pi/agent/sessions"),
                home.join(".pi/agent/auth.json"),
            ],
        ),
        ("antigravity", vec![home.join(".gemini/antigravity")]),
    ];
    for (client, paths) in markers {
        if paths.iter().any(|path| path.exists()) {
            clients.insert(client.into());
        }
    }
    clients.remove("shared");
    clients.remove("");
    clients.into_iter().collect()
}

fn scan_skill_source(walk: &mut WalkContext, spec: &SourceSpec) {
    if !spec.path.is_dir() {
        return;
    }
    let workspace_root = if spec.scope == "workspace" {
        workspace_roots(&walk.options)
            .iter()
            .map(PathBuf::clone)
            .find(|root| spec.path.starts_with(root))
    } else {
        None
    };
    if let Some(root) = workspace_root.as_ref() {
        let canonical_root = fs::canonicalize(root).unwrap_or_else(|_| root.clone());
        let canonical_source = fs::canonicalize(&spec.path).unwrap_or_else(|_| spec.path.clone());
        if !canonical_source.starts_with(&canonical_root) {
            mark_source_status(walk, spec, "unsupported");
            add_diag(
                walk,
                "warning",
                "workspace-symlink-escape",
                &spec.client,
                &spec.path,
                "workspace source resolves outside the selected workspace".into(),
                Some("Add the target directory as an explicit workspace if it is trusted"),
            );
            return;
        }
    }
    let mut visited = HashSet::new();
    let mut files = Vec::new();
    let lockfile_provenance = load_skill_lock_provenance(walk, spec);
    walk_files(
        &spec.path,
        0,
        &mut visited,
        &mut files,
        &walk.options,
        &mut walk.diagnostics,
        workspace_root.as_deref(),
    );
    for path in files {
        if should_stop(walk) {
            return;
        }
        let Some(name) = path.file_name().and_then(|x| x.to_str()) else {
            continue;
        };
        if name != "SKILL.md" {
            continue;
        }
        let metadata = match fs::metadata(&path) {
            Ok(m) => m,
            Err(e) => {
                add_diag(
                    walk,
                    "warning",
                    "skill-inaccessible",
                    &spec.client,
                    &path,
                    e.to_string(),
                    Some("Check file permissions"),
                );
                continue;
            }
        };
        // A SKILL.md over the limit is still on disk and an agent still loads
        // it, so it stays in the listing, named after its folder.
        let too_large = metadata.len() > walk.options.limits.max_file_bytes;
        let text = if too_large {
            add_diag(
                walk,
                "warning",
                "file-too-large",
                &spec.client,
                &path,
                "SKILL.md is too large to read (over the configured size limit); it is listed by folder name without its contents".into(),
                Some("Increase --max-file-bytes only for trusted input"),
            );
            None
        } else {
            match fs::read_to_string(&path) {
                Ok(v) => Some(v),
                Err(e) => {
                    add_diag(
                        walk,
                        "warning",
                        "skill-inaccessible",
                        &spec.client,
                        &path,
                        e.to_string(),
                        Some("Check file encoding and permissions"),
                    );
                    continue;
                }
            }
        };
        let frontmatter = text.as_deref().map(parse_frontmatter).unwrap_or_default();
        if let Some(problem) = &frontmatter.problem {
            add_diag(
                walk,
                "warning",
                "skill-frontmatter-invalid",
                &spec.client,
                &path,
                format!(
                    "SKILL.md frontmatter is malformed ({problem}); fields that could not be read fall back to the folder name or first line"
                ),
                Some("Fix the YAML between the two `---` lines"),
            );
        }
        let parsed = &frontmatter.values;
        let canonical = fs::canonicalize(&path).unwrap_or_else(|_| path.clone());
        let origin = skill_origin(&walk.options, spec, &path, &canonical);
        let name_value = parsed
            .get("name")
            .cloned()
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| {
                path.parent()
                    .and_then(|p| p.file_name())
                    .and_then(|x| x.to_str())
                    .unwrap_or("Unnamed skill")
                    .to_owned()
            });
        let summary = match (&text, parsed.get("description")) {
            (None, _) => "Too large to read: SKILL.md is over the size limit".to_owned(),
            (_, Some(description)) => description.clone(),
            (Some(text), None) => first_content_line(frontmatter.body(text)),
        };
        let version = parsed.get("version").cloned();
        // Estimated from the text already read; no extra file access.
        let context_cost = text
            .as_deref()
            .map(|text| ContextCostRecord::estimate(&name_value, &summary, text));
        let compatible = compatible_clients_for(&spec.client, &spec.scope, is_plugin_path(&path));
        let fingerprint = stable_id(
            "skill-fingerprint",
            &format!("{}|{}|{}", canonical.display(), name_value, summary),
        );
        let content_fingerprint = text.as_deref().map(|text| {
            stable_id(
                "skill-content-fingerprint",
                &format!("{}|{}", walk.skill_fingerprint_salt, text),
            )
        });
        walk.skills.push(SkillRecord {
            id: stable_id(
                "skill",
                &format!("{}|{}|{}", spec.client, spec.scope, path.display()),
            ),
            name: sanitize_text(&name_value),
            summary: sanitize_text(&summary),
            version: version.map(|v| sanitize_text(&v)),
            primary_client: spec.client.clone(),
            compatible_clients: compatible.clone(),
            scope: spec.scope.clone(),
            status: "available".into(),
            path: path.display().to_string(),
            canonical_path: canonical.display().to_string(),
            workspace_name: spec.workspace_name.clone(),
            is_symlink: path_contains_symlink(&path),
            origin,
            source_precedence: spec.precedence,
            fingerprint,
            content_fingerprint,
            identity: Some(IdentityRecord {
                native_client: (spec.client != "shared").then(|| spec.client.clone()),
                discovered_by: vec![spec.client.clone()],
                compatible_clients: compatible.clone(),
                runtime_availability: "unobserved".into(),
            }),
            source_hint: spec.hint.clone(),
            lockfile_provenance: lockfile_provenance.lookup(
                &name_value,
                path.parent()
                    .and_then(|p| p.file_name())
                    .and_then(|x| x.to_str())
                    .unwrap_or(""),
                &canonical,
            ),
            control: None,
            group: None,
            context_cost,
        });
    }
}

/// Codex keeps its own built-in skills below the installer-managed skills
/// root, while Omarchy symlinks system skills into multiple client roots. The
/// source origin alone cannot classify every occurrence. Preserve user skills
/// as `installer`, but mark those reserved paths and canonical system targets
/// as system evidence so default user-facing views do not present them as
/// user-installed.
fn skill_origin(options: &ScanOptions, spec: &SourceSpec, path: &Path, canonical: &Path) -> String {
    let codex_system_root = spec.path.join(".system");
    if (spec.client == "codex"
        && spec.scope == "global"
        && spec.origin == "installer"
        && path.starts_with(codex_system_root))
        || known_system_skill_roots(options)
            .iter()
            .any(|root| canonical.starts_with(root))
    {
        "system".into()
    } else {
        spec.origin.clone()
    }
}

fn known_system_skill_roots(options: &ScanOptions) -> Vec<PathBuf> {
    let mut roots = vec![PathBuf::from("/usr/share/omarchy/default/agents/skills")];
    if let Some(base) = options
        .context
        .env
        .get("OMARCHY_PATH")
        .filter(|value| !value.trim().is_empty())
    {
        let base = absolutize(Path::new(base), &options.context.cwd);
        let root = fs::canonicalize(base.join("default/agents/skills"))
            .unwrap_or_else(|_| base.join("default/agents/skills"));
        if !roots.contains(&root) {
            roots.push(root);
        }
    }
    roots
}

/// Lock entries visible to one skill source: project `skills-lock.json`
/// files near the source, and (for global sources) the `skills` CLI global
/// lock, which only describes skills installed under `~/.agents/skills` or
/// copied by `skills add --copy`.
#[derive(Default)]
struct SkillLocks {
    project: BTreeMap<String, SkillLockProvenanceRecord>,
    global: BTreeMap<String, SkillLockProvenanceRecord>,
    global_copy: HashSet<String>,
    global_root: Option<PathBuf>,
}

impl SkillLocks {
    fn lookup(
        &self,
        name: &str,
        skill_dir_name: &str,
        canonical: &Path,
    ) -> Option<SkillLockProvenanceRecord> {
        if let Some(entry) = self
            .project
            .get(name)
            .or_else(|| self.project.get(skill_dir_name))
        {
            let mut entry = entry.clone();
            if entry.lock_version.unwrap_or(0) >= 2 {
                entry.hash_status = Some(match (&entry.content_hash, canonical.parent()) {
                    (Some(expected), Some(dir)) => {
                        match crate::skillhash::compute_skill_folder_hash(dir) {
                            Some(actual) if actual.eq_ignore_ascii_case(expected) => "match".into(),
                            Some(_) => "modified".into(),
                            None => "unknown".into(),
                        }
                    }
                    _ => "unknown".into(),
                });
            }
            return Some(entry);
        }
        let key = if self.global.contains_key(name) {
            name
        } else {
            skill_dir_name
        };
        let entry = self.global.get(key)?;
        let under_root = self
            .global_root
            .as_ref()
            .is_some_and(|root| canonical.starts_with(root));
        (under_root || self.global_copy.contains(key)).then(|| entry.clone())
    }
}

/// A lock file that names a skill no scanned folder holds. The scan cannot
/// tell whether the folder was removed by hand or lives where it did not
/// look, so this is a pointer, not a verdict.
fn report_missing_locked_skills(walk: &mut WalkContext) {
    if should_stop(walk) {
        return;
    }
    let installed: HashSet<String> = walk
        .skills
        .iter()
        .flat_map(|skill| {
            let folder = Path::new(&skill.path)
                .parent()
                .and_then(Path::file_name)
                .and_then(|name| name.to_str())
                .map(str::to_ascii_lowercase);
            [Some(skill.name.to_ascii_lowercase()), folder]
        })
        .flatten()
        .collect();
    let mut seen = HashSet::new();
    for entry in std::mem::take(&mut walk.lock_entries) {
        if installed.contains(&entry.name.to_ascii_lowercase())
            || !seen.insert((entry.lockfile.clone(), entry.name.clone()))
        {
            continue;
        }
        let name = sanitize_text(&entry.name);
        walk.diagnostics.push(Diagnostic {
            id: stable_id(
                "diagnostic",
                &format!(
                    "skills.lock.entry.not_installed|{}|{name}",
                    entry.lockfile.display()
                ),
            ),
            severity: "warning".into(),
            code: "skills.lock.entry.not_installed".into(),
            client: Some(entry.client),
            message: format!(
                "The lock file lists `{name}` but it is not installed in any scanned skill folder"
            ),
            path: entry.lockfile.display().to_string(),
            recovery: Some("Reinstall the skill, or remove its entry from the lock file".into()),
        });
    }
}

fn load_skill_lock_provenance(walk: &mut WalkContext, spec: &SourceSpec) -> SkillLocks {
    let candidates = [
        spec.path.join("skills-lock.json"),
        spec.path
            .parent()
            .unwrap_or(&spec.path)
            .join("skills-lock.json"),
        spec.path
            .parent()
            .and_then(Path::parent)
            .unwrap_or(&spec.path)
            .join("skills-lock.json"),
    ];
    let mut locks = SkillLocks::default();
    let mut seen = HashSet::new();
    for lockfile in candidates {
        if !seen.insert(lockfile.clone()) || !lockfile.is_file() {
            continue;
        }
        read_skill_lock(walk, spec, &lockfile, "project", &mut locks.project, None);
    }
    if spec.scope == "global" {
        let context = &walk.options.context;
        // The skills CLI writes `$XDG_STATE_HOME/skills/.skill-lock.json`
        // when that variable is set and `~/.agents/.skill-lock.json`
        // otherwise; a lock written under either setting stays valid, so
        // read the XDG one first and fall back to the home one.
        let home_lock = context.home.join(".agents/.skill-lock.json");
        let global = env_path(context, "XDG_STATE_HOME")
            .map(|state| state.join("skills/.skill-lock.json"))
            .filter(|path| path.is_file())
            .unwrap_or(home_lock);
        let root = context.home.join(".agents/skills");
        locks.global_root = Some(fs::canonicalize(&root).unwrap_or(root));
        if global.is_file() {
            let mut copies = HashSet::new();
            read_skill_lock(
                walk,
                spec,
                &global,
                "global",
                &mut locks.global,
                Some(&mut copies),
            );
            locks.global_copy = copies;
        }
    }
    locks
}

fn read_skill_lock(
    walk: &mut WalkContext,
    spec: &SourceSpec,
    lockfile: &Path,
    scope: &str,
    entries: &mut BTreeMap<String, SkillLockProvenanceRecord>,
    mut copies: Option<&mut HashSet<String>>,
) {
    let label = if scope == "global" {
        ".skill-lock.json"
    } else {
        "skills-lock.json"
    };
    if let Ok(metadata) = fs::metadata(lockfile) {
        if metadata.len() > walk.options.limits.max_file_bytes {
            add_diag(
                walk,
                "warning",
                "file-too-large",
                &spec.client,
                lockfile,
                format!("{label} exceeds the configured size limit"),
                Some("Increase --max-file-bytes only for trusted input"),
            );
            return;
        }
    }
    let text = match fs::read_to_string(lockfile) {
        Ok(text) => text,
        Err(error) => {
            add_diag(
                walk,
                "warning",
                "skills.lock.inaccessible",
                &spec.client,
                lockfile,
                error.to_string(),
                Some("Check file permissions"),
            );
            return;
        }
    };
    let value: Value = match serde_json::from_str(&strip_jsonc(&text)) {
        Ok(value) => value,
        Err(error) => {
            add_diag(
                walk,
                "error",
                "skills.lock.invalid",
                &spec.client,
                lockfile,
                error.to_string(),
                Some("Fix the lock file syntax, or reinstall with the skills CLI"),
            );
            return;
        }
    };
    let version = value.get("version").and_then(Value::as_u64);
    let Some(skills) = value.get("skills").and_then(Value::as_object) else {
        add_diag(
            walk,
            "warning",
            "skills.lock.no_entries",
            &spec.client,
            lockfile,
            format!("{label} does not contain a skills object"),
            Some("Add lock entries under the skills object"),
        );
        return;
    };
    for (name, raw_entry) in skills {
        let Some(entry) = raw_entry.as_object() else {
            add_diag(
                walk,
                "warning",
                "skills.lock.entry.invalid",
                &spec.client,
                lockfile,
                format!("A {label} entry was not an object"),
                Some("Rewrite the entry as a JSON object"),
            );
            continue;
        };
        if let Some(copies) = copies.as_deref_mut() {
            if entry.get("installMode").and_then(Value::as_str) == Some("copy") {
                copies.insert(name.clone());
            }
        }
        let source_url = entry
            .get("sourceUrl")
            .or_else(|| entry.get("sourceURL"))
            .and_then(Value::as_str)
            .map(|value| sanitize_url(value).0);
        // Only the project lock's `computedHash` is the portable folder hash;
        // the global `skillFolderHash` is a GitHub tree SHA and is not
        // comparable offline, so it is not reported as a content hash.
        let content_hash = if scope == "project" {
            lock_string(
                entry
                    .get("computedHash")
                    .or_else(|| entry.get("contentHash"))
                    .or_else(|| entry.get("hash")),
            )
        } else {
            None
        };
        walk.lock_entries.push(LockedSkill {
            name: name.clone(),
            lockfile: lockfile.to_path_buf(),
            client: spec.client.clone(),
        });
        entries
            .entry(name.clone())
            .or_insert_with(|| SkillLockProvenanceRecord {
                source: lock_string(entry.get("source")),
                source_url,
                source_type: lock_string(entry.get("sourceType")),
                reference: lock_string(entry.get("ref").or_else(|| entry.get("reference"))),
                content_hash,
                skill_path: lock_string(entry.get("skillPath")),
                plugin_name: lock_string(entry.get("plugin").or_else(|| entry.get("pluginName"))),
                lockfile_path: lockfile.display().to_string(),
                commit: lock_string(entry.get("commit")),
                lock_scope: Some(scope.into()),
                lock_version: version,
                hash_status: None,
                installed_at: lock_time(entry.get("installedAt")),
                updated_at: lock_time(entry.get("updatedAt")),
            });
    }
}

/// An RFC 3339 date-time from a lock entry (`2026-12-01T10:00:00.000Z`,
/// `…+01:00`), as the schema's `date-time` format requires; anything else
/// is dropped rather than shown as a date.
fn lock_time(value: Option<&Value>) -> Option<String> {
    let text = value.and_then(Value::as_str)?.trim();
    is_rfc3339(text).then(|| text.to_owned())
}

/// `YYYY-MM-DD(T|t)HH:MM:SS[.fraction](Z|z|±HH:MM)`, with ranged fields.
fn is_rfc3339(text: &str) -> bool {
    let b = text.as_bytes();
    let num = |range: std::ops::Range<usize>| -> Option<u32> {
        let part = b.get(range)?;
        part.iter()
            .all(u8::is_ascii_digit)
            .then(|| part.iter().fold(0, |n, d| n * 10 + u32::from(d - b'0')))
    };
    let fixed = b.len() >= 20
        && b[4] == b'-'
        && b[7] == b'-'
        && matches!(b[10], b'T' | b't')
        && b[13] == b':'
        && b[16] == b':';
    if !fixed {
        return false;
    }
    let in_range = num(0..4).is_some()
        && num(5..7).is_some_and(|m| (1..=12).contains(&m))
        && num(8..10).is_some_and(|d| (1..=31).contains(&d))
        && num(11..13).is_some_and(|h| h <= 23)
        && num(14..16).is_some_and(|m| m <= 59)
        && num(17..19).is_some_and(|s| s <= 60);
    if !in_range {
        return false;
    }
    let mut rest = &b[19..];
    if let Some(fraction) = rest.strip_prefix(b".") {
        let digits = fraction.iter().take_while(|c| c.is_ascii_digit()).count();
        if digits == 0 || digits > 9 {
            return false;
        }
        rest = &fraction[digits..];
    }
    match rest {
        [b'Z' | b'z'] => true,
        [b'+' | b'-', h1, h2, b':', m1, m2] => {
            [h1, h2, m1, m2].iter().all(|c| c.is_ascii_digit())
                && u32::from(*h1 - b'0') * 10 + u32::from(*h2 - b'0') <= 23
                && u32::from(*m1 - b'0') * 10 + u32::from(*m2 - b'0') <= 59
        }
        _ => false,
    }
}

fn lock_string(value: Option<&Value>) -> Option<String> {
    value
        .and_then(Value::as_str)
        .map(sanitize_text)
        .filter(|value| !value.is_empty())
}

fn scan_mcp_source(walk: &mut WalkContext, spec: &SourceSpec) {
    if !spec.path.is_file() {
        return;
    }
    let metadata = match fs::metadata(&spec.path) {
        Ok(m) => m,
        Err(e) => {
            add_diag(
                walk,
                "warning",
                "mcp-inaccessible",
                &spec.client,
                &spec.path,
                e.to_string(),
                Some("Check file permissions"),
            );
            return;
        }
    };
    if metadata.len() > walk.options.limits.max_file_bytes {
        add_diag(
            walk,
            "warning",
            "file-too-large",
            &spec.client,
            &spec.path,
            "MCP config exceeds the configured size limit".into(),
            Some("Use a smaller config or adjust the limit"),
        );
        return;
    }
    let text = match fs::read_to_string(&spec.path) {
        Ok(v) => v,
        Err(e) if e.kind() == std::io::ErrorKind::InvalidData => {
            mark_source_status(walk, spec, "invalid");
            add_diag(
                walk,
                "error",
                "invalid-mcp-config",
                &spec.client,
                &spec.path,
                "MCP config is not valid UTF-8 text".into(),
                Some("Save the file as UTF-8 to restore inventory"),
            );
            return;
        }
        Err(e) => {
            mark_source_status(walk, spec, "inaccessible");
            add_diag(
                walk,
                "warning",
                "mcp-inaccessible",
                &spec.client,
                &spec.path,
                e.to_string(),
                Some("Check file permissions"),
            );
            return;
        }
    };
    // Clients create empty settings files before any server is added. An
    // empty (or BOM-only) file has no servers and nothing to repair.
    if text.trim_start_matches('\u{feff}').trim().is_empty() {
        return;
    }
    let is_toml = spec.path.extension().and_then(|x| x.to_str()) == Some("toml");
    let parsed = match parse_mcp_config(&spec.client, &spec.path, &text) {
        Ok(parsed) => parsed,
        Err(e) => {
            mark_source_status(walk, spec, "invalid");
            add_diag(
                walk,
                "error",
                "invalid-mcp-config",
                &spec.client,
                &spec.path,
                e,
                Some("The source was skipped; fix syntax to restore inventory"),
            );
            return;
        }
    };
    for issue in parsed.issues {
        add_mcp_issue(walk, spec, issue);
    }
    for (name, value) in parsed.entries {
        let name = sanitize_text(&name);
        let McpDetails {
            transport,
            endpoint,
            env_keys,
            header_keys,
            query_keys,
            secret_risk,
            status,
            issues,
        } = mcp_details(&spec.client, is_toml, &value);
        for issue in issues {
            add_mcp_issue(walk, spec, issue.for_entry(&name));
        }
        let fingerprint = stable_id(
            "mcp-fingerprint",
            &format!(
                "{}|{}|{}|{:?}|{:?}|{:?}",
                name, spec.client, transport, env_keys, header_keys, query_keys
            ),
        );
        walk.mcps.push(McpRecord {
            id: stable_id(
                "mcp",
                &format!(
                    "{}|{}|{}|{}",
                    spec.client,
                    spec.scope,
                    spec.path.display(),
                    name
                ),
            ),
            name,
            client: spec.client.clone(),
            scope: spec.scope.clone(),
            status,
            transport,
            endpoint,
            path: spec.path.display().to_string(),
            workspace_name: spec.workspace_name.clone(),
            environment_keys: env_keys,
            header_keys,
            query_keys,
            has_secret_risk: secret_risk,
            origin: spec.origin.clone(),
            source_precedence: spec.precedence,
            fingerprint,
            identity: Some(IdentityRecord {
                native_client: (spec.client != "shared").then(|| spec.client.clone()),
                discovered_by: vec![spec.client.clone()],
                compatible_clients: mcp_readers(&spec.client),
                runtime_availability: "unobserved".into(),
            }),
            control: None,
        });
    }
}

/// Clients that load an MCP server from `client`'s config. The Grok Build
/// TUI reads `~/.cursor/mcp.json` and a project's `.cursor/mcp.json`
/// (docs.grok.com, MCP and settings reference).
fn mcp_readers(client: &str) -> Vec<String> {
    match client {
        "shared" => compatible_clients("shared"),
        "cursor" => vec!["cursor".into(), "grok-build".into()],
        _ => vec![client.to_owned()],
    }
}

/// Report an MCP configuration problem. The id includes the server name and
/// message so several problems in one file stay distinct and stable.
fn add_mcp_issue(walk: &mut WalkContext, spec: &SourceSpec, issue: McpIssue) {
    walk.diagnostics.push(Diagnostic {
        id: stable_id(
            "diagnostic",
            &format!(
                "{}|{}|{}|{}|{}",
                issue.code,
                spec.client,
                spec.path.display(),
                issue.entry.as_deref().unwrap_or_default(),
                issue.message
            ),
        ),
        severity: issue.severity.into(),
        code: issue.code.into(),
        client: Some(spec.client.clone()),
        message: sanitize_text(&issue.message),
        path: spec.path.display().to_string(),
        recovery: Some(issue.recovery.into()),
    });
}

fn scan_plugin_source(walk: &mut WalkContext, spec: &SourceSpec) {
    if spec.path.is_file() {
        if spec.path.file_name().and_then(|name| name.to_str()) == Some("settings.json") {
            parse_plugin_settings(walk, spec, &spec.path);
        } else {
            parse_plugin_manifest(walk, spec, &spec.path);
        }
        return;
    }
    if !spec.path.is_dir() {
        return;
    }
    let mut visited = HashSet::new();
    let mut files = Vec::new();
    walk_files(
        &spec.path,
        0,
        &mut visited,
        &mut files,
        &walk.options,
        &mut walk.diagnostics,
        None,
    );
    let codex_home = env_path(&walk.options.context, "CODEX_HOME")
        .unwrap_or_else(|| walk.options.context.home.join(".codex"));
    let skip_managed_cache = spec.client == "codex"
        && spec.origin == "plugin"
        && spec.path == codex_home.join("plugins");
    let skip_codex_marketplace_root = spec.client == "codex"
        && spec.origin == "plugin"
        && spec.path.join("marketplace.json").is_file();
    let managed_cache_root = spec.path.join("cache");
    let mut manifests_by_root = BTreeMap::new();
    for path in files {
        if skip_managed_cache && path.starts_with(&managed_cache_root) {
            continue;
        }
        // Codex personal marketplace checkouts use ~/.agents/plugins as both
        // the marketplace root and a broad plugin discovery root. Once that
        // root has a marketplace manifest, its child plugin manifests are
        // catalog entries, not installed plugin roots.
        if skip_codex_marketplace_root {
            continue;
        }
        // A cloned marketplace is catalog evidence, not an installation. Its
        // plugin manifests are owned by the marketplace adapter, so do not
        // promote them to installed plugins through this broad root walk.
        if spec.client == "claude"
            && spec.origin == "plugin"
            && path
                .strip_prefix(&spec.path)
                .ok()
                .and_then(|relative| relative.components().next())
                .and_then(|component| component.as_os_str().to_str())
                == Some("marketplaces")
        {
            continue;
        }
        let file_name = path.file_name().and_then(|x| x.to_str());
        // Gemini CLI extensions are `<root>/<name>/gemini-extension.json`:
        // https://geminicli.com/docs/extensions/reference.md
        let gemini_extension = spec.client == "gemini-cli"
            && file_name == Some(GEMINI_EXTENSION_MANIFEST)
            && path.parent().and_then(Path::parent) == Some(spec.path.as_path());
        if file_name != Some("plugin.json") && !gemini_extension {
            continue;
        }
        let Some(plugin_root) = plugin_root_for_manifest(spec, &path) else {
            continue;
        };
        let canonical_root = fs::canonicalize(&plugin_root).unwrap_or(plugin_root);
        let key = format!("{}|{}", spec.client, canonical_root.display());
        let should_replace = manifests_by_root
            .get(&key)
            .is_none_or(|current: &PathBuf| preferred_manifest(spec, &path, current));
        if should_replace {
            manifests_by_root.insert(key, path);
        }
    }
    let covered: HashSet<PathBuf> = manifests_by_root
        .values()
        .filter_map(|path| plugin_root_for_manifest(spec, path))
        .map(|root| fs::canonicalize(&root).unwrap_or(root))
        .collect();
    for path in manifests_by_root.into_values() {
        parse_plugin_manifest(walk, spec, &path);
    }
    if spec.client == "claude" && spec.origin == "plugin" {
        add_manifestless_claude_plugins(walk, spec, &covered);
    }
}

/// Claude Code plugins installed from a marketplace entry with
/// `"strict": false` need no `plugin.json`: the marketplace entry is the
/// manifest (https://code.claude.com/docs/en/plugin-marketplaces). Language
/// server plugins such as `typescript-lsp` ship this way. List every
/// `installed_plugins.json` entry whose install directory has no manifest,
/// using the marketplace entry for its description, version, and parts.
fn add_manifestless_claude_plugins(
    walk: &mut WalkContext,
    spec: &SourceSpec,
    covered: &HashSet<PathBuf>,
) {
    let registry_path = spec.path.join("installed_plugins.json");
    let Some(registry) = read_small_json(&registry_path, walk.options.limits.max_file_bytes) else {
        return;
    };
    let Some(entries) = registry.get("plugins").and_then(Value::as_object) else {
        return;
    };
    let cache_root = fs::canonicalize(spec.path.join("cache")).unwrap_or(spec.path.join("cache"));
    for (key, installs) in entries {
        let Some((name, market)) = key.rsplit_once('@') else {
            continue;
        };
        for install in installs.as_array().into_iter().flatten() {
            let Some(install_path) = install.get("installPath").and_then(Value::as_str) else {
                continue;
            };
            let root =
                fs::canonicalize(install_path).unwrap_or_else(|_| PathBuf::from(install_path));
            // Only directories inside this Claude config's own plugin cache.
            if covered.contains(&root) || !root.starts_with(&cache_root) || !root.is_dir() {
                continue;
            }
            let entry = claude_marketplace_entry(
                &spec.path,
                market,
                name,
                walk.options.limits.max_file_bytes,
            );
            let field = |key: &str| {
                entry
                    .as_ref()
                    .and_then(|entry| entry.get(key))
                    .and_then(Value::as_str)
                    .map(sanitize_text)
            };
            let mut capabilities = plugin_capabilities(&root);
            if let Some(entry) = &entry {
                add_declared_capabilities(entry, &mut capabilities);
            }
            walk.plugins.push(PluginRecord {
                id: stable_id(
                    "plugin",
                    &format!("{}|{}|{}", spec.client, spec.scope, root.display()),
                ),
                name: sanitize_text(name),
                summary: field("description"),
                version: install
                    .get("version")
                    .and_then(Value::as_str)
                    .map(sanitize_text)
                    .or_else(|| field("version")),
                client: spec.client.clone(),
                scope: spec.scope.clone(),
                status: "available".into(),
                path: root.display().to_string(),
                origin: spec.origin.clone(),
                source_precedence: spec.precedence,
                fingerprint: stable_id("plugin-fingerprint", &root.display().to_string()),
                compatible_clients: compatible_clients_for(&spec.client, &spec.scope, true),
                manifest_path: None,
                workspace_name: spec.workspace_name.clone(),
                marketplace_name: Some(sanitize_text(market)),
                source: None,
                source_kind: None,
                capabilities,
                enabled: None,
                is_installed: true,
                control: None,
            });
            scan_plugin_root_children(walk, spec, &root, None);
        }
    }
}

/// The `plugins[]` entry named `name` in a cloned Claude marketplace.
fn claude_marketplace_entry(
    plugins_dir: &Path,
    market: &str,
    name: &str,
    max_bytes: u64,
) -> Option<Value> {
    if market.is_empty() || market.contains(['/', '\\']) || market.starts_with('.') {
        return None;
    }
    let catalog = read_small_json(
        &plugins_dir
            .join("marketplaces")
            .join(market)
            .join(".claude-plugin/marketplace.json"),
        max_bytes,
    )?;
    catalog
        .get("plugins")?
        .as_array()?
        .iter()
        .find(|entry| entry.get("name").and_then(Value::as_str) == Some(name))
        .cloned()
}

fn read_small_json(path: &Path, max_bytes: u64) -> Option<Value> {
    let metadata = fs::metadata(path).ok()?;
    if !metadata.is_file() || metadata.len() > max_bytes {
        return None;
    }
    serde_json::from_str(&strip_jsonc(&fs::read_to_string(path).ok()?)).ok()
}

/// Parts a manifest or marketplace entry declares inline rather than as
/// folders: `mcpServers`, `lspServers`, `commands`, `agents`, `hooks`.
fn add_declared_capabilities(manifest: &Value, capabilities: &mut Vec<String>) {
    for (key, capability) in [
        ("skills", "Skills"),
        ("mcpServers", "MCP servers"),
        ("lspServers", "LSP servers"),
        ("agents", "Agents"),
        ("commands", "Commands"),
        ("hooks", "Hooks"),
    ] {
        let declared = manifest
            .get(key)
            .is_some_and(|value| !value.is_null() && value != &Value::Bool(false));
        if declared && !capabilities.iter().any(|existing| existing == capability) {
            capabilities.push(capability.into());
        }
    }
}

fn parse_plugin_settings(walk: &mut WalkContext, spec: &SourceSpec, path: &Path) {
    let metadata = match fs::metadata(path) {
        Ok(metadata) => metadata,
        Err(error) => {
            add_diag(
                walk,
                "warning",
                "plugin-settings.inaccessible",
                &spec.client,
                path,
                error.to_string(),
                Some("Check file permissions"),
            );
            return;
        }
    };
    if metadata.len() > walk.options.limits.max_file_bytes {
        add_diag(
            walk,
            "warning",
            "file-too-large",
            &spec.client,
            path,
            "plugin settings exceed the configured size limit".into(),
            Some("Increase --max-file-bytes only for trusted input"),
        );
        return;
    }
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) => {
            add_diag(
                walk,
                "warning",
                "plugin-settings.inaccessible",
                &spec.client,
                path,
                error.to_string(),
                Some("Check file encoding and permissions"),
            );
            return;
        }
    };
    let value: Value = match serde_json::from_str(&strip_jsonc(&text)) {
        Ok(value) => value,
        Err(error) => {
            add_diag(
                walk,
                "error",
                "invalid-plugin-settings",
                &spec.client,
                path,
                error.to_string(),
                Some("Fix settings.json syntax"),
            );
            return;
        }
    };
    for key in ["chat.plugins.marketplaces", "extraKnownMarketplaces"] {
        let Some(raw) = value.get(key) else { continue };
        match raw {
            Value::Array(entries) => {
                for entry in entries {
                    let Some(reference) = entry.as_str() else {
                        continue;
                    };
                    add_registered_marketplace(walk, spec, path, None, reference);
                }
            }
            Value::Object(entries) => {
                for (name, raw_entry) in entries {
                    let reference = raw_entry
                        .as_str()
                        .or_else(|| raw_entry.get("source").and_then(Value::as_str));
                    if let Some(reference) = reference {
                        add_registered_marketplace(walk, spec, path, Some(name), reference);
                    }
                }
            }
            _ => {}
        }
    }
}

fn add_registered_marketplace(
    walk: &mut WalkContext,
    spec: &SourceSpec,
    settings_path: &Path,
    explicit_name: Option<&str>,
    reference: &str,
) {
    let reference = sanitize_source(reference);
    if reference.is_empty() {
        return;
    }
    let name = explicit_name
        .map(sanitize_text)
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| marketplace_name_from_reference(&reference));
    let source = if reference.contains("://") {
        Some(sanitize_url(&reference).0)
    } else {
        Some(reference.clone())
    };
    walk.marketplaces.push(MarketplaceRecord {
        id: stable_id(
            "marketplace-registration",
            &format!("{}|{}|{}", spec.client, settings_path.display(), name),
        ),
        name,
        client: spec.client.clone(),
        scope: spec.scope.clone(),
        status: "available".into(),
        path: settings_path.display().to_string(),
        origin: "plugin".into(),
        source_precedence: spec.precedence,
        fingerprint: stable_id(
            "marketplace-registration-fingerprint",
            &format!("{}|{}", settings_path.display(), reference),
        ),
        owner: None,
        version: None,
        source,
        plugin_names: Vec::new(),
        catalog_loaded: Some(false),
        is_local: Some(false),
        is_registered: Some(true),
    });
}

fn marketplace_name_from_reference(reference: &str) -> String {
    reference
        .trim_end_matches('/')
        .rsplit('/')
        .next()
        .unwrap_or("Registered marketplace")
        .trim_end_matches(".git")
        .to_owned()
}

fn scan_marketplace_source(walk: &mut WalkContext, spec: &SourceSpec) {
    if spec.path.is_file() {
        parse_marketplace_manifest(walk, spec, &spec.path);
        return;
    }
    if !spec.path.is_dir() {
        return;
    }
    let mut visited = HashSet::new();
    let mut files = Vec::new();
    walk_files(
        &spec.path,
        0,
        &mut visited,
        &mut files,
        &walk.options,
        &mut walk.diagnostics,
        None,
    );
    for path in files {
        if path.file_name().and_then(|x| x.to_str()) == Some("marketplace.json") {
            parse_marketplace_manifest(walk, spec, &path);
        }
    }
}

fn parse_plugin_manifest(walk: &mut WalkContext, spec: &SourceSpec, path: &Path) {
    if let Ok(metadata) = fs::metadata(path) {
        if metadata.len() > walk.options.limits.max_file_bytes {
            add_diag(
                walk,
                "warning",
                "file-too-large",
                &spec.client,
                path,
                "plugin manifest exceeds the configured size limit".into(),
                Some("Use a smaller manifest or adjust the limit"),
            );
            return;
        }
    }
    let text = match fs::read_to_string(path) {
        Ok(v) => v,
        Err(e) => {
            add_diag(
                walk,
                "warning",
                "plugin-inaccessible",
                &spec.client,
                path,
                e.to_string(),
                None,
            );
            return;
        }
    };
    let value: Value = match serde_json::from_str(&strip_jsonc(&text)) {
        Ok(v) => v,
        Err(e) => {
            add_diag(
                walk,
                "warning",
                "invalid-plugin-manifest",
                &spec.client,
                path,
                e.to_string(),
                Some("Fix plugin.json syntax"),
            );
            return;
        }
    };
    let name = value
        .get("name")
        .and_then(Value::as_str)
        .or_else(|| value.get("id").and_then(Value::as_str))
        .or_else(|| {
            path.parent()
                .and_then(|p| p.file_name())
                .and_then(|x| x.to_str())
        })
        .unwrap_or("Unnamed plugin");
    let summary = value
        .get("description")
        .and_then(Value::as_str)
        .map(sanitize_text);
    let version = value
        .get("version")
        .and_then(Value::as_str)
        .map(sanitize_text);
    let Some(plugin_root) = plugin_root_for_manifest(spec, path) else {
        return;
    };
    let canonical_root = fs::canonicalize(&plugin_root).unwrap_or_else(|_| plugin_root.clone());
    let origin = plugin_origin(spec, &canonical_root);
    let marketplace_name = inferred_marketplace_name(spec, &canonical_root);
    let source = value
        .get("source")
        .and_then(Value::as_str)
        .or_else(|| value.get("repository").and_then(Value::as_str))
        .map(sanitize_source);
    walk.plugins.push(PluginRecord {
        id: stable_id(
            "plugin",
            &format!(
                "{}|{}|{}",
                spec.client,
                spec.scope,
                canonical_root.display()
            ),
        ),
        name: sanitize_text(name),
        summary,
        version,
        client: spec.client.clone(),
        scope: spec.scope.clone(),
        status: "available".into(),
        path: canonical_root.display().to_string(),
        origin,
        source_precedence: spec.precedence,
        fingerprint: stable_id("plugin-fingerprint", &canonical_root.display().to_string()),
        compatible_clients: compatible_clients_for(&spec.client, &spec.scope, true),
        manifest_path: Some(path.display().to_string()),
        workspace_name: spec.workspace_name.clone(),
        marketplace_name,
        source_kind: source.as_deref().map(classify_plugin_source),
        source,
        capabilities: {
            let mut capabilities = plugin_capabilities(&plugin_root);
            add_declared_capabilities(&value, &mut capabilities);
            capabilities
        },
        // Enabled state is filled from client configuration evidence by the
        // control pass; a manifest on disk does not prove it is enabled.
        enabled: None,
        is_installed: true,
        control: None,
    });
    scan_plugin_children(walk, spec, path);
}

const GEMINI_EXTENSION_MANIFEST: &str = "gemini-extension.json";

fn scan_plugin_children(walk: &mut WalkContext, spec: &SourceSpec, manifest_path: &Path) {
    let Some(plugin_root) = plugin_root_for_manifest(spec, manifest_path) else {
        return;
    };
    // A Gemini CLI extension declares its MCP servers in the manifest's own
    // `mcpServers` object rather than a sibling `.mcp.json`.
    if manifest_path.file_name().and_then(|name| name.to_str()) == Some(GEMINI_EXTENSION_MANIFEST) {
        scan_mcp_source(
            walk,
            &SourceSpec {
                client: spec.client.clone(),
                scope: spec.scope.clone(),
                origin: spec.origin.clone(),
                path: manifest_path.to_path_buf(),
                kind: SourceKind::Mcp,
                precedence: spec.precedence,
                workspace_name: spec.workspace_name.clone(),
                hint: Some("Gemini CLI extension MCP servers".into()),
            },
        );
        scan_plugin_root_children(walk, spec, &plugin_root, None);
        return;
    }
    let manifest = read_small_json(manifest_path, walk.options.limits.max_file_bytes);
    let declared = manifest
        .as_ref()
        .and_then(|manifest| manifest.get("mcpServers"));
    let mcp_file = match declared {
        // Inline servers live in the manifest itself.
        Some(Value::Object(_)) => Some(manifest_path.to_path_buf()),
        // A path relative to the plugin root, e.g. Cursor's "./mcp.json".
        Some(Value::String(relative)) => contained_file(&plugin_root, relative),
        _ => None,
    };
    scan_plugin_root_children(walk, spec, &plugin_root, mcp_file);
}

/// `relative` resolved under `root`, if it names a file that stays inside it.
fn contained_file(root: &Path, relative: &str) -> Option<PathBuf> {
    let root = fs::canonicalize(root).ok()?;
    let path = fs::canonicalize(root.join(relative)).ok()?;
    (path.starts_with(&root) && path.is_file()).then_some(path)
}

/// Skills and MCP servers inside one plugin directory. MCP servers come from
/// the file the manifest names, else the conventional `.mcp.json` (Claude
/// Code, Codex) or `mcp.json` (Cursor) at the plugin root.
fn scan_plugin_root_children(
    walk: &mut WalkContext,
    spec: &SourceSpec,
    plugin_root: &Path,
    declared_mcp: Option<PathBuf>,
) {
    let plugin_root = plugin_root.to_path_buf();
    let skill_spec = SourceSpec {
        client: spec.client.clone(),
        scope: spec.scope.clone(),
        origin: plugin_origin(spec, &plugin_root),
        path: plugin_root.clone(),
        kind: SourceKind::Skill,
        precedence: spec.precedence,
        workspace_name: spec.workspace_name.clone(),
        hint: Some("installed plugin skills".into()),
    };
    scan_skill_source(walk, &skill_spec);

    let Some(mcp_path) = declared_mcp.or_else(|| {
        [".mcp.json", "mcp.json"]
            .iter()
            .map(|name| plugin_root.join(name))
            .find(|path| path.is_file())
    }) else {
        return;
    };
    let mcp_spec = SourceSpec {
        client: spec.client.clone(),
        scope: spec.scope.clone(),
        origin: plugin_origin(spec, &plugin_root),
        path: mcp_path,
        kind: SourceKind::Mcp,
        precedence: spec.precedence,
        workspace_name: spec.workspace_name.clone(),
        hint: Some("installed plugin MCP configuration".into()),
    };
    scan_mcp_source(walk, &mcp_spec);
}

fn plugin_root_for_manifest(_spec: &SourceSpec, manifest_path: &Path) -> Option<PathBuf> {
    let parent = manifest_path.parent()?;
    let parent_name = parent.file_name().and_then(|value| value.to_str());
    let root = match parent_name {
        Some(".codex-plugin")
        | Some(".claude-plugin")
        | Some(".cursor-plugin")
        | Some(".plugin") => parent.parent()?.to_path_buf(),
        Some("plugin")
            if parent
                .parent()?
                .file_name()
                .and_then(|value| value.to_str())
                == Some(".github") =>
        {
            parent.parent()?.parent()?.to_path_buf()
        }
        _ => parent.to_path_buf(),
    };
    root.is_dir().then_some(root)
}

fn preferred_manifest(spec: &SourceSpec, candidate: &Path, current: &Path) -> bool {
    let rank = |path: &Path| {
        let parent = path
            .parent()
            .and_then(Path::file_name)
            .and_then(|value| value.to_str())
            .unwrap_or_default();
        match (spec.client.as_str(), parent) {
            ("codex", ".codex-plugin") => 0,
            ("claude", ".claude-plugin") => 0,
            ("cursor", ".cursor-plugin") => 0,
            ("copilot", "plugin") => 0,
            (_, ".codex-plugin" | ".claude-plugin" | ".cursor-plugin" | ".plugin") => 1,
            _ => 2,
        }
    };
    (rank(candidate), candidate.display().to_string())
        < (rank(current), current.display().to_string())
}

fn inferred_marketplace_name(spec: &SourceSpec, plugin_root: &Path) -> Option<String> {
    if spec.client != "codex" && spec.client != "claude" {
        return None;
    }
    let components: Vec<_> = plugin_root.components().collect();
    let index = components
        .iter()
        .rposition(|component| component.as_os_str() == "cache")?;
    components
        .get(index + 1)
        .and_then(|component| component.as_os_str().to_str())
        .filter(|name| !name.is_empty())
        .map(str::to_owned)
}

fn plugin_origin(spec: &SourceSpec, plugin_root: &Path) -> String {
    if spec.client != "codex" || spec.origin != "managed" {
        return spec.origin.clone();
    }
    let marketplace = inferred_marketplace_name(spec, plugin_root).unwrap_or_default();
    match marketplace.as_str() {
        "openai-bundled"
        | "openai-primary-runtime"
        | "openai-curated"
        | "openai-curated-remote" => "managed".into(),
        _ => "plugin".into(),
    }
}

fn parse_marketplace_manifest(walk: &mut WalkContext, spec: &SourceSpec, path: &Path) {
    if let Ok(metadata) = fs::metadata(path) {
        if metadata.len() > walk.options.limits.max_file_bytes {
            add_diag(
                walk,
                "warning",
                "file-too-large",
                &spec.client,
                path,
                "marketplace manifest exceeds the configured size limit".into(),
                Some("Use a smaller manifest or adjust the limit"),
            );
            return;
        }
    }
    let text = match fs::read_to_string(path) {
        Ok(v) => v,
        Err(e) => {
            add_diag(
                walk,
                "warning",
                "marketplace-inaccessible",
                &spec.client,
                path,
                e.to_string(),
                None,
            );
            return;
        }
    };
    let value: Value = match serde_json::from_str(&strip_jsonc(&text)) {
        Ok(v) => v,
        Err(e) => {
            add_diag(
                walk,
                "warning",
                "invalid-marketplace-manifest",
                &spec.client,
                path,
                e.to_string(),
                Some("Fix marketplace.json syntax"),
            );
            return;
        }
    };
    let name = value
        .get("name")
        .and_then(Value::as_str)
        .or_else(|| {
            path.parent()
                .and_then(|p| p.file_name())
                .and_then(|x| x.to_str())
        })
        .unwrap_or("Unnamed marketplace");
    let owner = value.get("owner").and_then(|owner| {
        owner
            .as_str()
            .map(sanitize_text)
            .or_else(|| owner.get("name").and_then(Value::as_str).map(sanitize_text))
    });
    let version = value
        .get("version")
        .and_then(Value::as_str)
        .map(sanitize_text);
    let source = value
        .get("source")
        .and_then(Value::as_str)
        .or_else(|| value.get("repository").and_then(Value::as_str))
        .map(sanitize_source);
    let plugin_entries = value
        .get("plugins")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let plugin_names: Vec<String> = plugin_entries
        .iter()
        .filter_map(|entry| {
            entry
                .as_str()
                .map(str::to_owned)
                .or_else(|| entry.get("name").and_then(Value::as_str).map(str::to_owned))
                .or_else(|| entry.get("id").and_then(Value::as_str).map(str::to_owned))
        })
        .map(|name| sanitize_text(&name))
        .collect();
    let canonical = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let fingerprint = stable_id("marketplace-fingerprint", &canonical.display().to_string());
    if walk.marketplaces.iter().any(|marketplace| {
        marketplace.client == spec.client
            && marketplace.scope == spec.scope
            && marketplace.fingerprint == fingerprint
    }) {
        return;
    }
    walk.marketplaces.push(MarketplaceRecord {
        id: stable_id(
            "marketplace",
            &format!("{}|{}|{}", spec.client, spec.scope, path.display()),
        ),
        name: sanitize_text(name),
        client: spec.client.clone(),
        scope: spec.scope.clone(),
        status: "available".into(),
        path: path.display().to_string(),
        origin: spec.origin.clone(),
        source_precedence: spec.precedence,
        fingerprint,
        owner,
        version,
        source,
        plugin_names: plugin_names.clone(),
        catalog_loaded: Some(true),
        is_local: Some(true),
        is_registered: Some(true),
    });
}

fn classify_plugin_source(source: &str) -> String {
    let source = source.to_ascii_lowercase();
    if source.starts_with("https://github.com/") || source.starts_with("github:") {
        "github".into()
    } else if source.starts_with("http://")
        || source.starts_with("https://")
        || source.starts_with("git@")
    {
        "git".into()
    } else if source.starts_with("npm:")
        || (!source.contains('/') && !source.contains(std::path::MAIN_SEPARATOR))
    {
        "npm".into()
    } else {
        "local".into()
    }
}

fn plugin_capabilities(root: &Path) -> Vec<String> {
    [
        ("skills", "Skills"),
        ("mcp", "MCP servers"),
        ("mcp-servers", "MCP servers"),
        ("agents", "Agents"),
        ("commands", "Commands"),
        ("hooks", "Hooks"),
        ("apps", "Apps"),
        ("app-templates", "App templates"),
        (".mcp.json", "MCP servers"),
        ("mcp.json", "MCP servers"),
        (".lsp.json", "LSP servers"),
        ("hooks.json", "Hooks"),
    ]
    .iter()
    .filter(|(entry, _)| root.join(entry).exists())
    .map(|(_, capability)| (*capability).to_owned())
    .fold(Vec::new(), |mut found, capability| {
        if !found.contains(&capability) {
            found.push(capability);
        }
        found
    })
}

fn walk_files(
    root: &Path,
    depth: usize,
    visited: &mut HashSet<PathBuf>,
    files: &mut Vec<PathBuf>,
    options: &ScanOptions,
    diagnostics: &mut Vec<Diagnostic>,
    workspace_root: Option<&Path>,
) {
    if depth > options.limits.max_depth || files.len() >= options.limits.max_entries_per_source {
        return;
    }
    let canonical = fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
    if !visited.insert(canonical.clone()) {
        return;
    }
    let entries = match fs::read_dir(root) {
        Ok(v) => v,
        Err(e) => {
            if root.exists() {
                diagnostics.push(Diagnostic {
                    id: stable_id("diagnostic", &format!("walk|{}", root.display())),
                    severity: "warning".into(),
                    code: "source-inaccessible".into(),
                    client: None,
                    message: e.to_string(),
                    path: root.display().to_string(),
                    recovery: Some("Check permissions".into()),
                });
            }
            return;
        }
    };
    for entry in entries.take(options.limits.max_entries_per_source) {
        if options.cancellation.load(Ordering::Relaxed) {
            break;
        }
        if files.len() >= options.limits.max_entries_per_source {
            break;
        }
        let Ok(entry) = entry else {
            continue;
        };
        let path = entry.path();
        let metadata = match fs::symlink_metadata(&path) {
            Ok(v) => v,
            Err(_) => continue,
        };
        if metadata.file_type().is_symlink() {
            let target = match fs::canonicalize(&path) {
                Ok(target) => Some(target),
                Err(error) => {
                    // A dangling link or a link cycle (ELOOP) cannot be
                    // followed; report it instead of silently dropping it.
                    diagnostics.push(Diagnostic {
                        id: stable_id("diagnostic", &format!("symlink|{}", path.display())),
                        severity: "warning".into(),
                        code: "symlink-unresolved".into(),
                        client: None,
                        message: format!("symlink could not be resolved: {error}"),
                        path: path.display().to_string(),
                        recovery: Some(
                            "Remove the link or point it at an existing directory".into(),
                        ),
                    });
                    continue;
                }
            };
            if let (Some(root), Some(target)) = (workspace_root, target.as_ref()) {
                let root = fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
                if !target.starts_with(&root) {
                    continue;
                }
            }
        }
        if path.is_dir() {
            // Client tombstone folders hold deleted skills and plugins. They
            // are not installed and must never be reported as such.
            if matches!(
                path.file_name().and_then(|name| name.to_str()),
                Some(".trash" | ".Trash" | ".staging")
            ) {
                continue;
            }
            walk_files(
                &path,
                depth + 1,
                visited,
                files,
                options,
                diagnostics,
                workspace_root,
            );
        } else if path.is_file() {
            files.push(path);
        }
    }
    // Keep this set as an active recursion stack rather than a global
    // canonical-dedup set. A symlinked directory may intentionally expose the
    // same skill occurrence through multiple source paths; those occurrences
    // must remain visible while true cycles are still stopped.
    visited.remove(&canonical);
}

/// A skill shipped inside a plugin (`…/plugins/…`), not a user skill folder.
fn is_plugin_path(path: &Path) -> bool {
    path.components()
        .any(|part| part.as_os_str() == "plugins" || part.as_os_str() == "installed-plugins")
}

#[cfg(test)]
mod compat_tests {
    use super::*;

    #[test]
    fn cross_client_reads_respect_scope_and_plugin_cache() {
        let has = |v: Vec<String>, c: &str| v.iter().any(|x| x == c);
        assert!(has(
            compatible_clients_for("cursor", "workspace", false),
            "crush"
        ));
        assert!(!has(
            compatible_clients_for("cursor", "global", false),
            "crush"
        ));
        assert!(!has(
            compatible_clients_for("cursor", "global", true),
            "crush"
        ));
        assert!(has(
            compatible_clients_for("claude", "global", false),
            "amp"
        ));
        assert!(!has(
            compatible_clients_for("claude", "global", true),
            "amp"
        ));
        assert!(!has(
            compatible_clients_for("claude", "global", false),
            "cline-cli"
        ));
        assert!(has(
            compatible_clients_for("claude", "workspace", false),
            "cline-cli"
        ));
        // The Grok Build TUI (docs.grok.com, Agents window → Skills; settings
        // reference → compatibility scanners): `~/.agents/skills`, and
        // Cursor's and Claude's skill folders only in a project.
        let grok = |primary: &str, scope: &str, plugin: bool| {
            has(compatible_clients_for(primary, scope, plugin), "grok-build")
        };
        assert!(grok("shared", "global", false));
        assert!(!grok("shared", "workspace", false));
        assert!(grok("cursor", "workspace", false));
        assert!(!grok("cursor", "global", false));
        assert!(grok("claude", "workspace", false));
        assert!(!grok("claude", "global", false));
        assert!(!grok("claude", "workspace", true));
        assert!(!grok("codex", "global", false));
        assert!(!grok("codex", "workspace", false));
        assert_eq!(mcp_readers("cursor"), ["cursor", "grok-build"]);
        assert_eq!(mcp_readers("claude"), ["claude"]);
        assert!(is_plugin_path(Path::new(
            "/h/.claude/plugins/cache/m/p/1/skills/x/SKILL.md"
        )));
        assert!(!is_plugin_path(Path::new("/h/.claude/skills/x/SKILL.md")));
    }

    #[test]
    fn lock_times_keep_only_rfc3339_values() {
        let at = |v: serde_json::Value| lock_time(Some(&v));
        assert_eq!(
            at(serde_json::json!("2026-12-01T18:40:12.345Z")).as_deref(),
            Some("2026-12-01T18:40:12.345Z")
        );
        assert_eq!(
            at(serde_json::json!("2026-12-01T18:40:12+01:00")).as_deref(),
            Some("2026-12-01T18:40:12+01:00")
        );
        for bad in [
            "x",
            "",
            "yesterday",
            "2026-12-01 <script>",
            "12/01/2026",
            "2026-12-01",
            "2026-13-01T00:00:00Z",
            "2026-12-01T25:00:00Z",
            "2026-12-01T18:40:12",
            "2026-12-01T18:40:12.Z",
            "2026-12-01T18:40:12+0100",
            "2026-12-01T18:40:12Z--",
        ] {
            assert_eq!(at(serde_json::json!(bad)), None, "{bad}");
        }
        assert_eq!(at(serde_json::json!(1_733_000_000)), None);
        assert_eq!(lock_time(None), None);
    }
}
