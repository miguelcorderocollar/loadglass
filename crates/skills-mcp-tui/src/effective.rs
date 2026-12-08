//! Effective per-client view, mirroring `loadglass ls --for`
//! (`crates/skills-mcp-cli/src/human/effective.rs`). The CLI keeps its
//! resolver private to the binary, so the TUI carries this minimal copy; the
//! test below mirrors the CLI test case for case so the two stay in step.
//!
//! Resolution, per case-insensitive name:
//! 1. Candidates are records the client reads: its own sources, plus shared
//!    roots (`~/.agents`) it is compatible with. Stale caches never load.
//! 2. Workspace definitions beat global ones; the client's own folder beats a
//!    shared root; then higher source precedence; then path order.
//! 3. A disabled candidate does not load. The first enabled candidate is
//!    `effective`; the remaining ones are `shadowed` by it.

use crate::model::PathContext;
use inventory_core::{ControlRecord, McpRecord, SkillRecord};
use std::collections::BTreeMap;

/// What one client does with one record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Effective {
    /// `effective`, `disabled`, `shadowed`, or `inactive`.
    pub status: &'static str,
    /// Same wording as the CLI (`effective · workspace overrides global`, …).
    pub reason: String,
}

impl Effective {
    /// Inspector sentence: "Loaded · …", "Shadowed by …", "Disabled: …".
    pub fn sentence(&self) -> String {
        let reason = self
            .reason
            .strip_prefix("effective")
            .map_or_else(|| self.reason.clone(), |rest| format!("Loaded{rest}"));
        let mut chars = reason.chars();
        chars.next().map_or_else(String::new, |first| {
            first.to_uppercase().collect::<String>() + chars.as_str()
        })
    }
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
    canonical: &'a str,
    control: Option<&'a ControlRecord>,
}

/// A disable in another client's config does not stop `client`.
fn state<'a>(candidate: &Candidate<'a>, client: &str) -> &'a str {
    match candidate.control {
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

/// Resolves what `client` loads. Keyed by record id; mounts of a winning file
/// fold into the winner and have no entry.
pub fn resolve(
    skills: &[SkillRecord],
    mcps: &[McpRecord],
    client: &str,
    paths: &PathContext,
) -> BTreeMap<String, Effective> {
    let mut candidates = Vec::new();
    for skill in skills {
        let native = skill.primary_client == client;
        if native || skill.compatible_clients.iter().any(|c| c == client) {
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
        });
    }

    let mut by_name: BTreeMap<(&'static str, String), Vec<Candidate<'_>>> = BTreeMap::new();
    for candidate in candidates {
        by_name
            .entry((candidate.kind, candidate.name.to_lowercase()))
            .or_default()
            .push(candidate);
    }

    let mut result = BTreeMap::new();
    for (_, mut group) in by_name {
        group.sort_by(|a, b| {
            (a.scope != "workspace")
                .cmp(&(b.scope != "workspace"))
                .then_with(|| b.native.cmp(&a.native))
                .then_with(|| b.precedence.cmp(&a.precedence))
                .then_with(|| a.path.cmp(b.path))
        });
        let winner = group
            .iter()
            .find(|c| !matches!(state(c, client), "inactive" | "disabled"));
        let winner_id = winner.map(|c| c.id);
        let winner_file = winner.map(|c| c.canonical);
        let winner_place = winner.map(|c| (c.scope, c.path));
        for candidate in &group {
            let is_winner = winner_id == Some(candidate.id);
            if !is_winner && winner_file == Some(candidate.canonical) {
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
                        .map(|path| paths.short(path));
                    let reason = match (plugin, place) {
                        (Some(plugin), _) => format!("disabled: plugin {plugin} is turned off"),
                        (None, Some(place)) => format!("disabled in {place}"),
                        (None, None) => "disabled".to_owned(),
                    };
                    ("disabled", reason)
                }
                _ if is_winner => {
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
                    let elsewhere = candidate
                        .control
                        .filter(|control| control.state == "disabled")
                        .and_then(|control| Some((control.disabled_for.as_ref()?, control)));
                    if let Some((clients, control)) = elsewhere {
                        reason.push_str(&format!(" · disabled only for {}", clients.join(", ")));
                        if let Some(place) = control.config_path.as_deref() {
                            reason.push_str(&format!(" ({})", paths.short(place)));
                        }
                    }
                    ("effective", reason)
                }
                _ => {
                    let (scope, path) = winner_place.unwrap_or_default();
                    (
                        "shadowed",
                        format!("shadowed by the {scope} copy at {}", paths.short(path)),
                    )
                }
            };
            result.insert(candidate.id.to_owned(), Effective { status, reason });
        }
    }
    result
}

/// Best outcome across every location id of a (grouped) row.
pub fn for_ids<'a, 'b>(
    map: &'a BTreeMap<String, Effective>,
    ids: impl IntoIterator<Item = &'b str>,
) -> Option<&'a Effective> {
    let rank = |status: &str| match status {
        "effective" => 0,
        "shadowed" => 1,
        "disabled" => 2,
        _ => 3,
    };
    ids.into_iter()
        .filter_map(|id| map.get(id))
        .min_by_key(|effective| rank(effective.status))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    fn skill(
        id: &str,
        name: &str,
        client: &str,
        compatible: &[&str],
        scope: &str,
        path: &str,
        control: Value,
    ) -> Value {
        let mut value = json!({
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

    fn control(state: &str, installed_by: &str, extra: Value) -> Value {
        let mut value = json!({
            "installedBy": installed_by, "state": state, "canDisable": "yes", "canRemove": "yes"
        });
        if let Some(map) = extra.as_object() {
            for (k, v) in map {
                value[k] = v.clone();
            }
        }
        value
    }

    fn status<'a>(rows: &'a BTreeMap<String, Effective>, id: &str) -> (&'a str, &'a str) {
        let row = rows.get(id).unwrap_or_else(|| panic!("no row {id}"));
        (row.status, row.reason.as_str())
    }

    /// Same records and expectations as the CLI's
    /// `project_overrides_global_shared_root_and_disabled_plugin_child`.
    #[test]
    fn mirrors_cli_effective_resolution() {
        let null = Value::Null;
        let mut mount = skill(
            "s-lint-link",
            "lint",
            "shared",
            &["claude"],
            "global",
            "/h/.agents/skills/lint2/SKILL.md",
            null.clone(),
        );
        mount["canonicalPath"] = json!("/h/.claude/skills/lint/SKILL.md");
        let skills: Vec<SkillRecord> = serde_json::from_value(json!([
            skill("g-review", "review", "claude", &[], "global", "/h/.claude/skills/review/SKILL.md", null.clone()),
            skill("w-review", "Review", "claude", &[], "workspace", "/w/.claude/skills/review/SKILL.md", null.clone()),
            skill("s-lint", "lint", "shared", &["claude", "codex"], "global", "/h/.agents/skills/lint/SKILL.md", null.clone()),
            skill("c-lint", "lint", "claude", &[], "global", "/h/.claude/skills/lint/SKILL.md", null.clone()),
            mount,
            skill("s-only", "only-shared", "shared", &["claude"], "global", "/h/.agents/skills/only/SKILL.md", null.clone()),
            skill("p-fig", "figma", "claude", &[], "global", "/h/.claude/plugins/cache/m/figma/1/skills/figma/SKILL.md",
                control("disabled", "plugin", json!({"installer": "figma", "pluginId": "plugin-figma", "canDisable": "via-plugin"}))),
            skill("p-old", "old", "claude", &[], "global", "/h/.claude/plugins/cache/m/old/1/skills/old/SKILL.md",
                control("inactive", "plugin", json!({"installer": "old", "pluginId": "plugin-old"}))),
            skill("c-deny", "deny-me", "claude", &[], "global", "/h/.claude/skills/deny-me/SKILL.md",
                control("disabled", "user", json!({"configPath": "/h/.claude/settings.json"}))),
            skill("x-codex", "review", "codex", &[], "global", "/h/.codex/skills/review/SKILL.md", null),
        ]))
        .expect("skills decode");
        let rows = resolve(&skills, &[], "claude", &PathContext::new("/h", &[]));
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
        assert!(!rows.contains_key("x-codex"));
        assert!(
            !rows.contains_key("s-lint-link"),
            "mounts fold into the winner"
        );

        // Inspector wording.
        assert_eq!(
            rows["s-only"].sentence(),
            "Loaded · from the shared ~/.agents root"
        );
        assert_eq!(
            rows["g-review"].sentence(),
            "Shadowed by the workspace copy at /w/.claude/skills/review/SKILL.md"
        );
        assert_eq!(
            for_ids(&rows, ["g-review", "w-review"]).map(|e| e.status),
            Some("effective")
        );
    }

    /// Same records and expectations as the CLI's
    /// `disable_applies_only_to_clients_that_read_its_config`.
    #[test]
    fn disable_applies_only_to_clients_that_read_its_config() {
        let skills: Vec<SkillRecord> = serde_json::from_value(json!([
            skill(
                "c-pdf",
                "pdf",
                "codex",
                &["codex", "cursor"],
                "global",
                "/h/.codex/skills/pdf/SKILL.md",
                control(
                    "disabled",
                    "user",
                    json!({"configPath": "/h/.codex/config.toml", "disabledFor": ["codex"]})
                )
            ),
            skill(
                "w-pdf",
                "pdf",
                "claude",
                &["claude", "cursor"],
                "workspace",
                "/w/.claude/skills/pdf/SKILL.md",
                Value::Null
            ),
            skill(
                "c-web",
                "webapp-testing",
                "claude",
                &["claude", "cursor"],
                "global",
                "/h/.claude/skills/webapp-testing/SKILL.md",
                control(
                    "disabled",
                    "user",
                    json!({"configPath": "/h/.claude/settings.json", "disabledFor": ["claude"]})
                )
            ),
            // Written before `disabledFor`: the disable reaches every reader.
            skill(
                "l-old",
                "legacy",
                "claude",
                &["claude", "cursor"],
                "global",
                "/h/.claude/skills/legacy/SKILL.md",
                control(
                    "disabled",
                    "user",
                    json!({"configPath": "/h/.claude/settings.json"})
                )
            ),
        ]))
        .expect("skills decode");
        let paths = PathContext::new("/h", &[]);
        let cursor = resolve(&skills, &[], "cursor", &paths);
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

        let codex = resolve(&skills, &[], "codex", &paths);
        assert_eq!(
            status(&codex, "c-pdf"),
            ("disabled", "disabled in ~/.codex/config.toml")
        );
        let claude = resolve(&skills, &[], "claude", &paths);
        assert_eq!(
            status(&claude, "c-web"),
            ("disabled", "disabled in ~/.claude/settings.json")
        );
        assert_eq!(status(&claude, "w-pdf").0, "effective");
    }
}
