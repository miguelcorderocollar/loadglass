//! Golden-snapshot tests: one synthetic home and workspace per supported
//! client under `fixtures/golden/<client>/`.
//!
//! Each fixture is scanned by the built binary with `scan` and with
//! `ls --for <client> --json` (skills and MCP servers). The combined output is
//! normalized to be portable across machines and compared with
//! `fixtures/golden/<client>/expected.json`.
//!
//! Regenerate the golden files after an intended behavior change with:
//!
//! ```sh
//! UPDATE_GOLDEN=1 cargo test -p loadglass-cli --test golden
//! ```
//!
//! The child process never sees the real home: its environment is cleared and
//! `HOME` points at the fixture home.

use serde_json::{Map, Value};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Every client id in `crates/inventory-core/src/registry.rs` and
/// `discovery.rs`. A new client must add a fixture directory here.
const CLIENTS: &[&str] = &[
    "amp",
    "antigravity",
    "claude",
    "claude-desktop",
    "cline-cli",
    "codex",
    "copilot",
    "cowork",
    "crush",
    "cursor",
    "factory-droid",
    "gemini-cli",
    "grok-build",
    "junie",
    "kilo-code",
    "kiro-cli",
    "opencode",
    "pi",
    "qwen-code",
    "roo-code",
    "shared",
    "vscode",
    "windsurf",
    "zed",
];

/// Fake secret values seeded into the fixtures. None may appear in any output.
const CANARIES: &[&str] = &["sk-test-REDACT-ME", "REDACT-ME"];

/// Placeholder that replaces the absolute fixture directory.
const FIXTURE: &str = "<FIXTURE>";

fn golden_root() -> PathBuf {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/golden");
    fs::canonicalize(&root).unwrap_or(root)
}

struct Run {
    code: i32,
    stdout: String,
}

fn run(client_dir: &Path, args: &[&str]) -> Run {
    run_with(client_dir, args, None)
}

/// Like `run`, with `LOADGLASS_CONFIG` pointing at `config` when given.
fn run_with(client_dir: &Path, args: &[&str], config: Option<&Path>) -> Run {
    let home = client_dir.join("home");
    let workspace = client_dir.join("workspace");
    let mut command = Command::new(env!("CARGO_BIN_EXE_loadglass"));
    command
        .args(args)
        .arg("--home")
        .arg(&home)
        .arg("--workspace")
        .arg(&workspace)
        .args(["--progress", "off"])
        .current_dir(&workspace)
        // Drop XDG_*, CODEX_HOME, CLAUDE_CONFIG_DIR, COPILOT_HOME, and every
        // other override so the scan reads only the fixture.
        .env_clear()
        .env("HOME", &home)
        .env("PATH", "/usr/bin:/bin")
        .env("NO_COLOR", "1");
    if let Some(config) = config {
        command.env("LOADGLASS_CONFIG", config);
    }
    let output = command.output().expect("run loadglass");
    let stdout = String::from_utf8(output.stdout).expect("utf-8 stdout");
    let stderr = String::from_utf8_lossy(&output.stderr);
    for canary in CANARIES {
        assert!(
            !stdout.contains(canary) && !stderr.contains(canary),
            "secret canary `{canary}` leaked from `{}` for {}",
            args.join(" "),
            client_dir.display()
        );
    }
    Run {
        code: output.status.code().unwrap_or(-1),
        stdout,
    }
}

fn parse(run: &Run, what: &str) -> Value {
    serde_json::from_str(&run.stdout)
        .unwrap_or_else(|error| panic!("{what} did not print JSON ({error}): {}", run.stdout))
}

/// A scan without `scan.clients`: that is the same agent catalog in every
/// scan, checked once in `scan_lists_the_agent_catalog` instead of in every
/// fixture.
fn parse_scan(run: &Run) -> Value {
    let mut doc = parse(run, "scan");
    let catalog = doc["scan"]
        .as_object_mut()
        .and_then(|meta| meta.remove("clients"));
    assert!(
        catalog.is_some_and(|clients| clients.as_array().is_some_and(|list| !list.is_empty())),
        "scan.clients is missing"
    );
    doc
}

/// Collect the client's scan and effective views into one document.
fn capture(client: &str, client_dir: &Path) -> Value {
    let scan = run(client_dir, &["scan", "--format", "json"]);
    let skills = run(client_dir, &["ls", "--for", client, "--all", "--json"]);
    let mcps = run(
        client_dir,
        &["ls", "mcps", "--for", client, "--all", "--json"],
    );
    let mut doc = Map::new();
    doc.insert("scanExitCode".into(), scan.code.into());
    doc.insert("scan".into(), parse_scan(&scan));
    doc.insert("lsForSkills".into(), parse(&skills, "ls --for"));
    doc.insert("lsForMcps".into(), parse(&mcps, "ls mcps --for"));
    Value::Object(doc)
}

// ---------------------------------------------------------------- normalizer

/// Make a captured document portable:
///
/// - the absolute fixture directory (raw and canonical) becomes `<FIXTURE>`;
/// - scan timestamps, durations, the per-scan `contentFingerprint`, and host
///   details (`producer.version`, `os`, `arch`) are blanked;
/// - `<prefix>-<32 hex>` ids and fingerprints, which hash absolute paths, are
///   replaced by `<prefix>-#N` aliases numbered in document order, so
///   cross-references between records stay checkable;
/// - arrays of objects are sorted by their content with hashes masked.
fn normalize(value: Value, client_dir: &Path) -> Value {
    let mut roots = vec![client_dir.display().to_string()];
    if let Ok(canonical) = fs::canonicalize(client_dir) {
        roots.push(canonical.display().to_string());
    }
    roots.sort_by_key(|root| std::cmp::Reverse(root.len()));
    let mut value = scrub(value, &roots, None);
    let mut aliases = BTreeMap::new();
    alias_hashes(&mut value, &mut aliases);
    value
}

fn scrub(value: Value, roots: &[String], key: Option<&str>) -> Value {
    match value {
        Value::String(text) => {
            if matches!(key, Some("contentFingerprint")) {
                return Value::String("<per-scan>".into());
            }
            let mut text = text;
            for root in roots {
                text = text.replace(root.as_str(), FIXTURE);
            }
            Value::String(text)
        }
        Value::Object(map) => {
            let mut out = Map::new();
            for (k, v) in map {
                let v = match k.as_str() {
                    "startedAt" | "completedAt" | "durationMs" | "elapsedMs" | "os" | "arch" => {
                        Value::String("<volatile>".into())
                    }
                    "version" if out.contains_key("name") && is_producer(&out) => {
                        Value::String("<volatile>".into())
                    }
                    _ => scrub(v, roots, Some(&k)),
                };
                out.insert(k, v);
            }
            Value::Object(out)
        }
        Value::Array(items) => {
            let mut items: Vec<Value> = items
                .into_iter()
                .map(|item| scrub(item, roots, key))
                .collect();
            if items.iter().all(Value::is_object) {
                items.sort_by_cached_key(|item| mask_hashes(&item.to_string()));
            }
            Value::Array(items)
        }
        other => other,
    }
}

fn is_producer(map: &Map<String, Value>) -> bool {
    map.get("name").and_then(Value::as_str) == Some("skills-mcp")
}

/// Byte ranges of `-<32 lowercase hex>` hash suffixes in `text`.
fn hash_spans(text: &str) -> Vec<(usize, usize)> {
    let bytes = text.as_bytes();
    let mut spans = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'-' && i + 33 <= bytes.len() {
            let hex = &bytes[i + 1..i + 33];
            let bounded = bytes.get(i + 33).is_none_or(|b| !b.is_ascii_alphanumeric());
            if bounded && hex.iter().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')) {
                spans.push((i + 1, i + 33));
                i += 33;
                continue;
            }
        }
        i += 1;
    }
    spans
}

fn mask_hashes(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut last = 0;
    for (start, end) in hash_spans(text) {
        out.push_str(&text[last..start]);
        out.push('#');
        last = end;
    }
    out.push_str(&text[last..]);
    out
}

fn alias_hashes(value: &mut Value, aliases: &mut BTreeMap<String, usize>) {
    match value {
        Value::String(text) => {
            let spans = hash_spans(text);
            if spans.is_empty() {
                return;
            }
            let mut out = String::with_capacity(text.len());
            let mut last = 0;
            for (start, end) in spans {
                out.push_str(&text[last..start]);
                let next = aliases.len() + 1;
                let n = *aliases.entry(text[start..end].to_owned()).or_insert(next);
                out.push_str(&format!("#{n}"));
                last = end;
            }
            out.push_str(&text[last..]);
            *text = out;
        }
        Value::Object(map) => map.values_mut().for_each(|v| alias_hashes(v, aliases)),
        Value::Array(items) => items.iter_mut().for_each(|v| alias_hashes(v, aliases)),
        _ => {}
    }
}

// --------------------------------------------------------------------- diff

/// A compact line diff (LCS) showing only changed lines with a little context.
fn compact_diff(expected: &str, actual: &str) -> String {
    let a: Vec<&str> = expected.lines().collect();
    let b: Vec<&str> = actual.lines().collect();
    let mut lcs = vec![vec![0u32; b.len() + 1]; a.len() + 1];
    for i in (0..a.len()).rev() {
        for j in (0..b.len()).rev() {
            lcs[i][j] = if a[i] == b[j] {
                lcs[i + 1][j + 1] + 1
            } else {
                lcs[i + 1][j].max(lcs[i][j + 1])
            };
        }
    }
    let mut ops = Vec::new();
    let (mut i, mut j) = (0, 0);
    while i < a.len() || j < b.len() {
        if i < a.len() && j < b.len() && a[i] == b[j] {
            ops.push((' ', i + 1, a[i]));
            i += 1;
            j += 1;
        } else if i < a.len() && (j == b.len() || lcs[i + 1][j] >= lcs[i][j + 1]) {
            ops.push(('-', i + 1, a[i]));
            i += 1;
        } else {
            ops.push(('+', j + 1, b[j]));
            j += 1;
        }
    }
    let changed: Vec<usize> = (0..ops.len()).filter(|&k| ops[k].0 != ' ').collect();
    let mut out = String::new();
    let mut shown = 0;
    let mut last: Option<usize> = None;
    for &k in &changed {
        let start = k.saturating_sub(2);
        for (c, &(op, line, text)) in ops.iter().enumerate().take(k + 1).skip(start) {
            if last.is_some_and(|l| c <= l) {
                continue;
            }
            if last.is_some_and(|l| c > l + 1) || (last.is_none() && c > 0) {
                out.push_str("  ...\n");
            }
            out.push_str(&format!("{op}{line:>5} {text}\n"));
            last = Some(c);
            shown += 1;
        }
        if shown > 120 {
            out.push_str("  ... (diff truncated)\n");
            break;
        }
    }
    out
}

// -------------------------------------------------------------------- tests

#[test]
fn every_supported_client_has_a_golden_fixture() {
    let mut on_disk: Vec<String> = fs::read_dir(golden_root())
        .expect("fixtures/golden exists")
        .flatten()
        .filter(|entry| entry.path().is_dir())
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    on_disk.sort();
    let mut expected: Vec<String> = CLIENTS.iter().map(|c| (*c).to_owned()).collect();
    expected.sort();
    assert_eq!(
        on_disk, expected,
        "fixtures/golden/<client> must match CLIENTS"
    );
}

#[test]
fn golden_snapshots_match_per_client() {
    let update = std::env::var_os("UPDATE_GOLDEN").is_some_and(|v| v == "1");
    let mut failures = Vec::new();
    for client in CLIENTS {
        let dir = golden_root().join(client);
        let doc = normalize(capture(client, &dir), &dir);
        let text = serde_json::to_string_pretty(&doc).expect("serialize") + "\n";

        assert!(
            !text.contains(&golden_root().display().to_string()),
            "{client}: absolute fixture path survived normalization"
        );
        let records = ["skills", "mcps", "plugins", "marketplaces"]
            .iter()
            .flat_map(|kind| doc["scan"][kind].as_array().cloned().unwrap_or_default())
            .filter(|record| record["client"] == *client || record["primaryClient"] == *client)
            .count();
        assert!(
            records > 0,
            "{client}: fixture produced no records for the client"
        );

        let path = dir.join("expected.json");
        if update {
            fs::write(&path, &text).expect("write golden");
            continue;
        }
        match fs::read_to_string(&path) {
            Ok(expected) if expected == text => {}
            Ok(expected) => failures.push(format!(
                "{client}: {} differs (- expected, + actual)\n{}",
                path.display(),
                compact_diff(&expected, &text)
            )),
            Err(error) => {
                failures.push(format!("{client}: cannot read {}: {error}", path.display()))
            }
        }
    }
    assert!(
        failures.is_empty(),
        "{}\n\nIf the change is intended, regenerate with:\n  UPDATE_GOLDEN=1 cargo test -p loadglass-cli --test golden",
        failures.join("\n\n")
    );
}

/// Hidden agents (ADR-021): the `claude` fixture has Claude Code and GitHub
/// Copilot installed; `fixtures/hidden-agents/config.toml` hides Copilot.
#[test]
fn hidden_agents_golden() {
    let dir = golden_root().join("claude");
    let fixture = golden_root().join("../hidden-agents");
    let config = fixture.join("config.toml");
    let scan = run_with(&dir, &["scan", "--format", "json"], Some(&config));
    let explicit = run_with(
        &dir,
        &["ls", "--for", "copilot", "--all", "--json"],
        Some(&config),
    );
    let mut doc = Map::new();
    doc.insert("scanExitCode".into(), scan.code.into());
    doc.insert("scan".into(), parse_scan(&scan));
    doc.insert("lsForCopilot".into(), parse(&explicit, "ls --for copilot"));
    let doc = normalize(Value::Object(doc), &dir);
    let text = serde_json::to_string_pretty(&doc).expect("serialize") + "\n";

    let hidden = &doc["scan"]["scan"];
    assert_eq!(hidden["hiddenClients"], serde_json::json!(["copilot"]));
    assert_eq!(hidden["detectedClients"], serde_json::json!(["claude"]));
    let mentions_copilot = |kind: &str| {
        doc["scan"][kind].as_array().is_some_and(|records| {
            records
                .iter()
                .any(|r| r.to_string().contains("\"copilot\""))
        })
    };
    for kind in [
        "sources",
        "skills",
        "mcps",
        "plugins",
        "marketplaces",
        "diagnostics",
    ] {
        assert!(
            !mentions_copilot(kind),
            "{kind} still names the hidden agent"
        );
    }
    assert!(
        explicit.stdout.contains("\"status\""),
        "an explicit --for still resolves a hidden agent"
    );

    // `--show-hidden` gives back exactly the unhidden golden scan.
    let all = run_with(
        &dir,
        &["scan", "--format", "json", "--show-hidden"],
        Some(&config),
    );
    let all = normalize(parse(&all, "scan --show-hidden"), &dir);
    let plain = normalize(
        parse(&run(&dir, &["scan", "--format", "json"]), "scan"),
        &dir,
    );
    assert_eq!(
        all, plain,
        "--show-hidden must equal a scan with nothing hidden"
    );

    let path = fixture.join("expected.json");
    if std::env::var_os("UPDATE_GOLDEN").is_some_and(|v| v == "1") {
        fs::write(&path, &text).expect("write golden");
        return;
    }
    let expected = fs::read_to_string(&path).unwrap_or_default();
    assert!(
        expected == text,
        "{} differs (- expected, + actual)\n{}\nIf intended: UPDATE_GOLDEN=1 cargo test -p loadglass-cli --test golden",
        path.display(),
        compact_diff(&expected, &text)
    );
}

#[test]
fn scan_lists_the_agent_catalog() {
    let scan = parse(
        &run(&golden_root().join("zed"), &["scan", "--format", "json"]),
        "scan",
    );
    let clients = scan["scan"]["clients"].as_array().expect("scan.clients");
    let ids: Vec<&str> = clients.iter().filter_map(|c| c["id"].as_str()).collect();
    for client in CLIENTS.iter().filter(|c| **c != "shared") {
        assert!(ids.contains(client), "{client} missing from scan.clients");
    }
    assert!(ids.contains(&"grok-bot"));
    let cursor = clients.iter().find(|c| c["id"] == "cursor").unwrap();
    assert_eq!(
        cursor,
        &serde_json::json!({
            "id": "cursor", "label": "Grok Build (Cursor)", "mark": "CU", "logo": "cursor",
            "skillsTarget": true, "mcpTarget": true
        })
    );
    let crush = clients.iter().find(|c| c["id"] == "crush").unwrap();
    assert_eq!(crush["mcpTarget"], false, "add-mcp cannot target Crush");
    let mut marks: Vec<&str> = clients.iter().filter_map(|c| c["mark"].as_str()).collect();
    marks.sort_unstable();
    let count = marks.len();
    marks.dedup();
    assert_eq!(marks.len(), count, "marks must be unique");
}

/// `--home` must not read the real configuration through XDG variables:
/// not the hidden-agents preference, not the skills lock.
#[test]
fn home_flag_ignores_xdg_paths_outside_the_home() {
    let root =
        std::env::temp_dir().join(format!("loadglass-home-isolation-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let home = root.join("sandbox");
    let real = root.join("real");
    let skill = home.join(".agents/skills/dropped");
    fs::create_dir_all(&skill).unwrap();
    fs::write(
        skill.join("SKILL.md"),
        "---\nname: dropped\ndescription: d\n---\n",
    )
    .unwrap();
    fs::create_dir_all(home.join(".claude/skills")).unwrap();
    // The "real" config hides Claude Code, and the "real" lock claims the
    // skill for the skills CLI.
    fs::create_dir_all(real.join("config/loadglass")).unwrap();
    fs::write(
        real.join("config/loadglass/config.toml"),
        "hidden_clients = [\"claude\"]\n",
    )
    .unwrap();
    fs::create_dir_all(real.join("state/skills")).unwrap();
    fs::write(
        real.join("state/skills/.skill-lock.json"),
        r#"{"version":3,"skills":{"dropped":{"source":"acme/skills","sourceType":"github"}}}"#,
    )
    .unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_loadglass"))
        .args(["scan", "--format", "json", "--progress", "off", "--home"])
        .arg(&home)
        .current_dir(&home)
        .env_clear()
        .env("HOME", &real)
        .env("PATH", "/usr/bin:/bin")
        .env("XDG_CONFIG_HOME", real.join("config"))
        .env("XDG_STATE_HOME", real.join("state"))
        .env("XDG_CACHE_HOME", real.join("cache"))
        .env("XDG_DATA_HOME", real.join("data"))
        .output()
        .expect("run loadglass");
    let scan: Value = serde_json::from_slice(&output.stdout).expect("scan JSON");
    let _ = fs::remove_dir_all(&root);
    assert!(
        scan["scan"]["hiddenClients"].is_null(),
        "the real hidden-agents preference leaked: {}",
        scan["scan"]
    );
    let dropped = scan["skills"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["name"] == "dropped")
        .expect("dropped skill");
    assert!(
        dropped.get("lockfileProvenance").is_none(),
        "the real skills lock leaked"
    );
    // Hand-copied into the fixture's own shared root: yours, not the
    // leaked lock's `skills-cli`.
    assert_eq!(dropped["control"]["installedBy"], "user");
}

#[test]
fn normalizer_masks_paths_hashes_and_volatile_fields() {
    let dir = Path::new("/tmp/fx");
    let input = serde_json::json!({
        "producer": {"name": "skills-mcp", "version": "9.9.9", "os": "linux", "arch": "x86_64"},
        "scan": {"startedAt": "2026-01-01T00:00:00Z", "cwd": "/tmp/fx/workspace"},
        "skills": [
            {"id": "skill-bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb", "name": "b", "contentFingerprint": "x"},
            {"id": "skill-aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa", "name": "a", "ref": "skill-bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb"}
        ]
    });
    let out = normalize(input, dir);
    assert_eq!(out["producer"]["version"], "<volatile>");
    assert_eq!(out["producer"]["os"], "<volatile>");
    assert_eq!(out["scan"]["startedAt"], "<volatile>");
    assert_eq!(out["scan"]["cwd"], "<FIXTURE>/workspace");
    // Sorted by content with hashes masked; aliases follow document order and
    // keep cross-references intact.
    assert_eq!(out["skills"][0]["name"], "b");
    assert_eq!(out["skills"][0]["contentFingerprint"], "<per-scan>");
    assert_eq!(out["skills"][0]["id"], "skill-#1");
    assert_eq!(out["skills"][1]["id"], "skill-#2");
    assert_eq!(out["skills"][1]["ref"], "skill-#1");
}
