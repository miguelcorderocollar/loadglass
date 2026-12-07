//! Runs `inventory_core::scan` on a background thread, the same way
//! `skills-mcp scan --include-system` does, and reports progress through a
//! shared, lock-protected state that the UI polls while it animates.

use inventory_core::{HostContext, InventorySnapshot, ProgressEvent, ScanError, ScanOptions};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// The CLI's default `--timeout` for `scan`.
const TIMEOUT: Duration = Duration::from_secs(30);

#[derive(Clone, Debug, Default)]
pub struct Progress {
    /// Sources visited so far and the total, from `ProgressEvent.message`.
    pub completed: usize,
    pub total: usize,
    pub phase: String,
    /// The source being read, as an absolute path (the UI shortens it).
    pub path: String,
}

pub enum Outcome {
    Done(Box<InventorySnapshot>, Duration),
    Failed(String),
}

pub struct ScanJob {
    pub progress: Arc<Mutex<Progress>>,
    pub result: Arc<Mutex<Option<Outcome>>>,
    pub cancel: Arc<AtomicBool>,
    pub started: Instant,
}

pub fn start() -> ScanJob {
    let progress = Arc::new(Mutex::new(Progress {
        phase: "discover".into(),
        ..Default::default()
    }));
    let result = Arc::new(Mutex::new(None));
    let cancel = Arc::new(AtomicBool::new(false));
    let job = ScanJob {
        progress: progress.clone(),
        result: result.clone(),
        cancel: cancel.clone(),
        started: Instant::now(),
    };
    std::thread::Builder::new()
        .name("inventory-scan".into())
        .spawn(move || {
            let started = Instant::now();
            let outcome = match run(progress, cancel) {
                Ok(snapshot) => Outcome::Done(Box::new(snapshot), started.elapsed()),
                Err(message) => Outcome::Failed(message),
            };
            if let Ok(mut slot) = result.lock() {
                *slot = Some(outcome);
            }
        })
        .expect("spawn scan thread");
    job
}

fn run(
    progress: Arc<Mutex<Progress>>,
    cancel: Arc<AtomicBool>,
) -> Result<InventorySnapshot, String> {
    let context = HostContext::from_env().map_err(|e| describe(&e))?;
    let mut options = ScanOptions::new(context);
    options.include_system = true;
    options.limits.timeout_ms = TIMEOUT.as_millis() as u64;
    options.cancellation = cancel;
    // Dev aid for checking the progress UI: slows each source by N ms.
    let slow = std::env::var("SKILLS_MCP_DESKTOP_SLOW_SCAN_MS")
        .ok()
        .and_then(|v| v.parse().ok())
        .map(Duration::from_millis);
    options.progress = Some(Arc::new(move |event: ProgressEvent| {
        if let Some(delay) = slow {
            std::thread::sleep(delay);
        }
        if let Ok(mut p) = progress.lock() {
            p.phase = event.phase.clone();
            if let Some(done) = event.completed {
                p.completed = done;
            }
            if let Some((_, total)) = event.message.as_deref().and_then(|m| m.split_once('/')) {
                if let Ok(total) = total.parse() {
                    p.total = total;
                }
            } else if event.phase == "discover" {
                if let Some(n) = event
                    .message
                    .as_deref()
                    .and_then(|m| m.split_whitespace().next())
                    .and_then(|n| n.parse().ok())
                {
                    p.total = n;
                }
            }
            p.path = event.path.unwrap_or_default();
        }
    }));
    inventory_core::scan(options).map_err(|e| describe(&e))
}

/// An actionable sentence for each failure the core can report.
fn describe(error: &ScanError) -> String {
    match error {
        ScanError::NoHome => {
            "Could not find your home folder. Set HOME and start the app again.".into()
        }
        ScanError::Io { path, source } => {
            format!(
                "Could not read {}: {source}. Check its permissions.",
                path.display()
            )
        }
        ScanError::Cancelled => "The scan was cancelled.".into(),
    }
}
