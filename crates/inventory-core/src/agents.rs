//! The one list of agents (clients) every surface shows.
//!
//! Labels, two-letter marks, logo keys, and which `manage` tools can target
//! each agent live here and nowhere else. A scan copies the list into
//! `scan.clients`, so surfaces that do not link this crate (the Omarchy
//! plugin) read the same table from the snapshot. Logo image files stay
//! local to each surface; `logo` is the file stem they share
//! (`apps/omarchy/assets/clients/<logo>.svg`).

use crate::model::{ClientInfoRecord, InventorySnapshot};

/// One agent the inventory can report.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AgentInfo {
    /// Registry client id, as in `primaryClient` and `detectedClients`.
    pub id: &'static str,
    /// Display name.
    pub label: &'static str,
    /// Fixed two-letter mark for badges and terminals without images.
    /// Unique across agents, so two agents never share a badge.
    pub mark: &'static str,
    /// Logo file stem shared by every surface.
    pub logo: &'static str,
    /// `npx skills --agent` id (skills 1.10.1 docs/agents.md), when the
    /// skills CLI can install for this agent.
    pub skills_agent: Option<&'static str>,
    /// `npx add-mcp --agent` id (add-mcp 2.6.1 `list-agents`), when add-mcp
    /// can add an MCP server for this agent.
    pub add_mcp_agent: Option<&'static str>,
}

const fn agent(
    id: &'static str,
    label: &'static str,
    mark: &'static str,
    logo: &'static str,
    skills_agent: Option<&'static str>,
    add_mcp_agent: Option<&'static str>,
) -> AgentInfo {
    AgentInfo {
        id,
        label,
        mark,
        logo,
        skills_agent,
        add_mcp_agent,
    }
}

/// Every agent, sorted by id. `shared` (the neutral `~/.agents` root) is a
/// location, not an agent, and is not listed. Grok Bot has no source of its
/// own (it reads `~/.cursor`) but is detected by its data folder.
///
/// Grok naming (2026-12): the Cursor desktop app became the Grok Build
/// desktop app; its id stays `cursor`. `grok-build` is the `grok` terminal
/// app (`~/.grok`), and Grok Bot is xAI's separate desktop agent.
pub const AGENTS: &[AgentInfo] = &[
    agent("amp", "Amp", "AM", "amp", Some("amp"), None),
    agent(
        "antigravity",
        "Antigravity",
        "AG",
        "antigravity",
        Some("antigravity"),
        Some("antigravity"),
    ),
    agent(
        "claude",
        "Claude Code",
        "CL",
        "claude",
        Some("claude-code"),
        Some("claude-code"),
    ),
    agent(
        "claude-desktop",
        "Claude Desktop",
        "CD",
        "claude-desktop",
        None,
        Some("claude-desktop"),
    ),
    agent(
        "cline-cli",
        "Cline",
        "CN",
        "cline",
        Some("cline"),
        Some("cline-cli"),
    ),
    agent(
        "codex",
        "Codex",
        "CX",
        "codex",
        Some("codex"),
        Some("codex"),
    ),
    agent(
        "copilot",
        "GitHub Copilot",
        "CP",
        "copilot",
        Some("github-copilot"),
        Some("github-copilot-cli"),
    ),
    agent("cowork", "Cowork", "CW", "microsoft-copilot", None, None),
    agent("crush", "Crush", "CR", "crush", Some("crush"), None),
    agent(
        "cursor",
        "Grok Build (Cursor)",
        "CU",
        "cursor",
        Some("cursor"),
        Some("cursor"),
    ),
    agent(
        "factory-droid",
        "Factory Droid",
        "FD",
        "factory",
        Some("droid"),
        Some("factory-droid"),
    ),
    agent(
        "gemini-cli",
        "Gemini CLI",
        "GC",
        "gemini",
        Some("gemini-cli"),
        Some("gemini-cli"),
    ),
    agent("grok-bot", "Grok Bot", "GB", "grok", None, None),
    agent(
        "grok-build",
        "Grok Build TUI",
        "GT",
        "xai",
        Some("grok"),
        Some("grok-build"),
    ),
    agent(
        "junie",
        "Junie",
        "JU",
        "junie",
        Some("junie"),
        Some("junie"),
    ),
    agent(
        "kilo-code",
        "Kilo Code",
        "KL",
        "kilo-code",
        Some("kilo"),
        Some("kilo-code"),
    ),
    agent(
        "kiro-cli",
        "Kiro CLI",
        "KI",
        "kiro",
        Some("kiro-cli"),
        Some("kiro-cli"),
    ),
    agent(
        "opencode",
        "OpenCode",
        "OC",
        "opencode",
        Some("opencode"),
        Some("opencode"),
    ),
    agent("pi", "Pi", "PI", "pi", Some("pi"), Some("pi")),
    agent(
        "qwen-code",
        "Qwen Code",
        "QW",
        "qwen",
        Some("qwen-code"),
        None,
    ),
    agent("roo-code", "Roo Code", "RO", "roo-code", Some("roo"), None),
    agent("vscode", "VS Code", "VS", "vscode", None, Some("vscode")),
    agent(
        "windsurf",
        "Windsurf",
        "WI",
        "windsurf",
        Some("windsurf"),
        Some("windsurf"),
    ),
    agent("zed", "Zed", "ZE", "zed", Some("zed"), Some("zed")),
];

/// The agent with this id (case-insensitive).
pub fn agent_info(id: &str) -> Option<&'static AgentInfo> {
    let id = id.trim();
    AGENTS
        .iter()
        .find(|agent| agent.id.eq_ignore_ascii_case(id))
}

/// The agent a loose client name means: an exact id first, then a few
/// names other tools print (`claude-code`, `GitHub Copilot`, `Visual
/// Studio Code`). `shared` and unknown names are `None`.
pub fn agent_for_name(name: &str) -> Option<&'static AgentInfo> {
    let value = name.trim().to_ascii_lowercase();
    if let Some(agent) = agent_info(&value) {
        return Some(agent);
    }
    let id = [
        ("cowork", "cowork"),
        ("copilot", "copilot"),
        ("claude", "claude"),
        ("codex", "codex"),
        ("cursor", "cursor"),
        ("opencode", "opencode"),
        ("open code", "opencode"),
        ("vscode", "vscode"),
        ("visual studio code", "vscode"),
    ]
    .into_iter()
    .find(|(needle, _)| value.contains(needle))
    .map(|(_, id)| id)?;
    agent_info(id)
}

/// Display name of an agent id, or the id itself when unknown.
pub fn agent_label(id: &str) -> &str {
    agent_info(id).map_or(id, |agent| agent.label)
}

/// Whether `id` names an agent that can be hidden.
pub fn is_known_agent(id: &str) -> bool {
    agent_info(id).is_some()
}

impl AgentInfo {
    /// The snapshot form of this agent (`scan.clients[]`).
    pub fn record(&self) -> ClientInfoRecord {
        ClientInfoRecord {
            id: self.id.into(),
            label: self.label.into(),
            mark: self.mark.into(),
            logo: self.logo.into(),
            skills_target: self.skills_agent.is_some(),
            mcp_target: self.add_mcp_agent.is_some(),
        }
    }
}

/// `scan.clients` for a new snapshot: every agent in [`AGENTS`].
pub fn client_catalog() -> Vec<ClientInfoRecord> {
    AGENTS.iter().map(AgentInfo::record).collect()
}

/// An agent as a snapshot describes it, falling back to this build's
/// catalog for snapshots written before `scan.clients` existed.
pub fn snapshot_client(snapshot: &InventorySnapshot, id: &str) -> Option<ClientInfoRecord> {
    snapshot
        .scan
        .clients
        .iter()
        .find(|client| client.id.eq_ignore_ascii_case(id.trim()))
        .cloned()
        .or_else(|| agent_info(id).map(AgentInfo::record))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn ids_are_sorted_and_marks_unique() {
        let ids: Vec<&str> = AGENTS.iter().map(|a| a.id).collect();
        let mut sorted = ids.clone();
        sorted.sort_unstable();
        assert_eq!(ids, sorted, "keep AGENTS sorted by id");
        let mut marks = BTreeSet::new();
        for agent in AGENTS {
            assert_eq!(agent.mark.len(), 2, "{} mark", agent.id);
            assert!(
                agent.mark.chars().all(|c| c.is_ascii_uppercase()),
                "{} mark is two capitals",
                agent.id
            );
            assert_ne!(agent.mark, "SH", "SH is the shared root's mark");
            assert!(
                marks.insert(agent.mark),
                "{} reuses mark {}",
                agent.id,
                agent.mark
            );
        }
    }

    #[test]
    fn grok_labels_and_logos() {
        let cursor = agent_info("cursor").unwrap();
        assert_eq!(
            (cursor.label, cursor.logo),
            ("Grok Build (Cursor)", "cursor")
        );
        let tui = agent_info("grok-build").unwrap();
        assert_eq!((tui.label, tui.logo), ("Grok Build TUI", "xai"));
        let bot = agent_info("grok-bot").unwrap();
        assert_eq!((bot.label, bot.logo), ("Grok Bot", "grok"));
        assert_eq!(agent_info("claude-desktop").unwrap().logo, "claude-desktop");
    }

    #[test]
    fn loose_names_find_their_agent() {
        let id = |name: &str| agent_for_name(name).map(|agent| agent.id);
        assert_eq!(id("claude-code"), Some("claude"));
        assert_eq!(id("claude-desktop"), Some("claude-desktop"));
        assert_eq!(id("GitHub Copilot"), Some("copilot"));
        assert_eq!(id("Microsoft Cowork"), Some("cowork"));
        assert_eq!(id("Visual Studio Code"), Some("vscode"));
        assert_eq!(id("shared"), None);
        assert_eq!(id("mystery"), None);
    }

    #[test]
    fn add_mcp_targets_only_what_add_mcp_supports() {
        for id in [
            "cowork",
            "amp",
            "crush",
            "qwen-code",
            "roo-code",
            "grok-bot",
        ] {
            assert!(!agent_info(id).unwrap().record().mcp_target, "{id}");
        }
        assert!(agent_info("claude").unwrap().record().mcp_target);
    }

    #[test]
    fn every_logo_file_exists() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../apps/omarchy/assets/clients");
        for agent in AGENTS {
            assert!(
                dir.join(format!("{}.svg", agent.logo)).is_file(),
                "{} logo {}.svg",
                agent.id,
                agent.logo
            );
        }
    }

    #[test]
    fn older_snapshots_fall_back_to_the_catalog() {
        let label = |snapshot: &InventorySnapshot| snapshot_client(snapshot, "zed").unwrap().label;
        // An older snapshot: no `scan.clients`.
        let mut snapshot: InventorySnapshot = serde_json::from_value(serde_json::json!({
            "schemaVersion": 3,
            "producer": {"name": "skills-mcp", "version": "0.1.0", "os": "linux", "arch": "x86_64"},
            "scan": {
                "status": "complete", "startedAt": "", "completedAt": "", "cwd": "/",
                "workspaces": [], "scannedSources": 0,
                "limits": {"maxFileBytes": 1, "maxEntriesPerSource": 1, "maxDepth": 1, "timeoutMs": 1}
            },
            "sources": [], "skills": [], "mcps": [], "plugins": [], "marketplaces": [],
            "diagnostics": []
        }))
        .unwrap();
        assert!(snapshot.scan.clients.is_empty());
        assert_eq!(label(&snapshot), "Zed");
        snapshot.scan.clients.push(ClientInfoRecord {
            label: "Zed (renamed)".into(),
            ..agent_info("zed").unwrap().record()
        });
        assert_eq!(label(&snapshot), "Zed (renamed)");
    }
}
