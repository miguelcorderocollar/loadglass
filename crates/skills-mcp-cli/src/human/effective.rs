//! Effective per-client view: what one client actually loads here, and why
//! every other candidate does not win.
//!
//! Resolution, per case-insensitive name:
//! 1. Candidates are records the client reads: its own sources, plus shared
//!    roots (`~/.agents`) it is compatible with. Stale caches never load.
//! 2. Workspace definitions beat global ones; the client's own folder beats a
//!    shared root; then higher source precedence; then path order.
//! 3. A disabled candidate does not load. The first enabled candidate is
//!    `effective`; the remaining ones are `shadowed` by it.
//!
//! Explanation strings are stable and contain no secrets; paths are
//! home-relative.

use serde::Serialize;
use std::collections::BTreeMap;

use inventory_core::{ControlRecord, McpRecord, SkillRecord};

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub(crate) struct EffectiveRow {
    pub(crate) kind: &'static str,
    pub(crate) name: String,
    /// `effective`, `disabled`, `shadowed`, or `inactive`.
    pub(crate) status: &'static str,
    pub(crate) reason: String,
    pub(crate) scope: String,
    pub(crate) path: String,
    pub(crate) id: String,
    /// Estimated always-on context of a skill; absent for MCP servers, whose
    /// tool lists are not known statically.
    #[serde(rename = "alwaysOnTokens", skip_serializing_if = "Option::is_none")]
    pub(crate) always_on_tokens: Option<u64>,
}

struct Candidate<'a> {
    kind: &'static str,
    id: &'a str,
    name: &'a str,
    scope: &'a str,
    native: bool,
    /// Client whose folders hold the record (`shared` for ~/.agents).
    primary: &'a str,
    precedence: i32,
    path: &'a str,
    /// Real file; mounts of the same file are one candidate, not rivals.
    canonical: &'a str,
    control: Option<&'a ControlRecord>,
    always_on_tokens: Option<u64>,
}

pub(crate) fn resolve(
    skills: &[SkillRecord],
    mcps: &[McpRecord],
    client: &str,
    home: &str,
    workspaces: &[String],
) -> Vec<EffectiveRow> {
    let mut candidates: Vec<Candidate<'_>> = Vec::new();
    for skill in skills {
        let native = skill.primary_client == client;
        let shared = skill.compatible_clients.iter().any(|c| c == client);
        if native || shared {
            candidates.push(Candidate {
                kind: "skill",
                id: &skill.id,
                name: &skill.name,
                scope: &skill.scope,
                native,
                primary: &skill.primary_client,
                precedence: skill.source_precedence,
                path: &skill.path,
                canonical: &skill.canonical_path,
                control: skill.control.as_ref(),
                always_on_tokens: skill.context_cost.as_ref().map(|c| c.always_on_tokens),
            });
        }
    }
    for mcp in mcps.iter().filter(|mcp| mcp.client == client) {
        candidates.push(Candidate {
            kind: "mcp",
            id: &mcp.id,
            name: &mcp.name,
            scope: &mcp.scope,
            native: true,
            primary: &mcp.client,
            precedence: mcp.source_precedence,
            path: &mcp.path,
            canonical: &mcp.id,
            control: mcp.control.as_ref(),
            always_on_tokens: None,
        });
    }

    let mut by_name: BTreeMap<(&'static str, String), Vec<Candidate<'_>>> = BTreeMap::new();
    for candidate in candidates {
        by_name
            .entry((candidate.kind, candidate.name.to_lowercase()))
            .or_default()
            .push(candidate);
    }

    let short = |path: &str| super::short_path(path, home, workspaces);
    let mut rows = Vec::new();
    for (_, mut group) in by_name {
        group.sort_by(|a, b| {
            (a.scope != "workspace")
                .cmp(&(b.scope != "workspace"))
                .then_with(|| b.native.cmp(&a.native))
                .then_with(|| b.precedence.cmp(&a.precedence))
                .then_with(|| a.path.cmp(b.path))
        });
        // A disable in another client's config does not stop this client.
        fn state<'a>(c: &Candidate<'a>, client: &str) -> &'a str {
            match c.control {
                None => "active",
                Some(control) if control.state == "disabled" => {
                    if control.disabled_for_client(client) {
                        "disabled"
                    } else {
                        "active"
                    }
                }
                Some(control) => control.state.as_str(),
            }
        }
        let winner = group
            .iter()
            .find(|c| !matches!(state(c, client), "inactive" | "disabled"))
            .map(|c| (c.id, c.scope, c.path));
        let winner_file = group
            .iter()
            .find(|c| winner.is_some_and(|(id, _, _)| id == c.id))
            .map(|c| c.canonical);
        for candidate in &group {
            let is_winner = winner.is_some_and(|(id, _, _)| id == candidate.id);
            if !is_winner && winner_file == Some(candidate.canonical) {
                // Another path to the file that is already loaded.
                continue;
            }
            let plugin = candidate
                .control
                .filter(|control| control.plugin_id.is_some())
                .and_then(|control| control.installer.as_deref());
            let (status, reason) = match state(candidate, client) {
                "inactive" => (
                    "inactive",
                    "not loaded: stale cache or plugin not installed".to_owned(),
                ),
                "disabled" => {
                    let place = candidate
                        .control
                        .and_then(|control| control.config_path.as_deref())
                        .map(short);
                    let reason = match (plugin, place) {
                        (Some(plugin), _) => format!("disabled: plugin {plugin} is turned off"),
                        (None, Some(place)) => format!("disabled in {place}"),
                        (None, None) => "disabled".to_owned(),
                    };
                    ("disabled", reason)
                }
                _ if winner.is_some_and(|(id, _, _)| id == candidate.id) => {
                    let mut reason = String::from("effective");
                    if candidate.scope == "workspace" && group.len() > 1 {
                        reason.push_str(" · workspace overrides global");
                    }
                    if !candidate.native {
                        if candidate.primary == "shared" {
                            reason.push_str(" · from the shared ~/.agents root");
                        } else {
                            reason
                                .push_str(&format!(" · read from {}'s folders", candidate.primary));
                        }
                    }
                    if let Some(plugin) = plugin {
                        reason.push_str(&format!(" · via plugin {plugin}"));
                    }
                    if let Some(note) = candidate
                        .control
                        .and_then(|c| disabled_elsewhere(c, &short))
                    {
                        reason.push_str(&note);
                    }
                    ("effective", reason)
                }
                _ => {
                    let (_, scope, path) = winner.expect("a shadowed record implies a winner");
                    (
                        "shadowed",
                        format!("shadowed by the {scope} copy at {}", short(path)),
                    )
                }
            };
            rows.push(EffectiveRow {
                kind: candidate.kind,
                name: candidate.name.to_owned(),
                status,
                reason,
                scope: candidate.scope.to_owned(),
                path: short(candidate.path),
                id: candidate.id.to_owned(),
                always_on_tokens: candidate.always_on_tokens,
            });
        }
    }
    rows
}

/// ` · disabled only for codex (~/.codex/config.toml)` when the record is
/// disabled in a config this client does not read.
fn disabled_elsewhere(control: &ControlRecord, short: &dyn Fn(&str) -> String) -> Option<String> {
    if control.state != "disabled" {
        return None;
    }
    let clients = control.disabled_for.as_ref()?.join(", ");
    Some(match control.config_path.as_deref() {
        Some(place) => format!(" · disabled only for {clients} ({})", short(place)),
        None => format!(" · disabled only for {clients}"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn skill(
        id: &str,
        name: &str,
        client: &str,
        compatible: &[&str],
        scope: &str,
        path: &str,
        control: serde_json::Value,
    ) -> serde_json::Value {
        let mut value = serde_json::json!({
            "id": id, "name": name, "summary": "", "primaryClient": client,
            "compatibleClients": compatible, "scope": scope, "status": "available",
            "path": path, "canonicalPath": path, "isSymlink": false, "origin": "user",
            "sourcePrecedence": 100, "fingerprint": id
        });
        if !control.is_null() {
            value["control"] = control;
        }
        value
    }

    fn control(state: &str, installed_by: &str, extra: serde_json::Value) -> serde_json::Value {
        let mut value = serde_json::json!({
            "installedBy": installed_by, "state": state, "canDisable": "yes", "canRemove": "yes"
        });
        if let Some(map) = extra.as_object() {
            for (k, v) in map {
                value[k] = v.clone();
            }
        }
        value
    }

    fn status<'a>(rows: &'a [EffectiveRow], id: &str) -> (&'a str, &'a str) {
        let row = rows
            .iter()
            .find(|r| r.id == id)
            .unwrap_or_else(|| panic!("no row {id}"));
        (row.status, row.reason.as_str())
    }

    #[test]
    fn project_overrides_global_shared_root_and_disabled_plugin_child() {
        let mut mount = skill(
            "s-lint-link",
            "lint",
            "shared",
            &["claude"],
            "global",
            "/h/.agents/skills/lint2/SKILL.md",
            serde_json::Value::Null,
        );
        mount["canonicalPath"] = serde_json::json!("/h/.claude/skills/lint/SKILL.md");
        let skills: Vec<SkillRecord> = serde_json::from_value(serde_json::json!([
                // Project overrides global for the same name.
                skill("g-review", "review", "claude", &[], "global", "/h/.claude/skills/review/SKILL.md", serde_json::Value::Null),
                skill("w-review", "Review", "claude", &[], "workspace", "/w/.claude/skills/review/SKILL.md", serde_json::Value::Null),
                // Shared ~/.agents root, read by claude; the native copy wins.
                skill("s-lint", "lint", "shared", &["claude", "codex"], "global", "/h/.agents/skills/lint/SKILL.md", serde_json::Value::Null),
                skill("c-lint", "lint", "claude", &[], "global", "/h/.claude/skills/lint/SKILL.md", serde_json::Value::Null),
                // A symlink of the winning file is the same skill, not a rival.
                mount,
                // Only reachable through the shared root.
                skill("s-only", "only-shared", "shared", &["claude"], "global", "/h/.agents/skills/only/SKILL.md", serde_json::Value::Null),
                // Disabled plugin child, and a stale cache copy.
                skill("p-fig", "figma", "claude", &[], "global", "/h/.claude/plugins/cache/m/figma/1/skills/figma/SKILL.md",
                    control("disabled", "plugin", serde_json::json!({"installer": "figma", "pluginId": "plugin-figma", "canDisable": "via-plugin"}))),
                skill("p-old", "old", "claude", &[], "global", "/h/.claude/plugins/cache/m/old/1/skills/old/SKILL.md",
                    control("inactive", "plugin", serde_json::json!({"installer": "old", "pluginId": "plugin-old"}))),
                // Disabled by name in settings: the next copy is not loaded either
                // when it is the same client's; here a shared copy takes over.
                skill("c-deny", "deny-me", "claude", &[], "global", "/h/.claude/skills/deny-me/SKILL.md",
                    control("disabled", "user", serde_json::json!({"configPath": "/h/.claude/settings.json"}))),
                // Another client's skill is not a candidate.
                skill("x-codex", "review", "codex", &[], "global", "/h/.codex/skills/review/SKILL.md", serde_json::Value::Null),
        ]))
        .unwrap();
        let rows = resolve(&skills, &[], "claude", "/h", &[]);
        assert!(
            rows.iter().all(|r| r.always_on_tokens.is_none()),
            "older snapshots carry no estimate"
        );
        assert_eq!(
            status(&rows, "w-review"),
            ("effective", "effective · workspace overrides global")
        );
        assert_eq!(
            status(&rows, "g-review"),
            (
                "shadowed",
                "shadowed by the workspace copy at /w/.claude/skills/review/SKILL.md"
            )
        );
        assert_eq!(status(&rows, "c-lint").0, "effective");
        assert_eq!(
            status(&rows, "s-lint"),
            (
                "shadowed",
                "shadowed by the global copy at ~/.claude/skills/lint/SKILL.md"
            )
        );
        assert_eq!(
            status(&rows, "s-only"),
            ("effective", "effective · from the shared ~/.agents root")
        );
        assert_eq!(
            status(&rows, "p-fig"),
            ("disabled", "disabled: plugin figma is turned off")
        );
        assert_eq!(status(&rows, "p-old").0, "inactive");
        assert_eq!(
            status(&rows, "c-deny"),
            ("disabled", "disabled in ~/.claude/settings.json")
        );
        assert!(rows.iter().all(|r| r.id != "x-codex"));
        assert!(
            rows.iter().all(|r| r.id != "s-lint-link"),
            "mounts fold into the winner"
        );
    }

    /// A disable counts only for the clients that read the config it lives
    /// in. The TUI test of the same name mirrors this case for case.
    #[test]
    fn disable_applies_only_to_clients_that_read_its_config() {
        let skills: Vec<SkillRecord> = serde_json::from_value(serde_json::json!([
            skill("c-pdf", "pdf", "codex", &["codex", "cursor"], "global", "/h/.codex/skills/pdf/SKILL.md",
                control("disabled", "user", serde_json::json!({"configPath": "/h/.codex/config.toml", "disabledFor": ["codex"]}))),
            skill("w-pdf", "pdf", "claude", &["claude", "cursor"], "workspace", "/w/.claude/skills/pdf/SKILL.md", serde_json::Value::Null),
            skill("c-web", "webapp-testing", "claude", &["claude", "cursor"], "global", "/h/.claude/skills/webapp-testing/SKILL.md",
                control("disabled", "user", serde_json::json!({"configPath": "/h/.claude/settings.json", "disabledFor": ["claude"]}))),
            // Written before `disabledFor`: the disable reaches every reader.
            skill("l-old", "legacy", "claude", &["claude", "cursor"], "global", "/h/.claude/skills/legacy/SKILL.md",
                control("disabled", "user", serde_json::json!({"configPath": "/h/.claude/settings.json"}))),
        ]))
        .unwrap();
        let cursor = resolve(&skills, &[], "cursor", "/h", &[]);
        assert_eq!(
            status(&cursor, "c-web"),
            (
                "effective",
                "effective · read from claude's folders · disabled only for claude (~/.claude/settings.json)"
            )
        );
        assert_eq!(
            status(&cursor, "w-pdf"),
            (
                "effective",
                "effective · workspace overrides global · read from claude's folders"
            )
        );
        assert_eq!(
            status(&cursor, "c-pdf"),
            (
                "shadowed",
                "shadowed by the workspace copy at /w/.claude/skills/pdf/SKILL.md"
            )
        );
        assert_eq!(
            status(&cursor, "l-old"),
            ("disabled", "disabled in ~/.claude/settings.json")
        );

        let codex = resolve(&skills, &[], "codex", "/h", &[]);
        assert_eq!(
            status(&codex, "c-pdf"),
            ("disabled", "disabled in ~/.codex/config.toml")
        );
        let claude = resolve(&skills, &[], "claude", "/h", &[]);
        assert_eq!(
            status(&claude, "c-web"),
            ("disabled", "disabled in ~/.claude/settings.json")
        );
        assert_eq!(status(&claude, "w-pdf").0, "effective");
    }
}
