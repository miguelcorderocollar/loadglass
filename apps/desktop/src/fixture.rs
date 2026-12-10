//! Test snapshot with one record per owner group. Paths use a fake home.
//! Same fixture as the TUI (`crates/skills-mcp-tui/src/fixture.rs`).

use inventory_core::InventorySnapshot;
use serde_json::{Value, json};

pub const HOME: &str = "/home/tester";

fn control(by: &str, installer: Option<&str>, state: &str) -> Value {
    json!({
        "installedBy": by,
        "installer": installer,
        "state": state,
        "canDisable": "yes",
        "canRemove": "yes",
    })
}

fn skill(id: &str, name: &str, path: &str, content: &str, client: &str, control: Value) -> Value {
    json!({
        "id": id, "name": name, "summary": format!("{name} summary"),
        "primaryClient": client, "compatibleClients": [client], "scope": "global",
        "status": "available", "path": path, "canonicalPath": format!("{HOME}/.agents/skills/{name}/SKILL.md"),
        "isSymlink": path.contains("/.claude/"), "origin": "native", "sourcePrecedence": 0,
        "fingerprint": id, "contentFingerprint": content, "control": control,
    })
}

pub fn snapshot_json(status: &str) -> Value {
    let mut harness = control("harness", Some("codex"), "active");
    harness["canDisable"] = json!("per-client");
    harness["canRemove"] = json!("no");
    harness["how"] = json!("Set enabled = false under [[skills.config]] in config.toml");
    harness["configPath"] = json!(format!("{HOME}/.codex/config.toml"));
    let mut bundled = control("plugin", Some("github"), "disabled");
    bundled["pluginId"] = json!("plugin:github");
    bundled["canDisable"] = json!("via-plugin");
    bundled["canRemove"] = json!("via-plugin");
    let mut deploy = skill(
        "skill:a1",
        "deploy",
        &format!("{HOME}/.agents/skills/deploy/SKILL.md"),
        "c-deploy",
        "codex",
        control("user", None, "active"),
    );
    deploy["contextCost"] = json!({"alwaysOnTokens": 42, "fullTokens": 910, "method": "chars/4"});
    deploy["group"] = json!({"id": "g-deploy", "mountCount": 2, "copyCount": 1, "drift": "none"});
    deploy["lockfileProvenance"] = json!({
        "source": "acme/skills", "sourceURL": "https://github.com/acme/skills",
        "lockfilePath": format!("{HOME}/.agents/.skill-lock.json"), "hashStatus": "match", "lockScope": "global",
        "installedAt": "2026-11-02T09:15:00.000Z", "updatedAt": "2026-12-01T18:40:12.000Z",
    });
    let deploy_link = skill(
        "skill:a2",
        "deploy",
        &format!("{HOME}/.claude/skills/deploy/SKILL.md"),
        "c-deploy",
        "claude",
        control("distro", Some("omarchy"), "active"),
    );
    let mut imagegen = skill(
        "skill:b",
        "imagegen",
        &format!("{HOME}/.codex/skills/.system/imagegen/SKILL.md"),
        "c-imagegen",
        "codex",
        harness,
    );
    imagegen["group"] =
        json!({"id": "g-imagegen", "mountCount": 1, "copyCount": 2, "drift": "content"});
    json!({
        "schemaVersion": 3,
        "producer": {"name":"skills-mcp","version":"0.1.0","os":"linux","arch":"x86_64"},
        "scan": {"status": status,"startedAt":"2026-01-01T00:00:00Z","completedAt":"2026-01-01T00:00:01Z","cwd":"/tmp","workspaces":[],"limits":{"maxFileBytes":2000000,"maxEntriesPerSource":20000,"maxDepth":16,"timeoutMs":30000},"scannedSources":3},
        "sources": [],
        "skills": [deploy, deploy_link, imagegen,
            skill("skill:c", "stale", &format!("{HOME}/.claude/plugins/cache/x/3f9a1c7d2b8e4f60a1b2c3d4e5f6e2d0/SKILL.md"), "c-stale", "claude", control("plugin", Some("x"), "inactive")),
        ],
        "mcps": [{
            "id": "mcp:gh", "name": "github", "client": "claude", "scope": "global",
            "status": "disabled", "transport": "http", "endpoint": "https://api.example.test/mcp",
            "path": format!("{HOME}/.claude/plugins/github/.mcp.json"),
            "environmentKeys": ["GITHUB_TOKEN"], "headerKeys": [], "queryKeys": [],
            "hasSecretRisk": true, "origin": "plugin", "sourcePrecedence": 0, "fingerprint": "f",
            "control": bundled,
        }],
        "plugins": [{
            "id": "plugin:github", "name": "github", "client": "claude", "scope": "global",
            "status": "available", "path": format!("{HOME}/.claude/plugins/github"),
            "origin": "plugin", "sourcePrecedence": 0, "fingerprint": "p", "isInstalled": true,
            "capabilities": ["MCP servers", "LSP servers", "Commands"],
            "control": control("user", None, "active"),
        }],
        "marketplaces": [],
        "diagnostics": [{
            "id": "diag:1", "severity": "warning", "code": "unreadable-source",
            "message": "could not read a source", "path": format!("{HOME}/.cursor/mcp.json"),
            "recovery": "Check file permissions",
        }],
    })
}

pub fn snapshot(status: &str) -> InventorySnapshot {
    serde_json::from_value(snapshot_json(status)).expect("fixture snapshot should decode")
}
