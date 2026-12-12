//! Small, deterministic helpers used by discovery and scanning.

use crate::model::{Diagnostic, HostContext, ProgressEvent, ScanOptions, SourceSpec, WalkContext};
use crate::parser::sanitize_text;
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub(crate) fn source_status(path: &Path) -> String {
    match fs::metadata(path) {
        Ok(m) if m.is_dir() || m.is_file() => "present".into(),
        Ok(_) => "unsupported".into(),
        Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => "inaccessible".into(),
        Err(_) => "missing".into(),
    }
}
pub(crate) fn is_symlink(path: &Path) -> bool {
    fs::symlink_metadata(path)
        .map(|m| m.file_type().is_symlink())
        .unwrap_or(false)
}

/// A skill file can be a regular file reached through a symlinked skill
/// directory. Inspect every component so the snapshot describes that source
/// path accurately instead of only checking the final `SKILL.md` entry.
pub(crate) fn path_contains_symlink(path: &Path) -> bool {
    let temp_root = std::env::temp_dir();
    let is_temp_alias =
        |candidate: &Path| candidate == temp_root || temp_root.starts_with(candidate);
    let mut current = Some(path);
    while let Some(candidate) = current {
        // macOS exposes /tmp as a symlink to /private/tmp. That host alias is
        // not user-created evidence and should not mark every temp fixture as
        // a symlinked skill occurrence.
        if !is_temp_alias(candidate) && is_symlink(candidate) {
            return true;
        }
        current = candidate.parent();
    }
    false
}
pub(crate) fn split_paths(value: &str, separator: char) -> Vec<PathBuf> {
    value
        .split(separator)
        .filter(|s| !s.trim().is_empty())
        .map(|s| PathBuf::from(s.trim()))
        .collect()
}
pub(crate) fn workspace_roots(options: &ScanOptions) -> Vec<PathBuf> {
    if !options.workspaces.is_empty() {
        return options
            .workspaces
            .iter()
            .map(|path| absolutize(path, &options.context.cwd))
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
    }
    let cwd = absolutize(&options.context.cwd, &options.context.cwd);
    let mut current = cwd.clone();
    let mut chain = Vec::new();
    let mut found_git_root = false;
    loop {
        chain.push(current.clone());
        if current.join(".git").exists() {
            found_git_root = true;
            break;
        }
        let Some(parent) = current.parent() else {
            break;
        };
        if parent == current {
            break;
        }
        current = parent.to_path_buf();
    }
    // A non-repository CWD is not a user-selected workspace. Returning it as
    // an implicit root makes home-level and default directories look like a
    // workspace named after the user account.
    if found_git_root { chain } else { Vec::new() }
}
/// A path-valued environment override. A relative value is resolved against
/// the scan's working directory, never the process's, so the same snapshot
/// inputs always name the same files.
pub(crate) fn env_path(context: &HostContext, key: &str) -> Option<PathBuf> {
    context
        .env
        .get(key)
        .filter(|value| !value.trim().is_empty())
        .map(|value| absolutize(Path::new(value), &context.cwd))
}
pub(crate) fn xdg_config(c: &HostContext) -> PathBuf {
    env_path(c, "XDG_CONFIG_HOME").unwrap_or_else(|| c.home.join(".config"))
}
pub(crate) fn absolutize(path: &Path, cwd: &Path) -> PathBuf {
    if path.is_absolute() {
        path.to_path_buf()
    } else {
        cwd.join(path)
    }
}
pub(crate) fn current_os() -> String {
    match std::env::consts::OS {
        "macos" => "macos",
        "linux" => "linux",
        _ => "unknown",
    }
    .into()
}
pub(crate) fn stable_id(prefix: &str, value: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(prefix.as_bytes());
    hasher.update([0]);
    hasher.update(value.as_bytes());
    format!("{}-{}", prefix, hex_lower(&hasher.finalize()[..16]))
}
pub(crate) fn hex_lower(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    let mut output = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        write!(&mut output, "{byte:02x}").expect("writing to a String cannot fail");
    }
    output
}

/// The current time as `YYYY-MM-DDTHH:MM:SSZ`.
pub fn now_rfc3339() -> String {
    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64;
    let days = seconds.div_euclid(86_400);
    let day_seconds = seconds.rem_euclid(86_400);
    let (year, month, day) = civil_from_days(days);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        day_seconds / 3600,
        (day_seconds % 3600) / 60,
        day_seconds % 60
    )
}
/// Days since 1970-01-01 for a proleptic Gregorian date.
pub(crate) fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

pub(crate) fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z = z + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = mp + if mp < 10 { 3 } else { -9 };
    (y + if m <= 2 { 1 } else { 0 }, m, d)
}

pub(crate) fn should_stop(walk: &WalkContext) -> bool {
    walk.options.cancellation.load(Ordering::Relaxed)
        || walk.started.elapsed() >= Duration::from_millis(walk.options.limits.timeout_ms)
}
pub(crate) fn emit(options: &ScanOptions, event: ProgressEvent) {
    if let Some(callback) = &options.progress {
        callback(event);
    }
}
pub(crate) fn emit_cancelled(walk: &WalkContext) {
    emit(
        &walk.options,
        ProgressEvent {
            phase: "scan".into(),
            status: "cancelled".into(),
            path: None,
            message: Some("scan cancelled or timed out".into()),
            completed: None,
        },
    );
}
pub(crate) fn add_diag(
    walk: &mut WalkContext,
    severity: &str,
    code: &str,
    client: &str,
    path: &Path,
    message: String,
    recovery: Option<&str>,
) {
    walk.diagnostics.push(Diagnostic {
        id: stable_id("diagnostic", &format!("{code}|{}", path.display())),
        severity: severity.into(),
        code: code.into(),
        client: Some(client.into()),
        message: sanitize_text(&message),
        path: path.display().to_string(),
        recovery: recovery.map(str::to_owned),
    });
}

pub(crate) fn mark_source_status(walk: &mut WalkContext, spec: &SourceSpec, status: &str) {
    if let Some(source) = walk.sources.iter_mut().find(|source| {
        source.client == spec.client
            && source.scope == spec.scope
            && source.path == spec.path.display().to_string()
    }) {
        source.status = status.to_owned();
    }
}
pub(crate) fn sort_snapshot(walk: &mut WalkContext) {
    walk.sources.sort_by(|a, b| a.id.cmp(&b.id));
    walk.skills.sort_by(|a, b| a.id.cmp(&b.id));
    walk.mcps.sort_by(|a, b| a.id.cmp(&b.id));
    walk.plugins.sort_by(|a, b| a.id.cmp(&b.id));
    walk.marketplaces.sort_by(|a, b| a.id.cmp(&b.id));
    walk.diagnostics.sort_by(|a, b| a.id.cmp(&b.id));
}
