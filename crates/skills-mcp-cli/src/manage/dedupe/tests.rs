use super::*;
use serde_json::json;

struct Temp(PathBuf);
impl Temp {
    fn new(label: &str) -> Self {
        let dir = std::env::temp_dir().join(format!(
            "lg-dedupe-{label}-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        Self(fs::canonicalize(&dir).unwrap())
    }
    fn skill(&self, rel: &str, body: &str) -> String {
        let dir = self.0.join(rel);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("SKILL.md"), body).unwrap();
        dir.join("SKILL.md").display().to_string()
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn record(
    id: &str,
    path: &str,
    client: &str,
    readers: &[&str],
    installed_by: &str,
    scope: &str,
) -> serde_json::Value {
    let mut value = json!({
        "id": id, "name": "grill-me", "summary": "s", "primaryClient": client,
        "compatibleClients": readers, "scope": scope, "status": "available",
        "path": path, "canonicalPath": path, "isSymlink": false, "origin": "native",
        "sourcePrecedence": 100, "fingerprint": "f",
        "control": {"installedBy": installed_by, "state": "active",
                    "canDisable": "yes", "canRemove": "yes"},
        "group": {"id": "skill-group-grill", "mountCount": 1, "copyCount": 2, "drift": "content"}
    });
    if installed_by == "skills-cli" {
        value["control"]["installer"] = json!("skills");
        value["lockfileProvenance"] =
            json!({"lockScope": "global", "source": "o/r", "lockfilePath": "/x/.skill-lock.json"});
    }
    value
}

fn snapshot(skills: Vec<serde_json::Value>, workspaces: &[&str]) -> InventorySnapshot {
    serde_json::from_value(json!({
        "schemaVersion": 3,
        "producer": {"name":"loadglass","version":"0.1.0","os":"linux","arch":"x86_64"},
        "scan": {"status":"complete","startedAt":"","completedAt":"","cwd":"/tmp",
                 "workspaces": workspaces,
                 "limits":{"maxFileBytes":1,"maxEntriesPerSource":1,"maxDepth":1,"timeoutMs":1},
                 "scannedSources":0},
        "sources": [], "skills": skills, "mcps": [], "plugins": [], "marketplaces": [],
        "diagnostics": []
    }))
    .unwrap()
}

fn registry(temp: &Temp) -> Registry {
    let mut registry = Registry::from_sources(std::iter::empty());
    registry.home = temp.0.clone();
    registry.backups = temp.0.join("state/loadglass/backups");
    registry
}

/// `~/.agents` (skills CLI) and `~/.claude` (hand-made, drifted) copies.
fn demo(temp: &Temp) -> (String, String, InventorySnapshot) {
    let shared = temp.skill("agents/skills/grill-me", "kept\n");
    let claude = temp.skill("claude/skills/grill-me", "edited\n");
    fs::write(temp.0.join("claude/skills/grill-me/notes.md"), "mine").unwrap();
    let snap = snapshot(
        vec![
            record(
                "s-shared",
                &shared,
                "shared",
                &["claude", "codex", "cursor"],
                "skills-cli",
                "global",
            ),
            record(
                "s-claude",
                &claude,
                "claude",
                &["claude", "cursor"],
                "user",
                "global",
            ),
        ],
        &[],
    );
    (shared, claude, snap)
}

fn dedupe_plan(plan: Result<Plan, String>) -> DedupePlan {
    plan.unwrap().dedupe.unwrap()
}

#[test]
fn plans_replacing_other_copies_with_a_file_level_comparison() {
    let temp = Temp::new("plan");
    let (shared, claude, snap) = demo(&temp);
    let plan = dedupe_plan(plan("grill-me", &shared, &registry(&temp), &snap, &temp.0));
    assert_eq!(
        plan.keep.folder,
        folder_of(&shared).unwrap().display().to_string()
    );
    assert_eq!(plan.replace.len(), 1);
    let item = &plan.replace[0];
    assert_eq!(
        item.folder,
        folder_of(&claude).unwrap().display().to_string()
    );
    assert_eq!(item.backup, "01-claude-skills-grill-me");
    let diff = item.differences.as_ref().unwrap();
    assert_eq!(diff.changed, vec!["SKILL.md"]);
    assert_eq!(diff.only_here, vec!["notes.md"]);
    assert!(diff.only_kept.is_empty());
    // The record id and `~/` both select the same copy.
    let by_id = dedupe_plan(plan_by("s-shared", &temp, &snap));
    assert_eq!(by_id.keep.folder, plan.keep.folder);
    let tilde = dedupe_plan(plan_by("~/agents/skills/grill-me", &temp, &snap));
    assert_eq!(tilde.keep.folder, plan.keep.folder);
}

fn plan_by(keep: &str, temp: &Temp, snap: &InventorySnapshot) -> Result<Plan, String> {
    plan("grill-me", keep, &registry(temp), snap, &temp.0)
}

#[test]
fn refuses_to_replace_a_copy_a_tool_would_recreate() {
    let temp = Temp::new("owner");
    let (_, claude, snap) = demo(&temp);
    let error = plan_by(&claude, &temp, &snap).unwrap_err();
    assert!(error.contains("nothing to link"), "{error}");
    assert!(error.contains("managed by the skills CLI"), "{error}");
    assert!(
        error.contains("loadglass manage skills remove grill-me --global"),
        "{error}"
    );
}

#[test]
fn global_and_project_copies_never_link_to_each_other() {
    let temp = Temp::new("scope");
    let global = temp.skill("home/claude/skills/grill-me", "a");
    let codex = temp.skill("home/codex/skills/grill-me", "b");
    let project = temp.skill("proj/.claude/skills/grill-me", "c");
    let other = temp.skill("proj/.agents/skills/grill-me", "d");
    let ws = temp.0.join("proj").display().to_string();
    let snap = snapshot(
        vec![
            record("g", &global, "claude", &["claude"], "user", "global"),
            record("c", &codex, "codex", &["codex"], "user", "global"),
            record("p", &project, "claude", &["claude"], "user", "workspace"),
            record(
                "o",
                &other,
                "shared",
                &["codex", "claude"],
                "user",
                "workspace",
            ),
        ],
        &[&ws],
    );
    let from_global = dedupe_plan(plan_by(&global, &temp, &snap));
    assert_eq!(from_global.replace.len(), 1, "only the other global copy");
    assert!(
        from_global.replace[0]
            .folder
            .ends_with("codex/skills/grill-me")
    );
    assert_eq!(from_global.skipped.len(), 2);
    assert!(
        from_global
            .skipped
            .iter()
            .all(|s| s.reason.contains("project copy"))
    );

    let from_project = dedupe_plan(plan_by(&project, &temp, &snap));
    assert_eq!(
        from_project.replace.len(),
        1,
        "only the same project's copy"
    );
    assert!(
        from_project.replace[0]
            .folder
            .ends_with("proj/.agents/skills/grill-me")
    );
    assert!(
        from_project
            .skipped
            .iter()
            .all(|s| s.reason.contains("global copy"))
    );
}

#[test]
fn never_hides_a_skill_from_an_agent_that_may_not_follow_links() {
    let temp = Temp::new("readers");
    let claude = temp.skill("claude/skills/grill-me", "a");
    let codex = temp.skill("codex/skills/grill-me", "b");
    let snap = snapshot(
        vec![
            // `amp` reads the Claude folder but not the Codex one.
            record("c", &claude, "claude", &["claude", "amp"], "user", "global"),
            record("x", &codex, "codex", &["codex"], "user", "global"),
        ],
        &[],
    );
    let error = plan_by(&codex, &temp, &snap).unwrap_err();
    assert!(error.contains("read by amp"), "{error}");
    // The other direction is safe: Codex follows symlinked folders.
    let plan = dedupe_plan(plan_by(&claude, &temp, &snap));
    assert_eq!(plan.replace.len(), 1);
}

#[test]
fn refuses_plugin_keeps_and_unknown_copies() {
    let temp = Temp::new("keep");
    let plugin = temp.skill("plugins/p/skills/grill-me", "a");
    let user = temp.skill("claude/skills/grill-me", "b");
    let snap = snapshot(
        vec![
            record("p", &plugin, "claude", &["claude"], "plugin", "global"),
            record("u", &user, "claude", &["claude"], "user", "global"),
        ],
        &[],
    );
    let error = plan_by(&plugin, &temp, &snap).unwrap_err();
    assert!(error.contains("comes with a plugin"), "{error}");
    let error = plan_by(&user, &temp, &snap).unwrap_err();
    assert!(error.contains("comes with the plugin"), "{error}");
    let error = plan_by("/nowhere/grill-me", &temp, &snap).unwrap_err();
    assert!(error.contains("is not a copy of `grill-me`"), "{error}");
    assert!(plan_by("-x", &temp, &snap).is_err());
}

#[test]
fn executes_with_backups_and_undo_restores_exactly() {
    let temp = Temp::new("run");
    let (shared, claude, snap) = demo(&temp);
    let registry = registry(&temp);
    let planned = dedupe_plan(plan("grill-me", &shared, &registry, &snap, &temp.0));
    let steps = std::cell::RefCell::new(Vec::new());
    let report = |i: usize, n: usize, m: &str| steps.borrow_mut().push(format!("{i}/{n} {m}"));
    let (dir, outcomes) = execute(&planned, &report, &|| false).unwrap();
    assert_eq!(outcomes[0].status, "linked", "{outcomes:?}");
    assert_eq!(steps.borrow().len(), 2, "backup then link");
    let claude_dir = folder_of(&claude).unwrap();
    let shared_dir = folder_of(&shared).unwrap();
    assert_eq!(fs::read_link(&claude_dir).unwrap(), shared_dir);
    let backup = dir.join("01-claude-skills-grill-me");
    assert_eq!(
        fs::read_to_string(backup.join("SKILL.md")).unwrap(),
        "edited\n"
    );
    assert_eq!(fs::read_to_string(backup.join("notes.md")).unwrap(), "mine");
    assert!(dir.starts_with(&registry.backups));

    let undo = plan_undo(None, &registry, &temp.0).unwrap().dedupe.unwrap();
    assert_eq!(undo.operation, "undo");
    assert_eq!(undo.backup, dir.display().to_string());
    let (_, outcomes) = execute(&undo, &|_, _, _| {}, &|| false).unwrap();
    assert_eq!(outcomes[0].status, "restored", "{outcomes:?}");
    assert!(is_real_dir(&claude_dir));
    assert_eq!(
        fs::read_to_string(claude_dir.join("SKILL.md")).unwrap(),
        "edited\n"
    );
    assert_eq!(
        fs::read_to_string(shared_dir.join("SKILL.md")).unwrap(),
        "kept\n"
    );
    let again = plan_undo(None, &registry, &temp.0).unwrap_err();
    assert!(again.contains("no dedupe backup left"), "{again}");
}

#[test]
fn a_copy_that_changed_since_the_plan_fails_alone() {
    let temp = Temp::new("partial");
    let keep = temp.skill("a/skills/grill-me", "k");
    let one = temp.skill("b/skills/grill-me", "1");
    let two = temp.skill("c/skills/grill-me", "2");
    let snap = snapshot(
        vec![
            record("k", &keep, "claude", &["claude"], "user", "global"),
            record("1", &one, "codex", &["codex"], "user", "global"),
            record("2", &two, "pi", &["pi"], "user", "global"),
        ],
        &[],
    );
    let planned = dedupe_plan(plan_by(&keep, &temp, &snap));
    assert_eq!(planned.replace.len(), 2);
    // Someone replaced the first copy with a link before the run.
    let first = folder_of(&one).unwrap();
    fs::remove_dir_all(&first).unwrap();
    symlink(&temp.0.join("elsewhere"), &first).unwrap();
    let (_, outcomes) = execute(&planned, &|_, _, _| {}, &|| false).unwrap();
    let statuses: Vec<_> = outcomes.iter().map(|o| o.status).collect();
    assert_eq!(statuses, ["failed", "linked"]);
    assert!(outcomes[0].message.contains("no longer a real folder"));

    // Cancelled before the next copy: nothing more changes.
    let three = temp.skill("d/skills/grill-me", "3");
    let snap = snapshot(
        vec![
            record("k", &keep, "claude", &["claude"], "user", "global"),
            record("3", &three, "codex", &["codex"], "user", "global"),
        ],
        &[],
    );
    let planned = dedupe_plan(plan_by(&keep, &temp, &snap));
    let (dir, outcomes) = execute(&planned, &|_, _, _| {}, &|| true).unwrap();
    assert_eq!(outcomes[0].status, "not-run");
    assert!(is_real_dir(&folder_of(&three).unwrap()));
    assert!(!dir.exists(), "no empty backup is left behind");
}

#[test]
fn comparison_lists_names_only_and_is_bounded() {
    let temp = Temp::new("compare");
    let a = temp.0.join("a");
    let b = temp.0.join("b");
    for dir in [&a, &b] {
        fs::create_dir_all(dir.join("refs")).unwrap();
        fs::write(dir.join("SKILL.md"), "same").unwrap();
    }
    fs::write(a.join("refs/token.txt"), "SECRET-A").unwrap();
    fs::write(b.join("refs/token.txt"), "SECRET-B").unwrap();
    for i in 0..12 {
        fs::write(b.join(format!("extra-{i:02}.md")), "x").unwrap();
    }
    let diff = compare(&a, &b);
    assert_eq!(diff.changed, vec!["refs/token.txt"]);
    assert_eq!(diff.only_here.len(), MAX_LISTED);
    assert_eq!(diff.more, 12 - MAX_LISTED);
    let text = serde_json::to_string(&diff).unwrap();
    assert!(!text.contains("SECRET"));
    assert!(compare(&a, &a).identical());
}

#[test]
fn utc_timestamps_are_well_formed() {
    let now = utc_now(false);
    assert_eq!(now.len(), 20, "{now}");
    assert!(now.starts_with("20") && now.ends_with('Z'));
    assert_eq!(utc_now(true).len(), 16);
}
