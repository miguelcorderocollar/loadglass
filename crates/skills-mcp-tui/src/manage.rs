//! Manage actions, like the plugin's inspector buttons: show the dry-run plan
//! from `loadglass manage`, ask, then run it with `--yes`.
//!
//! Every action is an argv after `manage`; free text is validated before it
//! gets here and nothing goes through a shell. The CLI stays the only thing
//! that changes disk, and repeats every check this module makes.

use crate::model::{Row, client_label, installed_clients};
use inventory_core::{ControlRecord, InventorySnapshot, SkillRecord};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::io::{self, BufRead, Write};
use std::path::Path;
use std::process::Command;

/// The upstream tool a form delegates to. Which agents each can target
/// comes from the snapshot's agent list (`scan.clients`), or this build's
/// copy of it (`inventory_core::AGENTS`) for older snapshots; the CLI rejects
/// any other id with a clear message.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tool {
    /// `npx skills`.
    Skills,
    /// `npx add-mcp`.
    AddMcp,
}

impl Tool {
    /// Whether this tool can target `client`.
    pub fn supports(self, snapshot: Option<&InventorySnapshot>, client: &str) -> bool {
        let info = match snapshot {
            Some(snapshot) => inventory_core::snapshot_client(snapshot, client),
            None => inventory_core::agent_info(client).map(|agent| agent.record()),
        };
        info.is_some_and(|info| match self {
            Self::Skills => info.skills_target,
            Self::AddMcp => info.mcp_target,
        })
    }
}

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
    /// `label` is a sentence ("update deploy"); titles show it capitalized
    /// ("Update deploy").
    fn new(label: impl Into<String>, args: Vec<String>) -> Self {
        let label: String = label.into();
        let mut chars = label.chars();
        let label = chars.next().map_or_else(String::new, |first| {
            first.to_uppercase().chain(chars).collect()
        });
        Self { label, args }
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
pub fn manage_name(row: &Row) -> Option<String> {
    if is_safe_name(&row.name) {
        return Some(row.name.clone());
    }
    let folder = row.path.rsplit('/').nth(1).unwrap_or_default();
    is_safe_name(folder).then(|| folder.to_owned())
}

/// `u` / `D` on a skill the skills CLI installed.
pub fn can_manage(row: &Row) -> bool {
    row.kind == "skill"
        && row.installer() == "skills"
        && row.owner != "inactive"
        && manage_name(row).is_some()
}

pub fn request(row: &Row, action: ManageAction) -> Option<ManageRequest> {
    if !can_manage(row) {
        return None;
    }
    let name = manage_name(row)?;
    let mut args = vec!["skills".to_owned(), action.verb().to_owned(), name.clone()];
    if row.lock_scope == "global" {
        args.push("--global".to_owned());
    }
    Some(ManageRequest::new(
        format!("{} {name}", action.verb()),
        args,
    ))
}

fn installed_by(row: &Row) -> &str {
    row.control
        .as_ref()
        .map_or("", |control| control.installed_by.as_str())
}

/// Whether `D` is offered for an MCP server (ignoring which project the TUI
/// runs in).
pub fn can_remove_mcp(row: &Row) -> bool {
    row.kind == "mcp"
        && installed_by(row) == "user"
        && is_safe_name(&row.name)
        && Tool::AddMcp.supports(None, &row.client)
}

/// `manage plugin` actions a plugin row offers: only what the scan says the
/// agent has a command for (`control.manageActions`), never Cursor's.
pub fn plugin_actions(row: &Row) -> Vec<&'static str> {
    if row.kind != "plugin"
        || row.owner == "inactive"
        || !is_safe_name(&row.name)
        || !is_safe_name(&row.client)
    {
        return Vec::new();
    }
    let offered = row
        .control
        .as_ref()
        .map(|control| control.manage_actions.as_slice())
        .unwrap_or_default();
    ["disable", "enable", "remove"]
        .into_iter()
        .filter(|verb| offered.iter().any(|a| a == verb))
        .collect()
}

/// `D` (remove) and `T` (disable/enable) on a plugin: the agent's own
/// command through `manage plugin VERB NAME --client CLIENT`.
pub fn plugin_request(row: &Row, verb: &str) -> Result<ManageRequest, String> {
    if let Some(verb) = plugin_actions(row).into_iter().find(|v| *v == verb) {
        return Ok(ManageRequest::new(
            format!("{verb} plugin {} ({})", row.name, row.client),
            argv(&["plugin", verb, &row.name, "--client", &row.client]),
        ));
    }
    let in_client = row.control.as_ref().is_some_and(|control| {
        control.can_remove == "in-client" || control.can_disable == "in-client"
    });
    Err(if in_client {
        format!(
            "{} has no command for this; do it in the app (see How in the inspector)",
            if row.client == "cursor" {
                inventory_core::agent_name("cursor")
            } else {
                row.client.as_str()
            }
        )
    } else {
        format!(
            "No command can {verb} `{}` here; see How in the inspector",
            row.name
        )
    })
}

/// `T`: disable while it is on, enable while it is off.
pub fn plugin_toggle_request(row: &Row) -> Result<ManageRequest, String> {
    plugin_request(row, "disable").or_else(|_| plugin_request(row, "enable"))
}

/// Keys the inspector lists for a row without needing the snapshot.
pub fn row_keys(row: &Row) -> Vec<(&'static str, &'static str)> {
    if row.kind == "plugin" {
        let actions = plugin_actions(row);
        let mut keys = Vec::new();
        if actions.contains(&"disable") {
            keys.push(("T", "disable"));
        } else if actions.contains(&"enable") {
            keys.push(("T", "enable"));
        }
        if actions.contains(&"remove") {
            keys.push(("D", "remove"));
        }
        return keys;
    }
    if can_manage(row) {
        vec![("u", "update"), ("D", "remove")]
    } else if can_remove_mcp(row) {
        vec![("D", "remove")]
    } else {
        Vec::new()
    }
}

/// `D` on an MCP server: only ones you added yourself (not plugin, harness,
/// or distro), for a client add-mcp can edit. A project-scoped server is
/// only removed from the project the TUI was started in (add-mcp edits the
/// current directory's config).
pub fn mcp_remove_request(row: &Row, cwd: &str) -> Result<ManageRequest, String> {
    if row.kind != "mcp" {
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
    if !Tool::AddMcp.supports(None, &row.client) {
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
                "`{}` is in another project; start the TUI in that project to remove it",
                row.name
            ));
        }
    }
    Ok(ManageRequest::new(
        format!("remove MCP {} from {}", row.name, row.client),
        args,
    ))
}

/// Who reads a skill already: its clients and every compatible client.
fn readers(row: &Row) -> BTreeSet<&str> {
    row.clients
        .iter()
        .chain(&row.compatible)
        .map(String::as_str)
        .filter(|client| *client != "shared")
        .collect()
}

/// `L`: installed clients with a global skills directory that do not read
/// this skill yet.
pub fn link_targets(row: &Row, snapshot: &InventorySnapshot) -> Vec<String> {
    if row.kind != "skill" || row.owner == "inactive" || manage_name(row).is_none() {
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

pub fn link_request(row: &Row, snapshot: &InventorySnapshot, to: &str) -> Option<ManageRequest> {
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
    Some(ManageRequest::new(format!("link {name} to {to}"), args))
}

/// `U`: clients whose global skills directory holds this skill as a link
/// you made (`installedBy: user`), never a real folder or a tool's install.
pub fn unlink_sources(row: &Row, snapshot: &InventorySnapshot) -> Vec<String> {
    if row.kind != "skill" || manage_name(row).is_none() {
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
                .is_some_and(|control| matches!(control.installed_by.as_str(), "user" | "unknown"))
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
    row: &Row,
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
        format!("unlink {name} from {from}"),
        argv(&["unlink", &name, "--from", from]),
    ))
}

// ------------------------------------------------------------------ per-agent

/// How one reader of a record stands with the per-agent switch
/// (`manage skills|mcp disable|enable NAME --client C`, ADR-023). Readers
/// without a state have no switch Loadglass can write.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReaderState {
    /// Switchable and loaded.
    On,
    /// Switchable and turned off in that reader's own configuration.
    Off,
    /// Turned off because the plugin it came with is off (not switchable
    /// here; the plugin's switch applies).
    PluginOff,
}

/// Readers and control of each scanned skill and MCP record, by id: built
/// once (per frame for the list) so per-row lookups do not rescan the
/// snapshot.
pub struct RecordIndex<'a> {
    skills: HashMap<&'a str, Occurrence<'a>>,
    mcps: HashMap<&'a str, Occurrence<'a>>,
}

type Occurrence<'a> = (Vec<&'a str>, Option<&'a ControlRecord>);

impl<'a> RecordIndex<'a> {
    pub fn new(snapshot: &'a InventorySnapshot) -> Self {
        let skills = snapshot
            .skills
            .iter()
            .map(|record| {
                let readers = std::iter::once(&record.primary_client)
                    .chain(&record.compatible_clients)
                    .map(String::as_str)
                    .collect();
                (record.id.as_str(), (readers, record.control.as_ref()))
            })
            .collect();
        let mcps = snapshot
            .mcps
            .iter()
            .map(|record| {
                (
                    record.id.as_str(),
                    (vec![record.client.as_str()], record.control.as_ref()),
                )
            })
            .collect();
        Self { skills, mcps }
    }

    /// The scanned occurrences behind a displayed record (every grouped
    /// skill copy, or the one MCP record).
    fn occurrences(&self, row: &Row) -> Vec<&Occurrence<'a>> {
        match row.kind.as_str() {
            "skill" => row
                .locations
                .iter()
                .map(|location| location.id.as_str())
                .chain(std::iter::once(row.id.as_str()))
                .collect::<BTreeSet<_>>()
                .into_iter()
                .filter_map(|id| self.skills.get(id))
                .collect(),
            "mcp" => self.mcps.get(row.id.as_str()).into_iter().collect(),
            _ => Vec::new(),
        }
    }
}

/// Per-reader switch state of a record, for the inspector's `Read by` and
/// the `T` entries. Switchable: a live occurrence whose `toggleFor` lists the
/// reader (plugin contents never). Off: one of those is disabled for it.
/// Only readers the inspector shows (installed, not hidden) are included.
pub fn reader_states(row: &Row, snapshot: &InventorySnapshot) -> BTreeMap<String, ReaderState> {
    reader_states_in(row, &RecordIndex::new(snapshot))
}

/// [`reader_states`] against an index built once.
pub fn reader_states_in(row: &Row, index: &RecordIndex<'_>) -> BTreeMap<String, ReaderState> {
    let shown: BTreeSet<&str> = row
        .clients
        .iter()
        .chain(&row.compatible)
        .filter(|client| !row.absent.contains(client))
        .map(String::as_str)
        .collect();
    let mut states = BTreeMap::new();
    for (readers, control) in index.occurrences(row) {
        let readers: Vec<&str> = readers
            .iter()
            .copied()
            .filter(|reader| shown.contains(reader))
            .collect();
        let Some(control) = control.filter(|control| control.state != "inactive") else {
            continue;
        };
        if control.plugin_id.is_some() {
            if control.state == "disabled" {
                for reader in readers {
                    states
                        .entry(reader.to_owned())
                        .or_insert(ReaderState::PluginOff);
                }
            }
            continue;
        }
        for client in control.toggle_for.iter().flatten() {
            if !readers.contains(&client.as_str()) {
                continue;
            }
            let off = control.disabled_for_client(client);
            let state = states.entry(client.clone()).or_insert(ReaderState::On);
            if *state == ReaderState::PluginOff {
                *state = ReaderState::On;
            }
            if off {
                *state = ReaderState::Off;
            }
        }
    }
    states
}

/// The name `manage skills|mcp disable|enable` takes for a record.
fn toggle_name(row: &Row) -> Option<String> {
    match row.kind.as_str() {
        "skill" => manage_name(row),
        "mcp" => is_safe_name(&row.name).then(|| row.name.clone()),
        _ => None,
    }
}

/// `T`: readers whose switch the CLI can flip, and whether each is off now.
pub fn toggle_targets(row: &Row, snapshot: &InventorySnapshot) -> Vec<(String, bool)> {
    if toggle_name(row).is_none() {
        return Vec::new();
    }
    reader_states(row, snapshot)
        .into_iter()
        .filter(|(client, _)| is_safe_name(client))
        .filter_map(|(client, state)| match state {
            ReaderState::On => Some((client, false)),
            ReaderState::Off => Some((client, true)),
            ReaderState::PluginOff => None,
        })
        .collect()
}

/// The picker label of a `T` entry: `Turn off for Codex`.
pub fn toggle_label(client: &str, off: bool) -> String {
    format!(
        "Turn {} for {}",
        if off { "on" } else { "off" },
        client_label(client)
    )
}

/// "Remove this copy": each real (not linked) copy of a skill that no tool
/// owns, as `(from, request or refusal)`. `manage skills remove NAME --from
/// CLIENT` moves the folder to the dated `dedupe` backup, which `manage
/// undo-dedupe` restores. Copies a tool would re-create are left out.
pub fn copy_removals(
    row: &Row,
    snapshot: &InventorySnapshot,
) -> Vec<(String, Result<ManageRequest, String>)> {
    if row.kind != "skill" || row.owner == "inactive" || can_manage(row) {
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
    let folder_of = |path: &str| Path::new(path).parent().map(Path::to_path_buf);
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
        let real = folder_of(&copy.canonical_path);
        let linked: BTreeSet<String> = copies
            .iter()
            .filter(|other| other.id != copy.id && other.is_symlink)
            .filter(|other| folder_of(&other.canonical_path) == real)
            .map(|other| client_label(&other.primary_client))
            .collect();
        let from = copy.primary_client.clone();
        let request = if linked.is_empty() {
            let mut args = argv(&["skills", "remove", &name, "--from", &from]);
            if copy.scope == "global" {
                args.push("--global".to_owned());
            }
            Ok(ManageRequest::new(
                format!("remove {name} from {from}"),
                args,
            ))
        } else {
            Err(format!(
                "Can't remove {}'s copy: {} link to it and would lose it; unlink those first",
                client_label(&from),
                linked.into_iter().collect::<Vec<_>>().join(", ")
            ))
        };
        out.push((from, request));
    }
    out
}

/// `D` on a skill: every place it can be removed from, as (choice, label):
/// `unlink:<client>` for a link you made, `skills` for a skills-CLI
/// install (every agent reading its folder), `copy:<client>` for a real
/// folder no tool owns (moved to a backup), then the reversible
/// `off:<client>` alternative for each agent that loads it now.
pub fn remove_places(row: &Row, snapshot: &InventorySnapshot) -> Vec<(String, String)> {
    if row.kind != "skill" {
        return Vec::new();
    }
    let mut places = unlink_sources(row, snapshot)
        .into_iter()
        .map(|client| {
            let label = format!("Unlink from {}", client_label(&client));
            (format!("unlink:{client}"), label)
        })
        .collect::<Vec<_>>();
    if request(row, ManageAction::Remove).is_some() {
        places.push((
            "skills".to_owned(),
            "Remove for every agent (skills CLI)".to_owned(),
        ));
    }
    for (from, request) in copy_removals(row, snapshot) {
        if request.is_ok() {
            let whose = if from == "shared" {
                "the shared".to_owned()
            } else {
                format!("{}'s", client_label(&from))
            };
            let label = format!("Remove {whose} copy (moved to a backup; undo-dedupe restores it)");
            places.push((format!("copy:{from}"), label));
        }
    }
    if places.is_empty() {
        return places;
    }
    for (client, off) in toggle_targets(row, snapshot) {
        if !off {
            let label = format!("Only turn off for {}", client_label(&client));
            places.push((format!("off:{client}"), label));
        }
    }
    places
}

/// The request behind a [`remove_places`] choice.
pub fn remove_place_request(
    row: &Row,
    snapshot: &InventorySnapshot,
    choice: &str,
) -> Option<ManageRequest> {
    if let Some(client) = choice.strip_prefix("unlink:") {
        unlink_request(row, snapshot, client)
    } else if let Some(client) = choice.strip_prefix("off:") {
        toggle_request(row, snapshot, client)
    } else if let Some(from) = choice.strip_prefix("copy:") {
        copy_removals(row, snapshot)
            .into_iter()
            .find(|(client, _)| client == from)
            .and_then(|(_, request)| request.ok())
    } else if choice == "skills" {
        request(row, ManageAction::Remove)
    } else {
        None
    }
}

/// `manage skills|mcp enable|disable NAME --client CLIENT`, plus `--file`
/// when that client configures the server in several files.
pub fn toggle_request(
    row: &Row,
    snapshot: &InventorySnapshot,
    client: &str,
) -> Option<ManageRequest> {
    let off = toggle_targets(row, snapshot)
        .into_iter()
        .find_map(|(target, off)| (target == client).then_some(off))?;
    let name = toggle_name(row)?;
    let verb = if off { "enable" } else { "disable" };
    let group = if row.kind == "mcp" { "mcp" } else { "skills" };
    let mut args = argv(&[group, verb, &name, "--client", client]);
    if row.kind == "mcp" {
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
            .collect::<BTreeSet<_>>();
        if files.len() > 1 {
            if !Path::new(&row.path).is_absolute() {
                return None;
            }
            args.push("--file".into());
            args.push(row.path.clone());
        }
    }
    let noun = if row.kind == "mcp" { "MCP " } else { "" };
    Some(ManageRequest::new(
        format!(
            "turn {} {noun}{name} for {}",
            if off { "on" } else { "off" },
            client_label(client)
        ),
        args,
    ))
}

// ------------------------------------------------------------------ global

/// Installed clients a tool can target, for the client multi-select.
pub fn client_choices(snapshot: Option<&InventorySnapshot>, tool: Tool) -> Vec<String> {
    snapshot
        .map(installed_clients)
        .unwrap_or_default()
        .into_iter()
        .filter(|client| tool.supports(snapshot, client))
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
        format!("install skills from {source}"),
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
    Ok(ManageRequest::new(format!("add MCP server {target}"), args))
}

/// `A`: `skills update --global`.
pub fn update_all_request() -> ManageRequest {
    ManageRequest::new(
        "update all global skills",
        argv(&["skills", "update", "--global"]),
    )
}

// ------------------------------------------------------------------ running

fn ask(prompt: &str) -> io::Result<String> {
    print!("{prompt}");
    io::stdout().flush()?;
    let mut answer = String::new();
    io::stdin().lock().read_line(&mut answer)?;
    Ok(answer)
}

/// Runs the plan on the normal screen: dry run, confirm, run, wait for Enter.
/// Returns a one-line outcome for the status line; failures name the exit
/// code and point at the output above.
pub fn run_in_terminal(cli: &str, request: &ManageRequest) -> String {
    let label = &request.label;
    println!("\n  Loadglass · {label}\n");
    let shown = std::env::var("HOME")
        .ok()
        .filter(|home| !home.is_empty())
        .and_then(|home| cli.strip_prefix(&home).map(|rest| format!("~{rest}")))
        .unwrap_or_else(|| cli.to_owned());
    println!("  $ {shown} manage {}\n", request.args.join(" "));
    let outcome = match Command::new(cli).arg("manage").args(&request.args).status() {
        Err(error) => format!("{label}: could not start {cli}: {error}"),
        Ok(status) if !status.success() => format!(
            "{label}: the plan was refused (exit {}); see the message it printed",
            status.code().unwrap_or(-1)
        ),
        Ok(_) => match ask("\nRun it now? [y/N] ") {
            Ok(answer) if answer.trim().eq_ignore_ascii_case("y") => {
                match Command::new(cli)
                    .arg("manage")
                    .args(&request.args)
                    .arg("--yes")
                    .status()
                {
                    Ok(status) if status.success() => format!("{label}: finished · rescanning"),
                    Ok(status) => format!(
                        "{label}: did not complete (exit {}); see its output",
                        status.code().unwrap_or(-1)
                    ),
                    Err(error) => format!("{label}: could not start {cli}: {error}"),
                }
            }
            Ok(_) => {
                println!("Nothing was run.");
                format!("{label}: nothing was run")
            }
            Err(error) => format!("{label}: could not read the answer: {error}"),
        },
    };
    println!("\n  {outcome}");
    let _ = ask("\nPress Enter to return ");
    outcome
}

#[cfg(test)]
mod tests;
