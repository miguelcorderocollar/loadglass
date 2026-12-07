use crate::args::Launch;
use crate::model::{
    Facet, Filters, KindFilter, Owner, Page, Row, cycle_facet, filter_rows, owner_counts,
    rows_for_page,
};
use crate::runner::{ScanEvent, ScanHandle, ScanResult, spawn_scan};
use inventory_core::InventorySnapshot;
use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::mpsc::{self, Receiver, Sender};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppStatus {
    Empty,
    Scanning,
    Ready,
    Partial,
    Cancelled,
    Timeout,
    Error,
}

pub struct App {
    pub snapshot: Option<InventorySnapshot>,
    pub all_rows: Vec<Row>,
    pub visible_rows: Vec<Row>,
    pub selected: usize,
    pub page: Page,
    pub owner: Owner,
    pub filters: Filters,
    pub search_input: String,
    pub search: String,
    pub status: AppStatus,
    pub progress: String,
    pub message: Option<String>,
    pub tick: usize,
    pub search_mode: bool,
    pub should_quit: bool,
    pub queued_refresh: bool,
    /// Home directory, shortened to `~` in displayed paths.
    pub home: String,
    /// `--select` value waiting for the first snapshot.
    pending_select: Option<String>,
    cli: String,
    input: Option<PathBuf>,
    sender: Sender<ScanEvent>,
    receiver: Receiver<ScanEvent>,
    scan_handle: Option<ScanHandle>,
    last_complete: Option<InventorySnapshot>,
    search_before_edit: String,
}

impl App {
    #[cfg(test)]
    pub fn new(cli: String, input: Option<PathBuf>) -> Self {
        Self::with_launch(cli, input, Launch::default())
    }

    pub fn with_launch(cli: String, input: Option<PathBuf>, launch: Launch) -> Self {
        let (sender, receiver) = mpsc::channel();
        let mut app = Self {
            snapshot: None,
            all_rows: Vec::new(),
            visible_rows: Vec::new(),
            selected: 0,
            page: launch.page,
            owner: launch.owner,
            filters: Filters::default(),
            search_input: launch.search.clone(),
            search: launch.search,
            status: AppStatus::Empty,
            progress: "Starting inventory scan".into(),
            message: None,
            tick: 0,
            search_mode: false,
            should_quit: false,
            queued_refresh: false,
            home: std::env::var("HOME").unwrap_or_default(),
            pending_select: launch.select,
            cli,
            input,
            sender,
            receiver,
            scan_handle: None,
            last_complete: None,
            search_before_edit: String::new(),
        };
        app.refresh();
        app
    }

    pub fn refresh(&mut self) {
        if self.scan_handle.is_some() {
            self.queued_refresh = true;
            self.message = Some("Refresh queued; the current scan is still running".into());
            return;
        }
        self.status = AppStatus::Scanning;
        self.progress = "Starting inventory scan".into();
        self.message = None;
        self.scan_handle = Some(spawn_scan(
            self.sender.clone(),
            self.cli.clone(),
            self.input.clone(),
        ));
    }

    pub fn cancel_scan(&mut self) {
        if let Some(handle) = &self.scan_handle {
            self.queued_refresh = false;
            self.message = Some("Cancelling scan…".into());
            handle.cancel();
        }
    }

    pub fn poll_events(&mut self) {
        while let Ok(event) = self.receiver.try_recv() {
            match event {
                ScanEvent::Progress(progress) => {
                    let phase = progress.phase;
                    let status = progress.status;
                    let path = progress.path.unwrap_or_default();
                    let detail = progress.message.unwrap_or_default();
                    let mut parts = vec![format!("Step: {phase} · {status}")];
                    if !path.is_empty() {
                        parts.push(path);
                    }
                    if !detail.is_empty() {
                        parts.push(format!("({detail})"));
                    }
                    self.progress = parts.join(" — ");
                }
                ScanEvent::Finished(result) => self.apply_result(*result),
            }
        }
    }

    fn apply_result(&mut self, result: ScanResult) {
        self.scan_handle = None;
        if let Some(snapshot) = result.snapshot {
            let partial = snapshot.scan.status == "partial" || result.warning.is_some();
            if partial {
                // A partial snapshot is newer than any cached complete one:
                // show it with its diagnostics instead of hiding new evidence
                // behind an older inventory (#21).
                let diagnostics = snapshot.diagnostics.len();
                self.snapshot = Some(snapshot);
                self.status = AppStatus::Partial;
                self.message = Some(partial_notice(result.warning.as_deref(), diagnostics));
            } else {
                self.last_complete = Some(snapshot.clone());
                self.snapshot = Some(snapshot);
                self.status = AppStatus::Ready;
                self.message = None;
            }
            self.rebuild_rows();
            self.apply_pending_select();
        } else if result.error.as_deref() == Some("scan cancelled") {
            self.status = AppStatus::Cancelled;
            self.message = Some("scan cancelled; previous snapshot retained".into());
            self.rebuild_rows();
        } else if result.error.as_deref() == Some("scan timed out") {
            self.status = AppStatus::Timeout;
            self.message = Some("scan timed out; previous snapshot retained".into());
            self.rebuild_rows();
        } else {
            self.status = AppStatus::Error;
            self.message = result.error;
        }
        if self.queued_refresh {
            self.queued_refresh = false;
            self.refresh();
        }
    }

    /// Focus the `--select` record once. If the requested owner tab or search
    /// hides it, switch to the record's own owner tab and drop the search.
    fn apply_pending_select(&mut self) {
        let Some(target) = self.pending_select.take() else {
            return;
        };
        let matches = |row: &Row| {
            row.id == target
                || row.locations.iter().any(|location| location.id == target)
                || row.name.eq_ignore_ascii_case(&target)
        };
        if let Some(index) = self.visible_rows.iter().position(matches) {
            self.selected = index;
            return;
        }
        let Some(row) = self.all_rows.iter().find(|row| matches(row)).cloned() else {
            self.message = Some(format!(
                "--select: no {} record matches `{target}`",
                self.page.label()
            ));
            return;
        };
        if let Some(owner) = Owner::from_id(&row.owner) {
            if !self.owner.matches(&row) {
                self.owner = owner;
            }
        }
        self.rebuild_rows();
        if !self
            .visible_rows
            .iter()
            .any(|candidate| candidate.id == row.id)
        {
            self.search.clear();
            self.search_input.clear();
            self.filters.clear();
            self.rebuild_rows();
        }
        self.selected = self
            .visible_rows
            .iter()
            .position(|candidate| candidate.id == row.id)
            .unwrap_or(0);
    }

    pub fn cycle_owner(&mut self, delta: isize) {
        self.owner = self.owner.next(delta);
        self.selected = 0;
        self.rebuild_rows();
    }

    /// `f`: cycle the record kinds that carry owners, like the plugin.
    pub fn cycle_kind(&mut self) {
        let next = match self.page {
            Page::Skills => Page::Mcps,
            Page::Mcps => Page::Plugins,
            _ => Page::Skills,
        };
        self.set_page(next);
    }

    pub fn owner_counts(&self) -> Vec<(Owner, usize)> {
        owner_counts(&self.all_rows)
    }

    pub fn set_page(&mut self, page: Page) {
        if self.page == page {
            return;
        }
        self.page = page;
        self.selected = 0;
        self.rebuild_rows();
    }

    pub fn next_page(&mut self, delta: isize) {
        self.set_page(self.page.next(delta));
    }

    pub fn rebuild_rows(&mut self) {
        self.all_rows = self
            .snapshot
            .as_ref()
            .map(|snapshot| rows_for_page(snapshot, self.page))
            .unwrap_or_default();
        self.visible_rows = filter_rows(
            &self.all_rows,
            self.page.kind().unwrap_or(KindFilter::All),
            self.owner,
            &self.search,
            &self.filters,
        );
        self.selected = self.selected.min(self.visible_rows.len().saturating_sub(1));
    }

    pub fn cycle_facet(&mut self, facet: Facet) {
        // Offer values from the current page, so cycling Client on Skills
        // cannot select a client that only exists on another page and leave
        // the user with an unexplained empty result set.
        cycle_facet(&self.all_rows, &mut self.filters, facet);
        self.selected = 0;
        self.rebuild_rows();
    }

    pub fn clear_filters(&mut self) {
        self.filters.clear();
        self.selected = 0;
        self.rebuild_rows();
    }

    pub fn move_selection(&mut self, delta: i32) {
        if self.visible_rows.is_empty() {
            return;
        }
        let last = self.visible_rows.len() - 1;
        self.selected = self
            .selected
            .saturating_add_signed(delta as isize)
            .min(last);
    }

    pub fn move_to_start(&mut self) {
        self.selected = 0;
    }

    pub fn move_to_end(&mut self) {
        self.selected = self.visible_rows.len().saturating_sub(1);
    }

    pub fn begin_search(&mut self) {
        self.search_mode = true;
        self.search_before_edit.clone_from(&self.search);
        self.search_input.clone_from(&self.search);
    }

    pub fn push_search_char(&mut self, value: char) {
        self.search_input.push(value);
        self.apply_search_input();
    }

    pub fn pop_search_char(&mut self) {
        self.search_input.pop();
        self.apply_search_input();
    }

    pub fn commit_search(&mut self) {
        self.search_mode = false;
        self.apply_search_input();
    }

    pub fn cancel_search(&mut self) {
        self.search_mode = false;
        self.search_input.clone_from(&self.search_before_edit);
        self.search.clone_from(&self.search_before_edit);
        self.selected = 0;
        self.rebuild_rows();
    }

    pub fn clear_search(&mut self) {
        self.search_mode = false;
        self.search_input.clear();
        self.search.clear();
        self.selected = 0;
        self.rebuild_rows();
    }

    pub fn copy_selected_path(&mut self) {
        let Some(path) = self
            .selected_row()
            .map(|row| row.path.clone())
            .filter(|path| !path.is_empty())
        else {
            self.message = Some("selected record has no source path".into());
            return;
        };

        for (program, args) in clipboard_commands() {
            let Ok(mut child) = Command::new(program)
                .args(args)
                .stdin(Stdio::piped())
                .spawn()
            else {
                continue;
            };
            let wrote = child
                .stdin
                .take()
                .map_or(Ok(()), |mut stdin| stdin.write_all(path.as_bytes()));
            let exited = child.wait().is_ok_and(|status| status.success());
            if wrote.is_ok() && exited {
                self.message = Some("source path copied to clipboard".into());
                return;
            }
        }
        self.message = Some("no supported clipboard helper was found".into());
    }

    pub fn open_selected_path(&mut self) {
        let Some(path) = self
            .selected_row()
            .map(|row| row.path.clone())
            .filter(|path| !path.is_empty())
        else {
            self.message = Some("selected record has no source path".into());
            return;
        };

        #[cfg(target_os = "macos")]
        let program = "open";
        #[cfg(not(target_os = "macos"))]
        let program = "xdg-open";
        match Command::new(program).arg(path).spawn() {
            Ok(_) => self.message = Some("opened source path".into()),
            Err(error) => self.message = Some(format!("could not open source path: {error}")),
        }
    }

    fn apply_search_input(&mut self) {
        self.search = self.search_input.clone();
        self.selected = 0;
        self.visible_rows = filter_rows(
            &self.all_rows,
            self.page.kind().unwrap_or(KindFilter::All),
            self.owner,
            &self.search,
            &self.filters,
        );
    }

    pub fn selected_row(&self) -> Option<&Row> {
        self.visible_rows.get(self.selected)
    }

    pub fn page_count(&self, page: Page) -> usize {
        self.snapshot
            .as_ref()
            .map_or(0, |snapshot| rows_for_page(snapshot, page).len())
    }

    pub fn spinner(&self) -> &'static str {
        ["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"][self.tick % 10]
    }

    pub fn tick(&mut self) {
        self.tick = self.tick.wrapping_add(1);
        self.poll_events();
    }

    pub fn quit(&mut self) {
        if let Some(handle) = &self.scan_handle {
            handle.cancel();
        }
        self.should_quit = true;
    }
}

fn partial_notice(warning: Option<&str>, diagnostics: usize) -> String {
    let lead = warning.unwrap_or("partial scan");
    let noun = if diagnostics == 1 {
        "diagnostic"
    } else {
        "diagnostics"
    };
    format!("{lead}; showing it with {diagnostics} {noun} (press 0 to review)")
}

fn clipboard_commands() -> Vec<(&'static str, Vec<&'static str>)> {
    #[cfg(target_os = "macos")]
    {
        vec![
            ("pbcopy", Vec::new()),
            ("wl-copy", vec!["--trim-newline"]),
            ("xclip", vec!["-selection", "clipboard"]),
            ("xsel", vec!["--clipboard", "--input"]),
        ]
    }
    #[cfg(not(target_os = "macos"))]
    {
        vec![
            ("wl-copy", vec!["--trim-newline"]),
            ("xclip", vec!["-selection", "clipboard"]),
            ("xsel", vec!["--clipboard", "--input"]),
            ("pbcopy", Vec::new()),
        ]
    }
}

impl Drop for App {
    fn drop(&mut self) {
        if let Some(handle) = &self.scan_handle {
            handle.cancel();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runner::ScanResult;

    fn snapshot() -> InventorySnapshot {
        serde_json::from_str(
            r#"{
              "schemaVersion": 3,
              "producer": {"name":"skills-mcp","version":"0.1.0","os":"linux","arch":"x86_64"},
              "scan": {"status":"complete","startedAt":"2026-01-01T00:00:00Z","completedAt":"2026-01-01T00:00:01Z","cwd":"/tmp","workspaces":[],"limits":{"maxFileBytes":2000000,"maxEntriesPerSource":20000,"maxDepth":16,"timeoutMs":30000},"scannedSources":0},
              "sources": [], "skills": [], "mcps": [], "plugins": [], "marketplaces": [], "diagnostics": []
            }"#,
        )
        .expect("test snapshot should decode")
    }

    #[test]
    fn cancelled_scan_keeps_last_complete_snapshot_and_marks_state() {
        let mut app = App::new("definitely-not-installed-skills-cli".into(), None);
        let saved = snapshot();
        app.last_complete = Some(saved.clone());
        app.snapshot = Some(saved);
        app.rebuild_rows();

        app.apply_result(ScanResult {
            snapshot: None,
            warning: None,
            error: Some("scan cancelled".into()),
        });

        assert_eq!(app.status, AppStatus::Cancelled);
        assert!(app.snapshot.is_some());
        assert!(
            app.message
                .as_deref()
                .is_some_and(|message| message.contains("previous snapshot"))
        );
    }

    #[test]
    fn timeout_keeps_last_complete_snapshot_and_marks_state() {
        let mut app = App::new("definitely-not-installed-skills-cli".into(), None);
        let saved = snapshot();
        app.last_complete = Some(saved.clone());
        app.snapshot = Some(saved);
        app.rebuild_rows();

        app.apply_result(ScanResult {
            snapshot: None,
            warning: None,
            error: Some("scan timed out".into()),
        });

        assert_eq!(app.status, AppStatus::Timeout);
        assert!(app.snapshot.is_some());
    }

    #[test]
    fn path_actions_explain_when_selection_has_no_path() {
        let mut app = App::new("definitely-not-installed-skills-cli".into(), None);
        app.visible_rows = vec![Row {
            kind: "client".into(),
            category: "coverage".into(),
            id: "client:codex".into(),
            name: "codex".into(),
            client: "codex".into(),
            scope: "mixed".into(),
            status: "1 record".into(),
            origin: "coverage".into(),
            workspace: String::new(),
            transport: String::new(),
            installed: None,
            marketplace: String::new(),
            path: String::new(),
            summary: "1 skill".into(),
            ..Row::default()
        }];

        app.copy_selected_path();
        assert_eq!(
            app.message.as_deref(),
            Some("selected record has no source path")
        );
        app.open_selected_path();
        assert_eq!(
            app.message.as_deref(),
            Some("selected record has no source path")
        );
    }

    #[test]
    fn newer_partial_snapshot_is_shown_instead_of_older_complete_one() {
        let mut app = App::new("definitely-not-installed-skills-cli".into(), None);
        let complete = snapshot();
        app.last_complete = Some(complete.clone());
        app.snapshot = Some(complete);

        app.apply_result(ScanResult {
            snapshot: Some(crate::fixture::snapshot("partial")),
            warning: Some("partial scan: some sources could not be read".into()),
            error: None,
        });

        assert_eq!(app.status, AppStatus::Partial);
        let shown = app.snapshot.as_ref().expect("partial snapshot shown");
        assert_eq!(shown.scan.status, "partial");
        assert_eq!(shown.skills.len(), 4);
        assert!(!app.visible_rows.is_empty(), "partial records are listed");
        let message = app.message.as_deref().unwrap_or_default();
        assert!(message.contains("1 diagnostic"), "{message}");
        // The cached complete snapshot is still the older one.
        assert_eq!(
            app.last_complete.as_ref().map(|s| s.scan.status.as_str()),
            Some("complete")
        );
    }

    fn launched(launch: Launch) -> App {
        let mut app = App::with_launch("definitely-not-installed-skills-cli".into(), None, launch);
        app.apply_result(ScanResult {
            snapshot: Some(crate::fixture::snapshot("complete")),
            warning: None,
            error: None,
        });
        app
    }

    #[test]
    fn select_switches_to_the_records_owner_tab() {
        let app = launched(Launch {
            select: Some("imagegen".into()),
            ..Launch::default()
        });
        assert_eq!(app.owner, Owner::Harness);
        assert_eq!(
            app.selected_row().map(|r| r.name.as_str()),
            Some("imagegen")
        );
    }

    #[test]
    fn select_accepts_any_location_id_and_drops_a_hiding_search() {
        let app = launched(Launch {
            search: "nothing-matches".into(),
            select: Some("skill:a2".into()),
            ..Launch::default()
        });
        assert!(app.search.is_empty());
        assert_eq!(app.selected_row().map(|r| r.name.as_str()), Some("deploy"));
    }

    #[test]
    fn kind_owner_and_search_launch_args_shape_the_view() {
        let app = launched(Launch {
            page: Page::Mcps,
            owner: Owner::Plugin,
            search: "git".into(),
            select: None,
        });
        assert_eq!(app.visible_rows.len(), 1);
        let missing = launched(Launch {
            select: Some("nope".into()),
            ..Launch::default()
        });
        assert!(
            missing
                .message
                .as_deref()
                .unwrap_or_default()
                .contains("nope")
        );
    }
}
