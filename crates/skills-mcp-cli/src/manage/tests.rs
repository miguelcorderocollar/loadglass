use super::*;
use crate::args::{Cli, Command};
use clap::Parser;
use std::fs;

fn registry(root: &Path) -> Registry {
    Registry::from_sources(
        [
            ("claude", Some(root.join("claude/skills"))),
            ("codex", Some(root.join("codex/skills"))),
            ("vscode", None),
            ("cowork", None),
        ]
        .into_iter()
        .map(|(c, d)| (c.to_owned(), d)),
    )
}

fn temp_dir(label: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "smv-manage-{label}-{}-{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("temp dir");
    dir
}

fn snapshot(skills: serde_json::Value) -> InventorySnapshot {
    serde_json::from_value(serde_json::json!({
        "schemaVersion": 3,
        "producer": {"name":"skills-mcp","version":"0.1.0","os":"linux","arch":"x86_64"},
        "scan": {"status":"complete","startedAt":"","completedAt":"","cwd":"/tmp","workspaces":[],
                 "limits":{"maxFileBytes":1,"maxEntriesPerSource":1,"maxDepth":1,"timeoutMs":1},"scannedSources":0},
        "sources": [], "skills": skills, "mcps": [], "plugins": [], "marketplaces": [], "diagnostics": []
    }))
    .expect("snapshot")
}

fn skill(
    name: &str,
    path: &str,
    control: serde_json::Value,
    lock: Option<&str>,
) -> serde_json::Value {
    let mut value = serde_json::json!({
        "id": format!("skill-{name}-{path}"), "name": name, "summary": "s",
        "primaryClient": "codex", "compatibleClients": ["codex"], "scope": "global",
        "status": "available", "path": path, "canonicalPath": path, "isSymlink": false,
        "origin": "native", "sourcePrecedence": 100, "fingerprint": "f", "control": control
    });
    if let Some(scope) = lock {
        value["lockfileProvenance"] = serde_json::json!({"lockScope": scope, "source": "owner/repo", "lockfilePath": "/x/.skill-lock.json"});
    }
    value
}

fn control(installed_by: &str, installer: Option<&str>, how: Option<&str>) -> serde_json::Value {
    let mut value = serde_json::json!({
        "installedBy": installed_by, "state": "active", "canDisable": "yes", "canRemove": "yes"
    });
    if let Some(installer) = installer {
        value["installer"] = installer.into();
    }
    if let Some(how) = how {
        value["how"] = how.into();
    }
    value
}

fn action(args: &[&str]) -> ManageAction {
    let mut argv = vec!["loadglass", "manage"];
    argv.extend_from_slice(args);
    let Command::Manage(manage) = Cli::try_parse_from(argv).expect("parse").command else {
        panic!("expected manage");
    };
    manage.action
}

fn argv(plan: &Plan) -> Vec<&str> {
    plan.command
        .as_ref()
        .expect("command")
        .argv
        .iter()
        .map(String::as_str)
        .collect()
}

#[test]
fn names_are_validated_before_reaching_argv() {
    assert!(validate_name("skill", "web-design_1.0").is_ok());
    for bad in [
        "",
        "-rf",
        "--global",
        "a b",
        "a/b",
        "..",
        "x;rm",
        &"a".repeat(101),
    ] {
        assert!(
            validate_name("skill", bad).is_err(),
            "{bad:?} should be refused"
        );
    }
}

#[test]
fn clients_must_be_known_and_supported_by_the_tool() {
    let root = temp_dir("clients");
    let registry = registry(&root);
    assert_eq!(
        registry.agent_for("claude", Tool::Skills),
        Ok("claude-code")
    );
    assert_eq!(registry.agent_for("vscode", Tool::AddMcp), Ok("vscode"));
    let unknown = registry.agent_for("nope", Tool::Skills).unwrap_err();
    assert!(unknown.contains("unknown client `nope`") && unknown.contains("claude"));
    let unsupported = registry.agent_for("cowork", Tool::Skills).unwrap_err();
    assert!(unsupported.contains("has no skills CLI agent"));
    assert!(
        registry
            .agent_for("-a", Tool::Skills)
            .unwrap_err()
            .contains("starts with `-`")
    );
}

#[test]
fn sources_accept_owner_repo_https_and_existing_paths_only() {
    let root = temp_dir("sources");
    fs::create_dir_all(root.join("local-skill")).unwrap();
    assert_eq!(
        validate_source("vercel-labs/agent-skills", &root).unwrap(),
        "vercel-labs/agent-skills"
    );
    assert!(validate_source("https://github.com/o/r", &root).is_ok());
    let local = validate_source("local-skill", &root).unwrap();
    assert!(Path::new(&local).is_absolute() && local.ends_with("local-skill"));
    for bad in [
        "-g",
        "http://example.test/o/r",
        "https://user:pw@example.test/o/r",
        "https://example.test/o/r?token=x",
        "owner/repo/extra",
        "missing-dir",
        "git@github.com:o/r",
        "o/r with space",
    ] {
        assert!(
            validate_source(bad, &root).is_err(),
            "{bad:?} should be refused"
        );
    }
}

#[test]
fn mcp_targets_accept_https_and_npm_packages_only() {
    for good in [
        "https://mcp.example.test/mcp",
        "@scope/server",
        "server@1.2.3",
        "my-server",
    ] {
        assert!(validate_mcp_target(good).is_ok(), "{good}");
    }
    for bad in [
        "-y",
        "http://x.test",
        "https://x.test/?key=1",
        "Bad Name",
        "@scope",
        "npx; rm",
    ] {
        assert!(validate_mcp_target(bad).is_err(), "{bad}");
    }
}

#[test]
fn plans_carry_the_exact_argv_and_telemetry_env() {
    let root = temp_dir("plans");
    let registry = registry(&root);
    let empty = snapshot(serde_json::json!([]));
    let plan = |args: &[&str]| build_plan(&action(args), &registry, Some(&empty), &root).unwrap();

    let check = plan(&["skills", "check"]);
    assert_eq!(argv(&check), ["--yes", "skills@1", "check", "--global"]);
    assert_eq!(
        check.command.as_ref().unwrap().informational_exit_codes,
        [1]
    );
    let env = &check.command.as_ref().unwrap().env;
    assert_eq!(env["DISABLE_TELEMETRY"], "1");
    assert_eq!(env["DO_NOT_TRACK"], "1");
    assert!(check.command.as_ref().unwrap().network);

    assert_eq!(
        argv(&plan(&["skills", "update"])),
        ["--yes", "skills@1", "update", "--yes"]
    );
    // Updating by name needs a skill the skills CLI owns.
    let owned = snapshot(serde_json::json!([skill(
        "web",
        "/h/.agents/skills/web/SKILL.md",
        serde_json::json!({"installedBy":"skills-cli","installer":"skills","state":"active","canDisable":"yes","canRemove":"yes"}),
        Some("global"),
    )]));
    let update = build_plan(
        &action(&["skills", "update", "web", "--global"]),
        &registry,
        Some(&owned),
        &root,
    )
    .unwrap();
    assert_eq!(
        argv(&update),
        ["--yes", "skills@1", "update", "web", "--global", "--yes"]
    );
    assert!(
        build_plan(
            &action(&["skills", "update", "web"]),
            &registry,
            Some(&empty),
            &root
        )
        .is_err()
    );
    assert_eq!(
        argv(&plan(&[
            "skills", "add", "o/r", "--skill", "web", "--agent", "claude", "--agent", "codex",
            "--global"
        ])),
        [
            "--yes",
            "skills@1",
            "add",
            "o/r",
            "--skill",
            "web",
            "--agent",
            "claude-code",
            "--agent",
            "codex",
            "--global",
            "--yes"
        ]
    );
    assert_eq!(
        argv(&plan(&[
            "mcp",
            "add",
            "https://mcp.example.test/mcp",
            "--name",
            "demo",
            "--agent",
            "claude"
        ])),
        [
            "--yes",
            "add-mcp@2",
            "https://mcp.example.test/mcp",
            "--name",
            "demo",
            "--agent",
            "claude-code",
            "--yes"
        ]
    );
    assert_eq!(
        argv(&plan(&[
            "mcp", "remove", "demo", "--agent", "vscode", "--global"
        ])),
        [
            "--yes",
            "add-mcp@2",
            "remove",
            "demo",
            "--agent",
            "vscode",
            "--global",
            "--yes"
        ]
    );
    let bad = build_plan(
        &action(&["skills", "add", "o/r", "--agent", "nope"]),
        &registry,
        None,
        &root,
    );
    assert!(bad.unwrap_err().contains("unknown client"));
}

#[test]
fn remove_refuses_skills_the_skills_cli_does_not_own() {
    let root = temp_dir("remove");
    let registry = registry(&root);
    let snap = snapshot(serde_json::json!([
        skill(
            "mine",
            "/x/mine/SKILL.md",
            control("user", None, Some("Delete the folder /x/mine")),
            None
        ),
        skill(
            "locked",
            "/x/locked/SKILL.md",
            control("skills-cli", Some("skills"), None),
            Some("global")
        ),
    ]));
    let error = build_plan(
        &action(&["skills", "remove", "mine"]),
        &registry,
        Some(&snap),
        &root,
    )
    .unwrap_err();
    assert!(error.contains("not installed by the skills CLI"), "{error}");
    assert!(error.contains("installed by user"), "{error}");
    assert!(error.contains("Delete the folder /x/mine"), "{error}");

    let missing = build_plan(
        &action(&["skills", "remove", "ghost"]),
        &registry,
        Some(&snap),
        &root,
    );
    assert!(missing.unwrap_err().contains("no skill named `ghost`"));

    let plan = build_plan(
        &action(&["skills", "remove", "locked"]),
        &registry,
        Some(&snap),
        &root,
    )
    .unwrap();
    assert_eq!(
        argv(&plan),
        ["--yes", "skills@1", "remove", "locked", "--yes"]
    );
    assert!(plan.notes.iter().any(|n| n.contains("--global")));
}

#[test]
fn link_dry_run_refusal_and_creation() {
    let root = temp_dir("link");
    let registry = registry(&root);
    let source = root.join("codex/skills/web");
    fs::create_dir_all(&source).unwrap();
    fs::write(source.join("SKILL.md"), "---\nname: web\n---\n").unwrap();
    let skill_md = source.join("SKILL.md").display().to_string();
    let snap = snapshot(serde_json::json!([skill(
        "web",
        &skill_md,
        control("user", None, None),
        None
    )]));

    let plan = build_plan(
        &action(&["link", "web", "--to", "claude"]),
        &registry,
        Some(&snap),
        &root,
    )
    .unwrap();
    let link = plan.link.clone().unwrap();
    assert!(plan.command.is_none());
    assert_eq!(link.source, source.display().to_string());
    assert_eq!(
        link.target,
        root.join("claude/skills/web").display().to_string()
    );
    assert!(link.creates_parent);
    assert!(link.undo.starts_with("rm "));
    // Planning never touches the filesystem.
    assert!(!root.join("claude").exists());

    link::create(&link).unwrap();
    let target = root.join("claude/skills/web");
    assert_eq!(fs::read_link(&target).unwrap(), source);

    // An existing target (even our own link) is refused, never overwritten.
    let again = build_plan(
        &action(&["link", "web", "--to", "claude"]),
        &registry,
        Some(&snap),
        &root,
    );
    assert!(again.unwrap_err().contains("already exists"));
    assert!(link::create(&link).unwrap_err().contains("already exists"));

    // Linking into the directory the skill already lives in is refused.
    let same = build_plan(
        &action(&["link", "web", "--to", "codex"]),
        &registry,
        Some(&snap),
        &root,
    );
    assert!(same.unwrap_err().contains("already lives in"));
    // Clients without a global skills directory are refused.
    let none = build_plan(
        &action(&["link", "web", "--to", "vscode"]),
        &registry,
        Some(&snap),
        &root,
    );
    assert!(none.unwrap_err().contains("no global skills directory"));
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn show_suggestion_matches_ownership() {
    let snap = snapshot(serde_json::json!([
        skill(
            "locked",
            "/x/locked/SKILL.md",
            control("skills-cli", Some("skills"), None),
            Some("global")
        ),
        skill(
            "mine",
            "/x/mine/SKILL.md",
            control("user", None, None),
            None
        ),
    ]));
    let locked = suggestion("locked", &[&snap.skills[0]]).unwrap();
    assert!(locked.contains("manage skills update locked --global"));
    assert!(locked.contains("manage skills remove locked --global"));
    let mine = suggestion("mine", &[&snap.skills[1]]).unwrap();
    assert_eq!(mine, "loadglass manage link mine --to <CLIENT>");
    // Display names with spaces fall back to the folder name.
    assert_eq!(
        suggestion("My Skill", &[&snap.skills[1]]).unwrap(),
        "loadglass manage link mine --to <CLIENT>"
    );
}

#[test]
fn display_quotes_words_for_copy_paste() {
    assert_eq!(
        shell_words("npx", &["--yes".into(), "a b".into(), "it's".into()]),
        "npx --yes 'a b' 'it'\\''s'"
    );
}

#[test]
fn unlink_removes_only_a_symlink() {
    let root = temp_dir("unlink");
    let registry = registry(&root);
    let source = root.join("codex/skills/web");
    fs::create_dir_all(&source).unwrap();
    fs::write(source.join("SKILL.md"), "---\nname: web\n---\n").unwrap();
    fs::create_dir_all(root.join("claude/skills")).unwrap();
    let target = root.join("claude/skills/web");
    std::os::unix::fs::symlink(&source, &target).unwrap();
    let linked_md = target.join("SKILL.md").display().to_string();
    let real_md = source.join("SKILL.md").display().to_string();
    let snap = snapshot(serde_json::json!([
        skill("web", &linked_md, control("user", None, None), None),
        skill("web", &real_md, control("user", None, None), None),
    ]));

    let plan = build_plan(
        &action(&["unlink", "web", "--from", "claude"]),
        &registry,
        Some(&snap),
        &root,
    )
    .unwrap();
    let link = plan.link.clone().unwrap();
    assert_eq!(link.operation, "remove");
    assert_eq!(link.target, target.display().to_string());
    assert_eq!(link.source, source.display().to_string());
    assert!(link.undo.starts_with("ln -s "));
    // Planning never touches the filesystem.
    assert!(fs::symlink_metadata(&target).is_ok());

    link::remove(&link).unwrap();
    assert!(fs::symlink_metadata(&target).is_err());
    assert!(source.join("SKILL.md").exists());

    // The real folder is never removed through unlink.
    let real = build_plan(
        &action(&["unlink", "web", "--from", "codex"]),
        &registry,
        Some(&snap),
        &root,
    );
    assert!(real.unwrap_err().contains("real folder"));
    assert!(source.join("SKILL.md").exists());
}

fn plugin_snapshot() -> InventorySnapshot {
    let mut snapshot = snapshot(serde_json::json!([skill(
        "brainstorming",
        "/c/superpowers/skills/brainstorming/SKILL.md",
        serde_json::json!({"installedBy": "plugin", "installer": "superpowers", "state": "active",
            "canDisable": "via-plugin", "canRemove": "via-plugin", "pluginId": "plugin-sp"}),
        None,
    )]));
    let plugin =
        |id: &str, name: &str, client: &str, market: Option<&str>, control: serde_json::Value| {
            let mut value = serde_json::json!({
                "id": id, "name": name, "client": client, "scope": "global", "status": "available",
                "path": format!("/c/{client}/{name}"), "origin": "plugin", "sourcePrecedence": 100,
                "fingerprint": "f", "isInstalled": true, "control": control
            });
            if let Some(market) = market {
                value["marketplaceName"] = market.into();
            }
            serde_json::from_value::<inventory_core::PluginRecord>(value).expect("plugin")
        };
    snapshot.plugins = vec![
        plugin(
            "plugin-sp",
            "superpowers",
            "claude",
            Some("claude-plugins-official"),
            serde_json::json!({
            "installedBy": "user", "state": "active", "enabled": true, "canDisable": "yes",
            "canRemove": "yes", "manageActions": ["remove", "disable"]}),
        ),
        plugin(
            "plugin-figma",
            "figma",
            "cursor",
            None,
            serde_json::json!({
            "installedBy": "user", "state": "installed", "canDisable": "in-client",
            "canRemove": "in-client"}),
        ),
        plugin(
            "plugin-ps-c",
            "pstack",
            "claude",
            Some("cursor-plugins"),
            serde_json::json!({
            "installedBy": "user", "state": "disabled", "enabled": false, "canDisable": "yes",
            "canRemove": "yes", "manageActions": ["remove", "enable"]}),
        ),
        plugin(
            "plugin-ps-cu",
            "pstack",
            "cursor",
            None,
            serde_json::json!({
            "installedBy": "user", "state": "installed", "canDisable": "unknown", "canRemove": "yes"}),
        ),
    ];
    snapshot
}

#[test]
fn plugin_plans_delegate_to_the_agents_own_command() {
    let root = temp_dir("plugin-plans");
    let registry = Registry::from_sources(
        ["claude", "cursor", "codex"]
            .into_iter()
            .map(|c| (c.to_owned(), None)),
    );
    let snapshot = plugin_snapshot();
    let plan = |args: &[&str]| build_plan(&action(args), &registry, Some(&snapshot), &root);

    let remove = plan(&["plugin", "remove", "superpowers"]).expect("plan");
    assert_eq!(remove.action, "plugin.remove");
    let command = remove.command.expect("command");
    assert_eq!(
        shell_words(&command.program, &command.argv),
        "claude plugin uninstall superpowers@claude-plugins-official --scope user"
    );
    assert!(!command.network);
    assert_eq!(
        command.env.get("DO_NOT_TRACK").map(String::as_str),
        Some("1")
    );
    assert!(
        remove.explanation.contains("also removes its 1 skill"),
        "{}",
        remove.explanation
    );

    let disable = plan(&["plugin", "disable", "superpowers"]).expect("plan");
    assert_eq!(
        disable.command.expect("command").argv,
        [
            "plugin",
            "disable",
            "superpowers@claude-plugins-official",
            "--scope",
            "user"
        ]
    );
    assert!(disable.explanation.contains("Nothing is deleted"));

    // Two agents have pstack: --client picks one.
    let error = plan(&["plugin", "enable", "pstack"]).unwrap_err();
    assert!(error.contains("several agents (claude, cursor)"), "{error}");
    let enable = plan(&["plugin", "enable", "pstack", "--client", "claude"]).expect("plan");
    assert_eq!(
        enable.command.expect("command").argv,
        [
            "plugin",
            "enable",
            "pstack@cursor-plugins",
            "--scope",
            "user"
        ]
    );
}

#[test]
fn plugin_plans_refuse_with_steps_where_no_command_exists() {
    let root = temp_dir("plugin-refusals");
    let registry = Registry::from_sources(
        ["claude", "cursor"]
            .into_iter()
            .map(|c| (c.to_owned(), None)),
    );
    let snapshot = plugin_snapshot();
    let plan = |args: &[&str]| build_plan(&action(args), &registry, Some(&snapshot), &root);

    let error = plan(&["plugin", "remove", "figma"]).unwrap_err();
    assert!(
        error.contains("Grok Build or Grok Bot has no command"),
        "{error}"
    );
    assert!(
        error.contains("1. Open Grok Build (formerly Cursor)"),
        "{error}"
    );
    assert!(
        plan(&["plugin", "disable", "figma"])
            .unwrap_err()
            .contains("Settings → Plugins")
    );
    // Only the toggle that fits the state is offered.
    assert!(
        plan(&["plugin", "enable", "superpowers"])
            .unwrap_err()
            .contains("is already on in Claude Code. Nothing to do.")
    );
    assert!(
        plan(&["plugin", "remove", "nope"])
            .unwrap_err()
            .contains("no plugin named `nope`")
    );
    assert!(
        plan(&["plugin", "remove", "figma", "--client", "warp"])
            .unwrap_err()
            .contains("unknown client")
    );
    assert!(
        plan(&["plugin", "remove", "figma", "--client", "claude"])
            .unwrap_err()
            .contains("for `claude`")
    );
    assert!(
        plan(&["plugin", "remove", "a;b"])
            .unwrap_err()
            .contains("invalid plugin name")
    );
}

#[test]
fn plugin_show_line_names_the_command_or_the_agent() {
    let snapshot = plugin_snapshot();
    assert_eq!(
        plugin::suggestion(&snapshot.plugins[0]).as_deref(),
        Some(
            "loadglass manage plugin remove superpowers --client claude · \
             loadglass manage plugin disable superpowers --client claude"
        )
    );
    assert_eq!(
        plugin::suggestion(&snapshot.plugins[1]).as_deref(),
        Some("only in Grok Build or Grok Bot (no command exists); see How")
    );
    assert_eq!(plugin::suggestion(&snapshot.plugins[3]), None);
}
