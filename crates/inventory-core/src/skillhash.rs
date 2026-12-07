//! Portable skill folder hash, byte-compatible with the `skills` CLI
//! (`computeSkillFolderHash` in vercel-labs/skills `src/skills/hash.ts`), so a
//! project `skills-lock.json` v2 `computedHash` can be checked offline.
//!
//! Framing per file, in byte order of the `/`-separated relative path:
//! `path NUL decimal-length NUL content`, SHA-256, lowercase hex. Text files
//! (no NUL byte) have CRLF normalized to LF. `metadata.json` files and `.git`,
//! `__pycache__`, `__pypackages__` directories are skipped. Symlinks count as
//! their target only when the target stays inside the skill folder.

use sha2::{Digest, Sha256};
use std::fs;
use std::path::{Path, PathBuf};

use crate::util::hex_lower;

/// Upper bounds so a huge or hostile folder cannot stall a scan.
const MAX_FILES: usize = 2_000;
const MAX_TOTAL_BYTES: u64 = 32 * 1024 * 1024;
const MAX_DEPTH: usize = 16;

const SKIPPED_DIRS: [&str; 3] = [".git", "__pycache__", "__pypackages__"];

/// Returns `None` when the folder cannot be read completely within bounds.
pub(crate) fn compute_skill_folder_hash(skill_dir: &Path) -> Option<String> {
    let root = fs::canonicalize(skill_dir).ok()?;
    let mut entries: Vec<(Vec<u8>, PathBuf)> = Vec::new();
    let mut total = 0u64;
    collect(&root, &root, "", 0, &mut entries, &mut total)?;
    entries.sort_by(|a, b| a.0.cmp(&b.0));
    let mut hasher = Sha256::new();
    for (relative, path) in entries {
        let mut content = fs::read(&path).ok()?;
        if !content.contains(&0) {
            content = normalize_crlf(&content);
        }
        hasher.update(&relative);
        hasher.update([0]);
        hasher.update(content.len().to_string().as_bytes());
        hasher.update([0]);
        hasher.update(&content);
    }
    Some(hex_lower(&hasher.finalize()))
}

fn collect(
    root: &Path,
    dir: &Path,
    prefix: &str,
    depth: usize,
    entries: &mut Vec<(Vec<u8>, PathBuf)>,
    total: &mut u64,
) -> Option<()> {
    if depth > MAX_DEPTH {
        return None;
    }
    for entry in fs::read_dir(dir).ok()? {
        let entry = entry.ok()?;
        let name = entry.file_name().to_string_lossy().into_owned();
        let relative = if prefix.is_empty() {
            name.clone()
        } else {
            format!("{prefix}/{name}")
        };
        let path = entry.path();
        let file_type = entry.file_type().ok()?;
        let (is_dir, is_file, real) = if file_type.is_symlink() {
            // Follow only links that resolve inside the skill folder; skip
            // broken, cyclic, or escaping links like the skills CLI does.
            let Ok(target) = fs::canonicalize(&path) else {
                continue;
            };
            if !target.starts_with(root) || target.components().any(|c| c.as_os_str() == ".git") {
                continue;
            }
            let Ok(meta) = fs::metadata(&target) else {
                continue;
            };
            if meta.is_dir() && dir.starts_with(&target) {
                continue;
            }
            (meta.is_dir(), meta.is_file(), target)
        } else {
            (file_type.is_dir(), file_type.is_file(), path)
        };
        if is_dir {
            if SKIPPED_DIRS.contains(&name.as_str()) {
                continue;
            }
            collect(root, &real, &relative, depth + 1, entries, total)?;
        } else if is_file {
            if name == "metadata.json" {
                continue;
            }
            *total += fs::metadata(&real).ok()?.len();
            if entries.len() >= MAX_FILES || *total > MAX_TOTAL_BYTES {
                return None;
            }
            entries.push((relative.into_bytes(), real));
        }
    }
    Some(())
}

fn normalize_crlf(content: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(content.len());
    let mut i = 0;
    while i < content.len() {
        if content[i] == b'\r' && content.get(i + 1) == Some(&b'\n') {
            i += 1;
            continue;
        }
        out.push(content[i]);
        i += 1;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hash_matches_reference_framing() {
        let dir = std::env::temp_dir().join(format!("skillhash-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("sub")).unwrap();
        fs::create_dir_all(dir.join(".git")).unwrap();
        fs::write(dir.join("SKILL.md"), b"---\r\nname: x\r\n---\r\n").unwrap();
        fs::write(dir.join("sub/a.txt"), b"hi").unwrap();
        fs::write(dir.join("metadata.json"), b"{}").unwrap();
        fs::write(dir.join(".git/HEAD"), b"ref").unwrap();

        // Independent reference: sorted by bytes, CRLF normalized.
        let mut reference = Sha256::new();
        for (path, content) in [
            ("SKILL.md", b"---\nname: x\n---\n".as_slice()),
            ("sub/a.txt", b"hi".as_slice()),
        ] {
            reference.update(path.as_bytes());
            reference.update([0]);
            reference.update(content.len().to_string().as_bytes());
            reference.update([0]);
            reference.update(content);
        }
        let expected = hex_lower(&reference.finalize());
        assert_eq!(
            compute_skill_folder_hash(&dir).as_deref(),
            Some(expected.as_str())
        );
        let _ = fs::remove_dir_all(&dir);
    }
}
