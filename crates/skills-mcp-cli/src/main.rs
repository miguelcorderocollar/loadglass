mod args;
mod commands;
mod output;
mod query;
mod util;

use args::{Cli, Command};
use clap::Parser;
use commands::{print_schema, run_query, run_scan, run_sources};

const EXIT_FATAL: i32 = 1;

fn main() {
    let cli = Cli::parse();
    let result = match cli.command {
        Command::Schema => print_schema(),
        Command::Sources(args) => run_sources(args),
        Command::Scan(args) => run_scan(args),
        Command::Query(args) => run_query(args),
    };
    if let Err(error) = result {
        eprintln!("skills-mcp-visualizer: {error}");
        std::process::exit(EXIT_FATAL);
    }
}

#[cfg(test)]
use inventory_core::{InventorySnapshot, SourceRecord};
#[cfg(test)]
use query::{QueryRecord, filter_snapshot, matches_record};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn query_filters_a_snapshot_without_changing_the_contract_shape() {
        let cli = Cli::try_parse_from([
            "skills-mcp-visualizer",
            "query",
            "--kind",
            "mcps",
            "--search",
            "fixture",
            "--transport",
            "http",
        ])
        .expect("query arguments should parse");
        let Command::Query(args) = cli.command else {
            panic!("expected query command");
        };
        let mut snapshot: InventorySnapshot = serde_json::from_str(
            r#"{
              "schemaVersion": 3,
              "producer": {"name":"skills-mcp","version":"0.1.0","os":"linux","arch":"x86_64"},
              "scan": {"status":"complete","startedAt":"2026-01-01T00:00:00Z","completedAt":"2026-01-01T00:00:01Z","cwd":"/tmp","workspaces":[],"limits":{"maxFileBytes":2000000,"maxEntriesPerSource":20000,"maxDepth":16,"timeoutMs":30000},"scannedSources":1},
              "sources": [],
              "skills": [{"id":"skill-fixture","name":"Fixture Skill","summary":"A fixture","primaryClient":"codex","compatibleClients":["codex"],"scope":"global","status":"available","path":"/tmp/SKILL.md","canonicalPath":"/tmp/SKILL.md","isSymlink":false,"origin":"native","sourcePrecedence":100,"fingerprint":"skill-fingerprint"}],
              "mcps": [{"id":"mcp-fixture","name":"Fixture MCP","client":"codex","scope":"global","status":"configured","transport":"http","endpoint":"https://example.test","path":"/tmp/mcp.json","environmentKeys":[],"headerKeys":[],"queryKeys":[],"hasSecretRisk":false,"origin":"native","sourcePrecedence":100,"fingerprint":"mcp-fingerprint"}],
              "plugins": [],
              "marketplaces": [],
              "diagnostics": []
            }"#,
        )
        .expect("test snapshot should decode");

        filter_snapshot(&mut snapshot, &args);

        assert!(snapshot.sources.is_empty());
        assert!(snapshot.skills.is_empty());
        assert_eq!(snapshot.mcps.len(), 1);
        assert!(snapshot.plugins.is_empty());
        assert!(snapshot.marketplaces.is_empty());
        assert!(snapshot.diagnostics.is_empty());
    }

    #[test]
    fn query_client_filter_matches_compatible_skill_clients() {
        let cli = Cli::try_parse_from([
            "skills-mcp-visualizer",
            "query",
            "--kind",
            "skills",
            "--client",
            "claude",
        ])
        .expect("query arguments should parse");
        let Command::Query(args) = cli.command else {
            panic!("expected query command");
        };
        assert!(matches_record(
            &args,
            &QueryRecord {
                id: "skill-1",
                clients: &["codex", "claude"],
                scope: "global",
                status: "available",
                origin: Some("native"),
                workspace_name: None,
                transport: None,
                search_fields: &["shared skill"],
            },
        ));
    }

    #[test]
    fn query_drops_missing_sources_from_legacy_snapshots() {
        let cli = Cli::try_parse_from(["skills-mcp-visualizer", "query", "--kind", "sources"])
            .expect("query arguments should parse");
        let Command::Query(args) = cli.command else {
            panic!("expected query command");
        };
        let mut snapshot: InventorySnapshot = serde_json::from_str(
            r#"{
              "schemaVersion": 3,
              "producer": {"name":"skills-mcp","version":"0.1.0","os":"linux","arch":"x86_64"},
              "scan": {"status":"complete","startedAt":"2026-01-01T00:00:00Z","completedAt":"2026-01-01T00:00:01Z","cwd":"/tmp","workspaces":[],"limits":{"maxFileBytes":2000000,"maxEntriesPerSource":20000,"maxDepth":16,"timeoutMs":30000},"scannedSources":0},
              "sources": [], "skills": [], "mcps": [], "plugins": [], "marketplaces": [], "diagnostics": []
            }"#,
        )
        .expect("empty test snapshot should decode");
        snapshot.sources.push(SourceRecord {
            id: "missing-source".into(),
            client: "cowork".into(),
            scope: "workspace".into(),
            origin: "plugin".into(),
            kind: "skill".into(),
            path: "/missing/Cowork/skills".into(),
            canonical_path: None,
            workspace_name: Some("demo".into()),
            source_precedence: 0,
            status: "missing".into(),
            hint: Some("cowork workspace skills".into()),
        });

        filter_snapshot(&mut snapshot, &args);

        assert!(snapshot.sources.is_empty());
    }

    #[test]
    fn query_client_filter_matches_each_compatible_client_from_snapshot() {
        let cli = Cli::try_parse_from([
            "skills-mcp-visualizer",
            "query",
            "--kind",
            "skills",
            "--client",
            "claude",
        ])
        .expect("query arguments should parse");
        let Command::Query(args) = cli.command else {
            panic!("expected query command");
        };
        let mut snapshot: InventorySnapshot = serde_json::from_str(
            r#"{
              "schemaVersion": 3,
              "producer": {"name":"skills-mcp","version":"0.1.0","os":"linux","arch":"x86_64"},
              "scan": {"status":"complete","startedAt":"2026-01-01T00:00:00Z","completedAt":"2026-01-01T00:00:01Z","cwd":"/tmp","workspaces":[],"limits":{"maxFileBytes":2000000,"maxEntriesPerSource":20000,"maxDepth":16,"timeoutMs":30000},"scannedSources":1},
              "sources": [],
              "skills": [{"id":"skill-shared","name":"Shared Skill","summary":"A shared skill","primaryClient":"shared","compatibleClients":["claude","codex","copilot","cursor","opencode","vscode"],"scope":"global","status":"available","path":"/tmp/SKILL.md","canonicalPath":"/tmp/SKILL.md","isSymlink":false,"origin":"shared","sourcePrecedence":100,"fingerprint":"skill-fingerprint"}],
              "mcps": [],
              "plugins": [],
              "marketplaces": [],
              "diagnostics": []
            }"#,
        )
        .expect("test snapshot should decode");

        filter_snapshot(&mut snapshot, &args);

        assert_eq!(snapshot.skills.len(), 1);
        assert_eq!(snapshot.skills[0].primary_client, "shared");
        assert_eq!(snapshot.skills[0].compatible_clients.len(), 6);
    }
}
