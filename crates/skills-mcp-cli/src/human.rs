//! Human-oriented commands: `ls`, `show`, and `doctor`.
//!
//! These read the same v3 snapshot as every other surface and only change
//! presentation. Grouping follows the ownership vocabulary shared with the
//! Omarchy plugin and the TUI: installed by you, from plugins, built into a
//! client, and from the distribution.

use crate::args::{DoctorArgs, LsArgs, LsKind, ShowArgs};
use crate::commands::{read_snapshot, scan_for_cli};
use inventory_core::{
    ControlRecord, InventorySnapshot, McpRecord, OWNER_GROUPS, PluginRecord, SkillRecord,
};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use std::io::{IsTerminal, Write};

mod effective;

/// `println!` that exits quietly when the reader goes away (`ls | head`).
macro_rules! out {
    () => { out!("") };
    ($($arg:tt)*) => {{
        let mut stdout = std::io::stdout().lock();
        if let Err(error) = writeln!(stdout, $($arg)*) {
            if error.kind() == std::io::ErrorKind::BrokenPipe {
                std::process::exit(0);
            }
        }
    }};
}
pub(crate) use out;

/// Owner groups in display order (`inventory_core::OWNER_GROUPS`, see
/// docs/vocabulary.md). Shared by `ls`, `show`, and `--json`.
pub(crate) const GROUPS: [(&str, &str); 7] = {
    let g = OWNER_GROUPS;
    [
        (g[0].id, g[0].title),
        (g[1].id, g[1].title),
        (g[2].id, g[2].title),
        (g[3].id, g[3].title),
        (g[4].id, g[4].title),
        (g[5].id, g[5].title),
        (g[6].id, g[6].title),
    ]
};

/// The owner group the scan wrote (`control.group`), or the same rule for
/// older snapshots.
pub(crate) fn group_of(control: Option<&ControlRecord>) -> &'static str {
    let Some(control) = control else {
        return "unknown";
    };
    let group = control.owner_group();
    OWNER_GROUPS
        .iter()
        .find(|known| known.id == group)
        .map_or("unknown", |known| known.id)
}

fn group_title(id: &str) -> &'static str {
    OWNER_GROUPS
        .iter()
        .find(|group| group.id == id)
        .map_or("", |group| group.title)
}

pub(crate) struct Style {
    pub(crate) color: bool,
}

impl Style {
    pub(crate) fn detect() -> Self {
        let color = std::io::stdout().is_terminal() && std::env::var_os("NO_COLOR").is_none();
        Self { color }
    }
    pub(crate) fn paint(&self, code: &str, text: &str) -> String {
        if self.color {
            format!("\x1b[{code}m{text}\x1b[0m")
        } else {
            text.to_owned()
        }
    }
    pub(crate) fn bold(&self, text: &str) -> String {
        self.paint("1", text)
    }
    pub(crate) fn dim(&self, text: &str) -> String {
        self.paint("2", text)
    }
    pub(crate) fn accent(&self, text: &str) -> String {
        self.paint("36", text)
    }
    pub(crate) fn warn(&self, text: &str) -> String {
        self.paint("33", text)
    }
    pub(crate) fn error(&self, text: &str) -> String {
        self.paint("31", text)
    }
}

pub(crate) fn width() -> usize {
    std::env::var("COLUMNS")
        .ok()
        .and_then(|value| value.parse().ok())
        .filter(|value| *value >= 40)
        .unwrap_or(100)
}

pub(crate) fn truncate(text: &str, max: usize) -> String {
    let text = crate::util::clean_text(text)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    if text.chars().count() <= max {
        return text;
    }
    let cut: String = text.chars().take(max.saturating_sub(1)).collect();
    format!("{}…", cut.trim_end())
}

/// Fit a path into `max` columns by cutting the middle, so the start (which
/// root it is under) and the end (which file) both stay readable.
pub(crate) fn truncate_path(path: &str, max: usize) -> String {
    let path = crate::util::clean_text(path);
    let len = path.chars().count();
    if len <= max {
        return path;
    }
    let max = max.max(5);
    let head = (max - 1) / 3;
    let tail = max - 1 - head;
    let start: String = path.chars().take(head).collect();
    let end: String = path.chars().skip(len - tail).collect();
    format!("{start}…{end}")
}

pub(crate) fn pad(text: &str, width: usize) -> String {
    let len = text.chars().count();
    if len >= width {
        text.to_owned()
    } else {
        format!("{text}{}", " ".repeat(width - len))
    }
}

fn state_mark(style: &Style, control: Option<&ControlRecord>) -> String {
    match control.map(|c| c.state.as_str()) {
        Some("disabled") => style.warn("○"),
        Some("inactive") => style.dim("◌"),
        _ => style.accent("●"),
    }
}

pub(crate) fn load(
    input: Option<&std::path::Path>,
    common: &crate::args::CommonArgs,
    controls: &crate::args::ScanControls,
    progress: crate::args::ProgressFormat,
    explicit: &[&str],
    for_terminal: bool,
) -> Result<InventorySnapshot, String> {
    crate::validate::or_exit(crate::validate::common(common));
    let explicit_ids: Vec<String> = explicit.iter().map(|id| (*id).to_owned()).collect();
    crate::validate::or_exit(crate::validate::check_clients("--for", &explicit_ids));
    let mut snapshot = match input {
        Some(path) => read_snapshot(path)?,
        None => scan_for_cli(common, controls, progress)?,
    };
    crate::config::apply_visibility(&mut snapshot, common, explicit);
    // Text views print snapshot strings, which may come from a hand-edited
    // file; JSON output is escaped by the serializer and stays exact.
    if for_terminal {
        snapshot = crate::util::clean_snapshot(snapshot);
    }
    Ok(snapshot)
}

/// One logical skill: occurrences that resolve to the same file are one
/// skill reachable through several mounts.
#[derive(Serialize)]
pub(crate) struct SkillGroup<'a> {
    pub(crate) name: &'a str,
    pub(crate) summary: &'a str,
    pub(crate) group: &'static str,
    pub(crate) clients: BTreeSet<&'a str>,
    pub(crate) mounts: Vec<&'a str>,
    pub(crate) control: Option<&'a ControlRecord>,
    #[serde(skip)]
    pub(crate) records: Vec<&'a SkillRecord>,
}

pub(crate) fn group_skills(snapshot: &InventorySnapshot) -> Vec<SkillGroup<'_>> {
    let mut groups: BTreeMap<&str, SkillGroup<'_>> = BTreeMap::new();
    for skill in &snapshot.skills {
        let entry = groups
            .entry(skill.canonical_path.as_str())
            .or_insert_with(|| SkillGroup {
                name: &skill.name,
                summary: &skill.summary,
                group: group_of(skill.control.as_ref()),
                clients: BTreeSet::new(),
                mounts: Vec::new(),
                control: skill.control.as_ref(),
                records: Vec::new(),
            });
        if snapshot.scan.hidden_clients.contains(&skill.primary_client) {
            // A hidden agent's folder that visible agents still read: name
            // those readers instead of the hidden owner.
            entry.clients.extend(
                skill
                    .compatible_clients
                    .iter()
                    .filter(|c| snapshot.scan.detected_clients.contains(c))
                    .map(String::as_str),
            );
        } else {
            entry.clients.insert(skill.primary_client.as_str());
        }
        entry.mounts.push(skill.path.as_str());
        entry.records.push(skill);
        // Prefer the most specific owner evidence: a mount that is active
        // and directly owned beats a neutral or stale one.
        let candidate = group_of(skill.control.as_ref());
        if rank(candidate) < rank(entry.group) {
            entry.group = candidate;
            entry.control = skill.control.as_ref();
        }
    }
    let mut out: Vec<_> = groups.into_values().collect();
    out.sort_by(|a, b| {
        rank(a.group)
            .cmp(&rank(b.group))
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    out
}

fn rank(group: &str) -> usize {
    GROUPS
        .iter()
        .position(|(id, _)| *id == group)
        .unwrap_or(GROUPS.len())
}

pub(crate) fn run_ls(args: LsArgs) -> Result<(), String> {
    crate::validate::or_exit(crate::validate::check_choice(
        "--owner",
        &args.owner,
        &crate::validate::OWNERS,
    ));
    // Validation ignores case, so matching must too.
    let for_client = args.for_client.as_deref().map(str::to_ascii_lowercase);
    let explicit: Vec<&str> = for_client.as_deref().into_iter().collect();
    let snapshot = load(
        args.input.as_deref(),
        &args.common,
        &args.controls,
        args.progress,
        &explicit,
        !args.json,
    )?;
    let style = Style::detect();
    if let Some(client) = for_client.as_deref() {
        ls_effective(&snapshot, &args, &style, client)?;
        if !args.json {
            hidden_footer(&snapshot, &style);
        }
        partial_hint(&snapshot);
        return Ok(());
    }
    let owners: Vec<String> = args.owner.iter().map(|o| o.to_ascii_lowercase()).collect();
    let wanted: BTreeSet<&str> = owners.iter().map(String::as_str).collect();
    let keep = |group: &str| {
        (args.all || group != "inactive")
            && (wanted.is_empty()
                || wanted.contains(group)
                || (group == "plugin" && wanted.contains("plugins")))
    };
    match args.kind {
        LsKind::Skills => ls_skills(&snapshot, &args, &style, &keep),
        LsKind::Mcps => ls_mcps(&snapshot, &args, &style, &keep),
        LsKind::Plugins => ls_plugins(&snapshot, &args, &style, &keep),
    }?;
    if !args.json {
        hidden_footer(&snapshot, &style);
    }
    partial_hint(&snapshot);
    Ok(())
}

/// `ls` still lists what it found when the scan was partial, so it exits 0;
/// stderr says that the list may be incomplete and where to look.
fn partial_hint(snapshot: &InventorySnapshot) {
    if snapshot.scan.status == "partial" {
        let count = snapshot.diagnostics.len();
        eprintln!(
            "partial scan: {}, run `loadglass doctor`",
            plural(count, "problem")
        );
    }
}

/// One line saying which installed agents are hidden (ADR-021) and how to
/// bring them back, so a short list is never a mystery.
fn hidden_footer(snapshot: &InventorySnapshot, style: &Style) {
    if let Some(line) = hidden_note(snapshot) {
        out!();
        out!("{}", style.dim(&line));
    }
}

pub(crate) fn hidden_note(snapshot: &InventorySnapshot) -> Option<String> {
    let hidden = &snapshot.scan.hidden_clients;
    if hidden.is_empty() {
        return None;
    }
    Some(format!(
        "{} hidden: {} · loadglass agents unhide --all",
        plural(hidden.len(), "agent"),
        hidden.join(", ")
    ))
}

fn ls_effective(
    snapshot: &InventorySnapshot,
    args: &LsArgs,
    style: &Style,
    client: &str,
) -> Result<(), String> {
    let workspaces = snapshot
        .skills
        .iter()
        .filter_map(|s| s.workspace_name.as_deref())
        .chain(
            snapshot
                .mcps
                .iter()
                .filter_map(|m| m.workspace_name.as_deref()),
        )
        .collect::<BTreeSet<_>>();
    if workspaces.len() > 1 {
        return Err(format!(
            "--for resolves one workspace at a time; found {}. Pass a single --workspace.",
            workspaces.len()
        ));
    }
    let home = scan_home(&args.common, snapshot);
    let wanted = match args.kind {
        LsKind::Skills => "skill",
        LsKind::Mcps => "mcp",
        LsKind::Plugins => {
            return Err("--for lists skills or mcps; plugins are not resolved per name".into());
        }
    };
    let rows: Vec<_> = effective::resolve(
        &snapshot.skills,
        &snapshot.mcps,
        client,
        &home,
        &snapshot.scan.workspaces,
    )
    .into_iter()
    .filter(|row| row.kind == wanted && (args.all || row.status != "inactive"))
    .collect();
    if args.json {
        return print_json(&rows);
    }
    let known =
        snapshot.skills.iter().any(|s| {
            s.primary_client == client || s.compatible_clients.iter().any(|c| c == client)
        }) || snapshot.mcps.iter().any(|m| m.client == client);
    if !known {
        out!(
            "No {} found for client `{client}`. Run `loadglass sources` to see which clients were detected.",
            if wanted == "skill" {
                "skills"
            } else {
                "MCP servers"
            }
        );
        return Ok(());
    }
    let scope_note = match workspaces.iter().next() {
        Some(workspace) => format!("in workspace {workspace}"),
        None => "globally (add --workspace PATH for a project)".into(),
    };
    out!(
        "{}",
        style.dim(&format!("What {client} loads {scope_note}"))
    );
    out!();
    let name_width = rows
        .iter()
        .map(|r| r.name.chars().count())
        .max()
        .unwrap_or(10)
        .clamp(10, 32);
    for (status, title) in [
        ("effective", "Loaded"),
        ("disabled", "Disabled"),
        ("shadowed", "Shadowed by another copy"),
        ("inactive", "Not loaded"),
    ] {
        let members: Vec<_> = rows.iter().filter(|r| r.status == status).collect();
        if members.is_empty() {
            continue;
        }
        header(style, title, members.len());
        for row in members {
            let mark = match status {
                "effective" => style.accent("●"),
                "disabled" => style.warn("○"),
                _ => style.dim("◌"),
            };
            let reason =
                row.reason
                    .strip_prefix("effective · ")
                    .unwrap_or(if row.reason == "effective" {
                        ""
                    } else {
                        row.reason.as_str()
                    });
            if reason.is_empty() {
                out!("  {} {}", mark, style.bold(&row.name));
                continue;
            }
            out!(
                "  {} {} {}",
                mark,
                pad(
                    &style.bold(&row.name),
                    name_width + style_overhead(style, "1")
                ),
                style.dim(&truncate(
                    reason,
                    width().saturating_sub(name_width + 6).max(20)
                ))
            );
        }
        out!();
    }
    if wanted == "skill" {
        out!("{}", always_on_total(&rows, client));
    }
    Ok(())
}

/// Sum of the estimated always-on context of the skills a client loads.
fn always_on_total(rows: &[effective::EffectiveRow], client: &str) -> String {
    let loaded: Vec<_> = rows.iter().filter(|r| r.status == "effective").collect();
    let tokens: u64 = loaded.iter().filter_map(|r| r.always_on_tokens).sum();
    format!(
        "Always-on context for {client}: ~{tokens} tokens across {} (estimate)",
        plural(loaded.len(), "skill")
    )
}

/// The home the scan used, for `~` shortening: `--home`, else the one the
/// snapshot recorded (matters for `--input`), else `$HOME`.
pub(crate) fn scan_home(common: &crate::args::CommonArgs, snapshot: &InventorySnapshot) -> String {
    common
        .home
        .as_ref()
        .map(|home| home.display().to_string())
        .or_else(|| snapshot.scan.home.clone())
        .or_else(|| std::env::var("HOME").ok())
        .unwrap_or_default()
}

/// Paths a person can read: `~/rest` under the home, `<project>/rest` under
/// a scanned workspace outside it, anything else unchanged. Only whole path
/// components match, so `/h/user2` is not under `/h/user`.
pub(crate) fn short_path(path: &str, home: &str, workspaces: &[String]) -> String {
    fn under<'a>(path: &'a str, root: &str) -> Option<&'a str> {
        let root = root.trim_end_matches('/');
        if root.is_empty() {
            return None;
        }
        match path.strip_prefix(root)? {
            "" => Some(""),
            rest if rest.starts_with('/') => Some(rest),
            _ => None,
        }
    }
    if let Some(rest) = under(path, home) {
        return format!("~{rest}");
    }
    for workspace in workspaces {
        if let Some(rest) = under(path, workspace) {
            let name = std::path::Path::new(workspace.trim_end_matches('/'))
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default();
            return format!("{name}{rest}");
        }
    }
    path.to_owned()
}

fn header(style: &Style, title: &str, count: usize) {
    out!("{} {}", style.bold(title), style.dim(&format!("({count})")));
}

fn ls_skills(
    snapshot: &InventorySnapshot,
    args: &LsArgs,
    style: &Style,
    keep: &dyn Fn(&str) -> bool,
) -> Result<(), String> {
    let groups: Vec<_> = group_skills(snapshot)
        .into_iter()
        .filter(|group| keep(group.group))
        .collect();
    if args.json {
        return print_json(&groups);
    }
    if groups.is_empty() {
        out!("No skills match. Try `ls --all` to include inactive records.");
        return Ok(());
    }
    let total = width();
    let name_width = groups
        .iter()
        .map(|g| g.name.chars().count())
        .max()
        .unwrap_or(10)
        .clamp(10, 32);
    let client_width = groups
        .iter()
        .map(|g| client_label(&g.clients).chars().count())
        .max()
        .unwrap_or(6)
        .clamp(6, 28);
    for (id, title) in GROUPS {
        let members: Vec<_> = groups.iter().filter(|g| g.group == id).collect();
        if members.is_empty() {
            continue;
        }
        header(style, title, members.len());
        if id == "plugin" && !args.expand {
            let mut by_plugin: BTreeMap<(String, String), (usize, usize)> = BTreeMap::new();
            for group in &members {
                let plugin = group
                    .control
                    .and_then(|c| c.installer.clone())
                    .unwrap_or_else(|| "plugin".into());
                let client = client_label(&group.clients);
                let entry = by_plugin.entry((plugin, client)).or_default();
                entry.0 += 1;
                if group.control.is_some_and(|c| c.state == "disabled") {
                    entry.1 += 1;
                }
            }
            for ((plugin, client), (count, disabled)) in by_plugin {
                let note = if disabled == count {
                    style.warn(" plugin disabled")
                } else {
                    String::new()
                };
                out!(
                    "  {} {} {} {}{}",
                    style.accent("▸"),
                    pad(&plugin, name_width),
                    pad(&style.dim(&client), client_width),
                    style.dim(&plural(count, "skill")),
                    note
                );
            }
            out!("  {}", style.dim("Use --expand to list plugin skills."));
            out!();
            continue;
        }
        for group in members {
            let clients = client_label(&group.clients);
            let disabled = group.control.is_some_and(|c| c.state == "disabled");
            let mut extra = String::new();
            if disabled {
                extra.push_str(" disabled");
            }
            if group.mounts.len() > 1 {
                extra.push_str(&format!(" ×{}", group.mounts.len()));
            }
            if let Some(copies) = group.records[0].group.as_ref() {
                if copies.copy_count > 1 {
                    extra.push_str(&format!(" {} copies", copies.copy_count));
                    if copies.drift != "none" {
                        extra.push_str(" (differ)");
                    }
                }
            }
            let used = 4 + name_width + client_width + extra.chars().count() + 2;
            let summary = truncate(group.summary, total.saturating_sub(used).max(10));
            out!(
                "  {} {} {}{} {}",
                state_mark(style, group.control),
                pad(
                    &style.bold(group.name),
                    name_width + style_overhead(style, "1")
                ),
                pad(&clients, client_width),
                style.warn(&extra),
                style.dim(&summary)
            );
        }
        out!();
    }
    out!(
        "{}",
        style.dim("● active  ○ disabled  ◌ inactive  ×N reachable through N paths  N copies = separate files with this name")
    );
    Ok(())
}

fn style_overhead(style: &Style, code: &str) -> usize {
    if style.color {
        format!("\x1b[{code}m\x1b[0m").len()
    } else {
        0
    }
}

fn client_label(clients: &BTreeSet<&str>) -> String {
    clients.iter().copied().collect::<Vec<_>>().join(",")
}

fn ls_mcps(
    snapshot: &InventorySnapshot,
    args: &LsArgs,
    style: &Style,
    keep: &dyn Fn(&str) -> bool,
) -> Result<(), String> {
    let records: Vec<&McpRecord> = snapshot
        .mcps
        .iter()
        .filter(|mcp| keep(group_of(mcp.control.as_ref())))
        .collect();
    if args.json {
        return print_json(&records);
    }
    if records.is_empty() {
        out!("No MCP servers match. Try `ls mcps --all`.");
        return Ok(());
    }
    for (id, title) in GROUPS {
        let members: Vec<_> = records
            .iter()
            .filter(|mcp| group_of(mcp.control.as_ref()) == id)
            .collect();
        if members.is_empty() {
            continue;
        }
        header(style, title, members.len());
        for mcp in members {
            let state = mcp.control.as_ref().map(|c| c.state.as_str()).unwrap_or("");
            let via = mcp
                .control
                .as_ref()
                .and_then(|c| c.installer.as_deref())
                .map(|name| format!(" via {name}"))
                .unwrap_or_default();
            out!(
                "  {} {} {} {} {}{}",
                state_mark(style, mcp.control.as_ref()),
                pad(&mcp.name, 24),
                pad(&mcp.client, 9),
                pad(&mcp.transport, 6),
                style.dim(&truncate(&mcp.endpoint, 48)),
                style.dim(&via),
            );
            if state == "disabled" {
                out!("    {}", style.warn("disabled"));
            }
            if mcp.has_secret_risk {
                out!(
                    "    {}",
                    style.warn("literal secret in config; run `doctor` for details")
                );
            }
        }
        out!();
    }
    Ok(())
}

fn ls_plugins(
    snapshot: &InventorySnapshot,
    args: &LsArgs,
    style: &Style,
    keep: &dyn Fn(&str) -> bool,
) -> Result<(), String> {
    let records: Vec<&PluginRecord> = snapshot
        .plugins
        .iter()
        .filter(|plugin| plugin.is_installed || args.all)
        .filter(|plugin| {
            let group = plugin_group(plugin);
            keep(group)
        })
        .collect();
    if args.json {
        return print_json(&records);
    }
    if records.is_empty() {
        out!("No plugins match. Try `ls plugins --all`.");
        return Ok(());
    }
    let children = plugin_child_counts(snapshot);
    for id in ["mine", "harness", "inactive"] {
        let title = group_title(id);
        let members: Vec<_> = records
            .iter()
            .filter(|plugin| plugin_group(plugin) == id)
            .collect();
        if members.is_empty() {
            continue;
        }
        header(style, title, members.len());
        for plugin in members {
            let (skills, mcps) = children.get(plugin.id.as_str()).copied().unwrap_or((0, 0));
            let state = plugin
                .control
                .as_ref()
                .map(|c| c.state.as_str())
                .unwrap_or("installed");
            out!(
                "  {} {} {} {} {}",
                state_mark(style, plugin.control.as_ref()),
                pad(&plugin.name, 26),
                pad(&plugin.client, 9),
                pad(
                    &style.dim(plugin.marketplace_name.as_deref().unwrap_or("-")),
                    24 + style_overhead(style, "2")
                ),
                style.dim(&format!(
                    "{} · {state}",
                    plugin_contents(skills, mcps, &plugin.capabilities)
                )),
            );
        }
        out!();
    }
    Ok(())
}

/// What a plugin brings, for one line: scanned skills and MCP servers by
/// count, then the other parts its folders or manifest declare
/// ("LSP servers", "commands", ...), which the scanner does not itemize.
pub(crate) fn plugin_contents(skills: usize, mcps: usize, capabilities: &[String]) -> String {
    let mut parts = Vec::new();
    if skills > 0 {
        parts.push(plural(skills, "skill"));
    }
    if mcps > 0 {
        parts.push(plural(mcps, "MCP server"));
    }
    for capability in capabilities {
        if matches!(capability.as_str(), "Skills" | "MCP servers") {
            continue;
        }
        let label = if capability.starts_with("LSP") {
            capability.clone()
        } else {
            capability.to_lowercase()
        };
        if !parts.contains(&label) {
            parts.push(label);
        }
    }
    if parts.is_empty() {
        "no skills or MCP servers found".into()
    } else {
        parts.join(", ")
    }
}

fn plugin_group(plugin: &PluginRecord) -> &'static str {
    match group_of(plugin.control.as_ref()) {
        "harness" => "harness",
        "inactive" => "inactive",
        _ => "mine",
    }
}

fn plugin_child_counts(snapshot: &InventorySnapshot) -> BTreeMap<&str, (usize, usize)> {
    let mut counts: BTreeMap<&str, (usize, usize)> = BTreeMap::new();
    for skill in &snapshot.skills {
        if let Some(id) = skill.control.as_ref().and_then(|c| c.plugin_id.as_deref()) {
            counts.entry(id).or_default().0 += 1;
        }
    }
    for mcp in &snapshot.mcps {
        if let Some(id) = mcp.control.as_ref().and_then(|c| c.plugin_id.as_deref()) {
            counts.entry(id).or_default().1 += 1;
        }
    }
    counts
}

pub(crate) fn plural(count: usize, noun: &str) -> String {
    if count == 1 {
        format!("1 {noun}")
    } else {
        format!("{count} {noun}s")
    }
}

fn print_json<T: Serialize>(value: &T) -> Result<(), String> {
    let text = serde_json::to_string_pretty(value).map_err(|e| e.to_string())?;
    out!("{text}");
    Ok(())
}

pub(crate) fn run_show(args: ShowArgs) -> Result<(), String> {
    let snapshot = load(
        args.input.as_deref(),
        &args.common,
        &args.controls,
        args.progress,
        &[],
        !args.json,
    )?;
    let style = Style::detect();
    let home = scan_home(&args.common, &snapshot);
    let tilde = |path: &str| short_path(path, &home, &snapshot.scan.workspaces);
    let needle = args.name.to_lowercase();
    let exact = |name: &str, id: &str| name.to_lowercase() == needle || id == args.name;
    let fuzzy = |name: &str| name.to_lowercase().contains(&needle);

    let skills = group_skills(&snapshot);
    let mut skill_hits: Vec<_> = skills
        .iter()
        .filter(|g| g.records.iter().any(|r| exact(&r.name, &r.id)))
        .collect();
    let mut mcp_hits: Vec<_> = snapshot
        .mcps
        .iter()
        .filter(|m| exact(&m.name, &m.id))
        .collect();
    let mut plugin_hits: Vec<_> = snapshot
        .plugins
        .iter()
        .filter(|p| exact(&p.name, &p.id))
        .collect();
    if skill_hits.is_empty() && mcp_hits.is_empty() && plugin_hits.is_empty() {
        skill_hits = skills.iter().filter(|g| fuzzy(g.name)).collect();
        mcp_hits = snapshot.mcps.iter().filter(|m| fuzzy(&m.name)).collect();
        plugin_hits = snapshot.plugins.iter().filter(|p| fuzzy(&p.name)).collect();
    }
    if !args.all {
        skill_hits.retain(|g| g.group != "inactive");
        plugin_hits.retain(|p| group_of(p.control.as_ref()) != "inactive");
        mcp_hits.retain(|m| group_of(m.control.as_ref()) != "inactive");
    }
    if args.json {
        #[derive(Serialize)]
        struct Shown<'a> {
            skills: Vec<&'a SkillRecord>,
            mcps: Vec<&'a McpRecord>,
            plugins: Vec<&'a PluginRecord>,
        }
        #[derive(Serialize)]
        struct NotFound<'a> {
            code: &'static str,
            message: String,
            query: &'a str,
        }
        #[derive(Serialize)]
        struct ShownError<'a> {
            error: NotFound<'a>,
            #[serde(flatten)]
            shown: Shown<'a>,
        }
        let nothing = skill_hits.is_empty() && mcp_hits.is_empty() && plugin_hits.is_empty();
        let shown = Shown {
            skills: skill_hits
                .iter()
                .flat_map(|g| g.records.iter().copied())
                .collect(),
            mcps: mcp_hits,
            plugins: plugin_hits,
        };
        if !nothing {
            return print_json(&shown);
        }
        // Same outcome as the text view: an error object on stdout (the
        // empty arrays keep the shape stable) and a non-zero exit.
        let message = not_found_message(&args.name);
        print_json(&ShownError {
            error: NotFound {
                code: "not-found",
                message: message.clone(),
                query: &args.name,
            },
            shown,
        })?;
        return Err(message);
    }
    if skill_hits.is_empty() && mcp_hits.is_empty() && plugin_hits.is_empty() {
        return Err(not_found_message(&args.name));
    }
    for group in skill_hits {
        out!("{} {}", style.bold(group.name), style.dim("skill"));
        out!("  {}", truncate(group.summary, width().saturating_sub(2)));
        print_control(&style, group.control, &tilde, true);
        let first = group.records[0];
        field(&style, "Clients", &client_label(&group.clients));
        if let Some(cost) = &first.context_cost {
            field(
                &style,
                "Context",
                &format!(
                    "~{} tokens always loaded, ~{} when used (estimate)",
                    cost.always_on_tokens, cost.full_tokens
                ),
            );
        }
        if let Some(version) = &first.version {
            field(&style, "Version", version);
        }
        if let Some(lock) = &first.lockfile_provenance {
            let source = lock
                .source_url
                .as_deref()
                .or(lock.source.as_deref())
                .unwrap_or("-");
            field(&style, "Source", source);
            if let Some(reference) = &lock.reference {
                field(&style, "Ref", reference);
            }
            if let Some(commit) = &lock.commit {
                field(
                    &style,
                    "Commit",
                    &commit.chars().take(12).collect::<String>(),
                );
            }
            let lock_label = match lock.lock_scope.as_deref() {
                Some("global") => "skills CLI global lock",
                _ => "skills-lock.json",
            };
            let hash_note = match lock.hash_status.as_deref() {
                Some("match") => " · files match the lock",
                Some("modified") => " · files were edited since install",
                _ => "",
            };
            field(&style, "Lock", &format!("{lock_label}{hash_note}"));
            // The date only: the lock records UTC times to the millisecond.
            let day = |at: &str| at.get(..10).unwrap_or(at).to_owned();
            match (&lock.installed_at, &lock.updated_at) {
                (Some(installed), Some(updated)) if day(installed) != day(updated) => field(
                    &style,
                    "Updated",
                    &format!("{} (installed {})", day(updated), day(installed)),
                ),
                (_, Some(updated)) => field(&style, "Updated", &day(updated)),
                (Some(installed), None) => field(&style, "Installed", &day(installed)),
                (None, None) => {}
            }
        }
        field(&style, "File", &tilde(&first.canonical_path));
        let manage = (group.group != "inactive")
            .then(|| crate::manage::suggestion(group.name, &group.records))
            .flatten();
        if let Some(command) = manage {
            field(&style, "Manage", &command);
        }
        if group.mounts.len() > 1 || first.canonical_path != first.path {
            out!("  {}", style.dim("Reachable through:"));
            for mount in &group.mounts {
                out!("    {}", tilde(mount));
            }
        }
        if let Some(copies) = first.group.as_ref().filter(|g| g.copy_count > 1) {
            let others: BTreeSet<&str> = snapshot
                .skills
                .iter()
                .filter(|s| {
                    s.group.as_ref().is_some_and(|g| g.id == copies.id)
                        && s.canonical_path != first.canonical_path
                        && s.control.as_ref().is_none_or(|c| c.state != "inactive")
                })
                .map(|s| s.canonical_path.as_str())
                .collect();
            let verdict = match copies.drift.as_str() {
                "version" => "declared versions differ",
                "content" => "contents differ",
                _ => "identical",
            };
            out!("  {}", style.dim(&format!("Other copies ({verdict}):")));
            for other in others {
                out!("    {}", tilde(other));
            }
        }
        out!();
    }
    for mcp in mcp_hits {
        out!("{} {}", style.bold(&mcp.name), style.dim("MCP server"));
        print_control(&style, mcp.control.as_ref(), &tilde, false);
        field(&style, "Client", &mcp.client);
        field(&style, "Transport", &mcp.transport);
        field(&style, "Endpoint", &mcp.endpoint);
        if !mcp.environment_keys.is_empty() {
            field(&style, "Env keys", &mcp.environment_keys.join(", "));
        }
        field(&style, "Config", &tilde(&mcp.path));
        if mcp.has_secret_risk {
            out!(
                "  {}",
                style.warn("Literal secret detected in config (value redacted).")
            );
        }
        out!();
    }
    for plugin in plugin_hits {
        out!("{} {}", style.bold(&plugin.name), style.dim("plugin"));
        if let Some(summary) = &plugin.summary {
            out!("  {}", truncate(summary, width().saturating_sub(2)));
        }
        print_control(&style, plugin.control.as_ref(), &tilde, false);
        field(&style, "Client", &plugin.client);
        if let Some(version) = &plugin.version {
            field(&style, "Version", version);
        }
        if let Some(market) = &plugin.marketplace_name {
            field(&style, "Marketplace", market);
        }
        let owned = |control: Option<&ControlRecord>| {
            control.and_then(|c| c.plugin_id.as_deref()) == Some(plugin.id.as_str())
        };
        let mut skills: Vec<&str> = snapshot
            .skills
            .iter()
            .filter(|skill| owned(skill.control.as_ref()))
            .map(|skill| skill.name.as_str())
            .collect();
        let mut mcps: Vec<&str> = snapshot
            .mcps
            .iter()
            .filter(|mcp| owned(mcp.control.as_ref()))
            .map(|mcp| mcp.name.as_str())
            .collect();
        skills.sort_unstable();
        skills.dedup();
        mcps.sort_unstable();
        mcps.dedup();
        field(
            &style,
            "Contains",
            &plugin_contents(skills.len(), mcps.len(), &plugin.capabilities),
        );
        let room = width().saturating_sub(17).max(20);
        if !skills.is_empty() {
            field(&style, "  Skills", &truncate(&skills.join(", "), room));
        }
        if !mcps.is_empty() {
            field(&style, "  MCP", &truncate(&mcps.join(", "), room));
        }
        field(&style, "Path", &tilde(&plugin.path));
        if let Some(line) = crate::manage::plugin_suggestion(plugin) {
            field(&style, "Manage", &line);
        }
        out!();
    }
    Ok(())
}

fn not_found_message(name: &str) -> String {
    format!(
        "nothing named `{}` (add --all to include inactive records)",
        crate::util::clean_text(name)
    )
}

fn field(style: &Style, label: &str, value: &str) {
    out!("  {} {value}", style.dim(&pad(&format!("{label}:"), 13)));
}

/// `skill` says the record is a skill: a skill of yours that no link,
/// lock, or plugin explains was put there by hand. An MCP server or plugin
/// of yours is just yours, whatever added its config entry.
fn print_control(
    style: &Style,
    control: Option<&ControlRecord>,
    tilde: &dyn Fn(&str) -> String,
    skill: bool,
) {
    let Some(control) = control else {
        return;
    };
    let owner = match control.installed_by.as_str() {
        "user" => match control.linked_from.as_deref() {
            Some(from) => format!("you, linked from {from}"),
            None if skill => "you, by hand (no installer recorded)".to_owned(),
            None => "you".to_owned(),
        },
        "skills-cli" => "you, via the skills CLI".to_owned(),
        "sync" => format!(
            "your Claude account ({})",
            control.installer.as_deref().unwrap_or("claude.ai")
        ),
        "unknown" => "unknown: no lock entry, link, or plugin records who put it here".to_owned(),
        "plugin" => format!("the {} plugin", control.installer.as_deref().unwrap_or("?")),
        "harness" => format!(
            "{} (built in)",
            control.installer.as_deref().unwrap_or("the client")
        ),
        "distro" => format!(
            "{} (distro)",
            control.installer.as_deref().unwrap_or("the system")
        ),
        other => other.to_owned(),
    };
    field(style, "Installed by", &owner);
    let state = match control.state.as_str() {
        "disabled" => style.warn("disabled"),
        "inactive" => style.dim("inactive (not loaded)"),
        "installed" => "installed".to_owned(),
        _ => style.accent("active"),
    };
    field(style, "State", &state);
    let disable = match control.can_disable.as_str() {
        "yes" => "yes",
        "via-plugin" => "only by disabling its plugin",
        "per-client" => "per client",
        "in-client" => "only inside the agent itself (no command)",
        "no" => "no",
        _ => "unknown",
    };
    let remove = match control.can_remove.as_str() {
        "yes" => "yes",
        "via-plugin" => "only by uninstalling its plugin",
        "via-owner" => "comes back when its owner updates",
        "in-client" => "only inside the agent itself (no command)",
        _ => "no",
    };
    field(style, "Can disable", disable);
    field(style, "Can remove", remove);
    if let Some(how) = &control.how {
        field(style, "How", how);
    }
    if let Some(path) = &control.config_path {
        field(style, "Controlled in", &tilde(path));
    }
}

pub(crate) fn run_doctor(args: DoctorArgs) -> Result<(), String> {
    let snapshot = load(
        args.input.as_deref(),
        &args.common,
        &args.controls,
        args.progress,
        &[],
        !args.json,
    )?;
    let style = Style::detect();
    let home = scan_home(&args.common, &snapshot);
    let tilde = |path: &str| short_path(path, &home, &snapshot.scan.workspaces);
    let mut errors = 0;
    let mut warnings = 0;

    let mut findings: Vec<(String, String, Option<String>)> = Vec::new();
    for diagnostic in &snapshot.diagnostics {
        // Informational findings (a stale lock entry) are notes, not warnings.
        let severity = if inventory_core::is_informational_diagnostic(&diagnostic.code) {
            "info"
        } else {
            match diagnostic.severity.as_str() {
                "error" => {
                    errors += 1;
                    "error"
                }
                _ => {
                    warnings += 1;
                    "warning"
                }
            }
        };
        findings.push((
            severity.to_owned(),
            format!("{} — {}", diagnostic.message, tilde(&diagnostic.path)),
            diagnostic.recovery.clone(),
        ));
    }
    for mcp in snapshot
        .mcps
        .iter()
        .filter(|mcp| mcp.has_secret_risk && group_of(mcp.control.as_ref()) != "inactive")
    {
        warnings += 1;
        findings.push((
            "warning".into(),
            format!(
                "MCP `{}` ({}) has a literal secret in {}",
                mcp.name,
                mcp.client,
                tilde(&mcp.path)
            ),
            Some("Move the value to an environment variable or the client's secret store".into()),
        ));
    }
    // Same skill name, different content, visible to the same client: that
    // client may load a version you did not expect. `shared` roots are read
    // by every client, so they overlap with all of them.
    // Copies inside plugins are the plugin author's business; only flag
    // drift that involves at least one copy the user controls.
    let mut by_name: BTreeMap<String, Vec<(&str, &str, bool)>> = BTreeMap::new();
    for skill in &snapshot.skills {
        if group_of(skill.control.as_ref()) == "inactive" {
            continue;
        }
        if let Some(fingerprint) = skill.content_fingerprint.as_deref() {
            by_name.entry(skill.name.to_lowercase()).or_default().push((
                skill.primary_client.as_str(),
                fingerprint,
                skill
                    .control
                    .as_ref()
                    .is_some_and(|c| c.plugin_id.is_some()),
            ));
        }
    }
    let drift: Vec<_> = by_name
        .iter()
        .filter(|(_, copies)| {
            copies
                .iter()
                .enumerate()
                .any(|(i, (client_a, print_a, plugin_a))| {
                    copies[i + 1..].iter().any(|(client_b, print_b, plugin_b)| {
                        print_a != print_b
                            && !(*plugin_a && *plugin_b)
                            && (client_a == client_b
                                || *client_a == "shared"
                                || *client_b == "shared")
                    })
                })
        })
        .collect();
    for (name, copies) in &drift {
        warnings += 1;
        let versions: BTreeSet<_> = copies.iter().map(|(_, print, _)| *print).collect();
        findings.push((
            "warning".into(),
            format!(
                "Skill `{name}` exists in {} different versions for the same client",
                versions.len()
            ),
            Some(format!("Run `loadglass show {name}` to compare locations")),
        ));
    }
    // Lock-tracked skills whose files no longer match the portable hash in
    // `skills-lock.json`: a `skills update` would overwrite local edits.
    let mut edited: BTreeSet<&str> = BTreeSet::new();
    for skill in &snapshot.skills {
        if skill
            .lockfile_provenance
            .as_ref()
            .is_some_and(|lock| lock.hash_status.as_deref() == Some("modified"))
        {
            edited.insert(skill.name.as_str());
        }
    }
    for name in edited {
        findings.push((
            "info".into(),
            format!("Skill `{name}` was edited after the skills CLI installed it"),
            Some("Updating it with `npx skills update` would overwrite those edits".into()),
        ));
    }
    let stale: Vec<_> = snapshot
        .plugins
        .iter()
        .filter(|plugin| {
            group_of(plugin.control.as_ref()) == "inactive"
                && plugin
                    .control
                    .as_ref()
                    .is_some_and(|c| c.can_remove == "yes")
        })
        .collect();
    if !stale.is_empty() {
        let mut clients: BTreeMap<&str, usize> = BTreeMap::new();
        for plugin in &stale {
            *clients.entry(plugin.client.as_str()).or_default() += 1;
        }
        let detail = clients
            .iter()
            .map(|(client, count)| format!("{client} {count}"))
            .collect::<Vec<_>>()
            .join(", ");
        findings.push((
            "info".into(),
            format!(
                "{} {} not loaded by any client ({detail})",
                plural(stale.len(), "cached plugin version"),
                if stale.len() == 1 { "is" } else { "are" }
            ),
            Some(
                "Safe to ignore; clear the client's plugin cache to get the disk space back".into(),
            ),
        ));
    }
    // Folders a client left behind after an atomic install or update
    // (`<name>.staging-<uuid>`): they show up as duplicate catalogs, plugins,
    // or skills that nothing loads on purpose.
    let mut leftovers: BTreeMap<String, (String, BTreeSet<&str>)> = BTreeMap::new();
    let records = snapshot
        .marketplaces
        .iter()
        .map(|m| (m.path.as_str(), m.client.as_str()))
        .chain(
            snapshot
                .plugins
                .iter()
                .map(|p| (p.path.as_str(), p.client.as_str())),
        )
        .chain(
            snapshot
                .skills
                .iter()
                .map(|s| (s.path.as_str(), s.primary_client.as_str())),
        );
    for (path, client) in records {
        if let Some(root) = staging_root(path) {
            let entry = leftovers
                .entry(root.to_owned())
                .or_insert_with(|| (client.to_owned(), BTreeSet::new()));
            entry.1.insert(path);
        }
    }
    for (root, (client, paths)) in &leftovers {
        findings.push((
            "info".into(),
            format!(
                "{client} left a staging folder behind: {} ({})",
                tilde(root),
                plural(paths.len(), "record")
            ),
            Some(format!(
                "Nothing loads it on purpose; quit {client} and delete the folder to tidy up"
            )),
        ));
    }

    if args.json {
        #[derive(Serialize)]
        struct Finding<'a> {
            severity: &'a str,
            message: &'a str,
            recovery: Option<&'a str>,
        }
        let out: Vec<_> = findings
            .iter()
            .map(|(severity, message, recovery)| Finding {
                severity,
                message,
                recovery: recovery.as_deref(),
            })
            .collect();
        print_json(&out)?;
    } else if findings.is_empty() {
        out!("{} No problems found.", style.accent("✓"));
    } else {
        for (severity, message, recovery) in &findings {
            let mark = match severity.as_str() {
                "error" => style.error("✗"),
                "warning" => style.warn("!"),
                _ => style.dim("i"),
            };
            out!("{mark} {message}");
            if let Some(recovery) = recovery {
                out!("  {}", style.dim(recovery));
            }
        }
        out!();
        out!(
            "{}, {}, {}",
            plural(errors, "error"),
            plural(warnings, "warning"),
            plural(findings.len() - errors - warnings, "note")
        );
    }
    if !args.json {
        hidden_footer(&snapshot, &style);
    }
    if errors > 0 {
        std::process::exit(1);
    }
    Ok(())
}

/// The folder of a path that a client created as a temporary copy during an
/// atomic install or update: a segment like `name.staging-3a87a491-…` (also
/// `.tmp-`, `.bak-`, `.old-`) with a hex id of at least eight characters.
fn staging_root(path: &str) -> Option<&str> {
    let mut end = 0;
    for segment in path.split('/') {
        end += segment.len();
        if is_staging_segment(segment) {
            return Some(&path[..end]);
        }
        end += 1;
    }
    None
}

fn is_staging_segment(segment: &str) -> bool {
    ["staging", "tmp", "bak", "old"].iter().any(|marker| {
        [".", "-"].iter().any(|sep| {
            let needle = format!("{sep}{marker}");
            segment.match_indices(&needle).any(|(at, _)| {
                if at == 0 {
                    return false;
                }
                let rest = &segment[at + needle.len()..];
                let rest = rest.strip_prefix(['-', '.']).unwrap_or(rest);
                let hex = rest.chars().take_while(|c| c.is_ascii_hexdigit()).count();
                hex >= 8 && rest.chars().all(|c| c.is_ascii_hexdigit() || c == '-')
            })
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn staging_root_finds_leftover_install_folders() {
        let base = "/h/u/.codex/.tmp/bundled-marketplaces";
        let path = format!(
            "{base}/openai-bundled.staging-3a87a491-146d-45a5-8c1a-3ebf1012d77e/.agents/plugins/marketplace.json"
        );
        assert_eq!(
            staging_root(&path),
            Some(
                format!("{base}/openai-bundled.staging-3a87a491-146d-45a5-8c1a-3ebf1012d77e")
                    .as_str()
            )
        );
        assert_eq!(
            staging_root(&format!(
                "{base}/openai-bundled/.agents/plugins/marketplace.json"
            )),
            None
        );
        // A name that merely contains a marker word, or a short id, is not one.
        assert_eq!(staging_root("/h/u/.claude/skills/old-notes/SKILL.md"), None);
        assert_eq!(staging_root("/h/u/x/cache.tmp-12ab/f.json"), None);
        assert_eq!(staging_root("/h/u/x/.tmp-0123abcd/f.json"), None);
        assert!(staging_root("/h/u/x/pkg-bak.0123abcdef/f.json").is_some());
    }

    #[test]
    fn groups_follow_owner_and_state() {
        let control = |by: &str, state: &str| ControlRecord {
            installed_by: by.into(),
            group: None,
            linked_from: None,
            installer: None,
            state: state.into(),
            enabled: None,
            can_disable: "yes".into(),
            can_remove: "yes".into(),
            how: None,
            config_path: None,
            plugin_id: None,
            disabled_for: None,
            manage_actions: Vec::new(),
            toggle_for: None,
        };
        assert_eq!(group_of(Some(&control("user", "active"))), "mine");
        assert_eq!(group_of(Some(&control("skills-cli", "disabled"))), "mine");
        assert_eq!(group_of(Some(&control("sync", "active"))), "account");
        assert_eq!(group_of(Some(&control("unknown", "active"))), "unknown");
        let mut stale = control("user", "active");
        stale.group = Some("inactive".into());
        assert_eq!(group_of(Some(&stale)), "inactive", "control.group wins");
        assert_eq!(group_of(Some(&control("plugin", "active"))), "plugin");
        assert_eq!(group_of(Some(&control("plugin", "inactive"))), "inactive");
        assert_eq!(group_of(Some(&control("harness", "active"))), "harness");
        assert_eq!(group_of(Some(&control("distro", "active"))), "distro");
        assert_eq!(group_of(None), "unknown");
    }

    #[test]
    fn always_on_total_sums_only_effective_skills() {
        let row = |status: &'static str, tokens: Option<u64>| effective::EffectiveRow {
            kind: "skill",
            name: status.into(),
            status,
            reason: String::new(),
            scope: "global".into(),
            path: String::new(),
            id: status.into(),
            always_on_tokens: tokens,
        };
        let rows = [
            row("effective", Some(30)),
            row("effective", Some(12)),
            row("effective", None),
            row("shadowed", Some(500)),
            row("disabled", Some(400)),
        ];
        assert_eq!(
            always_on_total(&rows, "claude"),
            "Always-on context for claude: ~42 tokens across 3 skills (estimate)"
        );
        assert_eq!(
            always_on_total(&rows[..1], "codex"),
            "Always-on context for codex: ~30 tokens across 1 skill (estimate)"
        );
    }

    #[test]
    fn truncate_path_cuts_the_middle_and_keeps_both_ends() {
        let path = "~/.claude/skills/a-rather-long-skill-folder-name/SKILL.md";
        assert_eq!(truncate_path(path, 80), path);
        let cut = truncate_path(path, 30);
        assert_eq!(cut.chars().count(), 30);
        assert!(
            cut.starts_with("~/.claude") && cut.ends_with("/SKILL.md"),
            "{cut}"
        );
        assert!(cut.contains('…'));
        assert_eq!(truncate_path("/a/\u{1b}[31mb", 40), "/a/[31mb");
    }

    #[test]
    fn short_path_only_shortens_whole_components() {
        assert_eq!(
            short_path("/h/u/.claude.json", "/h/u", &[]),
            "~/.claude.json"
        );
        assert_eq!(short_path("/h/u", "/h/u/", &[]), "~");
        assert_eq!(short_path("/h/user2/x", "/h/u", &[]), "/h/user2/x");
        assert_eq!(short_path("/etc/x", "", &[]), "/etc/x");
        let ws = ["/w/acme-web".to_owned()];
        assert_eq!(
            short_path("/w/acme-web/.mcp.json", "/h/u", &ws),
            "acme-web/.mcp.json"
        );
        assert_eq!(short_path("/h/u/p/.mcp.json", "/h/u", &ws), "~/p/.mcp.json");
    }

    #[test]
    fn truncate_collapses_whitespace_and_adds_ellipsis() {
        assert_eq!(truncate("a  b\nc", 10), "a b c");
        assert_eq!(truncate("abcdefghij", 5), "abcd…");
    }
}

#[cfg(test)]
mod hidden_note_tests {
    use super::hidden_note;
    use inventory_core::InventorySnapshot;

    #[test]
    fn names_hidden_agents_and_the_undo() {
        let mut snapshot: InventorySnapshot = serde_json::from_str(
            r#"{"schemaVersion":3,"producer":{"name":"skills-mcp","version":"0","os":"linux","arch":"x86_64"},
              "scan":{"status":"complete","startedAt":"","completedAt":"","cwd":"/","workspaces":[],"limits":{"maxFileBytes":1,"maxEntriesPerSource":1,"maxDepth":1,"timeoutMs":1},"scannedSources":0},
              "sources":[],"skills":[],"mcps":[],"plugins":[],"marketplaces":[],"diagnostics":[]}"#,
        )
        .expect("snapshot");
        assert_eq!(hidden_note(&snapshot), None);
        snapshot.scan.hidden_clients = vec!["claude".into(), "cursor".into()];
        assert_eq!(
            hidden_note(&snapshot).as_deref(),
            Some("2 agents hidden: claude, cursor · loadglass agents unhide --all")
        );
    }
}
