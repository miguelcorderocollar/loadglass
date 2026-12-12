//! "Is there a new Loadglass?" (issue #103, Phase 0: notify only).
//!
//! The CLI owns the check: `loadglass update --check --json` contacts
//! GitHub only when the user turned checks on, at most once a day, and
//! otherwise answers from its cache. The app asks it in the background at
//! launch, and turns checks on or off or skips a version through the same
//! command. Its report also carries the CLI's snapshot schema, so a CLI
//! from another release is named instead of failing later in a manage run.

use serde::Deserialize;
use std::io::Read;
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// The CLI waits at most 5 s for GitHub; this covers that and a slow start.
const LIMIT: Duration = Duration::from_secs(20);
/// Updates the CLI and the plugin together; shown when the CLI is too old
/// to name its own update command.
pub const INSTALL_COMMAND: &str = "curl -fsSL https://raw.githubusercontent.com/miguelcorderocollar/loadglass/main/install.sh -o install.sh && sh install.sh";

/// The CLI's `update --json` report (the fields the app uses).
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    #[serde(default)]
    pub current_version: String,
    #[serde(default)]
    pub schema_version: u32,
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub disabled_reason: Option<String>,
    #[serde(default)]
    pub explanation: Option<String>,
    pub status: String,
    #[serde(default)]
    pub latest_version: Option<String>,
    #[serde(default)]
    pub notes_url: Option<String>,
    #[serde(default)]
    pub install: Install,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Install {
    #[serde(default)]
    pub method: String,
    #[serde(default)]
    pub command: Option<String>,
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub plugin_command: Option<String>,
}

impl Report {
    pub fn parse(text: &str) -> Option<Self> {
        if text.len() > 64 * 1024 {
            return None;
        }
        serde_json::from_str(text.trim()).ok()
    }

    /// The version to announce, when there is one.
    pub fn available(&self) -> Option<&str> {
        (self.status == "available")
            .then_some(self.latest_version.as_deref())
            .flatten()
            .filter(|v| !v.is_empty())
    }

    pub fn notes_url(&self) -> Option<String> {
        // Only this repository's release pages are opened (the CLI's rule).
        inventory_core::update::safe_notes_url(self.notes_url.as_deref()?)
    }

    pub fn download_url(&self) -> Option<String> {
        inventory_core::update::safe_download_url(self.install.url.as_deref()?)
    }

    /// Everything to paste, one command per line.
    pub fn command_text(&self) -> String {
        [&self.install.command, &self.install.plugin_command]
            .into_iter()
            .flatten()
            .filter(|c| !c.is_empty())
            .cloned()
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// The CLI writes another snapshot schema than this app reads.
    pub fn compat(&self) -> Option<Compat> {
        let ours = u32::from(inventory_core::SCHEMA_VERSION);
        let theirs = self.schema_version;
        if theirs == 0 || theirs == ours {
            return None;
        }
        let command = match self.command_text() {
            text if !text.is_empty() && theirs > ours => text,
            _ => INSTALL_COMMAND.to_owned(),
        };
        Some(Compat {
            cli_older: theirs < ours,
            cli_schema: theirs,
            app_schema: ours,
            command,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Compat {
    pub cli_older: bool,
    pub cli_schema: u32,
    pub app_schema: u32,
    pub command: String,
}

impl Compat {
    pub fn message(&self) -> String {
        crate::i18n::tf(
            if self.cli_older {
                "compat.cliTooOld"
            } else {
                "compat.cliTooNew"
            },
            &[
                &self.cli_schema.to_string(),
                &self.app_schema.to_string(),
                &self.command,
            ],
        )
    }
}

/// What one CLI run gave.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    Report(Box<Report>),
    /// The CLI predates `loadglass update`.
    Unsupported,
    Failed(String),
}

/// Reads a finished run: exit status, stdout, stderr.
pub fn outcome(code: Option<i32>, stdout: &str, stderr: &str) -> Outcome {
    if code == Some(2)
        && (stderr.contains("unrecognized subcommand") || stderr.contains("unexpected argument"))
    {
        return Outcome::Unsupported;
    }
    if code != Some(0) {
        let line = stderr.trim().lines().last().unwrap_or_default();
        let detail: String = if line.is_empty() {
            format!("exit {}", code.map_or("?".into(), |c| c.to_string()))
        } else {
            line.chars().take(200).collect()
        };
        return Outcome::Failed(detail);
    }
    match Report::parse(stdout) {
        Some(report) => Outcome::Report(Box::new(report)),
        None => Outcome::Failed(crate::i18n::t("version.errorParse")),
    }
}

/// A CLI run on a background thread; poll `result`.
pub struct Job {
    pub result: Arc<Mutex<Option<Outcome>>>,
}

pub fn start(cli: &str, args: &[&str]) -> Job {
    let result = Arc::new(Mutex::new(None));
    let slot = result.clone();
    let mut command = Command::new(cli);
    command
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let cli = cli.to_owned();
    std::thread::spawn(move || {
        let done = run(command, &cli);
        if let Ok(mut slot) = slot.lock() {
            *slot = Some(done);
        }
    });
    Job { result }
}

fn run(mut command: Command, cli: &str) -> Outcome {
    let mut child = match command.spawn() {
        Ok(child) => child,
        Err(_) => return Outcome::Failed(crate::i18n::tf("version.errorStart", &[cli])),
    };
    // Both pipes on their own threads, so a chatty CLI cannot block.
    let mut out = child.stdout.take();
    let mut err = child.stderr.take();
    let read_out = std::thread::spawn(move || {
        let mut text = String::new();
        if let Some(out) = out.as_mut() {
            let _ = out.take(256 * 1024).read_to_string(&mut text);
        }
        text
    });
    let read_err = std::thread::spawn(move || {
        let mut text = String::new();
        if let Some(err) = err.as_mut() {
            let _ = err.take(64 * 1024).read_to_string(&mut text);
        }
        text
    });
    let started = Instant::now();
    let code = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status.code(),
            Ok(None) if started.elapsed() > LIMIT => {
                // Only the child this function started.
                let _ = child.kill();
                let _ = child.wait();
                break None;
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(50)),
            Err(_) => break None,
        }
    };
    let stdout = read_out.join().unwrap_or_default();
    let stderr = read_err.join().unwrap_or_default();
    outcome(code, &stdout, &stderr)
}

#[cfg(test)]
mod tests {
    use super::*;

    const AVAILABLE: &str = r#"{
      "currentVersion": "0.2.0", "schemaVersion": 3, "enabled": true,
      "status": "available", "checkedNow": true, "latestVersion": "0.3.0",
      "notesUrl": "https://github.com/miguelcorderocollar/loadglass/releases/tag/v0.3.0",
      "install": {"method": "installScript", "command": "sh install.sh",
                  "pluginCommand": "omarchy plugin update miguelcorderocollar.loadglass"},
      "configPath": "c", "cachePath": "k"
    }"#;

    #[test]
    fn reads_an_available_version_and_its_command() {
        let report = Report::parse(AVAILABLE).expect("parses");
        assert_eq!(report.available(), Some("0.3.0"));
        assert!(report.notes_url().unwrap().ends_with("/v0.3.0"));
        assert_eq!(
            report.command_text(),
            "sh install.sh\nomarchy plugin update miguelcorderocollar.loadglass"
        );
        assert_eq!(report.compat(), None);
        let skipped = Report {
            status: "skipped".into(),
            ..report.clone()
        };
        assert_eq!(skipped.available(), None);
        // A link elsewhere, or one that climbs out of the releases, is
        // never opened.
        for bad in [
            "https://evil.example/",
            "https://github.com/miguelcorderocollar/loadglass/releases/tag/../../../evil",
            "https://github.com/miguelcorderocollar/loadglass/releases/tag/%2e%2e",
            "https://github.com/miguelcorderocollar/loadglass/releases/tag/v1?x",
            "https://github.com/miguelcorderocollar/loadglass/issues/1",
        ] {
            let foreign = Report {
                notes_url: Some(bad.into()),
                install: Install {
                    url: Some(bad.into()),
                    ..Install::default()
                },
                ..report.clone()
            };
            assert_eq!(foreign.notes_url(), None, "{bad}");
            assert_eq!(foreign.download_url(), None, "{bad}");
        }
        let mac = Report {
            install: Install {
                url: Some(
                    "https://github.com/miguelcorderocollar/loadglass/releases/latest".into(),
                ),
                ..Install::default()
            },
            ..report
        };
        assert!(mac.download_url().is_some());
    }

    #[test]
    fn names_a_cli_from_another_release() {
        crate::i18n::set_language("en");
        let report = Report::parse(AVAILABLE).unwrap();
        let newer = Report {
            schema_version: 4,
            ..report.clone()
        };
        let compat = newer.compat().expect("mismatch");
        assert!(!compat.cli_older);
        assert!(compat.message().contains("newer than this view"));
        assert!(compat.message().contains("sh install.sh"));
        let older = Report {
            schema_version: 2,
            ..report
        };
        let compat = older.compat().unwrap();
        assert!(compat.cli_older);
        assert_eq!(compat.command, INSTALL_COMMAND);
    }

    #[test]
    fn old_clis_and_failures_are_told_apart() {
        crate::i18n::set_language("en");
        assert_eq!(
            outcome(
                Some(2),
                "",
                "error: unrecognized subcommand 'update'\n\nUsage: loadglass <COMMAND>"
            ),
            Outcome::Unsupported
        );
        assert_eq!(
            outcome(Some(1), "", "loadglass: HOME is not set\n"),
            Outcome::Failed("loadglass: HOME is not set".into())
        );
        assert_eq!(
            outcome(Some(0), "not json", ""),
            Outcome::Failed(crate::i18n::t("version.errorParse"))
        );
        assert!(matches!(
            outcome(Some(0), AVAILABLE, ""),
            Outcome::Report(_)
        ));
    }

    #[test]
    fn a_missing_cli_fails_quietly() {
        crate::i18n::set_language("en");
        let job = start("/nonexistent/loadglass-test-cli", &["update", "--json"]);
        let started = Instant::now();
        let result = loop {
            if let Some(done) = job.result.lock().unwrap().take() {
                break done;
            }
            assert!(started.elapsed() < Duration::from_secs(10));
            std::thread::sleep(Duration::from_millis(20));
        };
        assert!(matches!(result, Outcome::Failed(text) if text.contains("Could not start")));
    }
}
