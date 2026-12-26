//! Scheduled jobs on this Mac: the user's own launchd agents
//! (`~/Library/LaunchAgents`), read when the inventory is scanned.
//!
//! Read-only. A job is listed when it runs a script from the home folder
//! (updaters that apps install are left out) or when it has a note. Notes
//! are optional and stay on this machine, in `automations.toml` beside
//! `desktop.toml`:
//!
//! ```toml
//! ["com.example.backup"]
//! name = "Backup"
//! via = "Shell script on this Mac"
//! how = "Copies the folder to the cloud drive."
//! ```
//!
//! Environment variables and script arguments are never read into a record,
//! and secrets in a log line are masked.

use crate::i18n::{t, tf, tn};
use inventory_core::mask_secrets;
use serde_json::Value;
use std::collections::BTreeMap;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const MAX_BYTES: u64 = 64 * 1024;
const MAX_LOG_LINE: usize = 240;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Note {
    pub name: String,
    /// Where and with what it runs, in a few words.
    pub via: String,
    /// One or two sentences on how it works.
    pub how: String,
}

/// What launchd says about a job.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum State {
    /// Not loaded: it will not run.
    #[default]
    Off,
    Running,
    /// Loaded, but not run since the last login.
    Waiting,
    /// The exit code of the last run.
    Exited(i32),
}

/// What a job starts, when no note says it better.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Program {
    Python,
    Shell,
    Node,
    #[default]
    Other,
}

const TRIGGERS: [&str; 5] = [
    "StartInterval",
    "StartCalendarInterval",
    "WatchPaths",
    "KeepAlive",
    "RunAtLoad",
];

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Automation {
    pub label: String,
    pub name: String,
    /// The plist keys that start it; worded when shown, so a language change
    /// needs no rescan.
    pub triggers: Value,
    /// The note's words; empty: say what kind of program it is.
    pub via: String,
    pub program: Program,
    pub how: String,
    /// The script it starts, or its plist when there is none.
    pub path: String,
    pub log: String,
    /// When the log was last written, and its last line.
    pub log_time: String,
    pub log_line: String,
    pub state: State,
}

impl Automation {
    pub fn is_on(&self) -> bool {
        self.state != State::Off
    }

    /// The last run failed. Scripts can exit 0 after a failure they only
    /// logged, so the last log line counts too.
    pub fn failed(&self) -> bool {
        matches!(self.state, State::Exited(code) if code != 0) || reads_as_failure(&self.log_line)
    }

    /// Where and with what it runs, in a few words.
    pub fn runs_on(&self) -> String {
        if !self.via.is_empty() {
            return self.via.clone();
        }
        t(match self.program {
            Program::Python => "desktop.automation.via.python",
            Program::Shell => "desktop.automation.via.shell",
            Program::Node => "desktop.automation.via.node",
            Program::Other => "desktop.automation.via.program",
        })
    }

    pub fn schedule(&self) -> String {
        schedule(&self.triggers)
    }

    pub fn last_run(&self) -> String {
        match self.state {
            State::Off => t("desktop.automation.run.off"),
            State::Running => t("desktop.automation.run.now"),
            State::Waiting => t("desktop.automation.run.waiting"),
            State::Exited(0) if self.failed() => t("desktop.automation.run.logged"),
            State::Exited(0) => t("desktop.automation.run.ok"),
            State::Exited(code) => tf("desktop.automation.run.exit", &[&code.to_string()]),
        }
    }
}

fn reads_as_failure(line: &str) -> bool {
    line.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .any(|word| matches!(word, "failed" | "failure" | "error" | "traceback"))
        || line
            .split([' ', ':'])
            .any(|word| word.ends_with("Error") || word.ends_with("Exception"))
}

/// Every automation under `home`, by name. Empty where there is no launchd.
pub fn load(home: &Path, notes_file: Option<&Path>) -> Vec<Automation> {
    if !cfg!(target_os = "macos") {
        return Vec::new();
    }
    let notes = notes_file
        .and_then(read_bounded)
        .map(|text| parse_notes(&text))
        .unwrap_or_default();
    let Ok(entries) = std::fs::read_dir(home.join("Library/LaunchAgents")) else {
        return Vec::new();
    };
    let mut found: Vec<Automation> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|e| e == "plist"))
        .filter_map(|path| {
            let mut job = from_plist(&plist_json(&path)?, &path, home, &notes)?;
            job.state = launchd_state(&job.label);
            if !job.log.is_empty() {
                (job.log_time, job.log_line) = log_tail(Path::new(&job.log)).unwrap_or_default();
            }
            Some(job)
        })
        .collect();
    found.sort_by_key(|job| job.name.to_lowercase());
    found
}

fn read_bounded(path: &Path) -> Option<String> {
    let mut text = String::new();
    std::fs::File::open(path)
        .ok()?
        .take(MAX_BYTES)
        .read_to_string(&mut text)
        .ok()?;
    Some(text)
}

pub fn parse_notes(text: &str) -> BTreeMap<String, Note> {
    let Ok(table) = text.parse::<toml::Table>() else {
        return BTreeMap::new();
    };
    table
        .iter()
        .filter_map(|(label, value)| {
            let entry = value.as_table()?;
            let get = |key: &str| {
                entry
                    .get(key)
                    .and_then(|v| v.as_str())
                    .unwrap_or_default()
                    .trim()
                    .to_owned()
            };
            Some((
                label.clone(),
                Note {
                    name: get("name"),
                    via: get("via"),
                    how: get("how"),
                },
            ))
        })
        .collect()
}

fn output(program: &str, args: &[&std::ffi::OsStr]) -> Option<Vec<u8>> {
    let out = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    out.status.success().then_some(out.stdout)
}

/// Plists come in XML and binary; `plutil` reads both.
fn plist_json(path: &Path) -> Option<Value> {
    let args = ["-convert", "json", "-o", "-", "--"].map(std::ffi::OsStr::new);
    let args: Vec<_> = args.into_iter().chain([path.as_os_str()]).collect();
    serde_json::from_slice(&output("/usr/bin/plutil", &args)?).ok()
}

fn from_plist(
    plist: &Value,
    file: &Path,
    home: &Path,
    notes: &BTreeMap<String, Note>,
) -> Option<Automation> {
    let label = plist["Label"].as_str()?.to_owned();
    let mut command: Vec<&str> = plist["ProgramArguments"]
        .as_array()
        .map(|args| args.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default();
    if command.is_empty() {
        command.extend(plist["Program"].as_str());
    }
    let script = own_script(&command, home);
    let note = notes.get(&label);
    if script.is_none() && note.is_none() {
        return None;
    }
    let note = note.cloned().unwrap_or_default();
    Some(Automation {
        name: if note.name.is_empty() {
            label.clone()
        } else {
            note.name
        },
        via: note.via,
        program: program(&command, script),
        triggers: TRIGGERS
            .iter()
            .map(|key| (key.to_string(), plist[*key].clone()))
            .collect(),
        how: note.how,
        path: script.map_or_else(|| file.display().to_string(), str::to_owned),
        log: ["StandardOutPath", "StandardErrorPath"]
            .iter()
            .find_map(|key| plist[*key].as_str())
            .filter(|path| *path != "/dev/null")
            .unwrap_or_default()
            .to_owned(),
        label,
        ..Default::default()
    })
}

/// The script from the home folder that a command starts. An interpreter
/// kept there (a venv) is not the script, and neither is anything in
/// `~/Library` or `~/Applications`, where apps put their updaters.
fn own_script<'a>(command: &[&'a str], home: &Path) -> Option<&'a str> {
    command.iter().enumerate().find_map(|(i, arg)| {
        let path = Path::new(arg);
        let rest = path.strip_prefix(home).ok()?;
        let app = rest.starts_with("Library") || rest.starts_with("Applications");
        let interpreter = i == 0 && command.len() > 1 && path.extension().is_none();
        (!app && !interpreter).then_some(*arg)
    })
}

fn program(command: &[&str], script: Option<&str>) -> Program {
    let extension = script
        .and_then(|s| Path::new(s).extension())
        .and_then(|e| e.to_str())
        .unwrap_or_default();
    let program = command
        .first()
        .and_then(|p| Path::new(p).file_name())
        .and_then(|p| p.to_str())
        .unwrap_or_default();
    match (extension, program) {
        ("py", _) => Program::Python,
        ("sh" | "zsh" | "bash", _) | (_, "sh" | "zsh" | "bash") => Program::Shell,
        ("js" | "mjs" | "ts", _) | (_, "node") => Program::Node,
        _ => Program::Other,
    }
}

/// When launchd starts it, in words: "Hourly 09:05–18:05, at login".
fn schedule(plist: &Value) -> String {
    let mut parts = Vec::new();
    if let Some(seconds) = plist["StartInterval"].as_u64() {
        parts.push(every(seconds));
    }
    let calendar = &plist["StartCalendarInterval"];
    match calendar {
        Value::Array(entries) => parts.extend(calendar_text(&entries.iter().collect::<Vec<_>>())),
        Value::Object(_) => parts.extend(calendar_text(&[calendar])),
        _ => {}
    }
    if let Some(first) = plist["WatchPaths"].as_array().and_then(|p| p.first()) {
        let name = first
            .as_str()
            .and_then(|p| Path::new(p).file_name())
            .and_then(|n| n.to_str())
            .unwrap_or("…");
        parts.push(tf("desktop.automation.when.changes", &[name]));
    }
    match &plist["KeepAlive"] {
        Value::Bool(true) => parts.push(t("desktop.automation.when.always")),
        Value::Object(_) => parts.push(t("desktop.automation.when.restarted")),
        _ => {}
    }
    if plist["RunAtLoad"].as_bool() == Some(true) {
        parts.push(t("desktop.automation.when.login"));
    }
    if parts.is_empty() {
        return t("desktop.automation.when.manual");
    }
    let text = parts.join(", ");
    let mut chars = text.chars();
    chars
        .next()
        .map(|c| c.to_uppercase().chain(chars).collect())
        .unwrap_or_default()
}

fn every(seconds: u64) -> String {
    let (n, unit) = match seconds {
        s if s > 0 && s % 86_400 == 0 => (s / 86_400, "desktop.automation.every.day"),
        s if s > 0 && s % 3_600 == 0 => (s / 3_600, "desktop.automation.every.hour"),
        s if s > 0 && s % 60 == 0 => (s / 60, "desktop.automation.every.minute"),
        s => (s, "desktop.automation.every.second"),
    };
    tn(unit, n as usize, &[])
}

/// Entries for the same days are read together; three or more in a row an
/// hour apart become one range.
fn calendar_text(entries: &[&Value]) -> Vec<String> {
    let mut by_day: BTreeMap<String, Vec<(Option<u64>, u64)>> = BTreeMap::new();
    for entry in entries {
        by_day.entry(day_text(entry)).or_default().push((
            entry["Hour"].as_u64(),
            entry["Minute"].as_u64().unwrap_or(0),
        ));
    }
    let mut out = Vec::new();
    for (day, mut times) in by_day {
        times.sort_unstable();
        times.dedup();
        let mut parts = Vec::new();
        let mut i = 0;
        while i < times.len() {
            let (Some(hour), minute) = times[i] else {
                parts.push(tf(
                    "desktop.automation.when.minute",
                    &[&format!("{:02}", times[i].1)],
                ));
                i += 1;
                continue;
            };
            let run = (i..times.len())
                .take_while(|&j| times[j] == (Some(hour + (j - i) as u64), minute))
                .count();
            if run >= 3 {
                let last = hour + run as u64 - 1;
                parts.push(tf(
                    "desktop.automation.when.hourly",
                    &[&format!("{hour:02}:{minute:02}–{last:02}:{minute:02}")],
                ));
                i += run;
            } else {
                parts.push(format!("{hour:02}:{minute:02}"));
                i += 1;
            }
        }
        let text = parts.join(", ");
        out.push(match day.as_str() {
            "" if times.len() == 1 && times[0].0.is_some() => {
                tf("desktop.automation.when.daily", &[&text])
            }
            "" => text,
            _ => tf("desktop.automation.when.on", &[&day, &text]),
        });
    }
    out
}

fn day_text(entry: &Value) -> String {
    const DAYS: [&str; 7] = [
        "desktop.automation.sun",
        "desktop.automation.mon",
        "desktop.automation.tue",
        "desktop.automation.wed",
        "desktop.automation.thu",
        "desktop.automation.fri",
        "desktop.automation.sat",
    ];
    let mut parts = Vec::new();
    if let Some(day) = entry["Weekday"].as_u64() {
        parts.push(t(DAYS[(day % 7) as usize]));
    }
    if let Some(day) = entry["Day"].as_u64() {
        parts.push(tf("desktop.automation.when.day", &[&day.to_string()]));
    }
    if let Some(month) = entry["Month"].as_u64() {
        parts.push(tf("desktop.automation.when.month", &[&month.to_string()]));
    }
    parts.join(", ")
}

fn launchd_state(label: &str) -> State {
    let Some(uid) = output("/usr/bin/id", &["-u".as_ref()]) else {
        return State::Off;
    };
    let target = format!("gui/{}/{label}", String::from_utf8_lossy(&uid).trim());
    output("/bin/launchctl", &["print".as_ref(), target.as_ref()])
        .map(|out| parse_state(&String::from_utf8_lossy(&out)))
        .unwrap_or_default()
}

/// `launchctl print`'s own label, not display text.
const EXIT_CODE: &str = "last exit code";

/// Reads the service's own lines of `launchctl print` (one tab deep).
fn parse_state(text: &str) -> State {
    let value = |key: &str| {
        text.lines().find_map(|line| {
            line.strip_prefix('\t')?
                .strip_prefix(key)?
                .strip_prefix(" = ")
        })
    };
    if value("state") == Some("running") {
        return State::Running;
    }
    // "0", "1", "78: EX_CONFIG" or "(never exited)".
    value(EXIT_CODE)
        .and_then(|v| v.split(':').next()?.trim().parse().ok())
        .map_or(State::Waiting, State::Exited)
}

fn log_tail(path: &Path) -> Option<(String, String)> {
    const TAIL: u64 = 8 * 1024;
    let mut file = std::fs::File::open(path).ok()?;
    let meta = file.metadata().ok()?;
    if !meta.is_file() {
        return None;
    }
    let time = chrono::DateTime::<chrono::Local>::from(meta.modified().ok()?)
        .format("%d %b, %H:%M")
        .to_string();
    file.seek(SeekFrom::Start(meta.len().saturating_sub(TAIL)))
        .ok()?;
    let mut bytes = Vec::new();
    file.take(TAIL).read_to_end(&mut bytes).ok()?;
    let text = String::from_utf8_lossy(&bytes);
    let line = text
        .lines()
        .rev()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or_default();
    // Mask first: a token cut in half may no longer look like one.
    let line = mask_secrets(line).chars().take(MAX_LOG_LINE).collect();
    Some((time, line))
}

/// `automations.toml` beside the app's settings.
pub fn notes_path() -> Option<PathBuf> {
    Some(crate::settings::path()?.with_file_name("automations.toml"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn schedules_read_as_words() {
        let hours: Vec<Value> = [(0, 15), (9, 5), (10, 5), (11, 5)]
            .iter()
            .map(|(h, m)| json!({"Hour": h, "Minute": m}))
            .collect();
        for (plist, text) in [
            (json!({"StartInterval": 300}), "Every 5 minutes"),
            (json!({"StartInterval": 3600}), "Every hour"),
            (
                json!({"StartCalendarInterval": {"Hour": 16, "Minute": 0}}),
                "Daily at 16:00",
            ),
            (
                json!({"StartCalendarInterval": hours, "RunAtLoad": true}),
                "00:15, hourly 09:05–11:05, at login",
            ),
            (
                json!({"StartCalendarInterval": {"Weekday": 1, "Hour": 8}}),
                "Mon at 08:00",
            ),
            (
                json!({"StartCalendarInterval": {"Minute": 5}}),
                "Every hour at :05",
            ),
            (json!({"WatchPaths": ["/x/In box"]}), "When In box changes"),
            (json!({}), "Only when started by hand"),
        ] {
            assert_eq!(schedule(&plist), text);
        }
    }

    #[test]
    fn lists_own_scripts_and_noted_jobs_only() {
        let home = Path::new("/Users/me");
        let file = Path::new("/Users/me/Library/LaunchAgents/x.plist");
        let read = |command: Value, notes: &str| {
            let plist = json!({"Label": "a.b", "ProgramArguments": command,
                "EnvironmentVariables": {"TOKEN": "secret"}});
            from_plist(&plist, file, home, &parse_notes(notes))
        };
        let job = read(
            json!(["/Users/me/venv/bin/python", "/Users/me/x/run.py"]),
            "",
        )
        .unwrap();
        assert_eq!(
            (job.name.as_str(), job.path.as_str()),
            ("a.b", "/Users/me/x/run.py")
        );
        assert_eq!(job.program, Program::Python);
        assert!(!format!("{job:?}").contains("secret"));

        let updater = json!(["/Users/me/Library/App/Updater", "--wake"]);
        assert_eq!(read(updater.clone(), ""), None);
        let noted = read(
            updater,
            "[\"a.b\"]\nname = \"N\"\nvia = \"Cloud\"\nhow = \"H\"",
        )
        .unwrap();
        assert_eq!((noted.name.as_str(), noted.via.as_str()), ("N", "Cloud"));
        assert_eq!(noted.path, file.display().to_string());
    }

    #[test]
    fn reads_launchd_state() {
        let print = |state: &str, code: &str| {
            format!(
                "gui/1/x = {{\n\tstate = {state}\n\tlast exit code = {code}\n\n\tt = {{\n\t\tstate = running\n\t}}\n}}"
            )
        };
        assert_eq!(parse_state(&print("running", "0")), State::Running);
        assert_eq!(parse_state(&print("not running", "0")), State::Exited(0));
        assert_eq!(
            parse_state(&print("not running", "78: EX_CONFIG")),
            State::Exited(78)
        );
        assert_eq!(
            parse_state(&print("not running", "(never exited)")),
            State::Waiting
        );
    }

    #[test]
    fn a_logged_failure_counts_even_with_exit_code_0() {
        let job = |line: &str, code| Automation {
            log_line: line.into(),
            state: State::Exited(code),
            ..Default::default()
        };
        assert!(job("16:00 rsync failed (0)", 0).failed());
        assert!(job("ValueError: bad date", 0).failed());
        assert!(job("ok", 1).failed());
        assert!(!job("16:00 ok", 0).failed());
        assert!(!job("terrors avoided", 0).failed());
    }
}
