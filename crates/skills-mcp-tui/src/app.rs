use crate::args::Launch;
use crate::effective::{self, Effective};
use crate::forms::{Form, FormKind, Picker, PickerAction};
use crate::manage::{self, ManageAction, ManageRequest};
use crate::menu::{self, ActionsMenu, MenuAction};
use crate::model::{
    Facet, Filters, KindFilter, Owner, Page, PathContext, Row, client_label, cycle_facet,
    filter_rows, kind_counts, owner_counts, rows_for, rows_for_page, search_elsewhere,
};
use crate::runner::{ScanEvent, ScanHandle, ScanResult, spawn_scan};
use crate::theme::Palette;
use inventory_core::{InventorySnapshot, ProgressEvent};
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::mpsc::{self, Receiver, Sender};

/// The cursor in a plugin's contents list (its skills, then its MCP
/// servers). `entry_open` shows that entry's details in the inspector's
/// place; Esc steps back to the list, then to the plugins.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Contents {
    pub cursor: usize,
    pub entry_open: bool,
}

/// `K` while it runs.
pub struct UpdateCheck {
    pub step: String,
    pub detail: String,
    handle: crate::updates::CheckHandle,
    receiver: Receiver<crate::updates::CheckEvent>,
}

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
    /// Every record in the snapshot (all kinds), for counts and hints.
    pub records: Vec<Row>,
    pub all_rows: Vec<Row>,
    pub visible_rows: Vec<Row>,
    /// Plugins page: focus in the selected plugin's contents list.
    pub contents: Option<Contents>,
    /// `Space` on a skill: its files, in place of the inspector.
    pub reader: Option<crate::skill_reader::Reader>,
    /// The failed-rescan overlay was dismissed (Esc); reset by a rescan.
    pub toast_dismissed: bool,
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
    /// Home directory, shortened to `~` in displayed paths when the
    /// snapshot does not record the home it scanned.
    pub home: String,
    /// Home and workspaces used for displayed paths.
    pub paths: PathContext,
    /// `?` keymap overlay.
    pub help_open: bool,
    /// `g` menu of secondary views.
    pub views_open: bool,
    /// Narrow terminals: the inspector replaces the list (Enter toggles).
    pub detail_open: bool,
    /// Lines scrolled in the full-screen inspector.
    pub detail_scroll: u16,
    /// What the client facet's client loads, by record id.
    pub effective: BTreeMap<String, Effective>,
    /// Local offset from UTC in minutes, for "Scanned HH:MM".
    pub utc_offset: Option<i32>,
    /// Colours: Omarchy theme, ANSI, or none (`NO_COLOR`).
    pub palette: Palette,
    /// First visible list line; kept between frames so scrolling is smooth.
    pub list_offset: Cell<usize>,
    /// Manage request, run by the event loop on the normal screen.
    pub pending_manage: Option<ManageRequest>,
    /// `L` / `U` client picker.
    pub picker: Option<Picker>,
    /// `.` actions menu of the selected record.
    pub menu: Option<ActionsMenu>,
    /// `a` / `M` input form.
    pub form: Option<Form>,
    /// Outcome of the last manage action, kept through the rescan it starts.
    pub manage_outcome: Option<String>,
    /// The last update check (`K`), from the CLI's cache at start.
    pub updates: Option<crate::updates::SkillUpdates>,
    /// A newer Loadglass, from the CLI's cached opt-in check (`version.rs`).
    pub new_version: Option<String>,
    /// A running update check: its current step and the tool's last line.
    pub update_check: Option<UpdateCheck>,
    /// Client logos as terminal images; `None` draws letter badges.
    pub logos: Option<crate::logos::Logos>,
    /// Clickable regions of the last frame, for the mouse.
    pub hits: RefCell<Vec<(ratatui::layout::Rect, crate::ui::Hit)>>,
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
            records: Vec::new(),
            paths: PathContext::default(),
            help_open: false,
            views_open: false,
            detail_open: false,
            detail_scroll: 0,
            effective: BTreeMap::new(),
            utc_offset: None,
            palette: Palette::ansi(),
            list_offset: Cell::new(0),
            pending_manage: None,
            picker: None,
            menu: None,
            form: None,
            manage_outcome: None,
            // The cached result only; never a check at start. Tests stay
            // independent of the machine's cache.
            updates: if cfg!(test) {
                None
            } else {
                crate::updates::load()
            },
            update_check: None,
            new_version: if cfg!(test) {
                None
            } else {
                crate::version::notice()
            },
            logos: None,
            hits: RefCell::new(Vec::new()),
            all_rows: Vec::new(),
            visible_rows: Vec::new(),
            contents: None,
            reader: None,
            toast_dismissed: false,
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
        self.toast_dismissed = false;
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
        self.poll_update_check();
        if let Some(reader) = self.reader.as_mut() {
            reader.poll();
        }
        while let Ok(event) = self.receiver.try_recv() {
            match event {
                ScanEvent::Progress(progress) => {
                    let paths = if self.paths.home.is_empty() {
                        PathContext::new(&self.home, &[])
                    } else {
                        self.paths.clone()
                    };
                    self.progress = progress_text(&progress, &paths);
                }
                ScanEvent::Finished(result) => self.apply_result(*result),
            }
        }
    }

    fn apply_result(&mut self, result: ScanResult) {
        self.scan_handle = None;
        let outcome = self.manage_outcome.take();
        if let Some(snapshot) = result.snapshot {
            let partial = snapshot.scan.status == "partial" || result.warning.is_some();
            if partial {
                // A partial snapshot is newer than any cached complete one:
                // show it with its diagnostics instead of hiding new evidence
                // behind an older inventory (#21).
                let diagnostics = snapshot.diagnostics.len();
                self.snapshot = Some(snapshot);
                self.status = AppStatus::Partial;
                let notice = partial_notice(result.warning.as_deref(), diagnostics);
                self.message = Some(match outcome {
                    Some(outcome) => format!("{outcome} · {notice}"),
                    None => notice,
                });
            } else {
                self.last_complete = Some(snapshot.clone());
                self.snapshot = Some(snapshot);
                self.status = AppStatus::Ready;
                self.message = outcome;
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

    /// The plugin a skill or MCP server came with (`control.pluginId`), never
    /// matched by name (ADR-019).
    pub fn plugin_of(&self, row: &Row) -> Option<&Row> {
        let id = row.plugin_id();
        if id.is_empty() || row.kind == "plugin" {
            return None;
        }
        self.records
            .iter()
            .find(|candidate| candidate.kind == "plugin" && candidate.id == id)
    }

    /// Skills and MCP servers a plugin contains, skills first, then by name.
    pub fn plugin_children(&self, row: &Row) -> Vec<&Row> {
        if row.kind != "plugin" || row.id.is_empty() {
            return Vec::new();
        }
        let mut children = self
            .records
            .iter()
            .filter(|candidate| {
                matches!(candidate.kind.as_str(), "skill" | "mcp")
                    && candidate.plugin_id() == row.id
            })
            .collect::<Vec<_>>();
        children.sort_by(|a, b| {
            (a.kind != "skill")
                .cmp(&(b.kind != "skill"))
                .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
        });
        children
    }

    /// `p`: jump from the selected skill or MCP server to its plugin.
    pub fn jump_to_plugin(&mut self) {
        let Some(plugin) = self
            .selected_row()
            .and_then(|row| self.plugin_of(row))
            .cloned()
        else {
            self.message = Some("The selected item did not come with a plugin".into());
            return;
        };
        self.reveal(&plugin);
    }

    /// Selects a record: its kind tab, its own owner group, and no search or
    /// facets that would hide it.
    pub fn reveal(&mut self, target: &Row) {
        let page = match target.kind.as_str() {
            "skill" => Page::Skills,
            "mcp" => Page::Mcps,
            "plugin" => Page::Plugins,
            _ => return,
        };
        self.detail_scroll = 0;
        self.set_page(page);
        if !self.owner.matches(target) {
            if let Some(owner) = Owner::from_id(&target.owner) {
                self.owner = owner;
            }
        }
        self.rebuild_rows();
        let find = |rows: &[Row]| rows.iter().position(|row| row.id == target.id);
        if find(&self.visible_rows).is_none() {
            self.search.clear();
            self.search_input.clear();
            self.filters.clear();
            self.rebuild_rows();
        }
        self.selected = find(&self.visible_rows).unwrap_or(0);
    }

    /// Cycles owner tabs, skipping empty ones except Yours and All (the
    /// plugin hides those tabs too).
    pub fn cycle_owner(&mut self, delta: isize) {
        let counts = self.owner_counts();
        let mut owner = self.owner;
        for _ in 0..Owner::ALL.len() {
            owner = owner.next(delta);
            let count = counts
                .iter()
                .find(|(candidate, _)| *candidate == owner)
                .map_or(0, |(_, count)| *count);
            if count > 0 || matches!(owner, Owner::Mine | Owner::All) {
                break;
            }
        }
        self.owner = owner;
        self.selected = 0;
        self.detail_open = false;
        self.contents = None;
        self.rebuild_rows();
    }

    /// Clicking an owner tab.
    pub fn set_owner(&mut self, owner: Owner) {
        if self.owner == owner {
            return;
        }
        self.owner = owner;
        self.selected = 0;
        self.detail_open = false;
        self.contents = None;
        self.rebuild_rows();
    }

    /// Clicking a client chip: choose that client, or clear the client
    /// facet when it is already chosen (or for "All clients").
    pub fn set_client_filter(&mut self, client: Option<String>) {
        let same = match (&self.filters.client, &client) {
            (Some(current), Some(next)) => current.eq_ignore_ascii_case(next),
            _ => false,
        };
        self.filters.client = if same { None } else { client };
        self.selected = 0;
        self.rebuild_rows();
    }

    /// Clicking a row selects it.
    pub fn select_row(&mut self, index: usize) {
        if index < self.visible_rows.len() && index != self.selected {
            self.selected = index;
            self.contents = None;
        }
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
        owner_counts(&self.all_rows, &self.search, &self.filters)
    }

    pub fn kind_counts(&self) -> Vec<(Page, usize)> {
        kind_counts(&self.records, self.owner, &self.search, &self.filters)
    }

    /// Whether a search or facet narrows the list, so tabs show
    /// `matches/total`.
    pub fn is_filtering(&self) -> bool {
        !self.search.trim().is_empty() || self.filters.active_count() > 0
    }

    /// Owner tab counts without search or facets.
    pub fn owner_totals(&self) -> Vec<(Owner, usize)> {
        owner_counts(&self.all_rows, "", &Filters::default())
    }

    /// Kind tab counts without search or facets.
    pub fn kind_totals(&self) -> Vec<(Page, usize)> {
        kind_counts(&self.records, self.owner, "", &Filters::default())
    }

    /// The active facets in words, for empty states: "for Claude Code ·
    /// scope global". Empty without facets.
    pub fn filter_phrase(&self) -> String {
        let filters = &self.filters;
        let mut parts = Vec::new();
        if let Some(client) = filters.client.as_deref() {
            parts.push(format!("for {}", client_label(client)));
        }
        for (label, value) in [
            ("scope", &filters.scope),
            ("origin", &filters.origin),
            ("status", &filters.status),
            ("transport", &filters.transport),
        ] {
            if let Some(value) = value {
                parts.push(format!("{label} {value}"));
            }
        }
        parts.join(" · ")
    }

    /// Where an empty search does match, in the plugin's wording.
    pub fn search_elsewhere(&self) -> String {
        search_elsewhere(
            &self.records,
            self.page.kind_id(),
            self.owner,
            &self.search,
            &self.filters,
        )
    }

    /// What the client facet's client does with `row`; `None` without a
    /// client facet or when that client does not read the record.
    pub fn effective_of(&self, row: &Row) -> Option<&Effective> {
        self.filters.client.as_ref()?;
        effective::for_ids(
            &self.effective,
            std::iter::once(row.id.as_str())
                .chain(row.locations.iter().map(|location| location.id.as_str())),
        )
    }

    /// `.`: every action the selected record offers, with its key.
    pub fn open_menu(&mut self) {
        let Some(row) = self.selected_row() else {
            self.message = Some("Select a record to see its actions".into());
            return;
        };
        let items = menu::items(row, &self.snapshot_keys(row), self.plugin_of(row));
        if items.is_empty() {
            self.message = Some(format!("{} has no actions here", row.name));
            return;
        }
        self.menu = Some(ActionsMenu {
            title: row.name.clone(),
            items,
            selected: 0,
            info: None,
        });
        self.help_open = false;
        self.views_open = false;
    }

    /// Enter or an item's key in the menu: the direct key to run, after the
    /// menu closes; a "How to…" item shows its text in the menu instead.
    pub fn choose_menu(&mut self, key: Option<char>) -> Option<char> {
        let menu = self.menu.as_mut()?;
        let item = match key {
            Some(key) => menu.by_key(key)?,
            None => menu.current()?,
        };
        match item.action.clone() {
            MenuAction::Key(key) => {
                self.menu = None;
                Some(key)
            }
            MenuAction::HowTo { text, file } => {
                menu.info = Some(crate::menu::HowTo {
                    text: self.paths.text(&text),
                    file: file.map(|file| self.paths.display(&file)),
                });
                None
            }
        }
    }

    pub fn toggle_help(&mut self) {
        self.help_open = !self.help_open;
        self.views_open = false;
    }

    pub fn toggle_views(&mut self) {
        self.views_open = !self.views_open;
        self.help_open = false;
    }

    pub fn toggle_detail(&mut self) {
        self.detail_open = !self.detail_open && self.selected_row().is_some();
        self.detail_scroll = 0;
    }

    /// ↑↓ in the full-screen inspector scroll it instead of the list.
    pub fn scroll_detail(&mut self, delta: i32) {
        self.detail_scroll = self.detail_scroll.saturating_add_signed(delta as i16);
    }

    /// Esc outside search: close what is open, then cancel a scan, then
    /// clear the search.
    pub fn escape(&mut self) {
        if self.help_open || self.views_open {
            self.help_open = false;
            self.views_open = false;
        } else if let Some(contents) = self.contents.as_mut().filter(|c| c.entry_open) {
            contents.entry_open = false;
            self.detail_scroll = 0;
        } else if self.contents.is_some() {
            self.contents = None;
        } else if self.detail_open {
            self.detail_open = false;
        } else if self.scan_handle.is_some() {
            self.cancel_scan();
        } else if let Some(check) = &self.update_check {
            check.handle.cancel();
            self.message = Some("Stopping the update check…".into());
        } else if self.status == AppStatus::Error
            && self.snapshot.is_some()
            && !self.toast_dismissed
        {
            self.toast_dismissed = true;
        } else if !self.search.is_empty() {
            self.clear_search();
        }
    }

    /// The selected plugin has skills or MCP servers to list.
    pub fn selected_has_contents(&self) -> bool {
        self.page == Page::Plugins
            && self
                .selected_row()
                .is_some_and(|row| !self.plugin_children(row).is_empty())
    }

    /// → or Enter on a plugin: move into its contents list.
    pub fn enter_contents(&mut self) {
        if self.selected_has_contents() {
            self.contents = Some(Contents::default());
        }
    }

    /// The selected plugin's skills and MCP servers, in list order.
    pub fn contents_entries(&self) -> Vec<&Row> {
        self.selected_row()
            .map(|row| self.plugin_children(row))
            .unwrap_or_default()
    }

    /// ↑↓ in the contents list.
    pub fn move_contents(&mut self, delta: i32) {
        let last = self.contents_entries().len().saturating_sub(1);
        if let Some(contents) = self.contents.as_mut().filter(|c| !c.entry_open) {
            contents.cursor = contents
                .cursor
                .saturating_add_signed(delta as isize)
                .min(last);
        }
    }

    /// Enter in the contents list: that entry's details replace the
    /// plugin's (a click passes the entry's index).
    pub fn open_contents_entry(&mut self, index: Option<usize>) {
        let count = self.contents_entries().len();
        let contents = self.contents.get_or_insert_with(Contents::default);
        if let Some(index) = index.filter(|index| *index < count) {
            contents.cursor = index;
        }
        if contents.cursor < count {
            contents.entry_open = true;
            self.detail_scroll = 0;
        }
    }

    /// The contents entry under the cursor, while the contents list has focus.
    pub fn contents_entry(&self) -> Option<&Row> {
        let contents = self.contents?;
        self.contents_entries().get(contents.cursor).copied()
    }

    /// Manage actions wait for a running scan: the CLI rescans afterwards
    /// and plans against the current snapshot.
    fn manage_blocked(&mut self) -> bool {
        if self.scan_handle.is_some() {
            self.message = Some("Wait for the scan to finish, or press Esc to cancel it".into());
            return true;
        }
        false
    }

    /// `u` / `D`: update or remove a skill the skills CLI installed; `D` on
    /// an MCP server you added removes it through add-mcp.
    pub fn request_manage(&mut self, action: ManageAction) {
        let Some(row) = self.selected_row().cloned() else {
            return;
        };
        if self.manage_blocked() {
            return;
        }
        if row.kind == "plugin" && action == ManageAction::Remove {
            match manage::plugin_request(&row, "remove") {
                Ok(request) => self.pending_manage = Some(request),
                Err(reason) => self.message = Some(reason),
            }
            return;
        }
        if row.kind == "mcp" && action == ManageAction::Remove {
            let cwd = std::env::current_dir()
                .map(|dir| dir.display().to_string())
                .unwrap_or_default();
            match manage::mcp_remove_request(&row, &cwd) {
                Ok(request) => self.pending_manage = Some(request),
                Err(reason) => self.message = Some(reason),
            }
            return;
        }
        if row.kind == "skill" && action == ManageAction::Remove {
            if let Some(snapshot) = self.snapshot.as_ref() {
                let places = manage::remove_places(&row, snapshot);
                // A copy the CLI would refuse says why, in the picker or alone.
                let refusals: Vec<String> = manage::copy_removals(&row, snapshot)
                    .into_iter()
                    .filter_map(|(_, request)| request.err())
                    .collect();
                let removals = places
                    .iter()
                    .filter(|(choice, _)| !choice.starts_with("off:"))
                    .count();
                if removals > 1 || (removals == 1 && places.len() > 1) {
                    // Start on the reversible choice when there is one.
                    let selected = places
                        .iter()
                        .position(|(choice, _)| choice.starts_with("off:"))
                        .unwrap_or(0);
                    let (options, labels) = places.into_iter().unzip();
                    self.picker = Some(Picker {
                        action: PickerAction::Remove,
                        title: format!("Remove {} from…", row.name),
                        hint: refusals.first().cloned().unwrap_or_else(|| {
                            "Unlinking leaves the folder; the skills CLI removes it for every agent reading it".into()
                        }),
                        options,
                        labels,
                        selected,
                        row_id: row.id.clone(),
                    });
                    return;
                }
                if let [(choice, _)] = places.as_slice() {
                    if let Some(request) = manage::remove_place_request(&row, snapshot, choice) {
                        self.pending_manage = Some(request);
                        return;
                    }
                }
                if let Some(reason) = refusals.into_iter().next() {
                    self.message = Some(reason);
                    return;
                }
            }
        }
        match manage::request(&row, action) {
            Some(request) => self.pending_manage = Some(request),
            None => {
                self.message = Some(format!(
                    "Only skills the skills CLI installed can be {}d here",
                    action.verb()
                ))
            }
        }
    }

    /// `T` on a plugin: disable it while it is on, enable it while it is off.
    pub fn selected_is_plugin(&self) -> bool {
        self.selected_row().is_some_and(|row| row.kind == "plugin")
    }

    pub fn request_plugin_toggle(&mut self) {
        let Some(row) = self.selected_row().cloned() else {
            return;
        };
        if row.kind != "plugin" || self.manage_blocked() {
            return;
        }
        match manage::plugin_toggle_request(&row) {
            Ok(request) => self.pending_manage = Some(request),
            Err(reason) => self.message = Some(reason),
        }
    }

    /// Inspector keys that need the snapshot: `L` link, `U` unlink.
    pub fn snapshot_keys(&self, row: &Row) -> Vec<(&'static str, &'static str)> {
        let Some(snapshot) = self.snapshot.as_ref() else {
            return Vec::new();
        };
        let mut keys = Vec::new();
        if !manage::link_targets(row, snapshot).is_empty() {
            keys.push(("L", "link to client"));
        }
        if !manage::unlink_sources(row, snapshot).is_empty() {
            keys.push(("U", "unlink"));
        }
        if self.can_keep_copy(row) {
            keys.push(("S", "keep this copy"));
        }
        if !manage::toggle_targets(row, snapshot).is_empty() {
            keys.push(("T", "on/off per agent"));
        }
        keys
    }

    /// Per-reader switch state of a record, for the inspector's `Read by`.
    pub fn reader_states(&self, row: &Row) -> BTreeMap<String, manage::ReaderState> {
        self.snapshot
            .as_ref()
            .map(|snapshot| manage::reader_states(row, snapshot))
            .unwrap_or_default()
    }

    /// `T`: turn the selected skill or MCP server off (or back on) for one
    /// agent, in that agent's own configuration; asks which agent when
    /// several can be switched.
    pub fn open_toggle(&mut self) {
        let Some(row) = self.selected_row().cloned() else {
            return;
        };
        if self.manage_blocked() {
            return;
        }
        let Some(snapshot) = self.snapshot.as_ref() else {
            return;
        };
        let targets = manage::toggle_targets(&row, snapshot);
        match targets.as_slice() {
            [] => {
                let plugin = row
                    .control
                    .as_ref()
                    .is_some_and(|control| control.plugin_id.is_some());
                self.message = Some(if plugin {
                    format!(
                        "{} comes with a plugin; turn the plugin off instead (p jumps there)",
                        row.name
                    )
                } else if matches!(row.kind.as_str(), "skill" | "mcp") {
                    format!(
                        "No agent that reads {} documents a switch Loadglass can write; . shows how to turn it off",
                        row.name
                    )
                } else {
                    "Only skills and MCP servers can be turned off per agent".into()
                });
            }
            [(only, _)] => {
                self.pending_manage = manage::toggle_request(&row, snapshot, only);
            }
            _ => {
                let (options, labels) = targets
                    .iter()
                    .map(|(client, off)| (client.clone(), manage::toggle_label(client, *off)))
                    .unzip();
                self.picker = Some(Picker {
                    action: PickerAction::Toggle,
                    title: format!("Turn {} on or off for one agent", row.name),
                    hint: "Writes only that agent's own setting; other agents keep loading it"
                        .into(),
                    options,
                    labels,
                    selected: 0,
                    row_id: row.id.clone(),
                });
            }
        }
    }

    /// Whether `S` (keep this copy, link the others) applies to `row`.
    pub fn can_keep_copy(&self, row: &Row) -> bool {
        self.snapshot
            .as_ref()
            .is_some_and(|snapshot| crate::dedupe::keep_path(row, snapshot).is_some())
    }

    /// `S`: keep the selected copy and link the skill's other copies to it.
    pub fn request_dedupe(&mut self) {
        let Some(row) = self.selected_row().cloned() else {
            return;
        };
        if self.manage_blocked() {
            return;
        }
        let request = self
            .snapshot
            .as_ref()
            .and_then(|snapshot| crate::dedupe::request(&row, snapshot));
        match request {
            Some(request) => self.pending_manage = Some(request),
            None => self.message = Some(
                "Only a skill with several copies can keep one; select a real folder you installed"
                    .into(),
            ),
        }
    }

    /// `L`: pick an installed client to link the selected skill into.
    pub fn open_link_picker(&mut self) {
        let Some(row) = self.selected_row().cloned() else {
            return;
        };
        if self.manage_blocked() {
            return;
        }
        if row.kind != "skill" || row.owner == "inactive" {
            self.message = Some("Only active skills can be linked to another client".into());
            return;
        }
        let Some(snapshot) = self.snapshot.as_ref() else {
            return;
        };
        let options = manage::link_targets(&row, snapshot);
        if options.is_empty() {
            self.message = Some(format!(
                "Every installed client with a skills folder already reads {}",
                row.name
            ));
            return;
        }
        self.picker = Some(Picker {
            action: PickerAction::Link,
            title: format!("Link {} to client", row.name),
            hint: "Symlinks the folder into that client's global skills directory".into(),
            options,
            labels: Vec::new(),
            selected: 0,
            row_id: row.id.clone(),
        });
    }

    /// `U`: remove a link you made from a client's skills directory; asks
    /// which client when there are several.
    pub fn open_unlink(&mut self) {
        let Some(row) = self.selected_row().cloned() else {
            return;
        };
        if self.manage_blocked() {
            return;
        }
        let Some(snapshot) = self.snapshot.as_ref() else {
            return;
        };
        let options = manage::unlink_sources(&row, snapshot);
        match options.as_slice() {
            [] => {
                self.message = Some(
                    "Only links you made in a client's global skills folder can be unlinked".into(),
                )
            }
            [only] => {
                self.pending_manage = manage::unlink_request(&row, snapshot, only);
            }
            _ => {
                self.picker = Some(Picker {
                    action: PickerAction::Unlink,
                    title: format!("Unlink {} from client", row.name),
                    hint: "Removes only the link; the folder it points to stays".into(),
                    options,
                    labels: Vec::new(),
                    selected: 0,
                    row_id: row.id.clone(),
                })
            }
        }
    }

    /// Enter in the picker.
    pub fn confirm_picker(&mut self) {
        let Some(picker) = self.picker.take() else {
            return;
        };
        let row = self
            .records
            .iter()
            .find(|row| row.id == picker.row_id)
            .cloned();
        let (Some(row), Some(snapshot), Some(choice)) =
            (row, self.snapshot.as_ref(), picker.choice())
        else {
            self.message = Some("The selected record is no longer in the scan".into());
            return;
        };
        let request = match picker.action {
            PickerAction::Link => manage::link_request(&row, snapshot, choice),
            PickerAction::Unlink => manage::unlink_request(&row, snapshot, choice),
            PickerAction::Toggle => manage::toggle_request(&row, snapshot, choice),
            PickerAction::Remove => manage::remove_place_request(&row, snapshot, choice),
        };
        match request {
            Some(request) => self.pending_manage = Some(request),
            None => self.message = Some(format!("{choice} is no longer a valid choice")),
        }
    }

    /// `a` / `M`: open the install form for installed, supported clients.
    pub fn open_form(&mut self, kind: FormKind) {
        if self.manage_blocked() {
            return;
        }
        let supported = match kind {
            FormKind::InstallSkill => manage::Tool::Skills,
            FormKind::AddMcp => manage::Tool::AddMcp,
        };
        let clients = manage::client_choices(self.snapshot.as_ref(), supported);
        self.form = Some(Form::new(kind, clients));
    }

    /// Enter in the form: queue the request, or show why the input is refused.
    pub fn submit_form(&mut self) {
        let Some(form) = self.form.as_mut() else {
            return;
        };
        match form.submit(&self.home) {
            Ok(request) => {
                self.form = None;
                self.pending_manage = Some(request);
            }
            Err(reason) => form.error = Some(reason),
        }
    }

    /// `K`: the read-only update check, in the background. The key press
    /// is the opt-in; nothing checks on its own.
    pub fn start_update_check(&mut self) {
        if self.update_check.is_some() {
            self.message = Some("The update check is already running".into());
            return;
        }
        let (sender, receiver) = mpsc::channel();
        let handle = crate::updates::spawn_check(sender, self.cli.clone());
        self.message = None;
        self.update_check = Some(UpdateCheck {
            step: "plan".into(),
            detail: String::new(),
            handle,
            receiver,
        });
    }

    fn poll_update_check(&mut self) {
        let Some(check) = self.update_check.as_mut() else {
            return;
        };
        let mut done = None;
        while let Ok(event) = check.receiver.try_recv() {
            match event {
                crate::updates::CheckEvent::Step(step, detail) => {
                    check.step = step;
                    check.detail = detail;
                }
                crate::updates::CheckEvent::Done(result) => done = Some(result),
            }
        }
        let Some(result) = done else {
            return;
        };
        self.update_check = None;
        match result {
            Ok(updates) => {
                self.message = Some(updates.summary());
                self.updates = Some(updates);
            }
            Err(error) if error.cancelled => {
                self.message = Some("Check cancelled".to_owned());
            }
            Err(error) => {
                // The short message for the CLI's error code, then the
                // tool's own words as detail.
                let mut text = format!("Update check failed: {}", error.short());
                if let Some(detail) = error.detail() {
                    text.push_str(&format!(" · {detail}"));
                }
                self.message = Some(text);
            }
        }
    }

    /// The CLI's cache, after a manage run may have changed it.
    pub fn reload_updates(&mut self) {
        // A missing or unreadable cache means no known updates.
        self.updates = crate::updates::load();
    }

    /// The last check found an update for this skill, and `u` can run it.
    pub fn has_update(&self, row: &Row) -> bool {
        self.updates.as_ref().is_some_and(|updates| {
            manage::can_manage(row)
                && manage::manage_name(row).is_some_and(|name| updates.names.contains(&name))
        })
    }

    /// Skills in the inventory with an update (one per name).
    pub fn update_count(&self) -> usize {
        if self.updates.is_none() {
            return 0;
        }
        self.records
            .iter()
            .filter(|row| self.has_update(row))
            .filter_map(manage::manage_name)
            .collect::<BTreeSet<_>>()
            .len()
    }

    /// `A` update all.
    pub fn request_global(&mut self, request: ManageRequest) {
        if !self.manage_blocked() {
            self.pending_manage = Some(request);
        }
    }

    pub fn cli(&self) -> &str {
        &self.cli
    }

    pub fn is_scanning(&self) -> bool {
        self.scan_handle.is_some()
    }

    pub fn set_page(&mut self, page: Page) {
        if self.page == page {
            return;
        }
        self.page = page;
        self.selected = 0;
        self.contents = None;
        self.rebuild_rows();
    }

    pub fn next_page(&mut self, delta: isize) {
        self.set_page(self.page.next(delta));
    }

    pub fn rebuild_rows(&mut self) {
        self.records = self.snapshot.as_ref().map(rows_for).unwrap_or_default();
        self.paths = match &self.snapshot {
            Some(snapshot) => PathContext::new(
                snapshot
                    .scan
                    .home
                    .as_deref()
                    .filter(|home| !home.is_empty())
                    .unwrap_or(&self.home),
                &snapshot.scan.workspaces,
            ),
            None => PathContext::new(&self.home, &[]),
        };
        self.effective = match (&self.snapshot, &self.filters.client) {
            (Some(snapshot), Some(client)) => {
                effective::resolve(&snapshot.skills, &snapshot.mcps, client, &self.paths)
            }
            _ => BTreeMap::new(),
        };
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
        if self.visible_rows.is_empty() {
            self.detail_open = false;
        }
        // The list changed under the contents cursor.
        if self
            .contents
            .is_some_and(|c| c.cursor >= self.contents_entries().len())
        {
            self.contents = None;
        }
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
        self.contents = None;
    }

    pub fn move_to_start(&mut self) {
        self.selected = 0;
        self.contents = None;
    }

    pub fn move_to_end(&mut self) {
        self.selected = self.visible_rows.len().saturating_sub(1);
        self.contents = None;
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
        self.copy_text(&path, "source path copied to clipboard");
    }

    /// Put `text` on the clipboard; `done` is the message on success.
    pub fn copy_text(&mut self, text: &str, done: &str) {
        let path = text;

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
                self.message = Some(done.into());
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
        self.open_in_default_app(&path, "source path");
    }

    /// Opens `path` with the desktop's default app (`xdg-open`, `open`).
    fn open_in_default_app(&mut self, path: &str, what: &str) {
        #[cfg(target_os = "macos")]
        let program = "open";
        #[cfg(not(target_os = "macos"))]
        let program = "xdg-open";
        match Command::new(program)
            .arg(path)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
        {
            Ok(_) => self.message = Some(format!("opened {what}")),
            Err(error) => self.message = Some(format!("could not open {what}: {error}")),
        }
    }

    /// `Space`: the reader on the selected skill (or the skill under the
    /// contents cursor of a plugin), in place of the inspector.
    pub fn open_reader(&mut self) {
        let row = match self.contents {
            Some(_) => self.contents_entry(),
            None => self.selected_row(),
        };
        let Some(row) = row.cloned() else {
            return;
        };
        if row.kind != "skill" {
            self.message = Some("The reader opens skills; select a skill and press Space".into());
            return;
        }
        let home = (!self.paths.home.is_empty()).then(|| PathBuf::from(&self.paths.home));
        self.reader = Some(crate::skill_reader::Reader::open(&row, home.as_deref()));
        self.message = None;
    }

    /// `e` in the reader: the file shown, in the default app.
    pub fn open_reader_file(&mut self) {
        let Some(target) = self.reader.as_ref().and_then(|r| r.open_target()) else {
            self.message = Some("Nothing to open".into());
            return;
        };
        let path = target.display().to_string();
        self.open_in_default_app(&path, "the file");
    }

    fn apply_search_input(&mut self) {
        self.search = self.search_input.clone();
        self.selected = 0;
        self.contents = None;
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

    #[cfg(test)]
    pub(crate) fn apply_test_result(&mut self, result: ScanResult) {
        self.apply_result(result);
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
        if let Some(check) = &self.update_check {
            check.handle.cancel();
        }
        self.should_quit = true;
    }
}

/// One line for a CLI progress event: "Step 3 of 40 · ~/.claude/skills"
/// while sources are read, "Finding sources · 40 candidates" before, and
/// "Building the inventory" after. Paths use `~`.
pub(crate) fn progress_text(event: &ProgressEvent, paths: &PathContext) -> String {
    let message = event.message.as_deref().unwrap_or_default();
    let path = event
        .path
        .as_deref()
        .filter(|path| !path.is_empty())
        .map(|path| paths.display(path));
    let step = message.split_once('/').and_then(|(index, total)| {
        Some((index.parse::<usize>().ok()?, total.parse::<usize>().ok()?))
    });
    let head = match (event.phase.as_str(), step) {
        ("scan", Some((index, total))) => format!("Step {index} of {total}"),
        ("discover", _) if message.is_empty() => "Finding sources".to_owned(),
        ("discover", _) => format!("Finding sources · {message}"),
        ("scan", None) if matches!(event.status.as_str(), "complete" | "partial") => {
            "Building the inventory".to_owned()
        }
        (phase, _) => {
            let mut text = [phase, event.status.as_str(), paths.text(message).as_str()]
                .into_iter()
                .filter(|part| !part.is_empty())
                .collect::<Vec<_>>()
                .join(" · ");
            if let Some(first) = text.get(..1) {
                text = first.to_uppercase() + &text[1..];
            }
            text
        }
    };
    match path {
        Some(path) => format!("{head} · {path}"),
        None => head,
    }
}

fn partial_notice(warning: Option<&str>, diagnostics: usize) -> String {
    let lead = warning.unwrap_or("partial scan");
    let noun = if diagnostics == 1 {
        "diagnostic"
    } else {
        "diagnostics"
    };
    format!("{lead}; showing it with {diagnostics} {noun} (press 5 to review)")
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

    #[test]
    fn displayed_paths_prefer_the_scanned_home() {
        let mut app = App::new("definitely-not-installed-skills-cli".into(), None);
        app.home = "/somewhere/else".into();
        let mut snapshot = crate::fixture::snapshot("complete");
        snapshot.scan.home = Some(crate::fixture::HOME.into());
        snapshot.scan.workspaces = vec!["/w/acme-web".into()];
        app.apply_result(ScanResult {
            snapshot: Some(snapshot),
            warning: None,
            error: None,
        });
        assert_eq!(
            app.paths.short("/home/tester/.claude/skills/x/SKILL.md"),
            "~/.claude/skills/x/SKILL.md"
        );
        assert_eq!(
            app.paths.short("/w/acme-web/.mcp.json"),
            "acme-web/.mcp.json"
        );
    }
}
