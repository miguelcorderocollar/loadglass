//! `manage --yes` end to end against a fake `npx` first on PATH.
//!
//! Every run uses a throwaway HOME under the system temp directory and a
//! minimal environment, so nothing touches the network or the real HOME.
#![cfg(unix)]

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const FAKE_NPX: &str = r#"#!/bin/sh
# Records its argv and the telemetry env, then acts per FAKE_NPX_MODE.
for arg in "$@"; do printf '%s\n' "$arg"; done > "$FAKE_NPX_LOG"
printf 'DISABLE_TELEMETRY=%s DO_NOT_TRACK=%s\n' "$DISABLE_TELEMETRY" "$DO_NOT_TRACK" >> "$FAKE_NPX_LOG"
case "$FAKE_NPX_MODE" in
  ok)
    mkdir -p "$HOME/.claude/skills/demo"
    printf -- '---\nname: demo\ndescription: Installed by the fake npx.\n---\n' > "$HOME/.claude/skills/demo/SKILL.md"
    echo "fake npx: installed demo"
    exit 0 ;;
  fail)
    echo "fake npx: resolving source" >&2
    echo "fake npx: repository not found" >&2
    exit 1 ;;
  slow)
    exec sleep 5 ;;
  lock)
    printf 'Checking for skill updates\342\200\246\n\n'
    printf 'Error: [SKILLS_INVALID_GLOBAL_LOCK] Invalid %s/.local/state/skills/.skill-lock.json: Expected property name. Fix or delete the file, then retry.\n' "$HOME" >&2
    printf 'npm notice New major version of npm available\n' >&2
    exit 1 ;;
  offline)
    printf 'npm error code EADDRNOTAVAIL\nnpm error errno EADDRNOTAVAIL\nnpm error request to https://registry.npmjs.org/skills failed, reason: \n' >&2
    exit 1 ;;
  allfail)
    printf 'Checking for skill updates\342\200\246\n\nFetching 2 sources\342\200\246\n'
    printf 'Checking skills from source: owner/one\n  \342\234\227 Failed to check skills from owner/one\n'
    printf 'Checking skills from source: owner/two\n  \342\234\227 Failed to check skills from owner/two\n'
    printf '\342\234\223 All global skills are up to date\n'
    exit 0 ;;
  partial-quiet)
    printf 'Checking for skill updates\342\200\246\n\nFetching 2 sources\342\200\246\n'
    printf 'Checking skills from source: owner/repo\n  \342\234\227 Failed to check skills from owner/repo\n'
    printf '\342\234\223 All global skills are up to date\n'
    exit 0 ;;
  deleted)
    printf 'Checking for skill updates\342\200\246\n\nFetching 2 sources\342\200\246\n'
    printf 'Checking skills from source: owner/one\n  \342\234\227 Failed to check for deleted skills from owner/one: boom\n'
    printf 'Checking skills from source: owner/two\n  \342\234\227 Failed to check skills from owner/two\n'
    printf '\342\234\223 All global skills are up to date\n'
    exit 0 ;;
  partial)
    printf 'Checking for skill updates\342\200\246\n\nFetching 3 sources\342\200\246\n'
    printf 'Checking skills from source: owner/one\n  \342\234\227 Failed to check skills from owner/one\n'
    printf '\342\206\221 demo has an update\n\n1 skill(s) can be updated; run npx skills update to install\n'
    exit 1 ;;
  check)
    printf 'Checking for skill updates\342\200\246\n\nChecking skills from source: owner/repo\n'
    printf '  2 new skills available from owner/repo: alpha, beta\n'
    printf '\033[38;5;145m\342\206\221 demo has an update\033[0m\n\n'
    printf '1 skill(s) can be updated; run npx skills update to install\n'
    exit 1 ;;
esac
"#;

struct Sandbox {
    root: PathBuf,
}

impl Sandbox {
    fn new(label: &str) -> Self {
        let root =
            std::env::temp_dir().join(format!("smv-manage-it-{label}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("bin")).unwrap();
        fs::create_dir_all(root.join("home/.claude/skills")).unwrap();
        fs::create_dir_all(root.join("work")).unwrap();
        let npx = root.join("bin/npx");
        fs::write(&npx, FAKE_NPX).unwrap();
        fs::set_permissions(&npx, fs::Permissions::from_mode(0o755)).unwrap();
        Self { root }
    }

    fn log(&self) -> PathBuf {
        self.root.join("npx.log")
    }

    fn run(&self, mode: &str, args: &[&str]) -> Output {
        let home = self.root.join("home");
        Command::new(env!("CARGO_BIN_EXE_loadglass"))
            .arg("manage")
            .args(args)
            .arg("--home")
            .arg(&home)
            .arg("--progress")
            .arg("jsonl")
            .current_dir(self.root.join("work"))
            .env_clear()
            .env("HOME", &home)
            .env("XDG_CONFIG_HOME", home.join(".config"))
            .env("XDG_STATE_HOME", home.join(".local/state"))
            .env(
                "PATH",
                format!("{}:/usr/bin:/bin", self.root.join("bin").display()),
            )
            .env("FAKE_NPX_LOG", self.log())
            .env("FAKE_NPX_MODE", mode)
            .output()
            .expect("run the CLI")
    }
}

impl Drop for Sandbox {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn logged(path: &Path) -> Vec<String> {
    fs::read_to_string(path)
        .unwrap_or_default()
        .lines()
        .map(str::to_owned)
        .collect()
}

#[test]
fn dry_run_prints_the_plan_and_never_runs_npx() {
    let sandbox = Sandbox::new("dry");
    let output = sandbox.run("ok", &["skills", "add", "owner/repo", "--agent", "claude"]);
    assert!(output.status.success(), "{}", text(&output.stderr));
    let stdout = text(&output.stdout);
    assert!(
        stdout.contains("Dry run: nothing was executed."),
        "{stdout}"
    );
    assert!(
        stdout.contains("npx --yes skills@1 add owner/repo --agent claude-code --yes"),
        "{stdout}"
    );
    assert!(
        stdout.contains("DISABLE_TELEMETRY=1 DO_NOT_TRACK=1"),
        "{stdout}"
    );
    assert!(stdout.contains("Network:"), "{stdout}");
    assert!(!sandbox.log().exists(), "dry run must not execute npx");
}

#[test]
fn yes_runs_the_exact_argv_then_rescans_and_diffs() {
    let sandbox = Sandbox::new("ok");
    let output = sandbox.run(
        "ok",
        &[
            "skills",
            "add",
            "owner/repo",
            "--skill",
            "demo",
            "--agent",
            "claude",
            "--global",
            "--yes",
        ],
    );
    let stderr = text(&output.stderr);
    assert!(output.status.success(), "{stderr}");
    assert_eq!(
        logged(&sandbox.log()),
        [
            "--yes",
            "skills@1",
            "add",
            "owner/repo",
            "--skill",
            "demo",
            "--agent",
            "claude-code",
            "--global",
            "--yes",
            "DISABLE_TELEMETRY=1 DO_NOT_TRACK=1"
        ]
    );
    let stdout = text(&output.stdout);
    assert!(stdout.contains("fake npx: installed demo"), "{stdout}");
    assert!(
        stdout.contains("demo"),
        "diff should list the new skill: {stdout}"
    );
    assert!(stdout.contains("1 added"), "{stdout}");
    for step in [
        "\"plan\"",
        "\"check-tool\"",
        "\"run\"",
        "\"rescan\"",
        "\"diff\"",
        "\"done\"",
    ] {
        assert!(
            stderr.contains(&format!("\"phase\":{step}")),
            "missing {step}: {stderr}"
        );
    }
}

#[test]
fn json_reports_the_plan_result_and_diff() {
    let sandbox = Sandbox::new("json");
    let output = sandbox.run("ok", &["skills", "update", "--yes", "--json"]);
    assert!(output.status.success(), "{}", text(&output.stderr));
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).expect("stdout is JSON");
    assert_eq!(report["dryRun"], false);
    assert_eq!(report["plan"]["action"], "skills.update");
    assert_eq!(report["result"]["status"], "done");
    assert_eq!(report["result"]["diff"]["summary"]["added"], 1);
    // The tool's own output moved to stderr so stdout stays parseable.
    assert!(text(&output.stderr).contains("fake npx: installed demo"));
}

#[test]
fn failures_surface_the_exit_status_and_last_stderr_lines() {
    let sandbox = Sandbox::new("fail");
    // Output the check cannot read is a failure in human mode too (exit 1),
    // not a note: it was never cached.
    let output = sandbox.run("fail", &["skills", "check", "--yes"]);
    assert!(!output.status.success(), "{}", text(&output.stderr));
    assert!(text(&output.stderr).contains("could not read"));
    let output = sandbox.run("fail", &["skills", "check", "--yes", "--json"]);
    assert!(!output.status.success());
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).expect("stdout is JSON");
    assert_eq!(report["result"]["status"], "failed");
    assert_eq!(report["result"]["errorCode"], "parse");
    assert!(
        report["result"]["message"]
            .as_str()
            .is_some_and(|m| m.contains("could not read")),
        "{report}"
    );
    assert!(
        report["result"]["output"]
            .as_str()
            .is_some_and(|o| o.contains("repository not found")),
        "{report}"
    );

    let output = sandbox.run("fail", &["mcp", "remove", "demo", "--yes"]);
    assert!(!output.status.success());
    let stderr = text(&output.stderr);
    assert!(stderr.contains("exited with status 1"), "{stderr}");
    assert!(
        stderr.contains("fake npx: repository not found"),
        "{stderr}"
    );
    assert!(stderr.contains("\"phase\":\"failed\""), "{stderr}");
}

#[test]
fn check_json_lists_updates_and_caches_them_without_scanning() {
    let sandbox = Sandbox::new("check");
    let output = sandbox.run("check", &["skills", "check", "--yes", "--json"]);
    let stderr = text(&output.stderr);
    assert!(output.status.success(), "{stderr}");
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).expect("stdout is JSON");
    let check = &report["result"]["check"];
    assert_eq!(report["result"]["status"], "done");
    assert_eq!(check["updates"], serde_json::json!([{"name": "demo"}]));
    assert_eq!(check["newInSources"][0]["source"], "owner/repo");
    assert_eq!(check["newInSources"][0]["count"], 2);
    assert!(
        check["checkedAt"]
            .as_str()
            .is_some_and(|t| t.ends_with('Z'))
    );
    assert!(!check["raw"].as_str().unwrap_or("\u{1b}").contains('\u{1b}'));
    assert!(stderr.contains("\"phase\":\"parse\""), "{stderr}");
    assert!(!stderr.contains("\"phase\":\"rescan\""), "{stderr}");
    // With --home, the cache stays inside that home.
    let cache = sandbox
        .root
        .join("home/.cache/loadglass/skill-updates.json");
    let cached: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&cache).expect("cache written")).expect("json");
    assert_eq!(&cached, check);
}

/// A `skills check --yes --json` run: the report and the process outcome.
fn check_json(sandbox: &Sandbox, mode: &str) -> (serde_json::Value, bool, String) {
    let output = sandbox.run(mode, &["skills", "check", "--yes", "--json"]);
    let report = serde_json::from_slice(&output.stdout).expect("stdout is JSON");
    (report, output.status.success(), text(&output.stderr))
}

fn cache_file(sandbox: &Sandbox) -> PathBuf {
    sandbox
        .root
        .join("home/.cache/loadglass/skill-updates.json")
}

#[test]
fn an_invalid_lock_fails_in_both_modes_and_shows_the_tools_own_error() {
    let sandbox = Sandbox::new("lock");
    let (report, ok, _) = check_json(&sandbox, "lock");
    assert!(!ok);
    let result = &report["result"];
    assert_eq!(result["status"], "failed");
    assert_eq!(result["errorCode"], "lock-invalid");
    let message = result["message"].as_str().unwrap_or_default();
    assert!(message.contains("SKILLS_INVALID_GLOBAL_LOCK"), "{message}");
    assert!(message.contains("Fix or delete the file"), "{message}");
    assert!(
        !message.contains("wording may have changed"),
        "blames the parser, not the tool: {message}"
    );
    // The home folder prints as `~` in the message, never absolute.
    let home = sandbox.root.join("home").display().to_string();
    assert!(!message.contains(&home), "{message}");
    // stderr is part of the output, not dropped because stdout had a line;
    // npm's upgrade notice is not.
    let output = result["output"].as_str().unwrap_or_default();
    assert!(output.contains("Checking for skill updates"), "{output}");
    assert!(output.contains("SKILLS_INVALID_GLOBAL_LOCK"), "{output}");
    assert!(!output.contains("npm notice"), "{output}");
    // The output is redacted like the message.
    assert!(!output.contains(&home), "{output}");
    assert!(
        output.contains("~/.local/state/skills/.skill-lock.json"),
        "{output}"
    );

    // Human mode exits 1 with the same sentence (it used to print a Note and
    // exit 0).
    let human = sandbox.run("lock", &["skills", "check", "--yes"]);
    assert!(!human.status.success());
    let stderr = text(&human.stderr);
    assert!(stderr.contains("SKILLS_INVALID_GLOBAL_LOCK"), "{stderr}");
    assert!(!stderr.contains("not cached"), "{stderr}");
    assert!(!cache_file(&sandbox).exists());
}

#[test]
fn the_check_always_asks_for_the_global_scope() {
    // skills@1 without --global checks the project in the current directory
    // ("No project skills to update") when it has a skills-lock.json.
    let sandbox = Sandbox::new("global-flag");
    let (_, ok, _) = check_json(&sandbox, "check");
    assert!(ok);
    let args = logged(&sandbox.log());
    assert_eq!(&args[..3], ["--yes", "skills@1", "check"], "{args:?}");
    assert_eq!(args[3], "--global", "{args:?}");
}

#[test]
fn only_a_global_update_prunes_the_global_check_cache() {
    let sandbox = Sandbox::new("prune");
    let (_, ok, _) = check_json(&sandbox, "check");
    assert!(ok);
    let cached = || -> serde_json::Value {
        serde_json::from_str(&fs::read_to_string(cache_file(&sandbox)).unwrap()).unwrap()
    };
    // Without --global the tool may have updated a project, not the cache's skills.
    let run = sandbox.run("ok", &["skills", "update", "--yes"]);
    assert!(run.status.success(), "{}", text(&run.stderr));
    assert_eq!(cached()["updates"], serde_json::json!([{"name": "demo"}]));
    let run = sandbox.run("ok", &["skills", "update", "--global", "--yes"]);
    assert!(run.status.success(), "{}", text(&run.stderr));
    assert_eq!(cached()["updates"], serde_json::json!([]));
}

#[test]
fn a_deleted_skills_failure_does_not_count_as_an_unchecked_source() {
    let sandbox = Sandbox::new("deleted");
    let (report, ok, _) = check_json(&sandbox, "deleted");
    // Source one was checked (only its deleted-skills pass failed); two
    // failed: partial, not sources-failed.
    assert!(ok, "{report}");
    let result = &report["result"];
    assert_eq!(result["status"], "partial");
    assert_eq!(
        result["check"]["failedSources"],
        serde_json::json!(["owner/two"])
    );
    assert_eq!(
        result["check"]["warnings"],
        serde_json::json!(["could not check owner/one for deleted skills"])
    );
}

#[test]
fn a_partial_result_keeps_what_the_failed_source_had_before() {
    let sandbox = Sandbox::new("partial-merge");
    // The lock says `demo` comes from owner/repo (as the fake tool's
    // first check reports it).
    let lock = sandbox
        .root
        .join("home/.local/state/skills/.skill-lock.json");
    fs::create_dir_all(lock.parent().unwrap()).unwrap();
    fs::write(
        &lock,
        r#"{"version":3,"skills":{"demo":{"source":"owner/repo"}}}"#,
    )
    .unwrap();
    let (good, ok, _) = check_json(&sandbox, "check");
    assert!(ok, "{good}");
    // Now owner/repo fails and nothing else has an update.
    let (report, ok, _) = check_json(&sandbox, "partial-quiet");
    assert!(ok, "{report}");
    let result = &report["result"];
    assert_eq!(result["status"], "partial");
    assert_eq!(
        result["check"]["updates"],
        serde_json::json!([{"name": "demo"}])
    );
    assert_eq!(result["check"]["newInSources"][0]["source"], "owner/repo");
    assert!(
        result["check"]["warnings"][0]
            .as_str()
            .is_some_and(|w| w.contains("kept 2 earlier")),
        "{result}"
    );
    let cached: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(cache_file(&sandbox)).unwrap()).unwrap();
    assert_eq!(cached["updates"], serde_json::json!([{"name": "demo"}]));
}

#[test]
fn being_offline_is_a_network_error() {
    let sandbox = Sandbox::new("offline");
    let (report, ok, _) = check_json(&sandbox, "offline");
    assert!(!ok);
    assert_eq!(report["result"]["status"], "failed");
    assert_eq!(report["result"]["errorCode"], "network");
    let message = report["result"]["message"].as_str().unwrap_or_default();
    assert!(message.starts_with("network error"), "{message}");
    assert!(message.contains("EADDRNOTAVAIL"), "{message}");
}

#[test]
fn some_sources_failing_is_partial_and_still_cached() {
    let sandbox = Sandbox::new("partial");
    let (report, ok, _) = check_json(&sandbox, "partial");
    // A usable result: exit 0, status partial, the failed source named.
    assert!(ok);
    let result = &report["result"];
    assert_eq!(result["status"], "partial");
    assert!(result.get("errorCode").is_none(), "{result}");
    assert_eq!(
        result["check"]["failedSources"],
        serde_json::json!(["owner/one"])
    );
    assert_eq!(result["check"]["sourceCount"], 3);
    assert_eq!(
        result["check"]["updates"],
        serde_json::json!([{"name": "demo"}])
    );
    assert!(cache_file(&sandbox).exists());
    let human = sandbox.run("partial", &["skills", "check", "--yes"]);
    assert!(human.status.success());
    assert!(text(&human.stderr).contains("Partial result"));
}

#[test]
fn every_source_failing_is_a_failure_that_keeps_the_last_good_cache() {
    let sandbox = Sandbox::new("allfail");
    // A good result first.
    let (good, ok, _) = check_json(&sandbox, "check");
    assert!(ok, "{good}");
    let cached_before = fs::read_to_string(cache_file(&sandbox)).expect("cache");

    let (report, ok, _) = check_json(&sandbox, "allfail");
    assert!(!ok, "all sources failed must exit non-zero");
    let result = &report["result"];
    assert_eq!(result["status"], "failed");
    assert_eq!(result["errorCode"], "sources-failed");
    assert!(
        result["message"]
            .as_str()
            .is_some_and(|m| m.contains("no source could be checked")),
        "{result}"
    );
    assert_eq!(
        result["check"]["failedSources"],
        serde_json::json!(["owner/one", "owner/two"])
    );
    // The last good result is still there, with the failure noted on it.
    let cached: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(cache_file(&sandbox)).unwrap()).unwrap();
    assert_eq!(cached["updates"], serde_json::json!([{"name": "demo"}]));
    assert_eq!(cached["lastFailure"]["errorCode"], "sources-failed");
    assert!(cached["lastFailure"]["at"].is_string());
    let mut restored = cached.clone();
    restored.as_object_mut().unwrap().remove("lastFailure");
    assert_eq!(
        restored,
        serde_json::from_str::<serde_json::Value>(&cached_before).unwrap()
    );

    // A later good check clears the note.
    let (_, ok, _) = check_json(&sandbox, "check");
    assert!(ok);
    let cached: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(cache_file(&sandbox)).unwrap()).unwrap();
    assert!(cached.get("lastFailure").is_none());
}

#[test]
fn a_failed_check_with_no_cache_writes_none() {
    let sandbox = Sandbox::new("allfail-fresh");
    let (_, ok, _) = check_json(&sandbox, "allfail");
    assert!(!ok);
    assert!(!cache_file(&sandbox).exists(), "a failure is not a result");
}

#[test]
fn timeouts_stop_the_child_and_report_it() {
    let sandbox = Sandbox::new("slow");
    let started = std::time::Instant::now();
    let output = sandbox.run("slow", &["skills", "update", "--yes", "--timeout", "500ms"]);
    assert!(!output.status.success());
    assert!(started.elapsed() < std::time::Duration::from_secs(5));
    assert!(
        text(&output.stderr).contains("timed out"),
        "{}",
        text(&output.stderr)
    );
}

#[test]
fn a_timed_out_check_reports_the_timeout_code() {
    let sandbox = Sandbox::new("check-slow");
    let output = sandbox.run(
        "slow",
        &["skills", "check", "--yes", "--json", "--timeout", "500ms"],
    );
    assert!(!output.status.success());
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).expect("stdout is JSON");
    assert_eq!(report["result"]["status"], "failed");
    assert_eq!(report["result"]["errorCode"], "timeout");
}

#[test]
fn missing_npx_is_an_actionable_error() {
    let sandbox = Sandbox::new("nonpx");
    fs::remove_file(sandbox.root.join("bin/npx")).unwrap();
    let mut command = Command::new(env!("CARGO_BIN_EXE_loadglass"));
    let home = sandbox.root.join("home");
    let output = command
        .args([
            "manage",
            "skills",
            "check",
            "--yes",
            "--progress",
            "off",
            "--home",
        ])
        .arg(&home)
        .current_dir(sandbox.root.join("work"))
        .env_clear()
        .env("HOME", &home)
        .env("PATH", sandbox.root.join("bin"))
        .output()
        .unwrap();
    assert!(!output.status.success());
    let stderr = text(&output.stderr);
    assert!(stderr.contains("`npx` was not found on PATH"), "{stderr}");

    let json = Command::new(env!("CARGO_BIN_EXE_loadglass"))
        .args(["manage", "skills", "check", "--yes", "--json", "--home"])
        .arg(&home)
        .current_dir(sandbox.root.join("work"))
        .env_clear()
        .env("HOME", &home)
        .env("PATH", sandbox.root.join("bin"))
        .output()
        .unwrap();
    assert!(!json.status.success());
    let report: serde_json::Value = serde_json::from_slice(&json.stdout).expect("stdout is JSON");
    assert_eq!(report["result"]["status"], "failed");
    assert_eq!(report["result"]["errorCode"], "npx-missing");
}

#[test]
fn link_creates_a_symlink_only_with_yes() {
    let sandbox = Sandbox::new("link");
    let home = sandbox.root.join("home");
    let source = home.join(".claude/skills/web");
    fs::create_dir_all(&source).unwrap();
    fs::write(
        source.join("SKILL.md"),
        "---\nname: web\ndescription: d\n---\n",
    )
    .unwrap();
    let target = home.join(".cursor/skills/web");

    let dry = sandbox.run("ok", &["link", "web", "--to", "cursor"]);
    assert!(dry.status.success(), "{}", text(&dry.stderr));
    assert!(text(&dry.stdout).contains("Undo:"));
    assert!(
        fs::symlink_metadata(&target).is_err(),
        "dry run must not link"
    );

    let run = sandbox.run("ok", &["link", "web", "--to", "cursor", "--yes"]);
    assert!(run.status.success(), "{}", text(&run.stderr));
    assert_eq!(
        fs::read_link(&target).unwrap(),
        fs::canonicalize(&source).unwrap()
    );
    assert!(text(&run.stdout).contains("Undo: rm "));
    assert!(!sandbox.log().exists(), "link never runs npx");

    let again = sandbox.run("ok", &["link", "web", "--to", "cursor", "--yes"]);
    assert!(!again.status.success());
    assert!(text(&again.stderr).contains("already exists"));
}

/// A skill copied by hand into `~/.agents/skills` (no skills CLI lock entry)
/// and given to Claude Code through a relative symlink, the way a repo's
/// install script does it: `show` calls it yours, by hand, and `link` can
/// give it to every other agent without touching the original folder.
#[test]
fn a_hand_installed_skill_is_yours_and_links_to_other_agents() {
    let sandbox = Sandbox::new("hand-installed");
    let home = sandbox.root.join("home");
    let source = home.join(".agents/skills/handmade");
    fs::create_dir_all(&source).unwrap();
    fs::write(
        source.join("SKILL.md"),
        "---\nname: handmade\ndescription: Copied by an install script.\n---\n",
    )
    .unwrap();
    std::os::unix::fs::symlink(
        "../../.agents/skills/handmade",
        home.join(".claude/skills/handmade"),
    )
    .unwrap();
    let show = || {
        let output = Command::new(env!("CARGO_BIN_EXE_loadglass"))
            .args(["show", "handmade", "--home"])
            .arg(&home)
            .current_dir(sandbox.root.join("work"))
            .env_clear()
            .env("HOME", &home)
            .env("XDG_CONFIG_HOME", home.join(".config"))
            .env("XDG_STATE_HOME", home.join(".local/state"))
            .env("PATH", "/usr/bin:/bin")
            .output()
            .expect("run show");
        assert!(output.status.success(), "{}", text(&output.stderr));
        text(&output.stdout)
    };
    let before = show();
    assert!(
        before.contains("Installed by: you, by hand (no installer recorded)"),
        "{before}"
    );

    let canonical = fs::canonicalize(&source).unwrap();
    for (client, dir) in [
        ("cursor", ".cursor/skills"),
        ("gemini-cli", ".gemini/skills"),
        ("opencode", ".config/opencode/skills"),
    ] {
        let run = sandbox.run("ok", &["link", "handmade", "--to", client, "--yes"]);
        assert!(run.status.success(), "{client}: {}", text(&run.stderr));
        let target = home.join(dir).join("handmade");
        assert_eq!(fs::read_link(&target).unwrap(), canonical, "{client}");
    }
    assert!(source.join("SKILL.md").is_file(), "the original stays put");
    assert!(!sandbox.log().exists(), "link never runs npx");

    // Every new link points into the hand-copied folder, so it stays yours.
    let after = show();
    assert!(
        after.contains("Installed by: you, by hand (no installer recorded)"),
        "{after}"
    );
}

#[test]
fn update_and_remove_by_name_refuse_unknown_or_unowned_skills_before_npx() {
    let sandbox = Sandbox::new("owned");
    let skill = sandbox.root.join("home/.claude/skills/hand-made");
    fs::create_dir_all(&skill).unwrap();
    fs::write(
        skill.join("SKILL.md"),
        "---\nname: hand-made\ndescription: Not from the skills CLI.\n---\n",
    )
    .unwrap();
    for args in [
        ["skills", "update", "nope", "--yes"],
        ["skills", "update", "hand-made", "--yes"],
        ["skills", "remove", "hand-made", "--yes"],
    ] {
        let output = sandbox.run("ok", &args);
        let stderr = text(&output.stderr);
        assert!(!output.status.success(), "{args:?} must be refused");
        assert!(
            stderr.contains("no skill named") || stderr.contains("not installed by the skills CLI"),
            "{args:?}: {stderr}"
        );
        assert!(!sandbox.log().exists(), "{args:?} must not run npx");
    }
}

// ---------------------------------------------------------------- per-agent switches

fn codex_skill(sandbox: &Sandbox) -> (PathBuf, String) {
    let home = sandbox.root.join("home");
    let skill = home.join(".codex/skills/pdf");
    fs::create_dir_all(&skill).unwrap();
    fs::write(
        skill.join("SKILL.md"),
        "---\nname: pdf\ndescription: Work with PDFs.\n---\n",
    )
    .unwrap();
    let config = home.join(".codex/config.toml");
    let original = "# keep this comment\nmodel = \"demo\"\n\n[mcp_servers.docs]\ncommand = \"docs\"\nenv = { DOCS_TOKEN = \"DEMO-SECRET\" }\n".to_owned();
    fs::write(&config, &original).unwrap();
    (config, original)
}

#[test]
fn skill_disable_dry_run_shows_the_edit_and_changes_nothing() {
    let sandbox = Sandbox::new("toggle-dry");
    let (config, original) = codex_skill(&sandbox);
    let output = sandbox.run("ok", &["skills", "disable", "pdf", "--client", "codex"]);
    let stdout = text(&output.stdout);
    assert!(output.status.success(), "{}", text(&output.stderr));
    assert!(stdout.contains("skills.disable"), "{stdout}");
    assert!(stdout.contains("+[[skills.config]]"), "{stdout}");
    assert!(stdout.contains("+enabled = false"), "{stdout}");
    assert!(stdout.contains("Network:  no"), "{stdout}");
    assert!(!stdout.contains("DEMO-SECRET"), "{stdout}");
    // The home folder prints as `~`, in the File: line and the diff.
    assert!(
        stdout.contains("~/.codex/config.toml (edits it)"),
        "{stdout}"
    );
    assert!(stdout.contains("+path = \"~/.codex/skills/pdf"), "{stdout}");
    let home = sandbox.root.join("home").display().to_string();
    assert!(!stdout.contains(&home), "{stdout}");
    assert_eq!(fs::read_to_string(&config).unwrap(), original);
    assert!(!sandbox.log().exists());
}

#[test]
fn skill_disable_then_enable_round_trips_the_file() {
    let sandbox = Sandbox::new("toggle-yes");
    let (config, original) = codex_skill(&sandbox);
    let output = sandbox.run(
        "ok",
        &[
            "skills", "disable", "pdf", "--client", "codex", "--yes", "--json",
        ],
    );
    assert!(output.status.success(), "{}", text(&output.stderr));
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["result"]["status"], "done");
    let changed = report["result"]["diff"]["changed"].as_array().unwrap();
    assert_eq!(changed.len(), 1, "{report}");
    let edited = fs::read_to_string(&config).unwrap();
    assert!(edited.starts_with(&original), "{edited}");
    assert!(edited.contains("[[skills.config]]\npath = "), "{edited}");
    assert_eq!(
        fs::read_to_string(config.with_file_name("config.toml.loadglass.bak")).unwrap(),
        original
    );

    // Already off: nothing to do.
    let again = sandbox.run(
        "ok",
        &["skills", "disable", "pdf", "--client", "codex", "--yes"],
    );
    assert!(again.status.success(), "{}", text(&again.stderr));
    assert_eq!(fs::read_to_string(&config).unwrap(), edited);

    let output = sandbox.run(
        "ok",
        &["skills", "enable", "pdf", "--client", "codex", "--yes"],
    );
    assert!(output.status.success(), "{}", text(&output.stderr));
    assert_eq!(fs::read_to_string(&config).unwrap(), original);
}

#[test]
fn mcp_disable_flips_only_that_server_and_refusals_are_actionable() {
    let sandbox = Sandbox::new("toggle-mcp");
    let (config, _) = codex_skill(&sandbox);
    let output = sandbox.run(
        "ok",
        &["mcp", "disable", "docs", "--client", "codex", "--yes"],
    );
    assert!(output.status.success(), "{}", text(&output.stderr));
    let edited = fs::read_to_string(&config).unwrap();
    assert!(
        edited.contains("[mcp_servers.docs]\ncommand = \"docs\"\nenv = { DOCS_TOKEN = \"DEMO-SECRET\" }\nenabled = false\n"),
        "{edited}"
    );

    // Cursor has no documented per-skill switch.
    let refused = sandbox.run("ok", &["skills", "disable", "pdf", "--client", "cursor"]);
    assert!(!refused.status.success());
    assert!(
        text(&refused.stderr).contains("no per-skill on/off switch"),
        "{}",
        text(&refused.stderr)
    );

    // A broken file is refused and left alone.
    fs::write(&config, "model = \n").unwrap();
    let broken = sandbox.run(
        "ok",
        &["skills", "disable", "pdf", "--client", "codex", "--yes"],
    );
    assert!(!broken.status.success());
    assert!(
        text(&broken.stderr).contains("could not parse"),
        "{}",
        text(&broken.stderr)
    );
    assert_eq!(fs::read_to_string(&config).unwrap(), "model = \n");
}

#[test]
fn dedupe_links_copies_with_a_backup_and_undo_puts_them_back() {
    let sandbox = Sandbox::new("dedupe");
    let home = sandbox.root.join("home");
    let kept = home.join(".claude/skills/web");
    let other = home.join(".codex/skills/web");
    for (dir, body) in [(&kept, "kept"), (&other, "edited")] {
        fs::create_dir_all(dir).unwrap();
        fs::write(
            dir.join("SKILL.md"),
            format!("---\nname: web\ndescription: d\n---\n{body}\n"),
        )
        .unwrap();
    }
    let keep = kept.display().to_string();

    let dry = sandbox.run("ok", &["dedupe", "web", "--keep", &keep]);
    assert!(dry.status.success(), "{}", text(&dry.stderr));
    let plan = text(&dry.stdout);
    assert!(
        plan.contains("Replace:") && plan.contains("differs: SKILL.md"),
        "{plan}"
    );
    assert!(
        fs::symlink_metadata(&other).unwrap().is_dir(),
        "dry run changes nothing"
    );

    let run = sandbox.run("ok", &["dedupe", "web", "--keep", &keep, "--yes", "--json"]);
    assert!(run.status.success(), "{}", text(&run.stderr));
    let report: serde_json::Value = serde_json::from_slice(&run.stdout).unwrap();
    let result = &report["result"];
    assert_eq!(result["status"], "done", "{report}");
    assert_eq!(result["copies"][0]["status"], "linked");
    let backup = PathBuf::from(result["backup"].as_str().unwrap());
    assert!(backup.starts_with(home.join(".local/state/loadglass/backups")));
    assert!(result["undo"].as_str().unwrap().contains("undo-dedupe"));
    assert!(result["message"].as_str().unwrap().contains("Undo:"));
    assert_eq!(
        fs::read_link(&other).unwrap(),
        fs::canonicalize(&kept).unwrap()
    );
    let progress = text(&run.stderr);
    assert!(
        progress.contains(r#""message":"1/1 Backing up"#),
        "{progress}"
    );
    assert!(!sandbox.log().exists(), "dedupe never runs npx");

    let undo = sandbox.run("ok", &["undo-dedupe", "--yes"]);
    assert!(undo.status.success(), "{}", text(&undo.stderr));
    assert!(fs::symlink_metadata(&other).unwrap().is_dir());
    assert!(
        fs::read_to_string(other.join("SKILL.md"))
            .unwrap()
            .contains("edited")
    );
}

// ---------------------------------------------------------------- remove --from

fn write_skill(dir: &Path, name: &str, body: &str) {
    fs::create_dir_all(dir).unwrap();
    fs::write(
        dir.join("SKILL.md"),
        format!("---\nname: {name}\ndescription: d\n---\n{body}\n"),
    )
    .unwrap();
}

#[test]
fn remove_from_unlinks_a_link_and_backs_up_an_unowned_copy() {
    let sandbox = Sandbox::new("remove-from");
    let home = sandbox.root.join("home");
    let claude = home.join(".claude/skills/web");
    let codex = home.join(".codex/skills/web");
    let cursor = home.join(".cursor/skills/web");
    write_skill(&claude, "web", "kept");
    write_skill(&codex, "web", "edited");
    fs::create_dir_all(cursor.parent().unwrap()).unwrap();
    std::os::unix::fs::symlink(&claude, &cursor).unwrap();

    // A real folder another agent links to is refused: the link would dangle.
    let refused = sandbox.run("ok", &["skills", "remove", "web", "--from", "claude"]);
    assert!(!refused.status.success());
    assert!(
        text(&refused.stderr).contains("cursor link to it"),
        "{}",
        text(&refused.stderr)
    );

    // The link goes; the folder it points to stays.
    let dry = sandbox.run("ok", &["skills", "remove", "web", "--from", "cursor"]);
    assert!(dry.status.success(), "{}", text(&dry.stderr));
    assert!(text(&dry.stdout).contains("only the link is removed"));
    assert!(
        fs::symlink_metadata(&cursor).is_ok(),
        "dry run changes nothing"
    );
    let run = sandbox.run(
        "ok",
        &["skills", "remove", "web", "--from", "cursor", "--yes"],
    );
    assert!(run.status.success(), "{}", text(&run.stderr));
    assert!(fs::symlink_metadata(&cursor).is_err());
    assert!(claude.join("SKILL.md").is_file());

    // An unowned copy moves to the backup, shown with `~`.
    let dry = sandbox.run("ok", &["skills", "remove", "web", "--from", "codex"]);
    assert!(dry.status.success(), "{}", text(&dry.stderr));
    let plan = text(&dry.stdout);
    assert!(
        plan.contains("Remove:") && plan.contains("~/.codex/skills/web"),
        "{plan}"
    );
    assert!(plan.contains("~/.local/state/loadglass/backups"), "{plan}");
    assert!(
        !plan.contains(&home.display().to_string()),
        "paths are redacted: {plan}"
    );
    assert!(codex.is_dir(), "dry run changes nothing");

    let run = sandbox.run(
        "ok",
        &[
            "skills", "remove", "web", "--from", "codex", "--yes", "--json",
        ],
    );
    assert!(run.status.success(), "{}", text(&run.stderr));
    let report: serde_json::Value = serde_json::from_slice(&run.stdout).unwrap();
    assert_eq!(report["plan"]["action"], "skills.remove-copy", "{report}");
    assert_eq!(report["result"]["status"], "done", "{report}");
    assert_eq!(report["result"]["copies"][0]["status"], "removed");
    let backup = PathBuf::from(report["result"]["backup"].as_str().unwrap());
    assert!(backup.starts_with(home.join(".local/state/loadglass/backups")));
    assert!(fs::symlink_metadata(&codex).is_err(), "the copy is gone");
    assert!(claude.join("SKILL.md").is_file(), "other copies stay");
    assert!(
        !sandbox.log().exists(),
        "no npx for links and unowned copies"
    );

    let undo = sandbox.run("ok", &["undo-dedupe", "--yes"]);
    assert!(undo.status.success(), "{}", text(&undo.stderr));
    assert!(
        fs::read_to_string(codex.join("SKILL.md"))
            .unwrap()
            .contains("edited"),
        "undo-dedupe moves it back"
    );

    for (args, expected) in [
        (
            ["skills", "remove", "web", "--from", "nope"],
            "unknown client",
        ),
        (
            ["skills", "remove", "web", "--from", "cursor"],
            "cursor has no copy",
        ),
        (
            ["skills", "remove", "nope", "--from", "codex"],
            "no active skill",
        ),
    ] {
        let output = sandbox.run("ok", &args);
        assert!(!output.status.success(), "{args:?}");
        assert!(
            text(&output.stderr).contains(expected),
            "{args:?}: {}",
            text(&output.stderr)
        );
    }
}

#[test]
fn remove_from_routes_skills_cli_installs_to_skills_remove() {
    let sandbox = Sandbox::new("remove-from-cli");
    let home = sandbox.root.join("home");
    let shared = home.join(".agents/skills/lockd");
    write_skill(&shared, "lockd", "from the CLI");
    fs::write(
        home.join(".agents/.skill-lock.json"),
        r#"{"version":3,"skills":{"lockd":{"source":"acme/skills","sourceType":"github","installedAt":"2026-11-02T09:15:00.000Z","updatedAt":"2026-12-01T18:40:12.345Z"}}}"#,
    )
    .unwrap();
    let claude = home.join(".claude/skills/lockd");
    std::os::unix::fs::symlink(&shared, &claude).unwrap();

    // The CLI's own link: `skills remove --agent`, not a raw unlink.
    let run = sandbox.run(
        "ok",
        &["skills", "remove", "lockd", "--from", "claude", "--yes"],
    );
    assert!(run.status.success(), "{}", text(&run.stderr));
    let argv = logged(&sandbox.log());
    assert!(
        argv.windows(2).any(|w| w == ["--agent", "claude-code"]),
        "{argv:?}"
    );
    assert!(argv.contains(&"remove".to_owned()) && argv.contains(&"--global".to_owned()));
    assert!(
        fs::symlink_metadata(&claude).is_ok(),
        "only the skills CLI changes it"
    );

    // The shared folder: every agent, said so in the plan.
    let dry = sandbox.run("ok", &["skills", "remove", "lockd", "--from", "shared"]);
    assert!(dry.status.success(), "{}", text(&dry.stderr));
    let plan = text(&dry.stdout);
    assert!(plan.contains("every agent reading that folder"), "{plan}");
    assert!(!plan.contains("--agent"), "{plan}");

    // Codex reads the shared folder: say how to reach it instead.
    let codex = sandbox.run("ok", &["skills", "remove", "lockd", "--from", "codex"]);
    assert!(!codex.status.success());
    let message = text(&codex.stderr);
    assert!(
        message.contains("--from shared") || message.contains("has no copy"),
        "{message}"
    );
}

#[test]
fn remove_from_handles_a_symlinked_agent_folder_and_redacts_the_run() {
    let sandbox = Sandbox::new("remove-from-dotfiles");
    let home = sandbox.root.join("home");
    // `~/.claude/skills` is a link into a dotfiles repository; the skill
    // folder inside it is real.
    let dotfiles = home.join("dotfiles/skills");
    write_skill(&dotfiles.join("web"), "web", "mine");
    fs::remove_dir_all(home.join(".claude/skills")).unwrap();
    std::os::unix::fs::symlink(&dotfiles, home.join(".claude/skills")).unwrap();
    let home_text = home.display().to_string();

    let dry = sandbox.run("ok", &["skills", "remove", "web", "--from", "claude"]);
    assert!(dry.status.success(), "{}", text(&dry.stderr));
    let plan = text(&dry.stdout);
    assert!(
        plan.contains("skills.remove-copy"),
        "a real folder, not a link: {plan}"
    );

    let run = sandbox.run(
        "ok",
        &["skills", "remove", "web", "--from", "claude", "--yes"],
    );
    assert!(run.status.success(), "{}", text(&run.stderr));
    let out = text(&run.stdout);
    assert!(out.contains("✓ ~/.claude/skills/web"), "{out}");
    assert!(
        out.contains("Undo: loadglass manage undo-dedupe ~/"),
        "{out}"
    );
    assert!(
        !out.contains(&home_text),
        "execute output is redacted: {out}"
    );
    let progress = text(&run.stderr);
    assert!(
        !progress.contains(&home_text),
        "progress is redacted: {progress}"
    );
    assert!(!dotfiles.join("web").exists(), "moved to the backup");

    let preview = sandbox.run("ok", &["undo-dedupe"]);
    let preview = text(&preview.stdout);
    assert!(
        preview.contains("move ~/") && !preview.contains("remove the link"),
        "{preview}"
    );
    let undo = sandbox.run("ok", &["undo-dedupe", "--yes"]);
    assert!(undo.status.success(), "{}", text(&undo.stderr));
    assert!(dotfiles.join("web/SKILL.md").is_file());
}

#[test]
fn removing_a_folder_several_agents_read_says_they_all_lose_it() {
    let sandbox = Sandbox::new("remove-from-shared");
    let home = sandbox.root.join("home");
    write_skill(&home.join(".agents/skills/notes"), "notes", "hand-made");
    let dry = sandbox.run("ok", &["skills", "remove", "notes", "--from", "shared"]);
    assert!(dry.status.success(), "{}", text(&dry.stderr));
    let plan = text(&dry.stdout);
    assert!(
        plan.contains("Every agent reading this folder loses it"),
        "{plan}"
    );
    assert!(plan.contains("read this folder directly"), "{plan}");
    assert!(
        !plan.contains(&home.display().to_string()),
        "plan is redacted: {plan}"
    );

    // The unlink plan and its run are redacted too.
    let claude = home.join(".claude/skills/notes");
    std::os::unix::fs::symlink(home.join(".agents/skills/notes"), &claude).unwrap();
    let run = sandbox.run("ok", &["unlink", "notes", "--from", "claude", "--yes"]);
    assert!(run.status.success(), "{}", text(&run.stderr));
    let out = text(&run.stdout);
    assert!(out.contains("~/.claude/skills/notes"), "{out}");
    assert!(!out.contains(&home.display().to_string()), "{out}");
}
