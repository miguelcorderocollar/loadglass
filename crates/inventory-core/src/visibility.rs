//! Hiding agents the user does not care about (ADR-021).
//!
//! Hiding is a presentation preference applied to a finished snapshot: the
//! scan itself is unchanged, so `--show-hidden` and explicit `--client`/`--for`
//! requests can always see the complete inventory.

use crate::model::InventorySnapshot;
use std::collections::BTreeSet;

/// Every agent (client) id the inventory can report, sorted, with its display
/// name. `shared` is a location, not an agent, and is not listed. Grok Bot has
/// no source of its own (it reads `~/.cursor`) but is detected by its data
/// folder, so it can be hidden too.
pub const AGENTS: &[(&str, &str)] = &[
    ("amp", "Amp"),
    ("antigravity", "Antigravity"),
    ("claude", "Claude Code"),
    ("claude-desktop", "Claude Desktop"),
    ("cline-cli", "Cline"),
    ("codex", "Codex"),
    ("copilot", "GitHub Copilot"),
    ("cowork", "Cowork"),
    ("crush", "Crush"),
    ("cursor", "Cursor"),
    ("factory-droid", "Factory Droid"),
    ("gemini-cli", "Gemini CLI"),
    ("grok-bot", "Grok Bot"),
    ("grok-build", "Grok Build CLI"),
    ("junie", "Junie"),
    ("kilo-code", "Kilo Code"),
    ("kiro-cli", "Kiro CLI"),
    ("opencode", "OpenCode"),
    ("pi", "Pi"),
    ("qwen-code", "Qwen Code"),
    ("roo-code", "Roo Code"),
    ("vscode", "VS Code"),
    ("windsurf", "Windsurf"),
    ("zed", "Zed"),
];

/// Display name of an agent id, or the id itself when unknown.
pub fn agent_label(id: &str) -> &str {
    AGENTS
        .iter()
        .find(|(agent, _)| *agent == id)
        .map_or(id, |(_, label)| label)
}

/// Whether `id` names an agent that can be hidden.
pub fn is_known_agent(id: &str) -> bool {
    AGENTS.iter().any(|(agent, _)| *agent == id)
}

/// Remove `hidden` agents from a snapshot.
///
/// - A record is hidden when it involves a hidden agent (it is owned by one,
///   or one reads it) and no visible installed agent reads it. A record whose
///   owning location belongs to a visible agent always stays, so hiding Cursor
///   never removes a Codex skill. Shared `~/.agents` skills stay until every
///   installed agent that reads them is hidden.
/// - Records that stay lose the hidden agents from their client lists, so no
///   surface draws a hidden agent's logo or counts it.
/// - Sources and diagnostics of a hidden agent are removed.
/// - `scan.detectedClients` and `scan.clientSkillDirs` drop hidden agents;
///   `scan.hiddenClients` lists the detected agents that were hidden.
///
/// When a snapshot has no `detectedClients` (older snapshots), every
/// non-hidden agent counts as installed. Applying the same set twice is a
/// no-op.
pub fn hide_clients(snapshot: &mut InventorySnapshot, hidden: &BTreeSet<String>) {
    if hidden.is_empty() {
        return;
    }
    let is_hidden = |client: &str| hidden.contains(client);
    let detected: BTreeSet<String> = snapshot
        .scan
        .detected_clients
        .iter()
        .chain(snapshot.scan.hidden_clients.iter())
        .cloned()
        .collect();
    let visible_reader = |client: &str| {
        client != "shared"
            && !is_hidden(client)
            && (detected.is_empty() || detected.contains(client))
    };
    // `owner` is the agent whose location holds the record (`shared` for the
    // neutral `~/.agents` root); `readers` are the agents that load it.
    let keep = |owner: &str, readers: &[String]| {
        let owner_hidden = is_hidden(owner);
        let involves_hidden = owner_hidden || readers.iter().any(|c| is_hidden(c));
        if !involves_hidden {
            return true;
        }
        if !owner_hidden && owner != "shared" {
            return true;
        }
        readers.iter().any(|c| visible_reader(c))
    };
    let strip = |clients: &mut Vec<String>| clients.retain(|c| !is_hidden(c));

    snapshot.sources.retain(|source| !is_hidden(&source.client));
    snapshot.skills.retain_mut(|skill| {
        if !keep(&skill.primary_client, &skill.compatible_clients) {
            return false;
        }
        strip(&mut skill.compatible_clients);
        if let Some(identity) = skill.identity.as_mut() {
            strip(&mut identity.compatible_clients);
        }
        true
    });
    snapshot
        .mcps
        .retain(|mcp| keep(&mcp.client, std::slice::from_ref(&mcp.client)));
    snapshot.plugins.retain_mut(|plugin| {
        let mut readers = plugin.compatible_clients.clone();
        readers.push(plugin.client.clone());
        if !keep(&plugin.client, &readers) {
            return false;
        }
        strip(&mut plugin.compatible_clients);
        true
    });
    snapshot
        .marketplaces
        .retain(|marketplace| !is_hidden(&marketplace.client));
    snapshot
        .diagnostics
        .retain(|diagnostic| !diagnostic.client.as_deref().is_some_and(is_hidden));

    let scan = &mut snapshot.scan;
    let mut newly_hidden: BTreeSet<String> = scan
        .detected_clients
        .iter()
        .filter(|c| is_hidden(c))
        .cloned()
        .collect();
    newly_hidden.extend(scan.hidden_clients.iter().cloned());
    scan.hidden_clients = newly_hidden.into_iter().collect();
    scan.detected_clients.retain(|c| !is_hidden(c));
    scan.client_skill_dirs.retain(|c, _| !is_hidden(c));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snapshot() -> InventorySnapshot {
        serde_json::from_str(
            r#"{
              "schemaVersion": 3,
              "producer": {"name":"skills-mcp","version":"0.1.0","os":"linux","arch":"x86_64"},
              "scan": {"status":"complete","startedAt":"2026-01-01T00:00:00Z","completedAt":"2026-01-01T00:00:01Z","cwd":"/tmp","workspaces":[],"limits":{"maxFileBytes":2000000,"maxEntriesPerSource":20000,"maxDepth":16,"timeoutMs":30000},"scannedSources":3,
                "detectedClients":["claude","codex","cursor"],
                "clientSkillDirs":{"claude":"/h/.claude/skills","codex":"/h/.codex/skills"}},
              "sources": [
                {"id":"s-claude","client":"claude","scope":"global","origin":"native","kind":"skill","path":"/h/.claude/skills","sourcePrecedence":100,"status":"present"},
                {"id":"s-shared","client":"shared","scope":"global","origin":"shared","kind":"skill","path":"/h/.agents/skills","sourcePrecedence":90,"status":"present"}
              ],
              "skills": [
                {"id":"claude-only","name":"a","summary":"","primaryClient":"claude","compatibleClients":["claude","copilot","vscode","cursor","opencode","amp"],"scope":"global","status":"available","path":"/h/.claude/skills/a/SKILL.md","canonicalPath":"/x/a","isSymlink":false,"origin":"native","sourcePrecedence":100,"fingerprint":"f1"},
                {"id":"codex-own","name":"b","summary":"","primaryClient":"codex","compatibleClients":["codex","copilot","vscode","cursor","opencode"],"scope":"global","status":"available","path":"/h/.codex/skills/b/SKILL.md","canonicalPath":"/x/b","isSymlink":false,"origin":"installer","sourcePrecedence":100,"fingerprint":"f2"},
                {"id":"shared","name":"c","summary":"","primaryClient":"shared","compatibleClients":["amp","claude","codex","cursor"],"scope":"global","status":"available","path":"/h/.agents/skills/c/SKILL.md","canonicalPath":"/x/c","isSymlink":false,"origin":"shared","sourcePrecedence":90,"fingerprint":"f3"}
              ],
              "mcps": [
                {"id":"m-claude","name":"m1","client":"claude","scope":"global","status":"configured","transport":"stdio","endpoint":"x","path":"/h/.claude.json","environmentKeys":[],"headerKeys":[],"queryKeys":[],"hasSecretRisk":false,"origin":"native","sourcePrecedence":100,"fingerprint":"m1"},
                {"id":"m-codex","name":"m2","client":"codex","scope":"global","status":"configured","transport":"stdio","endpoint":"x","path":"/h/.codex/config.toml","environmentKeys":[],"headerKeys":[],"queryKeys":[],"hasSecretRisk":false,"origin":"native","sourcePrecedence":100,"fingerprint":"m2"}
              ],
              "plugins": [
                {"id":"p-cursor","name":"p","client":"cursor","scope":"global","status":"available","path":"/h/.cursor/plugins/p","origin":"plugin","sourcePrecedence":100,"fingerprint":"p1","compatibleClients":["cursor","grok-bot"]}
              ],
              "marketplaces": [
                {"id":"mk-claude","name":"mk","client":"claude","scope":"global","status":"available","path":"/h/.claude/plugins/known_marketplaces.json","origin":"marketplace","sourcePrecedence":100,"fingerprint":"k1"}
              ],
              "diagnostics": [
                {"id":"d-claude","severity":"warning","code":"read","client":"claude","message":"x","path":"/h/.claude.json"},
                {"id":"d-none","severity":"warning","code":"read","message":"y","path":"/h/z"}
              ]
            }"#,
        )
        .expect("fixture decodes")
    }

    fn set(ids: &[&str]) -> BTreeSet<String> {
        ids.iter().map(|id| (*id).to_owned()).collect()
    }

    fn ids<T>(records: &[T], id: impl Fn(&T) -> &str) -> Vec<String> {
        records.iter().map(|r| id(r).to_owned()).collect()
    }

    #[test]
    fn nothing_hidden_leaves_the_snapshot_untouched() {
        let mut snap = snapshot();
        hide_clients(&mut snap, &BTreeSet::new());
        assert_eq!(snap, snapshot());
    }

    #[test]
    fn hiding_an_agent_removes_its_records_but_keeps_ones_a_visible_agent_reads() {
        let mut snap = snapshot();
        hide_clients(&mut snap, &set(&["claude"]));
        // Cursor is installed, visible, and reads `~/.claude/skills`, so the
        // Claude skill stays without the Claude logo.
        let skills = ids(&snap.skills, |s| &s.id);
        assert_eq!(skills, ["claude-only", "codex-own", "shared"]);
        assert!(
            !snap.skills[0]
                .compatible_clients
                .contains(&"claude".to_owned())
        );
        assert!(
            !snap.skills[2]
                .compatible_clients
                .contains(&"claude".to_owned())
        );
        assert_eq!(ids(&snap.mcps, |m| &m.id), ["m-codex"]);
        assert!(snap.marketplaces.is_empty());
        assert_eq!(ids(&snap.sources, |s| &s.id), ["s-shared"]);
        assert_eq!(ids(&snap.diagnostics, |d| &d.id), ["d-none"]);
        assert_eq!(snap.scan.detected_clients, ["codex", "cursor"]);
        assert_eq!(snap.scan.hidden_clients, ["claude"]);
        assert!(!snap.scan.client_skill_dirs.contains_key("claude"));
    }

    #[test]
    fn a_record_disappears_when_no_visible_installed_agent_reads_it() {
        let mut snap = snapshot();
        hide_clients(&mut snap, &set(&["claude", "cursor"]));
        // Copilot, VS Code, OpenCode, and Amp read `~/.claude/skills` but are
        // not installed here, so the Claude skill goes.
        assert_eq!(ids(&snap.skills, |s| &s.id), ["codex-own", "shared"]);
        // A visible agent's own record stays even though it lists Cursor.
        assert_eq!(
            snap.skills[0].compatible_clients,
            ["codex", "copilot", "vscode", "opencode"]
        );
        assert!(snap.plugins.is_empty());
        assert_eq!(snap.scan.hidden_clients, ["claude", "cursor"]);
    }

    #[test]
    fn shared_skills_stay_until_every_installed_reader_is_hidden() {
        let mut snap = snapshot();
        hide_clients(&mut snap, &set(&["claude", "cursor"]));
        assert!(snap.skills.iter().any(|s| s.id == "shared"));
        let mut snap = snapshot();
        hide_clients(&mut snap, &set(&["claude", "codex", "cursor"]));
        assert!(snap.skills.is_empty());
        assert!(snap.mcps.is_empty());
        assert!(snap.scan.detected_clients.is_empty());
        assert_eq!(snap.scan.hidden_clients, ["claude", "codex", "cursor"]);
    }

    #[test]
    fn hiding_an_agent_that_is_not_installed_only_strips_its_logo() {
        let mut snap = snapshot();
        hide_clients(&mut snap, &set(&["amp", "vscode"]));
        assert_eq!(snap.skills.len(), 3);
        assert!(snap.skills.iter().all(|s| {
            !s.compatible_clients
                .iter()
                .any(|c| c == "amp" || c == "vscode")
        }));
        assert!(snap.scan.hidden_clients.is_empty());
        assert_eq!(snap.scan.detected_clients, ["claude", "codex", "cursor"]);
    }

    #[test]
    fn plugin_stays_while_a_visible_installed_reader_remains() {
        let mut snap = snapshot();
        snap.scan.detected_clients.push("grok-bot".into());
        hide_clients(&mut snap, &set(&["cursor"]));
        assert_eq!(snap.plugins.len(), 1);
        assert_eq!(snap.plugins[0].compatible_clients, ["grok-bot"]);
    }

    #[test]
    fn hiding_is_idempotent_and_accumulates() {
        let mut once = snapshot();
        hide_clients(&mut once, &set(&["claude"]));
        let mut twice = once.clone();
        hide_clients(&mut twice, &set(&["claude"]));
        assert_eq!(once, twice);
        hide_clients(&mut twice, &set(&["cursor"]));
        assert_eq!(twice.scan.hidden_clients, ["claude", "cursor"]);
    }

    #[test]
    fn agent_catalogue_is_sorted_and_labelled() {
        let ids: Vec<&str> = AGENTS.iter().map(|(id, _)| *id).collect();
        let mut sorted = ids.clone();
        sorted.sort_unstable();
        assert_eq!(ids, sorted);
        assert!(!is_known_agent("shared"));
        assert_eq!(agent_label("claude"), "Claude Code");
        assert_eq!(agent_label("mystery"), "mystery");
        for client in crate::discovery::registry_clients() {
            assert!(
                client == "shared" || is_known_agent(client),
                "{client} is missing from AGENTS"
            );
        }
    }
}
