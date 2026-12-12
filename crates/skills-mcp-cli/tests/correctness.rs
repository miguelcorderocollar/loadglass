//! Regression tests for output and filter correctness, run end to end against
//! a throwaway HOME with a minimal environment: nothing reads the real home.
#![cfg(unix)]

use serde_json::Value;
use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output};

struct Sandbox {
    root: PathBuf,
}

impl Sandbox {
    fn new(label: &str) -> Self {
        let root = std::env::temp_dir().join(format!("lg-correct-{label}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("home")).unwrap();
        fs::create_dir_all(root.join("work")).unwrap();
        Self { root }
    }

    fn home(&self) -> PathBuf {
        self.root.join("home")
    }

    fn write(&self, relative: &str, text: &str) {
        let path = self.home().join(relative);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    fn skill(&self, folder: &str, text: &str) {
        self.write(&format!(".claude/skills/{folder}/SKILL.md"), text);
    }

    fn run(&self, args: &[&str]) -> Output {
        self.run_env(args, &[])
    }

    fn run_env(&self, args: &[&str], env: &[(&str, &str)]) -> Output {
        let home = self.home();
        let mut command = Command::new(env!("CARGO_BIN_EXE_loadglass"));
        command
            .args(args)
            .arg("--home")
            .arg(&home)
            .current_dir(self.root.join("work"))
            .env_clear()
            .env("HOME", &home)
            .env("XDG_CONFIG_HOME", home.join(".config"))
            .env("XDG_DATA_HOME", home.join(".local/share"))
            .env("XDG_STATE_HOME", home.join(".local/state"))
            .env("XDG_CACHE_HOME", home.join(".cache"))
            .env("PATH", "/usr/bin:/bin");
        for (key, value) in env {
            command.env(key, value);
        }
        command.output().expect("run the CLI")
    }

    fn scan(&self, extra: &[&str]) -> Value {
        let mut args = vec!["scan", "--progress", "off"];
        args.extend_from_slice(extra);
        let output = self.run(&args);
        serde_json::from_slice(&output.stdout).unwrap_or_else(|error| {
            panic!(
                "scan output is not JSON ({error}): {}",
                String::from_utf8_lossy(&output.stderr)
            )
        })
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

fn by_name<'a>(records: &'a Value, key: &str, name: &str) -> &'a Value {
    records[key]
        .as_array()
        .unwrap()
        .iter()
        .find(|record| record["name"] == name)
        .unwrap_or_else(|| panic!("no {key} record named {name}"))
}

fn diagnostic_codes(snapshot: &Value) -> Vec<String> {
    snapshot["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| d["code"].as_str().unwrap().to_owned())
        .collect()
}

// Token-shaped values are assembled here so that no complete lookalike
// credential sits in the source.
fn slack_token() -> String {
    format!("xox{}-{}", "b", "1234567890-abcdefghij")
}
fn github_token() -> String {
    format!("gh{}_{}", "p", "A1".repeat(18))
}
fn aws_key() -> String {
    format!("AK{}{}", "IA", "ABCDEFGH12345678")
}

#[test]
fn secret_risk_follows_values_not_key_names() {
    let sandbox = Sandbox::new("secrets");
    let slack = slack_token();
    let github = github_token();
    let aws = aws_key();
    let config = serde_json::json!({"mcpServers": {
        "ref-env": {"command": "srv", "env": {"API_KEY": "${API_KEY}", "TOKEN": "$OTHER"}},
        "placeholder-env": {"command": "srv", "env": {"TOKEN": "<your-token>", "KEY": "{{API_KEY}}"}},
        "plain-env": {"command": "srv", "env": {"K": "plain", "NODE_ENV": "production"}},
        "ref-header": {"type": "http", "url": "https://example.test/mcp", "headers": {"Authorization": "Bearer ${TOKEN}"}},
        "literal-env": {"command": "srv", "env": {"API_KEY": "hunter2hunter2"}},
        "arg-token": {"command": "srv", "args": ["--token", slack]},
        "arg-flag-value": {"command": "srv", "args": [format!("--api-key={aws}")]},
        "bare-arg": {"command": "srv", "args": [github]},
        "url-password": {"type": "http", "url": "https://user:pass123@example.test/mcp"},
    }});
    sandbox.write(".claude.json", &config.to_string());
    let output = sandbox.run(&["scan", "--progress", "off"]);
    let raw = text(&output.stdout);
    let snapshot: Value = serde_json::from_str(&raw).unwrap();
    for name in ["ref-env", "placeholder-env", "plain-env", "ref-header"] {
        assert_eq!(
            by_name(&snapshot, "mcps", name)["hasSecretRisk"],
            false,
            "{name} must not be flagged"
        );
    }
    for name in [
        "literal-env",
        "arg-token",
        "arg-flag-value",
        "bare-arg",
        "url-password",
    ] {
        assert_eq!(
            by_name(&snapshot, "mcps", name)["hasSecretRisk"],
            true,
            "{name} must be flagged"
        );
    }
    for secret in [
        slack.as_str(),
        github.as_str(),
        aws.as_str(),
        "hunter2hunter2",
        "pass123",
    ] {
        assert!(!raw.contains(secret), "{secret} leaked into the snapshot");
    }
    let doctor = sandbox.run(&["doctor", "--progress", "off"]);
    let report = text(&doctor.stdout);
    assert!(report.contains("literal-env") && report.contains("url-password"));
    assert!(!report.contains("ref-env") && !report.contains("plain-env"));
    for secret in [
        slack.as_str(),
        github.as_str(),
        aws.as_str(),
        "hunter2hunter2",
        "pass123",
    ] {
        assert!(!report.contains(secret), "{secret} leaked into doctor");
    }
}

#[test]
fn toml_servers_are_judged_by_value_too() {
    let sandbox = Sandbox::new("toml");
    sandbox.write(
        ".codex/config.toml",
        "[mcp_servers.fine]\ncommand = \"srv\"\n[mcp_servers.fine.env]\nAPI_KEY = \"${API_KEY}\"\n\n[mcp_servers.leaky]\ncommand = \"srv\"\n[mcp_servers.leaky.env]\nAPI_KEY = \"hunter2hunter2\"\n",
    );
    let output = sandbox.run(&["scan", "--progress", "off"]);
    let raw = text(&output.stdout);
    let snapshot: Value = serde_json::from_str(&raw).unwrap();
    assert_eq!(by_name(&snapshot, "mcps", "fine")["hasSecretRisk"], false);
    assert_eq!(by_name(&snapshot, "mcps", "leaky")["hasSecretRisk"], true);
    assert!(!raw.contains("hunter2hunter2"));
}

#[test]
fn skill_frontmatter_is_parsed_strictly_and_reported_when_malformed() {
    let sandbox = Sandbox::new("frontmatter");
    sandbox.skill(
        "commented",
        "---\nname: pdf-tools # the real name\ndescription: \"Reads PDFs\" # trailing\n---\nBody\n",
    );
    sandbox.skill(
        "broken",
        "---\nname: [unclosed\ndescription: \"oops\n---\nBody\n",
    );
    sandbox.skill(
        "unclosed",
        "---\nname: stolen\n\n# Heading\ndescription: from the body\n",
    );
    let scan = sandbox.run(&["scan", "--progress", "off"]);
    // The skills were read and listed, so unreadable fields do not make the
    // scan partial.
    assert_eq!(scan.status.code(), Some(0), "{}", text(&scan.stderr));
    let snapshot: Value = serde_json::from_slice(&scan.stdout).unwrap();
    assert_eq!(snapshot["scan"]["status"], "complete");
    let commented = by_name(&snapshot, "skills", "pdf-tools");
    assert_eq!(commented["summary"], "Reads PDFs");
    // Malformed frontmatter keeps the skill, named after its folder.
    let broken = by_name(&snapshot, "skills", "broken");
    assert!(!broken["summary"].as_str().unwrap().contains("oops"));
    let unclosed = by_name(&snapshot, "skills", "unclosed");
    assert_ne!(unclosed["name"], "stolen");
    let invalid: Vec<&Value> = snapshot["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|d| d["code"] == "skill-frontmatter-invalid")
        .collect();
    assert_eq!(invalid.len(), 2, "{invalid:?}");
    let messages = invalid
        .iter()
        .map(|d| d["message"].as_str().unwrap())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(messages.contains("unclosed") && messages.contains("no closing"));
}

#[test]
fn oversized_skills_stay_listed_with_a_marker() {
    let sandbox = Sandbox::new("oversize");
    sandbox.skill(
        "huge-skill",
        &format!(
            "---\nname: huge-skill\ndescription: d\n---\n{}\n",
            "x".repeat(4000)
        ),
    );
    let snapshot = sandbox.scan(&["--max-file-bytes", "1000"]);
    let skill = by_name(&snapshot, "skills", "huge-skill");
    assert!(
        skill["summary"]
            .as_str()
            .unwrap()
            .contains("Too large to read")
    );
    assert!(diagnostic_codes(&snapshot).contains(&"file-too-large".to_owned()));
}

#[test]
fn lock_entries_without_an_installed_folder_get_a_diagnostic() {
    let sandbox = Sandbox::new("lock");
    sandbox.write(
        ".agents/skills/present/SKILL.md",
        "---\nname: present\ndescription: d\n---\n",
    );
    sandbox.write(
        ".agents/.skill-lock.json",
        r#"{"version":3,"skills":{"present":{"source":"a/b","sourceType":"github"},"ghost":{"source":"a/b","sourceType":"github"}}}"#,
    );
    let scan = sandbox.run(&["scan", "--progress", "off"]);
    // Informational: the scan read everything, so it is complete and exits 0.
    assert_eq!(scan.status.code(), Some(0), "{}", text(&scan.stderr));
    let snapshot: Value = serde_json::from_slice(&scan.stdout).unwrap();
    assert_eq!(snapshot["scan"]["status"], "complete");
    let notes: Vec<&str> = snapshot["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|d| d["code"] == "skills.lock.entry.not_installed")
        .map(|d| d["message"].as_str().unwrap())
        .collect();
    assert_eq!(notes.len(), 1, "{notes:?}");
    assert!(notes[0].contains("`ghost`") && notes[0].contains("not installed"));
    // `query` and `ls` agree: no partial exit, no partial hint.
    let query = sandbox.run(&["query", "--progress", "off"]);
    assert_eq!(query.status.code(), Some(0));
    let ls = sandbox.run(&["ls", "--progress", "off"]);
    assert!(!text(&ls.stderr).contains("partial scan"));
    // `doctor` still shows it, as a note, and does not fail.
    let doctor = sandbox.run(&["doctor", "--progress", "off"]);
    assert_eq!(doctor.status.code(), Some(0));
    let report = text(&doctor.stdout);
    assert!(
        report.contains("lists `ghost` but it is not installed"),
        "{report}"
    );
    assert!(report.contains("0 errors, 0 warnings, 1 note"), "{report}");
}

#[test]
fn effective_view_shortens_every_path_it_prints() {
    let sandbox = Sandbox::new("effective-paths");
    let skill = "---\nname: dup\ndescription: d\n---\n";
    sandbox.skill("dup", skill);
    sandbox.write(".agents/skills/dup/SKILL.md", skill);
    sandbox.write(
        ".claude/settings.json",
        r#"{"skillOverrides":{"dup":"off"}}"#,
    );
    let project = sandbox.root.join("proj");
    fs::create_dir_all(project.join(".claude/skills/dup")).unwrap();
    fs::write(project.join(".claude/skills/dup/SKILL.md"), skill).unwrap();
    let root = sandbox.root.display().to_string();
    for client in ["claude", "codex"] {
        for kind in ["skills", "mcps"] {
            let output = sandbox.run(&[
                "ls",
                kind,
                "--for",
                client,
                "--all",
                "--workspace",
                project.to_str().unwrap(),
                "--progress",
                "off",
            ]);
            let stdout = text(&output.stdout);
            assert!(!stdout.contains(&root), "{client} {kind}: {stdout}");
        }
    }
}

#[test]
fn toml_syntax_errors_keep_their_words_apart() {
    let sandbox = Sandbox::new("toml-error");
    sandbox.write(
        ".codex/config.toml",
        "[mcp_servers.broken\ncommand = \"x\"\n",
    );
    let snapshot = sandbox.scan(&[]);
    let message = snapshot["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .find(|d| d["code"] == "invalid-mcp-config")
        .expect("a TOML diagnostic")["message"]
        .as_str()
        .unwrap()
        .to_owned();
    assert!(message.contains("line 1"), "{message}");
    assert!(!message.contains("headerexpected"), "{message}");
}

#[test]
fn long_path_arguments_are_not_redacted() {
    let sandbox = Sandbox::new("uuid-path");
    let log = format!(
        "{}/.npm/_logs/3f2b8c1e-9d4a-4e6b-8a1c-0b7d5e2f4a90/2026-12-01T10_00_00_000Z-debug-0.log",
        sandbox.home().display()
    );
    sandbox.write(
        ".claude.json",
        &serde_json::json!({"mcpServers": {"logs": {"command": format!("node {log} --verbose")}}})
            .to_string(),
    );
    let snapshot = sandbox.scan(&[]);
    let endpoint = by_name(&snapshot, "mcps", "logs")["endpoint"]
        .as_str()
        .unwrap();
    assert!(
        endpoint.contains("3f2b8c1e-9d4a-4e6b-8a1c-0b7d5e2f4a90"),
        "{endpoint}"
    );
    assert!(!endpoint.contains("[redacted]"));
}

#[test]
fn unknown_filter_values_are_usage_errors_with_the_valid_list() {
    let sandbox = Sandbox::new("filters");
    sandbox.skill("demo", "---\nname: demo\ndescription: d\n---\n");
    for (args, flag, valid) in [
        (vec!["ls", "--for", "nosuchclient"], "--for", "claude"),
        (vec!["query", "--client", "nosuch"], "--client", "codex"),
        (
            vec!["query", "--installed-by", "bogus"],
            "--installed-by",
            "skills-cli",
        ),
        (vec!["query", "--state", "bogus"], "--state", "disabled"),
        (vec!["ls", "--owner", "bogus"], "--owner", "harness"),
        (vec!["ls", "--client", "nosuch"], "--client", "cursor"),
    ] {
        let output = sandbox.run(&args);
        assert_eq!(output.status.code(), Some(2), "{args:?}");
        let stderr = text(&output.stderr);
        assert!(
            stderr.contains("unknown value") && stderr.contains(flag),
            "{stderr}"
        );
        assert!(stderr.contains(valid), "{args:?}: {stderr}");
        assert!(output.stdout.is_empty(), "{args:?} printed to stdout");
    }
    // Valid values still work, in any case.
    let ok = sandbox.run(&[
        "query",
        "--progress",
        "off",
        "--client",
        "CLAUDE",
        "--state",
        "Active",
    ]);
    assert!(
        matches!(ok.status.code(), Some(0 | 3)),
        "{}",
        text(&ok.stderr)
    );
}

#[test]
fn show_json_for_a_missing_name_fails_with_an_error_object() {
    let sandbox = Sandbox::new("show-missing");
    sandbox.skill("demo", "---\nname: demo\ndescription: d\n---\n");
    let human = sandbox.run(&["show", "nosuch", "--progress", "off"]);
    assert_eq!(human.status.code(), Some(1));
    let json = sandbox.run(&["show", "nosuch", "--json", "--progress", "off"]);
    assert_eq!(json.status.code(), Some(1));
    let body: Value = serde_json::from_slice(&json.stdout).unwrap();
    assert_eq!(body["error"]["code"], "not-found");
    assert_eq!(body["error"]["query"], "nosuch");
    assert_eq!(body["skills"], serde_json::json!([]));
    // A name that exists still exits 0.
    let found = sandbox.run(&["show", "demo", "--json", "--progress", "off"]);
    assert!(found.status.success());
    assert!(serde_json::from_slice::<Value>(&found.stdout).unwrap()["error"].is_null());
}

#[test]
fn ls_hints_on_stderr_when_the_scan_was_partial() {
    let sandbox = Sandbox::new("ls-partial");
    sandbox.skill("demo", "---\nname: demo\ndescription: d\n---\n");
    let clean = sandbox.run(&["ls", "--progress", "off"]);
    assert!(clean.status.success());
    assert!(!text(&clean.stderr).contains("partial scan"));
    sandbox.write(".codex/config.toml", "[mcp_servers.broken\n");
    let partial = sandbox.run(&["ls", "--progress", "off"]);
    assert_eq!(partial.status.code(), Some(0));
    let stderr = text(&partial.stderr);
    assert!(
        stderr.contains("partial scan: 1 problem, run `loadglass doctor`"),
        "{stderr}"
    );
    assert!(text(&partial.stdout).contains("demo"));
}

#[test]
fn show_and_query_tables_shorten_the_home_directory() {
    let sandbox = Sandbox::new("tilde");
    sandbox.skill("demo", "---\nname: demo\ndescription: d\n---\n");
    let home = sandbox.home().display().to_string();
    let show = text(&sandbox.run(&["show", "demo", "--progress", "off"]).stdout);
    assert!(
        show.contains("File:") && show.contains("~/.claude/skills/demo/SKILL.md"),
        "{show}"
    );
    assert!(!show.contains(&home), "{show}");
    let table = text(
        &sandbox
            .run(&[
                "query",
                "--progress",
                "off",
                "--format",
                "table",
                "--kind",
                "skills",
            ])
            .stdout,
    );
    assert!(
        table.contains("\t~/.claude/skills/demo/SKILL.md\t"),
        "{table}"
    );
    assert!(!table.contains(&home), "{table}");
}

#[test]
fn diff_never_prints_terminal_escapes_from_a_snapshot() {
    let sandbox = Sandbox::new("diff-escape");
    sandbox.skill("demo", "---\nname: demo\ndescription: d\n---\n");
    let mut baseline = sandbox.scan(&[]);
    let skill = baseline["skills"][0].as_object_mut().unwrap();
    skill["path"] = Value::String("/tmp/\u{1b}[31mred\u{1b}[0m/SKILL.md".into());
    skill["name"] = Value::String("evil\u{7}name\u{1b}]0;title\u{7}".into());
    let baseline_path = sandbox.root.join("old.json");
    fs::write(&baseline_path, serde_json::to_string(&baseline).unwrap()).unwrap();
    let new_path = sandbox.root.join("new.json");
    fs::write(
        &new_path,
        serde_json::to_string(&sandbox.scan(&[])).unwrap(),
    )
    .unwrap();
    let output = sandbox.run(&[
        "diff",
        baseline_path.to_str().unwrap(),
        new_path.to_str().unwrap(),
    ]);
    assert!(output.status.success(), "{}", text(&output.stderr));
    let stdout = text(&output.stdout);
    assert!(
        !stdout.contains('\u{1b}') && !stdout.contains('\u{7}'),
        "{stdout:?}"
    );
    // The JSON view keeps the exact value, escaped by the serializer.
    let json = sandbox.run(&[
        "diff",
        "--json",
        baseline_path.to_str().unwrap(),
        new_path.to_str().unwrap(),
    ]);
    assert!(!text(&json.stdout).contains('\u{1b}'));
    assert!(text(&json.stdout).contains("\\u001b"));
}

#[test]
fn diff_shortens_home_and_keeps_the_end_of_long_paths() {
    let sandbox = Sandbox::new("diff-paths");
    let folder = "a-rather-long-skill-folder-name-for-wrapping";
    sandbox.skill(folder, "---\nname: wide\ndescription: d\n---\n");
    let with = sandbox.root.join("with.json");
    fs::write(&with, serde_json::to_string(&sandbox.scan(&[])).unwrap()).unwrap();
    fs::remove_dir_all(sandbox.home().join(".claude/skills").join(folder)).unwrap();
    let without = sandbox.root.join("without.json");
    fs::write(&without, serde_json::to_string(&sandbox.scan(&[])).unwrap()).unwrap();
    let output = sandbox.run_env(
        &["diff", with.to_str().unwrap(), without.to_str().unwrap()],
        &[("COLUMNS", "100")],
    );
    let stdout = text(&output.stdout);
    let row = stdout
        .lines()
        .find(|line| line.contains("wide"))
        .unwrap_or_else(|| panic!("no row for the removed skill: {stdout}"));
    assert!(row.contains("~/") || row.contains('~'), "{row}");
    assert!(
        row.contains('…') && row.trim_end().ends_with("SKILL.md"),
        "{row}"
    );
    assert!(
        !row.contains(&sandbox.home().display().to_string()),
        "{row}"
    );
}

#[test]
fn unsupported_snapshot_versions_are_named_before_missing_fields() {
    let sandbox = Sandbox::new("schema");
    let path = sandbox.root.join("future.json");
    fs::write(&path, r#"{"schemaVersion": 99, "skills": []}"#).unwrap();
    for args in [
        vec!["query", "--input", path.to_str().unwrap()],
        vec!["diff", path.to_str().unwrap(), path.to_str().unwrap()],
    ] {
        let output = sandbox.run(&args);
        assert_eq!(output.status.code(), Some(1), "{args:?}");
        let stderr = text(&output.stderr);
        assert!(
            stderr.contains("unsupported snapshot schema 99"),
            "{stderr}"
        );
        assert!(stderr.contains("newer Loadglass"), "{stderr}");
        assert!(!stderr.contains("missing field"), "{stderr}");
    }
}

#[test]
fn frontmatter_with_escapes_and_stray_brackets_keeps_its_text() {
    let sandbox = Sandbox::new("frontmatter-text");
    sandbox.skill(
        "cafe",
        "---\nname: \"Caf\\u00e9\"\ndescription: [Internal] Don't use this\n---\nBody\n",
    );
    let snapshot = sandbox.scan(&[]);
    let skill = by_name(&snapshot, "skills", "Café");
    assert_eq!(skill["summary"], "[Internal] Don't use this");
    assert!(!diagnostic_codes(&snapshot).contains(&"skill-frontmatter-invalid".to_owned()));
}

#[test]
fn filter_values_match_whatever_their_case() {
    let sandbox = Sandbox::new("filter-case");
    sandbox.skill("demo", "---\nname: demo\ndescription: d\n---\n");
    for args in [
        vec!["ls", "--for", "Claude"],
        vec!["ls", "--for", "CLAUDE", "--json"],
    ] {
        let mut full = args.clone();
        full.extend(["--progress", "off"]);
        let output = sandbox.run(&full);
        assert!(output.status.success(), "{}", text(&output.stderr));
        assert!(text(&output.stdout).contains("demo"), "{args:?}");
    }
    let owner = sandbox.run(&["ls", "--owner", "Mine", "--progress", "off"]);
    assert!(text(&owner.stdout).contains("demo"));
}

#[test]
fn secrets_in_command_strings_are_redacted_when_flagged() {
    let sandbox = Sandbox::new("command-redaction");
    sandbox.write(
        ".claude.json",
        &serde_json::json!({"mcpServers": {
            "env-word": {"command": "API_KEY=abcdef12345 srv --flag"},
            "quoted": {"command": "srv --api-key \"abc def\" --ok"},
            "db": {"command": "srv", "env": {"DATABASE_URL": "postgres://u:PW1234@h/db"}},
        }})
        .to_string(),
    );
    let output = sandbox.run(&["scan", "--progress", "off"]);
    let raw = text(&output.stdout);
    let snapshot: Value = serde_json::from_str(&raw).unwrap();
    for name in ["env-word", "quoted", "db"] {
        assert_eq!(
            by_name(&snapshot, "mcps", name)["hasSecretRisk"],
            true,
            "{name}"
        );
    }
    for secret in ["abcdef12345", "abc def", "def", "PW1234"] {
        assert!(!raw.contains(secret), "{secret} leaked");
    }
    assert!(
        by_name(&snapshot, "mcps", "quoted")["endpoint"]
            .as_str()
            .unwrap()
            .ends_with("--ok")
    );
}
