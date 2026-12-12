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

/// Exit status for a command line that names a value no record can have
/// (`--client nosuch`), following the usage-error status `clap` itself uses.
pub(crate) const EXIT_USAGE: i32 = 2;

/// Report a usage error on stderr and exit with `EXIT_USAGE`.
pub(crate) fn usage_exit(message: &str) -> ! {
    eprintln!("loadglass: {message}");
    std::process::exit(EXIT_USAGE)
}

/// Text that is safe to print to a terminal: control characters (escape
/// sequences, bells, carriage returns) and bidirectional overrides are
/// dropped, and line breaks and tabs become spaces. Snapshot values are
/// untrusted: a file or a hand-edited baseline can carry any of them.
pub(crate) fn clean_text(value: &str) -> String {
    let unsafe_char = |c: char| {
        c.is_control()
            || matches!(c, '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
    };
    if !value.chars().any(unsafe_char) {
        return value.to_owned();
    }
    value
        .chars()
        .map(|c| {
            if matches!(c, '\n' | '\r' | '\t') {
                ' '
            } else {
                c
            }
        })
        .filter(|c| !unsafe_char(*c))
        .collect()
}

/// A copy of `snapshot` with every string cleaned by [`clean_text`], for the
/// human views. JSON output keeps the original values: the serializer
/// escapes control characters, so they cannot reach a terminal.
pub(crate) fn clean_snapshot(
    snapshot: inventory_core::InventorySnapshot,
) -> inventory_core::InventorySnapshot {
    fn clean(value: &mut serde_json::Value) {
        match value {
            serde_json::Value::String(text) => *text = clean_text(text),
            serde_json::Value::Array(items) => items.iter_mut().for_each(clean),
            serde_json::Value::Object(map) => map.values_mut().for_each(clean),
            _ => {}
        }
    }
    let Ok(mut value) = serde_json::to_value(&snapshot) else {
        return snapshot;
    };
    clean(&mut value);
    serde_json::from_value(value).unwrap_or(snapshot)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clean_text_drops_escape_sequences_and_spoofing_controls() {
        assert_eq!(clean_text("/tmp/\x1b[31mred\x1b[0m"), "/tmp/[31mred[0m");
        assert_eq!(clean_text("a\nb\tc\rd"), "a b c d");
        assert_eq!(clean_text("evil\u{202e}gpj.exe"), "evilgpj.exe");
        assert_eq!(clean_text("plain ünïcode ✓"), "plain ünïcode ✓");
    }
}
