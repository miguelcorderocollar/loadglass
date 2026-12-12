//! Runs `loadglass manage …` off the UI thread, dry run first.
//!
//! 1. `manage ARGS --json --progress off` returns the plan (nothing runs).
//! 2. Only after the user confirms: `manage ARGS --yes --json --progress
//!    jsonl`. Progress events on stderr (`plan`, `check-tool`, `run`,
//!    `rescan`, `diff`, `done`/`failed`) drive the step display; other stderr
//!    lines are the tool's own output, of which the last few are kept for
//!    the error message. Stdout carries the JSON report.
//!
//! Nothing goes through a shell; argv comes from `manage.rs`. Output is
//! read with a size cap. Stopping sends SIGINT to the CLI process this
//! module started (never by name); the CLI then stops its child group.

use serde::Deserialize;
use std::collections::{BTreeMap, VecDeque};
use std::io::{BufRead, BufReader, Read};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Bounded reads: the JSON report is small; anything larger is not ours.
const MAX_STDOUT: u64 = 4 * 1024 * 1024;
const TAIL_LINES: usize = 8;
/// A dry run scans at most once (30 s CLI default); leave headroom.
const DRY_RUN_TIMEOUT: Duration = Duration::from_secs(90);

/// Steps the CLI reports with `--progress jsonl`, in order. A link has no
/// tool to find, so it skips `check-tool`; `skills check` changes nothing,
/// so it reads the result instead of rescanning.
pub const STEPS: [&str; 5] = ["plan", "check-tool", "run", "rescan", "diff"];
pub const LINK_STEPS: [&str; 4] = ["plan", "run", "rescan", "diff"];
pub const CHECK_STEPS: [&str; 4] = ["plan", "check-tool", "run", "parse"];

/// `manage skills check`: the read-only update check.
pub fn is_check(args: &[String]) -> bool {
    args.len() == 2 && args[0] == "skills" && args[1] == "check"
}

/// `(1-based step, total)` for a progress step of a plan.
pub fn step_position(step: &str, steps: &[&str]) -> (usize, usize) {
    let index = steps.iter().position(|s| *s == step).unwrap_or(0);
    (index + 1, steps.len())
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CommandPlan {
    pub program: String,
    #[serde(default)]
    pub argv: Vec<String>,
    #[serde(default)]
    pub env: BTreeMap<String, String>,
    #[serde(default)]
    pub network: bool,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LinkPlan {
    pub source: String,
    pub target: String,
    #[serde(default)]
    pub creates_parent: bool,
    #[serde(default)]
    pub operation: String,
    #[serde(default)]
    pub undo: String,
}

/// One config file a per-agent switch edits (`manage skills|mcp
/// disable|enable`): the CLI's redacted unified diff of exactly that edit.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct EditPlan {
    pub path: String,
    #[serde(default)]
    pub creates: bool,
    #[serde(default)]
    pub backup: Option<String>,
    #[serde(default)]
    pub diff: Vec<String>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Plan {
    pub action: String,
    #[serde(default)]
    pub explanation: String,
    pub command: Option<CommandPlan>,
    pub link: Option<LinkPlan>,
    /// `dedupe` / `undo-dedupe`: the copies to replace or restore.
    #[serde(default)]
    pub dedupe: Option<Box<crate::dedupe::DedupePlan>>,
    #[serde(default)]
    pub notes: Vec<String>,
    /// Config edits Loadglass makes itself (per-agent switches).
    #[serde(default)]
    pub edits: Vec<EditPlan>,
    /// How to undo the edits (`manage … enable …`).
    #[serde(default)]
    pub undo: Option<String>,
}

impl Plan {
    /// The command as a shell would show it (display only; never executed
    /// through a shell).
    pub fn command_line(&self) -> Option<String> {
        let command = self.command.as_ref()?;
        let mut words = vec![quote(&command.program)];
        words.extend(command.argv.iter().map(|a| quote(a)));
        Some(words.join(" "))
    }

    pub fn network(&self) -> bool {
        self.command.as_ref().is_some_and(|c| c.network)
    }

    /// Runs without an external tool (no `check-tool` step): a link or a
    /// config edit.
    pub fn native(&self) -> bool {
        self.command.is_none() && (self.link.is_some() || !self.edits.is_empty())
    }
}

/// Text without ANSI escape sequences (the tool may colour its lines).
pub fn strip_ansi(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c == '\x1b' {
            if chars.next() == Some('[') {
                for c in chars.by_ref() {
                    if ('@'..='~').contains(&c) {
                        break;
                    }
                }
            }
        } else if !c.is_control() {
            out.push(c);
        }
    }
    out
}

fn quote(word: &str) -> String {
    let plain = !word.is_empty()
        && word
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "-_./@:=+^~%,".contains(c));
    if plain {
        word.to_owned()
    } else {
        format!("'{}'", word.replace('\'', "'\\''"))
    }
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DiffSummary {
    #[serde(default)]
    pub added: usize,
    #[serde(default)]
    pub removed: usize,
    #[serde(default)]
    pub changed: usize,
    #[serde(default)]
    pub new_diagnostics: usize,
    #[serde(default)]
    pub resolved_diagnostics: usize,
}

impl DiffSummary {
    pub fn is_empty(&self) -> bool {
        self.added + self.removed + self.changed + self.new_diagnostics + self.resolved_diagnostics
            == 0
    }
}

#[derive(Debug, Deserialize)]
struct Diff {
    #[serde(default)]
    summary: DiffSummary,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RunResult {
    status: String,
    /// `skills check` failures: `npx-missing`, `timeout`, `network`,
    /// `lock-invalid`, `tool-error`, `parse` or `sources-failed`.
    #[serde(default)]
    error_code: Option<String>,
    exit_code: Option<i32>,
    #[serde(default)]
    message: String,
    diff: Option<Diff>,
    /// `skills check`: the parsed result.
    #[serde(default)]
    check: Option<serde_json::Value>,
    /// `skills check`: the tool's output when the CLI could not read it.
    #[serde(default)]
    output: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Report {
    #[serde(default)]
    dry_run: bool,
    plan: Plan,
    result: Option<RunResult>,
}

/// The plan from a dry run's stdout.
pub fn parse_plan(stdout: &str) -> Result<Plan, String> {
    let report: Report = serde_json::from_str(stdout.trim())
        .map_err(|e| format!("unreadable plan from the CLI: {e}"))?;
    if !report.dry_run {
        return Err("the CLI did not answer with a dry run".into());
    }
    Ok(report.plan)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Done,
    /// The command failed, but records changed (see the diff).
    Partial,
    Failed,
    Cancelled,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Finish {
    pub status: Status,
    pub exit_code: Option<i32>,
    /// The CLI's own sentence (may span lines with the tool's last lines).
    pub message: String,
    pub summary: Option<DiffSummary>,
    /// Last lines the tool wrote, when the CLI's message does not carry them.
    pub tail: Vec<String>,
    /// `skills check`: which skills have updates.
    pub check: Option<crate::updates::SkillUpdates>,
    /// `skills check`: the tool's raw output, when it could not be read.
    pub output: String,
    /// `skills check`: the CLI's stable `errorCode` for a failure.
    pub error_code: Option<String>,
}

/// Classifies an execute run from its exit code, stdout, and stderr tail.
pub fn classify(exit: Option<i32>, stdout: &str, tail: Vec<String>, cancelled: bool) -> Finish {
    let report = serde_json::from_str::<Report>(stdout.trim()).ok();
    let result = report.and_then(|r| r.result);
    let summary = result
        .as_ref()
        .and_then(|r| r.diff.as_ref())
        .map(|d| d.summary.clone());
    let changed = summary.as_ref().is_some_and(|s| !s.is_empty());
    // A failed check can carry its parsed result (every source failed), but
    // only a done or partial one is an answer.
    let check = result
        .as_ref()
        .filter(|r| matches!(r.status.as_str(), "done" | "partial"))
        .and_then(|r| r.check.clone())
        .and_then(crate::updates::SkillUpdates::from_value);
    let error_code = result.as_ref().and_then(|r| r.error_code.clone());
    let output = result
        .as_ref()
        .and_then(|r| r.output.clone())
        .unwrap_or_default();
    match result {
        Some(result) if result.status == "done" && exit == Some(0) => Finish {
            status: Status::Done,
            exit_code: result.exit_code,
            message: result.message,
            summary,
            tail: Vec::new(),
            check,
            output,
            error_code,
        },
        // A check with sources that could not be checked: the rest is a
        // usable result, shown as such.
        Some(result) if result.status == "partial" && exit == Some(0) && check.is_some() => {
            Finish {
                status: Status::Partial,
                exit_code: result.exit_code,
                message: result.message,
                summary,
                tail: Vec::new(),
                check,
                output,
                error_code,
            }
        }
        Some(result) => {
            let status = if cancelled || result.status == "cancelled" {
                Status::Cancelled
            } else if changed {
                Status::Partial
            } else {
                Status::Failed
            };
            let carries_tail = result.message.contains('\n');
            Finish {
                status,
                exit_code: result.exit_code.or(exit),
                message: result.message,
                summary,
                tail: if carries_tail { Vec::new() } else { tail },
                check,
                output,
                error_code,
            }
        }
        None => Finish {
            status: if cancelled {
                Status::Cancelled
            } else {
                Status::Failed
            },
            exit_code: exit,
            // No report: the CLI refused before planning (bad argument,
            // missing snapshot) and said why on stderr.
            message: tail.last().cloned().unwrap_or_default(),
            summary: None,
            tail: if tail.len() > 1 {
                tail[..tail.len() - 1].to_vec()
            } else {
                Vec::new()
            },
            check: None,
            output: String::new(),
            error_code: None,
        },
    }
}

/// One progress line from `--progress jsonl`: `(step, status, message)`.
pub fn parse_progress(line: &str) -> Option<(String, String, String)> {
    #[derive(Deserialize)]
    struct Event {
        phase: String,
        status: String,
        message: Option<String>,
    }
    let event: Event = serde_json::from_str(line.trim()).ok()?;
    Some((event.phase, event.status, event.message.unwrap_or_default()))
}

/// Where a running job is; shared with the UI, which polls it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Phase {
    Planning,
    Planned(Plan),
    /// The dry run was refused or could not run; the message says why.
    PlanFailed(String),
    Running {
        step: String,
        detail: String,
    },
    Finished(Finish),
}

pub struct Job {
    pub phase: Arc<Mutex<Phase>>,
    pid: Arc<Mutex<Option<u32>>>,
    pub started: Instant,
}

impl Job {
    pub fn phase(&self) -> Phase {
        self.phase
            .lock()
            .map(|p| p.clone())
            .unwrap_or(Phase::PlanFailed(
                "internal error: lost the job state".into(),
            ))
    }

    /// SIGINT to the CLI process this job started (only that PID).
    pub fn stop(&self) {
        let Some(pid) = self.pid.lock().ok().and_then(|p| *p) else {
            return;
        };
        #[cfg(unix)]
        {
            let _ = Command::new("kill")
                .args(["-INT", &pid.to_string()])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
        }
        #[cfg(not(unix))]
        let _ = pid;
    }
}

fn set(phase: &Arc<Mutex<Phase>>, value: Phase) {
    if let Ok(mut slot) = phase.lock() {
        *slot = value;
    }
}

fn spawn_cli(cli: &str, args: &[String], extra: &[&str]) -> std::io::Result<std::process::Child> {
    Command::new(cli)
        .arg("manage")
        .args(args)
        .args(extra)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
}

fn start_error(cli: &str, error: &std::io::Error) -> String {
    if error.kind() == std::io::ErrorKind::NotFound {
        crate::i18n::t("desktop.cliMissing")
    } else {
        format!("could not start {cli}: {error}")
    }
}

fn read_capped(stream: impl Read) -> String {
    let mut out = String::new();
    let _ = BufReader::new(stream.take(MAX_STDOUT)).read_to_string(&mut out);
    out
}

/// Starts the dry run.
pub fn plan(cli: String, args: Vec<String>) -> Job {
    let phase = Arc::new(Mutex::new(Phase::Planning));
    let pid = Arc::new(Mutex::new(None));
    let job = Job {
        phase: phase.clone(),
        pid: pid.clone(),
        started: Instant::now(),
    };
    std::thread::Builder::new()
        .name("manage-plan".into())
        .spawn(move || {
            let mut child = match spawn_cli(&cli, &args, &["--json", "--progress", "off"]) {
                Ok(child) => child,
                Err(error) => return set(&phase, Phase::PlanFailed(start_error(&cli, &error))),
            };
            if let Ok(mut slot) = pid.lock() {
                *slot = Some(child.id());
            }
            let stdout = child
                .stdout
                .take()
                .map(|s| std::thread::spawn(move || read_capped(s)));
            let stderr = child
                .stderr
                .take()
                .map(|s| std::thread::spawn(move || read_capped(s)));
            let deadline = Instant::now() + DRY_RUN_TIMEOUT;
            let status = loop {
                match child.try_wait() {
                    Ok(Some(status)) => break Some(status),
                    Ok(None) if Instant::now() >= deadline => {
                        let _ = child.kill();
                        let _ = child.wait();
                        break None;
                    }
                    Ok(None) => std::thread::sleep(Duration::from_millis(30)),
                    Err(_) => break None,
                }
            };
            if let Ok(mut slot) = pid.lock() {
                *slot = None;
            }
            let out = stdout.and_then(|h| h.join().ok()).unwrap_or_default();
            let err = stderr.and_then(|h| h.join().ok()).unwrap_or_default();
            let result = match status {
                None => Err(format!(
                    "The dry run did not answer within {} s and was stopped.",
                    DRY_RUN_TIMEOUT.as_secs()
                )),
                Some(status) if status.success() => parse_plan(&out),
                Some(status) => Err(refusal(status.code(), &err)),
            };
            set(
                &phase,
                match result {
                    Ok(plan) => Phase::Planned(plan),
                    Err(message) => Phase::PlanFailed(message),
                },
            );
        })
        .expect("spawn manage-plan thread");
    job
}

/// The CLI's own reason for refusing a plan: its stderr, bounded.
pub fn refusal(code: Option<i32>, stderr: &str) -> String {
    let lines: Vec<&str> = stderr
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && parse_progress(l).is_none())
        .collect();
    let start = lines.len().saturating_sub(TAIL_LINES);
    let text = lines[start..].join("\n");
    if text.is_empty() {
        crate::i18n::tf(
            "desktop.cliFailed",
            &[&code.map_or("?".to_owned(), |c| c.to_string())],
        )
    } else {
        text
    }
}

/// Runs the confirmed plan with `--yes`.
pub fn execute(cli: String, args: Vec<String>) -> Job {
    let phase = Arc::new(Mutex::new(Phase::Running {
        step: "plan".into(),
        detail: String::new(),
    }));
    let pid = Arc::new(Mutex::new(None));
    let job = Job {
        phase: phase.clone(),
        pid: pid.clone(),
        started: Instant::now(),
    };
    // The update check shows the tool's own lines ("Checking skills from
    // source: …") as the running step's detail.
    let live_detail = is_check(&args);
    std::thread::Builder::new()
        .name("manage-run".into())
        .spawn(move || {
            let mut child =
                match spawn_cli(&cli, &args, &["--yes", "--json", "--progress", "jsonl"]) {
                    Ok(child) => child,
                    Err(error) => {
                        return set(
                            &phase,
                            Phase::Finished(Finish {
                                status: Status::Failed,
                                exit_code: None,
                                message: start_error(&cli, &error),
                                summary: None,
                                tail: Vec::new(),
                                check: None,
                                output: String::new(),
                                error_code: None,
                            }),
                        );
                    }
                };
            if let Ok(mut slot) = pid.lock() {
                *slot = Some(child.id());
            }
            let stdout = child
                .stdout
                .take()
                .map(|s| std::thread::spawn(move || read_capped(s)));
            let tail = Arc::new(Mutex::new(VecDeque::new()));
            let cancelled = Arc::new(Mutex::new(false));
            let stderr = child.stderr.take().map(|s| {
                let phase = phase.clone();
                let tail = tail.clone();
                let cancelled = cancelled.clone();
                std::thread::spawn(move || {
                    for line in BufReader::new(s).lines().map_while(Result::ok) {
                        if let Some((step, status, message)) = parse_progress(&line) {
                            if status == "cancelled"
                                || (status == "failed" && message.contains("cancelled"))
                            {
                                if let Ok(mut c) = cancelled.lock() {
                                    *c = true;
                                }
                            }
                            if !matches!(step.as_str(), "done" | "failed") {
                                set(
                                    &phase,
                                    Phase::Running {
                                        step,
                                        detail: message,
                                    },
                                );
                            }
                        } else if !line.trim().is_empty() {
                            if live_detail {
                                if let Ok(mut slot) = phase.lock() {
                                    if let Phase::Running { step, detail } = &mut *slot {
                                        if step == "run" {
                                            *detail = strip_ansi(line.trim());
                                        }
                                    }
                                }
                            }
                            if let Ok(mut t) = tail.lock() {
                                t.push_back(line.chars().take(400).collect::<String>());
                                if t.len() > TAIL_LINES {
                                    t.pop_front();
                                }
                            }
                        }
                    }
                })
            });
            let status = child.wait().ok();
            if let Ok(mut slot) = pid.lock() {
                *slot = None;
            }
            if let Some(h) = stderr {
                let _ = h.join();
            }
            let out = stdout.and_then(|h| h.join().ok()).unwrap_or_default();
            let tail: Vec<String> = tail
                .lock()
                .map(|t| t.iter().cloned().collect())
                .unwrap_or_default();
            let cancelled = cancelled.lock().map(|c| *c).unwrap_or(false);
            let code = status.and_then(|s| s.code());
            set(
                &phase,
                Phase::Finished(classify(code, &out, tail, cancelled)),
            );
        })
        .expect("spawn manage-run thread");
    job
}

#[cfg(test)]
mod tests {
    use super::*;

    const DRY_RUN: &str = r#"{
      "dryRun": true,
      "plan": {
        "action": "skills update",
        "explanation": "Update `deploy` with the skills CLI.",
        "command": {
          "program": "npx",
          "argv": ["--yes", "skills@1", "update", "deploy", "-g"],
          "env": {"DISABLE_TELEMETRY": "1", "DO_NOT_TRACK": "1"},
          "network": true
        },
        "notes": ["Installed globally."]
      }
    }"#;

    #[test]
    fn parses_a_dry_run_plan() {
        let plan = parse_plan(DRY_RUN).expect("plan");
        assert_eq!(plan.action, "skills update");
        assert!(plan.network());
        assert_eq!(
            plan.command_line().as_deref(),
            Some("npx --yes skills@1 update deploy -g")
        );
        assert_eq!(plan.notes, ["Installed globally."]);
        assert!(plan.link.is_none());
    }

    #[test]
    fn parses_a_link_plan_and_quotes_odd_words() {
        let plan = parse_plan(
            r#"{"dryRun":true,"plan":{"action":"link","explanation":"x",
               "link":{"source":"/h/.agents/skills/deploy","target":"/h/.cursor/skills/deploy",
               "createsParent":true,"operation":"create","undo":"rm /h/.cursor/skills/deploy"}}}"#,
        )
        .expect("plan");
        let link = plan.link.clone().expect("link");
        assert!(link.creates_parent);
        assert_eq!(link.operation, "create");
        assert!(!plan.network());
        assert_eq!(quote("a b"), "'a b'");
        assert_eq!(quote("it's"), "'it'\\''s'");
    }

    /// Captured from `manage skills disable grill-me --client codex --json
    /// --progress off` on the demo machine (paths replaced).
    #[test]
    fn parses_a_config_edit_plan() {
        let plan = parse_plan(
            r#"{"dryRun":true,"plan":{"action":"skills.disable",
               "explanation":"Turn the skill `grill-me` off for Codex only.",
               "notes":["Restart Codex (or start a new session) for the change to take effect."],
               "edits":[{"path":"/h/.codex/config.toml","format":"toml","creates":false,
                 "backup":"/h/.codex/config.toml.loadglass.bak",
                 "diff":["--- /h/.codex/config.toml","+++ /h/.codex/config.toml","@@ -11,1 +11,5 @@",
                   " enabled = false","+","+[[skills.config]]","+path = \"/h/.agents/skills/grill-me/SKILL.md\"","+enabled = false"]}],
               "undo":"loadglass manage skills enable grill-me --client codex"}}"#,
        )
        .expect("plan");
        assert!(plan.native());
        assert!(!plan.network());
        assert_eq!(plan.edits.len(), 1);
        assert_eq!(plan.edits[0].path, "/h/.codex/config.toml");
        assert!(!plan.edits[0].creates);
        assert_eq!(plan.edits[0].diff.len(), 8);
        assert_eq!(
            plan.undo.as_deref(),
            Some("loadglass manage skills enable grill-me --client codex")
        );
        assert!(!parse_plan(DRY_RUN).expect("plan").native());
    }

    #[test]
    fn rejects_non_plans() {
        assert!(parse_plan("").is_err());
        assert!(parse_plan("Dry run: nothing was executed.").is_err());
        assert!(parse_plan(r#"{"dryRun":false,"plan":{"action":"x"}}"#).is_err());
    }

    #[test]
    fn classifies_done_partial_failed_and_cancelled() {
        let done = r#"{"dryRun":false,"plan":{"action":"a"},
            "result":{"status":"done","exitCode":0,"message":"completed",
            "diff":{"summary":{"added":1,"removed":0,"changed":2,"newDiagnostics":0,"resolvedDiagnostics":0}}}}"#;
        let f = classify(Some(0), done, vec![], false);
        assert_eq!(f.status, Status::Done);
        assert_eq!(
            f.summary.as_ref().map(|s| (s.added, s.changed)),
            Some((1, 2))
        );

        let partial = r#"{"dryRun":false,"plan":{"action":"a"},
            "result":{"status":"failed","exitCode":1,"message":"the delegated command exited with status 1",
            "diff":{"summary":{"added":0,"removed":1,"changed":0,"newDiagnostics":0,"resolvedDiagnostics":0}}}}"#;
        let f = classify(Some(1), partial, vec!["npm ERR! x".into()], false);
        assert_eq!(f.status, Status::Partial);
        assert_eq!(f.tail, ["npm ERR! x"]);

        let failed = r#"{"dryRun":false,"plan":{"action":"a"},
            "result":{"status":"failed","message":"`npx` was not found on PATH"}}"#;
        let f = classify(Some(1), failed, vec![], false);
        assert_eq!(f.status, Status::Failed);
        assert_eq!(f.exit_code, Some(1));
        assert!(f.message.contains("npx"));

        let f = classify(Some(1), failed, vec![], true);
        assert_eq!(f.status, Status::Cancelled);

        // A stopped check says so in its own report.
        let stopped = r#"{"dryRun":false,"plan":{"action":"a"},
            "result":{"status":"cancelled","message":"Check cancelled"}}"#;
        let f = classify(Some(1), stopped, vec![], false);
        assert_eq!(f.status, Status::Cancelled);
        assert_eq!(f.message, "Check cancelled");

        // No report at all: the CLI's last stderr line is the reason.
        let f = classify(
            Some(2),
            "",
            vec!["warning".into(), "error: unknown client `x`".into()],
            false,
        );
        assert_eq!(f.status, Status::Failed);
        assert_eq!(f.message, "error: unknown client `x`");
        assert_eq!(f.tail, ["warning"]);
    }

    /// Captured from `manage link deploy --to cursor --yes --json
    /// --progress jsonl` in a throwaway HOME (paths replaced).
    #[test]
    fn real_link_run_streams_steps_and_reports_done() {
        let stderr = [
            r#"{"phase":"plan","status":"started"}"#,
            r#"{"phase":"plan","status":"completed","message":"Symlink the `deploy` folder into cursor's global skills directory; nothing is copied or overwritten."}"#,
            r#"{"phase":"run","status":"started","message":"/home/tester/.agents/skills/deploy → /home/tester/.cursor/skills/deploy"}"#,
            r#"{"phase":"run","status":"completed","message":"link created"}"#,
            r#"{"phase":"rescan","status":"completed"}"#,
            r#"{"phase":"diff","status":"completed","message":"1 added, 0 removed, 1 changed."}"#,
            r#"{"phase":"done","status":"completed","message":"completed"}"#,
        ];
        let steps: Vec<String> = stderr
            .iter()
            .map(|l| parse_progress(l).expect("progress line").0)
            .collect();
        assert_eq!(
            steps,
            ["plan", "plan", "run", "run", "rescan", "diff", "done"]
        );
        assert_eq!(step_position("run", &LINK_STEPS), (2, 4));
        assert_eq!(step_position("run", &STEPS), (3, 5));
        assert_eq!(step_position("parse", &CHECK_STEPS), (4, 4));
        let stdout = r#"{"dryRun":false,"plan":{"action":"link","explanation":"x",
            "link":{"source":"/home/tester/.agents/skills/deploy","target":"/home/tester/.cursor/skills/deploy",
            "createsParent":false,"operation":"create","undo":"rm /home/tester/.cursor/skills/deploy"}},
            "result":{"status":"done","exitCode":0,"message":"completed",
            "diff":{"old":{},"new":{},"summary":{"added":1,"removed":0,"changed":1,"newDiagnostics":0,"resolvedDiagnostics":0},
            "added":[],"removed":[],"changed":[],"diagnostics":{},"warnings":[]}}}"#;
        let finish = classify(Some(0), stdout, vec![], false);
        assert_eq!(finish.status, Status::Done);
        assert_eq!(finish.summary.map(|s| (s.added, s.changed)), Some((1, 1)));
    }

    /// `manage skills check --yes --json` (skills 1.10.1 output, trimmed).
    #[test]
    fn reads_the_update_check_and_its_parse_failure() {
        let done = r#"{"dryRun":false,"plan":{"action":"skills.check"},
            "result":{"status":"done","exitCode":1,"message":"3 skills can be updated",
            "check":{"checkedAt":"2026-12-10T10:00:00Z","updates":[{"name":"frontend-design"},
            {"name":"shadcn"},{"name":"unslop"}],"newInSources":[{"source":"a/b","count":3,"names":[]}],
            "raw":"↑ frontend-design has an update"}}}"#;
        let finish = classify(Some(0), done, vec![], false);
        assert_eq!(finish.status, Status::Done);
        let check = finish.check.expect("check");
        assert_eq!(check.names.len(), 3);
        assert_eq!(check.new_in_sources, 3);

        let unreadable = r#"{"dryRun":false,"plan":{"action":"skills.check"},
            "result":{"status":"failed","exitCode":1,
            "message":"could not read the skills CLI's check output","output":"Something new"}}"#;
        let finish = classify(Some(1), unreadable, vec![], false);
        assert_eq!(finish.status, Status::Failed);
        assert!(finish.check.is_none());
        assert_eq!(finish.output, "Something new");
        assert!(finish.error_code.is_none());

        // A failure carries its stable code for the UI to translate; a
        // failed run that also carries its parsed check is not an answer.
        let failed = r#"{"dryRun":false,"plan":{"action":"skills.check"},
            "result":{"status":"failed","errorCode":"sources-failed","exitCode":0,
            "message":"no source could be checked (a/b); nothing was verified",
            "check":{"checkedAt":"t","updates":[],"newInSources":[],"failedSources":["a/b"],"raw":""}}}"#;
        let finish = classify(Some(1), failed, vec![], false);
        assert_eq!(finish.status, Status::Failed);
        assert_eq!(finish.error_code.as_deref(), Some("sources-failed"));
        assert!(finish.check.is_none());

        // Some sources failed: partial, with the rest of the result.
        let partial = r#"{"dryRun":false,"plan":{"action":"skills.check"},
            "result":{"status":"partial","exitCode":1,"message":"1 skill can be updated; could not check a/b",
            "check":{"checkedAt":"t","updates":[{"name":"x"}],"newInSources":[],
            "failedSources":["a/b"],"raw":""}}}"#;
        let finish = classify(Some(0), partial, vec![], false);
        assert_eq!(finish.status, Status::Partial);
        assert_eq!(finish.check.expect("check").failed_sources, ["a/b"]);

        assert!(is_check(&["skills".into(), "check".into()]));
        assert!(!is_check(&["skills".into(), "update".into()]));
        assert_eq!(strip_ansi("\x1b[2m↑ a\x1b[0m\r"), "↑ a");
    }

    #[test]
    fn progress_lines_and_refusals() {
        assert_eq!(
            parse_progress(r#"{"phase":"run","status":"started","message":"npx skills"}"#),
            Some(("run".into(), "started".into(), "npx skills".into()))
        );
        assert_eq!(parse_progress("npm WARN deprecated"), None);
        let reason = refusal(
            Some(2),
            "{\"phase\":\"plan\",\"status\":\"started\"}\nerror: `deploy` is not installed\n",
        );
        assert_eq!(reason, "error: `deploy` is not installed");
        crate::i18n::set_language("en");
        assert!(refusal(Some(3), "").contains("exited 3"));
    }
}
