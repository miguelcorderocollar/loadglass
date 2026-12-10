//! Manage actions, like the plugin's inspector buttons and the TUI's keys:
//! which ones a record offers, and the exact argv after
//! `loadglass manage` for each. Ported from the TUI
//! (`crates/skills-mcp-tui/src/manage.rs`) with the desktop `Record` in place
//! of the TUI row; `runner.rs` runs them dry-run first.
//!
//! Every action is an argv after `manage`; free text is validated before it
//! gets here and nothing goes through a shell. The CLI stays the only thing
//! that changes disk, and repeats every check this module makes.

use crate::i18n::{t, tf};
use crate::model::{Kind, Owner, Record, agent_app_name, client_label, normalized_client};
use inventory_core::{ControlRecord, InventorySnapshot, SkillRecord};
use std::collections::BTreeSet;
use std::path::Path;

/// Registry client ids the `skills` CLI has an `--agent` for. Mirrors
/// `SKILLS_AGENTS` in `skills-mcp-cli/src/manage/mod.rs`; the CLI rejects
/// any other id with a clear message.
pub const SKILLS_CLIENTS: &[&str] = &[
    "amp",
    "antigravity",
    "claude",
    "cline-cli",
    "codex",
    "copilot",
    "crush",
    "cursor",
    "factory-droid",
    "gemini-cli",
    "grok-build",
    "junie",
    "kilo-code",
    "kiro-cli",
    "opencode",
    "pi",
    "qwen-code",
    "roo-code",
    "windsurf",
    "zed",
];

/// Registry client ids `add-mcp` has an `--agent` for (`ADD_MCP_AGENTS`).
pub const ADD_MCP_CLIENTS: &[&str] = &[
    "antigravity",
    "claude",
    "claude-desktop",
    "cline-cli",
    "codex",
    "copilot",
    "cursor",
    "factory-droid",
    "gemini-cli",
    "grok-build",
    "junie",
    "kilo-code",
    "kiro-cli",
    "opencode",
    "pi",
    "vscode",
    "windsurf",
    "zed",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ManageAction {
    Update,
    Remove,
}

impl ManageAction {
    pub const fn verb(self) -> &'static str {
        match self {
            Self::Update => "update",
            Self::Remove => "remove",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ManageRequest {
    /// Short human label for the status line (`link deploy to codex`).
    pub label: String,
    /// Arguments after `manage`, without `--yes`.
    pub args: Vec<String>,
}

impl ManageRequest {
    fn new(label: impl Into<String>, args: Vec<String>) -> Self {
        Self {
            label: label.into(),
            args,
        }
    }

    /// Removes something (a skill, server, link, or plugin): the dialog's
    /// confirm button is drawn as destructive.
    pub fn destructive(&self) -> bool {
        self.args.first().is_some_and(|a| a == "unlink")
            || self.args.get(1).is_some_and(|a| a == "remove")
    }
}

fn argv(parts: &[&str]) -> Vec<String> {
    parts.iter().map(|part| (*part).to_owned()).collect()
}

// ------------------------------------------------------------------ validation

/// `^[A-Za-z0-9._-]{1,100}$`
pub fn is_safe_name(value: &str) -> bool {
    (1..=100).contains(&value.len())
        && value
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
}

/// Empty, option-like, whitespace, or control characters are refused for
/// every free-text value.
fn reject_unsafe(kind: &str, value: &str) -> Result<(), String> {
    if value.is_empty() {
        return Err(format!("{kind} is empty"));
    }
    if value.starts_with('-') {
        return Err(format!("{kind} must not start with `-`"));
    }
    if value.chars().any(char::is_control) {
        return Err(format!("{kind} contains control characters"));
    }
    if value.chars().any(char::is_whitespace) {
        return Err(format!("{kind} must not contain spaces"));
    }
    Ok(())
}

/// Skill and server names: `^[A-Za-z0-9._-]{1,100}$`, not `-…`, `.` or `..`.
pub fn validate_name(kind: &str, value: &str) -> Result<String, String> {
    reject_unsafe(kind, value)?;
    if is_safe_name(value) && value != "." && value != ".." {
        Ok(value.to_owned())
    } else {
        Err(format!(
            "{kind} may use only letters, digits, `.`, `_` and `-` (up to 100)"
        ))
    }
}

fn validate_https(rest: &str) -> Result<(), String> {
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    if authority.is_empty() {
        return Err("the https URL has no host".into());
    }
    if authority.contains('@') {
        return Err("URLs with credentials are refused; add them in the client instead".into());
    }
    if rest.contains('?') || rest.contains('#') {
        return Err(
            "URLs with a query string or fragment are refused (they often carry tokens)".into(),
        );
    }
    Ok(())
}

/// Skill source: `owner/repo`, an https URL, or a local path (`~/` is
/// expanded against `home`; the CLI checks that the path exists).
pub fn validate_source(value: &str, home: &str) -> Result<String, String> {
    reject_unsafe("Source", value)?;
    if let Some(rest) = value.strip_prefix("https://") {
        validate_https(rest)?;
        return Ok(value.to_owned());
    }
    if value.contains("://") {
        return Err("Source must be owner/repo, an https URL, or a local path".into());
    }
    if let Some(rest) = value.strip_prefix("~/") {
        if home.is_empty() {
            return Err("cannot expand `~`: HOME is not set".into());
        }
        return Ok(format!("{}/{rest}", home.trim_end_matches('/')));
    }
    if value.starts_with('/') || value.starts_with("./") || value.starts_with("../") {
        return Ok(value.to_owned());
    }
    let segment = |s: &str| {
        !s.is_empty()
            && s != "."
            && s != ".."
            && s.chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
    };
    let parts: Vec<&str> = value.split('/').collect();
    if parts.len() == 2 && parts.iter().all(|part| segment(part)) {
        return Ok(value.to_owned());
    }
    if Path::new(value).exists() {
        return Ok(value.to_owned());
    }
    Err("Source must be owner/repo, an https URL, or a local path".into())
}

/// MCP target: an https URL or an npm package (`@scope/name@version`).
pub fn validate_mcp_target(value: &str) -> Result<String, String> {
    reject_unsafe("Target", value)?;
    if let Some(rest) = value.strip_prefix("https://") {
        validate_https(rest)?;
        return Ok(value.to_owned());
    }
    let invalid = || "Target must be an https URL or an npm package name".to_owned();
    if value.contains("://") {
        return Err(invalid());
    }
    let (scope, rest) = match value.strip_prefix('@') {
        Some(scoped) => match scoped.split_once('/') {
            Some((scope, rest)) => (Some(scope), rest),
            None => return Err(invalid()),
        },
        None => (None, value),
    };
    let (name, version) = match rest.split_once('@') {
        Some((name, version)) => (name, Some(version)),
        None => (rest, None),
    };
    let npm_part = |s: &str| {
        !s.is_empty()
            && s.len() <= 214
            && s.chars().all(|c| {
                c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '.' | '_' | '-')
            })
    };
    let version_ok = version.is_none_or(|v| {
        !v.is_empty()
            && v.chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | '^' | '~'))
    });
    if scope.is_none_or(npm_part) && npm_part(name) && version_ok {
        Ok(value.to_owned())
    } else {
        Err(invalid())
    }
}

// ------------------------------------------------------------------ per-row

/// The skills-CLI name of a record: its display name, else its folder.
pub fn manage_name(row: &Record) -> Option<String> {
    if is_safe_name(&row.name) {
        return Some(row.name.clone());
    }
    let folder = row.path.rsplit('/').nth(1).unwrap_or_default();
    is_safe_name(folder).then(|| folder.to_owned())
}

/// `u` / `D` on a skill the skills CLI installed.
pub fn can_manage(row: &Record) -> bool {
    row.kind == Kind::Skill
        && row.installer == "skills"
        && row.owner != Owner::Inactive
        && manage_name(row).is_some()
}

pub fn request(row: &Record, action: ManageAction) -> Option<ManageRequest> {
    if !can_manage(row) {
        return None;
    }
    let name = manage_name(row)?;
    let mut args = vec!["skills".to_owned(), action.verb().to_owned(), name.clone()];
    if row.lock_scope == "global" {
        args.push("--global".to_owned());
    }
    let key = match action {
        ManageAction::Update => "manage.updateRun",
        ManageAction::Remove => "manage.removeRun",
    };
    Some(ManageRequest::new(tf(key, &[&name]), args))
}

fn installed_by(row: &Record) -> &str {
    row.installed_by.as_str()
}

/// Whether `D` is offered for an MCP server (ignoring which project the TUI
/// runs in). The remove sheet asks `mcp_remove_request` instead, which
/// also knows the project; kept for the TUI parity tests.
#[cfg(test)]
pub fn can_remove_mcp(row: &Record) -> bool {
    row.kind == Kind::Mcp
        && installed_by(row) == "user"
        && is_safe_name(&row.name)
        && ADD_MCP_CLIENTS.contains(&row.client.as_str())
}

/// `D` on an MCP server: only ones you added yourself (not plugin, harness,
/// or distro), for a client add-mcp can edit. A project-scoped server is
/// only removed from the project the TUI was started in (add-mcp edits the
/// current directory's config).
pub fn mcp_remove_request(row: &Record, cwd: &str) -> Result<ManageRequest, String> {
    if row.kind != Kind::Mcp {
        return Err("Not an MCP server".into());
    }
    if installed_by(row) != "user" {
        return Err(
            "Only MCP servers you added can be removed here; plugin, built-in, and system ones cannot"
                .into(),
        );
    }
    if !is_safe_name(&row.name) {
        return Err(format!(
            "`{}` is not a name add-mcp can remove; edit the config yourself",
            row.name
        ));
    }
    if !ADD_MCP_CLIENTS.contains(&row.client.as_str()) {
        return Err(format!(
            "add-mcp cannot edit {}'s config; remove `{}` there yourself",
            row.client, row.name
        ));
    }
    let mut args = argv(&["mcp", "remove", &row.name, "--agent", &row.client]);
    if row.scope == "global" {
        args.push("--global".into());
    } else {
        let inside =
            !cwd.is_empty() && Path::new(&row.path).starts_with(Path::new(cwd)) && cwd != "/";
        if !inside {
            return Err(format!(
                "`{}` is in another project; start the app in that project to remove it",
                row.name
            ));
        }
    }
    Ok(ManageRequest::new(
        tf(
            "manage.removeCopyRun",
            &[&row.name, &agent_app_name(&row.client)],
        ),
        args,
    ))
}

/// Who reads a skill already: its clients and every compatible client.
fn readers(row: &Record) -> BTreeSet<&str> {
    row.clients
        .iter()
        .chain(&row.compatible)
        .map(String::as_str)
        .filter(|client| *client != "shared")
        .collect()
}

/// `L`: installed clients with a global skills directory that do not read
/// this skill yet.
pub fn link_targets(row: &Record, snapshot: &InventorySnapshot) -> Vec<String> {
    if row.kind != Kind::Skill || row.owner == Owner::Inactive || manage_name(row).is_none() {
        return Vec::new();
    }
    let installed = installed_clients(snapshot);
    let readers = readers(row);
    snapshot
        .scan
        .client_skill_dirs
        .keys()
        .filter(|client| installed.contains(*client))
        .filter(|client| !readers.contains(client.as_str()) && client.as_str() != "shared")
        .filter(|client| is_safe_name(client))
        .cloned()
        .collect()
}

fn folder_name(record: &SkillRecord) -> Option<&str> {
    Path::new(&record.canonical_path)
        .parent()
        .and_then(Path::file_name)
        .and_then(|name| name.to_str())
}

/// Whether `link` would find several folders for `name` and need `--from`
/// (the same rule as the CLI).
fn has_several_folders(snapshot: &InventorySnapshot, name: &str) -> bool {
    snapshot
        .skills
        .iter()
        .filter(|record| record.name == name || folder_name(record) == Some(name))
        .filter(|record| {
            record
                .control
                .as_ref()
                .is_none_or(|control| control.state != "inactive")
        })
        .filter_map(|record| Path::new(&record.canonical_path).parent())
        .collect::<BTreeSet<_>>()
        .len()
        > 1
}

pub fn link_request(row: &Record, snapshot: &InventorySnapshot, to: &str) -> Option<ManageRequest> {
    if !link_targets(row, snapshot)
        .iter()
        .any(|client| client == to)
    {
        return None;
    }
    let name = manage_name(row)?;
    let mut args = argv(&["link", &name, "--to", to]);
    if has_several_folders(snapshot, &name) && is_safe_name(&row.client) {
        args.push("--from".into());
        args.push(row.client.clone());
    }
    Some(ManageRequest::new(
        tf("manage.linkRun", &[&name, &agent_app_name(to)]),
        args,
    ))
}

/// `U`: clients whose global skills directory holds this skill as a link
/// you made (`installedBy: user`), never a real folder or a tool's install.
pub fn unlink_sources(row: &Record, snapshot: &InventorySnapshot) -> Vec<String> {
    if row.kind != Kind::Skill || manage_name(row).is_none() {
        return Vec::new();
    }
    let ids: BTreeSet<&str> = row
        .locations
        .iter()
        .map(|location| location.id.as_str())
        .chain(std::iter::once(row.id.as_str()))
        .collect();
    let dirs = &snapshot.scan.client_skill_dirs;
    snapshot
        .skills
        .iter()
        .filter(|record| ids.contains(record.id.as_str()) && record.is_symlink)
        .filter(|record| {
            record
                .control
                .as_ref()
                .is_some_and(|control| control.installed_by == "user")
        })
        .filter(|record| {
            dirs.get(&record.primary_client).is_some_and(|dir| {
                Path::new(&record.path)
                    .parent()
                    .and_then(Path::parent)
                    .is_some_and(|parent| parent == Path::new(dir))
            })
        })
        .map(|record| record.primary_client.clone())
        .filter(|client| is_safe_name(client))
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect()
}

pub fn unlink_request(
    row: &Record,
    snapshot: &InventorySnapshot,
    from: &str,
) -> Option<ManageRequest> {
    if !unlink_sources(row, snapshot)
        .iter()
        .any(|client| client == from)
    {
        return None;
    }
    let name = manage_name(row)?;
    Some(ManageRequest::new(
        tf("manage.unlinkRun", &[&name, &agent_app_name(from)]),
        argv(&["unlink", &name, "--from", from]),
    ))
}

/// A real folder no tool owns, removable with `manage skills remove NAME
/// --from CLIENT` (the CLI moves it to the dated `dedupe` backup).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CopyRemoval {
    /// The `--from` client (`shared` for `~/.agents/skills`).
    pub from: String,
    /// The skill folder, absolute.
    pub folder: String,
    /// Installed agents that read this folder (all of them lose it).
    pub readers: Vec<String>,
    /// The request, or why it is refused (other agents link to it).
    pub request: Result<ManageRequest, String>,
}

/// "Remove this copy": every real (not linked) copy of a skill that no
/// tool owns, so nothing would re-create it. Copies the skills CLI, a
/// plugin, the agent, a sync or the OS owns are left to their own rows.
pub fn copy_removals(row: &Record, snapshot: &InventorySnapshot) -> Vec<CopyRemoval> {
    if row.kind != Kind::Skill || row.owner == Owner::Inactive || can_manage(row) {
        return Vec::new();
    }
    let Some(name) = manage_name(row) else {
        return Vec::new();
    };
    let ids: BTreeSet<&str> = row
        .locations
        .iter()
        .map(|location| location.id.as_str())
        .chain(std::iter::once(row.id.as_str()))
        .collect();
    let copies: Vec<&SkillRecord> = snapshot
        .skills
        .iter()
        .filter(|record| ids.contains(record.id.as_str()))
        .collect();
    let installed = installed_clients(snapshot);
    let folder_of = |path: &str| {
        Path::new(path)
            .parent()
            .map(|p| p.display().to_string())
            .unwrap_or_default()
    };
    let mut seen = BTreeSet::new();
    let mut out = Vec::new();
    for copy in &copies {
        let owner = copy
            .control
            .as_ref()
            .map_or("", |control| control.installed_by.as_str());
        if copy.is_symlink
            || !matches!(owner, "user" | "unknown" | "")
            || !is_safe_name(&copy.primary_client)
            || !seen.insert((copy.primary_client.clone(), copy.scope.clone()))
        {
            continue;
        }
        let folder = folder_of(&copy.path);
        let real = folder_of(&copy.canonical_path);
        // Links into this folder would dangle: the CLI refuses, so say so.
        let linked: BTreeSet<String> = copies
            .iter()
            .filter(|other| other.id != copy.id && other.is_symlink)
            .filter(|other| folder_of(&other.canonical_path) == real)
            .map(|other| client_label(&other.primary_client))
            .collect();
        let readers: Vec<String> = std::iter::once(&copy.primary_client)
            .chain(&copy.compatible_clients)
            .map(|client| normalized_client(client))
            .filter(|client| installed.contains(client))
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        let request = if linked.is_empty() {
            let mut args = argv(&["skills", "remove", &name, "--from", &copy.primary_client]);
            if copy.scope == "global" {
                args.push("--global".to_owned());
            }
            Ok(ManageRequest::new(
                tf(
                    "manage.removeCopyRun",
                    &[&name, &agent_app_name(&copy.primary_client)],
                ),
                args,
            ))
        } else {
            Err(tf(
                "desktop.remove.linkedFirst",
                &[&linked.into_iter().collect::<Vec<_>>().join(", ")],
            ))
        };
        out.push(CopyRemoval {
            from: copy.primary_client.clone(),
            folder,
            readers,
            request,
        });
    }
    out
}

// ------------------------------------------------------------------ plugins

/// `manage plugin` actions a plugin row offers, in button order (toggles
/// first, the destructive one last). Only what the scan says the agent has
/// a command for (`control.manageActions`); the CLI checks it again.
pub fn plugin_actions(row: &Record) -> Vec<&'static str> {
    if row.kind != Kind::Plugin
        || row.owner == Owner::Inactive
        || !is_safe_name(&row.name)
        || !is_safe_name(&row.client)
    {
        return Vec::new();
    }
    ["disable", "enable", "remove"]
        .into_iter()
        .filter(|verb| row.manage_actions.iter().any(|a| a == verb))
        .collect()
}

/// `manage plugin VERB NAME --client CLIENT`, when the row offers VERB.
pub fn plugin_request(row: &Record, verb: &str) -> Option<ManageRequest> {
    let verb = plugin_actions(row).into_iter().find(|v| *v == verb)?;
    Some(ManageRequest::new(
        tf(
            match verb {
                "disable" => "manage.disableRun",
                "enable" => "manage.enableRun",
                _ => "manage.removeRun",
            },
            &[&row.name],
        ),
        argv(&["plugin", verb, &row.name, "--client", &row.client]),
    ))
}

/// `T`: disable while on, enable while off (disable when both are offered).
pub fn plugin_toggle_request(row: &Record) -> Option<ManageRequest> {
    plugin_request(row, "disable").or_else(|| plugin_request(row, "enable"))
}

/// "Removing figma also removes 7 skills, 1 MCP server from Cursor.", or
/// empty when the plugin bundles neither.
pub fn plugin_remove_effect(row: &Record) -> String {
    if row.kind != Kind::Plugin {
        return String::new();
    }
    let mut parts = Vec::new();
    if row.child_skills > 0 {
        parts.push(Kind::Skill.count(row.child_skills));
    }
    if row.child_mcps > 0 {
        parts.push(Kind::Mcp.count(row.child_mcps));
    }
    if parts.is_empty() {
        return String::new();
    }
    tf(
        "manage.pluginRemoveEffect",
        &[&row.name, &parts.join(", "), &client_label(&row.client)],
    )
}

/// Manual steps for what an agent has no command for (the plugin's
/// `pluginSteps`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PluginSteps {
    pub title: String,
    pub reason: String,
    pub steps: Vec<String>,
    pub note: String,
    /// The steps say what the `how` card would; hide that card.
    pub hide_how: bool,
}

pub fn plugin_steps(row: &Record) -> Option<PluginSteps> {
    if row.kind != Kind::Plugin || row.owner == Owner::Inactive {
        return None;
    }
    let agent = agent_app_name(&row.client);
    if row.client == "cursor" && (row.can_remove == "in-client" || row.can_disable == "in-client") {
        return Some(PluginSteps {
            title: tf("steps.removeIn", &[&agent]),
            reason: tf("steps.noCommand", &[&agent]),
            steps: vec![
                t("steps.cursor.1"),
                tf("steps.cursor.2", &[&row.name]),
                t("steps.cursor.3"),
            ],
            note: t("steps.cursor.note"),
            hide_how: true,
        });
    }
    if row.client == "codex"
        && row.can_disable == "yes"
        && !row.manage_actions.iter().any(|a| a == "disable")
    {
        return Some(PluginSteps {
            title: tf("steps.toggleIn", &[&agent]),
            reason: tf("steps.noToggleCommand", &[&agent]),
            steps: vec![t("steps.codex.1"), tf("steps.codex.2", &[&row.name])],
            note: String::new(),
            hide_how: true,
        });
    }
    None
}

// ------------------------------------------------------------------ per-agent

/// One reader's on/off switch for a record (ADR-023), from the snapshot's
/// `control.toggleFor` and `control.disabledFor`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AgentSwitch {
    /// On for this agent; a click turns it off.
    On,
    /// Off for this agent; a click turns it back on.
    Off,
    /// Off because its plugin is off; only the plugin switches it.
    OffViaPlugin,
}

/// The snapshot occurrences behind a display record: each one's control and
/// the clients that read it.
fn occurrences<'a>(
    row: &Record,
    snapshot: &'a InventorySnapshot,
) -> Vec<(Option<&'a ControlRecord>, Vec<&'a str>)> {
    match row.kind {
        Kind::Skill => {
            let ids: BTreeSet<&str> = row
                .locations
                .iter()
                .map(|location| location.id.as_str())
                .chain(std::iter::once(row.id.as_str()))
                .collect();
            snapshot
                .skills
                .iter()
                .filter(|record| ids.contains(record.id.as_str()))
                .map(|record| {
                    let clients = std::iter::once(record.primary_client.as_str())
                        .chain(record.compatible_clients.iter().map(String::as_str))
                        .collect();
                    (record.control.as_ref(), clients)
                })
                .collect()
        }
        Kind::Mcp => snapshot
            .mcps
            .iter()
            .filter(|record| record.id == row.id)
            .map(|record| (record.control.as_ref(), vec![record.client.as_str()]))
            .collect(),
        _ => Vec::new(),
    }
}

/// Agents that have this record off while no other copy is loaded for
/// them, e.g. `["codex"]`. The record can still be active for others; the
/// surfaces draw these faded with "Off in Codex".
pub fn off_clients(row: &Record, snapshot: &InventorySnapshot) -> Vec<String> {
    let mut off = BTreeSet::new();
    let mut loaded = BTreeSet::new();
    for (control, readers) in occurrences(row, snapshot) {
        if control.is_some_and(|c| c.state == "inactive") {
            continue;
        }
        for reader in readers {
            let client = normalized_client(reader);
            if client.is_empty() || client == "shared" {
                continue;
            }
            if control.is_some_and(|c| c.disabled_for_client(&client)) {
                off.insert(client);
            } else {
                loaded.insert(client);
            }
        }
    }
    off.difference(&loaded).cloned().collect()
}

/// The name `manage skills|mcp disable|enable` gets: the same name the other
/// manage actions use, and only when it passes [`validate_name`].
fn toggle_name(row: &Record) -> Option<String> {
    let name = match row.kind {
        Kind::Skill => manage_name(row)?,
        Kind::Mcp => row.name.clone(),
        _ => return None,
    };
    validate_name("Name", &name).ok()
}

/// Whether `client` (a reader chip) can switch this record, and which way
/// it is now. `None`: no switch for that agent, so the chip stays plain.
pub fn agent_switch(
    row: &Record,
    snapshot: &InventorySnapshot,
    client: &str,
) -> Option<AgentSwitch> {
    let occurrences = occurrences(row, snapshot);
    let switchable: Vec<&ControlRecord> = occurrences
        .iter()
        .filter_map(|(control, _)| *control)
        .filter(|control| control.state != "inactive")
        .filter(|control| {
            control
                .toggle_for
                .as_ref()
                .is_some_and(|clients| clients.iter().any(|c| c == client))
        })
        .collect();
    if !switchable.is_empty()
        && toggle_name(row).is_some()
        && validate_name("Client", client).is_ok()
    {
        let off = switchable
            .iter()
            .any(|control| control.disabled_for_client(client));
        return Some(if off {
            AgentSwitch::Off
        } else {
            AgentSwitch::On
        });
    }
    let plugin_off = occurrences.iter().any(|(control, readers)| {
        control.is_some_and(|c| c.plugin_id.is_some() && c.state == "disabled")
            && readers
                .iter()
                .any(|reader| *reader == client || normalized_client(reader) == client)
    });
    plugin_off.then_some(AgentSwitch::OffViaPlugin)
}

/// Every agent with an on/off switch for this record, and its state now
/// (the toggles sheet lists these), in name order.
pub fn switchable_clients(
    row: &Record,
    snapshot: &InventorySnapshot,
) -> Vec<(String, AgentSwitch)> {
    let installed = installed_clients(snapshot);
    let clients: BTreeSet<String> = occurrences(row, snapshot)
        .iter()
        .filter_map(|(control, _)| *control)
        .filter(|control| control.state != "inactive")
        .filter_map(|control| control.toggle_for.as_ref())
        .flatten()
        .filter(|client| installed.contains(*client))
        .cloned()
        .collect();
    clients
        .into_iter()
        .filter_map(|client| {
            let state = agent_switch(row, snapshot, &client)?;
            (state != AgentSwitch::OffViaPlugin).then_some((client, state))
        })
        .collect()
}

/// A click on a switchable reader chip: `skills|mcp disable|enable NAME
/// --client CLIENT`, plus `--file PATH` when that agent has the server in
/// several config files.
pub fn toggle_request(
    row: &Record,
    snapshot: &InventorySnapshot,
    client: &str,
) -> Option<ManageRequest> {
    let verb = match agent_switch(row, snapshot, client)? {
        AgentSwitch::On => "disable",
        AgentSwitch::Off => "enable",
        AgentSwitch::OffViaPlugin => return None,
    };
    let name = toggle_name(row)?;
    let group = if row.kind == Kind::Mcp {
        "mcp"
    } else {
        "skills"
    };
    let mut args = argv(&[group, verb, &name, "--client", client]);
    if row.kind == Kind::Mcp && !row.path.is_empty() {
        let files = snapshot
            .mcps
            .iter()
            .filter(|record| record.name == name && record.client == client)
            .filter(|record| {
                record
                    .control
                    .as_ref()
                    .is_none_or(|control| control.state != "inactive")
            })
            .map(|record| record.path.as_str())
            .collect::<BTreeSet<_>>()
            .len();
        if files > 1 {
            args.push("--file".into());
            args.push(row.path.clone());
        }
    }
    Some(ManageRequest::new(
        tf(
            if verb == "disable" {
                "manage.switchOffRun"
            } else {
                "manage.switchOnRun"
            },
            &[&name, &agent_app_name(client)],
        ),
        args,
    ))
}

// ------------------------------------------------------------------ global

/// Clients installed here, as the snapshot reports them (same as the TUI).
pub fn installed_clients(snapshot: &InventorySnapshot) -> BTreeSet<String> {
    if !snapshot.scan.detected_clients.is_empty() {
        return snapshot.scan.detected_clients.iter().cloned().collect();
    }
    snapshot
        .sources
        .iter()
        .filter(|source| source.status == "present" && source.client != "shared")
        .map(|source| source.client.clone())
        .collect()
}

/// Installed clients a tool can target, for the client multi-select.
pub fn client_choices(snapshot: Option<&InventorySnapshot>, supported: &[&str]) -> Vec<String> {
    snapshot
        .map(installed_clients)
        .unwrap_or_default()
        .into_iter()
        .filter(|client| supported.contains(&client.as_str()))
        .collect()
}

fn push_agents(args: &mut Vec<String>, clients: &[String]) -> Result<(), String> {
    for client in clients {
        let client = validate_name("Client", client)?;
        args.push("--agent".into());
        args.push(client);
    }
    Ok(())
}

/// `a`: `skills add SOURCE --global --agent …`.
pub fn install_skill_request(
    source: &str,
    clients: &[String],
    home: &str,
) -> Result<ManageRequest, String> {
    let source = validate_source(source, home)?;
    let mut args = argv(&["skills", "add", &source, "--global"]);
    push_agents(&mut args, clients)?;
    Ok(ManageRequest::new(
        tf("manage.installRun", &[&source]),
        args,
    ))
}

/// `M`: `mcp add TARGET [--name NAME] --global --agent …`.
pub fn add_mcp_request(
    target: &str,
    name: &str,
    clients: &[String],
) -> Result<ManageRequest, String> {
    let target = validate_mcp_target(target)?;
    let mut args = argv(&["mcp", "add", &target]);
    if !name.is_empty() {
        args.push("--name".into());
        args.push(validate_name("Name", name)?);
    }
    args.push("--global".into());
    push_agents(&mut args, clients)?;
    let shown = if name.is_empty() { &target } else { name };
    Ok(ManageRequest::new(tf("manage.addMcpRun", &[shown]), args))
}

/// `K`: read-only `skills check`.
pub fn check_request() -> ManageRequest {
    ManageRequest::new(t("manage.checkRun"), argv(&["skills", "check"]))
}

/// `A`: `skills update --global`.
pub fn update_all_request() -> ManageRequest {
    ManageRequest::new(
        t("manage.updateAllRun"),
        argv(&["skills", "update", "--global"]),
    )
}

#[cfg(test)]
mod tests;
