//! Shared, read-only Skills and MCP inventory engine.
//!
//! The core deliberately has no process execution, networking, or UI
//! dependencies. Frontends provide a `ScanOptions` value and consume the
//! versioned `InventorySnapshot` contract.

pub mod agents;
mod control;
pub mod dedupe;
mod discovery;
mod frontmatter;
mod groups;
#[cfg(test)]
mod harness_tests;
mod model;
mod owners;
mod parser;
mod plugin_manage;
mod preferences;
mod registry;
mod scanner;
mod secrets;
mod skillhash;
pub mod update;
mod util;
mod visibility;

pub use agents::{
    AGENTS, AgentInfo, agent_for_name, agent_info, agent_label, client_catalog, is_known_agent,
    snapshot_client,
};
pub use control::{SKILL_SWITCH_CLIENTS, mcp_switch, skill_switch_file};
pub use discovery::{discover_sources, global_skill_dir, registry_clients};
pub use model::{
    ClientInfoRecord, ContextCostRecord, ControlRecord, Diagnostic, HOME_PATH_OVERRIDES,
    HostContext, IdentityRecord, InventorySnapshot, MarketplaceRecord, McpRecord, PRODUCER_NAME,
    PluginRecord, Producer, ProgressEvent, SCHEMA_VERSION, ScanError, ScanLimits, ScanMetadata,
    ScanOptions, SkillGroupRecord, SkillLockProvenanceRecord, SkillRecord, SourceKind,
    SourceRecord, SourceSpec, isolate_env,
};
pub use owners::{OWNER_GROUPS, OwnerGroup, owner_group};
pub use parser::strip_jsonc;
pub use plugin_manage::{
    PLUGIN_ACTIONS, PluginCommand, agent_name, is_safe_plugin_name, manual_steps, plugin_command,
};
pub use preferences::{
    UpdatePrefs, apply_hidden_preference, load_hidden_clients, load_update_prefs, preferences_path,
    preferences_path_in, save_hidden_clients, save_update_prefs, scope_preferences_to_home,
    set_clients_hidden, show_all_clients,
};
pub use scanner::{is_informational_diagnostic, scan};
pub use visibility::hide_clients;

#[cfg(test)]
pub(crate) use parser::{mcp_details, parse_mcp_config, parse_toml_mcps};
pub use util::now_rfc3339;
#[cfg(test)]
pub(crate) use util::stable_id;

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::{BTreeMap, BTreeSet};
    use std::fs::{self, create_dir_all, write};
    use std::path::{Path, PathBuf};
    use std::sync::atomic::Ordering;

    fn context(root: &Path) -> HostContext {
        HostContext {
            home: root.join("home"),
            cwd: root.join("workspace"),
            env: BTreeMap::from([(
                "XDG_CONFIG_HOME".into(),
                root.join("home/.config").display().to_string(),
            )]),
            os: "linux".into(),
            arch: "x86_64".into(),
        }
    }

    #[test]
    fn scans_skill_and_jsonc_mcp_without_exposing_secret_values() {
        let root = std::env::temp_dir().join(format!(
            "skills-mcp-test-{}",
            stable_id("tmp", &now_rfc3339())
        ));
        let _ = fs::remove_dir_all(&root);
        create_dir_all(root.join("home/.codex/skills/demo")).unwrap();
        create_dir_all(root.join("home/.config/opencode")).unwrap();
        create_dir_all(root.join("workspace")).unwrap();
        write(
            root.join("home/.codex/skills/demo/SKILL.md"),
            "---\nname: Demo\ndescription: A useful demo\n---\n# Details\n",
        )
        .unwrap();
        write(root.join("home/.config/opencode/opencode.jsonc"), "{ // comment\n  \"mcp\": {\"servers\": {\"demo\": {\"url\": \"https://user:secret@example.test/mcp?token=abc\", \"headers\": {\"Authorization\": \"secret\"}}}}\n}").unwrap();
        let mut options = ScanOptions::new(context(&root));
        options.workspaces = vec![root.join("workspace")];
        let snapshot = scan(options).unwrap();
        assert_eq!(snapshot.schema_version, 3);
        assert_eq!(snapshot.skills.len(), 1);
        assert_eq!(snapshot.mcps.len(), 1);
        let encoded = serde_json::to_string(&snapshot).unwrap();
        assert!(!encoded.contains("secret"));
        assert!(snapshot.mcps[0].endpoint.contains("[redacted]"));
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn detects_clients_from_sources_and_their_own_data_folders() {
        let root = std::env::temp_dir().join(format!(
            "skills-mcp-detect-{}",
            stable_id("tmp", &now_rfc3339())
        ));
        let _ = fs::remove_dir_all(&root);
        create_dir_all(root.join("home/.codex/skills/demo")).unwrap();
        create_dir_all(root.join("home/.agents/skills/shared")).unwrap();
        create_dir_all(root.join("workspace")).unwrap();
        write(
            root.join("home/.codex/skills/demo/SKILL.md"),
            "---\nname: demo\ndescription: d\n---\n",
        )
        .unwrap();
        write(
            root.join("home/.agents/skills/shared/SKILL.md"),
            "---\nname: shared\ndescription: d\n---\n",
        )
        .unwrap();
        let snapshot = scan(ScanOptions::new(context(&root))).unwrap();
        // The shared ~/.agents root is a location, never a client.
        assert_eq!(snapshot.scan.detected_clients, vec!["codex".to_string()]);
        // Grok Bot has no source of its own; its data folder identifies it.
        create_dir_all(root.join("home/.config/Grok Bot")).unwrap();
        let snapshot = scan(ScanOptions::new(context(&root))).unwrap();
        assert_eq!(snapshot.scan.detected_clients, vec!["codex", "grok-bot"]);
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn a_folder_of_distro_skills_does_not_make_a_client_installed() {
        let root = std::env::temp_dir().join(format!(
            "skills-mcp-distro-only-{}",
            stable_id("tmp", &now_rfc3339())
        ));
        let _ = fs::remove_dir_all(&root);
        let distro = root.join("omarchy/default/agents/skills/omarchy");
        create_dir_all(&distro).unwrap();
        write(
            distro.join("SKILL.md"),
            "---\nname: omarchy\ndescription: d\n---\n",
        )
        .unwrap();
        // Omarchy's migrations seed ~/.pi/agent/skills whether or not Pi is
        // installed.
        create_dir_all(root.join("home/.pi/agent/skills")).unwrap();
        std::os::unix::fs::symlink(&distro, root.join("home/.pi/agent/skills/omarchy")).unwrap();
        create_dir_all(root.join("workspace")).unwrap();
        let mut host = context(&root);
        host.env.insert(
            "OMARCHY_PATH".into(),
            root.join("omarchy").display().to_string(),
        );
        let snapshot = scan(ScanOptions::new(host.clone())).unwrap();
        assert_eq!(snapshot.skills.len(), 1);
        assert!(snapshot.scan.detected_clients.is_empty());
        // Pi writes sessions once it has run.
        create_dir_all(root.join("home/.pi/agent/sessions")).unwrap();
        let snapshot = scan(ScanOptions::new(host)).unwrap();
        assert_eq!(snapshot.scan.detected_clients, vec!["pi"]);
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn estimates_context_cost_from_frontmatter_and_whole_file() {
        let root = std::env::temp_dir().join(format!(
            "skills-mcp-cost-{}",
            stable_id("tmp", &now_rfc3339())
        ));
        let _ = fs::remove_dir_all(&root);
        create_dir_all(root.join("home/.codex/skills/cost")).unwrap();
        create_dir_all(root.join("workspace")).unwrap();
        // A folded multi-line description joins into "First line second line."
        let text = "---\nname: cost\ndescription: >\n  First line\n  second line.\n---\n# Body\n\nUse it well.\n";
        write(root.join("home/.codex/skills/cost/SKILL.md"), text).unwrap();
        let snapshot = scan(ScanOptions::new(context(&root))).unwrap();
        let cost = snapshot.skills[0].context_cost.as_ref().unwrap();
        // "cost" (4) + "First line second line." (23) = 27 chars -> 7 tokens.
        assert_eq!(cost.always_on_tokens, 7);
        assert_eq!(cost.full_tokens, (text.chars().count() as u64).div_ceil(4));
        assert_eq!(cost.method, "chars/4");
        let encoded = serde_json::to_value(&snapshot.skills[0]).unwrap();
        assert_eq!(encoded["contextCost"]["alwaysOnTokens"], 7);
        assert_eq!(ContextCostRecord::estimate("", "", "").full_tokens, 0);
        assert_eq!(ContextCostRecord::estimate("a", "", "abcde").full_tokens, 2);
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn checked_in_fixture_matches_portable_golden_expectations() {
        let repository = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let fixture_home = repository.join("../../fixtures/inventory/fake-home");
        let fixture_workspace = repository.join("../../fixtures/inventory/fake-workspace");
        let context = HostContext {
            home: fixture_home.clone(),
            cwd: fixture_workspace.clone(),
            env: BTreeMap::from([(
                "XDG_CONFIG_HOME".into(),
                fixture_home.join(".config").display().to_string(),
            )]),
            os: "linux".into(),
            arch: "test".into(),
        };
        let mut options = ScanOptions::new(context);
        options.workspaces = vec![fixture_workspace];
        let snapshot = scan(options).unwrap();
        assert_eq!(snapshot.schema_version, 3);
        assert!(
            snapshot
                .skills
                .iter()
                .any(|skill| skill.name == "Fixture Demo")
        );
        assert!(
            snapshot
                .skills
                .iter()
                .any(|skill| skill.name == "Workspace Demo")
        );
        assert!(
            snapshot
                .mcps
                .iter()
                .any(|mcp| mcp.name == "fixture" && mcp.transport == "stdio")
        );
        assert!(
            snapshot
                .mcps
                .iter()
                .any(|mcp| mcp.name == "fixture-http" && mcp.endpoint.contains("[redacted]"))
        );
        assert!(
            snapshot
                .plugins
                .iter()
                .any(|plugin| plugin.name == "fixture-plugin")
        );
        assert!(
            snapshot
                .marketplaces
                .iter()
                .any(|marketplace| marketplace.name == "fixture-marketplace")
        );
        let encoded = serde_json::to_string(&snapshot).unwrap();
        assert!(!encoded.contains("not-a-secret"));
    }

    #[test]
    fn file_limits_produce_partial_snapshot_and_actionable_diagnostic() {
        let root = std::env::temp_dir().join(format!(
            "skills-mcp-limit-{}",
            stable_id("tmp", &now_rfc3339())
        ));
        let _ = fs::remove_dir_all(&root);
        create_dir_all(root.join("workspace/.agents/skills/large")).unwrap();
        write(
            root.join("workspace/.agents/skills/large/SKILL.md"),
            "---\nname: Large\n---\nThis is larger than one byte.\n",
        )
        .unwrap();
        let mut options = ScanOptions::new(context(&root));
        options.include_global = false;
        options.workspaces = vec![root.join("workspace")];
        options.limits.max_file_bytes = 1;
        let snapshot = scan(options).unwrap();
        assert_eq!(snapshot.scan.status, "partial");
        assert!(
            snapshot
                .diagnostics
                .iter()
                .any(|diagnostic| diagnostic.code == "file-too-large")
        );
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn skills_lock_provenance_is_sanitized_and_joined_to_skills() {
        let root = std::env::temp_dir().join(format!(
            "skills-mcp-lock-{}",
            stable_id("tmp", &now_rfc3339())
        ));
        let _ = fs::remove_dir_all(&root);
        create_dir_all(root.join("home/.agents/skills/locked")).unwrap();
        create_dir_all(root.join("workspace")).unwrap();
        write(
            root.join("home/.agents/skills/locked/SKILL.md"),
            "---\nname: Locked\ndescription: A locked skill\n---\n",
        )
        .unwrap();
        write(
            root.join("home/.agents/skills/skills-lock.json"),
            r#"{"skills":{"Locked":{"source":"npm-token=secret","sourceUrl":"https://example.test/skill?token=secret","sourceType":"npm","ref":"v1","computedHash":"sha256:abc","skillPath":"locked/SKILL.md","plugin":"fixture"}}}"#,
        )
        .unwrap();

        let mut options = ScanOptions::new(context(&root));
        options.workspaces = vec![root.join("workspace")];
        let snapshot = scan(options).unwrap();
        let skill = snapshot
            .skills
            .iter()
            .find(|skill| skill.name == "Locked")
            .unwrap();
        let lock = skill.lockfile_provenance.as_ref().unwrap();
        assert_eq!(lock.source_type.as_deref(), Some("npm"));
        assert!(lock.source_url.as_deref().unwrap().contains("[redacted]"));
        let encoded = serde_json::to_string(&snapshot).unwrap();
        assert!(!encoded.contains("token=secret"));
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn vscode_marketplace_registrations_are_read_only_and_redacted() {
        let root = std::env::temp_dir().join(format!(
            "skills-mcp-marketplace-settings-{}",
            stable_id("tmp", &now_rfc3339())
        ));
        let _ = fs::remove_dir_all(&root);
        let settings = root.join("home/Library/Application Support/Code/User");
        create_dir_all(&settings).unwrap();
        create_dir_all(root.join("workspace")).unwrap();
        write(
            settings.join("settings.json"),
            r#"{"chat.plugins.marketplaces":["https://user:secret@example.test/catalog?token=secret"],"extraKnownMarketplaces":{"fixture":{"source":"github:example/fixture"}}}"#,
        )
        .unwrap();

        let mut context = context(&root);
        context.os = "macos".into();
        let mut options = ScanOptions::new(context);
        options.workspaces = vec![root.join("workspace")];
        let snapshot = scan(options).unwrap();
        assert!(snapshot.marketplaces.iter().any(|marketplace| {
            marketplace.name == "fixture"
                && marketplace.is_registered == Some(true)
                && marketplace.is_local == Some(false)
        }));
        assert!(snapshot.marketplaces.iter().any(|marketplace| {
            marketplace
                .source
                .as_deref()
                .is_some_and(|source| source.contains("[redacted]"))
        }));
        let encoded = serde_json::to_string(&snapshot).unwrap();
        assert!(!encoded.contains("token=secret"));
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn pre_cancelled_scan_does_not_read_sources() {
        let root = std::env::temp_dir().join("skills-mcp-cancel-test");
        let options = ScanOptions::new(context(&root));
        options.cancellation.store(true, Ordering::Relaxed);
        assert!(matches!(scan(options), Err(ScanError::Cancelled)));
    }

    #[test]
    fn parses_toml_nested_servers_as_single_entries() {
        let entries = parse_toml_mcps("[mcp_servers.demo]\ncommand = [\"node\", \"server.js\"]\n[mcp_servers.demo.env]\nTOKEN = \"secret\"\n").unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].0, "demo");
        assert_eq!(mcp_details("codex", true, &entries[0].1).transport, "stdio");
    }

    #[test]
    fn source_resolution_honors_xdg_and_copilot_lists() {
        let root = std::env::temp_dir().join("skills-mcp-resolution-test");
        let _ = fs::remove_dir_all(&root);
        create_dir_all(root.join("home/.config/opencode/skills")).unwrap();
        create_dir_all(root.join("one")).unwrap();
        create_dir_all(root.join("two")).unwrap();
        let mut c = context(&root);
        c.env.insert(
            "COPILOT_SKILLS_DIRS".into(),
            format!(
                "{},{}",
                root.join("one").display(),
                root.join("two").display()
            ),
        );
        let options = ScanOptions::new(c);
        let sources = discover_sources(&options);
        assert!(sources.iter().any(|s| s.path == root.join("one")));
        assert!(
            sources
                .iter()
                .any(|s| s.path.ends_with(".config/opencode/skills"))
        );
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn classifies_codex_system_skills_without_hiding_installer_skills() {
        let root = std::env::temp_dir().join(format!(
            "skills-mcp-codex-system-skills-{}",
            stable_id("tmp", &now_rfc3339())
        ));
        let _ = fs::remove_dir_all(&root);
        create_dir_all(root.join("home/.codex/skills/.system/openai-docs")).unwrap();
        create_dir_all(root.join("home/.codex/skills/user-skill")).unwrap();
        write(
            root.join("home/.codex/skills/.system/openai-docs/SKILL.md"),
            "---\nname: openai-docs\ndescription: Built-in documentation\n---\n",
        )
        .unwrap();
        write(
            root.join("home/.codex/skills/user-skill/SKILL.md"),
            "---\nname: User skill\ndescription: User-installed skill\n---\n",
        )
        .unwrap();

        let snapshot = scan(ScanOptions::new(context(&root))).unwrap();
        let system = snapshot
            .skills
            .iter()
            .find(|skill| skill.name == "openai-docs")
            .unwrap();
        let user = snapshot
            .skills
            .iter()
            .find(|skill| skill.name == "User skill")
            .unwrap();
        assert_eq!(system.origin, "system");
        assert_eq!(user.origin, "installer");

        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn source_resolution_honors_workspace_client_filters_and_authorized_skill_roots() {
        let root = std::env::temp_dir().join("skills-mcp-workspace-client-filter-test");
        let workspace = root.join("workspace");
        let authorized = root.join("authorized-cowork");
        let mut options = ScanOptions::new(context(&root));
        options.include_global = false;
        options.workspaces = vec![workspace.clone()];
        options
            .workspace_clients
            .insert(workspace.clone(), BTreeSet::from(["cursor".into()]));
        options.skill_roots = vec![authorized.clone()];
        create_dir_all(workspace.join(".cursor")).unwrap();
        write(workspace.join(".cursor/mcp.json"), "{}").unwrap();
        create_dir_all(authorized.join("skills")).unwrap();

        let sources = discover_sources(&options);
        assert!(sources.iter().any(|source| {
            source.client == "cursor" && source.path == workspace.join(".cursor/mcp.json")
        }));
        assert!(
            !sources
                .iter()
                .any(|source| { source.client == "codex" && source.scope == "workspace" })
        );
        assert!(sources.iter().any(|source| {
            source.client == "cowork"
                && source.origin == "authorized"
                && source.path == authorized.join("skills")
        }));
    }

    #[test]
    fn source_resolution_includes_macos_vscode_location() {
        let root = std::env::temp_dir().join("skills-mcp-macos-resolution-test");
        let _ = fs::remove_dir_all(&root);
        let mcp_path = root.join("home/Library/Application Support/Code/User/mcp.json");
        create_dir_all(mcp_path.parent().unwrap()).unwrap();
        write(&mcp_path, "{}").unwrap();
        let mut c = context(&root);
        c.os = "macos".into();
        let sources = discover_sources(&ScanOptions::new(c));
        assert!(sources.iter().any(|source| {
            source
                .path
                .ends_with("Library/Application Support/Code/User/mcp.json")
        }));
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn vscode_profile_mcp_sources_are_discovered_without_opening_configs() {
        let root = std::env::temp_dir().join("skills-mcp-profile-resolution-test");
        let _ = fs::remove_dir_all(&root);
        create_dir_all(root.join("home/.config/Code/User/profiles/Profile One")).unwrap();
        write(
            root.join("home/.config/Code/User/profiles/Profile One/mcp.json"),
            "{}",
        )
        .unwrap();
        let context = context(&root);
        let sources = discover_sources(&ScanOptions::new(context));
        assert!(
            sources
                .iter()
                .any(|source| source.path.ends_with("profiles/Profile One/mcp.json"))
        );
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn default_workspace_discovery_walks_to_git_root() {
        let root = std::env::temp_dir().join("skills-mcp-ancestor-resolution-test");
        let _ = fs::remove_dir_all(&root);
        create_dir_all(root.join("workspace/project/deep")).unwrap();
        create_dir_all(root.join("workspace/project/.git")).unwrap();
        create_dir_all(root.join("workspace/project/.codex/skills")).unwrap();
        create_dir_all(root.join("workspace/project/deep/.codex/skills")).unwrap();
        let mut c = context(&root);
        c.cwd = root.join("workspace/project/deep");
        let sources = discover_sources(&ScanOptions::new(c));
        assert!(
            sources
                .iter()
                .any(|source| source.path == root.join("workspace/project/.codex/skills"))
        );
        assert!(
            sources
                .iter()
                .any(|source| source.path == root.join("workspace/project/deep/.codex/skills"))
        );
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn missing_source_candidates_are_not_returned() {
        let root = std::env::temp_dir().join("skills-mcp-missing-source-test");
        let _ = fs::remove_dir_all(&root);
        create_dir_all(root.join("home")).unwrap();
        create_dir_all(root.join("workspace")).unwrap();
        let mut options = ScanOptions::new(context(&root));
        options.workspaces = vec![root.join("workspace")];

        let sources = discover_sources(&options);
        assert!(sources.iter().all(|source| source.path.exists()));
        assert!(!sources.iter().any(|source| source.client == "cowork"));
        assert!(!sources.iter().any(|source| source.client == "omarchy"));

        let snapshot = scan(options).unwrap();
        assert!(
            snapshot
                .sources
                .iter()
                .all(|source| source.status != "missing")
        );
        assert!(
            !snapshot
                .sources
                .iter()
                .any(|source| source.client == "cowork")
        );
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn shared_skill_roots_are_neutral_and_show_all_supported_clients() {
        let root = std::env::temp_dir().join("skills-mcp-shared-skill-test");
        let _ = fs::remove_dir_all(&root);
        create_dir_all(root.join("home/.agents/skills/unslop")).unwrap();
        create_dir_all(root.join("home/.cloud/skills/cloud")).unwrap();
        write(
            root.join("home/.agents/skills/unslop/SKILL.md"),
            "---\nname: unSlop\ndescription: Shared writing guidance\n---\n",
        )
        .unwrap();
        write(
            root.join("home/.cloud/skills/cloud/SKILL.md"),
            "---\nname: Cloud\ndescription: Shared cloud guidance\n---\n",
        )
        .unwrap();
        let snapshot = scan(ScanOptions::new(context(&root))).unwrap();
        let unslop = snapshot
            .skills
            .iter()
            .find(|skill| skill.name == "unSlop")
            .unwrap();
        assert_eq!(unslop.primary_client, "shared");
        assert_eq!(unslop.origin, "shared");
        assert_eq!(unslop.scope, "global");
        assert_eq!(unslop.workspace_name, None);
        assert!(snapshot.scan.workspaces.is_empty());
        assert_eq!(
            unslop.compatible_clients,
            vec![
                "amp",
                "claude",
                "codex",
                "copilot",
                "crush",
                "cursor",
                "factory-droid",
                "grok-build",
                "junie",
                "opencode",
                "vscode"
            ]
        );
        let identity = unslop.identity.as_ref().unwrap();
        assert_eq!(identity.native_client, None);
        assert_eq!(identity.discovered_by, vec!["shared"]);
        assert_eq!(identity.runtime_availability, "unobserved");
        assert!(
            snapshot
                .skills
                .iter()
                .all(|skill| skill.workspace_name.is_none())
        );
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn codex_home_override_covers_skills_and_plugin_cache() {
        let root = std::env::temp_dir().join("skills-mcp-codex-home-override-test");
        let _ = fs::remove_dir_all(&root);
        let custom_codex_home = root.join("custom-codex");
        let default_codex_home = root.join("home/.codex");
        create_dir_all(custom_codex_home.join("skills/custom")).unwrap();
        create_dir_all(
            custom_codex_home
                .join("plugins/cache/custom-marketplace/custom-plugin/1.0.0/.codex-plugin"),
        )
        .unwrap();
        create_dir_all(default_codex_home.join("skills/ignored")).unwrap();
        create_dir_all(
            default_codex_home
                .join("plugins/cache/ignored-marketplace/ignored-plugin/1.0.0/.codex-plugin"),
        )
        .unwrap();
        write(
            custom_codex_home.join("skills/custom/SKILL.md"),
            "---\nname: Custom Codex Skill\n---\n",
        )
        .unwrap();
        write(
            custom_codex_home.join(
                "plugins/cache/custom-marketplace/custom-plugin/1.0.0/.codex-plugin/plugin.json",
            ),
            r#"{"name":"custom-plugin","version":"1.0.0"}"#,
        )
        .unwrap();
        write(
            default_codex_home.join("skills/ignored/SKILL.md"),
            "---\nname: Ignored Codex Skill\n---\n",
        )
        .unwrap();
        write(
            default_codex_home.join(
                "plugins/cache/ignored-marketplace/ignored-plugin/1.0.0/.codex-plugin/plugin.json",
            ),
            r#"{"name":"ignored-plugin","version":"1.0.0"}"#,
        )
        .unwrap();

        let mut context = context(&root);
        context
            .env
            .insert("CODEX_HOME".into(), custom_codex_home.display().to_string());
        let options = ScanOptions::new(context);
        let sources = discover_sources(&options);
        assert!(sources.iter().any(|source| {
            source.client == "codex" && source.path == custom_codex_home.join("skills")
        }));
        assert!(!sources.iter().any(|source| {
            source.client == "codex" && source.path == default_codex_home.join("skills")
        }));

        let snapshot = scan(options).unwrap();
        assert!(
            snapshot
                .skills
                .iter()
                .any(|skill| skill.name == "Custom Codex Skill")
        );
        assert!(
            !snapshot
                .skills
                .iter()
                .any(|skill| skill.name == "Ignored Codex Skill")
        );
        assert_eq!(
            snapshot
                .plugins
                .iter()
                .filter(|plugin| plugin.name == "custom-plugin")
                .count(),
            1
        );
        assert!(
            !snapshot
                .plugins
                .iter()
                .any(|plugin| plugin.name == "ignored-plugin")
        );
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn plugin_and_marketplace_sources_redact_url_credentials() {
        let root = std::env::temp_dir().join("skills-mcp-source-redaction-test");
        let _ = fs::remove_dir_all(&root);
        let plugin_root = root.join("home/.codex/plugins/credential-plugin");
        create_dir_all(plugin_root.join(".codex-plugin")).unwrap();
        write(
            plugin_root.join(".codex-plugin/plugin.json"),
            r#"{"name":"credential-plugin","source":"https://user:password@example.test/plugin.git?token=secret"}"#,
        )
        .unwrap();
        let marketplace_root = root.join("home/.agents/plugins");
        create_dir_all(&marketplace_root).unwrap();
        write(
            marketplace_root.join("marketplace.json"),
            r#"{"name":"credential-marketplace","source":"https://user:password@example.test/catalog.git?token=secret","plugins":[]}"#,
        )
        .unwrap();

        let snapshot = scan(ScanOptions::new(context(&root))).unwrap();
        let plugin = snapshot
            .plugins
            .iter()
            .find(|plugin| plugin.name == "credential-plugin")
            .unwrap();
        let marketplace = snapshot
            .marketplaces
            .iter()
            .find(|marketplace| marketplace.name == "credential-marketplace")
            .unwrap();
        assert_eq!(
            plugin.source.as_deref(),
            Some("https://example.test/plugin.git?[redacted]")
        );
        assert_eq!(
            marketplace.source.as_deref(),
            Some("https://example.test/catalog.git?[redacted]")
        );
        let encoded = serde_json::to_string(&snapshot).unwrap();
        assert!(!encoded.contains("password"));
        assert!(!encoded.contains("secret"));
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn explicit_repository_keeps_workspace_name_for_shared_skills() {
        let root = std::env::temp_dir().join("skills-mcp-explicit-workspace-test");
        let _ = fs::remove_dir_all(&root);
        create_dir_all(root.join("home")).unwrap();
        create_dir_all(root.join("workspace/.git")).unwrap();
        create_dir_all(root.join("workspace/.agents/skills/shared")).unwrap();
        write(
            root.join("workspace/.agents/skills/shared/SKILL.md"),
            "---\nname: Shared Workspace\n---\n",
        )
        .unwrap();
        let mut options = ScanOptions::new(context(&root));
        options.include_global = false;
        options.workspaces = vec![root.join("workspace")];
        let snapshot = scan(options).unwrap();
        let skill = snapshot
            .skills
            .iter()
            .find(|skill| skill.name == "Shared Workspace")
            .unwrap();
        assert_eq!(skill.primary_client, "shared");
        assert_eq!(skill.scope, "workspace");
        assert_eq!(skill.workspace_name.as_deref(), Some("workspace"));
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn implicit_repository_chain_names_only_real_repository_roots() {
        let root = std::env::temp_dir().join("skills-mcp-implicit-repository-test");
        let _ = fs::remove_dir_all(&root);
        create_dir_all(root.join("home")).unwrap();
        create_dir_all(root.join("workspace/project/.git")).unwrap();
        create_dir_all(root.join("workspace/project/.agents/skills/repo-skill")).unwrap();
        write(
            root.join("workspace/project/.agents/skills/repo-skill/SKILL.md"),
            "---\nname: Repository Skill\n---\n",
        )
        .unwrap();
        let mut context = context(&root);
        context.cwd = root.join("workspace/project/nested");
        create_dir_all(&context.cwd).unwrap();
        let mut options = ScanOptions::new(context);
        options.include_global = false;
        let snapshot = scan(options).unwrap();
        let skill = snapshot
            .skills
            .iter()
            .find(|skill| skill.name == "Repository Skill")
            .unwrap();
        assert_eq!(skill.scope, "workspace");
        assert_eq!(skill.workspace_name.as_deref(), Some("project"));
        assert!(
            snapshot
                .scan
                .workspaces
                .iter()
                .any(|path| path.ends_with("/project"))
        );
        let _ = fs::remove_dir_all(root);
    }

    #[cfg(unix)]
    #[test]
    fn workspace_skill_symlink_cannot_escape_selected_root() {
        use std::os::unix::fs::symlink;
        let root = std::env::temp_dir().join(format!(
            "skills-mcp-symlink-{}",
            stable_id("tmp", &now_rfc3339())
        ));
        let _ = fs::remove_dir_all(&root);
        create_dir_all(root.join("home")).unwrap();
        create_dir_all(root.join("workspace/.agents")).unwrap();
        create_dir_all(root.join("outside/escape")).unwrap();
        write(
            root.join("outside/escape/SKILL.md"),
            "---\nname: Escape\n---\n",
        )
        .unwrap();
        symlink(root.join("outside"), root.join("workspace/.agents/skills")).unwrap();
        let context = context(&root);
        let mut options = ScanOptions::new(context);
        options.include_global = false;
        options.workspaces = vec![root.join("workspace")];
        let snapshot = scan(options).unwrap();
        assert!(snapshot.skills.is_empty());
        assert!(
            snapshot
                .diagnostics
                .iter()
                .any(|diagnostic| diagnostic.code == "workspace-symlink-escape")
        );
        let _ = fs::remove_dir_all(root);
    }

    #[cfg(unix)]
    #[test]
    fn global_symlink_aliases_preserve_distinct_skill_occurrences() {
        use std::os::unix::fs::symlink;
        let root = std::env::temp_dir().join(format!(
            "skills-mcp-alias-{}",
            stable_id("tmp", &now_rfc3339())
        ));
        let _ = fs::remove_dir_all(&root);
        create_dir_all(root.join("home/.agents/skills/primary")).unwrap();
        create_dir_all(root.join("workspace")).unwrap();
        write(
            root.join("home/.agents/skills/primary/SKILL.md"),
            "---\nname: Shared\n---\n",
        )
        .unwrap();
        symlink(
            root.join("home/.agents/skills/primary"),
            root.join("home/.agents/skills/alias"),
        )
        .unwrap();
        let mut options = ScanOptions::new(context(&root));
        options.workspaces = vec![root.join("workspace")];
        let snapshot = scan(options).unwrap();
        let occurrences: Vec<_> = snapshot
            .skills
            .iter()
            .filter(|skill| skill.name == "Shared")
            .collect();
        assert_eq!(occurrences.len(), 2);
        assert_ne!(occurrences[0].id, occurrences[1].id);
        assert!(occurrences.iter().any(|skill| skill.is_symlink));
        assert_eq!(occurrences[0].canonical_path, occurrences[1].canonical_path);
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn exact_skill_copies_share_a_per_scan_content_identity() {
        let root = std::env::temp_dir().join(format!(
            "skills-mcp-copy-{}",
            stable_id("tmp", &now_rfc3339())
        ));
        let _ = fs::remove_dir_all(&root);
        for directory in [".claude/skills/copy", ".codex/skills/copy"] {
            create_dir_all(root.join("home").join(directory)).unwrap();
            write(
                root.join("home").join(directory).join("SKILL.md"),
                "---\nname: Exact Copy\ndescription: Same bytes\n---\n# Guidance\n",
            )
            .unwrap();
        }
        let snapshot = scan(ScanOptions::new(context(&root))).unwrap();
        let copies: Vec<_> = snapshot
            .skills
            .iter()
            .filter(|skill| skill.name == "Exact Copy")
            .collect();
        assert_eq!(copies.len(), 2);
        assert_eq!(copies[0].content_fingerprint, copies[1].content_fingerprint);
        assert!(copies[0].content_fingerprint.is_some());
        assert!(copies.iter().all(|skill| !skill.is_symlink));
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn discovers_codex_configured_and_runtime_marketplaces() {
        let root = std::env::temp_dir().join(format!(
            "skills-mcp-codex-marketplaces-{}",
            stable_id("tmp", &now_rfc3339())
        ));
        let _ = fs::remove_dir_all(&root);
        let configured = root.join("marketplaces/team-tools");
        create_dir_all(configured.join(".agents/plugins")).unwrap();
        write(
            configured.join(".agents/plugins/marketplace.json"),
            r#"{"name":"team-tools","plugins":[]}"#,
        )
        .unwrap();
        create_dir_all(root.join("home/.codex/.tmp/plugins/.agents/plugins")).unwrap();
        write(
            root.join("home/.codex/.tmp/plugins/.agents/plugins/marketplace.json"),
            r#"{"name":"openai-curated","plugins":[]}"#,
        )
        .unwrap();
        create_dir_all(
            root.join("home/.codex/.tmp/bundled-marketplaces/openai-bundled/.agents/plugins"),
        )
        .unwrap();
        write(
            root.join(
                "home/.codex/.tmp/bundled-marketplaces/openai-bundled/.agents/plugins/marketplace.json",
            ),
            r#"{"name":"openai-bundled","plugins":[]}"#,
        )
        .unwrap();
        create_dir_all(root.join("home/.codex/.tmp/marketplaces/codex-plugins/.agents/plugins"))
            .unwrap();
        write(
            root.join(
                "home/.codex/.tmp/marketplaces/codex-plugins/.agents/plugins/marketplace.json",
            ),
            r#"{"name":"codex-plugins","plugins":[]}"#,
        )
        .unwrap();
        create_dir_all(
            root.join("home/.codex/plugins/cache/test-marketplace/test-plugin/1.0.0/.codex-plugin"),
        )
        .unwrap();
        write(
            root.join(
                "home/.codex/plugins/cache/test-marketplace/test-plugin/1.0.0/.codex-plugin/plugin.json",
            ),
            r#"{"name":"test-plugin","version":"1.0.0"}"#,
        )
        .unwrap();
        create_dir_all(root.join(
            "home/.codex/plugins/cache/test-marketplace/test-plugin/1.0.0/skills/test-skill",
        ))
        .unwrap();
        write(
            root.join(
                "home/.codex/plugins/cache/test-marketplace/test-plugin/1.0.0/skills/test-skill/SKILL.md",
            ),
            "---\nname: Test plugin skill\ndescription: Skill bundled by the test plugin\n---\n",
        )
        .unwrap();
        write(
            root.join(
                "home/.codex/plugins/cache/test-marketplace/test-plugin/1.0.0/.mcp.json",
            ),
            r#"{"mcpServers":{"test-plugin-server":{"command":["node","server.js"],"env":{"TOKEN":"secret"}}}}"#,
        )
        .unwrap();
        create_dir_all(root.join("home/.codex")).unwrap();
        write(
            root.join("home/.codex/config.toml"),
            format!(
                "[marketplaces.team-tools]\nsource_type = \"local\"\nsource = \"{}\"\n\n[marketplaces.openai-bundled]\nsource_type = \"local\"\nsource = \"{}\"\n",
                configured.display(),
                root.join("home/.codex/.tmp/bundled-marketplaces/openai-bundled")
                    .display()
            ),
        )
        .unwrap();

        let snapshot = scan(ScanOptions::new(context(&root))).unwrap();
        let names: Vec<_> = snapshot
            .marketplaces
            .iter()
            .map(|marketplace| marketplace.name.as_str())
            .collect();
        assert!(names.contains(&"team-tools"));
        assert!(names.contains(&"openai-curated"));
        assert!(names.contains(&"codex-plugins"));
        assert_eq!(
            names
                .iter()
                .filter(|name| **name == "openai-bundled")
                .count(),
            1
        );
        let test_plugins: Vec<_> = snapshot
            .plugins
            .iter()
            .filter(|plugin| plugin.name == "test-plugin")
            .collect();
        assert_eq!(test_plugins.len(), 1);
        assert_eq!(test_plugins[0].origin, "plugin");
        assert!(
            snapshot
                .skills
                .iter()
                .any(|skill| skill.name == "Test plugin skill" && skill.origin == "plugin")
        );
        assert!(snapshot.mcps.iter().any(|mcp| {
            mcp.name == "test-plugin-server"
                && mcp.origin == "plugin"
                && mcp.endpoint == "node server.js"
        }));
        assert!(
            snapshot
                .marketplaces
                .iter()
                .all(|marketplace| marketplace.client == "codex")
        );
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn deduplicates_plugin_manifest_variants_and_excludes_marketplace_catalog_plugins() {
        let root = std::env::temp_dir().join(format!(
            "skills-mcp-plugin-provenance-{}",
            stable_id("tmp", &now_rfc3339())
        ));
        let _ = fs::remove_dir_all(&root);

        let installed =
            root.join("home/.claude/plugins/cache/example-marketplace/example-plugin/1.0.0");
        for manifest_dir in [".claude-plugin", ".cursor-plugin", ".plugin"] {
            create_dir_all(installed.join(manifest_dir)).unwrap();
            write(
                installed.join(manifest_dir).join("plugin.json"),
                r#"{"name":"example-plugin","version":"1.0.0"}"#,
            )
            .unwrap();
        }
        create_dir_all(installed.join("skills/example")).unwrap();
        write(
            installed.join("skills/example/SKILL.md"),
            "---\nname: Bundled example\ndescription: Installed plugin skill\n---\n",
        )
        .unwrap();
        write(
            installed.join(".mcp.json"),
            r#"{"mcpServers":{"example":{"command":["node","server.js"]}}}"#,
        )
        .unwrap();

        let marketplace_root = root.join("home/.claude/plugins/marketplaces/catalog");
        create_dir_all(marketplace_root.join(".claude-plugin")).unwrap();
        write(
            marketplace_root.join(".claude-plugin/marketplace.json"),
            r#"{"name":"catalog","plugins":[{"name":"catalog-plugin","source":"./plugins/catalog-plugin"}]}"#,
        )
        .unwrap();
        create_dir_all(marketplace_root.join("plugins/catalog-plugin/.claude-plugin")).unwrap();
        write(
            marketplace_root.join("plugins/catalog-plugin/.claude-plugin/plugin.json"),
            r#"{"name":"catalog-plugin","version":"1.0.0"}"#,
        )
        .unwrap();

        let codex_marketplace_root = root.join("home/.agents/plugins");
        create_dir_all(codex_marketplace_root.join("plugins/codex-catalog-plugin/.codex-plugin"))
            .unwrap();
        write(
            codex_marketplace_root.join("marketplace.json"),
            r#"{"name":"personal-catalog","plugins":[{"name":"codex-catalog-plugin","source":"./plugins/codex-catalog-plugin"}]}"#,
        )
        .unwrap();
        write(
            codex_marketplace_root.join("plugins/codex-catalog-plugin/.codex-plugin/plugin.json"),
            r#"{"name":"codex-catalog-plugin","version":"1.0.0"}"#,
        )
        .unwrap();

        let snapshot = scan(ScanOptions::new(context(&root))).unwrap();
        let installed_plugins: Vec<_> = snapshot
            .plugins
            .iter()
            .filter(|plugin| plugin.name == "example-plugin")
            .collect();
        assert_eq!(installed_plugins.len(), 1);
        assert!(installed_plugins[0].is_installed);
        assert_eq!(
            installed_plugins[0].marketplace_name.as_deref(),
            Some("example-marketplace")
        );
        assert!(!snapshot.plugins.iter().any(|plugin| {
            plugin.name == "catalog-plugin" || plugin.name == "codex-catalog-plugin"
        }));
        assert_eq!(
            snapshot
                .skills
                .iter()
                .filter(|skill| skill.name == "Bundled example")
                .count(),
            1
        );
        assert_eq!(
            snapshot
                .mcps
                .iter()
                .filter(|mcp| mcp.name == "example")
                .count(),
            1
        );
        assert!(
            snapshot
                .marketplaces
                .iter()
                .any(|marketplace| marketplace.name == "catalog")
        );

        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn classifies_symlinked_omarchy_skills_as_system_across_clients() {
        use std::os::unix::fs::symlink;

        let root = std::env::temp_dir().join(format!(
            "skills-mcp-omarchy-skill-aliases-{}",
            stable_id("tmp", &now_rfc3339())
        ));
        let _ = fs::remove_dir_all(&root);
        let omarchy_skill = root.join("omarchy/default/agents/skills/omarchy");
        create_dir_all(&omarchy_skill).unwrap();
        write(
            omarchy_skill.join("SKILL.md"),
            "---\nname: Omarchy\ndescription: System skill\n---\n",
        )
        .unwrap();
        for source in [
            "home/.agents/skills",
            "home/.codex/skills",
            "home/.claude/skills",
        ] {
            create_dir_all(root.join(source)).unwrap();
        }
        symlink(&omarchy_skill, root.join("home/.agents/skills/omarchy")).unwrap();
        symlink(&omarchy_skill, root.join("home/.codex/skills/omarchy")).unwrap();
        symlink(&omarchy_skill, root.join("home/.claude/skills/omarchy")).unwrap();

        let mut context = context(&root);
        context.env.insert(
            "OMARCHY_PATH".into(),
            root.join("omarchy").display().to_string(),
        );
        let snapshot = scan(ScanOptions::new(context)).unwrap();
        let aliases: Vec<_> = snapshot
            .skills
            .iter()
            .filter(|skill| skill.name == "Omarchy")
            .collect();
        assert_eq!(aliases.len(), 3);
        assert!(aliases.iter().all(|skill| skill.origin == "system"));
        assert!(aliases.iter().all(|skill| skill.is_symlink));

        let _ = fs::remove_dir_all(root);
    }
    /// A shared skill can be off for some readers and on for others; every
    /// reader with a documented switch is offered as a toggle.
    #[test]
    fn per_agent_switches_attribute_disables_and_offer_toggles() {
        let root = std::env::temp_dir().join(format!(
            "skills-mcp-toggles-{}",
            stable_id("tmp", &now_rfc3339())
        ));
        let _ = fs::remove_dir_all(&root);
        let home = root.join("home");
        create_dir_all(root.join("workspace")).unwrap();
        let dir = home.join(".agents/skills/shared-one");
        create_dir_all(&dir).unwrap();
        write(
            dir.join("SKILL.md"),
            "---\nname: shared-one\ndescription: d\n---\n",
        )
        .unwrap();
        let claude = home.join(".claude/skills/mine");
        create_dir_all(&claude).unwrap();
        write(
            claude.join("SKILL.md"),
            "---\nname: mine\ndescription: d\n---\n",
        )
        .unwrap();
        create_dir_all(home.join(".codex")).unwrap();
        write(
            home.join(".codex/config.toml"),
            format!(
                "[[skills.config]]\npath = \"{}\"\nenabled = false\n\n[mcp_servers.docs]\ncommand = \"docs\"\n",
                dir.join("SKILL.md").display()
            ),
        )
        .unwrap();
        create_dir_all(home.join(".config/crush")).unwrap();
        write(
            home.join(".config/crush/crush.json"),
            r#"{"options":{"disabled_skills":["shared-one"]}}"#,
        )
        .unwrap();
        write(
            home.join(".claude/settings.json"),
            r#"{"skillOverrides":{"mine":"off"}}"#,
        )
        .unwrap();
        create_dir_all(home.join(".qwen")).unwrap();
        write(
            home.join(".qwen/settings.json"),
            r#"{"mcpServers":{"q":{"command":"q"}},"mcp":{"excluded":["q"]}}"#,
        )
        .unwrap();

        let snapshot = scan(ScanOptions::new(context(&root))).unwrap();
        let control = |name: &str| {
            snapshot
                .skills
                .iter()
                .find(|s| s.name == name)
                .unwrap_or_else(|| panic!("missing skill {name}"))
                .control
                .clone()
                .unwrap()
        };
        let shared = control("shared-one");
        // Off for Codex and Crush, but Claude Code still loads it: Active.
        assert_eq!(shared.state, "active");
        assert_eq!(
            shared.disabled_for,
            Some(vec!["codex".to_owned(), "crush".to_owned()])
        );
        assert!(!shared.disabled_for_client("claude"));
        assert!(shared.disabled_for_client("codex"));
        let toggles = shared.toggle_for.unwrap();
        assert!(toggles.contains(&"codex".to_owned()) && toggles.contains(&"claude".to_owned()));
        assert!(!toggles.contains(&"cursor".to_owned()));

        let mine = control("mine");
        assert_eq!(mine.disabled_for, Some(vec!["claude".to_owned()]));
        assert!(mine.toggle_for.unwrap().contains(&"claude".to_owned()));

        let mcp = |name: &str| {
            snapshot
                .mcps
                .iter()
                .find(|m| m.name == name)
                .unwrap_or_else(|| panic!("missing server {name}"))
                .control
                .clone()
                .unwrap()
        };
        let docs = mcp("docs");
        assert_eq!(docs.state, "active");
        assert_eq!(docs.toggle_for, Some(vec!["codex".to_owned()]));
        let q = mcp("q");
        assert_eq!(q.state, "disabled");
        assert_eq!(q.disabled_for, Some(vec!["qwen-code".to_owned()]));
        assert_eq!(q.toggle_for, Some(vec!["qwen-code".to_owned()]));

        let _ = fs::remove_dir_all(root);
    }

    /// A skill disabled in one client's config stays loadable for the other
    /// clients that read its folder but never read that config.
    #[test]
    fn skill_disables_name_only_the_client_whose_config_holds_them() {
        let root = std::env::temp_dir().join(format!(
            "skills-mcp-disabled-for-{}",
            stable_id("tmp", &now_rfc3339())
        ));
        let _ = fs::remove_dir_all(&root);
        let home = root.join("home");
        create_dir_all(root.join("workspace")).unwrap();
        let skill = |dir: &str, name: &str| {
            let path = home.join(dir);
            create_dir_all(&path).unwrap();
            write(
                path.join("SKILL.md"),
                format!("---\nname: {name}\ndescription: {name} skill\n---\n"),
            )
            .unwrap();
        };
        skill(".codex/skills/pdf", "pdf");
        skill(".claude/skills/webapp-testing", "webapp-testing");
        skill(".claude/skills/kept", "kept");
        write(
            home.join(".codex/config.toml"),
            "[[skills.config]]\nname = \"pdf\"\nenabled = false\n",
        )
        .unwrap();
        write(
            home.join(".claude/settings.json"),
            r#"{"permissions":{"deny":["Skill(webapp-testing)"]}}"#,
        )
        .unwrap();

        let snapshot = scan(ScanOptions::new(context(&root))).unwrap();
        let find = |name: &str| {
            snapshot
                .skills
                .iter()
                .find(|s| s.name == name)
                .unwrap_or_else(|| panic!("missing skill {name}"))
                .control
                .clone()
                .unwrap()
        };
        let pdf = find("pdf");
        assert_eq!(pdf.state, "disabled");
        assert_eq!(pdf.disabled_for.as_deref(), Some(&["codex".to_owned()][..]));
        assert!(pdf.disabled_for_client("codex"));
        assert!(!pdf.disabled_for_client("cursor"));
        assert!(!pdf.disabled_for_client("copilot"));

        let webapp = find("webapp-testing");
        assert_eq!(webapp.state, "disabled");
        assert_eq!(
            webapp.disabled_for.as_deref(),
            Some(&["claude".to_owned()][..])
        );
        assert!(webapp.disabled_for_client("claude"));
        assert!(!webapp.disabled_for_client("cursor"));

        let kept = find("kept");
        assert_eq!(kept.state, "active");
        assert_eq!(kept.disabled_for, None);
        assert!(!kept.disabled_for_client("claude"));

        // Older snapshots carry no attribution: the disable reaches everyone.
        let legacy: ControlRecord = serde_json::from_value(serde_json::json!({
            "installedBy": "user", "state": "disabled", "canDisable": "yes", "canRemove": "yes"
        }))
        .unwrap();
        assert!(legacy.disabled_for_client("cursor"));
        let json = serde_json::to_value(&kept).unwrap();
        assert!(json.get("disabledFor").is_none(), "omitted unless disabled");

        let _ = fs::remove_dir_all(root);
    }

    /// The demo machine's pstack: installed but turned off in Claude Code,
    /// installed in Cursor. Cursor reads only the Cursor copy; the Claude
    /// copy must not show up for Cursor as a disabled rival.
    #[test]
    fn disabled_claude_plugin_is_not_read_by_cursor_when_cursor_has_its_own_copy() {
        let root = std::env::temp_dir().join(format!(
            "skills-mcp-pstack-{}",
            stable_id("tmp", &now_rfc3339())
        ));
        let _ = fs::remove_dir_all(&root);
        let home = root.join("home");
        create_dir_all(root.join("workspace")).unwrap();
        let skill = |dir: &str, name: &str| {
            let path = home.join(dir);
            create_dir_all(&path).unwrap();
            write(
                path.join("SKILL.md"),
                format!("---\nname: {name}\ndescription: {name} skill\n---\n"),
            )
            .unwrap();
        };
        let manifest = |dir: &str, folder: &str, body: &str| {
            let path = home.join(dir).join(folder);
            create_dir_all(&path).unwrap();
            write(path.join("plugin.json"), body).unwrap();
        };
        let pstack = ".claude/plugins/cache/cursor-plugins/pstack/0.15.51";
        manifest(pstack, ".claude-plugin", r#"{"name":"pstack"}"#);
        skill(&format!("{pstack}/skills/poteto-mode"), "poteto-mode");
        let sp = ".claude/plugins/cache/official/superpowers/7.0.2";
        manifest(sp, ".claude-plugin", r#"{"name":"superpowers"}"#);
        skill(&format!("{sp}/skills/brainstorming"), "brainstorming");
        write(
            home.join(".claude/plugins/installed_plugins.json"),
            format!(
                "{{\"version\":2,\"plugins\":{{\"pstack@cursor-plugins\":[{{\"scope\":\"user\",\"installPath\":\"{}\"}}],\"superpowers@official\":[{{\"scope\":\"user\",\"installPath\":\"{}\"}}]}}}}",
                home.join(pstack).display(),
                home.join(sp).display()
            ),
        )
        .unwrap();
        write(
            home.join(".claude/settings.json"),
            r#"{"enabledPlugins":{"pstack@cursor-plugins":false,"superpowers@official":true}}"#,
        )
        .unwrap();
        manifest(
            ".cursor/plugins/pstack",
            ".cursor-plugin",
            r#"{"name":"pstack","skills":"./skills/"}"#,
        );
        skill(".cursor/plugins/pstack/skills/poteto-mode", "poteto-mode");

        let snapshot = scan(ScanOptions::new(context(&root))).unwrap();
        let find = |name: &str, client: &str| {
            snapshot
                .skills
                .iter()
                .find(|s| s.name == name && s.primary_client == client)
                .unwrap_or_else(|| panic!("missing {client} skill {name}"))
                .clone()
        };
        let reads = |s: &SkillRecord, c: &str| s.compatible_clients.iter().any(|x| x == c);

        let claude_copy = find("poteto-mode", "claude");
        assert_eq!(claude_copy.control.as_ref().unwrap().state, "disabled");
        assert!(reads(&claude_copy, "claude"));
        assert!(!reads(&claude_copy, "cursor"));

        let cursor_copy = find("poteto-mode", "cursor");
        assert_eq!(cursor_copy.control.as_ref().unwrap().state, "active");
        assert!(reads(&cursor_copy, "cursor"));

        // An enabled Claude plugin is still imported by Cursor.
        assert!(reads(&find("brainstorming", "claude"), "cursor"));

        // Exactly one poteto-mode reaches Cursor, and it loads.
        let for_cursor: Vec<_> = snapshot
            .skills
            .iter()
            .filter(|s| s.name == "poteto-mode" && reads(s, "cursor"))
            .collect();
        assert_eq!(for_cursor.len(), 1);
        assert_eq!(for_cursor[0].primary_client, "cursor");

        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn control_separates_mine_from_harness_plugin_and_stale_evidence() {
        let root = std::env::temp_dir().join(format!(
            "skills-mcp-control-{}",
            stable_id("tmp", &now_rfc3339())
        ));
        let _ = fs::remove_dir_all(&root);
        let home = root.join("home");
        let skill = |dir: &str, name: &str| {
            let path = home.join(dir);
            create_dir_all(&path).unwrap();
            write(
                path.join("SKILL.md"),
                format!("---\nname: {name}\ndescription: {name} skill\n---\n"),
            )
            .unwrap();
        };
        let manifest = |dir: &str, folder: &str, name: &str| {
            let path = home.join(dir).join(folder);
            create_dir_all(&path).unwrap();
            write(path.join("plugin.json"), format!("{{\"name\":\"{name}\"}}")).unwrap();
        };
        create_dir_all(root.join("workspace")).unwrap();
        // Claude: user skill, a deleted skill in .trash, an account-synced skill.
        skill(".claude/skills/mine", "mine");
        skill(".claude/skills/.trash/123/old", "old");
        skill(".claude/skills/synced/account/synced-one", "synced-one");
        skill(".claude/skills/synced/account/vendor-one", "vendor-one");
        write(
            home.join(".claude/skills/synced/account/manifest.json"),
            r#"{"skills":[{"name":"synced-one","source":"user"},{"name":"vendor-one","source":"anthropic-example"},{"name":"../escape","source":"anthropic"}]}"#,
        )
        .unwrap();
        skill(
            ".claude/skills/synced/account/.staging/1/tmp",
            "staging-copy",
        );
        // Claude plugins: one registered and enabled, one stale cache entry.
        let good = ".claude/plugins/cache/mkt/good/1.0.0";
        manifest(good, ".claude-plugin", "good");
        skill(&format!("{good}/skills/from-good"), "from-good");
        manifest(
            ".claude/plugins/cache/mkt/stale/1.0.0",
            ".claude-plugin",
            "stale",
        );
        skill(
            ".claude/plugins/cache/mkt/stale/1.0.0/skills/from-stale",
            "from-stale",
        );
        // A second cached version of the stale plugin folds into one record.
        manifest(
            ".claude/plugins/cache/mkt/stale/0.9.0",
            ".claude-plugin",
            "stale",
        );
        skill(
            ".claude/plugins/cache/mkt/stale/0.9.0/skills/from-stale",
            "from-stale",
        );
        // A `strict: false` language-server plugin: no plugin.json, only
        // its marketplace entry.
        let lsp = ".claude/plugins/cache/mkt/ts-lsp/1.0.0";
        create_dir_all(home.join(lsp)).unwrap();
        create_dir_all(home.join(".claude/plugins/marketplaces/mkt/.claude-plugin")).unwrap();
        write(
            home.join(".claude/plugins/marketplaces/mkt/.claude-plugin/marketplace.json"),
            r#"{"name":"mkt","plugins":[{"name":"ts-lsp","description":"TypeScript language server","strict":false,"lspServers":{"typescript":{"command":"typescript-language-server"}}}]}"#,
        )
        .unwrap();
        write(
            home.join(".claude/plugins/installed_plugins.json"),
            format!(
                "{{\"version\":2,\"plugins\":{{\"good@mkt\":[{{\"installPath\":\"{}\"}}],\"ts-lsp@mkt\":[{{\"installPath\":\"{}\",\"version\":\"1.0.0\"}}]}}}}",
                home.join(good).display(),
                home.join(lsp).display()
            ),
        )
        .unwrap();
        write(
            home.join(".claude/settings.json"),
            r#"{"enabledPlugins":{"good@mkt":false,"ts-lsp@mkt":true},"permissions":{"deny":["Skill(mine)"]}}"#,
        )
        .unwrap();
        // Codex: built-in skill, a user skill disabled by name, bundled and
        // cache-only plugins.
        skill(".codex/skills/.system/builtin", "builtin");
        skill(".codex/skills/personal", "personal");
        manifest(
            ".codex/plugins/cache/openai-bundled/bundled/1",
            ".codex-plugin",
            "bundled",
        );
        manifest(
            ".codex/plugins/cache/openai-curated-remote/remote/1",
            ".codex-plugin",
            "remote",
        );
        write(
            home.join(".codex/config.toml"),
            "[plugins.\"bundled@openai-bundled\"]\nenabled = true\n\n[[skills.config]]\nname = \"personal\"\nenabled = false\n",
        )
        .unwrap();

        let mut options = ScanOptions::new(context(&root));
        options.workspaces = vec![root.join("workspace")];
        let snapshot = scan(options).unwrap();
        let skill_control = |name: &str| {
            snapshot
                .skills
                .iter()
                .find(|skill| skill.name == name)
                .unwrap_or_else(|| panic!("missing skill {name}"))
                .control
                .clone()
                .unwrap()
        };
        let plugin = |name: &str| {
            snapshot
                .plugins
                .iter()
                .find(|plugin| plugin.name == name)
                .unwrap_or_else(|| panic!("missing plugin {name}"))
                .clone()
        };

        assert!(snapshot.skills.iter().all(|skill| skill.name != "old"));
        assert!(
            snapshot
                .skills
                .iter()
                .all(|skill| skill.name != "staging-copy")
        );

        let mine = skill_control("mine");
        assert_eq!(mine.installed_by, "user");
        assert_eq!(mine.state, "disabled");
        assert_eq!(mine.enabled, Some(false));
        assert_eq!(mine.can_disable, "yes");
        assert!(mine.how.unwrap().contains("skillOverrides[\"mine\"]"));

        assert_eq!(mine.group.as_deref(), Some("mine"));
        // Everything claude.ai syncs (the user's uploads and Anthropic's own
        // skills) comes from the account: its own group, not "built in".
        for name in ["synced-one", "vendor-one"] {
            let synced = skill_control(name);
            assert_eq!(
                (
                    synced.installed_by.as_str(),
                    synced.installer.as_deref(),
                    synced.group.as_deref()
                ),
                ("sync", Some("claude.ai"), Some("account")),
                "{name}"
            );
        }
        assert_eq!(skill_control("builtin").group.as_deref(), Some("harness"));
        assert_eq!(
            skill_control("from-stale").group.as_deref(),
            Some("inactive")
        );

        let good = plugin("good");
        assert!(good.is_installed);
        let good_control = good.control.unwrap();
        assert_eq!(good_control.state, "disabled");
        let from_good = skill_control("from-good");
        assert_eq!(from_good.installed_by, "plugin");
        assert_eq!(from_good.installer.as_deref(), Some("good"));
        assert_eq!(from_good.can_disable, "via-plugin");
        assert_eq!(from_good.state, "disabled");

        let stale = plugin("stale");
        assert!(!stale.is_installed);
        let stale_control = stale.control.unwrap();
        assert_eq!(stale_control.state, "inactive");
        assert!(stale_control.how.unwrap().starts_with("2 cached versions"));
        assert_eq!(skill_control("from-stale").state, "inactive");
        let count = |name: &str| snapshot.plugins.iter().filter(|p| p.name == name).count();
        assert_eq!(count("stale"), 1, "old cached versions fold into one");
        assert_eq!(
            snapshot
                .skills
                .iter()
                .filter(|s| s.name == "from-stale")
                .count(),
            1
        );

        let lsp = plugin("ts-lsp");
        assert!(lsp.is_installed);
        assert_eq!(lsp.summary.as_deref(), Some("TypeScript language server"));
        assert_eq!(lsp.capabilities, vec!["LSP servers".to_owned()]);
        assert_eq!(lsp.control.unwrap().state, "active");
        assert_eq!(count("ts-lsp"), 1);

        let builtin = skill_control("builtin");
        assert_eq!(builtin.installed_by, "harness");
        assert_eq!(builtin.installer.as_deref(), Some("codex"));
        assert_eq!(builtin.can_remove, "no");

        let personal = skill_control("personal");
        assert_eq!(personal.installed_by, "user");
        assert_eq!(personal.state, "disabled");

        let bundled = plugin("bundled").control.unwrap();
        assert_eq!(bundled.installed_by, "harness");
        assert_eq!(bundled.state, "active");
        let remote = plugin("remote");
        assert!(!remote.is_installed);
        assert_eq!(remote.control.unwrap().state, "inactive");

        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn skills_cli_locks_mark_provenance_and_detect_edits() {
        let root = std::env::temp_dir().join(format!(
            "skills-mcp-locks-{}",
            stable_id("tmp", &now_rfc3339())
        ));
        let _ = fs::remove_dir_all(&root);
        let home = root.join("home");
        let workspace = root.join("workspace");
        let skill = |base: &Path, dir: &str, name: &str| {
            let path = base.join(dir);
            create_dir_all(&path).unwrap();
            write(
                path.join("SKILL.md"),
                format!("---\nname: {name}\ndescription: {name} skill\n---\n"),
            )
            .unwrap();
            path
        };
        // Global: installed by `npx skills add -g` into ~/.agents/skills and
        // linked into Claude; a same-named hand-made Codex skill is not.
        let global = skill(&home, ".agents/skills/from-cli", "from-cli");
        create_dir_all(home.join(".claude/skills")).unwrap();
        std::os::unix::fs::symlink(&global, home.join(".claude/skills/from-cli")).unwrap();
        skill(&home, ".codex/skills/hand-made", "hand-made");
        write(
            home.join(".agents/.skill-lock.json"),
            r#"{"version":3,"skills":{
              "from-cli":{"source":"acme/skills","sourceType":"github","sourceUrl":"https://github.com/acme/skills.git","ref":"main","commit":"0123456789abcdef","skillPath":"skills/from-cli/SKILL.md","skillFolderHash":"deadbeef","installedAt":"2026-11-02T09:15:00.000Z","updatedAt":"2026-12-01T18:40:12.345Z"},
              "hand-made":{"source":"acme/other","sourceType":"github","sourceUrl":"https://github.com/acme/other.git","skillFolderHash":"x","installedAt":"x","updatedAt":"x"}}}"#,
        )
        .unwrap();
        // Project lock v2: one untouched skill, one edited after install.
        let clean = skill(&workspace, ".agents/skills/clean", "clean");
        skill(&workspace, ".agents/skills/edited", "edited");
        let clean_hash = crate::skillhash::compute_skill_folder_hash(&clean).unwrap();
        write(
            workspace.join("skills-lock.json"),
            format!(
                r#"{{"version":2,"skills":{{"clean":{{"source":"acme/skills","sourceType":"github","computedHash":"{clean_hash}"}},"edited":{{"source":"acme/skills","sourceType":"github","computedHash":"{}"}}}}}}"#,
                "0".repeat(64)
            ),
        )
        .unwrap();
        // A broken lock in another workspace folder yields a diagnostic.
        skill(&workspace, ".claude/skills/broken-lock", "broken-lock");
        write(workspace.join(".claude/skills-lock.json"), "{ not json").unwrap();

        let mut options = ScanOptions::new(context(&root));
        options.workspaces = vec![workspace.clone()];
        let snapshot = scan(options).unwrap();
        let find = |name: &str, client: &str| {
            snapshot
                .skills
                .iter()
                .find(|s| s.name == name && s.primary_client == client)
                .unwrap_or_else(|| panic!("missing {name} for {client}"))
        };

        for client in ["shared", "claude"] {
            let record = find("from-cli", client);
            let lock = record.lockfile_provenance.as_ref().expect("global lock");
            assert_eq!(lock.lock_scope.as_deref(), Some("global"));
            assert_eq!(lock.lock_version, Some(3));
            assert_eq!(lock.commit.as_deref(), Some("0123456789abcdef"));
            assert_eq!(lock.content_hash, None, "tree SHA is not a content hash");
            assert_eq!(
                lock.installed_at.as_deref(),
                Some("2026-11-02T09:15:00.000Z")
            );
            assert_eq!(lock.updated_at.as_deref(), Some("2026-12-01T18:40:12.345Z"));
            let control = record.control.as_ref().unwrap();
            assert_eq!(control.installed_by, "skills-cli");
            assert!(
                control
                    .how
                    .as_deref()
                    .unwrap()
                    .contains("npx skills remove -g from-cli")
            );
        }
        assert!(find("hand-made", "codex").lockfile_provenance.is_none());

        let clean = find("clean", "shared").lockfile_provenance.clone().unwrap();
        assert_eq!(clean.lock_scope.as_deref(), Some("project"));
        assert_eq!(clean.hash_status.as_deref(), Some("match"));
        assert_eq!(clean.updated_at, None, "the project lock records no times");
        let edited = find("edited", "shared")
            .lockfile_provenance
            .clone()
            .unwrap();
        assert_eq!(edited.hash_status.as_deref(), Some("modified"));

        assert!(
            snapshot
                .diagnostics
                .iter()
                .any(|d| d.code == "skills.lock.invalid")
        );
        assert!(find("broken-lock", "claude").lockfile_provenance.is_none());

        // XDG_STATE_HOME set but holding no lock (the lock was written while
        // it was unset): the ~/.agents lock still applies.
        let mut xdg_context = context(&root);
        xdg_context.env.insert(
            "XDG_STATE_HOME".into(),
            root.join("home/.local/state").display().to_string(),
        );
        let snapshot = scan(ScanOptions::new(xdg_context)).unwrap();
        let shared = snapshot
            .skills
            .iter()
            .find(|s| s.name == "from-cli" && s.primary_client == "shared")
            .unwrap();
        assert_eq!(
            shared.control.as_ref().unwrap().installed_by,
            "skills-cli",
            "falls back to ~/.agents/.skill-lock.json"
        );
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn attribution_needs_evidence_of_who_put_a_skill_there() {
        let root = std::env::temp_dir().join(format!(
            "skills-mcp-attribution-{}",
            stable_id("tmp", &now_rfc3339())
        ));
        let _ = fs::remove_dir_all(&root);
        let home = root.join("home");
        let skill = |dir: &Path, name: &str| {
            create_dir_all(dir).unwrap();
            write(
                dir.join("SKILL.md"),
                format!("---\nname: {name}\ndescription: {name} skill\n---\n"),
            )
            .unwrap();
        };
        // Written by hand in a client's own folder: yours.
        skill(&home.join(".claude/skills/hand-written"), "hand-written");
        skill(&home.join(".codex/skills/codex-own"), "codex-own");
        // A real folder in the shared root with no lock entry: no evidence.
        skill(&home.join(".agents/skills/dropped"), "dropped");
        // Linked from a repo you own.
        let repo = home.join("src/my-skills/linked");
        skill(&repo, "linked");
        std::os::unix::fs::symlink(&repo, home.join(".claude/skills/linked")).unwrap();
        // Linked to the unexplained shared folder: as unknown as it is.
        std::os::unix::fs::symlink(
            home.join(".agents/skills/dropped"),
            home.join(".claude/skills/dropped-link"),
        )
        .unwrap();
        // A project skill is part of the project you opened.
        let workspace = root.join("workspace");
        skill(&workspace.join(".agents/skills/project"), "project");

        let mut options = ScanOptions::new(context(&root));
        options.workspaces = vec![workspace];
        let snapshot = scan(options).unwrap();
        let control = |name: &str, client: &str| {
            snapshot
                .skills
                .iter()
                .find(|s| s.name == name && s.primary_client == client)
                .unwrap_or_else(|| panic!("missing {name} for {client}"))
                .control
                .clone()
                .unwrap()
        };
        let owner = |name: &str, client: &str| {
            let c = control(name, client);
            (c.installed_by, c.group.unwrap_or_default())
        };
        let pair = |by: &str, group: &str| (by.to_owned(), group.to_owned());
        assert_eq!(owner("hand-written", "claude"), pair("user", "mine"));
        assert_eq!(owner("codex-own", "codex"), pair("user", "mine"));
        assert_eq!(owner("project", "shared"), pair("user", "mine"));
        assert_eq!(owner("dropped", "shared"), pair("unknown", "unknown"));
        assert_eq!(owner("dropped", "claude"), pair("unknown", "unknown"));
        let linked = control("linked", "claude");
        assert_eq!(linked.installed_by, "user");
        assert_eq!(
            linked.linked_from.as_deref(),
            Some("~/src/my-skills/linked")
        );
        assert_eq!(control("hand-written", "claude").linked_from, None);
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn linked_from_stays_short_behind_a_linked_home() {
        let root = std::env::temp_dir().join(format!(
            "skills-mcp-linked-home-{}",
            stable_id("tmp", &now_rfc3339())
        ));
        let _ = fs::remove_dir_all(&root);
        // `home` is a link to `var-home`, as with `/home` -> `/var/home`.
        let real = root.join("var-home");
        create_dir_all(real.join(".claude/skills/hand-written")).unwrap();
        write(
            real.join(".claude/skills/hand-written/SKILL.md"),
            "---\nname: hand-written\ndescription: d\n---\n",
        )
        .unwrap();
        // Only the SKILL.md is a link, and to a file not named SKILL.md.
        create_dir_all(real.join("notes")).unwrap();
        write(
            real.join("notes/review.md"),
            "---\nname: file-link\ndescription: d\n---\n",
        )
        .unwrap();
        create_dir_all(real.join(".claude/skills/file-link")).unwrap();
        std::os::unix::fs::symlink(
            real.join("notes/review.md"),
            real.join(".claude/skills/file-link/SKILL.md"),
        )
        .unwrap();
        std::os::unix::fs::symlink(&real, root.join("home")).unwrap();

        let snapshot = scan(ScanOptions::new(context(&root))).unwrap();
        let control = |name: &str| {
            snapshot
                .skills
                .iter()
                .find(|s| s.name == name && s.primary_client == "claude")
                .unwrap_or_else(|| panic!("missing {name}"))
                .control
                .clone()
                .unwrap()
        };
        // The home being a link does not make every skill "linked".
        let hand = control("hand-written");
        assert_eq!(
            (hand.installed_by.as_str(), hand.linked_from),
            ("user", None)
        );
        let file = control("file-link");
        assert_eq!(file.installed_by, "user");
        assert_eq!(file.linked_from.as_deref(), Some("~/notes/review.md"));
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn relative_home_override_is_made_absolute() {
        let context = HostContext::from_env_with_home(Some(Path::new("sandbox/home"))).unwrap();
        assert!(context.home.is_absolute());
        assert_eq!(context.home, context.cwd.join("sandbox/home"));
    }

    #[test]
    fn link_source_names_the_skill_folder_or_the_file() {
        use crate::control::link_source;
        assert_eq!(
            link_source(Path::new("/h/src/x/SKILL.md")),
            Path::new("/h/src/x")
        );
        assert_eq!(
            link_source(Path::new("/h/notes/review.md")),
            Path::new("/h/notes/review.md")
        );
    }

    #[test]
    fn home_override_drops_path_variables_outside_the_home() {
        let home = Path::new("/sandbox/home");
        let mut env: BTreeMap<String, String> = [
            ("XDG_CONFIG_HOME", "/real/.config"),
            ("XDG_STATE_HOME", "/sandbox/home/.local/state"),
            ("XDG_CACHE_HOME", "/real/.cache"),
            ("XDG_DATA_HOME", "relative/data"),
            ("CODEX_HOME", "/real/.codex"),
            ("COPILOT_SKILLS_DIRS", "/sandbox/home/a,/real/b"),
            ("PATH", "/usr/bin"),
            ("OMARCHY_PATH", "/real/.local/share/omarchy"),
        ]
        .into_iter()
        .map(|(k, v)| (k.to_owned(), v.to_owned()))
        .collect();
        isolate_env(&mut env, home, Path::new("/sandbox/home/work"));
        let kept: Vec<&str> = env.keys().map(String::as_str).collect();
        // A relative value resolves against the working directory, which is
        // inside the home here.
        assert_eq!(
            kept,
            ["OMARCHY_PATH", "PATH", "XDG_DATA_HOME", "XDG_STATE_HOME"]
        );
        for key in HOME_PATH_OVERRIDES {
            assert!(key.chars().all(|c| c.is_ascii_uppercase() || c == '_'));
        }
    }

    #[test]
    fn package_manager_link_targets_are_distro_provided() {
        use crate::control::system_link_owner;
        assert_eq!(
            system_link_owner(Path::new("/nix/store/abc-skills/x")),
            Some(Some("nix"))
        );
        assert_eq!(
            system_link_owner(Path::new("/usr/share/skills/x")),
            Some(None)
        );
        assert_eq!(system_link_owner(Path::new("/opt/vendor/x")), Some(None));
        assert_eq!(system_link_owner(Path::new("/home/me/src/x")), None);
        assert_eq!(system_link_owner(Path::new("/optional/x")), None);
    }

    #[test]
    fn new_client_registry_entries_scan_fixture_paths_and_redact_mcp_values() {
        let repository = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let fixture = repository.join("../../fixtures/inventory/new-clients");
        let home = fixture.join("fake-home");
        let workspace = fixture.join("fake-workspace");
        let context = HostContext {
            home: home.clone(),
            cwd: workspace.clone(),
            env: BTreeMap::from([(
                "XDG_CONFIG_HOME".into(),
                home.join(".config").display().to_string(),
            )]),
            os: "linux".into(),
            arch: "test".into(),
        };
        let mut options = ScanOptions::new(context);
        options.workspaces = vec![workspace];
        let snapshot = scan(options).unwrap();

        let skill_clients: BTreeSet<_> = snapshot
            .skills
            .iter()
            .map(|skill| skill.primary_client.as_str())
            .collect();
        assert!(skill_clients.contains("gemini-cli"));
        for client in ["pi", "windsurf", "grok-build", "kiro-cli"] {
            assert!(
                skill_clients.contains(client),
                "missing global skill for {client}"
            );
            assert!(
                snapshot
                    .skills
                    .iter()
                    .any(|skill| skill.primary_client == client && skill.scope == "workspace"),
                "missing workspace skill for {client}"
            );
            let control = snapshot
                .skills
                .iter()
                .find(|skill| skill.primary_client == client)
                .and_then(|skill| skill.control.as_ref())
                .unwrap();
            assert_eq!(control.installed_by, "user");
            assert_eq!(control.can_disable, "unknown");
        }
        let mcp_clients: BTreeSet<_> = snapshot
            .mcps
            .iter()
            .map(|mcp| mcp.client.as_str())
            .collect();
        for client in [
            "gemini-cli",
            "pi",
            "windsurf",
            "grok-build",
            "zed",
            "kiro-cli",
            "cline-cli",
        ] {
            assert!(
                mcp_clients.contains(client),
                "missing MCP source for {client}"
            );
        }
        for client in ["gemini-cli", "pi", "grok-build", "zed", "kiro-cli"] {
            assert!(
                snapshot
                    .mcps
                    .iter()
                    .any(|mcp| { mcp.client == client && mcp.scope == "workspace" }),
                "missing workspace MCP config for {client}"
            );
        }
        assert!(snapshot.mcps.iter().any(|mcp| mcp.name == "zed-fixture"));
        assert!(
            snapshot
                .mcps
                .iter()
                .any(|mcp| mcp.name == "zed-project-fixture")
        );
        let encoded = serde_json::to_string(&snapshot).unwrap();
        assert!(!encoded.contains("do-not-leak"));
        assert!(!encoded.contains("token=private"));
        assert!(encoded.contains("[redacted]"));
        assert!(snapshot.mcps.iter().all(|mcp| {
            mcp.control
                .as_ref()
                .is_some_and(|control| control.installed_by == "user")
        }));
    }

    fn mcp_shapes_snapshot() -> InventorySnapshot {
        let repository = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let fixture = repository.join("../../fixtures/inventory/mcp-shapes");
        let home = fixture.join("fake-home");
        let workspace = fixture.join("fake-workspace");
        let context = HostContext {
            home: home.clone(),
            cwd: workspace.clone(),
            env: BTreeMap::from([(
                "XDG_CONFIG_HOME".into(),
                home.join(".config").display().to_string(),
            )]),
            os: "linux".into(),
            arch: "test".into(),
        };
        let mut options = ScanOptions::new(context);
        options.workspaces = vec![workspace];
        scan(options).unwrap()
    }

    fn mcp<'a>(snapshot: &'a InventorySnapshot, client: &str, name: &str) -> &'a McpRecord {
        snapshot
            .mcps
            .iter()
            .find(|mcp| mcp.client == client && mcp.name == name)
            .unwrap_or_else(|| panic!("missing {client} MCP {name}"))
    }

    fn diagnostic<'a>(
        snapshot: &'a InventorySnapshot,
        client: &str,
        code: &str,
        needle: &str,
    ) -> &'a Diagnostic {
        snapshot
            .diagnostics
            .iter()
            .find(|d| {
                d.client.as_deref() == Some(client) && d.code == code && d.message.contains(needle)
            })
            .unwrap_or_else(|| panic!("missing {client} diagnostic {code} for {needle}"))
    }

    #[test]
    fn copilot_bare_map_project_config_is_read_and_bad_entries_are_reported() {
        let snapshot = mcp_shapes_snapshot();
        let local = mcp(&snapshot, "copilot", "bare-local");
        assert_eq!(
            (local.transport.as_str(), local.status.as_str()),
            ("stdio", "configured")
        );
        let http = mcp(&snapshot, "copilot", "bare-http");
        assert_eq!(
            (http.transport.as_str(), http.status.as_str()),
            ("http", "configured")
        );
        assert_eq!(http.endpoint, "https://example.test/mcp?[redacted]");
        let broken = diagnostic(&snapshot, "copilot", "mcp-invalid-entry", "bare-broken");
        assert_eq!(broken.severity, "error");
        assert!(broken.path.ends_with(".mcp.json"));
        // Claude Code reads only `mcpServers`, so the same file is reported
        // for Claude instead of silently yielding nothing.
        assert!(!snapshot.mcps.iter().any(|mcp| mcp.client == "claude"));
        diagnostic(&snapshot, "claude", "mcp-unrecognized-shape", "mcpServers");
        let encoded = serde_json::to_string(&snapshot).unwrap();
        assert!(!encoded.contains("fixture-secret"));
    }

    #[test]
    fn transport_type_and_field_combinations_are_validated() {
        let snapshot = mcp_shapes_snapshot();
        let sse = mcp(&snapshot, "copilot", "legacy-sse");
        assert_eq!(
            (sse.transport.as_str(), sse.status.as_str()),
            ("sse", "configured")
        );
        assert_eq!(mcp(&snapshot, "copilot", "url-as-local").status, "invalid");
        diagnostic(&snapshot, "copilot", "mcp-missing-command", "url-as-local");
        diagnostic(
            &snapshot,
            "copilot",
            "mcp-conflicting-fields",
            "url-as-local",
        );
        assert_eq!(mcp(&snapshot, "copilot", "empty-command").status, "invalid");
        diagnostic(&snapshot, "copilot", "mcp-invalid-command", "empty-command");
        let pigeon = mcp(&snapshot, "copilot", "carrier-pigeon");
        assert_eq!(
            (pigeon.transport.as_str(), pigeon.status.as_str()),
            ("unknown", "invalid")
        );
        diagnostic(
            &snapshot,
            "copilot",
            "mcp-unsupported-type",
            "carrier-pigeon",
        );
        assert_eq!(mcp(&snapshot, "copilot", "no-transport").status, "invalid");
        diagnostic(
            &snapshot,
            "copilot",
            "mcp-missing-transport",
            "no-transport",
        );
        // VS Code reads `servers`; `mcpServers` there is reported, not read.
        assert!(
            !snapshot
                .mcps
                .iter()
                .any(|mcp| mcp.name == "wrong-container")
        );
        diagnostic(&snapshot, "vscode", "mcp-unread-container", "`servers`");
        // Gemini CLI: `url` is SSE, `httpUrl` is Streamable HTTP, and the
        // `mcp.allowed` setting is not a server container.
        assert_eq!(mcp(&snapshot, "gemini-cli", "gemini-sse").transport, "sse");
        assert_eq!(
            mcp(&snapshot, "gemini-cli", "gemini-http").transport,
            "http"
        );
        assert!(!snapshot.mcps.iter().any(|mcp| mcp.name == "allowed"));
        assert!(
            !snapshot
                .diagnostics
                .iter()
                .any(|d| d.client.as_deref() == Some("gemini-cli"))
        );
        let ids: BTreeSet<_> = snapshot.diagnostics.iter().map(|d| &d.id).collect();
        assert_eq!(
            ids.len(),
            snapshot.diagnostics.len(),
            "diagnostic ids are unique"
        );
    }

    #[test]
    fn opencode_v2_servers_disabled_and_documented_types() {
        let snapshot = mcp_shapes_snapshot();
        let disabled = mcp(&snapshot, "opencode", "oc-disabled");
        assert_eq!(
            (disabled.transport.as_str(), disabled.status.as_str()),
            ("stdio", "disabled")
        );
        let remote = mcp(&snapshot, "opencode", "oc-remote");
        assert_eq!(
            (remote.transport.as_str(), remote.status.as_str()),
            ("http", "configured")
        );
        assert_eq!(
            mcp(&snapshot, "opencode", "oc-wrong-type").status,
            "invalid"
        );
        diagnostic(
            &snapshot,
            "opencode",
            "mcp-unsupported-type",
            "oc-wrong-type",
        );
        assert_eq!(
            mcp(&snapshot, "opencode", "oc-string-command").status,
            "invalid"
        );
        diagnostic(
            &snapshot,
            "opencode",
            "mcp-invalid-command",
            "oc-string-command",
        );
        assert_eq!(
            mcp(&snapshot, "opencode", "oc-missing-type").status,
            "invalid"
        );
        diagnostic(&snapshot, "opencode", "mcp-missing-type", "oc-missing-type");
    }

    #[test]
    fn client_specific_transport_inference() {
        let details = |client: &str, toml: bool, json: &str| {
            mcp_details(client, toml, &serde_json::from_str(json).unwrap())
        };
        // Claude Code reads an entry without `type` as stdio.
        let claude_url = details("claude", false, r#"{"url":"https://example.test/mcp"}"#);
        assert_eq!(claude_url.status, "invalid");
        assert_eq!(claude_url.issues[0].code, "mcp-missing-type");
        let claude_http = details(
            "claude",
            false,
            r#"{"type":"http","url":"https://example.test/mcp"}"#,
        );
        assert_eq!(
            (claude_http.transport.as_str(), claude_http.status.as_str()),
            ("http", "configured")
        );
        assert!(claude_http.issues.is_empty());
        let claude_ws = details(
            "claude",
            false,
            r#"{"type":"ws","url":"wss://example.test/mcp"}"#,
        );
        assert_eq!(claude_ws.transport, "webSocket");
        let alias = details(
            "claude",
            false,
            r#"{"type":"streamable-http","url":"https://example.test/mcp"}"#,
        );
        assert_eq!(
            (alias.transport.as_str(), alias.status.as_str()),
            ("http", "configured")
        );
        let sdk = details("claude", false, r#"{"type":"sdk","name":"host"}"#);
        assert_eq!(
            (sdk.transport.as_str(), sdk.status.as_str()),
            ("unknown", "unknown")
        );
        assert_eq!(sdk.issues[0].code, "mcp-sdk-entry");
        // Clients without a published closed list still infer from fields.
        let cursor = details(
            "cursor",
            false,
            r#"{"url":"https://example.test/mcp","command":"x"}"#,
        );
        assert_eq!(
            (cursor.transport.as_str(), cursor.status.as_str()),
            ("unknown", "invalid")
        );
        assert_eq!(cursor.issues[0].code, "mcp-ambiguous-transport");
        let vscode = details("vscode", false, r#"{"command":"node"}"#);
        assert_eq!(
            (vscode.transport.as_str(), vscode.status.as_str()),
            ("stdio", "configured")
        );
        let bad_url = details("cursor", false, r#"{"url":42}"#);
        assert_eq!(bad_url.status, "invalid");
        assert_eq!(bad_url.issues[0].code, "mcp-invalid-url");
        // Codex config.toml has no `type`; `enabled = false` disables.
        let codex = details(
            "codex",
            true,
            r#"{"type":"sse","url":"https://example.test/mcp","enabled":false}"#,
        );
        assert_eq!(
            (codex.transport.as_str(), codex.status.as_str()),
            ("http", "disabled")
        );
        assert_eq!(codex.issues[0].code, "mcp-unexpected-field");
        let flag = details("cursor", false, r#"{"command":"x","disabled":"yes"}"#);
        assert_eq!(
            (flag.status.as_str(), flag.issues[0].code),
            ("configured", "mcp-invalid-flag")
        );
        // Zed extension-provided servers carry no command of their own.
        let zed = details("zed", false, r#"{"source":"extension","settings":{}}"#);
        assert_eq!((zed.status.as_str(), zed.issues.len()), ("unknown", 0));
        let zed_legacy = details(
            "zed",
            false,
            r#"{"command":{"path":"zed-mcp","args":["--stdio"],"env":{"TOKEN":"x"}}}"#,
        );
        assert_eq!(zed_legacy.endpoint, "zed-mcp --stdio");
        assert_eq!(zed_legacy.env_keys, vec!["TOKEN".to_owned()]);
        // Cline: URL-only is SSE; the CLI's nested `transport` form and the
        // legacy `transportType` key are read like the flat form.
        let cline_sse = details("cline-cli", false, r#"{"url":"https://example.test/sse"}"#);
        assert_eq!(
            (cline_sse.transport.as_str(), cline_sse.status.as_str()),
            ("sse", "configured")
        );
        let cline_nested = details(
            "cline-cli",
            false,
            r#"{"transport":{"type":"streamableHttp","url":"https://example.test/mcp"},"disabled":true}"#,
        );
        assert_eq!(
            (
                cline_nested.transport.as_str(),
                cline_nested.status.as_str()
            ),
            ("http", "disabled")
        );
        assert_eq!(cline_nested.endpoint, "https://example.test/mcp");
        let cline_stdio = details(
            "cline-cli",
            false,
            r#"{"transport":{"type":"stdio","command":"srv","args":["--x"]}}"#,
        );
        assert_eq!(
            (
                cline_stdio.transport.as_str(),
                cline_stdio.endpoint.as_str()
            ),
            ("stdio", "srv")
        );
        let cline_legacy = details(
            "cline-cli",
            false,
            r#"{"transportType":"streamableHttp","url":"https://example.test/mcp"}"#,
        );
        assert_eq!(cline_legacy.transport, "http");
    }

    #[test]
    fn unreadable_mcp_shapes_produce_issues_not_silent_drops() {
        let codex = Path::new("config.toml");
        let parsed = parse_mcp_config("codex", codex, "mcp_servers = 3\n").unwrap();
        assert_eq!(parsed.issues[0].code, "mcp-invalid-container");
        let parsed = parse_mcp_config("codex", codex, "[mcp_servers]\nbroken = 1\n").unwrap();
        assert_eq!(parsed.issues[0].code, "mcp-invalid-entry");
        assert_eq!(parsed.issues[0].entry.as_deref(), Some("broken"));
        let json = Path::new("mcp.json");
        let parsed = parse_mcp_config("cursor", json, "[]").unwrap();
        assert_eq!(parsed.issues[0].code, "mcp-invalid-root");
        let parsed = parse_mcp_config("cursor", json, r#"{"mcpServers":[]}"#).unwrap();
        assert_eq!(parsed.issues[0].code, "mcp-invalid-container");
        let parsed = parse_mcp_config(
            "opencode",
            Path::new("opencode.json"),
            r#"{"mcp":{"servers":[]}}"#,
        )
        .unwrap();
        assert_eq!(parsed.issues[0].code, "mcp-invalid-container");
        // General settings files without servers are normal, not a problem.
        let parsed =
            parse_mcp_config("claude", Path::new(".claude.json"), r#"{"theme":"dark"}"#).unwrap();
        assert!(parsed.entries.is_empty() && parsed.issues.is_empty());
        // Empty and VS Code `inputs`-only files are valid.
        assert!(
            parse_mcp_config("copilot", Path::new(".mcp.json"), "{}")
                .unwrap()
                .issues
                .is_empty()
        );
        assert!(
            parse_mcp_config("vscode", json, r#"{"inputs":[]}"#)
                .unwrap()
                .issues
                .is_empty()
        );
        // Copilot's user config documents only `mcpServers`.
        let parsed = parse_mcp_config(
            "copilot",
            Path::new("mcp-config.json"),
            r#"{"x":{"command":"y"}}"#,
        )
        .unwrap();
        assert!(parsed.entries.is_empty());
        assert_eq!(parsed.issues[0].code, "mcp-unrecognized-shape");
    }
}
