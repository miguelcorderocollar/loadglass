//! The window: header, kind/owner/client tabs, the ownership-first list and
//! the inspector, plus sheets for Settings and manage actions. Layout and
//! wording follow the Omarchy plugin (`apps/omarchy/*.qml`); keys follow the
//! TUI (`crates/skills-mcp-tui`).
//!
//! Every length is in rems of a 16 px base (`r(px)`), and the window's rem
//! size is `16 px × zoom`, so Ctrl+= / Ctrl+- / Ctrl+0 scale everything.

mod actions;
mod header;
mod inspector;
mod keymap;
mod keys;
mod layout;
mod list_view;
mod menu;
mod overlays;
mod reader_pane;
mod remove_sheet;
mod sheets;
mod side_panel;
mod skeleton;
mod status;
mod welcome;
mod widgets;

use crate::effective::{self, Effective};
use crate::i18n::{self, t, tf, tn};
use crate::input::{InputColors, InputEvent, TextInput};
use crate::logos;
use crate::manage::{self, ManageAction, ManageRequest};
use crate::model::{Filter, Inventory, Kind, Owner, Record, Row, client_label, owner_matches};
use crate::runner::{self, Phase, Status};
use crate::scan::{self, Outcome, ScanJob};
use crate::settings::Settings;
use crate::theme::{Fonts, Theme, ThemeId};
use crate::zoom;
use gpui::{
    AnyElement, App, ClickEvent, ClipboardItem, Context, DispatchPhase, Entity, FocusHandle,
    Focusable, Hsla, KeyDownEvent, ListAlignment, ListState, Rems, ScrollDelta, ScrollWheelEvent,
    SharedString, Subscription, Window, WindowAppearance, canvas, div, img, list, prelude::*, px,
    rems,
};
use inventory_core::InventorySnapshot;
use keymap::Command;
use layout::Columns;
use overlays::{Flow, Form, FormKind, Overlay, Picker, PickerAction};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};
use welcome::Welcome;

const SPINNER: [&str; 10] = ["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"];
const TICK: Duration = Duration::from_millis(80);
const TOAST: Duration = Duration::from_millis(2600);

/// A length in rems of the 16 px base: `r(13.)` is 13 px at 100 % zoom.
pub fn r(px_at_100: f32) -> Rems {
    rems(px_at_100 / zoom::BASE_REM)
}

/// What to open once the first scan is in (launch flags, for captures and
/// hand-offs from other surfaces).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Open {
    Settings,
    Install,
    AddMcp,
    Update,
    Remove,
    /// Disable or enable the selected plugin (`T`).
    Toggle,
    Link,
    Unlink,
    Check,
    UpdateAll,
    /// The selected skill in the reader (Space).
    Read,
    /// `switch:CLIENT`: what a click on that reader chip does (dry run).
    Switch(String),
}

impl Open {
    pub fn parse(value: &str) -> Option<Self> {
        Some(match value {
            "settings" => Open::Settings,
            "install" | "add-skill" => Open::Install,
            "add-mcp" | "mcp" => Open::AddMcp,
            "update" => Open::Update,
            "remove" => Open::Remove,
            "toggle" | "disable" | "enable" => Open::Toggle,
            "link" => Open::Link,
            "unlink" => Open::Unlink,
            "check" => Open::Check,
            "update-all" => Open::UpdateAll,
            "read" => Open::Read,
            other => {
                Open::Switch(manage::validate_name("Client", other.strip_prefix("switch:")?).ok()?)
            }
        })
    }
}

pub struct Options {
    pub kind: Option<Kind>,
    pub owner: Option<Owner>,
    pub client: Option<String>,
    pub search: Option<String>,
    pub select: Option<String>,
    pub zoom: Option<f32>,
    pub open: Option<Open>,
    pub prefill: Option<String>,
    pub cli: String,
    pub language: Option<String>,
    /// `--theme`: used for this run only, until a theme is picked in Settings.
    pub theme: Option<ThemeId>,
    /// `--welcome` (step 1) / `--welcome-step N`: open the first-run
    /// welcome even when it was seen.
    pub welcome: Option<usize>,
    /// `--no-welcome`: do not open it at launch.
    pub no_welcome: bool,
    pub timing: bool,
    pub process_start: Instant,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tone {
    Normal,
    Good,
    Bad,
}

struct Toast {
    text: String,
    tone: Tone,
    until: Instant,
}

pub struct InventoryApp {
    theme: Theme,
    os_dark: bool,
    fonts: Fonts,
    /// `--theme` for this run; cleared when a theme is picked in Settings.
    run_theme: Option<ThemeId>,
    /// Each theme resolved for the current OS appearance (Settings previews).
    previews: Vec<Theme>,
    settings: Settings,
    settings_error: Option<String>,
    snapshot: Option<Arc<InventorySnapshot>>,
    inventory: Option<Inventory>,
    /// The scheduled jobs the last scan found.
    automations: Vec<crate::automations::Automation>,
    filter: Filter,
    rows: Vec<Row>,
    selected: usize,
    job: Option<ScanJob>,
    last_error: Option<String>,
    scan_duration: Option<Duration>,
    scanned_at: String,
    search: Entity<TextInput>,
    focus: FocusHandle,
    list_state: ListState,
    /// How many panes fit, from the last frame's width (`layout.rs`).
    columns: Columns,
    /// One column: the selected record is open full width instead of the
    /// list, until ✕ or Esc.
    detail_open: bool,
    zoom: f32,
    scroll_pending: f32,
    toast: Option<Toast>,
    overlay: Overlay,
    /// The last update check (`manage skills check`), from the CLI's cache.
    updates: Option<crate::updates::SkillUpdates>,
    /// Settings → Agents shown (ADR-021).
    agents: overlays::AgentsState,
    /// The opt-in new-version check (`app/overlays/version.rs`).
    version: overlays::VersionState,
    /// The first-run welcome, over everything else while open.
    welcome: Option<Welcome>,
    /// The open sheet's scroll position, per kind of sheet.
    sheet_scroll: (Option<std::mem::Discriminant<Overlay>>, gpui::ScrollHandle),
    /// The cursor in a sheet of rows (toggles, copies, "turn off
    /// instead"), reset when another sheet opens.
    sheet_cursor: usize,
    /// A popover closed by a press outside it: its key and where. The
    /// click that follows on its own trigger must not reopen it.
    dismissed: Option<(String, gpui::Point<gpui::Pixels>)>,
    /// The side panel (`side_panel.rs`): what it shows, if anything.
    side: Option<side_panel::SideContent>,
    /// The skill reader's state while it shows (`reader_pane.rs`).
    reader: Option<reader_pane::Reader>,
    /// Whether the reader shows its file tree as a rail, once `t` was
    /// pressed; until then, only when the window is wide.
    reader_tree: Option<bool>,
    /// Where ↑↓ go: the list, or the selected plugin's contents list in
    /// the inspector, with its cursor and scroll position.
    keys_in: side_panel::KeysIn,
    contents_cursor: usize,
    contents_scroll: gpui::ScrollHandle,
    /// The record whose long description is expanded.
    more_description: Option<String>,
    /// The MCP server whose env keys are expanded.
    more_env: Option<String>,
    /// What the filtered client loads (`ls --for`), per record id.
    effective: Option<(String, BTreeMap<String, Effective>)>,
    cli: String,
    cwd: String,
    prefill: Option<String>,
    pending_open: Option<Open>,
    pending_select: Option<String>,
    ticking: bool,
    animation_start: Instant,
    timing: bool,
    process_start: Instant,
    first_frame: bool,
    populated_frame: Option<Instant>,
    _subscriptions: Vec<Subscription>,
}

impl InventoryApp {
    pub fn new(options: Options, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        window.focus(&focus);
        // GPUI 0.2.2 does not apply `TitlebarOptions::title` on Wayland.
        window.set_window_title("Loadglass");
        let settings = Settings::load();
        i18n::set_language(options.language.as_deref().unwrap_or(&settings.language));
        let os_dark = is_dark(window.appearance());
        let fonts = Fonts::detect(
            &cx.text_system().all_font_names(),
            crate::env_compat("LOADGLASS_FONT", "SKILLS_MCP_FONT"),
        );
        let run_theme = options.theme;
        let theme = Theme::resolve(run_theme.unwrap_or(settings.theme), os_dark, fonts);
        let previews = theme_previews(os_dark, fonts);
        let placeholder = search_placeholder(settings.show_key_hints);
        let search = cx.new(|cx| TextInput::new(placeholder, input_colors(&theme), cx));
        let mut subscriptions = vec![cx.subscribe(&search, |this, _, event: &InputEvent, cx| {
            let InputEvent::Changed(text) = event;
            this.filter.query = text.clone();
            this.refresh_rows(this.selected_id());
            cx.notify();
        })];
        subscriptions.push(cx.observe_window_appearance(window, |this, window, cx| {
            this.os_dark = is_dark(window.appearance());
            this.apply_theme(cx);
        }));

        // Launch flags win over remembered state, which wins over defaults.
        let saved = settings.saved.clone();
        let remember = settings.remember;
        let mut filter = Filter {
            kind: settings.default_kind,
            owner: settings.default_owner,
            ..Default::default()
        };
        if remember {
            filter.kind = saved.kind.unwrap_or(filter.kind);
            filter.owner = saved.owner.unwrap_or(filter.owner);
            filter.client = saved.client.clone();
            filter.query = saved.query.clone();
        }
        filter.kind = options.kind.unwrap_or(filter.kind);
        filter.owner = options.owner.unwrap_or(filter.owner);
        if options.client.is_some() {
            filter.client = options.client.clone();
        }
        if let Some(query) = &options.search {
            filter.query = query.clone();
        }
        if !filter.query.is_empty() {
            let query = filter.query.clone();
            search.update(cx, |input, cx| input.set_text(&query, cx));
        }
        let zoom = zoom::clamp(options.zoom.unwrap_or(settings.zoom));
        // Any flag that asks for a view (as the plugin's summon payload does).
        let view_requested = options.open.is_some()
            || options.select.is_some()
            || options.kind.is_some()
            || options.owner.is_some()
            || options.client.is_some()
            || options.search.is_some();
        let welcome = welcome::show_at_launch(
            settings.welcome_seen,
            options.welcome.is_some(),
            options.no_welcome,
            view_requested,
        )
        .then(|| Welcome::at(options.welcome.unwrap_or(1)));
        let cwd = std::env::current_dir()
            .map(|p| p.display().to_string())
            .unwrap_or_default();
        let mut app = InventoryApp {
            theme,
            os_dark,
            fonts,
            run_theme,
            previews,
            settings,
            settings_error: None,
            snapshot: None,
            inventory: None,
            automations: Vec::new(),
            filter,
            rows: Vec::new(),
            selected: 0,
            job: None,
            last_error: None,
            scan_duration: None,
            scanned_at: String::new(),
            search,
            focus,
            list_state: ListState::new(0, ListAlignment::Top, px(400.)),
            columns: Columns::Two,
            detail_open: false,
            zoom,
            scroll_pending: 0.0,
            toast: None,
            // The cached result only; never a check on launch.
            updates: crate::updates::load(),
            overlay: Overlay::None,
            agents: overlays::AgentsState::default(),
            version: overlays::VersionState::default(),
            welcome,
            sheet_scroll: (None, gpui::ScrollHandle::new()),
            sheet_cursor: 0,
            dismissed: None,
            side: None,
            reader: None,
            reader_tree: None,
            keys_in: side_panel::KeysIn::List,
            contents_cursor: 0,
            contents_scroll: gpui::ScrollHandle::new(),
            more_description: None,
            more_env: None,
            effective: None,
            cli: options.cli,
            cwd,
            prefill: options.prefill,
            pending_open: options.open,
            pending_select: options.select,
            ticking: false,
            animation_start: Instant::now(),
            timing: options.timing,
            process_start: options.process_start,
            first_frame: true,
            populated_frame: None,
            _subscriptions: subscriptions,
        };
        if app.pending_open == Some(Open::Settings) {
            app.pending_open = None;
            app.open_settings();
        }
        app.rescan(cx);
        app.start_version_check(cx);
        app
    }

    // ------------------------------------------------------------- ticking

    /// Keeps one 80 ms loop alive while anything animates or is polled:
    /// a scan, a manage job, or a toast.
    fn ensure_ticking(&mut self, cx: &mut Context<Self>) {
        if self.ticking {
            return;
        }
        self.ticking = true;
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(TICK).await;
                let keep = this.update(cx, |this, cx| {
                    this.poll_scan(cx);
                    this.poll_manage(cx);
                    this.poll_version(cx);
                    if this
                        .toast
                        .as_ref()
                        .is_some_and(|toast| toast.until <= Instant::now())
                    {
                        this.toast = None;
                    }
                    cx.notify();
                    let keep = this.needs_tick();
                    if !keep {
                        this.ticking = false;
                    }
                    keep
                });
                if !matches!(keep, Ok(true)) {
                    break;
                }
            }
        })
        .detach();
    }

    fn needs_tick(&self) -> bool {
        self.job.is_some()
            || self.version.running()
            || self.toast.is_some()
            || matches!(&self.overlay, Overlay::Manage(flow) if !flow.settled)
    }

    fn spinner(&self) -> &'static str {
        let ms = self.animation_start.elapsed().as_millis();
        SPINNER[(ms / TICK.as_millis()) as usize % SPINNER.len()]
    }

    fn show_toast(&mut self, text: String, tone: Tone, cx: &mut Context<Self>) {
        self.toast = Some(Toast {
            text,
            tone,
            until: Instant::now() + TOAST,
        });
        self.ensure_ticking(cx);
        cx.notify();
    }

    // ------------------------------------------------------------- scanning

    fn rescan(&mut self, cx: &mut Context<Self>) {
        if self.job.is_some() {
            return;
        }
        self.job = Some(scan::start());
        self.ensure_ticking(cx);
    }

    fn cancel_scan(&mut self) {
        if let Some(job) = &self.job {
            job.cancel.store(true, std::sync::atomic::Ordering::Relaxed);
        }
    }

    /// Picks up a finished scan.
    fn poll_scan(&mut self, cx: &mut Context<Self>) {
        let Some(job) = &self.job else { return };
        let outcome = job.result.lock().ok().and_then(|mut slot| slot.take());
        let Some(outcome) = outcome else { return };
        self.job = None;
        match outcome {
            Outcome::Done(snapshot, automations, took) => {
                let previous = self.pending_select.take().or_else(|| self.selected_id());
                let snapshot: Arc<InventorySnapshot> = Arc::from(snapshot);
                self.automations = automations;
                self.inventory =
                    Some(Inventory::from_snapshot(&snapshot).with_automations(&self.automations));
                self.snapshot = Some(snapshot);
                self.effective = None;
                self.last_error = None;
                self.scan_duration = Some(took);
                self.scanned_at = chrono::Local::now().format("%H:%M").to_string();
                self.refresh_rows(previous);
                if self.timing {
                    eprintln!(
                        "[timing] scan {} ms, scan ready {} ms after process start, {} records",
                        took.as_millis(),
                        self.process_start.elapsed().as_millis(),
                        self.inventory.as_ref().map_or(0, |i| i.records.len())
                    );
                }
                if let Some(open) = self.pending_open.take() {
                    self.open(open, cx);
                }
            }
            Outcome::Failed(message) => self.last_error = Some(message),
        }
        self.agents_scan_finished(cx);
    }

    // -------------------------------------------------------------- filters

    fn selected_id(&self) -> Option<String> {
        self.selected_record().map(|r| r.id.clone())
    }

    fn refresh_rows(&mut self, keep: Option<String>) {
        let before = self.selected_id();
        self.update_effective();
        self.rows = self
            .inventory
            .as_ref()
            .map(|inv| inv.visible(&self.filter))
            .unwrap_or_default();
        let found = keep.and_then(|id| {
            let inv = self.inventory.as_ref()?;
            self.rows
                .iter()
                .position(|r| inv.records[r.index].id == id || inv.records[r.index].name == id)
        });
        self.selected = found.unwrap_or(0).min(self.rows.len().saturating_sub(1));
        self.list_state.reset(self.rows.len());
        self.list_state.scroll_to_reveal_item(self.selected);
        if self.selected_id() != before {
            self.leave_contents();
        }
    }

    /// Resolves what the filtered client loads, once per scan and client.
    fn update_effective(&mut self) {
        let (Some(snapshot), Some(inv), Some(client)) =
            (&self.snapshot, &self.inventory, &self.filter.client)
        else {
            self.effective = None;
            return;
        };
        if self.effective.as_ref().is_some_and(|(c, _)| c == client) {
            return;
        }
        let short = |p: &str| inv.short_path(p);
        let map = effective::resolve(&snapshot.skills, &snapshot.mcps, client, &short);
        self.effective = Some((client.clone(), map));
    }

    /// What the filtered client does with a record (skills and MCP only).
    /// `Some(None)`: the client does not read it.
    fn effective_of(&self, r: &Record) -> Option<Option<&Effective>> {
        let (_, map) = self.effective.as_ref()?;
        if !matches!(r.kind, Kind::Skill | Kind::Mcp) {
            return None;
        }
        let ids = std::iter::once(r.id.as_str()).chain(r.locations.iter().map(|l| l.id.as_str()));
        Some(effective::for_ids(map, ids))
    }

    fn selected_record(&self) -> Option<&Record> {
        let inv = self.inventory.as_ref()?;
        self.rows.get(self.selected).map(|r| &inv.records[r.index])
    }

    fn remember_browse_state(&mut self) {
        if !self.settings.remember {
            return;
        }
        self.settings.saved.kind = Some(self.filter.kind);
        self.settings.saved.owner = Some(self.filter.owner);
        self.settings.saved.client = self.filter.client.clone();
        self.settings.saved.query = self.filter.query.clone();
        self.save_settings();
    }

    fn save_settings(&mut self) {
        self.settings_error = self.settings.save().err();
    }

    fn set_kind(&mut self, kind: Kind, cx: &mut Context<Self>) {
        self.filter.kind = kind;
        self.detail_open = false;
        self.leave_contents();
        self.refresh_rows(None);
        self.remember_browse_state();
        cx.notify();
    }

    fn set_owner(&mut self, owner: Owner, cx: &mut Context<Self>) {
        self.filter.owner = owner;
        self.detail_open = false;
        self.leave_contents();
        self.refresh_rows(None);
        self.remember_browse_state();
        cx.notify();
    }

    fn set_client(&mut self, client: Option<String>, cx: &mut Context<Self>) {
        self.filter.client = client;
        self.refresh_rows(self.selected_id());
        self.remember_browse_state();
        cx.notify();
    }

    fn set_query(&mut self, query: &str, cx: &mut Context<Self>) {
        self.filter.query = query.to_owned();
        self.search
            .update(cx, |input, cx| input.set_text(query, cx));
        self.refresh_rows(self.selected_id());
        self.remember_browse_state();
        cx.notify();
    }

    fn clear_filters(&mut self, cx: &mut Context<Self>) {
        self.filter.client = None;
        self.set_query("", cx);
    }

    fn select(&mut self, index: usize, cx: &mut Context<Self>) {
        if self.rows.is_empty() {
            return;
        }
        let index = index.min(self.rows.len() - 1);
        let reading = self.reader_follows_list();
        if index != self.selected {
            self.leave_contents();
        }
        self.selected = index;
        self.list_state.scroll_to_reveal_item(self.selected);
        // ↑ ↓ move an open reader to the newly selected skill.
        self.reader_follow(reading, cx);
        cx.notify();
    }

    fn cycle_kind(&mut self, step: isize, cx: &mut Context<Self>) {
        let i = Kind::ALL
            .iter()
            .position(|k| *k == self.filter.kind)
            .unwrap_or(0) as isize;
        let n = Kind::ALL.len() as isize;
        self.set_kind(Kind::ALL[((i + step).rem_euclid(n)) as usize], cx);
    }

    fn cycle_owner(&mut self, step: isize, cx: &mut Context<Self>) {
        let tabs = self.owner_tabs();
        let i = tabs
            .iter()
            .position(|o| *o == self.filter.owner)
            .unwrap_or(0) as isize;
        let n = tabs.len() as isize;
        self.set_owner(tabs[((i + step).rem_euclid(n)) as usize], cx);
    }

    /// Owner tabs; "Account" and "Other" only when something is in them.
    fn owner_tabs(&self) -> Vec<Owner> {
        let has = |owner: Owner| {
            self.inventory.as_ref().is_some_and(|inv| {
                inv.records
                    .iter()
                    .any(|r| r.kind == self.filter.kind && r.owner == owner)
            })
        };
        Owner::TABS
            .iter()
            .copied()
            .filter(|o| !matches!(o, Owner::Unknown | Owner::Account) || has(*o))
            .collect()
    }

    /// Shows another record (a plugin's skill, a skill's plugin): switches
    /// kind, and owner/client/search only where they would hide it.
    fn jump_to(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(record) = self
            .inventory
            .as_ref()
            .and_then(|inv| inv.records.iter().find(|r| r.id == id))
            .cloned()
        else {
            return;
        };
        self.leave_contents();
        self.filter.kind = record.kind;
        if !owner_matches(&record, self.filter.owner) {
            self.filter.owner = if record.kind.has_owner() {
                record.owner
            } else {
                Owner::All
            };
        }
        let query = self.filter.query.trim().to_lowercase();
        if !query.is_empty() && !record.search_text.contains(&query) {
            self.filter.query.clear();
            self.search.update(cx, |input, cx| input.set_text("", cx));
        }
        if let Some(client) = &self.filter.client {
            let listed = if record.readers.is_empty() {
                &record.clients
            } else {
                &record.readers
            };
            if !listed.iter().any(|c| c.eq_ignore_ascii_case(client)) {
                self.filter.client = None;
            }
        }
        self.refresh_rows(Some(record.id.clone()));
        self.remember_browse_state();
        cx.notify();
    }

    fn plugin_of(&self, r: &Record) -> Option<&Record> {
        if r.plugin_id.is_empty() || r.kind == Kind::Plugin {
            return None;
        }
        self.inventory
            .as_ref()?
            .records
            .iter()
            .find(|p| p.kind == Kind::Plugin && p.id == r.plugin_id)
    }

    /// A plugin's skills, then its MCP servers (`Inventory::plugin_children`).
    fn plugin_children(&self, r: &Record) -> Vec<&Record> {
        let Some(inv) = &self.inventory else {
            return Vec::new();
        };
        inv.plugin_children(r)
            .into_iter()
            .map(|i| &inv.records[i])
            .collect()
    }

    // ----------------------------------------------------------------- zoom

    fn zoom_by(&mut self, command: zoom::Command, cx: &mut Context<Self>) {
        let next = zoom::apply(self.zoom, command);
        if next != self.zoom {
            self.zoom = next;
            // Row heights are cached in pixels: measure them again.
            self.list_state.reset(self.rows.len());
            self.list_state.scroll_to_reveal_item(self.selected);
            self.settings.zoom = next;
            self.save_settings();
        }
        let percent = zoom::percent(self.zoom).to_string();
        self.show_toast(tf("desktop.zoom", &[&percent]), Tone::Normal, cx);
    }

    // ------------------------------------------------------------- settings

    fn apply_theme(&mut self, cx: &mut Context<Self>) {
        let id = self.run_theme.unwrap_or(self.settings.theme);
        self.theme = Theme::resolve(id, self.os_dark, self.fonts);
        self.previews = theme_previews(self.os_dark, self.fonts);
        // Text size and padding can differ per theme: measure rows again.
        self.list_state.reset(self.rows.len());
        self.list_state.scroll_to_reveal_item(self.selected);
        let colors = input_colors(&self.theme);
        self.search.update(cx, |input, cx| {
            input.colors = colors;
            cx.notify();
        });
        if let Overlay::Form(form) = &self.overlay {
            for input in &form.inputs {
                input.update(cx, |input, cx| {
                    input.colors = colors;
                    cx.notify();
                });
            }
        }
        cx.notify();
    }

    fn apply_language(&mut self, cx: &mut Context<Self>) {
        i18n::set_language(&self.settings.language);
        // Records carry labels built at scan time; rebuild them.
        if let Some(snapshot) = &self.snapshot {
            self.inventory =
                Some(Inventory::from_snapshot(snapshot).with_automations(&self.automations));
        }
        self.refresh_search_placeholder(cx);
        self.effective = None;
        self.refresh_rows(self.selected_id());
        cx.notify();
    }

    /// The search placeholder ends in its `/` key only while hints are on.
    fn refresh_search_placeholder(&mut self, cx: &mut Context<Self>) {
        let placeholder = search_placeholder(self.settings.show_key_hints);
        self.search.update(cx, |input, cx| {
            input.set_placeholder(placeholder);
            cx.notify();
        });
    }

    // -------------------------------------------------------------- actions

    /// A Disable or Enable button on the inspector.
    pub(super) fn request_plugin_verb(&mut self, id: &str, verb: &str, cx: &mut Context<Self>) {
        let Some(r) = self.selected_record().filter(|r| r.id == id).cloned() else {
            return;
        };
        match manage::plugin_request(&r, verb) {
            Some(request) => self.start_manage(request, cx),
            None => self.show_toast(t("desktop.cannotManage"), Tone::Bad, cx),
        }
    }

    /// The last check found an update for this skill, and the skills CLI
    /// can update it from here.
    pub(super) fn has_update(&self, rec: &Record) -> bool {
        self.updates.as_ref().is_some_and(|updates| {
            manage::can_manage(rec)
                && manage::manage_name(rec).is_some_and(|name| updates.names.contains(&name))
        })
    }

    /// Skills in the inventory with an update (one per name).
    fn update_count(&self) -> usize {
        let (Some(inv), Some(_)) = (&self.inventory, &self.updates) else {
            return 0;
        };
        inv.records
            .iter()
            .filter(|rec| self.has_update(rec))
            .filter_map(manage::manage_name)
            .collect::<BTreeSet<_>>()
            .len()
    }

    /// Above the skills list after a check: "↑ 3 updates · Update all",
    /// and when the check ran. Nothing when no skill has an update.
    fn updates_bar(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if self.filter.kind != Kind::Skill || self.inventory.is_none() {
            return None;
        }
        let count = self.update_count();
        let failed = self.updates.as_ref().and_then(|u| u.failed_line());
        if count == 0 && failed.is_none() {
            return None;
        }
        let th = self.theme;
        let ago = self
            .updates
            .as_ref()
            .and_then(|u| u.checked_ago(crate::updates::now_seconds()));
        Some(
            div()
                .flex()
                .items_center()
                .gap(r(8.))
                .px(th.space(12.))
                .pb(r(6.))
                .text_size(r(12.))
                .when(count > 0, |d| {
                    d.child(widgets::badge(
                        &th,
                        widgets::Tone::Update,
                        tn("desktop.updates.count", count, &[]),
                    ))
                })
                .when_some(failed, |d, failed| {
                    d.child(widgets::badge(&th, widgets::Tone::Warn, failed))
                })
                .when(count > 0, |d| {
                    d.child(
                        div()
                            .id("updates-all")
                            .text_color(th.accent)
                            .cursor_pointer()
                            .hover(|s| s.underline())
                            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                                this.start_manage(manage::update_all_request(), cx)
                            }))
                            .child(t("add.updateAll")),
                    )
                })
                .child(div().flex_1())
                .when_some(ago, |d, ago| {
                    d.child(div().text_color(th.fg(0.5)).child(ago))
                })
                .into_any_element(),
        )
    }

    /// A press outside the popover `key` closed it.
    pub(super) fn dismiss_popover(&mut self, key: String, at: gpui::Point<gpui::Pixels>) {
        self.overlay = Overlay::None;
        self.dismissed = Some((key, at));
    }

    /// True when this click on the trigger of popover `key` is the same
    /// press that just closed it, so the trigger acts as a toggle.
    pub(super) fn reopens_dismissed(&mut self, key: &str, event: &ClickEvent) -> bool {
        let dismissed = self.dismissed.take();
        matches!((dismissed, event.mouse_position()), (Some((k, at)), Some(pos)) if k == key && at == pos)
    }

    // ------------------------------------------------------------ rendering

    /// Ctrl + scroll wheel zooms. Registered in the capture phase so the
    /// list does not scroll at the same time.
    fn zoom_wheel(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let this = cx.entity().downgrade();
        canvas(
            |_, _, _| {},
            move |_, _, window, _| {
                window.on_mouse_event(move |event: &ScrollWheelEvent, phase, _window, cx| {
                    if phase != DispatchPhase::Capture
                        || !(event.modifiers.control || event.modifiers.platform)
                    {
                        return;
                    }
                    let delta = match event.delta {
                        ScrollDelta::Lines(p) => p.y * 20.0,
                        ScrollDelta::Pixels(p) => p.y / px(1.0),
                    };
                    let _ = this.update(cx, |this, cx| {
                        if let Some(command) =
                            zoom::command_for_scroll(delta, &mut this.scroll_pending)
                        {
                            this.zoom_by(command, cx);
                        }
                    });
                    cx.stop_propagation();
                });
            },
        )
        .absolute()
        .size_full()
    }
}

impl Render for InventoryApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.first_frame {
            self.first_frame = false;
            if self.timing {
                eprintln!(
                    "[timing] first frame {} ms after process start",
                    self.process_start.elapsed().as_millis()
                );
            }
        }
        if self.timing && self.populated_frame.is_none() && self.inventory.is_some() {
            // Render → layout → paint of the first frame with records, timed
            // until the frame after it starts.
            let started = Instant::now();
            self.populated_frame = Some(started);
            window.on_next_frame(move |_, _| {
                eprintln!(
                    "[timing] first populated frame took {} ms",
                    started.elapsed().as_millis()
                );
            });
        }
        let rem = px(zoom::BASE_REM * self.zoom * self.theme.text_scale);
        if window.rem_size() != rem {
            window.set_rem_size(rem);
        }
        // A form opened before its inputs existed in the tree: focus now.
        // Other sheets take keys at the window, never in the search field.
        let search_focused = self.search_focused(window, cx);
        match &mut self.overlay {
            Overlay::Form(form) if form.focus_pending => {
                form.focus_pending = false;
                if let Some(input) = form.inputs.get(form.focus) {
                    window.focus(&input.focus_handle(cx));
                }
            }
            Overlay::Form(_) => {}
            Overlay::None if search_focused && self.welcome.is_some() => window.focus(&self.focus),
            Overlay::None => {}
            _ if search_focused => window.focus(&self.focus),
            _ => {}
        }
        let th = self.theme;
        let viewport = window.viewport_size().width / window.rem_size();
        // The window's side padding (2 × 26 px) is not content.
        self.columns = Columns::for_width(viewport - 52. / zoom::BASE_REM);
        let issues_only = self.filter.kind == Kind::Issue && self.rows.is_empty();
        let first_scan = self.inventory.is_none() && self.job.is_some();
        let panes = layout::panes(
            self.columns,
            self.detail_open && self.selected_record().is_some(),
            self.side_open(),
        );
        let list_pane = |this: &mut Self, cx: &mut Context<Self>| {
            div()
                .h_full()
                .min_w_0()
                .when(th.cards, |d| {
                    d.bg(th.panel)
                        .rounded(th.round(4.))
                        .border_1()
                        .border_color(th.border())
                        .p(th.space(6.))
                })
                .flex()
                .flex_col()
                .children(this.updates_bar(cx))
                .child(div().flex_1().min_h_0().child(this.list(cx)))
        };
        // A hairline between panes, unless the theme draws cards.
        let rule = || (!th.cards).then(|| div().w(px(1.)).h_full().flex_none().bg(th.fg(0.12)));
        let body: AnyElement = if issues_only || (self.inventory.is_none() && !first_scan) {
            div()
                .flex_1()
                .min_h_0()
                .child(self.list(cx))
                .into_any_element()
        } else {
            // The list keeps about half the width beside one pane and a
            // third beside two; the inspector takes what is left.
            let reading = matches!(self.side, Some(side_panel::SideContent::Reader(_)));
            let (list_width, side_width) = layout::widths(panes, reading);
            let only = [panes.list, panes.inspector, panes.side]
                .iter()
                .filter(|shown| **shown)
                .count()
                == 1;
            let mut row = div().flex_1().min_h_0().flex().gap(r(18.));
            if panes.list {
                row = row.child(if only {
                    list_pane(self, cx).flex_1()
                } else {
                    list_pane(self, cx).w(gpui::relative(list_width))
                });
            }
            if panes.inspector {
                if panes.list {
                    row = row.children(rule());
                }
                row = row.child(div().flex_1().min_w_0().h_full().child(self.inspector(cx)));
            }
            if panes.side {
                if panes.list || panes.inspector {
                    row = row.children(rule());
                }
                let side = div().min_w_0().h_full().child(self.side_panel(cx));
                row = row.child(if panes.inspector {
                    side.w(gpui::relative(side_width)).flex_none()
                } else {
                    side.flex_1()
                });
            }
            row.into_any_element()
        };
        let overlay = self.render_overlay(window, cx);
        let welcome = self.render_welcome(cx);
        div()
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::on_key))
            .relative()
            .size_full()
            .bg(th.background)
            .text_color(th.foreground)
            .font_family(th.ui)
            .text_size(r(13.))
            .child(
                div()
                    .size_full()
                    .flex()
                    .flex_col()
                    .gap(th.space(12.))
                    .px(r(26.))
                    .pt(r(22.))
                    .pb(r(22.))
                    .child(div().flex_none().child(self.header(window, cx)))
                    .child(div().flex_none().child(self.tabs(cx)))
                    .child(div().flex_none().child(self.client_chips(cx)))
                    .child(body)
                    .children(self.version_notice(cx))
                    .children(self.key_hints()),
            )
            .children(self.toasts(cx))
            .children(overlay)
            .children(self.pointer_menu(cx))
            .children(welcome)
            .child(self.zoom_wheel(cx))
    }
}

impl Drop for InventoryApp {
    /// Stop a running scan and keep browse state when the window goes away.
    fn drop(&mut self) {
        self.cancel_scan();
        self.remember_browse_state();
    }
}

fn search_placeholder(hints: bool) -> String {
    let base = t("header.searchPlaceholder");
    if hints { base + "   /" } else { base }
}

fn is_dark(appearance: WindowAppearance) -> bool {
    matches!(
        appearance,
        WindowAppearance::Dark | WindowAppearance::VibrantDark
    )
}

fn input_colors(theme: &Theme) -> InputColors {
    InputColors {
        text: theme.foreground,
        placeholder: theme.fg(0.4),
        caret: theme.accent,
        selection: Hsla {
            a: 0.35,
            ..theme.accent
        },
    }
}

/// A thin determinate progress bar.
fn bar(th: &Theme, width: f32, fraction: f32) -> impl IntoElement {
    let fraction = fraction.clamp(0.0, 1.0);
    div()
        .w(r(width))
        .h(r(3.))
        .flex_none()
        .rounded(th.round(2.))
        .bg(th.fg(0.1))
        .child(
            div()
                .h_full()
                .rounded(th.round(2.))
                .bg(th.accent)
                .w(r(width * fraction)),
        )
}

/// A key name in a small box, like the plugin's `KeyCap`.
fn keycap(th: &Theme, key: &str) -> AnyElement {
    div()
        .font_family(th.mono)
        .px(r(4.))
        .rounded(th.round(2.))
        .border_1()
        .border_color(th.fg(0.25))
        .text_size(r(11.))
        .text_color(th.fg(0.7))
        .child(key.to_string())
        .into_any_element()
}

/// Hands a path to the desktop's opener; true when it started cleanly.
fn open_with_system(path: &Path) -> bool {
    let program = if cfg!(target_os = "macos") {
        "open"
    } else if cfg!(target_os = "windows") {
        "explorer"
    } else {
        "xdg-open"
    };
    std::process::Command::new(program)
        .arg(path)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        // explorer exits 1 even when it opened the folder.
        .is_ok_and(|s| s.success() || cfg!(target_os = "windows"))
}

/// The folder a skill copy lives in, e.g. "~/.claude/skills".
fn copy_root(path: &str) -> String {
    match path.rfind("/skills/") {
        Some(i) if i > 0 => path[..i + "/skills".len()].to_string(),
        _ => path.to_string(),
    }
}

/// Every theme resolved for the OS appearance, in picker order.
fn theme_previews(os_dark: bool, fonts: Fonts) -> Vec<Theme> {
    ThemeId::ALL
        .into_iter()
        .map(|id| Theme::resolve(id, os_dark, fonts))
        .collect()
}
