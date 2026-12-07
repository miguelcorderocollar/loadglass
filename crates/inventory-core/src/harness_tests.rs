//! Coverage for every main harness in the registry and for the hostile or
//! unusual inputs a real home directory contains. Every case must end in a
//! diagnostic or a clean skip: never a panic, and never a silently empty
//! result where the user has something to fix.

use crate::{HostContext, InventorySnapshot, ScanOptions, scan};
use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, create_dir_all, write};
use std::path::{Path, PathBuf};

struct TempRoot(PathBuf);

impl TempRoot {
    fn new(name: &str) -> Self {
        let root = std::env::temp_dir().join(format!(
            "skills-mcp-harness-{name}-{}-{}",
            std::process::id(),
            crate::stable_id("tmp", &crate::now_rfc3339())
        ));
        let _ = fs::remove_dir_all(&root);
        create_dir_all(root.join("home")).unwrap();
        create_dir_all(root.join("workspace")).unwrap();
        Self(root)
    }

    fn home(&self) -> PathBuf {
        self.0.join("home")
    }

    fn workspace(&self) -> PathBuf {
        self.0.join("workspace")
    }

    fn put(&self, relative: &str, bytes: impl AsRef<[u8]>) -> PathBuf {
        let path = self.0.join(relative);
        create_dir_all(path.parent().unwrap()).unwrap();
        write(&path, bytes).unwrap();
        path
    }

    fn options(&self, env: &[(&str, String)]) -> ScanOptions {
        let mut vars = BTreeMap::from([(
            "XDG_CONFIG_HOME".to_owned(),
            self.home().join(".config").display().to_string(),
        )]);
        for (key, value) in env {
            vars.insert((*key).to_owned(), value.clone());
        }
        let mut options = ScanOptions::new(HostContext {
            home: self.home(),
            cwd: self.workspace(),
            env: vars,
            os: "linux".into(),
            arch: "test".into(),
        });
        options.workspaces = vec![self.workspace()];
        options
    }

    fn scan(&self, env: &[(&str, String)]) -> InventorySnapshot {
        scan(self.options(env)).unwrap()
    }
}

impl Drop for TempRoot {
    fn drop(&mut self) {
        // Restore permissions so a chmod-000 fixture can be removed.
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            for entry in walk(&self.0) {
                let _ = fs::set_permissions(&entry, fs::Permissions::from_mode(0o755));
            }
        }
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[cfg(unix)]
fn walk(root: &Path) -> Vec<PathBuf> {
    let mut out = vec![root.to_path_buf()];
    if let Ok(entries) = fs::read_dir(root) {
        for entry in entries.flatten() {
            let path = entry.path();
            let is_dir = entry.file_type().is_ok_and(|kind| kind.is_dir());
            if is_dir {
                out.extend(walk(&path));
            } else {
                out.push(path);
            }
        }
    }
    out
}

fn codes(snapshot: &InventorySnapshot) -> Vec<&str> {
    snapshot
        .diagnostics
        .iter()
        .map(|diagnostic| diagnostic.code.as_str())
        .collect()
}

fn source_status<'a>(snapshot: &'a InventorySnapshot, path: &Path) -> Option<&'a str> {
    snapshot
        .sources
        .iter()
        .find(|source| source.path == path.display().to_string())
        .map(|source| source.status.as_str())
}

#[test]
fn main_harness_fixtures_scan_every_client_and_redact_values() {
    let repository = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let fixture = repository.join("../../fixtures/inventory/new-clients");
    let home = fixture.join("fake-home");
    let workspace = fixture.join("fake-workspace");
    let mut options = ScanOptions::new(HostContext {
        home: home.clone(),
        cwd: workspace.clone(),
        env: BTreeMap::from([(
            "XDG_CONFIG_HOME".into(),
            home.join(".config").display().to_string(),
        )]),
        os: "linux".into(),
        arch: "test".into(),
    });
    options.workspaces = vec![workspace];
    let snapshot = scan(options).unwrap();

    let mcp = |client: &str, scope: &str| {
        snapshot
            .mcps
            .iter()
            .filter(|mcp| mcp.client == client && mcp.scope == scope)
            .map(|mcp| mcp.name.as_str())
            .collect::<BTreeSet<_>>()
    };
    for (client, global, workspace) in [
        (
            "factory-droid",
            Some("factory-fixture"),
            Some("factory-project-fixture"),
        ),
        (
            "qwen-code",
            Some("qwen-fixture"),
            Some("qwen-project-fixture"),
        ),
        (
            "crush",
            Some("crush-fixture"),
            Some("crush-project-fixture"),
        ),
        ("amp", Some("amp-fixture"), Some("amp-project-fixture")),
        (
            "junie",
            Some("junie-fixture"),
            Some("junie-project-fixture"),
        ),
        (
            "kilo-code",
            Some("kilo-fixture"),
            Some("kilo-project-fixture"),
        ),
        (
            "antigravity",
            Some("antigravity-fixture"),
            Some("antigravity-project-fixture"),
        ),
        ("claude-desktop", Some("desktop-fixture"), None),
        ("roo-code", None, Some("roo-project-fixture")),
    ] {
        if let Some(name) = global {
            assert!(mcp(client, "global").contains(name), "{client} global MCP");
        }
        if let Some(name) = workspace {
            assert!(
                mcp(client, "workspace").contains(name),
                "{client} workspace MCP"
            );
        }
    }

    let skill = |client: &str, scope: &str, name: &str| {
        snapshot.skills.iter().any(|skill| {
            skill.primary_client == client && skill.scope == scope && skill.name == name
        })
    };
    for (client, scope, name) in [
        ("cline-cli", "global", "cline-demo"),
        ("cline-cli", "workspace", "cline-project"),
        ("cline-cli", "workspace", "cline-rules-project"),
        ("factory-droid", "global", "factory-demo"),
        ("factory-droid", "workspace", "factory-project"),
        ("qwen-code", "workspace", "qwen-project"),
        ("crush", "global", "crush-demo"),
        ("crush", "workspace", "crush-project"),
        ("amp", "global", "amp-demo"),
        ("junie", "global", "junie-demo"),
        ("junie", "workspace", "junie-project"),
        ("antigravity", "global", "antigravity-demo"),
        ("antigravity", "global", "antigravity-legacy"),
    ] {
        assert!(skill(client, scope, name), "{client} {scope} skill {name}");
    }
    let factory = snapshot
        .skills
        .iter()
        .find(|skill| skill.name == "factory-demo")
        .unwrap();
    assert_eq!(factory.compatible_clients, vec!["factory-droid"]);

    // Gemini CLI extensions are plugins whose manifest carries MCP servers.
    let extensions: BTreeSet<_> = snapshot
        .plugins
        .iter()
        .filter(|plugin| plugin.client == "gemini-cli")
        .map(|plugin| (plugin.name.as_str(), plugin.scope.as_str()))
        .collect();
    assert!(extensions.contains(&("demo-extension", "global")));
    assert!(extensions.contains(&("project-extension", "workspace")));
    let extension_mcp = snapshot
        .mcps
        .iter()
        .find(|mcp| mcp.name == "extension-fixture")
        .unwrap();
    assert_eq!(extension_mcp.client, "gemini-cli");
    assert_eq!(extension_mcp.environment_keys, vec!["API_TOKEN"]);

    let encoded = serde_json::to_string(&snapshot).unwrap();
    assert!(!encoded.contains("do-not-leak"));
    assert!(!encoded.contains("token=private"));
    assert!(
        snapshot.diagnostics.is_empty(),
        "valid fixtures must not produce diagnostics: {:?}",
        codes(&snapshot)
    );
}

#[test]
fn missing_and_empty_configs_are_clean_skips() {
    let root = TempRoot::new("empty");
    let empty = root.put("home/.factory/mcp.json", "");
    let bom_only = root.put("home/.junie/mcp/mcp.json", "\u{feff}\r\n");
    let snapshot = root.scan(&[]);
    assert!(snapshot.diagnostics.is_empty(), "{:?}", codes(&snapshot));
    assert!(snapshot.mcps.is_empty());
    assert_eq!(source_status(&snapshot, &empty), Some("present"));
    assert_eq!(source_status(&snapshot, &bom_only), Some("present"));
    // A client that is not installed leaves no source row at all.
    assert!(
        !snapshot
            .sources
            .iter()
            .any(|source| source.client == "qwen-code")
    );
}

#[test]
fn jsonc_with_bom_crlf_comments_and_trailing_commas_is_read() {
    let root = TempRoot::new("jsonc");
    root.put(
        "home/.config/amp/settings.jsonc",
        "\u{feff}{\r\n  // user comment\r\n  \"amp.mcpServers\": {\r\n    /* block */ \"crlf\": {\"command\": \"npx\", \"args\": [\"a\",],},\r\n  },\r\n}\r\n",
    );
    root.put(
        "home/.config/Claude/claude_desktop_config.json",
        "\u{feff}{\"mcpServers\":{\"bom\":{\"command\":\"bom-server\"}}}",
    );
    let snapshot = root.scan(&[]);
    assert!(snapshot.diagnostics.is_empty(), "{:?}", codes(&snapshot));
    let names: BTreeSet<_> = snapshot.mcps.iter().map(|mcp| mcp.name.as_str()).collect();
    assert_eq!(names, BTreeSet::from(["bom", "crlf"]));
}

#[test]
fn malformed_and_wrongly_shaped_configs_yield_diagnostics() {
    let root = TempRoot::new("malformed");
    let malformed = root.put("home/.factory/mcp.json", "{\"mcpServers\": {\"a\": ");
    let array_root = root.put("home/.junie/mcp/mcp.json", "[1, 2]");
    root.put(
        "home/.qwen/settings.json",
        "{\"mcpServers\": {\"ok\": {\"command\": \"ok\"}, \"bad\": \"npx bad\", \"nil\": null}}",
    );
    root.put(
        "home/.gemini/config/mcp_config.json",
        "{\"mcpServers\": []}",
    );
    let snapshot = root.scan(&[]);
    let codes = codes(&snapshot);
    assert!(codes.contains(&"invalid-mcp-config"), "{codes:?}");
    assert_eq!(source_status(&snapshot, &malformed), Some("invalid"));
    assert!(codes.contains(&"mcp-invalid-root"), "{codes:?}");
    assert!(codes.contains(&"mcp-invalid-container"), "{codes:?}");
    assert_eq!(
        codes
            .iter()
            .filter(|code| **code == "mcp-invalid-entry")
            .count(),
        2,
        "{codes:?}"
    );
    // The valid sibling entry survives its invalid neighbours.
    assert!(snapshot.mcps.iter().any(|mcp| mcp.name == "ok"));
    assert_eq!(snapshot.scan.status, "partial");
    assert_eq!(source_status(&snapshot, &array_root), Some("present"));
}

#[test]
fn duplicate_server_names_across_scopes_stay_distinct_records() {
    let root = TempRoot::new("duplicates");
    root.put(
        "home/.factory/mcp.json",
        "{\"mcpServers\":{\"same\":{\"command\":\"global\"}}}",
    );
    root.put(
        "workspace/.factory/mcp.json",
        "{\"mcpServers\":{\"same\":{\"command\":\"project\"}}}",
    );
    root.put(
        "home/.junie/mcp/mcp.json",
        "{\"mcpServers\":{\"same\":{\"command\":\"junie\"}}}",
    );
    let snapshot = root.scan(&[]);
    let same: Vec<_> = snapshot
        .mcps
        .iter()
        .filter(|mcp| mcp.name == "same")
        .map(|mcp| (mcp.client.as_str(), mcp.scope.as_str(), mcp.id.as_str()))
        .collect();
    assert_eq!(same.len(), 3, "{same:?}");
    let ids: BTreeSet<_> = same.iter().map(|(_, _, id)| *id).collect();
    assert_eq!(ids.len(), 3);
    let owners: BTreeSet<_> = same
        .iter()
        .map(|(client, scope, _)| (*client, *scope))
        .collect();
    assert_eq!(
        owners,
        BTreeSet::from([
            ("factory-droid", "global"),
            ("factory-droid", "workspace"),
            ("junie", "global"),
        ])
    );
}

#[test]
fn env_overrides_resolve_relative_paths_against_the_scan_cwd() {
    let root = TempRoot::new("env");
    root.put(
        "workspace/rel/cline.json",
        "{\"mcpServers\":{\"relative\":{\"command\":\"rel\"}}}",
    );
    root.put(
        "workspace/crush-config/crush.json",
        "{\"mcp\":{\"crush-env\":{\"type\":\"stdio\",\"command\":\"c\"}}}",
    );
    root.put(
        "alt-claude/skills/relocated/SKILL.md",
        "---\nname: relocated\ndescription: d\n---\n",
    );
    let snapshot = root.scan(&[
        ("CLINE_MCP_SETTINGS_PATH", "rel/cline.json".into()),
        ("CRUSH_GLOBAL_CONFIG", "crush-config".into()),
        (
            "CLAUDE_CONFIG_DIR",
            root.0.join("alt-claude").display().to_string(),
        ),
    ]);
    assert!(snapshot.diagnostics.is_empty(), "{:?}", codes(&snapshot));
    let relative = snapshot
        .mcps
        .iter()
        .find(|mcp| mcp.name == "relative")
        .unwrap();
    assert_eq!(relative.client, "cline-cli");
    assert_eq!(relative.origin, "authorized");
    assert!(Path::new(&relative.path).is_absolute());
    assert!(snapshot.mcps.iter().any(|mcp| mcp.name == "crush-env"));
    let relocated = snapshot
        .skills
        .iter()
        .find(|skill| skill.name == "relocated")
        .unwrap();
    assert_eq!(relocated.primary_client, "claude");

    // An override naming a path that does not exist is a clean skip.
    let snapshot = root.scan(&[
        ("CLINE_MCP_SETTINGS_PATH", "does/not/exist.json".into()),
        ("CRUSH_GLOBAL_CONFIG", "/nonexistent-crush-config".into()),
    ]);
    assert!(snapshot.diagnostics.is_empty(), "{:?}", codes(&snapshot));
    assert!(
        !snapshot
            .sources
            .iter()
            .any(|source| source.client == "cline-cli" || source.client == "crush")
    );
}

#[cfg(unix)]
#[test]
fn unreadable_config_reports_inaccessible() {
    use std::os::unix::fs::PermissionsExt;
    let root = TempRoot::new("unreadable");
    let path = root.put(
        "home/.factory/mcp.json",
        "{\"mcpServers\":{\"hidden\":{\"command\":\"x\"}}}",
    );
    fs::set_permissions(&path, fs::Permissions::from_mode(0o000)).unwrap();
    if fs::read(&path).is_ok() {
        // Running as root: permissions are not enforced, nothing to test.
        return;
    }
    let snapshot = root.scan(&[]);
    assert!(codes(&snapshot).contains(&"mcp-inaccessible"));
    assert_eq!(source_status(&snapshot, &path), Some("inaccessible"));
    assert!(snapshot.mcps.is_empty());
}

#[cfg(unix)]
#[test]
fn symlink_loops_in_skill_dirs_are_reported_without_hanging() {
    use std::os::unix::fs::symlink;
    let root = TempRoot::new("symlinks");
    root.put(
        "home/.factory/skills/real/SKILL.md",
        "---\nname: real\ndescription: d\n---\n",
    );
    let skills = root.home().join(".factory/skills");
    symlink(skills.join("loop-b"), skills.join("loop-a")).unwrap();
    symlink(skills.join("loop-a"), skills.join("loop-b")).unwrap();
    // A directory link back to its own ancestor is a cycle that resolves.
    symlink(&skills, skills.join("real/self")).unwrap();
    let snapshot = root.scan(&[]);
    let codes = codes(&snapshot);
    assert_eq!(
        codes
            .iter()
            .filter(|code| **code == "symlink-unresolved")
            .count(),
        2,
        "{codes:?}"
    );
    assert!(snapshot.skills.iter().any(|skill| skill.name == "real"));
}

#[test]
fn oversized_and_non_utf8_configs_yield_diagnostics() {
    let root = TempRoot::new("limits");
    let mut options = root.options(&[]);
    options.limits.max_file_bytes = 64;
    root.put(
        "home/.factory/mcp.json",
        format!(
            "{{\"mcpServers\":{{\"big\":{{\"command\":\"{}\"}}}}}}",
            "x".repeat(128)
        ),
    );
    let binary = root.put("home/.junie/mcp/mcp.json", [0x7b, 0xff, 0xfe, 0x7d]);
    let snapshot = scan(options).unwrap();
    let codes = codes(&snapshot);
    assert!(codes.contains(&"file-too-large"), "{codes:?}");
    assert!(codes.contains(&"invalid-mcp-config"), "{codes:?}");
    assert_eq!(source_status(&snapshot, &binary), Some("invalid"));
    assert!(snapshot.mcps.is_empty());
}
