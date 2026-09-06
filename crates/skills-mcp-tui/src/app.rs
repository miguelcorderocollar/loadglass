use crate::model::{
    Facet, Filters, KindFilter, Page, Row, cycle_facet, filter_rows, rows_for_page,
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
    cli: String,
    input: Option<PathBuf>,
    sender: Sender<ScanEvent>,
    receiver: Receiver<ScanEvent>,
    scan_handle: Option<ScanHandle>,
    last_complete: Option<InventorySnapshot>,
    search_before_edit: String,
}

impl App {
    pub fn new(cli: String, input: Option<PathBuf>) -> Self {
        let (sender, receiver) = mpsc::channel();
        let mut app = Self {
            snapshot: None,
            all_rows: Vec::new(),
            visible_rows: Vec::new(),
            selected: 0,
            page: Page::default(),
            filters: Filters::default(),
            search_input: String::new(),
            search: String::new(),
            status: AppStatus::Empty,
            progress: "Starting inventory scan".into(),
            message: None,
            tick: 0,
            search_mode: false,
            should_quit: false,
            queued_refresh: false,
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
                    let mut parts = vec![format!("{phase}: {status}")];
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
                if let Some(last_complete) = self.last_complete.clone() {
                    self.snapshot = Some(last_complete);
                } else {
                    self.snapshot = Some(snapshot);
                }
                self.status = AppStatus::Partial;
                self.message = result.warning;
            } else {
                self.last_complete = Some(snapshot.clone());
                self.snapshot = Some(snapshot);
                self.status = AppStatus::Ready;
                self.message = None;
            }
            self.rebuild_rows();
        } else if result.error.as_deref() == Some("scan cancelled") {
            self.status = AppStatus::Cancelled;
            self.message = Some("scan cancelled; last complete snapshot retained".into());
            self.rebuild_rows();
        } else if result.error.as_deref() == Some("scan timed out") {
            self.status = AppStatus::Timeout;
            self.message = Some("scan timed out; last complete snapshot retained".into());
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
                .is_some_and(|message| message.contains("last complete snapshot"))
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
}
