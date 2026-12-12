//! `manage plugin … --yes` end to end against a fake `claude` first on PATH.
//!
//! The fake stands in for Claude Code's own CLI in a throwaway HOME: it
//! records its argv and, on `plugin uninstall`, drops the plugin from
//! `installed_plugins.json` the way Claude Code does. Nothing touches the
//! real HOME, and no real agent command ever runs: PATH is the sandbox's
//! own `bin` and nothing else.
#![cfg(unix)]

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::process::{Command, Output};

const FAKE_CLAUDE: &str = r#"#!/bin/sh
for arg in "$@"; do printf '%s\n' "$arg"; done > "$FAKE_LOG"
case "$FAKE_MODE" in
  ok)
    printf '{"version":2,"plugins":{}}\n' > "$HOME/.claude/plugins/installed_plugins.json"
    echo "fake claude: uninstalled $3"
    exit 0 ;;
  fail)
    echo "fake claude: plugin \"$3\" is not installed at scope user" >&2
    exit 1 ;;
esac
"#;

struct Sandbox {
    root: PathBuf,
}

impl Sandbox {
    fn new(label: &str) -> Self {
        let root =
            std::env::temp_dir().join(format!("smv-manage-plugin-{label}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let home = root.join("home");
        let cache = home.join(".claude/plugins/cache/market/demo-plugin/1.0.0");
        fs::create_dir_all(cache.join(".claude-plugin")).unwrap();
        fs::create_dir_all(cache.join("skills/demo-skill")).unwrap();
        fs::write(
            cache.join(".claude-plugin/plugin.json"),
            r#"{"name":"demo-plugin","version":"1.0.0","description":"Demo."}"#,
        )
        .unwrap();
        fs::write(
            cache.join("skills/demo-skill/SKILL.md"),
            "---\nname: demo-skill\ndescription: Bundled.\n---\n",
        )
        .unwrap();
        fs::write(
            home.join(".claude/plugins/installed_plugins.json"),
            format!(
                r#"{{"version":2,"plugins":{{"demo-plugin@market":[{{"scope":"user","installPath":"{}","version":"1.0.0"}}]}}}}"#,
                cache.display()
            ),
        )
        .unwrap();
        fs::write(
            home.join(".claude/settings.json"),
            r#"{"enabledPlugins":{"demo-plugin@market":true}}"#,
        )
        .unwrap();
        // A Cursor marketplace plugin: no command exists for it.
        let figma = home.join(".cursor/plugins/cache/cursor-public/figma/abc");
        fs::create_dir_all(figma.join(".cursor-plugin")).unwrap();
        fs::write(
            figma.join(".cursor-plugin/plugin.json"),
            r#"{"name":"figma","version":"2.0.0"}"#,
        )
        .unwrap();
        fs::create_dir_all(root.join("bin")).unwrap();
        fs::create_dir_all(root.join("work")).unwrap();
        let claude = root.join("bin/claude");
        fs::write(&claude, FAKE_CLAUDE).unwrap();
        fs::set_permissions(&claude, fs::Permissions::from_mode(0o755)).unwrap();
        Self { root }
    }

    fn log(&self) -> PathBuf {
        self.root.join("claude.log")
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
            // Only the sandbox's own bin: a real agent CLI installed on the
            // machine (for example /usr/bin/claude) must never run here.
            .env("PATH", self.root.join("bin"))
            .env("FAKE_LOG", self.log())
            .env("FAKE_MODE", mode)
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

#[test]
fn dry_run_prints_the_agents_command_and_runs_nothing() {
    let sandbox = Sandbox::new("dry");
    let output = sandbox.run("ok", &["plugin", "remove", "demo-plugin"]);
    assert!(output.status.success(), "{}", text(&output.stderr));
    let stdout = text(&output.stdout);
    assert!(
        stdout.contains("claude plugin uninstall demo-plugin@market --scope user"),
        "{stdout}"
    );
    assert!(stdout.contains("also removes its 1 skill"), "{stdout}");
    assert!(!sandbox.log().exists(), "a dry run must not run the agent");
}

#[test]
fn yes_runs_the_agent_then_rescans_and_reports_what_left() {
    let sandbox = Sandbox::new("ok");
    let output = sandbox.run(
        "ok",
        &["plugin", "remove", "demo-plugin", "--yes", "--json"],
    );
    let stderr = text(&output.stderr);
    assert!(output.status.success(), "{stderr}");
    let logged = fs::read_to_string(sandbox.log()).unwrap();
    assert_eq!(
        logged.lines().collect::<Vec<_>>(),
        [
            "plugin",
            "uninstall",
            "demo-plugin@market",
            "--scope",
            "user"
        ]
    );
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).expect("json");
    assert_eq!(report["result"]["status"], "done");
    // The plugin and its skill are no longer loaded (now a stale cache).
    assert!(
        report["result"]["diff"]["summary"]["changed"]
            .as_u64()
            .unwrap_or(0)
            + report["result"]["diff"]["summary"]["removed"]
                .as_u64()
                .unwrap_or(0)
            > 0,
        "{report}"
    );
    for step in ["plan", "check-tool", "run", "rescan", "diff", "done"] {
        assert!(
            stderr.contains(&format!("\"phase\":\"{step}\"")),
            "missing {step}: {stderr}"
        );
    }
}

#[test]
fn agent_failures_surface_exit_status_and_its_last_lines() {
    let sandbox = Sandbox::new("fail");
    let output = sandbox.run("fail", &["plugin", "disable", "demo-plugin", "--yes"]);
    assert_eq!(output.status.code(), Some(1));
    let stderr = text(&output.stderr);
    assert!(stderr.contains("exited with status 1"), "{stderr}");
    assert!(
        stderr.contains("is not installed at scope user"),
        "{stderr}"
    );
}

#[test]
fn agents_without_a_command_are_refused_with_steps_before_anything_runs() {
    let sandbox = Sandbox::new("cursor");
    let output = sandbox.run("ok", &["plugin", "remove", "figma", "--yes"]);
    assert_eq!(output.status.code(), Some(1));
    let stderr = text(&output.stderr);
    assert!(
        stderr.contains("Grok Build or Grok Bot has no command"),
        "{stderr}"
    );
    assert!(
        stderr.contains("1. Open Grok Build (formerly Cursor) or Grok Bot"),
        "{stderr}"
    );
    assert!(!sandbox.log().exists());
}

#[test]
fn a_missing_agent_binary_is_an_actionable_error() {
    let sandbox = Sandbox::new("missing");
    fs::remove_file(sandbox.root.join("bin/claude")).unwrap();
    let output = sandbox.run("ok", &["plugin", "remove", "demo-plugin", "--yes"]);
    assert_eq!(output.status.code(), Some(1));
    let stderr = text(&output.stderr);
    assert!(
        stderr.contains("`claude` was not found on PATH"),
        "{stderr}"
    );
}
