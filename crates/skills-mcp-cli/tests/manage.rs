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
        Command::new(env!("CARGO_BIN_EXE_skills-mcp-visualizer"))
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
    let output = sandbox.run("fail", &["skills", "check", "--yes"]);
    // `skills check` treats exit 1 as "updates available", not a failure.
    assert!(output.status.success(), "{}", text(&output.stderr));
    assert!(text(&output.stderr).contains("reported updates"));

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
fn missing_npx_is_an_actionable_error() {
    let sandbox = Sandbox::new("nonpx");
    fs::remove_file(sandbox.root.join("bin/npx")).unwrap();
    let mut command = Command::new(env!("CARGO_BIN_EXE_skills-mcp-visualizer"));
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
