//! The TUI's manage tests, case for case, on desktop records.

use super::*;
use crate::fixture::{self, HOME};
use crate::model::Inventory;
use serde_json::json;

fn row(name: &str, path: &str, installer: &str, scope: &str) -> Record {
    let mut row = Record::blank(Kind::Skill, name);
    row.path = path.into();
    row.owner = Owner::Mine;
    row.lock_scope = scope.into();
    row.installed_by = "skills-cli".into();
    row.installer = installer.into();
    row.state = "active".into();
    row
}

fn mcp(installed_by: &str, client: &str, scope: &str, path: &str) -> Record {
    let mut row = row("github", path, "", "");
    row.kind = Kind::Mcp;
    row.client = client.into();
    row.scope = scope.into();
    row.installed_by = installed_by.into();
    row.installer = String::new();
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

fn deploy(snapshot: &InventorySnapshot) -> Record {
    Inventory::from_snapshot(snapshot)
        .records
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
    stale.owner = Owner::Inactive;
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
    assert_eq!(check_request().args, strings(&["skills", "check"]));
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
    for by in ["plugin", "harness", "distro", "skills-cli"] {
        let row = mcp(by, "claude", "global", "/h/.claude.json");
        assert!(!can_remove_mcp(&row), "{by}");
        assert!(mcp_remove_request(&row, "/w").is_err(), "{by}");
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
    stale.owner = Owner::Inactive;
    assert!(link_targets(&stale, &snapshot).is_empty());
    let mut server = deploy.clone();
    server.kind = Kind::Mcp;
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
    let deploy = Inventory::from_snapshot(&snapshot)
        .records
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

fn plugin(client: &str, name: &str, actions: &[&str]) -> Record {
    let mut row = Record::blank(Kind::Plugin, name);
    row.client = client.into();
    row.owner = Owner::Mine;
    row.installed_by = "user".into();
    row.state = "active".into();
    row.can_disable = "yes".into();
    row.can_remove = "yes".into();
    row.manage_actions = strings(actions);
    row
}

#[test]
fn plugin_buttons_follow_the_agents_commands() {
    let claude = plugin("claude", "superpowers", &["remove", "disable"]);
    assert_eq!(plugin_actions(&claude), ["disable", "remove"]);
    let remove = plugin_request(&claude, "remove").expect("remove");
    assert_eq!(
        remove.args,
        strings(&["plugin", "remove", "superpowers", "--client", "claude"])
    );
    assert!(remove.destructive());
    let toggle = plugin_toggle_request(&claude).expect("toggle");
    assert_eq!(toggle.args[1], "disable");
    assert!(!toggle.destructive());
    assert!(plugin_request(&claude, "enable").is_none());

    let off = plugin("claude", "pstack", &["remove", "enable"]);
    assert_eq!(
        plugin_toggle_request(&off).expect("toggle").args[1],
        "enable"
    );

    // Nothing offered (Cursor), inactive, or unsafe names: no buttons.
    let mut cursor = plugin("cursor", "figma", &[]);
    cursor.can_remove = "in-client".into();
    assert!(plugin_actions(&cursor).is_empty());
    let mut stale = plugin("claude", "old", &["remove"]);
    stale.owner = Owner::Inactive;
    assert!(plugin_actions(&stale).is_empty());
    assert!(plugin_actions(&plugin("claude", "a b", &["remove"])).is_empty());
}

#[test]
fn unsupported_plugins_get_steps_not_buttons() {
    let mut cursor = plugin("cursor", "figma", &[]);
    cursor.can_remove = "in-client".into();
    cursor.can_disable = "in-client".into();
    let steps = plugin_steps(&cursor).expect("cursor steps");
    assert_eq!(steps.steps.len(), 3);
    assert!(steps.steps[1].contains("figma"), "{:?}", steps.steps);
    assert!(steps.hide_how);
    assert!(steps.title.contains("Grok Build or Grok Bot"));

    // Codex removes with a command but toggles only in /plugins.
    let codex = plugin("codex", "linear", &["remove"]);
    let steps = plugin_steps(&codex).expect("codex steps");
    assert!(steps.hide_how, "one card, not the How card and the steps");
    assert!(plugin_steps(&plugin("claude", "superpowers", &["remove", "disable"])).is_none());

    let mut figma = plugin("cursor", "figma", &[]);
    figma.child_skills = 7;
    figma.child_mcps = 1;
    let effect = plugin_remove_effect(&figma);
    assert!(
        effect.contains("figma") && effect.contains('7') && effect.contains('1'),
        "{effect}"
    );
    assert!(plugin_remove_effect(&plugin("claude", "lsp", &["remove"])).is_empty());
}

/// The fixture with per-agent switches: `deploy` (Codex's copy and the
/// Claude link) can be switched for both, and is off for Claude.
fn toggle_snapshot() -> InventorySnapshot {
    let mut value = fixture::snapshot_json("complete");
    value["scan"]["detectedClients"] = json!(["claude", "codex", "cursor"]);
    value["skills"][0]["compatibleClients"] = json!(["codex", "cursor"]);
    value["skills"][0]["control"]["toggleFor"] = json!(["codex"]);
    value["skills"][1]["control"]["toggleFor"] = json!(["claude"]);
    value["skills"][1]["control"]["state"] = json!("disabled");
    value["skills"][1]["control"]["disabledFor"] = json!(["claude"]);
    serde_json::from_value(value).expect("snapshot decodes")
}

#[test]
fn off_clients_name_only_agents_with_no_loaded_copy() {
    let snapshot = toggle_snapshot();
    let deploy = deploy(&snapshot);
    // Claude Code reads only its own link, which is off; Codex and Cursor
    // still load the Codex copy, so the record stays active for them.
    assert_eq!(off_clients(&deploy, &snapshot), vec!["claude".to_owned()]);
    let plain = fixture::snapshot("complete");
    assert!(off_clients(&self::deploy(&plain), &plain).is_empty());
}

#[test]
fn agent_switches_follow_toggle_for_and_disabled_for() {
    let snapshot = toggle_snapshot();
    let deploy = deploy(&snapshot);
    assert_eq!(
        agent_switch(&deploy, &snapshot, "codex"),
        Some(AgentSwitch::On)
    );
    assert_eq!(
        agent_switch(&deploy, &snapshot, "claude"),
        Some(AgentSwitch::Off)
    );
    // Cursor reads it but documents no switch: the chip stays plain.
    assert_eq!(agent_switch(&deploy, &snapshot, "cursor"), None);
    assert_eq!(
        toggle_request(&deploy, &snapshot, "codex").map(|r| r.args),
        Some(strings(&[
            "skills", "disable", "deploy", "--client", "codex"
        ]))
    );
    assert_eq!(
        toggle_request(&deploy, &snapshot, "claude").map(|r| r.args),
        Some(strings(&[
            "skills", "enable", "deploy", "--client", "claude"
        ]))
    );
    assert_eq!(toggle_request(&deploy, &snapshot, "cursor"), None);
}

#[test]
fn agent_switches_skip_inactive_copies_and_unsafe_names() {
    let mut value = fixture::snapshot_json("complete");
    value["skills"][0]["control"]["toggleFor"] = json!(["codex"]);
    value["skills"][0]["control"]["state"] = json!("inactive");
    let snapshot: InventorySnapshot = serde_json::from_value(value).expect("decodes");
    let deploy = deploy(&snapshot);
    assert_eq!(agent_switch(&deploy, &snapshot, "codex"), None);

    let snapshot = toggle_snapshot();
    let mut hostile = deploy.clone();
    hostile.name = "x; rm".into();
    hostile.path = "/h/a b/SKILL.md".into();
    let hostile_snapshot = snapshot.clone();
    assert_eq!(agent_switch(&hostile, &hostile_snapshot, "codex"), None);
    assert_eq!(toggle_request(&hostile, &hostile_snapshot, "codex"), None);
    // A client id that looks like an option never reaches argv.
    assert_eq!(toggle_request(&deploy, &snapshot, "--yes"), None);
}

#[test]
fn plugin_contents_are_off_via_their_plugin_and_never_toggled() {
    // The fixture's `github` server comes with a plugin that is off.
    let mut value = fixture::snapshot_json("complete");
    value["mcps"][0]["control"]["toggleFor"] = json!(null);
    let snapshot: InventorySnapshot = serde_json::from_value(value).expect("decodes");
    let server = Inventory::from_snapshot(&snapshot)
        .records
        .into_iter()
        .find(|row| row.kind == Kind::Mcp)
        .expect("server");
    assert_eq!(
        agent_switch(&server, &snapshot, "claude"),
        Some(AgentSwitch::OffViaPlugin)
    );
    assert_eq!(agent_switch(&server, &snapshot, "codex"), None);
    assert_eq!(toggle_request(&server, &snapshot, "claude"), None);
}

#[test]
fn mcp_toggles_add_file_only_when_the_agent_has_several_files() {
    let server = |id: &str, path: &str, disabled: bool| {
        json!({
            "id": id, "name": "docs", "client": "codex", "scope": "global",
            "status": if disabled { "disabled" } else { "available" },
            "transport": "stdio", "endpoint": "npx docs",
            "path": path, "environmentKeys": [], "headerKeys": [], "queryKeys": [],
            "hasSecretRisk": false, "origin": "native", "sourcePrecedence": 0, "fingerprint": id,
            "control": {
                "installedBy": "user", "state": if disabled { "disabled" } else { "active" },
                "canDisable": "yes", "canRemove": "yes", "toggleFor": ["codex"],
            },
        })
    };
    let mut value = fixture::snapshot_json("complete");
    value["mcps"] = json!([server("mcp:a", &format!("{HOME}/.codex/config.toml"), true)]);
    let one: InventorySnapshot = serde_json::from_value(value.clone()).expect("decodes");
    let row = Inventory::from_snapshot(&one)
        .records
        .into_iter()
        .find(|row| row.id == "mcp:a")
        .expect("server");
    assert_eq!(agent_switch(&row, &one, "codex"), Some(AgentSwitch::Off));
    assert_eq!(
        toggle_request(&row, &one, "codex").map(|r| r.args),
        Some(strings(&["mcp", "enable", "docs", "--client", "codex"]))
    );

    value["mcps"] = json!([
        server("mcp:a", &format!("{HOME}/.codex/config.toml"), false),
        server("mcp:b", "/w/app/.codex/config.toml", false),
    ]);
    let two: InventorySnapshot = serde_json::from_value(value).expect("decodes");
    let row = Inventory::from_snapshot(&two)
        .records
        .into_iter()
        .find(|row| row.id == "mcp:b")
        .expect("server");
    assert_eq!(
        toggle_request(&row, &two, "codex").map(|r| r.args),
        Some(strings(&[
            "mcp",
            "disable",
            "docs",
            "--client",
            "codex",
            "--file",
            "/w/app/.codex/config.toml"
        ]))
    );
}

#[test]
fn a_real_folder_no_tool_owns_can_be_removed_from_its_agent() {
    crate::i18n::set_language("en");
    // `deploy` is a real folder you placed; Claude Code links to it.
    let linked = snapshot_with("user");
    let removals = copy_removals(&deploy(&linked), &linked);
    assert_eq!(removals.len(), 1);
    assert_eq!(removals[0].from, "codex");
    assert_eq!(removals[0].folder, format!("{HOME}/.agents/skills/deploy"));
    let refused = removals[0]
        .request
        .clone()
        .expect_err("a link points at it");
    assert!(refused.contains("Claude Code"), "{refused}");

    // Without the link it is moved to a backup with `remove --from`.
    let mut value = fixture::snapshot_json("complete");
    value["scan"]["detectedClients"] = json!(["claude", "codex"]);
    value["skills"].as_array_mut().expect("skills").remove(1);
    let alone: InventorySnapshot = serde_json::from_value(value).expect("decodes");
    let removals = copy_removals(&deploy(&alone), &alone);
    assert_eq!(
        removals[0].request.clone().map(|r| r.args),
        Ok(strings(&[
            "skills", "remove", "deploy", "--from", "codex", "--global"
        ]))
    );
    assert_eq!(removals[0].readers, strings(&["codex"]));
    assert!(removals[0].request.as_ref().is_ok_and(|r| r.destructive()));

    // A copy a tool would put back is never offered.
    let mut value = fixture::snapshot_json("complete");
    value["skills"][0]["control"]["installedBy"] = json!("distro");
    let distro: InventorySnapshot = serde_json::from_value(value).expect("decodes");
    assert!(copy_removals(&deploy(&distro), &distro).is_empty());
}

/// Sheet and toast titles are translated sentences ("Update pdf-tools"),
/// never the raw lowercase description or an untranslated key.
#[test]
fn titles_are_capitalized_and_translated() {
    let global = row(
        "pdf-tools",
        "/h/.agents/skills/pdf-tools/SKILL.md",
        "skills",
        "global",
    );
    let titles = |language: &str| {
        crate::i18n::set_language(language);
        // (only "en" here: tests share the process-wide language)
        let mut out = vec![
            request(&global, ManageAction::Update)
                .expect("update")
                .label,
            request(&global, ManageAction::Remove)
                .expect("remove")
                .label,
            check_request().label,
            update_all_request().label,
            install_skill_request("acme/skills", &strings(&["claude"]), "/h")
                .expect("install")
                .label,
            add_mcp_request("https://mcp.example.test/mcp", "demo", &[])
                .expect("mcp")
                .label,
            mcp_remove_request(
                &mcp("user", "cursor", "global", "/h/.cursor/mcp.json"),
                "/w",
            )
            .expect("mcp remove")
            .label,
        ];
        let snapshot = snapshot_with("user");
        let deploy = deploy(&snapshot);
        out.extend(link_request(&deploy, &snapshot, "cursor").map(|r| r.label));
        out.extend(unlink_request(&deploy, &snapshot, "claude").map(|r| r.label));
        out
    };
    let english = titles("en");
    assert_eq!(english[0], "Update pdf-tools");
    assert_eq!(english[2], "Check skills for updates");
    assert_eq!(english[5], "Add MCP server demo");
    assert_eq!(english[6], "Remove github from Grok Build (Cursor)");
    assert_eq!(english.len(), 9, "{english:?}");
    for title in &english {
        assert!(
            title.starts_with(|c: char| c.is_uppercase()),
            "{title:?} is not capitalized"
        );
        assert!(!title.contains("manage."), "{title:?} is a raw key");
    }
    // Other languages: `every_key_the_source_uses_is_translated` checks
    // that each `manage.*Run` key used here exists in all 9 catalogs.
}
