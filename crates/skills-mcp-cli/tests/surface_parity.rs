//! The desktop app scans in-process through `ScanOptions::standard`; the CLI
//! (and so the TUI and the Omarchy plugin) builds the same options from its
//! flags. Given the same home and workspace they must find the same things
//! (#77): a project-only agent such as Copilot (from a workspace `.mcp.json`)
//! once appeared in the CLI but not in the app.

use inventory_core::{HostContext, InventorySnapshot, ScanOptions, scan};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

/// A fresh scratch directory under the system temp dir, removed on drop.
struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("loadglass-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn demo(root: &Path) -> (PathBuf, PathBuf) {
    let home = root.join("home");
    let workspace = root.join("acme-web");
    fs::create_dir_all(home.join(".claude/skills/review")).unwrap();
    fs::write(
        home.join(".claude/skills/review/SKILL.md"),
        "---\nname: review\ndescription: Review code\n---\nBody\n",
    )
    .unwrap();
    fs::create_dir_all(&workspace).unwrap();
    fs::write(
        workspace.join(".mcp.json"),
        r#"{"mcpServers":{"docs":{"command":"docs-mcp"}}}"#,
    )
    .unwrap();
    (home, workspace)
}

/// What the desktop does: the shared builder, no CLI flags.
fn desktop(home: &Path, cwd: &Path, workspaces: &[PathBuf]) -> InventorySnapshot {
    let context = HostContext {
        home: home.to_path_buf(),
        cwd: cwd.to_path_buf(),
        env: BTreeMap::new(),
        os: "linux".into(),
        arch: "x86_64".into(),
    };
    scan(ScanOptions::standard(context, workspaces, true, 30_000)).unwrap()
}

fn cli(home: &Path, cwd: &Path, workspaces: &[PathBuf]) -> serde_json::Value {
    let mut command = Command::new(env!("CARGO_BIN_EXE_loadglass"));
    command
        .args([
            "scan",
            "--format",
            "json",
            "--progress",
            "off",
            "--include-system",
        ])
        .arg("--home")
        .arg(home)
        .current_dir(cwd)
        .env_clear()
        .env("HOME", home)
        .env("PATH", "/usr/bin:/bin");
    for workspace in workspaces {
        command.arg("--workspace").arg(workspace);
    }
    let output = command.output().unwrap();
    serde_json::from_slice(&output.stdout).unwrap()
}

fn ids(value: &serde_json::Value, key: &str) -> Vec<String> {
    let mut ids: Vec<String> = value[key]
        .as_array()
        .unwrap()
        .iter()
        .map(|item| item["id"].as_str().unwrap().to_string())
        .collect();
    ids.sort();
    ids
}

#[test]
fn desktop_and_cli_find_the_same_things_for_the_same_home_and_workspace() {
    let root = Scratch::new("parity-a");
    let (home, workspace) = demo(&root.0);
    let from_cli = cli(&home, &root.0, std::slice::from_ref(&workspace));
    let from_app =
        serde_json::to_value(desktop(&home, &root.0, std::slice::from_ref(&workspace))).unwrap();
    assert!(
        from_cli["scan"]["detectedClients"]
            .as_array()
            .unwrap()
            .iter()
            .any(|c| c == "copilot"),
        "the fixture must exercise a workspace-only agent"
    );
    assert_eq!(
        from_cli["scan"]["detectedClients"],
        from_app["scan"]["detectedClients"]
    );
    for key in ["skills", "mcps", "plugins", "sources"] {
        assert_eq!(ids(&from_cli, key), ids(&from_app, key), "{key}");
    }
}

#[test]
fn without_a_workspace_both_agree_and_miss_the_project_only_items() {
    let root = Scratch::new("parity-b");
    let (home, workspace) = demo(&root.0);
    let from_cli = cli(&home, &root.0, &[]);
    let from_app = serde_json::to_value(desktop(&home, &root.0, &[])).unwrap();
    assert_eq!(ids(&from_cli, "mcps"), ids(&from_app, "mcps"));
    let with = cli(&home, &root.0, &[workspace]);
    assert!(ids(&with, "mcps").len() > ids(&from_cli, "mcps").len());
}
