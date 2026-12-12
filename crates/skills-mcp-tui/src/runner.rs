use inventory_core::{InventorySnapshot, PRODUCER_NAME, ProgressEvent, SCHEMA_VERSION};
use std::io::{BufRead, BufReader, Read};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
    mpsc::Sender,
};
use std::thread;
use std::time::Duration;

#[derive(Debug)]
pub enum ScanEvent {
    Progress(ProgressEvent),
    Finished(Box<ScanResult>),
}

#[derive(Debug)]
pub struct ScanResult {
    pub snapshot: Option<InventorySnapshot>,
    pub warning: Option<String>,
    pub error: Option<String>,
}

#[derive(Clone, Debug)]
pub struct ScanHandle {
    cancelled: Arc<AtomicBool>,
}

impl ScanHandle {
    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::Relaxed);
    }
}

pub fn spawn_scan(
    sender: Sender<ScanEvent>,
    executable: String,
    input: Option<PathBuf>,
) -> ScanHandle {
    let cancelled = Arc::new(AtomicBool::new(false));
    let worker_cancelled = Arc::clone(&cancelled);
    thread::spawn(move || run_scan(sender, executable, input, worker_cancelled));
    ScanHandle { cancelled }
}

fn run_scan(
    sender: Sender<ScanEvent>,
    executable: String,
    input: Option<PathBuf>,
    cancelled: Arc<AtomicBool>,
) {
    let mut command = Command::new(&executable);
    match input {
        Some(path) => {
            command.args(["query", "--input"]);
            command.arg(path);
            command.args(["--format", "json", "--progress", "off"]);
        }
        None => {
            command.args(["scan", "--format", "json", "--progress", "jsonl"]);
        }
    }
    let mut child = match command
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
    {
        Ok(child) => child,
        Err(error) => {
            let _ = sender.send(ScanEvent::Finished(Box::new(ScanResult {
                snapshot: None,
                warning: None,
                error: Some(format!("could not start {executable}: {error}")),
            })));
            return;
        }
    };

    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    let stdout_thread = thread::spawn(move || {
        let mut output = String::new();
        if let Some(stdout) = stdout {
            let _ = BufReader::new(stdout).read_to_string(&mut output);
        }
        output
    });
    let progress_sender = sender.clone();
    let stderr_thread = thread::spawn(move || {
        let mut messages = Vec::new();
        if let Some(stderr) = stderr {
            for line in BufReader::new(stderr).lines().map_while(Result::ok) {
                if let Ok(progress) = serde_json::from_str::<ProgressEvent>(&line) {
                    let _ = progress_sender.send(ScanEvent::Progress(progress));
                } else if !line.trim().is_empty() {
                    messages.push(line);
                }
            }
        }
        messages.join("\n")
    });

    let status = loop {
        if cancelled.load(Ordering::Relaxed) {
            let _ = child.kill();
            let _ = child.wait();
            let _ = stdout_thread.join();
            let _ = stderr_thread.join();
            let _ = sender.send(ScanEvent::Finished(Box::new(ScanResult {
                snapshot: None,
                warning: None,
                error: Some("scan cancelled".into()),
            })));
            return;
        }
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => thread::sleep(Duration::from_millis(20)),
            Err(error) => {
                let _ = child.kill();
                let _ = child.wait();
                let _ = sender.send(ScanEvent::Finished(Box::new(ScanResult {
                    snapshot: None,
                    warning: None,
                    error: Some(format!("could not wait for scan: {error}")),
                })));
                return;
            }
        }
    };

    let output = stdout_thread.join().unwrap_or_default();
    let stderr = stderr_thread.join().unwrap_or_default();
    let exit_code = status.code().unwrap_or(-1);
    if exit_code == 4 {
        let _ = sender.send(ScanEvent::Finished(Box::new(ScanResult {
            snapshot: None,
            warning: None,
            error: Some("scan timed out".into()),
        })));
        return;
    }
    let snapshot = match parse_snapshot(&output) {
        Ok(snapshot) => Some(snapshot),
        Err(error) => {
            let detail = if stderr.is_empty() {
                error
            } else {
                stderr.clone()
            };
            let _ = sender.send(ScanEvent::Finished(Box::new(ScanResult {
                snapshot: None,
                warning: None,
                error: Some(format!("scan failed (exit {exit_code}): {detail}")),
            })));
            return;
        }
    };

    if exit_code != 0 && exit_code != 3 {
        let detail = if stderr.is_empty() {
            format!("scan failed (exit {exit_code})")
        } else {
            stderr
        };
        let _ = sender.send(ScanEvent::Finished(Box::new(ScanResult {
            snapshot: None,
            warning: None,
            error: Some(detail),
        })));
        return;
    }

    let _ = sender.send(ScanEvent::Finished(Box::new(ScanResult {
        snapshot,
        warning: (exit_code == 3).then(|| "partial scan: some sources could not be read".into()),
        error: None,
    })));
}

fn parse_snapshot(data: &str) -> Result<InventorySnapshot, String> {
    let snapshot: InventorySnapshot = serde_json::from_str(data)
        .map_err(|error| format!("invalid inventory snapshot: {error}"))?;
    if snapshot.schema_version != SCHEMA_VERSION {
        return Err(format!(
            "unsupported snapshot schema {}; expected {}",
            snapshot.schema_version, SCHEMA_VERSION
        ));
    }
    if snapshot.producer.name != PRODUCER_NAME {
        return Err(format!(
            "unsupported snapshot producer {}; expected {}",
            snapshot.producer.name, PRODUCER_NAME
        ));
    }
    Ok(snapshot)
}

#[cfg(test)]
mod tests {
    use super::*;
    use inventory_core::{Producer, ScanLimits, ScanMetadata};

    #[test]
    fn rejects_wrong_schema_without_starting_a_process() {
        let snapshot = InventorySnapshot {
            schema_version: 2,
            producer: Producer {
                name: PRODUCER_NAME.into(),
                version: "0.1.0".into(),
                os: "linux".into(),
                arch: "x86_64".into(),
            },
            scan: ScanMetadata {
                status: "complete".into(),
                started_at: "2026-01-01T00:00:00Z".into(),
                completed_at: "2026-01-01T00:00:01Z".into(),
                cwd: "/tmp".into(),
                home: None,
                workspaces: Vec::new(),
                limits: ScanLimits {
                    max_file_bytes: 1,
                    max_entries_per_source: 1,
                    max_depth: 1,
                    timeout_ms: 1,
                },
                scanned_sources: 0,
                detected_clients: Vec::new(),
                client_skill_dirs: Default::default(),
                hidden_clients: Vec::new(),
                clients: Vec::new(),
            },
            sources: Vec::new(),
            skills: Vec::new(),
            mcps: Vec::new(),
            plugins: Vec::new(),
            marketplaces: Vec::new(),
            diagnostics: Vec::new(),
        };
        let data = serde_json::to_string(&snapshot).expect("test snapshot should encode");
        let error = parse_snapshot(&data).expect_err("schema v2 must be rejected");
        assert!(error.contains("unsupported snapshot schema"));
    }
}
