//! Runs `inventory_core::scan` on a background thread, the same way
//! `skills-mcp scan --include-system` does, and reports progress through a
//! shared, lock-protected state that the UI polls while it animates.

use crate::automations::{self, Automation};
use crate::i18n::{t, tf};
use inventory_core::{HostContext, InventorySnapshot, ProgressEvent, ScanError, ScanOptions};
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex, OnceLock};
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
    Done(Box<InventorySnapshot>, Vec<Automation>, Duration),
    Failed(String),
}

/// `--home` and `--workspace`, the same overrides `loadglass scan` takes, so
/// the app can show the demo machine the CLI and TUI show (#77).
#[derive(Clone, Debug, Default)]
pub struct Target {
    pub home: Option<PathBuf>,
    pub workspaces: Vec<PathBuf>,
}

static TARGET: OnceLock<Target> = OnceLock::new();

pub fn set_target(target: Target) {
    // Like `loadglass --home`: a sandbox home keeps its own hidden-agents
    // preference instead of the real one.
    if let Some(home) = target.home.as_deref() {
        inventory_core::scope_preferences_to_home(home);
    }
    let _ = TARGET.set(target);
}

/// The options the app scans with: the core's shared builder, the same one
/// `loadglass scan --include-system` uses.
pub fn options(target: &Target) -> Result<ScanOptions, ScanError> {
    let context = HostContext::from_env_with_home(target.home.as_deref())?;
    Ok(ScanOptions::standard(
        context,
        &target.workspaces,
        true,
        TIMEOUT.as_millis() as u64,
    ))
}

pub struct ScanJob {
    pub progress: Arc<Mutex<Progress>>,
    pub result: Arc<Mutex<Option<Outcome>>>,
    pub cancel: Arc<AtomicBool>,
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
    };
    std::thread::Builder::new()
        .name("inventory-scan".into())
        .spawn(move || {
            let started = Instant::now();
            let outcome = match run(progress, cancel) {
                Ok(snapshot) => {
                    let jobs = automations();
                    Outcome::Done(Box::new(snapshot), jobs, started.elapsed())
                }
                Err(message) => Outcome::Failed(message),
            };
            if let Ok(mut slot) = result.lock() {
                *slot = Some(outcome);
            }
        })
        .expect("spawn scan thread");
    job
}

/// The scheduled jobs of the scanned home. A `--home` sandbox gets no notes:
/// those describe the real one.
fn automations() -> Vec<Automation> {
    let sandbox = TARGET.get().and_then(|target| target.home.clone());
    let notes = sandbox.is_none().then(automations::notes_path).flatten();
    sandbox
        .or_else(|| std::env::var_os("HOME").map(PathBuf::from))
        .map(|home| automations::load(&home, notes.as_deref()))
        .unwrap_or_default()
}

fn run(
    progress: Arc<Mutex<Progress>>,
    cancel: Arc<AtomicBool>,
) -> Result<InventorySnapshot, String> {
    let target = TARGET.get().cloned().unwrap_or_default();
    let mut options = options(&target).map_err(|e| describe(&e))?;
    options.cancellation = cancel;
    // Dev aid for checking the progress UI: slows each source by N ms.
    let slow = crate::env_compat(
        "LOADGLASS_DESKTOP_SLOW_SCAN_MS",
        "SKILLS_MCP_DESKTOP_SLOW_SCAN_MS",
    )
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
    let mut snapshot = inventory_core::scan(options).map_err(|e| describe(&e))?;
    // Agents hidden in Settings (or with `loadglass agents hide`) disappear
    // here exactly as they do in the CLI (ADR-021).
    if !crate::show_hidden() {
        inventory_core::apply_hidden_preference(&mut snapshot, &[]);
    }
    Ok(snapshot)
}

/// An actionable sentence for each failure the core can report.
fn describe(error: &ScanError) -> String {
    match error {
        ScanError::NoHome => t("desktop.scan.noHome"),
        ScanError::Io { path, source } => tf(
            "desktop.scan.unreadable",
            &[&path.display().to_string(), &source.to_string()],
        ),
        ScanError::Cancelled => t("desktop.scan.cancelled"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uses_the_shared_builder_with_the_cli_defaults() {
        let target = Target {
            home: Some("/h".into()),
            workspaces: vec!["/w".into()],
        };
        let ours = options(&target).unwrap();
        let context = HostContext::from_env_with_home(Some(std::path::Path::new("/h"))).unwrap();
        let shared = ScanOptions::standard(context, &[PathBuf::from("/w")], true, 30_000);
        assert_eq!(ours.context.home, shared.context.home);
        assert_eq!(ours.workspaces, shared.workspaces);
        assert!(ours.include_system && ours.include_global);
        assert_eq!(ours.limits.timeout_ms, 30_000);
    }
}
