//! `loadglass files` and `loadglass read` against `fixtures/reader/home`,
//! always with `--home`: the child never sees the real home.
//!
//! The JSON output is compared with `fixtures/reader/expected/*.json`.
//! Regenerate them after an intended contract change with:
//!
//! ```sh
//! UPDATE_GOLDEN=1 cargo test -p loadglass-cli --test reader
//! ```

use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/reader")
}

fn run(args: &[&str]) -> Output {
    let home = fixtures().join("home");
    Command::new(env!("CARGO_BIN_EXE_loadglass"))
        .args(args)
        .arg("--home")
        .arg(&home)
        .args(["--progress", "off"])
        .env_clear()
        .env("HOME", &home)
        .env("XDG_CONFIG_HOME", home.join(".config"))
        .env("XDG_STATE_HOME", home.join(".local/state"))
        .env("PATH", "/usr/bin:/bin")
        .env("NO_COLOR", "1")
        .output()
        .expect("run loadglass")
}

fn json(args: &[&str]) -> (Value, Output) {
    let output = run(args);
    let value = serde_json::from_slice(&output.stdout).unwrap_or_else(|error| {
        panic!(
            "{args:?}: invalid JSON ({error}): {}",
            String::from_utf8_lossy(&output.stdout)
        )
    });
    (value, output)
}

/// Replace the machine-specific absolute fixture path.
fn portable(mut value: Value) -> Value {
    let root = fs::canonicalize(fixtures()).unwrap().display().to_string();
    if let Some(file) = value.get_mut("file") {
        let text = file.as_str().unwrap().replace(&root, "<fixtures>");
        *file = Value::String(text);
    }
    value
}

fn golden(name: &str, actual: &Value) {
    let path = fixtures().join("expected").join(name);
    let text = serde_json::to_string_pretty(actual).unwrap() + "\n";
    if std::env::var_os("UPDATE_GOLDEN").is_some() {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, text).unwrap();
        return;
    }
    let expected = fs::read_to_string(&path)
        .unwrap_or_else(|_| panic!("missing {}; run with UPDATE_GOLDEN=1", path.display()));
    assert_eq!(
        text, expected,
        "{name} differs; run with UPDATE_GOLDEN=1 if intended"
    );
}

#[test]
fn files_json_matches_the_golden_tree() {
    let (value, output) = json(&["files", "kitchen-sink", "--json"]);
    assert!(output.status.success());
    assert_eq!(value["skill"], "kitchen-sink");
    assert_eq!(value["root"], "~/.claude/skills/kitchen-sink");
    golden("files-kitchen-sink.json", &value);
}

#[test]
fn read_json_matches_the_golden_files() {
    for (path, name) in [
        (None, "read-skill-md.json"),
        (Some("config/settings.json"), "read-settings-json.json"),
        (Some("scripts/run.py"), "read-run-py.json"),
        (Some("assets/logo.png"), "read-logo-png.json"),
        (Some("assets/font.ttf"), "read-font-ttf.json"),
        (Some("data/latin1.txt"), "read-latin1-txt.json"),
    ] {
        let mut args = vec!["read", "kitchen-sink"];
        args.extend(path);
        args.push("--json");
        let (value, output) = json(&args);
        assert!(output.status.success(), "{args:?}");
        golden(name, &portable(value));
    }
}

#[test]
fn read_json_masks_secrets_unless_revealed() {
    let (masked, _) = json(&["read", "kitchen-sink", "config/settings.json", "--json"]);
    let text = masked.to_string();
    assert!(!text.contains("abc123def456ghi789jkl"));
    assert!(!text.contains("s3cretpass"));
    assert_eq!(masked["secretCount"], 2);
    assert_eq!(masked["secretsRevealed"], false);
    let (revealed, _) = json(&[
        "read",
        "kitchen-sink",
        "config/settings.json",
        "--json",
        "--reveal",
    ]);
    assert!(revealed.to_string().contains("abc123def456ghi789jkl"));
    assert_eq!(revealed["secretsRevealed"], true);
}

#[test]
fn big_files_are_truncated_with_the_total_size() {
    let (value, output) = json(&["read", "kitchen-sink", "data/big.txt", "--json"]);
    assert!(output.status.success());
    assert_eq!(value["kind"], "text");
    assert_eq!(value["truncated"], true);
    assert!(value["size"].as_u64().unwrap() > 512 * 1024);
}

#[test]
fn errors_are_json_objects_with_a_code_and_a_nonzero_exit() {
    for (args, code) in [
        (
            vec!["read", "kitchen-sink", "escape-file.txt", "--json"],
            "outside-folder",
        ),
        (
            vec!["read", "kitchen-sink", "../twin/SKILL.md", "--json"],
            "outside-folder",
        ),
        (
            vec!["read", "kitchen-sink", "/etc/hostname", "--json"],
            "outside-folder",
        ),
        (
            vec!["read", "kitchen-sink", "missing.md", "--json"],
            "not-found",
        ),
        (
            vec!["read", "kitchen-sink", "scripts", "--json"],
            "is-folder",
        ),
        (vec!["read", "no-such-skill", "--json"], "not-found"),
        (vec!["files", "no-such-skill", "--json"], "not-found"),
        (vec!["read", "twin", "--json"], "ambiguous"),
        (vec!["files", "twin", "--json"], "ambiguous"),
    ] {
        let (value, output) = json(&args);
        assert_eq!(output.status.code(), Some(1), "{args:?}");
        assert_eq!(value["error"]["code"], code, "{args:?}: {value}");
        let message = value["error"]["message"].as_str().unwrap();
        assert!(!message.is_empty());
        assert!(
            !message.contains(fixtures().to_str().unwrap()),
            "{args:?}: paths are shortened: {message}"
        );
    }
    let (value, _) = json(&["read", "twin", "--json"]);
    let message = value["error"]["message"].as_str().unwrap();
    assert!(message.contains("--from claude | codex"), "{message}");
}

#[test]
fn from_picks_one_copy_like_manage_link() {
    let (claude, output) = json(&["read", "twin", "--from", "claude", "--json"]);
    assert!(output.status.success());
    let (codex, _) = json(&["read", "twin", "--from", "codex", "--json"]);
    assert!(claude.to_string().contains("Claude copy."));
    assert!(codex.to_string().contains("Codex copy."));
    let (tree, output) = json(&["files", "twin", "--from", "codex", "--json"]);
    assert!(output.status.success());
    assert_eq!(tree["root"], "~/.codex/skills/twin");
}

#[test]
fn human_output_lists_the_tree_and_prints_the_text() {
    let output = run(&["files", "kitchen-sink"]);
    assert!(output.status.success());
    let text = String::from_utf8(output.stdout).unwrap();
    assert!(text.starts_with("kitchen-sink  ~/.claude/skills/kitchen-sink\n"));
    assert!(text.contains("  SKILL.md  302 B\n"));
    assert!(text.contains("node_modules/  (5 entries, not listed)"));
    assert!(
        text.contains("escape -> ../../../../outside  (outside the skill folder, not followed)")
    );
    assert!(!text.contains(".git"));

    let output = run(&["read", "kitchen-sink", "config/settings.json"]);
    assert!(output.status.success());
    let text = String::from_utf8(output.stdout).unwrap();
    assert!(text.contains("\"apiKey\": \"*********************\""));
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(stderr.contains("2 literal secrets masked"), "{stderr}");

    let output = run(&["read", "kitchen-sink", "assets/font.ttf"]);
    let text = String::from_utf8(output.stdout).unwrap();
    assert_eq!(
        text,
        "assets/font.ttf: binary (font/ttf), 22 B; no preview\n"
    );
}

#[test]
fn the_published_schema_lists_every_token_class_and_kind() {
    let schema_of = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_loadglass"))
            .args(args)
            .env_clear()
            .output()
            .expect("run loadglass schema")
    };
    let output = schema_of(&["schema", "reader"]);
    assert!(output.status.success());
    let schema: Value = serde_json::from_slice(&output.stdout).unwrap();
    let classes: Vec<&str> = schema["$defs"]["tokenClass"]["enum"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap())
        .collect();
    let core: Vec<&str> = inventory_core::reader::TokenClass::ALL
        .iter()
        .map(|class| class.as_str())
        .collect();
    assert_eq!(classes, core);
    let kinds = schema["$defs"]["file"]["properties"]["kind"]["enum"].to_string();
    for kind in ["markdown", "code", "text", "image", "binary", "too_large"] {
        assert!(kinds.contains(kind), "{kind}");
    }
    // The snapshot schema is still the default.
    let output = schema_of(&["schema"]);
    let snapshot: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert!(
        snapshot["$id"]
            .as_str()
            .unwrap()
            .contains("inventory-snapshot-v3")
    );
}

#[test]
fn a_linked_skill_md_is_read_from_the_installed_folder_only() {
    // `linked-skill-md/SKILL.md -> outside/SKILL.md`; `outside/` also holds
    // `private.txt` and `dir/x.txt`, which must never be listed or read.
    let (tree, output) = json(&["files", "outside-skill", "--json"]);
    assert!(output.status.success(), "{tree}");
    assert_eq!(tree["root"], "~/.claude/skills/linked-skill-md");
    let paths: Vec<&str> = tree["entries"]
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| entry["path"].as_str().unwrap())
        .collect();
    assert_eq!(paths, ["SKILL.md", "scripts", "scripts/own.sh"]);
    assert_eq!(tree["entries"][0]["kind"], "link");
    assert_eq!(tree["entries"][0]["inside"], false);

    let (value, output) = json(&["read", "outside-skill", "--json"]);
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(value["error"]["code"], "outside-folder");
    assert_eq!(value["error"]["path"], "SKILL.md");
    for path in ["private.txt", "dir/x.txt"] {
        let (value, output) = json(&["read", "outside-skill", path, "--json"]);
        assert_eq!(output.status.code(), Some(1), "{path}");
        assert_eq!(value["error"]["code"], "not-found", "{path}");
        assert!(!value.to_string().contains("secret") && !value.to_string().contains("inner"));
    }
    let (value, output) = json(&["read", "outside-skill", "scripts/own.sh", "--json"]);
    assert!(output.status.success(), "{value}");
}

#[test]
fn non_ascii_lines_do_not_crash_read() {
    let (value, output) = json(&["read", "kitchen-sink", "reference/i18n.md", "--json"]);
    assert!(output.status.success(), "exit {:?}", output.status.code());
    assert_eq!(
        value["lines"][0][0]["text"]
            .as_str()
            .unwrap()
            .chars()
            .next(),
        Some('G')
    );
    let output = run(&["read", "kitchen-sink", "reference/i18n.md"]);
    assert!(output.status.success());
    assert!(
        String::from_utf8(output.stdout)
            .unwrap()
            .starts_with("Größe: 10\n")
    );
}
