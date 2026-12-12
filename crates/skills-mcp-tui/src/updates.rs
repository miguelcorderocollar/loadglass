//! Which skills have updates (issue #106).
//!
//! `K` runs the read-only `loadglass manage skills check --yes --json
//! --progress jsonl` in the background (the key press is the opt-in; it
//! changes nothing). The CLI caches the result in
//! `$XDG_CACHE_HOME/loadglass/skill-updates.json` (`~/.cache/…`), which the
//! TUI reads at start. Nothing here checks on its own.

use serde_json::Value;
use std::collections::BTreeSet;
use std::io::{BufRead, BufReader, Read};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::mpsc::Sender;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// The steps the CLI reports for a check, in order.
pub const STEPS: [&str; 4] = ["plan", "check-tool", "run", "parse"];

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SkillUpdates {
    /// `YYYY-MM-DDTHH:MM:SSZ`, when the check ran.
    pub checked_at: String,
    pub names: BTreeSet<String>,
    /// Skills in tracked sources that are not installed yet.
    pub new_in_sources: usize,
    /// Sources the skills CLI could not check; their skills may be stale.
    pub failed_sources: Vec<String>,
    /// Cache only: a later check failed and this is the last good result
    /// (the failure's `errorCode`).
    pub last_failure: Option<String>,
}

impl SkillUpdates {
    /// The CLI's `check` object (`result.check`, or the cache file).
    pub fn from_value(value: &Value) -> Option<Self> {
        let object = value.as_object()?;
        let names = object
            .get("updates")?
            .as_array()?
            .iter()
            .filter_map(|update| update.get("name")?.as_str().map(str::to_owned))
            .collect();
        let new_in_sources = object
            .get("newInSources")
            .and_then(Value::as_array)
            .map(|sources| {
                sources
                    .iter()
                    .filter_map(|source| source.get("count")?.as_u64())
                    .sum::<u64>() as usize
            })
            .unwrap_or(0);
        Some(Self {
            checked_at: object
                .get("checkedAt")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned(),
            names,
            new_in_sources,
            failed_sources: object
                .get("failedSources")
                .and_then(Value::as_array)
                .map(|sources| {
                    sources
                        .iter()
                        .filter_map(|source| source.as_str().map(str::to_owned))
                        .collect()
                })
                .unwrap_or_default(),
            last_failure: object
                .get("lastFailure")
                .and_then(|failure| failure.get("errorCode")?.as_str())
                .map(str::to_owned),
        })
    }

    /// "checked 5 min ago", for `now` in seconds since the epoch.
    pub fn checked_ago(&self, now: i64) -> Option<String> {
        let seconds = (now - epoch_seconds(&self.checked_at)?).max(0);
        let plural =
            |n: i64, unit: &str| format!("checked {n} {unit}{} ago", if n == 1 { "" } else { "s" });
        Some(match seconds {
            0..60 => "checked just now".to_owned(),
            60..3600 => format!("checked {} min ago", seconds / 60),
            3600..86400 => plural(seconds / 3600, "hour"),
            _ => plural(seconds / 86400, "day"),
        })
    }

    /// "2 skills can be updated · 3 new in tracked sources".
    pub fn summary(&self) -> String {
        let mut text = match self.names.len() {
            0 => "All checked skills are up to date".to_owned(),
            1 => "1 skill can be updated".to_owned(),
            n => format!("{n} skills can be updated"),
        };
        if self.new_in_sources > 0 {
            text.push_str(&format!(
                " · {} new in tracked sources",
                self.new_in_sources
            ));
        }
        if let Some(failed) = self.failed_line() {
            text.push_str(&format!(" · {failed}"));
        }
        text
    }

    /// "2 sources couldn't be checked", when a source failed (the result
    /// is partial), and "last check failed" when this is an older result
    /// kept after a failed check.
    pub fn failed_line(&self) -> Option<String> {
        let mut parts = Vec::new();
        match self.failed_sources.len() {
            0 => {}
            1 => parts.push("1 source couldn't be checked".to_owned()),
            n => parts.push(format!("{n} sources couldn't be checked")),
        }
        if self.last_failure.is_some() {
            parts.push("last check failed".to_owned());
        }
        (!parts.is_empty()).then(|| parts.join(" · "))
    }
}

/// Where the CLI caches the last check (its rule without `--home`).
pub fn cache_path() -> Option<PathBuf> {
    let base = std::env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".cache")))?;
    Some(base.join("loadglass/skill-updates.json"))
}

/// The cached result, if a check ever ran. Bounded read; no network.
pub fn load() -> Option<SkillUpdates> {
    let path = cache_path()?;
    if std::fs::metadata(&path).ok()?.len() > 4 * 1024 * 1024 {
        return None;
    }
    let value: Value = serde_json::from_str(&std::fs::read_to_string(path).ok()?).ok()?;
    SkillUpdates::from_value(&value)
}

/// Seconds since the epoch for `YYYY-MM-DDTHH:MM:SSZ`.
pub fn epoch_seconds(text: &str) -> Option<i64> {
    let (date, time) = text.trim_end_matches('Z').split_once('T')?;
    let mut d = date.splitn(3, '-').map(|p| p.parse::<i64>().ok());
    let (y, m, day) = (d.next()??, d.next()??, d.next()??);
    let mut t = time.splitn(3, ':').map(|p| p.parse::<i64>().ok());
    let (h, min, s) = (t.next()??, t.next()??, t.next()??);
    if !(1..=12).contains(&m) || !(1..=31).contains(&day) || h > 23 || min > 59 || s > 60 {
        return None;
    }
    // Days from civil (Howard Hinnant's algorithm).
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146097 + doe - 719468;
    Some(days * 86400 + h * 3600 + min * 60 + s)
}

pub fn now_seconds() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

#[derive(Debug)]
pub enum CheckEvent {
    /// A step started or the tool printed a line: `(step, detail)`.
    Step(String, String),
    Done(Result<SkillUpdates, CheckError>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CheckError {
    /// The CLI's `result.errorCode` (`npx-missing`, `timeout`, `network`,
    /// `lock-invalid`, `tool-error`, `parse`, `sources-failed`), when it
    /// gave one.
    pub code: Option<String>,
    /// The CLI's own English detail (the tool's words for `tool-error` and
    /// `lock-invalid`).
    pub message: String,
    /// The tool's raw output when the CLI could not read it.
    pub output: String,
    /// Stopped on request: not a failure (the check only reads).
    pub cancelled: bool,
}

#[derive(Clone, Debug)]
pub struct CheckHandle {
    cancelled: Arc<AtomicBool>,
}

impl CheckError {
    /// A short sentence for the code, in the TUI's words; the CLI's
    /// message when the code is missing or new.
    pub fn short(&self) -> String {
        match self.code.as_deref() {
            Some("npx-missing") => "Node.js is missing (npx not found); install Node.js 18+",
            Some("timeout") => "the check took too long and was stopped",
            Some("network") => "could not reach the network (npm registry or GitHub)",
            Some("lock-invalid") => "the skills lock file is invalid; fix or delete it",
            Some("tool-error") => "the skills CLI reported an error",
            Some("parse") => "could not read the skills CLI's answer",
            Some("sources-failed") => "no tracked source could be checked",
            _ => return self.message.clone(),
        }
        .to_owned()
    }

    /// The raw detail worth showing after [`Self::short`]: the tool's own
    /// error line, or the first line of output it printed that could not be
    /// read.
    pub fn detail(&self) -> Option<String> {
        let text = match self.code.as_deref() {
            Some("tool-error" | "lock-invalid") => self.message.as_str(),
            Some("parse") => self.output.as_str(),
            _ => return None,
        };
        text.lines()
            .map(str::trim)
            .find(|line| !line.is_empty())
            .map(str::to_owned)
    }
}

impl CheckHandle {
    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::Relaxed);
    }
}

/// Starts the read-only check in the background.
pub fn spawn_check(sender: Sender<CheckEvent>, cli: String) -> CheckHandle {
    let cancelled = Arc::new(AtomicBool::new(false));
    let stop = Arc::clone(&cancelled);
    thread::spawn(move || {
        let result = run_check(&sender, &cli, &stop);
        let _ = sender.send(CheckEvent::Done(result));
    });
    CheckHandle { cancelled }
}

fn run_check(
    sender: &Sender<CheckEvent>,
    cli: &str,
    cancelled: &AtomicBool,
) -> Result<SkillUpdates, CheckError> {
    let error = |message: String| CheckError {
        code: None,
        message,
        output: String::new(),
        cancelled: false,
    };
    let mut child = Command::new(cli)
        .args(["manage", "skills", "check", "--yes", "--json"])
        .args(["--progress", "jsonl"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| error(format!("could not start {cli}: {e}")))?;
    let stdout = child.stdout.take();
    let reader = thread::spawn(move || {
        let mut text = String::new();
        if let Some(stdout) = stdout {
            let _ = BufReader::new(stdout)
                .take(4 * 1024 * 1024)
                .read_to_string(&mut text);
        }
        text
    });
    let stderr = child.stderr.take();
    let progress = sender.clone();
    let lines = thread::spawn(move || {
        let mut last = Vec::new();
        let Some(stderr) = stderr else {
            return last;
        };
        let mut step = String::from("plan");
        for line in BufReader::new(stderr).lines().map_while(Result::ok) {
            match serde_json::from_str::<Value>(&line) {
                Ok(event) if event.get("phase").is_some() => {
                    let phase = event["phase"].as_str().unwrap_or_default().to_owned();
                    if STEPS.contains(&phase.as_str()) {
                        step = phase;
                        let detail = event["message"].as_str().unwrap_or_default().to_owned();
                        let _ = progress.send(CheckEvent::Step(step.clone(), detail));
                    }
                }
                _ => {
                    let text = strip_ansi(line.trim());
                    if text.is_empty() {
                        continue;
                    }
                    // The tool's own line ("Checking skills from source: …").
                    let _ = progress.send(CheckEvent::Step(step.clone(), text.clone()));
                    last.push(text);
                    if last.len() > 8 {
                        last.remove(0);
                    }
                }
            }
        }
        last
    });
    let status = loop {
        if cancelled.load(Ordering::Relaxed) {
            #[cfg(unix)]
            // SIGINT to the CLI this started; it stops its own child group.
            unsafe {
                libc::kill(child.id() as i32, libc::SIGINT);
            }
            #[cfg(not(unix))]
            let _ = child.kill();
            let _ = child.wait();
            let _ = reader.join();
            let _ = lines.join();
            return Err(CheckError {
                cancelled: true,
                ..error("Check cancelled".into())
            });
        }
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => thread::sleep(Duration::from_millis(30)),
            Err(e) => return Err(error(format!("could not wait for the check: {e}"))),
        }
    };
    let stdout = reader.join().unwrap_or_default();
    let tail = lines.join().unwrap_or_default();
    read_report(&stdout, status.code(), &tail)
}

/// The check's result from the CLI's JSON report.
pub fn read_report(
    stdout: &str,
    code: Option<i32>,
    tail: &[String],
) -> Result<SkillUpdates, CheckError> {
    let report: Option<Value> = serde_json::from_str(stdout.trim()).ok();
    let result = report.as_ref().and_then(|r| r.get("result"));
    let status = result.and_then(|r| r.get("status")).and_then(Value::as_str);
    // A `failed` result can carry its check (every source failed), but is
    // not a result: only `done` and `partial` are.
    if matches!(status, Some("done" | "partial")) {
        if let Some(check) = result.and_then(|r| r.get("check")) {
            if let Some(updates) = SkillUpdates::from_value(check) {
                return Ok(updates);
            }
        }
    }
    let message = result
        .and_then(|r| r.get("message"))
        .and_then(Value::as_str)
        .map(str::to_owned)
        // No report: the CLI refused before running and said why on stderr.
        .or_else(|| tail.last().cloned())
        .unwrap_or_else(|| format!("the check exited {}", code.unwrap_or(-1)));
    let output = result
        .and_then(|r| r.get("output"))
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned();
    let cancelled = status == Some("cancelled");
    let code = result
        .and_then(|r| r.get("errorCode"))
        .and_then(Value::as_str)
        .map(str::to_owned);
    Err(CheckError {
        code,
        message,
        output,
        cancelled,
    })
}

fn strip_ansi(text: &str) -> String {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_check_report_and_failures() {
        let done = r#"{"dryRun":false,"plan":{"action":"skills.check"},
            "result":{"status":"done","exitCode":1,"message":"2 skills can be updated",
            "check":{"checkedAt":"2026-12-10T10:00:00Z","updates":[{"name":"frontend-design"},
            {"name":"tdd"}],"newInSources":[{"source":"a/b","count":3,"names":[]}],"raw":"…"}}}"#;
        let updates = read_report(done, Some(0), &[]).expect("parsed");
        assert!(updates.names.contains("tdd"));
        assert_eq!(updates.new_in_sources, 3);
        assert_eq!(
            updates.summary(),
            "2 skills can be updated · 3 new in tracked sources"
        );

        let unreadable = r#"{"dryRun":false,"plan":{"action":"skills.check"},
            "result":{"status":"failed","message":"could not read the skills CLI's check output",
            "output":"Something new"}}"#;
        let error = read_report(unreadable, Some(1), &[]).expect_err("failed");
        assert!(error.message.contains("could not read"));
        assert_eq!(error.output, "Something new");

        let refused = read_report("", Some(2), &["error: bad".into()]).expect_err("refused");
        assert_eq!(refused.message, "error: bad");
        assert!(!refused.cancelled);

        let stopped = r#"{"dryRun":false,"plan":{"action":"skills.check"},
            "result":{"status":"cancelled","message":"Check cancelled"}}"#;
        let stopped = read_report(stopped, Some(1), &[]).expect_err("stopped");
        assert!(stopped.cancelled);
        assert_eq!(stopped.message, "Check cancelled");

        let partly = r#"{"result":{"status":"done","check":{"checkedAt":"t","updates":[],
            "newInSources":[],"failedSources":["owner/two"],"raw":""}}}"#;
        let partly = read_report(partly, Some(0), &[]).expect("parsed");
        assert_eq!(partly.failed_sources, ["owner/two"]);
        assert_eq!(
            partly.summary(),
            "All checked skills are up to date · 1 source couldn't be checked"
        );
    }

    #[test]
    fn failures_carry_a_code_that_maps_to_a_short_message() {
        let failed = |code: &str, message: &str, output: &str| {
            let json = serde_json::json!({"result": {"status": "failed",
                "errorCode": code, "message": message, "output": output}});
            read_report(&json.to_string(), Some(1), &[]).expect_err("failed")
        };
        let network = failed(
            "network",
            "network error: could not reach … (EADDRNOTAVAIL)",
            "",
        );
        assert_eq!(network.code.as_deref(), Some("network"));
        assert_eq!(
            network.short(),
            "could not reach the network (npm registry or GitHub)"
        );
        assert_eq!(network.detail(), None);
        let lock = failed(
            "lock-invalid",
            "the skills CLI said: [SKILLS_INVALID_GLOBAL_LOCK] Invalid ~/x. Fix or delete the file",
            "",
        );
        assert_eq!(
            lock.short(),
            "the skills lock file is invalid; fix or delete it"
        );
        assert!(
            lock.detail()
                .is_some_and(|d| d.contains("Fix or delete the file"))
        );
        let parse = failed("parse", "could not read", "\nSomething new\nmore");
        assert_eq!(parse.detail().as_deref(), Some("Something new"));
        // No code (an older CLI): the CLI's own message.
        let old = failed("", "something odd", "");
        assert_eq!(old.short(), "something odd");
        for code in ["npx-missing", "timeout", "tool-error", "sources-failed"] {
            let error = failed(code, "m", "");
            assert_ne!(error.short(), "m", "{code}");
        }

        // Every source failed: the failed result carries the check, which is
        // not an answer.
        let none = r#"{"result":{"status":"failed","errorCode":"sources-failed",
            "message":"no source could be checked (a/b); nothing was verified",
            "check":{"checkedAt":"t","updates":[],"newInSources":[],
            "failedSources":["a/b"],"sourceCount":1,"raw":""}}}"#;
        let error = read_report(none, Some(1), &[]).expect_err("not a result");
        assert_eq!(error.code.as_deref(), Some("sources-failed"));
        // A partial result is one.
        let partial = r#"{"result":{"status":"partial","check":{"checkedAt":"t",
            "updates":[{"name":"x"}],"newInSources":[],"failedSources":["a/b","c/d"],"raw":""}}}"#;
        let partial = read_report(partial, Some(0), &[]).expect("partial is a result");
        assert_eq!(
            partial.summary(),
            "1 skill can be updated · 2 sources couldn't be checked"
        );
        // The cache keeps the last good result and notes the failure.
        let cached = SkillUpdates::from_value(&serde_json::json!({"checkedAt": "t",
            "updates": [], "newInSources": [],
            "lastFailure": {"at": "t", "errorCode": "network", "message": "m"}}))
        .expect("cache");
        assert_eq!(
            cached.summary(),
            "All checked skills are up to date · last check failed"
        );
    }

    #[test]
    fn times_and_ages() {
        assert_eq!(epoch_seconds("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(epoch_seconds("2026-12-10T10:00:00Z"), Some(1_796_896_800));
        assert_eq!(epoch_seconds("nope"), None);
        let updates = SkillUpdates {
            checked_at: "2026-12-10T10:00:00Z".into(),
            ..SkillUpdates::default()
        };
        let at = 1_796_896_800;
        assert_eq!(
            updates.checked_ago(at + 5).as_deref(),
            Some("checked just now")
        );
        assert_eq!(
            updates.checked_ago(at + 300).as_deref(),
            Some("checked 5 min ago")
        );
        assert_eq!(
            updates.checked_ago(at + 7200).as_deref(),
            Some("checked 2 hours ago")
        );
        assert_eq!(
            updates.checked_ago(at + 86400).as_deref(),
            Some("checked 1 day ago")
        );
        assert_eq!(strip_ansi("\x1b[2m↑ a\x1b[0m"), "↑ a");
    }
}
