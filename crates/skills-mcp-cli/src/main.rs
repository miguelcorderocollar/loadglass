mod args;
mod commands;
mod config;
mod diff;
mod human;
mod manage;
mod output;
mod query;
mod reader;
mod update;
mod util;
mod validate;

use args::{Cli, Command};
use clap::Parser;
use commands::{print_schema, run_query, run_scan, run_sources};

const EXIT_FATAL: i32 = 1;

fn main() {
    let cli = Cli::parse();
    let result = match cli.command {
        Command::Schema(args) => print_schema(args),
        Command::Sources(args) => run_sources(args),
        Command::Scan(args) => run_scan(args),
        Command::Query(args) => run_query(*args),
        Command::Ls(args) => human::run_ls(*args),
        Command::Show(args) => human::run_show(*args),
        Command::Files(args) => reader::run_files(*args),
        Command::Read(args) => reader::run_read(*args),
        Command::Doctor(args) => human::run_doctor(*args),
        Command::Diff(args) => diff::run_diff(*args),
        Command::Manage(args) => manage::run_manage(*args),
        Command::Agents(args) => config::run_agents(*args),
        Command::Version(args) => update::run_version(args),
        Command::Update(args) => update::run_update(*args),
    };
    if let Err(error) = result {
        eprintln!("loadglass: {error}");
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
    use crate::args::EvidenceMode;

    #[test]
    fn query_filters_a_snapshot_without_changing_the_contract_shape() {
        let cli = Cli::try_parse_from([
            "loadglass",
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
            "loadglass",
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
                control: None,
                search_fields: &["shared skill"],
            },
        ));
    }

    #[test]
    fn query_defaults_to_important_evidence_but_all_keeps_the_snapshot() {
        let important =
            Cli::try_parse_from(["loadglass", "query"]).expect("query arguments should parse");
        let Command::Query(important_args) = important.command else {
            panic!("expected query command");
        };
        assert_eq!(important_args.evidence, EvidenceMode::Important);

        let all = Cli::try_parse_from(["loadglass", "query", "--evidence", "all"])
            .expect("all-evidence query should parse");
        let Command::Query(all_args) = all.command else {
            panic!("expected query command");
        };
        assert_eq!(all_args.evidence, EvidenceMode::All);

        for (value, expected) in [
            ("user", EvidenceMode::Important),
            ("system", EvidenceMode::System),
            ("catalog", EvidenceMode::Catalog),
        ] {
            let cli = Cli::try_parse_from(["loadglass", "query", "--evidence", value])
                .expect("evidence mode should parse");
            let Command::Query(args) = cli.command else {
                panic!("expected query command");
            };
            assert_eq!(args.evidence, expected);
        }
    }

    #[test]
    fn important_evidence_hides_secondary_records_but_keeps_diagnostics() {
        let cli =
            Cli::try_parse_from(["loadglass", "query"]).expect("query arguments should parse");
        let Command::Query(args) = cli.command else {
            panic!("expected query command");
        };
        let mut snapshot: InventorySnapshot = serde_json::from_str(
            r#"{
              "schemaVersion": 3,
              "producer": {"name":"skills-mcp","version":"0.1.0","os":"linux","arch":"x86_64"},
              "scan": {"status":"complete","startedAt":"2026-01-01T00:00:00Z","completedAt":"2026-01-01T00:00:01Z","cwd":"/tmp","workspaces":[],"limits":{"maxFileBytes":2000000,"maxEntriesPerSource":20000,"maxDepth":16,"timeoutMs":30000},"scannedSources":1},
              "sources": [{"id":"source-secondary","client":"codex","scope":"global","origin":"system","kind":"skill","path":"/usr/share/skills","canonicalPath":"/usr/share/skills","sourcePrecedence":0,"status":"available"}],
              "skills": [
                {"id":"skill-user","name":"User skill","summary":"User evidence","primaryClient":"codex","compatibleClients":["codex"],"scope":"global","status":"available","path":"/tmp/SKILL.md","canonicalPath":"/tmp/SKILL.md","isSymlink":false,"origin":"native","sourcePrecedence":100,"fingerprint":"user-fingerprint"},
                {"id":"skill-managed","name":"Managed skill","summary":"Managed evidence","primaryClient":"codex","compatibleClients":["codex"],"scope":"global","status":"available","path":"/usr/share/SKILL.md","canonicalPath":"/usr/share/SKILL.md","isSymlink":false,"origin":"managed","sourcePrecedence":110,"fingerprint":"managed-fingerprint"}
              ],
              "mcps": [],
              "plugins": [
                {"id":"plugin-user","name":"User plugin","client":"codex","scope":"global","status":"available","path":"/tmp/plugin","origin":"plugin","sourcePrecedence":100,"fingerprint":"plugin-fingerprint"},
                {"id":"plugin-system","name":"System plugin","client":"codex","scope":"global","status":"available","path":"/usr/share/plugin","origin":"system","sourcePrecedence":0,"fingerprint":"system-plugin-fingerprint"}
              ],
              "marketplaces": [{"id":"marketplace-secondary","name":"Catalog","client":"codex","scope":"global","status":"available","path":"/tmp/marketplace.json","origin":"marketplace","sourcePrecedence":100,"fingerprint":"marketplace-fingerprint"}],
              "diagnostics": [{"id":"diagnostic-1","severity":"warning","code":"read","client":"codex","message":"A secondary source could not be read.","path":"/usr/share/skills","recovery":"Use --evidence all to inspect secondary evidence."}]
            }"#,
        )
        .expect("policy fixture should decode");

        let complete_snapshot = snapshot.clone();
        filter_snapshot(&mut snapshot, &args);

        assert!(snapshot.sources.is_empty());
        assert_eq!(snapshot.skills.len(), 1);
        assert_eq!(snapshot.skills[0].id, "skill-user");
        assert_eq!(snapshot.plugins.len(), 1);
        assert_eq!(snapshot.plugins[0].id, "plugin-user");
        assert!(snapshot.marketplaces.is_empty());
        assert_eq!(snapshot.diagnostics.len(), 1);

        let mut all_args = args.clone();
        all_args.evidence = EvidenceMode::All;
        let mut all_snapshot = complete_snapshot.clone();
        filter_snapshot(&mut all_snapshot, &all_args);
        assert_eq!(all_snapshot.sources.len(), 1);
        assert_eq!(all_snapshot.skills.len(), 2);
        assert_eq!(all_snapshot.plugins.len(), 2);
        assert_eq!(all_snapshot.marketplaces.len(), 1);
        assert_eq!(all_snapshot.diagnostics.len(), 1);

        let mut system_args = args;
        system_args.evidence = EvidenceMode::System;
        let mut system_snapshot = complete_snapshot.clone();
        filter_snapshot(&mut system_snapshot, &system_args);
        assert_eq!(system_snapshot.sources.len(), 1);
        assert_eq!(system_snapshot.skills[0].id, "skill-managed");
        assert_eq!(system_snapshot.plugins[0].id, "plugin-system");
        assert!(system_snapshot.marketplaces.is_empty());
        assert_eq!(system_snapshot.diagnostics.len(), 1);

        let mut catalog_args = system_args;
        catalog_args.evidence = EvidenceMode::Catalog;
        let mut catalog_snapshot = complete_snapshot;
        filter_snapshot(&mut catalog_snapshot, &catalog_args);
        assert!(catalog_snapshot.sources.is_empty());
        assert!(catalog_snapshot.skills.is_empty());
        assert!(catalog_snapshot.plugins.is_empty());
        assert_eq!(catalog_snapshot.marketplaces.len(), 1);
        assert_eq!(catalog_snapshot.diagnostics.len(), 1);
    }

    #[test]
    fn query_drops_missing_sources_from_legacy_snapshots() {
        let cli = Cli::try_parse_from(["loadglass", "query", "--kind", "sources"])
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
            "loadglass",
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
