use inventory_core::SourceKind;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

pub(crate) fn atomic_write(path: &Path, data: &[u8]) -> Result<(), String> {
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(parent).map_err(|e| format!("could not create output directory: {e}"))?;
    let temp = parent.join(format!(
        ".{}.tmp-{}",
        path.file_name()
            .and_then(|v| v.to_str())
            .unwrap_or("snapshot"),
        std::process::id()
    ));
    fs::write(&temp, data).map_err(|e| format!("could not write temporary output: {e}"))?;
    fs::rename(&temp, path).map_err(|e| {
        let _ = fs::remove_file(&temp);
        format!("could not atomically replace output: {e}")
    })
}

pub(crate) fn parse_duration_ms(value: &str) -> Result<u64, String> {
    let value = value.trim();
    let (number, multiplier) = if let Some(v) = value.strip_suffix("ms") {
        (v, 1)
    } else if let Some(v) = value.strip_suffix('s') {
        (v, 1_000)
    } else if let Some(v) = value.strip_suffix('m') {
        (v, 60_000)
    } else {
        return Err("use a suffix: ms, s, or m".into());
    };
    let number: u64 = number
        .trim()
        .parse()
        .map_err(|_| "duration must be a positive number".to_owned())?;
    if number == 0 {
        return Err("duration must be greater than zero".into());
    }
    number
        .checked_mul(multiplier)
        .ok_or_else(|| "duration is too large".into())
}

pub(crate) fn absolutize(path: &Path, cwd: &Path) -> PathBuf {
    if path.is_absolute() {
        path.to_path_buf()
    } else {
        cwd.join(path)
    }
}

pub(crate) fn source_kind_name(kind: SourceKind) -> &'static str {
    match kind {
        SourceKind::Skill => "skill",
        SourceKind::Mcp => "mcp",
        SourceKind::Plugin => "plugin",
        SourceKind::Marketplace => "marketplace",
    }
}

pub(crate) fn source_status(path: &Path) -> String {
    match fs::metadata(path) {
        Ok(m) if m.is_dir() || m.is_file() => "present".into(),
        Ok(_) => "unsupported".into(),
        Err(e) if e.kind() == io::ErrorKind::PermissionDenied => "inaccessible".into(),
        Err(_) => "missing".into(),
    }
}
pub(crate) fn simple_hash(value: &str) -> String {
    use std::hash::{Hash, Hasher};
    let mut state = std::collections::hash_map::DefaultHasher::new();
    value.hash(&mut state);
    format!("{:016x}", state.finish())
}
