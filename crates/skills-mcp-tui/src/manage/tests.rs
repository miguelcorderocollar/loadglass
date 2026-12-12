use super::*;
use crate::fixture::{self, HOME};
use crate::model::{Page, rows_for_page};
use inventory_core::ControlRecord;
use serde_json::json;

fn row(name: &str, path: &str, installer: &str, scope: &str) -> Row {
    Row {
        kind: "skill".into(),
        name: name.into(),
        path: path.into(),
        owner: "mine".into(),
        lock_scope: scope.into(),
        control: Some(ControlRecord {
            installed_by: "skills-cli".into(),
            group: None,
            linked_from: None,
            installer: Some(installer.into()),
            state: "active".into(),
            enabled: None,
            can_disable: "yes".into(),
            can_remove: "yes".into(),
            how: None,
            config_path: None,
            plugin_id: None,
            disabled_for: None,
            manage_actions: Vec::new(),
            toggle_for: None,
        }),
        ..Row::default()
    }
}

fn mcp(installed_by: &str, client: &str, scope: &str, path: &str) -> Row {
    let mut row = row("github", path, "", "");
    row.kind = "mcp".into();
    row.client = client.into();
    row.scope = scope.into();
    if let Some(control) = row.control.as_mut() {
        control.installed_by = installed_by.into();
        control.installer = None;
    }
    row
}

/// The fixture with installed clients and their global skills folders:
/// `deploy` lives in `~/.agents/skills` (Codex) and is linked into
/// `~/.claude/skills` (`deploy_link_by` installed it).
fn snapshot_with(deploy_link_by: &str) -> InventorySnapshot {
    let mut value = fixture::snapshot_json("complete");
    value["scan"]["detectedClients"] = json!(["claude", "codex", "cursor", "opencode"]);
    value["scan"]["clientSkillDirs"] = json!({
        "claude": format!("{HOME}/.claude/skills"),
        "codex": format!("{HOME}/.codex/skills"),
        "cursor": format!("{HOME}/.cursor/skills"),
        "zed": format!("{HOME}/.zed/skills"),
    });
    value["skills"][1]["control"]["installedBy"] = json!(deploy_link_by);
    serde_json::from_value(value).expect("snapshot decodes")
}

fn deploy(snapshot: &InventorySnapshot) -> Row {
    rows_for_page(snapshot, Page::Skills)
        .into_iter()
        .find(|row| row.name == "deploy")
        .expect("deploy row")
}

fn strings(values: &[&str]) -> Vec<String> {
    values.iter().map(|value| (*value).to_owned()).collect()
}

#[test]
fn names_are_validated_with_a_folder_fallback() {
    assert!(is_safe_name("pdf-tools_2.1"));
    assert!(!is_safe_name("pdf tools"));
    assert!(!is_safe_name("$(rm -rf ~)"));
    assert!(!is_safe_name(&"a".repeat(101)));
    assert!(!is_safe_name(""));
    let spaced = row(
        "PDF Tools",
        "/h/.agents/skills/pdf-tools/SKILL.md",
        "skills",
        "",
    );
    assert_eq!(manage_name(&spaced).as_deref(), Some("pdf-tools"));
    let hostile = row("x; rm", "/h/.agents/skills/a b/SKILL.md", "skills", "");
    assert_eq!(manage_name(&hostile), None);
    assert!(!can_manage(&hostile));
}

#[test]
fn requests_add_global_only_for_global_locks() {
    let global = row(
        "pdf-tools",
        "/h/.agents/skills/pdf-tools/SKILL.md",
        "skills",
        "global",
    );
    assert_eq!(
        request(&global, ManageAction::Update).map(|r| r.args),
        Some(strings(&["skills", "update", "pdf-tools", "--global"]))
    );
    let project = row(
        "lint",
        "/w/.agents/skills/lint/SKILL.md",
        "skills",
        "project",
    );
    assert_eq!(
        request(&project, ManageAction::Remove).map(|r| r.args),
        Some(strings(&["skills", "remove", "lint"]))
    );
    let other = row("lint", "/w/.agents/skills/lint/SKILL.md", "omarchy", "");
    assert_eq!(request(&other, ManageAction::Update), None);
    let mut stale = global.clone();
    stale.owner = "inactive".into();
    assert!(!can_manage(&stale));
}

#[test]
fn free_text_is_validated_before_argv() {
    assert_eq!(validate_name("Name", "github").as_deref(), Ok("github"));
    for bad in [
        "", "-x", "--yes", "a b", "a\tb", "a\u{7}b", "..", "a/b", "ü",
    ] {
        assert!(validate_name("Name", bad).is_err(), "{bad:?}");
    }

    assert_eq!(
        validate_source("acme/skills", "/h").as_deref(),
        Ok("acme/skills")
    );
    assert_eq!(
        validate_source("https://github.com/acme/skills", "/h").as_deref(),
        Ok("https://github.com/acme/skills")
    );
    assert_eq!(
        validate_source("~/src/skills", "/home/me").as_deref(),
        Ok("/home/me/src/skills")
    );
    assert_eq!(
        validate_source("/opt/skills", "/h").as_deref(),
        Ok("/opt/skills")
    );
    for bad in [
        "",
        "-rf",
        "--global",
        "acme/ skills",
        "acme/skills\n",
        "https://user:pw@github.com/acme/skills",
        "https://token@github.com/a/b",
        "https://github.com/acme/skills?token=x",
        "https://github.com/acme/skills#x",
        "https://",
        "http://github.com/acme/skills",
        "git@github.com:acme/skills",
        "acme/skills/extra/not-here",
    ] {
        assert!(validate_source(bad, "/h").is_err(), "{bad:?}");
    }

    for good in [
        "https://mcp.example.test/mcp",
        "@acme/mcp-server",
        "@acme/mcp-server@1.2.3",
        "mcp-server@^1.0",
    ] {
        assert_eq!(validate_mcp_target(good).as_deref(), Ok(good));
    }
    for bad in [
        "",
        "-y",
        "https://k:s@mcp.example.test",
        "https://mcp.example.test/mcp?key=1",
        "npx evil",
        "Upper-Case",
        "@scope",
        "ftp://x",
        "pkg;rm",
    ] {
        assert!(validate_mcp_target(bad).is_err(), "{bad:?}");
    }
}

#[test]
fn global_requests_build_exact_argv() {
    assert_eq!(
        update_all_request().args,
        strings(&["skills", "update", "--global"])
    );
    assert_eq!(
        install_skill_request("acme/skills", &strings(&["claude", "codex"]), "/h")
            .expect("valid")
            .args,
        strings(&[
            "skills",
            "add",
            "acme/skills",
            "--global",
            "--agent",
            "claude",
            "--agent",
            "codex"
        ])
    );
    assert_eq!(
        add_mcp_request(
            "https://mcp.example.test/mcp",
            "example",
            &strings(&["cursor"])
        )
        .expect("valid")
        .args,
        strings(&[
            "mcp",
            "add",
            "https://mcp.example.test/mcp",
            "--name",
            "example",
            "--global",
            "--agent",
            "cursor"
        ])
    );
    assert_eq!(
        add_mcp_request("@acme/mcp", "", &[]).expect("valid").args,
        strings(&["mcp", "add", "@acme/mcp", "--global"])
    );
    assert!(add_mcp_request("@acme/mcp", "bad name", &[]).is_err());
    assert!(install_skill_request("acme/skills", &strings(&["--yes"]), "/h").is_err());
}

#[test]
fn mcp_remove_is_offered_only_for_servers_you_added() {
    let global = mcp("user", "claude", "global", "/h/.claude.json");
    assert!(can_remove_mcp(&global));
    assert_eq!(
        mcp_remove_request(&global, "/w").expect("removable").args,
        strings(&["mcp", "remove", "github", "--agent", "claude", "--global"])
    );
    assert_eq!(row_keys(&global), vec![("D", "remove")]);
    for by in ["plugin", "harness", "distro", "skills-cli"] {
        let row = mcp(by, "claude", "global", "/h/.claude.json");
        assert!(!can_remove_mcp(&row), "{by}");
        assert!(mcp_remove_request(&row, "/w").is_err(), "{by}");
        assert!(row_keys(&row).is_empty(), "{by}");
    }
    let unsupported = mcp("user", "omarchy", "global", "/h/x.json");
    assert!(mcp_remove_request(&unsupported, "/w").is_err());
    let project = mcp("user", "cursor", "project", "/w/app/.cursor/mcp.json");
    assert_eq!(
        mcp_remove_request(&project, "/w/app").expect("in cwd").args,
        strings(&["mcp", "remove", "github", "--agent", "cursor"])
    );
    assert!(
        mcp_remove_request(&project, "/w/other").is_err(),
        "another project's server is not removed from the wrong directory"
    );
}

#[test]
fn link_targets_are_installed_clients_with_a_skills_folder_that_do_not_read_it() {
    let snapshot = snapshot_with("distro");
    let deploy = deploy(&snapshot);
    // claude and codex read it; opencode has no skills folder; zed is not
    // installed.
    assert_eq!(link_targets(&deploy, &snapshot), strings(&["cursor"]));
    assert_eq!(
        link_request(&deploy, &snapshot, "cursor").map(|r| r.args),
        Some(strings(&["link", "deploy", "--to", "cursor"]))
    );
    assert_eq!(link_request(&deploy, &snapshot, "zed"), None);
    assert_eq!(link_request(&deploy, &snapshot, "claude"), None);

    let mut stale = deploy.clone();
    stale.owner = "inactive".into();
    assert!(link_targets(&stale, &snapshot).is_empty());
    let mut server = deploy.clone();
    server.kind = "mcp".into();
    assert!(link_targets(&server, &snapshot).is_empty());
}

#[test]
fn link_adds_from_when_copies_live_in_several_folders() {
    let mut value = fixture::snapshot_json("complete");
    value["scan"]["detectedClients"] = json!(["claude", "codex", "cursor"]);
    value["scan"]["clientSkillDirs"] = json!({"cursor": format!("{HOME}/.cursor/skills")});
    // A second, different `deploy` folder.
    value["skills"][1]["canonicalPath"] = json!(format!("{HOME}/.claude/skills/deploy/SKILL.md"));
    value["skills"][1]["contentFingerprint"] = json!("c-other");
    let snapshot: InventorySnapshot = serde_json::from_value(value).expect("decodes");
    let deploy = rows_for_page(&snapshot, Page::Skills)
        .into_iter()
        .find(|row| row.name == "deploy" && row.client == "codex")
        .expect("codex deploy");
    assert_eq!(
        link_request(&deploy, &snapshot, "cursor").map(|r| r.args),
        Some(strings(&[
            "link", "deploy", "--to", "cursor", "--from", "codex"
        ]))
    );
}

#[test]
fn unlink_is_offered_only_for_links_you_made_in_a_client_folder() {
    let distro = snapshot_with("distro");
    assert!(unlink_sources(&deploy(&distro), &distro).is_empty());

    let user = snapshot_with("user");
    let row = deploy(&user);
    assert_eq!(unlink_sources(&row, &user), strings(&["claude"]));
    assert_eq!(
        unlink_request(&row, &user, "claude").map(|r| r.args),
        Some(strings(&["unlink", "deploy", "--from", "claude"]))
    );
    assert_eq!(unlink_request(&row, &user, "codex"), None);

    // A link of unknown origin can be unlinked too, as in the CLI.
    let unknown = snapshot_with("unknown");
    assert_eq!(
        unlink_sources(&deploy(&unknown), &unknown),
        strings(&["claude"])
    );

    // A real folder (not a symlink) is never offered.
    let mut value = fixture::snapshot_json("complete");
    value["scan"]["clientSkillDirs"] = json!({"claude": format!("{HOME}/.claude/skills")});
    value["skills"][1]["control"]["installedBy"] = json!("user");
    value["skills"][1]["isSymlink"] = json!(false);
    let real: InventorySnapshot = serde_json::from_value(value).expect("decodes");
    assert!(unlink_sources(&deploy(&real), &real).is_empty());
}

#[test]
fn client_choices_are_installed_and_supported() {
    let snapshot = snapshot_with("distro");
    assert_eq!(
        client_choices(Some(&snapshot), Tool::Skills),
        strings(&["claude", "codex", "cursor", "opencode"])
    );
    assert!(client_choices(None, Tool::Skills).is_empty());
    let mut value = fixture::snapshot_json("complete");
    value["scan"]["detectedClients"] = json!(["claude-desktop", "crush"]);
    let other: InventorySnapshot = serde_json::from_value(value).expect("decodes");
    assert_eq!(
        client_choices(Some(&other), Tool::AddMcp),
        strings(&["claude-desktop"])
    );
    assert_eq!(
        client_choices(Some(&other), Tool::Skills),
        strings(&["crush"])
    );
}

fn plugin(client: &str, actions: &[&str], can: &str) -> Row {
    let mut row = row("superpowers", "/p", "", "");
    row.kind = "plugin".into();
    row.client = client.into();
    if let Some(control) = row.control.as_mut() {
        control.installed_by = "user".into();
        control.can_remove = can.into();
        control.can_disable = can.into();
        control.manage_actions = strings(actions);
    }
    row
}

#[test]
fn plugin_keys_follow_the_agents_commands() {
    let row = plugin("claude", &["remove", "disable"], "yes");
    assert_eq!(row_keys(&row), vec![("T", "disable"), ("D", "remove")]);
    let toggle = plugin_toggle_request(&row).unwrap();
    assert_eq!(
        toggle.args,
        strings(&["plugin", "disable", "superpowers", "--client", "claude"])
    );
    let remove = plugin_request(&row, "remove").unwrap();
    assert_eq!(remove.args[1], "remove");

    let off = plugin("claude", &["remove", "enable"], "yes");
    assert_eq!(plugin_toggle_request(&off).unwrap().args[1], "enable");
}

#[test]
fn plugins_without_a_command_get_no_keys() {
    let row = plugin("cursor", &[], "in-client");
    assert!(row_keys(&row).is_empty());
    let reason = plugin_request(&row, "remove").unwrap_err();
    assert!(
        reason.contains("Grok Build or Grok Bot has no command"),
        "{reason}"
    );
}

/// `deploy` switchable for Codex (on) and Claude Code (off in Claude's own
/// settings); Cursor also reads the Codex copy but has no switch.
fn toggle_snapshot() -> InventorySnapshot {
    let mut value = fixture::snapshot_json("complete");
    value["skills"][0]["compatibleClients"] = json!(["codex", "cursor"]);
    value["skills"][0]["control"]["toggleFor"] = json!(["codex"]);
    value["skills"][1]["control"]["toggleFor"] = json!(["claude"]);
    value["skills"][1]["control"]["state"] = json!("disabled");
    value["skills"][1]["control"]["disabledFor"] = json!(["claude"]);
    serde_json::from_value(value).expect("snapshot decodes")
}

fn mcp_row(snapshot: &InventorySnapshot, id: &str) -> Row {
    rows_for_page(snapshot, Page::Mcps)
        .into_iter()
        .find(|row| row.id == id)
        .expect("mcp row")
}

#[test]
fn toggle_entries_follow_toggle_for_and_disabled_for() {
    let snapshot = toggle_snapshot();
    let row = deploy(&snapshot);
    assert_eq!(
        toggle_targets(&row, &snapshot),
        vec![("claude".to_owned(), true), ("codex".to_owned(), false)]
    );
    assert_eq!(toggle_label("claude", true), "Turn on for Claude Code");
    assert_eq!(toggle_label("codex", false), "Turn off for Codex");
    let on = toggle_request(&row, &snapshot, "claude").expect("claude entry");
    assert_eq!(
        on.args,
        strings(&["skills", "enable", "deploy", "--client", "claude"])
    );
    assert_eq!(on.label, "Turn on deploy for Claude Code");
    let off = toggle_request(&row, &snapshot, "codex").expect("codex entry");
    assert_eq!(
        off.args,
        strings(&["skills", "disable", "deploy", "--client", "codex"])
    );
    // Readers without a documented switch get nothing, even when they read it.
    assert_eq!(toggle_request(&row, &snapshot, "cursor"), None);
    assert_eq!(toggle_request(&row, &snapshot, "zed"), None);
    let states = reader_states(&row, &snapshot);
    assert_eq!(states.get("cursor"), None);
    assert_eq!(states.get("claude"), Some(&ReaderState::Off));
    assert_eq!(states.get("codex"), Some(&ReaderState::On));
}

#[test]
fn a_disable_only_counts_for_the_clients_it_names() {
    let mut value = fixture::snapshot_json("complete");
    value["skills"][0]["compatibleClients"] = json!(["codex", "gemini-cli"]);
    value["skills"][0]["control"]["toggleFor"] = json!(["codex", "gemini-cli"]);
    value["skills"][0]["control"]["state"] = json!("disabled");
    value["skills"][0]["control"]["disabledFor"] = json!(["gemini-cli"]);
    let snapshot: InventorySnapshot = serde_json::from_value(value).expect("decodes");
    assert_eq!(
        toggle_targets(&deploy(&snapshot), &snapshot),
        vec![("codex".to_owned(), false), ("gemini-cli".to_owned(), true)]
    );
}

#[test]
fn no_toggle_for_means_no_entries() {
    let snapshot = fixture::snapshot("complete");
    let row = deploy(&snapshot);
    assert!(toggle_targets(&row, &snapshot).is_empty());
    assert!(reader_states(&row, &snapshot).is_empty());
    assert_eq!(toggle_request(&row, &snapshot, "codex"), None);
}

#[test]
fn plugin_contents_are_never_switchable_here() {
    // Even if a snapshot listed toggleFor on a plugin's server, its own
    // switch is the plugin's: the reader only shows as off via the plugin.
    let mut value = fixture::snapshot_json("complete");
    value["mcps"][0]["control"]["toggleFor"] = json!(["claude"]);
    let snapshot: InventorySnapshot = serde_json::from_value(value).expect("decodes");
    let row = mcp_row(&snapshot, "mcp:gh");
    assert!(toggle_targets(&row, &snapshot).is_empty());
    assert_eq!(toggle_request(&row, &snapshot, "claude"), None);
    assert_eq!(
        reader_states(&row, &snapshot).get("claude"),
        Some(&ReaderState::PluginOff)
    );
}

#[test]
fn mcp_toggles_add_file_only_when_the_client_has_several() {
    let mut value = fixture::snapshot_json("complete");
    let server = |id: &str, path: &str, state: &str| {
        json!({
            "id": id, "name": "docs", "client": "codex", "scope": "global",
            "status": "available", "transport": "stdio", "endpoint": "npx docs",
            "path": path, "environmentKeys": [], "headerKeys": [], "queryKeys": [],
            "hasSecretRisk": false, "origin": "native", "sourcePrecedence": 0, "fingerprint": id,
            "control": {"installedBy": "user", "state": state, "canDisable": "per-client",
                "canRemove": "yes", "toggleFor": ["codex"]},
        })
    };
    let global = format!("{HOME}/.codex/config.toml");
    let project = "/work/app/.codex/config.toml";
    value["mcps"] = json!([server("mcp:d1", &global, "active")]);
    let one: InventorySnapshot = serde_json::from_value(value.clone()).expect("decodes");
    let row = mcp_row(&one, "mcp:d1");
    assert_eq!(
        toggle_request(&row, &one, "codex").map(|r| r.args),
        Some(strings(&["mcp", "disable", "docs", "--client", "codex"]))
    );
    // An inactive copy does not count as another file.
    value["mcps"] = json!([
        server("mcp:d1", &global, "active"),
        server("mcp:d2", project, "inactive")
    ]);
    let stale: InventorySnapshot = serde_json::from_value(value.clone()).expect("decodes");
    assert_eq!(
        toggle_request(&mcp_row(&stale, "mcp:d1"), &stale, "codex").map(|r| r.args),
        Some(strings(&["mcp", "disable", "docs", "--client", "codex"]))
    );
    value["mcps"] = json!([
        server("mcp:d1", &global, "active"),
        server("mcp:d2", project, "disabled")
    ]);
    let two: InventorySnapshot = serde_json::from_value(value).expect("decodes");
    let request = toggle_request(&mcp_row(&two, "mcp:d2"), &two, "codex").expect("entry");
    assert_eq!(
        request.args,
        strings(&[
            "mcp", "enable", "docs", "--client", "codex", "--file", project
        ])
    );
    assert_eq!(request.label, "Turn on MCP docs for Codex");
    // Another client than the server's own is never offered.
    assert_eq!(
        toggle_request(&mcp_row(&two, "mcp:d2"), &two, "claude"),
        None
    );
}

#[test]
fn unsafe_names_get_no_toggle() {
    let mut value = fixture::snapshot_json("complete");
    value["mcps"][0]["name"] = json!("bad name");
    value["mcps"][0]["control"] = json!({"installedBy": "user", "state": "active",
        "canDisable": "per-client", "canRemove": "yes", "toggleFor": ["claude"]});
    let snapshot: InventorySnapshot = serde_json::from_value(value).expect("decodes");
    assert!(toggle_targets(&mcp_row(&snapshot, "mcp:gh"), &snapshot).is_empty());
}

#[test]
fn readers_that_are_not_installed_get_no_entry() {
    let mut value = fixture::snapshot_json("complete");
    value["scan"]["detectedClients"] = json!(["claude", "codex"]);
    value["skills"][0]["compatibleClients"] = json!(["codex", "crush"]);
    value["skills"][0]["control"]["toggleFor"] = json!(["codex", "crush"]);
    let snapshot: InventorySnapshot = serde_json::from_value(value).expect("decodes");
    let row = deploy(&snapshot);
    assert_eq!(
        toggle_targets(&row, &snapshot),
        vec![("codex".to_owned(), false)]
    );
    assert_eq!(toggle_request(&row, &snapshot, "crush"), None);
}

#[test]
fn a_real_folder_no_tool_owns_can_be_removed_from_its_agent() {
    // `deploy` is a real folder you placed; Claude Code links to it.
    let linked = snapshot_with("user");
    let row = deploy(&linked);
    let removals = copy_removals(&row, &linked);
    assert_eq!(removals.len(), 1);
    assert_eq!(removals[0].0, "codex");
    let refused = removals[0].1.clone().expect_err("a link points at it");
    assert!(refused.contains("Claude Code"), "{refused}");
    assert!(
        !remove_places(&row, &linked)
            .iter()
            .any(|(choice, _)| choice.starts_with("copy:"))
    );

    // Without the link it is moved to a backup with `remove --from`.
    let mut value = fixture::snapshot_json("complete");
    value["scan"]["detectedClients"] = json!(["claude", "codex"]);
    value["skills"].as_array_mut().expect("skills").remove(1);
    let alone: InventorySnapshot = serde_json::from_value(value).expect("decodes");
    let row = deploy(&alone);
    let places = remove_places(&row, &alone);
    assert!(
        places
            .iter()
            .any(|(choice, label)| choice == "copy:codex" && label.contains("backup")),
        "{places:?}"
    );
    assert_eq!(
        remove_place_request(&row, &alone, "copy:codex").map(|r| r.args),
        Some(strings(&[
            "skills", "remove", "deploy", "--from", "codex", "--global"
        ]))
    );

    // A copy a tool would put back is never offered.
    let mut value = fixture::snapshot_json("complete");
    value["skills"][0]["control"]["installedBy"] = json!("distro");
    let distro: InventorySnapshot = serde_json::from_value(value).expect("decodes");
    assert!(copy_removals(&deploy(&distro), &distro).is_empty());
}
