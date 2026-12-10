//! Per-agent on/off switches (ADR-023): turn one skill or MCP server off, or
//! back on, for one client, by writing that client's own documented setting.
//!
//! This is the only place `manage` edits client configuration itself. The
//! edit is minimal and checked: the file is parsed, the one key changes
//! (`toml_edit` for Codex, a span-splicing JSONC editor for the rest), the
//! result must parse and equal the original with exactly that change, and
//! the dry run prints a redacted diff. `--yes` re-reads the file, refuses if
//! it changed since the plan, keeps a `<file>.loadglass.bak` copy, and
//! replaces the file atomically (through symlinks, so dotfile links stay).
//!
//! Which client owns which switch comes from the scan (`control.toggleFor`,
//! computed by `inventory_core`), so every surface offers exactly what this
//! module accepts.

pub(crate) mod jsonc;
pub(crate) mod tomlcfg;

use super::{Plan, Registry, skills_named, validate_client, validate_name};
use inventory_core::{
    InventorySnapshot, McpRecord, SkillRecord, agent_label, mcp_switch, skill_switch_file,
};
use jsonc::JsonEdit;
use serde::Serialize;
use serde_json::{Value, json};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use tomlcfg::TomlEdit;

const MAX_CONFIG_BYTES: u64 = 2_000_000;
pub(crate) const BACKUP_SUFFIX: &str = ".loadglass.bak";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Item {
    Skill,
    Mcp,
}

/// One file the plan changes.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct EditPlan {
    /// The file as the client reads it.
    pub(crate) path: String,
    /// `toml` or `json`.
    pub(crate) format: &'static str,
    /// The file does not exist yet and is created.
    pub(crate) creates: bool,
    /// Where `--yes` keeps the previous contents.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) backup: Option<String>,
    /// Unified diff of the change; lines that may hold secrets are hidden.
    pub(crate) diff: Vec<String>,
    #[serde(skip)]
    pub(crate) before: String,
    #[serde(skip)]
    pub(crate) after: String,
}

enum Op {
    Json(JsonEdit),
    Toml(TomlEdit),
}

fn path(keys: &[&str]) -> Vec<String> {
    keys.iter().map(|k| (*k).to_owned()).collect()
}

// ------------------------------------------------------------------ plans

pub(super) fn plan(
    item: Item,
    name: &str,
    client: &str,
    enable: bool,
    file: Option<&Path>,
    registry: &Registry,
    snapshot: &InventorySnapshot,
) -> Result<Plan, String> {
    let kind = if item == Item::Skill {
        "skill name"
    } else {
        "server name"
    };
    let name = validate_name(kind, name)?;
    let client = validate_client(registry, client)?;
    let label = agent_label(client);
    let verb = if enable { "enable" } else { "disable" };
    let (files, already) = match item {
        Item::Skill => skill_ops(name, client, enable, registry, snapshot)?,
        Item::Mcp => mcp_ops(name, client, enable, file, snapshot)?,
    };
    let mut edits = Vec::new();
    for (file, ops) in files {
        if let Some(edit) = edit_file(&file, &ops)? {
            edits.push(edit);
        }
    }
    let noun = if item == Item::Skill {
        "skill"
    } else {
        "MCP server"
    };
    let group = if item == Item::Skill { "skills" } else { "mcp" };
    let mut plan = Plan {
        action: format!("{group}.{verb}"),
        explanation: if enable {
            format!(
                "Turn the {noun} `{name}` back on for {label} only, in {label}'s own configuration."
            )
        } else {
            format!(
                "Turn the {noun} `{name}` off for {label} only, in {label}'s own configuration; other agents keep loading it."
            )
        },
        command: None,
        link: None,
        notes: Vec::new(),
        edits,
        undo: Some(format!(
            "loadglass manage {group} {} {name} --client {client}",
            if enable { "disable" } else { "enable" }
        )),
        ..Plan::default()
    };
    if plan.edits.is_empty() {
        plan.undo = None;
        plan.notes.push(if already {
            format!(
                "`{name}` is already {} for {label}; nothing to change.",
                if enable { "on" } else { "off" }
            )
        } else {
            "Nothing to change.".into()
        });
    } else {
        plan.notes.push(format!(
            "Restart {label} (or start a new session) for the change to take effect."
        ));
    }
    Ok(plan)
}

/// The scanned copies of `name` that `client` reads.
fn skill_records<'a>(
    snapshot: &'a InventorySnapshot,
    name: &str,
    client: &str,
) -> Vec<&'a SkillRecord> {
    skills_named(snapshot, name)
        .into_iter()
        .filter(|r| r.primary_client == client || r.compatible_clients.iter().any(|c| c == client))
        .collect()
}

type FileOps = Vec<(PathBuf, Vec<Op>)>;

fn refusal(how: Option<&str>) -> String {
    how.map(|how| format!(" How to change it: {how}"))
        .unwrap_or_default()
}

fn skill_ops(
    name: &str,
    client: &str,
    enable: bool,
    registry: &Registry,
    snapshot: &InventorySnapshot,
) -> Result<(FileOps, bool), String> {
    let label = agent_label(client);
    let records = skill_records(snapshot, name, client);
    if records.is_empty() {
        return Err(format!(
            "{label} does not read a skill named `{name}` in the current scan; check `loadglass ls --for {client}`"
        ));
    }
    let switchable: Vec<&SkillRecord> = records
        .iter()
        .copied()
        .filter(|r| {
            r.control
                .as_ref()
                .and_then(|c| c.toggle_for.as_ref())
                .is_some_and(|clients| clients.iter().any(|c| c == client))
        })
        .collect();
    let Some(first) = switchable.first() else {
        let control = records[0].control.as_ref();
        if let Some(plugin) = control
            .and_then(|c| c.installer.as_deref())
            .filter(|_| control.is_some_and(|c| c.plugin_id.is_some()))
        {
            return Err(format!(
                "`{name}` comes with the {plugin} plugin; turn the plugin off instead.{}",
                refusal(control.and_then(|c| c.how.as_deref()))
            ));
        }
        return Err(format!(
            "{label} documents no per-skill on/off switch, so Loadglass cannot turn `{name}` off for {label} alone"
        ));
    };
    let off = |r: &SkillRecord| {
        r.control
            .as_ref()
            .is_some_and(|c| c.disabled_for_client(client))
    };
    let already = if enable {
        switchable.iter().all(|r| !off(r))
    } else {
        switchable.iter().all(|r| off(r))
    };
    let skill_name = first.name.clone();
    let file = registry
        .context
        .as_ref()
        .and_then(|context| skill_switch_file(context, client))
        .ok_or_else(|| format!("internal error: no switch file for {label}"))?;
    let mut files: FileOps = Vec::new();
    match client {
        "codex" => {
            let paths: Vec<String> = switchable
                .iter()
                .flat_map(|r| [r.path.clone(), r.canonical_path.clone()])
                .collect();
            let ops = if enable {
                vec![Op::Toml(TomlEdit::SkillOn {
                    paths,
                    name: skill_name,
                })]
            } else {
                switchable
                    .iter()
                    .filter(|r| !off(r))
                    .map(|r| {
                        Op::Toml(TomlEdit::SkillOff {
                            path: r.path.clone(),
                        })
                    })
                    .collect()
            };
            files.push((file, ops));
        }
        "claude" => {
            if enable {
                // Clear every user-level switch that hides it: our own
                // `skillOverrides` value and a `Skill(name)` deny rule.
                let local = file.with_file_name("settings.local.json");
                for settings in [file, local] {
                    let text = read_config(&settings)?.unwrap_or_default();
                    let parsed =
                        jsonc::parse_value(&text).map_err(|e| parse_refusal(&settings, &e))?;
                    let mut ops = Vec::new();
                    if parsed
                        .pointer(&format!("/skillOverrides/{}", pointer_escape(&skill_name)))
                        .and_then(Value::as_str)
                        == Some("off")
                    {
                        ops.push(Op::Json(JsonEdit::Remove(vec![
                            "skillOverrides".into(),
                            skill_name.clone(),
                        ])));
                    }
                    ops.push(Op::Json(JsonEdit::Pull(
                        path(&["permissions", "deny"]),
                        json!(format!("Skill({skill_name})")),
                    )));
                    files.push((settings, ops));
                }
            } else {
                files.push((
                    file,
                    vec![Op::Json(JsonEdit::Set(
                        vec!["skillOverrides".into(), skill_name],
                        json!("off"),
                    ))],
                ));
            }
        }
        "gemini-cli" | "qwen-code" | "crush" => {
            let key = if client == "crush" {
                path(&["options", "disabled_skills"])
            } else {
                path(&["skills", "disabled"])
            };
            let op = if enable {
                JsonEdit::Pull(key, json!(skill_name))
            } else {
                JsonEdit::Push(key, json!(skill_name))
            };
            files.push((file, vec![Op::Json(op)]));
        }
        _ => {
            return Err(format!(
                "{label} documents no per-skill switch Loadglass can write"
            ));
        }
    }
    Ok((files, already))
}

fn pointer_escape(key: &str) -> String {
    key.replace('~', "~0").replace('/', "~1")
}

fn mcp_ops(
    name: &str,
    client: &str,
    enable: bool,
    file: Option<&Path>,
    snapshot: &InventorySnapshot,
) -> Result<(FileOps, bool), String> {
    let label = agent_label(client);
    let mut records: Vec<&McpRecord> = snapshot
        .mcps
        .iter()
        .filter(|m| m.name == name && m.client == client)
        .filter(|m| m.control.as_ref().is_none_or(|c| c.state != "inactive"))
        .collect();
    if let Some(file) = file {
        let wanted = fs::canonicalize(file).unwrap_or_else(|_| file.to_path_buf());
        records.retain(|m| {
            fs::canonicalize(&m.path).unwrap_or_else(|_| PathBuf::from(&m.path)) == wanted
        });
    }
    let record = match records.as_slice() {
        [] => {
            return Err(format!(
                "{label} has no MCP server named `{name}`{} in the current scan; check `loadglass ls mcp --for {client}`",
                file.map(|f| format!(" in {}", f.display()))
                    .unwrap_or_default()
            ));
        }
        [one] => *one,
        many => {
            let files: Vec<&str> = many.iter().map(|m| m.path.as_str()).collect();
            return Err(format!(
                "`{name}` is configured in {} {label} files; choose one with --file: {}",
                many.len(),
                files.join(", ")
            ));
        }
    };
    let control = record.control.as_ref();
    if control.and_then(|c| c.plugin_id.as_ref()).is_some() {
        return Err(format!(
            "`{name}` comes with a plugin; turn the plugin off instead.{}",
            refusal(control.and_then(|c| c.how.as_deref()))
        ));
    }
    let switchable = control
        .and_then(|c| c.toggle_for.as_ref())
        .is_some_and(|clients| clients.iter().any(|c| c == client));
    let file_name = Path::new(&record.path)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or_default();
    let mechanism = mcp_switch(client, file_name)
        .filter(|_| switchable)
        .ok_or_else(|| {
            format!(
                "{label} documents no per-server switch Loadglass can write for {file_name}.{}",
                refusal(control.and_then(|c| c.how.as_deref()))
            )
        })?;
    let off = control.is_some_and(|c| c.disabled_for_client(client));
    let already = off != enable;
    let server_file = PathBuf::from(&record.path);
    let mut files: FileOps = Vec::new();
    match mechanism {
        "enabled-flag" if client == "codex" => {
            files.push((
                server_file,
                vec![Op::Toml(TomlEdit::McpEnabled {
                    name: name.to_owned(),
                    enabled: enable,
                })],
            ));
        }
        "enabled-flag" | "disabled-flag" => {
            let text = read_config(&server_file)?.unwrap_or_default();
            let parsed = jsonc::parse_value(&text).map_err(|e| parse_refusal(&server_file, &e))?;
            let entry = server_entry(&parsed, client, name)
                .ok_or_else(|| format!("could not find `{name}` in {}", server_file.display()))?;
            let key = |leaf: &str| {
                let mut p = entry.clone();
                p.push(leaf.to_owned());
                p
            };
            let flag = |leaf: &str| {
                let pointer: String = key(leaf).iter().fold(String::new(), |mut out, k| {
                    out.push('/');
                    out.push_str(&pointer_escape(k));
                    out
                });
                parsed.pointer(&pointer).and_then(Value::as_bool)
            };
            // OpenCode v1 documents `enabled: false`; v2 (`mcp.servers`)
            // and the `disabled`-flag clients document `disabled: true`.
            let use_disabled =
                mechanism == "disabled-flag" || entry.get(1).is_some_and(|k| k == "servers");
            let mut ops = Vec::new();
            if enable {
                if flag("disabled") == Some(true) {
                    ops.push(Op::Json(JsonEdit::Remove(key("disabled"))));
                }
                if flag("enabled") == Some(false) {
                    ops.push(Op::Json(JsonEdit::Remove(key("enabled"))));
                }
            } else if use_disabled {
                ops.push(Op::Json(JsonEdit::Set(key("disabled"), json!(true))));
            } else {
                ops.push(Op::Json(JsonEdit::Set(key("enabled"), json!(false))));
            }
            files.push((server_file, ops));
        }
        "claude-mcpjson" => {
            let project = server_file.parent().unwrap_or(Path::new("."));
            let local = project.join(".claude/settings.local.json");
            let list = path(&["disabledMcpjsonServers"]);
            if enable {
                let mut candidates = vec![project.join(".claude/settings.json"), local];
                if let Some(config) = control.and_then(|c| c.config_path.as_deref()) {
                    let config = PathBuf::from(config);
                    if !candidates.contains(&config) {
                        candidates.push(config);
                    }
                }
                for settings in candidates {
                    files.push((
                        settings,
                        vec![Op::Json(JsonEdit::Pull(list.clone(), json!(name)))],
                    ));
                }
            } else {
                files.push((local, vec![Op::Json(JsonEdit::Push(list, json!(name)))]));
            }
        }
        "excluded-list" => {
            let list = path(&["mcp", "excluded"]);
            if enable {
                let mut candidates = vec![server_file];
                if let Some(config) = control.and_then(|c| c.config_path.as_deref()) {
                    let config = PathBuf::from(config);
                    if !candidates.contains(&config) {
                        candidates.push(config);
                    }
                }
                for settings in candidates {
                    files.push((
                        settings,
                        vec![Op::Json(JsonEdit::Pull(list.clone(), json!(name)))],
                    ));
                }
            } else {
                files.push((
                    server_file,
                    vec![Op::Json(JsonEdit::Push(list, json!(name)))],
                ));
            }
        }
        _ => {
            return Err(format!(
                "{label} documents no per-server switch Loadglass can write"
            ));
        }
    }
    Ok((files, already))
}

/// The key path of server `name` inside a client's MCP file.
fn server_entry(parsed: &Value, client: &str, name: &str) -> Option<Vec<String>> {
    let candidates: &[&[&str]] = match client {
        "opencode" => &[&["mcp", "servers"], &["mcp"]],
        _ => &[&["mcpServers"]],
    };
    candidates.iter().find_map(|container| {
        let mut node = parsed;
        for key in *container {
            node = node.get(key)?;
        }
        node.get(name).filter(|entry| entry.is_object()).map(|_| {
            let mut p = path(container);
            p.push(name.to_owned());
            p
        })
    })
}

// ------------------------------------------------------------------ files

fn parse_refusal(file: &Path, error: &str) -> String {
    format!(
        "could not parse {} ({error}); fix the file (or restore {}{BACKUP_SUFFIX} if Loadglass wrote it) and try again. Nothing was changed",
        file.display(),
        file.display()
    )
}

fn read_config(file: &Path) -> Result<Option<String>, String> {
    match fs::metadata(file) {
        Ok(metadata) if !metadata.is_file() => {
            Err(format!("{} is not a regular file", file.display()))
        }
        Ok(metadata) if metadata.len() > MAX_CONFIG_BYTES => Err(format!(
            "{} is larger than 2 MB; edit it by hand",
            file.display()
        )),
        Ok(_) => fs::read_to_string(file)
            .map(Some)
            .map_err(|e| format!("could not read {}: {e}", file.display())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("could not read {}: {e}", file.display())),
    }
}

fn edit_file(file: &Path, ops: &[Op]) -> Result<Option<EditPlan>, String> {
    let existing = read_config(file)?;
    let before = existing.clone().unwrap_or_default();
    let mut text = before.clone();
    let mut format = "json";
    for op in ops {
        text = match op {
            Op::Json(edit) => jsonc::apply(&text, edit).map_err(|e| parse_refusal(file, &e))?,
            Op::Toml(edit) => {
                format = "toml";
                tomlcfg::apply(&text, edit).map_err(|e| parse_refusal(file, &e))?
            }
        };
    }
    if text == before {
        return Ok(None);
    }
    let display = file.display().to_string();
    Ok(Some(EditPlan {
        diff: unified_diff(&display, &before, &text),
        backup: existing
            .as_ref()
            .map(|_| format!("{display}{BACKUP_SUFFIX}")),
        path: display,
        format,
        creates: existing.is_none(),
        before,
        after: text,
    }))
}

/// Apply one planned edit: refuse if the file changed since the plan, keep a
/// backup, and replace the real file (through symlinks) atomically.
pub(crate) fn apply_edit(edit: &EditPlan) -> Result<(), String> {
    let file = Path::new(&edit.path);
    let current = read_config(file)?;
    if current.as_deref().unwrap_or_default() != edit.before || current.is_none() != edit.creates {
        return Err(format!(
            "{} changed after the plan was made; nothing was written. Run the command again",
            edit.path
        ));
    }
    let target = if current.is_some() {
        fs::canonicalize(file).map_err(|e| format!("could not resolve {}: {e}", edit.path))?
    } else {
        file.to_path_buf()
    };
    let parent = target.parent().unwrap_or(Path::new("."));
    fs::create_dir_all(parent)
        .map_err(|e| format!("could not create {}: {e}", parent.display()))?;
    let permissions = fs::metadata(&target).ok().map(|m| m.permissions());
    if current.is_some() {
        let backup = PathBuf::from(format!("{}{BACKUP_SUFFIX}", target.display()));
        write_atomic(&backup, edit.before.as_bytes(), permissions.clone())?;
    }
    write_atomic(&target, edit.after.as_bytes(), permissions)
}

fn write_atomic(
    target: &Path,
    data: &[u8],
    permissions: Option<fs::Permissions>,
) -> Result<(), String> {
    let parent = target.parent().unwrap_or(Path::new("."));
    let temp = parent.join(format!(
        ".{}.loadglass-{}.tmp",
        target
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("config"),
        std::process::id()
    ));
    let result = (|| -> std::io::Result<()> {
        let mut options = fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            // New files may hold settings next to secrets: owner-only.
            options.mode(0o600);
        }
        let mut out = options.open(&temp)?;
        if let Some(permissions) = permissions {
            out.set_permissions(permissions)?;
        }
        out.write_all(data)?;
        out.sync_all()?;
        fs::rename(&temp, target)
    })();
    result.map_err(|e| {
        let _ = fs::remove_file(&temp);
        format!("could not write {}: {e}", target.display())
    })
}

// ------------------------------------------------------------------ diff

/// Keys whose values are never echoed, and lines too long to be sure of.
fn may_hold_secret(line: &str) -> bool {
    const WORDS: [&str; 12] = [
        "token",
        "secret",
        "password",
        "passwd",
        "api_key",
        "apikey",
        "api-key",
        "authorization",
        "bearer",
        "cookie",
        "credential",
        "private",
    ];
    // A long line with several quoted values is likely minified JSON
    // holding other settings; a long path alone is fine.
    if line.len() > 400 || (line.len() > 160 && line.matches('"').count() > 4) {
        return true;
    }
    let lower = line.to_ascii_lowercase();
    let key = lower.split_once([':', '=']).map_or("", |(key, _)| key);
    WORDS.iter().any(|word| key.contains(word))
        || lower.contains("env")
        || lower.contains("header")
        || (lower.contains("://") && (lower.contains('@') || lower.contains('?')))
}

fn shown(prefix: char, line: &str) -> String {
    if may_hold_secret(line) {
        format!("{prefix}… (line hidden: it may hold a secret)")
    } else {
        format!("{prefix}{line}")
    }
}

/// A one-hunk unified diff (edits are local), with one line of context.
pub(crate) fn unified_diff(file: &str, before: &str, after: &str) -> Vec<String> {
    let a: Vec<&str> = before.lines().collect();
    let b: Vec<&str> = after.lines().collect();
    let prefix = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let suffix = a[prefix..]
        .iter()
        .rev()
        .zip(b[prefix..].iter().rev())
        .take_while(|(x, y)| x == y)
        .count();
    let context = 1;
    let start = prefix.saturating_sub(context);
    let a_end = (a.len() - suffix + context).min(a.len());
    let b_end = (b.len() - suffix + context).min(b.len());
    let mut out = vec![
        format!("--- {file}"),
        format!("+++ {file}"),
        format!(
            "@@ -{},{} +{},{} @@",
            start + 1,
            a_end - start,
            start + 1,
            b_end - start
        ),
    ];
    for line in &a[start..prefix] {
        out.push(shown(' ', line));
    }
    for line in &a[prefix..a.len() - suffix] {
        out.push(shown('-', line));
    }
    for line in &b[prefix..b.len() - suffix] {
        out.push(shown('+', line));
    }
    for line in &a[a.len() - suffix..a_end] {
        out.push(shown(' ', line));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn diff_shows_one_local_hunk_and_hides_secret_lines() {
        let before = "[mcp_servers.docs]\ncommand = \"docs\"\nenv = { API_TOKEN = \"abc\" }\n";
        let after = "[mcp_servers.docs]\ncommand = \"docs\"\nenabled = false\nenv = { API_TOKEN = \"abc\" }\n";
        let diff = unified_diff("config.toml", before, after);
        assert_eq!(
            diff,
            [
                "--- config.toml",
                "+++ config.toml",
                "@@ -2,2 +2,3 @@",
                " command = \"docs\"",
                "+enabled = false",
                " … (line hidden: it may hold a secret)",
            ]
        );
        assert!(!diff.join("\n").contains("abc"));
    }
}
