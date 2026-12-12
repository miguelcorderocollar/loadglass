//! Execution: dry-run output, the delegated child process, rescan, and diff.
//!
//! Steps, reported as `ProgressEvent`s with `--progress jsonl`: `plan`,
//! `check-tool`, `run`, `rescan`, `diff`, then `done` or `failed`.
//! `skills check` changes nothing, so it skips the scans: `plan`,
//! `check-tool`, `run`, `parse`, then `done` or `failed`.

use super::check::{self, CheckReport};
use super::dedupe::{self, CopyOutcome};
use super::{
    CommandPlan, Plan, Registry, build_plan, common_args, link, quote, shell_words, toggle,
};
use crate::args::{CommonArgs, ManageAction, ManageArgs, ProgressFormat};
use crate::commands::build_options;
use crate::diff::{SnapshotDiff, diff_snapshots, render, summary_line};
use crate::human::{Style, out, width};
use crate::util::parse_duration_ms;
use inventory_core::{InventorySnapshot, ProgressEvent, ScanLimits, scan};
use serde::Serialize;
use std::collections::VecDeque;
use std::io::{BufRead, BufReader, IsTerminal, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

const SCAN_TIMEOUT_MS: u64 = 30_000;
const STDERR_TAIL: usize = 8;
/// Tool stdout kept for parsing (`skills check`), at most.
const CAPTURE_LIMIT: usize = 1024 * 1024;

static CANCELLED: AtomicBool = AtomicBool::new(false);
/// Serializes spinner frames with forwarded child output on the terminal.
static TERMINAL: Mutex<bool> = Mutex::new(false);

pub(super) fn execute(args: ManageArgs) -> Result<(), String> {
    let progress = Progress::new(args.options.progress);
    let result = execute_steps(&args, &progress);
    match &result {
        Ok(Outcome::DryRun) => {}
        Ok(Outcome::Done(message)) => progress.emit("done", "completed", Some(message)),
        Err(error) => progress.emit("failed", "failed", Some(error)),
    }
    result.map(|_| ())
}

enum Outcome {
    DryRun,
    Done(String),
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct JsonReport<'a> {
    dry_run: bool,
    plan: &'a Plan,
    #[serde(skip_serializing_if = "Option::is_none")]
    result: Option<RunResult>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct RunResult {
    status: &'static str,
    /// `skills check` failures: a stable word naming why (`npx-missing`,
    /// `timeout`, `network`, `lock-invalid`, `tool-error`, `parse`,
    /// `sources-failed`), for the surfaces to translate.
    #[serde(skip_serializing_if = "Option::is_none")]
    error_code: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    exit_code: Option<i32>,
    message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    diff: Option<SnapshotDiff>,
    /// `dedupe`/`undo-dedupe`: what happened to each planned folder.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    copies: Vec<CopyOutcome>,
    /// `dedupe`: the dated backup folder, and the command that undoes it.
    #[serde(skip_serializing_if = "Option::is_none")]
    backup: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    undo: Option<String>,
    /// `skills check`: the parsed result (also cached for the surfaces).
    #[serde(skip_serializing_if = "Option::is_none")]
    check: Option<CheckReport>,
    /// `skills check`: the tool's output when it could not be read.
    #[serde(skip_serializing_if = "Option::is_none")]
    output: Option<String>,
}

fn needs_snapshot(action: &ManageAction) -> bool {
    matches!(
        action,
        ManageAction::Link { .. }
            | ManageAction::Unlink { .. }
            | ManageAction::Plugin(_)
            | ManageAction::Dedupe { .. }
            | ManageAction::Skills(crate::args::ManageSkills::Remove { .. })
            | ManageAction::Skills(crate::args::ManageSkills::Update { name: Some(_), .. })
            | ManageAction::Skills(crate::args::ManageSkills::Disable { .. })
            | ManageAction::Skills(crate::args::ManageSkills::Enable { .. })
            | ManageAction::Mcp(crate::args::ManageMcp::Disable { .. })
            | ManageAction::Mcp(crate::args::ManageMcp::Enable { .. })
    )
}

fn execute_steps(args: &ManageArgs, progress: &Progress) -> Result<Outcome, String> {
    let options = &args.options;
    let timeout_ms =
        parse_duration_ms(&options.timeout).map_err(|e| format!("invalid --timeout: {e}"))?;
    let common = common_args(args);
    let cwd = std::env::current_dir()
        .map_err(|e| format!("could not determine current directory: {e}"))?;

    progress.emit("plan", "started", None);
    if options.yes {
        let _ = ctrlc::set_handler(|| CANCELLED.store(true, Ordering::Relaxed));
    }
    let registry = Registry::load(&common)?;
    // The before-scan resolves ownership and link sources, and is the
    // baseline for the post-run diff. Pure dry runs that need neither skip it.
    let is_check = matches!(
        args.action,
        ManageAction::Skills(crate::args::ManageSkills::Check)
    );
    let before = if (options.yes && !is_check) || needs_snapshot(&args.action) {
        Some(progress.with_spinner("Scanning current inventory", || scan_quiet(&common))?)
    } else {
        None
    };
    let plan = build_plan(&args.action, &registry, before.as_ref(), &cwd)?;
    progress.emit("plan", "completed", Some(&plan.explanation));
    // Config edits print `~` for the home folder, in the File: line and diff.
    // Without a scan (an `undo-dedupe` dry run), the registry's home.
    let home = before
        .as_ref()
        .and_then(|snapshot| snapshot.scan.home.clone())
        .or_else(|| Some(registry.home.display().to_string()));

    if !options.yes {
        if options.json {
            print_json(&JsonReport {
                dry_run: true,
                plan: &plan,
                result: None,
            })?;
        } else {
            print_plan(&plan, true, home.as_deref());
        }
        return Ok(Outcome::DryRun);
    }
    if !options.json {
        print_plan(&plan, false, home.as_deref());
    }
    if is_check {
        return run_check(args, &registry, &plan, timeout_ms, progress);
    }
    let before = before.expect("executed plans always scan first");
    if let Some(plan_dedupe) = &plan.dedupe {
        return run_dedupe(args, &common, &plan, plan_dedupe, &before, progress);
    }

    if plan.command.is_none() && plan.link.is_none() && plan.edits.is_empty() {
        // Nothing to change (already in the requested state).
        let message = plan
            .notes
            .first()
            .cloned()
            .unwrap_or_else(|| "nothing to change".into());
        if options.json {
            print_json(&JsonReport {
                dry_run: false,
                plan: &plan,
                result: Some(RunResult {
                    error_code: None,
                    status: "done",
                    exit_code: Some(0),
                    message: message.clone(),
                    diff: None,
                    copies: Vec::new(),
                    backup: None,
                    undo: None,
                    check: None,
                    output: None,
                }),
            })?;
        }
        return Ok(Outcome::Done(message));
    }

    // Run the delegated command, create the link, or write the edits.
    let run = match (&plan.command, &plan.link) {
        (Some(command), _) => {
            progress.emit("check-tool", "started", Some(&command.program));
            let program = match find_on_path(&command.program) {
                Some(program) => program,
                None => {
                    let error = if command.program == "npx" {
                        format!(
                            "`{}` was not found on PATH; install Node.js 18+ (it provides npx), \
                             or run the printed command yourself",
                            command.program
                        )
                    } else {
                        format!(
                            "`{}` was not found on PATH; it is the agent's own command, so run \
                             the printed command where that agent is installed, or use the \
                             agent's plugin menu",
                            command.program
                        )
                    };
                    return report_failure(options.json, &plan, None, error, None, home.as_deref());
                }
            };
            progress.emit(
                "check-tool",
                "completed",
                Some(&program.display().to_string()),
            );
            progress.emit(
                "run",
                "started",
                Some(&shell_words(&command.program, &command.argv)),
            );
            let result = progress.with_spinner("Running", || {
                run_child(
                    &program,
                    command,
                    Duration::from_millis(timeout_ms),
                    options.json,
                    None,
                )
            });
            match &result {
                Ok(status) => progress.emit(
                    "run",
                    "completed",
                    Some(&format!("exit {}", status.code().unwrap_or(-1))),
                ),
                Err(error) => progress.emit("run", "failed", Some(&error.message)),
            }
            result.map(|status| status.code())
        }
        (None, Some(link)) => {
            progress.emit(
                "run",
                "started",
                Some(&format!("{} → {}", link.source, link.target)),
            );
            let (result, done) = if link.operation == "remove" {
                (link::remove(link), "link removed")
            } else {
                (link::create(link), "link created")
            };
            match result {
                Ok(()) => {
                    progress.emit("run", "completed", Some(done));
                    Ok(Some(0))
                }
                Err(message) => {
                    return report_failure(
                        options.json,
                        &plan,
                        None,
                        message,
                        None,
                        home.as_deref(),
                    );
                }
            }
        }
        (None, None) => {
            let files: Vec<&str> = plan.edits.iter().map(|e| e.path.as_str()).collect();
            progress.emit(
                "run",
                "started",
                Some(&format!("editing {}", files.join(", "))),
            );
            let mut written = 0;
            let mut failure = None;
            for edit in &plan.edits {
                match toggle::apply_edit(edit) {
                    Ok(()) => written += 1,
                    Err(error) => {
                        failure = Some(error);
                        break;
                    }
                }
            }
            match failure {
                None => {
                    progress.emit(
                        "run",
                        "completed",
                        Some(&format!("{written} file(s) written")),
                    );
                    Ok(Some(0))
                }
                Some(message) => {
                    progress.emit("run", "failed", Some(&message));
                    let message = if written > 0 {
                        format!(
                            "{message} ({written} of {} files were already written; their backups end in {})",
                            plan.edits.len(),
                            toggle::BACKUP_SUFFIX
                        )
                    } else {
                        message
                    };
                    Err(RunError {
                        message,
                        code: None,
                        stderr_tail: Vec::new(),
                        timed_out: false,
                    })
                }
            }
        }
    };

    // Rescan and diff even after a failure: the tool may have changed
    // something before it stopped, and the user should see exactly what.
    let after = progress.with_spinner("Rescanning", || scan_quiet(&common));
    let diff = match &after {
        Ok(after) => {
            progress.emit("rescan", "completed", None);
            let diff = diff_snapshots(&before, "before", after, "after")?;
            progress.emit("diff", "completed", Some(&summary_line(&diff.summary)));
            Some(diff)
        }
        Err(error) => {
            progress.emit("rescan", "failed", Some(error));
            None
        }
    };

    match run {
        Ok(code) => {
            // An updated skill no longer has an update: keep the cached
            // check (`skills check --yes`) true without checking again.
            // The cache is the global check, so only a global update prunes it.
            if let ManageAction::Skills(crate::args::ManageSkills::Update { name, global: true }) =
                &args.action
            {
                let cache = check::cache_path(&registry.home, registry.home_arg.is_some());
                let _ = check::forget_updates(&cache, name.as_deref());
            }
            // `run_child` only returns success or an informational exit code.
            let message = if code == Some(0) {
                "completed".to_owned()
            } else {
                format!(
                    "completed; the tool reported updates or local changes (exit {})",
                    code.unwrap_or(-1)
                )
            };
            if let Err(error) = &after {
                return report_failure(
                    options.json,
                    &plan,
                    code,
                    format!("the command {message} but the rescan failed: {error}"),
                    None,
                    home.as_deref(),
                );
            }
            if options.json {
                print_json(&JsonReport {
                    dry_run: false,
                    plan: &plan,
                    result: Some(RunResult {
                        error_code: None,
                        status: "done",
                        exit_code: code,
                        message: message.clone(),
                        diff,
                        copies: Vec::new(),
                        backup: None,
                        undo: None,
                        check: None,
                        output: None,
                    }),
                })?;
            } else {
                print_diff(diff.as_ref(), home.as_deref());
                if let Some(link) = &plan.link {
                    out!("Undo: {}", tilde(&link.undo, home.as_deref()));
                }
                if let Some(undo) = &plan.undo {
                    out!("Undo: {}", tilde(undo, home.as_deref()));
                }
            }
            Ok(Outcome::Done(message))
        }
        Err(error) => {
            let message = if error.stderr_tail.is_empty() {
                error.message
            } else {
                format!(
                    "{}\nLast lines from the tool:\n  {}",
                    error.message,
                    error.stderr_tail.join("\n  ")
                )
            };
            report_failure(
                options.json,
                &plan,
                error.code,
                message,
                diff,
                home.as_deref(),
            )
        }
    }
}

/// `skills check --yes`: run the read-only check, read its output into a
/// [`CheckReport`], and cache it. Nothing on disk changes except the cache,
/// so there is no before/after scan.
///
/// The result is `done` (every source checked), `partial` (some sources
/// failed: the rest is still cached and shown), or `failed` with a stable
/// `errorCode`. A failure never replaces the last good cached result; it is
/// recorded on it.
fn run_check(
    args: &ManageArgs,
    registry: &Registry,
    plan: &Plan,
    timeout_ms: u64,
    progress: &Progress,
) -> Result<Outcome, String> {
    let json = args.options.json;
    let command = plan
        .command
        .as_ref()
        .ok_or_else(|| "internal error: `skills check` has no command".to_owned())?;
    let cache = check::cache_path(&registry.home, registry.home_arg.is_some());
    let home = registry.home.display().to_string();
    // Every failure ends here: shown with `~`, recorded in the cache, and
    // reported as JSON (with --json) or as the command's error.
    let fail = |end: CheckEnd| -> Result<Outcome, String> {
        let message = tilde(&end.message, Some(&home));
        if let Some(code) = end.error_code {
            let _ = check::record_failure(
                &cache,
                check::LastFailure {
                    at: inventory_core::now_rfc3339(),
                    error_code: code.as_str().to_owned(),
                    message: message.clone(),
                },
            );
        }
        // The tool's output names the home folder too (its lock path).
        let output = end.output.as_deref().map(|o| tilde(o, Some(&home)));
        check_report(
            json,
            plan,
            CheckEnd {
                message,
                output,
                ..end
            },
        )
    };
    progress.emit("check-tool", "started", Some(&command.program));
    let Some(program) = find_on_path(&command.program) else {
        return fail(CheckEnd::failed(
            check::ErrorCode::NpxMissing,
            "`npx` was not found on PATH; install Node.js 18+ (it provides npx), then check again"
                .into(),
        ));
    };
    progress.emit(
        "check-tool",
        "completed",
        Some(&program.display().to_string()),
    );
    progress.emit(
        "run",
        "started",
        Some(&shell_words(&command.program, &command.argv)),
    );
    let capture = Capture::default();
    let result = progress.with_spinner("Checking for updates", || {
        run_child(
            &program,
            command,
            Duration::from_millis(timeout_ms),
            json,
            Some(&capture),
        )
    });
    let stdout = Capture::take(&capture.stdout);
    let stderr = Capture::take(&capture.stderr);
    // What the tool said on both streams (stdout first), without npm's
    // upgrade notices: the stderr line is often the whole explanation.
    let output = {
        let mut parts = vec![check::strip_ansi(&stdout).trim().to_owned()];
        let errors: Vec<String> = check::strip_ansi(&stderr)
            .lines()
            .filter(|line| !line.trim().is_empty() && !line.starts_with("npm notice"))
            .map(str::to_owned)
            .collect();
        parts.push(errors.join("\n"));
        parts.retain(|part| !part.is_empty());
        let joined = check::bounded(&parts.join("\n"));
        (!joined.is_empty()).then_some(joined)
    };
    let code = match result {
        Ok(status) => {
            progress.emit(
                "run",
                "completed",
                Some(&format!("exit {}", status.code().unwrap_or(-1))),
            );
            status.code()
        }
        Err(error) => {
            if CANCELLED.load(Ordering::Relaxed) {
                // The check only reads, so a stop leaves nothing half done.
                progress.emit("run", "cancelled", None);
                return check_report(json, plan, CheckEnd::cancelled(error.code));
            }
            progress.emit("run", "failed", Some(&error.message));
            let (error_code, message) = if error.timed_out {
                (check::ErrorCode::Timeout, error.message.clone())
            } else if let Some(found) = check::diagnose(&stdout, &stderr) {
                found
            } else {
                (check::ErrorCode::ToolError, error.message.clone())
            };
            // The tool's last stderr lines, unless its own error line says it.
            let message = if error.stderr_tail.is_empty() || message.starts_with("the skills CLI") {
                message
            } else {
                format!(
                    "{message}\nLast lines from the tool:\n  {}",
                    error.stderr_tail.join("\n  ")
                )
            };
            return fail(CheckEnd {
                exit: error.code,
                output,
                ..CheckEnd::failed(error_code, message)
            });
        }
    };

    progress.emit("parse", "started", None);
    let report = match check::parse(&stdout, inventory_core::now_rfc3339()) {
        Ok(report) => report,
        Err(reason) => {
            // The tool's own error line (stderr) or a network failure says
            // more than "unreadable output".
            let (error_code, reason) =
                check::diagnose(&stdout, &stderr).unwrap_or((check::ErrorCode::Parse, reason));
            progress.emit("parse", "failed", Some(&reason));
            return fail(CheckEnd {
                exit: code,
                output,
                ..CheckEnd::failed(error_code, reason)
            });
        }
    };
    let mut report = report;
    let coverage = report.coverage();
    if coverage == check::Coverage::Partial {
        // The sources that failed now say nothing new: keep what the last
        // check found for them instead of dropping it.
        if let Some(previous) = std::fs::read_to_string(&cache)
            .ok()
            .and_then(|text| serde_json::from_str::<CheckReport>(&text).ok())
        {
            let sources = check::lock_sources(&check::lock_path(&registry.home));
            check::merge_previous(&mut report, &previous, &sources);
        }
    }
    let summary = report.summary();
    if coverage == check::Coverage::None {
        // Every source failed: nothing was checked, so this is not a result
        // (and not a cache entry).
        progress.emit("parse", "failed", Some(&summary));
        return fail(CheckEnd {
            exit: code,
            output,
            check: Some(report),
            ..CheckEnd::failed(check::ErrorCode::SourcesFailed, summary)
        });
    }
    progress.emit("parse", "completed", Some(&summary));
    let message = match check::write_cache(&cache, &report) {
        Ok(()) => summary,
        Err(error) => format!("{summary} (not cached: {error})"),
    };
    let status = if coverage == check::Coverage::Partial {
        "partial"
    } else {
        "done"
    };
    if json {
        print_json(&JsonReport {
            dry_run: false,
            plan,
            result: Some(RunResult {
                status,
                error_code: None,
                exit_code: code,
                message: message.clone(),
                diff: None,
                copies: Vec::new(),
                backup: None,
                undo: None,
                check: Some(report),
                output: None,
            }),
        })?;
    } else if status == "partial" {
        eprintln!("Partial result: {message}");
    }
    Ok(Outcome::Done(message))
}

/// How a `skills check` ended, other than a full success.
struct CheckEnd {
    status: &'static str,
    error_code: Option<check::ErrorCode>,
    exit: Option<i32>,
    message: String,
    /// The tool's output (both streams), when it helps to see it.
    output: Option<String>,
    /// The parsed result, when there was one (every source failed).
    check: Option<CheckReport>,
}

impl CheckEnd {
    fn failed(code: check::ErrorCode, message: String) -> Self {
        Self {
            status: "failed",
            error_code: Some(code),
            exit: None,
            message,
            output: None,
            check: None,
        }
    }

    /// Stopped on request: not a failure, so no code and nothing recorded.
    fn cancelled(exit: Option<i32>) -> Self {
        Self {
            status: "cancelled",
            error_code: None,
            exit,
            message: "Check cancelled".into(),
            output: None,
            check: None,
        }
    }
}

/// Prints the JSON report (with --json) and returns the failure as the
/// command's error. A failure exits non-zero in both modes.
fn check_report(json: bool, plan: &Plan, end: CheckEnd) -> Result<Outcome, String> {
    if json {
        print_json(&JsonReport {
            dry_run: false,
            plan,
            result: Some(RunResult {
                status: end.status,
                error_code: end.error_code.map(check::ErrorCode::as_str),
                exit_code: end.exit,
                message: end.message.clone(),
                diff: None,
                copies: Vec::new(),
                backup: None,
                undo: None,
                check: end.check,
                output: end.output,
            }),
        })?;
    }
    Err(end.message)
}

fn report_failure(
    json: bool,
    plan: &Plan,
    code: Option<i32>,
    message: String,
    diff: Option<SnapshotDiff>,
    home: Option<&str>,
) -> Result<Outcome, String> {
    if json {
        print_json(&JsonReport {
            dry_run: false,
            plan,
            result: Some(RunResult {
                error_code: None,
                status: "failed",
                exit_code: code,
                message: message.clone(),
                diff,
                copies: Vec::new(),
                backup: None,
                undo: None,
                check: None,
                output: None,
            }),
        })?;
    } else if diff.as_ref().is_some_and(|d| !d.summary.is_empty()) {
        out!("The command failed, but some records changed:");
        print_diff(diff.as_ref(), home);
    }
    Err(tilde(&message, home))
}

/// `dedupe` / `undo-dedupe`: change each folder, then rescan and diff.
/// Some folders changing while others fail is reported as `partial`.
fn run_dedupe(
    args: &ManageArgs,
    common: &CommonArgs,
    plan: &Plan,
    planned: &super::DedupePlan,
    before: &InventorySnapshot,
    progress: &Progress,
) -> Result<Outcome, String> {
    let json = args.options.json;
    let home = before.scan.home.as_deref();
    let total = planned.replace.len();
    progress.emit(
        "run",
        "started",
        Some(&format!(
            "{total} {}",
            if total == 1 { "copy" } else { "copies" }
        )),
    );
    let report = |index: usize, total: usize, message: &str| {
        progress.emit(
            "run",
            "progress",
            Some(&tilde(&format!("{index}/{total} {message}"), home)),
        );
    };
    let cancelled = || CANCELLED.load(Ordering::Relaxed);
    let removing = planned.operation == "remove";
    let title = match planned.operation {
        "remove" => "Moving the copy to a backup",
        "undo" => "Restoring copies",
        _ => "Linking copies",
    };
    let (backup, copies) =
        match progress.with_spinner(title, || dedupe::execute(planned, &report, &cancelled)) {
            Ok(done) => done,
            Err(message) => return report_failure(json, plan, None, message, None, home),
        };
    let done = |status: &str| matches!(status, "linked" | "restored" | "removed");
    let changed = copies.iter().filter(|c| done(c.status)).count();
    progress.emit(
        "run",
        if changed == total {
            "completed"
        } else {
            "failed"
        },
        Some(&format!("{changed}/{total} done")),
    );

    let after = progress.with_spinner("Rescanning", || scan_quiet(common));
    let diff = match &after {
        Ok(after) => {
            progress.emit("rescan", "completed", None);
            let diff = diff_snapshots(before, "before", after, "after")?;
            progress.emit("diff", "completed", Some(&summary_line(&diff.summary)));
            Some(diff)
        }
        Err(error) => {
            progress.emit("rescan", "failed", Some(error));
            None
        }
    };

    let undoing = planned.operation == "undo";
    let backup_text = backup.display().to_string();
    let undo = (!undoing && changed > 0).then(|| {
        format!(
            "loadglass manage undo-dedupe {}{}",
            quote(&backup_text),
            super::home_flag(common.home.as_deref())
        )
    });
    let (status, message) = if changed == total && !cancelled() {
        let message = if undoing {
            format!("restored {changed} of {total}")
        } else if removing {
            format!(
                "removed; the folder is in {backup_text}. Undo: {}",
                undo.as_deref().unwrap_or_default()
            )
        } else {
            format!(
                "linked {changed} of {total}; the replaced folders are in {backup_text}. Undo: {}",
                undo.as_deref().unwrap_or_default()
            )
        };
        ("done", message)
    } else {
        let problems: Vec<String> = copies
            .iter()
            .filter(|c| !done(c.status))
            .map(|c| format!("{}: {}", c.folder, c.message))
            .collect();
        let undo_hint = undo
            .as_deref()
            .map(|u| format!("\n  Undo the linked ones: {u}"))
            .unwrap_or_default();
        let head = if cancelled() {
            format!("cancelled after {changed} of {total}")
        } else if changed > 0 {
            format!("partly done: {changed} of {total} changed")
        } else {
            format!("nothing changed (0 of {total})")
        };
        (
            if changed > 0 { "partial" } else { "failed" },
            format!("{head}\n  {}{undo_hint}", problems.join("\n  ")),
        )
    };
    if json {
        print_json(&JsonReport {
            dry_run: false,
            plan,
            result: Some(RunResult {
                error_code: None,
                status,
                exit_code: None,
                message: message.clone(),
                diff,
                copies,
                backup: (!undoing && changed > 0).then_some(backup_text),
                undo: undo.clone(),
                check: None,
                output: None,
            }),
        })?;
    } else {
        let style = Style::detect();
        for copy in &copies {
            let mark = match copy.status {
                "linked" | "restored" | "removed" => style.bold("✓"),
                "not-run" => "·".to_owned(),
                _ => style.bold("✗"),
            };
            out!(
                "  {mark} {} — {}",
                tilde(&copy.folder, home),
                tilde(&copy.message, home)
            );
        }
        print_diff(diff.as_ref(), home);
        if let Some(undo) = &undo {
            out!("Undo: {}", tilde(undo, home));
        }
    }
    // The progress stream and the error line show `~`, like the plan.
    let message = tilde(&message, home);
    if status == "done" {
        if let Err(error) = &after {
            return Err(format!("{message}, but the rescan failed: {error}"));
        }
        Ok(Outcome::Done(message))
    } else {
        Err(message)
    }
}

fn print_json<T: Serialize>(value: &T) -> Result<(), String> {
    let text = serde_json::to_string_pretty(value).map_err(|e| e.to_string())?;
    out!("{text}");
    Ok(())
}

/// `text` with the home folder written as `~` (whole path components only).
pub(super) fn tilde(text: &str, home: Option<&str>) -> String {
    let Some(home) = home
        .map(|h| h.trim_end_matches('/'))
        .filter(|h| !h.is_empty())
    else {
        return text.to_owned();
    };
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find(home) {
        let after = &rest[at + home.len()..];
        let whole = after.is_empty()
            || after.starts_with(['/', '"', '\'', ' ', ',', ']', ')'])
            || after.starts_with(char::is_whitespace);
        out.push_str(&rest[..at]);
        out.push_str(if whole { "~" } else { home });
        rest = after;
    }
    out.push_str(rest);
    out
}

fn print_plan(plan: &Plan, dry_run: bool, home: Option<&str>) {
    let style = Style::detect();
    let label = |text: &str| style.dim(&format!("{text:<10}"));
    if dry_run {
        out!("{}", style.bold("Dry run: nothing was executed."));
    }
    out!("  {}{}", label("Action:"), plan.action);
    if let Some(command) = &plan.command {
        out!(
            "  {}{}",
            label("Command:"),
            shell_words(&command.program, &command.argv)
        );
        let env: Vec<_> = command
            .env
            .iter()
            .map(|(k, v)| format!("{k}={v}"))
            .collect();
        out!("  {}{}", label("Env:"), env.join(" "));
    }
    if let Some(link) = &plan.link {
        if link.operation == "remove" {
            out!(
                "  {}{} → {}",
                label("Remove link:"),
                tilde(&link.target, home),
                tilde(&link.source, home)
            );
        } else {
            out!(
                "  {}{} → {}",
                label("Link:"),
                tilde(&link.source, home),
                tilde(&link.target, home)
            );
        }
        if link.creates_parent {
            out!("  {}creates the missing skills directory first", label(""));
        }
        out!("  {}{}", label("Undo:"), tilde(&link.undo, home));
    }
    for edit in &plan.edits {
        let what = if edit.creates { "creates" } else { "edits" };
        out!(
            "  {}{} ({what} it)",
            label("File:"),
            tilde(&edit.path, home)
        );
        if let Some(backup) = &edit.backup {
            out!("  {}{}", label("Backup:"), tilde(backup, home));
        }
        for line in edit.diff.iter().skip(2) {
            let line = &tilde(line, home);
            let styled = match line.chars().next() {
                Some('+') => style.paint("32", line),
                Some('-') => style.error(line),
                _ => style.dim(line),
            };
            out!("  {}{}", label(""), styled);
        }
    }
    if let Some(undo) = &plan.undo {
        out!("  {}{}", label("Undo:"), tilde(undo, home));
    }
    if let Some(dedupe) = &plan.dedupe {
        print_dedupe(dedupe, &label, home);
    }
    out!("  {}{}", label("Why:"), tilde(&plan.explanation, home));
    let network = match &plan.command {
        Some(command) if command.network => {
            "yes, only when executed: npx downloads the tool from the npm registry, \
             and the tool may contact GitHub or its own registry"
        }
        Some(command) if command.program != "npx" => {
            "not by Loadglass; the agent's own command changes its local files"
        }
        _ => "no",
    };
    out!("  {}{}", label("Network:"), network);
    for note in &plan.notes {
        out!("  {}{}", label("Note:"), tilde(note, home));
    }
    if dry_run && (plan.command.is_some() || plan.link.is_some() || !plan.edits.is_empty()) {
        out!("Run the same command with --yes to execute it.");
    }
}

fn print_dedupe(plan: &super::DedupePlan, label: &dyn Fn(&str) -> String, home: Option<&str>) {
    let t = |text: &str| tilde(text, home);
    let clients = |list: &[String]| {
        if list.is_empty() {
            String::new()
        } else {
            format!("  ({})", list.join(", "))
        }
    };
    if plan.operation == "remove" {
        for item in &plan.replace {
            out!(
                "  {}{}{}",
                label("Remove:"),
                t(&item.folder),
                clients(&item.clients)
            );
            out!(
                "  {}move to backup; nothing links here afterwards",
                label("")
            );
        }
        out!("  {}{}/<time of run>/", label("Backup:"), t(&plan.backup));
    } else if plan.operation == "undo" {
        out!("  {}{}", label("Backup:"), t(&plan.backup));
        for item in &plan.replace {
            out!("  {}{}", label("Restore:"), t(&item.folder));
            // A `remove --from` backup has no link to take away.
            let step = if item.link_to.is_empty() {
                format!("move {} back", t(&item.backup))
            } else {
                format!("remove the link, move {} back", t(&item.backup))
            };
            out!("  {}{step}", label(""));
        }
    } else {
        out!(
            "  {}{}{}",
            label("Keep:"),
            t(&plan.keep.folder),
            clients(&plan.keep.clients)
        );
        for item in &plan.replace {
            out!(
                "  {}{}{}",
                label("Replace:"),
                t(&item.folder),
                clients(&item.clients)
            );
            out!("  {}move to backup, then link to the kept copy", label(""));
            if let Some(diff) = &item.differences {
                for line in difference_lines(diff) {
                    out!("  {}{line}", label(""));
                }
            }
        }
        out!("  {}{}/<time of run>/", label("Backup:"), t(&plan.backup));
    }
    for item in &plan.skipped {
        out!(
            "  {}{}{} — {}",
            label("Skip:"),
            t(&item.folder),
            clients(&item.clients),
            item.reason
        );
    }
    out!("  {}{}", label("Undo:"), t(&plan.undo));
}

/// The file-level comparison, names only.
fn difference_lines(diff: &dedupe::Differences) -> Vec<String> {
    if diff.identical() {
        return vec!["same files and contents as the kept copy".into()];
    }
    let mut lines = Vec::new();
    if !diff.changed.is_empty() {
        lines.push(format!("differs: {}", diff.changed.join(", ")));
    }
    if !diff.only_here.is_empty() {
        lines.push(format!(
            "only in this copy (kept in the backup): {}",
            diff.only_here.join(", ")
        ));
    }
    if !diff.only_kept.is_empty() {
        lines.push(format!(
            "only in the kept copy: {}",
            diff.only_kept.join(", ")
        ));
    }
    if diff.more > 0 {
        lines.push(format!("and {} more files", diff.more));
    }
    if diff.incomplete {
        lines.push("too large to compare completely".into());
    }
    lines
}

fn print_diff(diff: Option<&SnapshotDiff>, home: Option<&str>) {
    let Some(diff) = diff else {
        out!("Rescan failed; run `loadglass ls` to check the result.");
        return;
    };
    for line in render(diff, &Style::detect(), width()) {
        out!("{}", tilde(&line, home));
    }
}

// ---------------------------------------------------------------- scanning

fn scan_quiet(common: &CommonArgs) -> Result<InventorySnapshot, String> {
    let limits = ScanLimits {
        max_file_bytes: 2_000_000,
        max_entries_per_source: 20_000,
        max_depth: 16,
        timeout_ms: SCAN_TIMEOUT_MS,
    };
    let mut options = build_options(common, SCAN_TIMEOUT_MS, ProgressFormat::Off, limits)?;
    let stop = options.cancellation.clone();
    let finished = Arc::new(AtomicBool::new(false));
    let watcher_finished = finished.clone();
    let watcher = thread::spawn(move || {
        let deadline = Instant::now() + Duration::from_millis(SCAN_TIMEOUT_MS);
        while !watcher_finished.load(Ordering::Relaxed) {
            if Instant::now() >= deadline || CANCELLED.load(Ordering::Relaxed) {
                stop.store(true, Ordering::Relaxed);
                return;
            }
            thread::sleep(Duration::from_millis(50));
        }
    });
    options.progress = None;
    let result = scan(options).map_err(|e| {
        if CANCELLED.load(Ordering::Relaxed) {
            "scan cancelled".to_owned()
        } else {
            format!("scan failed or timed out: {e}")
        }
    });
    finished.store(true, Ordering::Relaxed);
    let _ = watcher.join();
    result
}

// ---------------------------------------------------------------- child

pub(crate) fn find_on_path(program: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    let names: Vec<String> = if cfg!(windows) {
        vec![format!("{program}.cmd"), format!("{program}.exe")]
    } else {
        vec![program.to_owned()]
    };
    std::env::split_paths(&path)
        .flat_map(|dir| names.iter().map(move |name| dir.join(name)))
        .find(|candidate| is_executable(candidate))
}

#[cfg(unix)]
fn is_executable(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(path).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
}

#[cfg(not(unix))]
fn is_executable(path: &Path) -> bool {
    path.is_file()
}

/// The tool's output, kept for parsing (`skills check`).
#[derive(Default)]
struct Capture {
    stdout: Arc<Mutex<String>>,
    stderr: Arc<Mutex<String>>,
}

impl Capture {
    fn take(buffer: &Mutex<String>) -> String {
        buffer.lock().map(|b| b.clone()).unwrap_or_default()
    }
}

struct RunError {
    message: String,
    code: Option<i32>,
    stderr_tail: Vec<String>,
    /// The command ran past its timeout and was stopped.
    timed_out: bool,
}

/// The start of the message for a timeout (also how it is recognised).
const TIMED_OUT: &str = "timed out after";

/// Spawn `program argv` directly (no shell), stream its output, and enforce
/// the timeout. Returns the exit status, or an error carrying the stderr tail.
fn run_child(
    program: &Path,
    plan: &CommandPlan,
    timeout: Duration,
    json: bool,
    capture: Option<&Capture>,
) -> Result<ExitStatus, RunError> {
    let mut command = Command::new(program);
    command
        .args(&plan.argv)
        .envs(&plan.env)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(unix)]
    {
        // Own process group, so a timeout stops npx and everything it started.
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }
    let mut child = command.spawn().map_err(|e| RunError {
        message: format!("could not start {}: {e}", program.display()),
        code: None,
        stderr_tail: Vec::new(),
        timed_out: false,
    })?;
    let tail = Arc::new(Mutex::new(VecDeque::new()));
    // With --json, stdout carries only our report; the tool's output goes to stderr.
    let stdout = forward(
        child.stdout.take(),
        !json,
        None,
        capture.map(|c| c.stdout.clone()),
    );
    let stderr = forward(
        child.stderr.take(),
        false,
        Some(tail.clone()),
        capture.map(|c| c.stderr.clone()),
    );
    let deadline = Instant::now() + timeout;
    let outcome = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Ok(status),
            Ok(None) => {}
            Err(e) => break Err(format!("could not wait for the command: {e}")),
        }
        if CANCELLED.load(Ordering::Relaxed) {
            stop_child(&mut child);
            break Err("cancelled; the tool was stopped and may have made partial changes".into());
        }
        if Instant::now() >= deadline {
            stop_child(&mut child);
            break Err(format!(
                "{TIMED_OUT} {}s and was stopped; it may have made partial changes. \
                 Retry with a larger --timeout",
                timeout.as_secs()
            ));
        }
        thread::sleep(Duration::from_millis(50));
    };
    let _ = stdout.join();
    let _ = stderr.join();
    let stderr_tail: Vec<String> = tail
        .lock()
        .map(|t| t.iter().cloned().collect())
        .unwrap_or_default();
    match outcome {
        Ok(status) if status.success() => Ok(status),
        Ok(status) => {
            let informational = status
                .code()
                .is_some_and(|c| plan.informational_exit_codes.contains(&c));
            if informational {
                Ok(status)
            } else {
                Err(RunError {
                    message: format!(
                        "the delegated command exited with status {}",
                        status
                            .code()
                            .map_or("unknown (killed by a signal)".to_owned(), |c| c.to_string())
                    ),
                    code: status.code(),
                    stderr_tail,
                    timed_out: false,
                })
            }
        }
        Err(message) => Err(RunError {
            timed_out: message.starts_with(TIMED_OUT),
            message,
            code: None,
            stderr_tail,
        }),
    }
}

fn stop_child(child: &mut Child) {
    #[cfg(unix)]
    {
        // Signal only the process group this command created.
        let group = format!("-{}", child.id());
        let _ = Command::new("kill")
            .args(["-TERM", "--", &group])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        let grace = Instant::now() + Duration::from_secs(2);
        while Instant::now() < grace {
            if matches!(child.try_wait(), Ok(Some(_))) {
                return;
            }
            thread::sleep(Duration::from_millis(50));
        }
        let _ = Command::new("kill")
            .args(["-KILL", "--", &group])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
    let _ = child.kill();
    let _ = child.wait();
}

fn forward<R: Read + Send + 'static>(
    stream: Option<R>,
    to_stdout: bool,
    tail: Option<Arc<Mutex<VecDeque<String>>>>,
    capture: Option<Arc<Mutex<String>>>,
) -> thread::JoinHandle<()> {
    thread::spawn(move || {
        let Some(stream) = stream else { return };
        for line in BufReader::new(stream).split(b'\n') {
            let Ok(line) = line else { break };
            let text = String::from_utf8_lossy(&line)
                .trim_end_matches('\r')
                .to_owned();
            {
                let spinning = TERMINAL.lock();
                if spinning.as_deref().is_ok_and(|s| *s) {
                    let _ = write!(std::io::stderr(), "\r\x1b[2K");
                }
                if to_stdout {
                    let _ = writeln!(std::io::stdout(), "{text}");
                } else {
                    let _ = writeln!(std::io::stderr(), "{text}");
                }
            }
            if let Some(capture) = &capture {
                if let Ok(mut capture) = capture.lock() {
                    // Bounded: `check::bounded` cuts it again for the report.
                    if capture.len() < CAPTURE_LIMIT {
                        capture.push_str(&text);
                        capture.push('\n');
                    }
                }
            }
            if let Some(tail) = &tail {
                if let Ok(mut tail) = tail.lock() {
                    if !text.trim().is_empty() {
                        tail.push_back(text);
                        if tail.len() > STDERR_TAIL {
                            tail.pop_front();
                        }
                    }
                }
            }
        }
    })
}

// ---------------------------------------------------------------- progress

struct Progress {
    format: ProgressFormat,
    interactive: bool,
}

impl Progress {
    fn new(format: ProgressFormat) -> Self {
        Self {
            format,
            interactive: format == ProgressFormat::Auto && std::io::stderr().is_terminal(),
        }
    }

    fn emit(&self, step: &str, status: &str, message: Option<&str>) {
        match self.format {
            ProgressFormat::Jsonl => {
                let event = ProgressEvent {
                    phase: step.into(),
                    status: status.into(),
                    path: None,
                    message: message.map(str::to_owned),
                    completed: None,
                };
                if let Ok(line) = serde_json::to_string(&event) {
                    eprintln!("{line}");
                }
            }
            ProgressFormat::Human => {
                eprintln!("[{step}] {status} {}", message.unwrap_or(""));
            }
            ProgressFormat::Auto | ProgressFormat::Off => {}
        }
    }

    /// Run `work` with an animated status line on interactive terminals.
    fn with_spinner<T>(&self, label: &str, work: impl FnOnce() -> T) -> T {
        if !self.interactive {
            return work();
        }
        let stop = Arc::new(AtomicBool::new(false));
        let thread_stop = stop.clone();
        let label = label.to_owned();
        let handle = thread::spawn(move || {
            const FRAMES: [&str; 10] = ["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"];
            let mut frame = 0;
            while !thread_stop.load(Ordering::Relaxed) {
                if let Ok(mut spinning) = TERMINAL.lock() {
                    *spinning = true;
                    let mut stderr = std::io::stderr();
                    let _ = write!(stderr, "\r\x1b[2K{} {label}…", FRAMES[frame % FRAMES.len()]);
                    let _ = stderr.flush();
                }
                frame += 1;
                thread::sleep(Duration::from_millis(100));
            }
            if let Ok(mut spinning) = TERMINAL.lock() {
                *spinning = false;
                let _ = write!(std::io::stderr(), "\r\x1b[2K");
            }
        });
        let result = work();
        stop.store(true, Ordering::Relaxed);
        let _ = handle.join();
        result
    }
}
