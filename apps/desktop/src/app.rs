//! The window: header, kind/owner/client tabs, the ownership-first list and
//! the inspector, plus sheets for Settings and manage actions. Layout and
//! wording follow the Omarchy plugin (`apps/omarchy/*.qml`); keys follow the
//! TUI (`crates/skills-mcp-tui`).
//!
//! Every length is in rems of a 16 px base (`r(px)`), and the window's rem
//! size is `16 px × zoom`, so Ctrl+= / Ctrl+- / Ctrl+0 scale everything.

mod inspector;
mod keymap;
mod menu;
mod overlays;
mod remove_sheet;
mod sheets;
mod skeleton;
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
    /// Plugins whose contents are shown under them (this session only).
    expanded_plugins: BTreeSet<String>,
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
            expanded_plugins: BTreeSet::new(),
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
            Outcome::Done(snapshot, took) => {
                let previous = self.pending_select.take().or_else(|| self.selected_id());
                let snapshot: Arc<InventorySnapshot> = Arc::from(snapshot);
                self.inventory = Some(Inventory::from_snapshot(&snapshot));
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
        self.update_effective();
        self.rows = self
            .inventory
            .as_ref()
            .map(|inv| {
                let rows = inv.visible(&self.filter);
                if self.filter.kind == Kind::Plugin {
                    inv.with_plugin_contents(rows, &self.expanded_plugins)
                } else {
                    rows
                }
            })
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
        self.refresh_rows(None);
        self.remember_browse_state();
        cx.notify();
    }

    fn set_owner(&mut self, owner: Owner, cx: &mut Context<Self>) {
        self.filter.owner = owner;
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
        self.selected = index.min(self.rows.len() - 1);
        self.list_state.scroll_to_reveal_item(self.selected);
        cx.notify();
    }

    /// Shows or hides what the plugin at `position` brings; `open: None`
    /// toggles. The plugin stays selected.
    fn set_plugin_open(&mut self, position: usize, open: Option<bool>, cx: &mut Context<Self>) {
        let Some(rec) = self.rows.get(position).and_then(|row| {
            let rec = &self.inventory.as_ref()?.records[row.index];
            (row.depth == 0 && rec.kind == Kind::Plugin).then_some(rec)
        }) else {
            return;
        };
        let id = rec.id.clone();
        let open = open.unwrap_or(!self.expanded_plugins.contains(&id));
        if open {
            self.expanded_plugins.insert(id);
        } else {
            self.expanded_plugins.remove(&id);
        }
        self.selected = position;
        self.refresh_rows_at(position);
        cx.notify();
    }

    /// Rebuilds the rows, keeping the row at `position` selected (by
    /// position: a plugin and its contents can share a name).
    fn refresh_rows_at(&mut self, position: usize) {
        let keep = self
            .inventory
            .as_ref()
            .zip(self.rows.get(position))
            .map(|(inv, row)| inv.records[row.index].id.clone());
        self.refresh_rows(None);
        if let (Some(inv), Some(id)) = (&self.inventory, keep) {
            if let Some(found) = self
                .rows
                .iter()
                .position(|r| r.depth == 0 && inv.records[r.index].id == id)
            {
                self.selected = found;
                self.list_state.scroll_to_reveal_item(found);
            }
        }
    }

    /// The plugin row above a plugin's content row.
    fn parent_row(&self, position: usize) -> Option<usize> {
        if self.rows.get(position)?.depth == 0 {
            return None;
        }
        (0..position).rev().find(|&i| self.rows[i].depth == 0)
    }

    /// → ← and Enter in the Plugins tab: open and close plugins like a
    /// tree. True when handled.
    fn plugin_tree_key(&mut self, key: &str, cx: &mut Context<Self>) -> bool {
        if self.filter.kind != Kind::Plugin {
            return false;
        }
        let Some(row) = self.rows.get(self.selected) else {
            return false;
        };
        let child = row.depth > 0;
        let open = !child
            && self
                .inventory
                .as_ref()
                .is_some_and(|inv| self.expanded_plugins.contains(&inv.records[row.index].id));
        match key {
            "right" if !child && !open => self.set_plugin_open(self.selected, Some(true), cx),
            "right" if !child => {
                if self
                    .rows
                    .get(self.selected + 1)
                    .is_some_and(|r| r.depth > 0)
                {
                    self.select(self.selected + 1, cx);
                }
            }
            "right" => {}
            "left" if child => {
                if let Some(parent) = self.parent_row(self.selected) {
                    self.set_plugin_open(parent, Some(false), cx);
                }
            }
            "left" => {
                if open {
                    self.set_plugin_open(self.selected, Some(false), cx);
                }
            }
            "enter" if !child => self.set_plugin_open(self.selected, None, cx),
            _ => return false,
        }
        true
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

    fn plugin_children(&self, r: &Record) -> Vec<&Record> {
        let Some(inv) = &self.inventory else {
            return Vec::new();
        };
        if r.kind != Kind::Plugin {
            return Vec::new();
        }
        let mut children: Vec<&Record> = inv
            .records
            .iter()
            .filter(|c| c.plugin_id == r.id && matches!(c.kind, Kind::Skill | Kind::Mcp))
            .collect();
        children.sort_by(|a, b| {
            (a.kind != Kind::Skill)
                .cmp(&(b.kind != Kind::Skill))
                .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
        });
        children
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
            self.inventory = Some(Inventory::from_snapshot(snapshot));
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

    fn copy_path(&mut self, cx: &mut Context<Self>) {
        let Some(path) = self.selected_record().map(|r| r.path.clone()) else {
            return self.show_toast(t("action.nothingToCopy"), Tone::Bad, cx);
        };
        if path.is_empty() {
            return self.show_toast(t("action.noPath"), Tone::Bad, cx);
        }
        cx.write_to_clipboard(ClipboardItem::new_string(path));
        self.show_toast(t("action.copiedPath"), Tone::Good, cx);
    }

    fn copy_text(&mut self, text: String, done: String, cx: &mut Context<Self>) {
        cx.write_to_clipboard(ClipboardItem::new_string(text));
        self.show_toast(done, Tone::Good, cx);
    }

    /// Opens the record's folder (`file == false`) or file with the system
    /// handler (xdg-open, open, explorer). Runs off the UI thread.
    fn open_path(&mut self, file: bool, cx: &mut Context<Self>) {
        let Some(path) = self.selected_record().map(|r| r.path.clone()) else {
            return;
        };
        if path.is_empty() {
            return self.show_toast(t("action.noPath"), Tone::Bad, cx);
        }
        let path = PathBuf::from(path);
        if !path.exists() {
            return self.show_toast(t("action.pathMissing"), Tone::Bad, cx);
        }
        let target = if file || path.is_dir() {
            path
        } else {
            path.parent().map(Path::to_path_buf).unwrap_or(path)
        };
        let done = if file && target.is_file() {
            t("desktop.openedFile")
        } else {
            t("action.openedFolder")
        };
        let task = cx
            .background_executor()
            .spawn(async move { open_with_system(&target) });
        cx.spawn(async move |this, cx| {
            let ok = task.await;
            let _ = this.update(cx, |this, cx| {
                if ok {
                    this.show_toast(done, Tone::Good, cx);
                } else {
                    this.show_toast(t("action.openFailed"), Tone::Bad, cx);
                }
            });
        })
        .detach();
    }

    fn open(&mut self, open: Open, cx: &mut Context<Self>) {
        match open {
            Open::Settings => self.open_settings(),
            Open::Install => self.open_form(FormKind::InstallSkill, cx),
            Open::AddMcp => self.open_form(FormKind::AddMcp, cx),
            Open::Update => self.request_manage(ManageAction::Update, cx),
            Open::Remove => self.open_remove(cx),
            Open::Toggle => self.request_plugin_toggle(cx),
            Open::Link => self.open_picker(PickerAction::Link, cx),
            Open::Unlink => self.open_picker(PickerAction::Unlink, cx),
            Open::Check => self.start_manage(manage::check_request(), cx),
            Open::UpdateAll => self.start_manage(manage::update_all_request(), cx),
            Open::Switch(client) => {
                let request = match (self.selected_record(), self.snapshot.as_deref()) {
                    (Some(r), Some(snapshot)) => manage::toggle_request(r, snapshot, &client),
                    _ => None,
                };
                match request {
                    Some(request) => self.start_manage(request, cx),
                    None => self.show_toast(t("desktop.cannotManage"), Tone::Bad, cx),
                }
            }
        }
        cx.notify();
    }

    fn open_form(&mut self, kind: FormKind, cx: &mut Context<Self>) {
        let supported = match kind {
            FormKind::InstallSkill => manage::Tool::Skills,
            FormKind::AddMcp => manage::Tool::AddMcp,
        };
        let clients = manage::client_choices(self.snapshot.as_deref(), supported);
        let colors = input_colors(&self.theme);
        let placeholders: Vec<String> = match kind {
            FormKind::InstallSkill => vec![t("add.skillPlaceholder")],
            FormKind::AddMcp => vec![t("add.mcpPlaceholder"), t("add.namePlaceholder")],
        };
        let prefill = self.prefill.take();
        let inputs: Vec<Entity<TextInput>> = placeholders
            .into_iter()
            .enumerate()
            .map(|(i, placeholder)| {
                let value = if i == 0 { prefill.clone() } else { None };
                cx.new(|cx| {
                    let mut input = TextInput::new(placeholder, colors, cx);
                    if let Some(value) = value {
                        input.set_text(&value, cx);
                    }
                    input
                })
            })
            .collect();
        self.overlay = Overlay::Form(Form {
            kind,
            inputs,
            clients: clients.into_iter().map(|c| (c, true)).collect(),
            focus: 0,
            error: None,
            focus_pending: true,
        });
    }

    fn open_picker(&mut self, action: PickerAction, cx: &mut Context<Self>) {
        let (Some(r), Some(snapshot)) = (self.selected_record().cloned(), self.snapshot.clone())
        else {
            return;
        };
        let options = match action {
            PickerAction::Link => manage::link_targets(&r, &snapshot),
            PickerAction::Unlink => manage::unlink_sources(&r, &snapshot),
        };
        if options.is_empty() {
            let key = match action {
                PickerAction::Link => "desktop.noLinkTargets",
                PickerAction::Unlink => "desktop.noUnlink",
            };
            return self.show_toast(t(key), Tone::Bad, cx);
        }
        if options.len() == 1 {
            return self.pick(action, &r.id, &options[0], cx);
        }
        self.overlay = Overlay::Picker(Picker {
            action,
            record_id: r.id.clone(),
            name: r.name.clone(),
            options,
            selected: 0,
        });
    }

    fn pick(
        &mut self,
        action: PickerAction,
        record_id: &str,
        client: &str,
        cx: &mut Context<Self>,
    ) {
        let (Some(inv), Some(snapshot)) = (&self.inventory, &self.snapshot) else {
            return;
        };
        let Some(record) = inv.records.iter().find(|r| r.id == record_id) else {
            return;
        };
        let request = match action {
            PickerAction::Link => manage::link_request(record, snapshot, client),
            PickerAction::Unlink => manage::unlink_request(record, snapshot, client),
        };
        if let Some(request) = request {
            self.start_manage(request, cx);
        }
    }

    /// "Keep this one" on a Location row (`location_id`), or `S` for the
    /// selected record's own copy: `manage dedupe`, dry run first.
    fn keep_copy(&mut self, location_id: Option<&str>, cx: &mut Context<Self>) {
        let (Some(r), Some(snapshot)) = (self.selected_record().cloned(), self.snapshot.clone())
        else {
            return;
        };
        let request = match location_id {
            Some(id) => r
                .locations
                .iter()
                .find(|l| l.id == id)
                .and_then(|l| crate::dedupe::keep_request(&r, l, &snapshot)),
            None => crate::dedupe::keep_selected(&r, &snapshot),
        };
        match request {
            Some(request) => self.start_manage(request, cx),
            None => self.show_toast(t("desktop.cannotKeep"), Tone::Bad, cx),
        }
    }

    /// `u` / `D` on the selected record.
    fn request_manage(&mut self, action: ManageAction, cx: &mut Context<Self>) {
        let Some(r) = self.selected_record().cloned() else {
            return;
        };
        let request = if r.kind == Kind::Mcp && action == ManageAction::Remove {
            manage::mcp_remove_request(&r, &self.cwd)
        } else if r.kind == Kind::Plugin && action == ManageAction::Remove {
            // The agent's own uninstall; agents without one show steps instead.
            manage::plugin_request(&r, "remove").ok_or_else(|| {
                manage::plugin_steps(&r)
                    .map(|steps| steps.reason)
                    .unwrap_or_else(|| t("desktop.cannotManage"))
            })
        } else {
            manage::request(&r, action).ok_or_else(|| t("desktop.cannotManage"))
        };
        match request {
            Ok(request) => self.start_manage(request, cx),
            Err(message) => self.show_toast(message, Tone::Bad, cx),
        }
    }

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

    /// `T` on a plugin: disable it while it is on, enable it while it is off.
    fn request_plugin_toggle(&mut self, cx: &mut Context<Self>) {
        let Some(r) = self.selected_record().cloned() else {
            return;
        };
        if r.kind != Kind::Plugin {
            return;
        }
        match manage::plugin_toggle_request(&r) {
            Some(request) => self.start_manage(request, cx),
            None => {
                let message = manage::plugin_steps(&r)
                    .map(|steps| steps.reason)
                    .unwrap_or_else(|| t("desktop.cannotManage"));
                self.show_toast(message, Tone::Bad, cx);
            }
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

    /// Step 1 of every manage action: the dry run.
    fn start_manage(&mut self, request: ManageRequest, cx: &mut Context<Self>) {
        let job = runner::plan(self.cli.clone(), request.args.clone());
        self.overlay = Overlay::Manage(Flow {
            request,
            job,
            executing: false,
            settled: false,
            link_only: false,
        });
        self.ensure_ticking(cx);
        cx.notify();
    }

    /// Step 2, only after the user confirmed the plan.
    fn confirm_manage(&mut self, cx: &mut Context<Self>) {
        let cli = self.cli.clone();
        if let Overlay::Manage(flow) = &mut self.overlay {
            if let (false, Phase::Planned(plan)) = (flow.executing, flow.job.phase()) {
                // Links, config edits and dedupe run natively: no tool to find.
                flow.link_only = plan.native() || plan.dedupe.is_some();
                flow.job = runner::execute(cli, flow.request.args.clone());
                flow.executing = true;
                flow.settled = false;
            }
        }
        self.ensure_ticking(cx);
        cx.notify();
    }

    fn stop_manage(&mut self) {
        if let Overlay::Manage(flow) = &self.overlay {
            flow.job.stop();
        }
    }

    /// Settles a finished manage job: toast, and a rescan after `--yes`.
    fn poll_manage(&mut self, cx: &mut Context<Self>) {
        let Overlay::Manage(flow) = &mut self.overlay else {
            return;
        };
        if flow.settled {
            return;
        }
        let phase = flow.job.phase();
        let label = flow.request.label.clone();
        match phase {
            Phase::Planning | Phase::Running { .. } => {}
            Phase::Planned(_) | Phase::PlanFailed(_) => flow.settled = true,
            Phase::Finished(finish) => {
                flow.settled = true;
                let (key, tone) = match finish.status {
                    Status::Done => ("desktop.resultDone", Tone::Good),
                    Status::Partial if runner::is_check(&flow.request.args) => {
                        ("desktop.updates.partial", Tone::Normal)
                    }
                    Status::Partial => ("desktop.resultPartial", Tone::Bad),
                    Status::Failed => ("desktop.resultFailed", Tone::Bad),
                    Status::Cancelled if runner::is_check(&flow.request.args) => {
                        ("desktop.updates.cancelled", Tone::Normal)
                    }
                    Status::Cancelled => ("desktop.resultCancelled", Tone::Bad),
                };
                // The CLI caches each check and drops updated skills from
                // that cache; this run's own result wins if the cache could
                // not be written.
                if let Some(check) = finish.check.clone() {
                    self.updates = Some(check);
                }
                if let Some(cached) = crate::updates::load() {
                    let newer = self
                        .updates
                        .as_ref()
                        .is_none_or(|u| cached.checked_at >= u.checked_at);
                    if newer {
                        self.updates = Some(cached);
                    }
                }
                // The tool may have changed something even when it failed.
                self.rescan(cx);
                self.show_toast(tf(key, &[&label]), tone, cx);
            }
        }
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

    fn close_overlay(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Overlay::Manage(flow) = &self.overlay {
            if flow.executing && !flow.settled {
                // Running: closing would hide progress; Stop first.
                return;
            }
        }
        self.overlay = Overlay::None;
        window.focus(&self.focus);
        cx.notify();
    }

    // ------------------------------------------------------------- keyboard

    fn search_focused(&self, window: &Window, cx: &App) -> bool {
        self.search.focus_handle(cx).is_focused(window)
    }

    fn on_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let keystroke = &event.keystroke;
        let key = keystroke.key.as_str();
        let mods = &keystroke.modifiers;
        let primary = mods.control || mods.platform;
        if let Some(command) = zoom::command_for(key, primary) {
            self.zoom_by(command, cx);
            cx.stop_propagation();
            return;
        }
        if primary && key == "q" {
            cx.quit();
            return;
        }
        if self.welcome.is_some() {
            if self.welcome_key(event, window, cx) {
                cx.stop_propagation();
            }
            return;
        }
        if matches!(self.overlay, Overlay::Agent(_)) {
            // The agent popover closes on any key; only Esc stops there,
            // every other key still does its usual job.
            self.overlay = Overlay::None;
            cx.notify();
            if key == "escape" {
                cx.stop_propagation();
                return;
            }
        }
        if !matches!(self.overlay, Overlay::None) {
            let scrolls = !matches!(self.overlay, Overlay::Form(_) | Overlay::Picker(_));
            if self.overlay_key(event, window, cx) || (scrolls && self.scroll_sheet(key, cx)) {
                cx.stop_propagation();
            }
            return;
        }
        if self.search_focused(window, cx) {
            match key {
                "escape" => {
                    if self.filter.query.is_empty() {
                        window.focus(&self.focus);
                    } else {
                        self.set_query("", cx);
                    }
                }
                "enter" | "down" | "up" | "tab" => {
                    window.focus(&self.focus);
                    self.remember_browse_state();
                    if key == "down" {
                        self.select(self.selected + 1, cx);
                    }
                }
                _ => return,
            }
            cx.stop_propagation();
            cx.notify();
            return;
        }
        if primary && key == "f" {
            window.focus(&self.search.focus_handle(cx));
            cx.notify();
            return;
        }
        if primary || mods.alt {
            return;
        }
        // Printable keys by the character typed ("D", "?", ","), others by
        // name; the table in `keymap.rs` (also the shortcuts list) decides.
        let typed = keystroke
            .key_char
            .as_deref()
            .filter(|c| c.chars().count() == 1 && *c != " ");
        let name = match typed.unwrap_or(key) {
            "tab" if mods.shift => "shift-tab",
            other => other,
        };
        if self.plugin_tree_key(name, cx) {
            cx.notify();
            return;
        }
        let Some(command) = keymap::command_for(name) else {
            return;
        };
        self.run_command(command, window, cx);
        cx.notify();
    }

    fn run_command(&mut self, command: Command, window: &mut Window, cx: &mut Context<Self>) {
        match command {
            Command::Down => self.select(self.selected + 1, cx),
            Command::Up => self.select(self.selected.saturating_sub(1), cx),
            Command::PageDown => self.select(self.selected + 10, cx),
            Command::PageUp => self.select(self.selected.saturating_sub(10), cx),
            Command::First => self.select(0, cx),
            Command::Last => self.select(usize::MAX, cx),
            Command::NextKind => self.cycle_kind(1, cx),
            Command::PrevKind => self.cycle_kind(-1, cx),
            Command::NextOwner => self.cycle_owner(1, cx),
            Command::PrevOwner => self.cycle_owner(-1, cx),
            Command::Rescan => self.rescan(cx),
            Command::Search => window.focus(&self.search.focus_handle(cx)),
            Command::ClearFilters => self.clear_filters(cx),
            Command::ClearSearch => self.set_query("", cx),
            Command::CopyPath => self.copy_path(cx),
            Command::OpenFolder => self.open_path(false, cx),
            Command::OpenFile => self.open_path(true, cx),
            Command::JumpToPlugin => {
                if let Some(id) = self
                    .selected_record()
                    .and_then(|r| self.plugin_of(r))
                    .map(|p| p.id.clone())
                {
                    self.jump_to(&id, cx);
                }
            }
            Command::Actions => self.toggle_menu(cx),
            Command::Update => self.request_manage(ManageAction::Update, cx),
            Command::Remove => self.open_remove(cx),
            Command::TogglePlugin => self.request_plugin_toggle(cx),
            Command::Link => self.open_picker(PickerAction::Link, cx),
            Command::Unlink => self.open_picker(PickerAction::Unlink, cx),
            Command::KeepCopy => self.keep_copy(None, cx),
            Command::AddSkill => self.open_form(FormKind::InstallSkill, cx),
            Command::AddMcp => self.open_form(FormKind::AddMcp, cx),
            Command::Check => self.start_manage(manage::check_request(), cx),
            Command::UpdateAll => self.start_manage(manage::update_all_request(), cx),
            Command::Settings => self.open_settings(),
            Command::Shortcuts => self.open_shortcuts(false, cx),
            Command::Escape => {
                if self.job.is_some() && self.inventory.is_none() {
                    self.cancel_scan();
                } else if !self.filter.query.is_empty() || self.filter.client.is_some() {
                    self.clear_filters(cx);
                } else {
                    window.remove_window();
                }
            }
        }
    }

    // ------------------------------------------------------------ rendering

    fn logo(&self, client: &str, size: f32) -> AnyElement {
        match logos::source(client, !self.theme.dark) {
            Some(source) => img(source).size(r(size)).flex_none().into_any_element(),
            None => div()
                .size(r(size))
                .flex_none()
                .rounded(self.theme.round(3.))
                .bg(self.theme.fg(0.2))
                .into_any_element(),
        }
    }

    /// A bordered text button (the plugin's `Button { bordered: true }`).
    fn button(
        &self,
        id: impl Into<SharedString>,
        label: String,
        on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> gpui::Stateful<gpui::Div> {
        let th = self.theme;
        div()
            .id(id.into())
            .flex()
            .flex_none()
            .items_center()
            .gap(r(6.))
            .h(r(28.))
            .px(r(11.))
            .border_1()
            .border_color(th.fg(0.3))
            .rounded(th.round(2.))
            .text_size(r(12.5))
            .cursor_pointer()
            .hover(|s| s.bg(th.fg(0.07)).border_color(th.fg(0.6)))
            .on_click(on_click)
            .child(label)
    }

    fn header(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement {
        let th = self.theme;
        let scanning = self.job.is_some();
        let focused = self.search_focused(window, cx);
        div()
            .flex()
            .items_center()
            .gap(r(12.))
            .child(
                div()
                    .flex()
                    .gap(r(8.))
                    .items_center()
                    .flex_none()
                    .child(if th.cards {
                        img(logos::brand())
                            .size(r(22.))
                            .flex_none()
                            .into_any_element()
                    } else {
                        div().text_color(th.accent).child("◒").into_any_element()
                    })
                    .child(
                        div()
                            .text_size(r(17.))
                            .font_weight(th.strong)
                            .child("Loadglass"),
                    ),
            )
            .child(
                div()
                    .id("search")
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .gap(r(8.))
                    .h(r(38.))
                    .px(r(12.))
                    .border_1()
                    .border_color(if focused { th.accent } else { th.fg(0.15) })
                    .bg(if th.cards { th.panel } else { th.fg(0.03) })
                    .when(th.cards, |d| d.rounded(th.round(3.)))
                    .text_size(r(13.))
                    .cursor_text()
                    .child(div().text_color(th.fg(0.45)).child("⌕"))
                    .child(self.search.clone())
                    .when(!self.filter.query.is_empty(), |d| {
                        d.child(
                            div()
                                .id("search-clear")
                                .flex_none()
                                .px(r(4.))
                                .text_color(th.fg(0.5))
                                .cursor_pointer()
                                .hover(|s| s.text_color(th.foreground))
                                .on_click(
                                    cx.listener(|this, _: &ClickEvent, _, cx| {
                                        this.set_query("", cx)
                                    }),
                                )
                                .child("✕"),
                        )
                    }),
            )
            .child(
                self.button(
                    "add",
                    format!("+ {}", t("header.add")),
                    cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.open_form(FormKind::InstallSkill, cx);
                        cx.notify();
                    }),
                )
                .h(r(34.)),
            )
            .child({
                let label = if scanning {
                    t("header.cancel")
                } else {
                    t("header.rescan")
                };
                self.button(
                    "rescan",
                    String::new(),
                    cx.listener(|this, _: &ClickEvent, _, cx| {
                        if this.job.is_some() {
                            this.cancel_scan();
                        } else {
                            this.rescan(cx);
                        }
                        cx.notify();
                    }),
                )
                .h(r(34.))
                .when(scanning, |d| {
                    d.child(div().text_color(th.accent).child(self.spinner()))
                })
                .child(label)
            })
            .child(
                div()
                    .id("settings")
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_center()
                    .size(r(34.))
                    .border_1()
                    .border_color(th.fg(0.3))
                    .rounded(th.round(2.))
                    .text_size(r(15.))
                    .cursor_pointer()
                    .hover(|s| s.bg(th.fg(0.07)).border_color(th.fg(0.6)))
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.open_settings();
                        cx.notify();
                    }))
                    .child("⚙"),
            )
    }

    fn tab(
        &self,
        id: SharedString,
        label: String,
        count: usize,
        selected: bool,
        enabled: bool,
        on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> AnyElement {
        let th = self.theme;
        let dim = if enabled { 1.0 } else { 0.35 };
        let zero = count == 0 && !selected;
        div()
            .id(id)
            .flex()
            .flex_col()
            .px(r(10.))
            .pt(r(6.))
            .rounded(th.round(2.))
            .cursor_pointer()
            .when(selected, |d| d.bg(th.surface))
            .hover(|s| s.bg(th.fg(0.05)))
            .on_click(on_click)
            .child(
                div()
                    .flex()
                    .items_baseline()
                    .gap(r(6.))
                    .text_size(r(14.))
                    .text_color(th.fg(if selected {
                        1.0
                    } else if zero {
                        0.4
                    } else {
                        0.85
                    } * dim))
                    .when(selected, |d| d.font_weight(th.strong))
                    .child(label)
                    .child(
                        div()
                            .text_size(r(11.))
                            .text_color(if selected {
                                th.accent
                            } else {
                                th.fg(0.45 * dim)
                            })
                            .when(self.inventory.is_some(), |d| d.child(count.to_string()))
                            .when(self.inventory.is_none(), |d| {
                                d.child(
                                    widgets::skeleton_bar(&th, r(14.).into(), 9.).rounded_full(),
                                )
                            }),
                    ),
            )
            .child(
                div()
                    .mt(r(4.))
                    .h(r(2.))
                    .rounded(th.round(1.))
                    .when(selected, |d| d.bg(th.accent)),
            )
            .into_any_element()
    }

    fn tabs(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let (kinds, owners) = self
            .inventory
            .as_ref()
            .map(|inv| inv.counts(&self.filter))
            .unwrap_or_default();
        let owner_enabled = self.filter.kind.has_owner();
        let mut left = div().flex().gap(r(4.));
        for kind in Kind::ALL {
            left = left.child(self.tab(
                format!("kind-{kind:?}").into(),
                kind.tab_label(),
                kinds.get(&kind).copied().unwrap_or(0),
                self.filter.kind == kind,
                true,
                cx.listener(move |this, _: &ClickEvent, _, cx| this.set_kind(kind, cx)),
            ));
        }
        let mut right = div().flex().flex_wrap().gap(r(4.));
        for owner in self.owner_tabs() {
            let count = if owner_enabled {
                owners.get(&owner).copied().unwrap_or(0)
            } else if owner == Owner::All {
                owners.get(&Owner::All).copied().unwrap_or(0)
            } else {
                0
            };
            right = right.child(self.tab(
                format!("owner-{owner:?}").into(),
                owner.tab_label(),
                count,
                if owner_enabled {
                    self.filter.owner == owner
                } else {
                    owner == Owner::All
                },
                owner_enabled,
                cx.listener(move |this, _: &ClickEvent, _, cx| {
                    if this.filter.kind.has_owner() {
                        this.set_owner(owner, cx)
                    }
                }),
            ));
        }
        // The kinds keep their width; the owner groups wrap to a second
        // line, right-aligned, when the window is narrow.
        div()
            .flex()
            .justify_between()
            .items_end()
            .gap(r(8.))
            .child(left.flex_none())
            .child(right.flex_1().min_w_0().justify_end())
    }

    /// The agent filter: "All agents" as text, then one icon per agent
    /// (20 px in a 32 px target, 8 px apart) with its name as a tooltip.
    /// The row keeps one height and scrolls sideways instead of wrapping.
    fn client_chips(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let th = self.theme;
        let clients = self
            .inventory
            .as_ref()
            .map(|i| i.clients.clone())
            .unwrap_or_default();
        let all_selected = self.filter.client.is_none();
        let underline = |selected: bool| {
            div()
                .absolute()
                .bottom_0()
                .left(r(6.))
                .right(r(6.))
                .h(r(2.))
                .rounded(th.round(1.))
                .when(selected, |d| d.bg(th.accent))
        };
        let mut row = div()
            .id("client-row")
            .h(r(36.))
            .flex()
            .flex_none()
            .items_center()
            .gap(r(8.))
            .overflow_x_scroll()
            .text_size(r(12.5))
            .child(
                div()
                    .id("client-all")
                    .relative()
                    .h(r(32.))
                    .px(r(10.))
                    .flex()
                    .flex_none()
                    .items_center()
                    .rounded(th.round(3.))
                    .cursor_pointer()
                    .when(all_selected, |d| d.bg(th.surface))
                    .hover(|s| s.bg(th.fg(0.05)))
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.set_client(None, cx)))
                    .child(
                        div()
                            .text_color(th.fg(if all_selected { 1.0 } else { 0.75 }))
                            .when(all_selected, |d| d.font_weight(th.strong))
                            .child(t("filter.allClients")),
                    )
                    .child(underline(all_selected)),
            );
        if self.inventory.is_none() && self.job.is_some() {
            // First scan: placeholders where the agents will be.
            let dots = div().flex().gap(r(20.)).pl(r(6.)).children((0..5).map(|_| {
                widgets::skeleton_bar(&th, r(20.).into(), 20.)
                    .rounded_full()
                    .into_any_element()
            }));
            return row.child(widgets::shimmer("client-skeleton", dots));
        }
        for client in clients {
            let selected = self.filter.client.as_deref() == Some(client.as_str());
            let value = client.clone();
            row = row.child(
                self.agent_icon(format!("client-{client}"), &client, 20., false, None)
                    .relative()
                    .size(r(32.))
                    .rounded_full()
                    .cursor_pointer()
                    .when(selected, |d| {
                        d.bg(Hsla {
                            a: 0.16,
                            ..th.accent
                        })
                    })
                    .hover(|s| s.bg(th.fg(0.07)))
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        let next = if this.filter.client.as_deref() == Some(value.as_str()) {
                            None
                        } else {
                            Some(value.clone())
                        };
                        this.set_client(next, cx)
                    }))
                    .child(underline(selected)),
            );
        }
        // The selected agent's name, since its icon alone is not enough.
        if let Some(client) = &self.filter.client {
            row = row.child(
                div()
                    .flex_none()
                    .pl(r(4.))
                    .font_weight(th.strong)
                    .child(widgets::agent_name(client)),
            );
        }
        row
    }

    fn row_subtitle(inv: &Inventory, r: &Record) -> String {
        let base = match r.kind {
            Kind::Plugin => {
                let mut parts = crate::model::plugin_parts(r);
                if !r.marketplace_name.is_empty() {
                    parts.push(r.marketplace_name.clone());
                }
                let head = parts.join(" · ");
                match (head.is_empty(), r.summary.is_empty()) {
                    (true, _) => r.summary.clone(),
                    (false, true) => head,
                    (false, false) => format!("{head} — {}", r.summary),
                }
            }
            Kind::Mcp => format!(
                "{} · {}",
                r.transport,
                if r.endpoint.is_empty() {
                    inv.short_path(&r.path)
                } else {
                    inv.short_path(&r.endpoint)
                }
            ),
            _ => {
                let text = r.summary.split_whitespace().collect::<Vec<_>>().join(" ");
                if r.kind == Kind::Skill && r.drift != "none" && r.copy_count > 1 {
                    format!("{} — {text}", copy_root(&inv.short_path(&r.path)))
                } else if text.is_empty() {
                    inv.short_path(&r.path)
                } else {
                    text
                }
            }
        };
        if r.disambiguator.is_empty() {
            base
        } else {
            format!("{} · {base}", r.disambiguator)
        }
    }

    fn list(&self, cx: &mut Context<Self>) -> AnyElement {
        if self.inventory.is_none() && self.job.is_some() {
            return self.list_skeleton();
        }
        if self.inventory.is_none() || self.rows.is_empty() {
            return self.empty_state(cx).into_any_element();
        }
        list(
            self.list_state.clone(),
            cx.processor(|this, position: usize, _, cx| this.render_row(position, cx)),
        )
        .size_full()
        .into_any_element()
    }

    /// One list row, with its section header when the section changes.
    fn render_row(&mut self, position: usize, cx: &mut Context<Self>) -> AnyElement {
        let th = self.theme;
        let (Some(inv), Some(row)) = (&self.inventory, self.rows.get(position)) else {
            return div().into_any_element();
        };
        let last_section = if position == 0 {
            ""
        } else {
            self.rows[position - 1].section.as_str()
        };
        let rec = &inv.records[row.index];
        let selected = position == self.selected;
        let child = row.depth > 0;
        // A plugin in the Plugins tab opens to show what it brings.
        let plugin_row = !child
            && rec.kind == Kind::Plugin
            && self.filter.kind == Kind::Plugin
            && (rec.child_skills + rec.child_mcps > 0
                || !crate::model::plugin_extras(rec).is_empty());
        let open = plugin_row && self.expanded_plugins.contains(&rec.id);
        // Under the group's last row: what has no row of its own
        // (commands, agents, hooks).
        let group_end = if child {
            self.rows
                .get(position + 1)
                .is_none_or(|next| next.depth == 0)
        } else {
            open && self
                .rows
                .get(position + 1)
                .is_none_or(|next| next.depth == 0)
        };
        let extras = group_end
            .then(|| {
                let plugin = if child {
                    let parent = self.parent_row(position)?;
                    &inv.records[self.rows[parent].index]
                } else {
                    rec
                };
                let extras = crate::model::plugin_extras(plugin);
                (!extras.is_empty()).then(|| extras.join(" · "))
            })
            .flatten();
        let indent = if child { 34. } else { 0. };
        let header = (!row.section.is_empty() && row.section != last_section).then(|| {
            div()
                .pt(r(if position == 0 { 6. } else { 18. }))
                .pb(r(6.))
                .px(r(12.))
                .text_size(r(11.5))
                .font_weight(th.strong)
                .text_color(th.fg(0.5))
                .child(row.section.to_uppercase())
                .into_any_element()
        });
        // Per-client view: dim what the filtered client does not load.
        let effective = self.effective_of(rec);
        let loaded = match effective {
            None => true,
            Some(Some(e)) => e.status == "effective",
            Some(None) => false,
        };
        let dot_color = match rec.kind {
            Kind::Issue if rec.status == "error" => th.urgent,
            Kind::Issue => th.warning,
            _ if rec.is_active() && loaded => th.accent,
            _ => th.fg(0.55),
        };
        let badge = match (rec.kind, effective) {
            (Kind::Issue, _) => {
                let label = i18n::t(&format!("badge.{}", rec.status));
                if label.starts_with("badge.") {
                    rec.status.clone()
                } else {
                    label
                }
            }
            (_, Some(Some(e))) if e.status == "shadowed" => t("badge.shadowed"),
            (_, Some(Some(e))) if e.status == "disabled" => t("badge.disabled"),
            (_, Some(Some(e))) if e.status == "inactive" => t("badge.notLoaded"),
            (_, Some(None)) => t("badge.notLoaded"),
            _ if rec.state == "disabled" => t("desktop.status.off"),
            _ if rec.state == "inactive" && self.filter.owner != Owner::Inactive => {
                t("badge.inactive")
            }
            _ => String::new(),
        };
        let badge_tone = match rec.kind {
            Kind::Issue if rec.status == "error" => widgets::Tone::Bad,
            Kind::Issue => widgets::Tone::Warn,
            _ => widgets::Tone::Muted,
        };
        let update = !child && self.has_update(rec);
        // Identical copies are not news; only copies that differ get a badge.
        let copies = (rec.copy_count > 1 && rec.drift != "none")
            .then(|| tn("desktop.copies.row", rec.copy_count, &[]));
        let mut logos = div().flex().gap(r(6.)).items_center().flex_none();
        // Agents that have it off while others load it: faded, "Off in X".
        let off = self
            .snapshot
            .as_deref()
            .map(|snapshot| manage::off_clients(rec, snapshot))
            .unwrap_or_default();
        // A plugin's contents load with it: its row shows the agents once.
        let identities = if child {
            Vec::new()
        } else {
            inv.identities(rec)
        };
        for client in identities.iter().take(6) {
            let is_off = off.iter().any(|c| c == client);
            logos = logos.child(self.agent_icon(
                SharedString::from(format!("row-{position}-{client}")),
                client,
                16.,
                is_off,
                is_off.then(|| t("desktop.agent.off")),
            ));
        }
        // The section header travels inside the row's container, so the
        // virtualized list measures them together.
        div()
            .w_full()
            .pb(r(2.))
            .flex()
            .flex_col()
            .children(header)
            .child(
                div()
                    .id(SharedString::from(format!("row-{position}")))
                    .flex()
                    .gap(r(10.))
                    .w_full()
                    .px(th.space(12.))
                    .py(th.space(7.))
                    .border_l_2()
                    .border_color(if selected && !th.cards {
                        th.accent
                    } else {
                        gpui::transparent_black()
                    })
                    .when(th.cards, |d| d.rounded(th.round(3.)))
                    .when(selected, |d| d.bg(th.selection))
                    .when(!loaded, |d| d.opacity(0.5))
                    .hover(|s| s.bg(th.fg(0.04)))
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, event: &ClickEvent, _, cx| {
                        if plugin_row {
                            this.set_plugin_open(position, None, cx);
                        } else {
                            this.select(position, cx);
                            if event.click_count() >= 2 {
                                this.open_path(false, cx);
                            }
                        }
                    }))
                    .on_mouse_down(
                        gpui::MouseButton::Right,
                        cx.listener(move |this, event: &gpui::MouseDownEvent, window, cx| {
                            this.open_menu_at(position, event.position, window, cx);
                            cx.stop_propagation();
                        }),
                    )
                    .when(child, |d| d.pl(th.space(12.) + r(indent)))
                    .when(plugin_row, |d| {
                        d.child(
                            div()
                                .w(r(12.))
                                .flex_none()
                                .pt(r(2.))
                                .text_size(r(10.))
                                .text_color(th.fg(0.55))
                                .child(if open { "▼" } else { "▶" }),
                        )
                    })
                    .child(
                        div()
                            .pt(r(1.))
                            .text_size(r(11.))
                            .text_color(dot_color)
                            .child(if rec.is_active() && loaded {
                                "●"
                            } else {
                                "○"
                            }),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .overflow_hidden()
                            .flex()
                            .flex_col()
                            .gap(r(2.))
                            .child(
                                div()
                                    .w_full()
                                    .flex()
                                    .gap(r(10.))
                                    .items_center()
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .overflow_hidden()
                                            .line_clamp(1)
                                            .text_ellipsis()
                                            .text_size(r(13.5))
                                            .child(rec.name.clone()),
                                    )
                                    .when(rec.has_secret_risk, |d| {
                                        d.child(widgets::badge(
                                            &th,
                                            widgets::Tone::Warn,
                                            t("badge.secret"),
                                        ))
                                    })
                                    .when(!badge.is_empty(), |d| {
                                        d.child(widgets::badge(&th, badge_tone, badge))
                                    })
                                    .when(update, |d| {
                                        d.child(widgets::badge(
                                            &th,
                                            widgets::Tone::Update,
                                            t("manage.update"),
                                        ))
                                    })
                                    .when_some(copies, |d, copies| {
                                        d.child(widgets::badge(&th, widgets::Tone::Warn, copies))
                                    })
                                    .child(logos),
                            )
                            .child(
                                div()
                                    .w_full()
                                    .overflow_hidden()
                                    .line_clamp(1)
                                    .text_ellipsis()
                                    .text_size(r(12.))
                                    .text_color(th.fg(0.55))
                                    .child(if child {
                                        format!(
                                            "{} · {}",
                                            rec.kind.label(),
                                            Self::row_subtitle(inv, rec)
                                        )
                                    } else {
                                        Self::row_subtitle(inv, rec)
                                    }),
                            ),
                    ),
            )
            .when_some(extras, |d, extras| {
                d.child(
                    div()
                        .w_full()
                        .pl(th.space(12.) + r(54.))
                        .pr(th.space(12.))
                        .pt(r(2.))
                        .pb(r(6.))
                        .overflow_hidden()
                        .line_clamp(1)
                        .text_ellipsis()
                        .text_size(r(12.))
                        .text_color(th.fg(0.5))
                        .child(extras),
                )
            })
            .into_any_element()
    }

    fn empty_state(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let th = self.theme;
        let scanning = self.inventory.is_none() && self.job.is_some();
        let mut actions: Vec<AnyElement> = Vec::new();
        let (glyph, tone, title, hint): (String, Hsla, String, String) = if scanning {
            (
                self.spinner().into(),
                th.accent,
                t("empty.scanning"),
                self.progress_text(),
            )
        } else if let (None, Some(error)) = (&self.inventory, &self.last_error) {
            actions.push(
                self.button(
                    "retry",
                    t("header.rescan"),
                    cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.rescan(cx);
                        cx.notify();
                    }),
                )
                .into_any_element(),
            );
            ("!".into(), th.urgent, t("empty.failed"), error.clone())
        } else if self.filter.kind == Kind::Issue
            && self.filter.query.is_empty()
            && self.filter.client.is_none()
        {
            (
                "✓".into(),
                th.ok,
                t("empty.noIssues"),
                t("empty.noIssuesHint"),
            )
        } else {
            let query = self.filter.query.trim().to_string();
            let client = self.filter.client.as_deref().map(client_label);
            let mut lines = Vec::new();
            if let Some(inv) = &self.inventory {
                if let Some(client_label) = &client {
                    let without = Filter {
                        client: None,
                        ..self.filter.clone()
                    };
                    let hidden = inv.visible(&without).len();
                    if hidden > 0 {
                        lines.push(tn("empty.hiddenByFilters", hidden, &[client_label]));
                    }
                }
                let elsewhere = inv.search_elsewhere(&self.filter);
                if !query.is_empty() && !elsewhere.is_empty() {
                    lines.push(tf("empty.matchesElsewhere", &[&elsewhere]));
                }
            }
            if lines.is_empty() {
                lines.push(if self.filter.kind.has_owner() {
                    t("empty.switchOwner")
                } else {
                    t("empty.switchKind")
                });
            }
            if self.filter.client.is_some() {
                actions.push(
                    self.button(
                        "clear-filters",
                        t("empty.clearFilters"),
                        cx.listener(|this, _: &ClickEvent, _, cx| this.clear_filters(cx)),
                    )
                    .into_any_element(),
                );
            } else if !query.is_empty() {
                actions.push(
                    self.button(
                        "clear-search",
                        t("empty.clearSearch"),
                        cx.listener(|this, _: &ClickEvent, _, cx| this.set_query("", cx)),
                    )
                    .into_any_element(),
                );
            }
            let title = match (&client, query.is_empty()) {
                (None, true) => t("empty.nothing"),
                (Some(c), true) => tf("empty.nothingFiltered", &[c]),
                (None, false) => tf("empty.noMatch", &[&query]),
                (Some(c), false) => tf("empty.noMatchFiltered", &[c, &query]),
            };
            ("∅".into(), th.accent, title, lines.join("\n"))
        };
        div()
            .size_full()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(r(10.))
            .child(div().text_size(r(22.)).text_color(tone).child(glyph))
            .child(div().text_size(r(15.)).child(title))
            .children(hint.lines().map(|line| {
                div()
                    .text_size(r(12.5))
                    .text_color(th.fg(0.55))
                    .child(line.to_string())
                    .into_any_element()
            }))
            .when(scanning, |d| d.child(self.progress_bar(320.)))
            .when(!actions.is_empty(), |d| {
                d.child(div().pt(r(6.)).flex().gap(r(8.)).children(actions))
            })
    }

    fn progress(&self) -> Option<scan::Progress> {
        self.job
            .as_ref()
            .and_then(|j| j.progress.lock().ok().map(|p| p.clone()))
    }

    /// "Finding sources…", then "Reading 12 of 40 sources".
    fn progress_text(&self) -> String {
        let Some(p) = self.progress() else {
            return format!("{}…", t("scan.finding"));
        };
        match (p.phase.as_str(), p.total) {
            ("discover", _) if p.completed == 0 => format!("{}…", t("scan.finding")),
            (_, 0) => format!("{}…", t("scan.reading")),
            _ => tf(
                "desktop.scan.sources",
                &[&p.completed.to_string(), &p.total.to_string()],
            ),
        }
    }

    /// Determinate once the scan knows how many sources there are; until
    /// then a segment slides along the track.
    fn progress_bar(&self, width: f32) -> AnyElement {
        let fraction = self
            .progress()
            .filter(|p| p.total > 0)
            .map(|p| p.completed as f32 / p.total as f32);
        match fraction {
            Some(fraction) => bar(&self.theme, width, fraction).into_any_element(),
            None => skeleton::indeterminate_bar(&self.theme, width),
        }
    }

    fn footer(&self) -> impl IntoElement {
        let th = self.theme;
        let mut left = div()
            .flex()
            .flex_1()
            .items_center()
            .gap(r(8.))
            .min_w_0()
            .overflow_hidden()
            .text_color(th.fg(0.55));
        if let Some(toast) = &self.toast {
            let color = match toast.tone {
                Tone::Normal => th.accent,
                Tone::Good => th.ok,
                Tone::Bad => th.urgent,
            };
            left = left.child(
                div()
                    .text_color(color)
                    .overflow_hidden()
                    .line_clamp(1)
                    .text_ellipsis()
                    .child(toast.text.clone()),
            );
        } else if self.job.is_some() {
            left = left
                .child(div().text_color(th.accent).child(self.spinner()))
                .child(
                    div()
                        .overflow_hidden()
                        .line_clamp(1)
                        .text_ellipsis()
                        .child(self.progress_text()),
                )
                .child(self.progress_bar(120.));
        } else if let Some(inv) = &self.inventory {
            let mut parts = vec![
                tf("footer.scannedAt", &[&self.scanned_at]),
                tn(
                    "footer.shown",
                    self.rows.iter().filter(|r| r.depth == 0).count(),
                    &[],
                ),
            ];
            let tokens = inv.always_on_tokens(&self.rows);
            if tokens > 0 {
                parts.push(tn("footer.alwaysLoaded", tokens as usize, &[]));
            }
            if let (Some((client, map)), true) = (
                &self.effective,
                matches!(self.filter.kind, Kind::Skill | Kind::Mcp),
            ) {
                let loads = self
                    .rows
                    .iter()
                    .filter(|row| {
                        let rec = &inv.records[row.index];
                        let ids = std::iter::once(rec.id.as_str())
                            .chain(rec.locations.iter().map(|l| l.id.as_str()));
                        effective::for_ids(map, ids).is_some_and(|e| e.status == "effective")
                    })
                    .count();
                parts.push(tn("filter.loads", loads, &[&client_label(client)]));
            }
            left = left.child(
                div()
                    .overflow_hidden()
                    .line_clamp(1)
                    .text_ellipsis()
                    .child(parts.join(" · ")),
            );
            if inv.status == "partial" {
                let issues = inv.records.iter().filter(|r| r.kind == Kind::Issue).count();
                left = left.child(div().flex_none().text_color(th.warning).child(format!(
                    "· {} ({})",
                    t("footer.partial"),
                    Kind::Issue.count(issues)
                )));
            }
        }
        if let (Some(error), true) = (&self.last_error, self.inventory.is_some()) {
            left = left.child(
                div()
                    .text_color(th.urgent)
                    .overflow_hidden()
                    .line_clamp(1)
                    .text_ellipsis()
                    .child(format!("· {error}")),
            );
        }
        let hints: Vec<(&str, String)> = vec![
            ("↑↓", t("hint.move")),
            ("←→", t("hint.kind")),
            ("o", t("hint.owner")),
            ("/", t("hint.search")),
            ("y", t("hint.copy")),
            ("e", t("hint.open")),
            ("a", t("hint.add")),
            (",", t("hint.settings")),
            ("r", t("hint.rescan")),
        ];
        let mut right = div().flex().flex_none().gap(r(14.)).text_color(th.fg(0.45));
        let hints = if self.hints() { hints } else { Vec::new() };
        for (key, label) in hints {
            right = right.child(
                div()
                    .flex()
                    .gap(r(5.))
                    .items_center()
                    .child(keycap(&th, key))
                    .child(label),
            );
        }
        div()
            .flex()
            .justify_between()
            .items_center()
            .gap(r(16.))
            .text_size(r(12.))
            .child(left)
            .child(right)
    }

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
        let issues_only = self.filter.kind == Kind::Issue && self.rows.is_empty();
        let first_scan = self.inventory.is_none() && self.job.is_some();
        let body: AnyElement = if issues_only || (self.inventory.is_none() && !first_scan) {
            div()
                .flex_1()
                .min_h_0()
                .child(self.list(cx))
                .into_any_element()
        } else {
            div()
                .flex_1()
                .min_h_0()
                .flex()
                .gap(r(18.))
                .child(
                    div()
                        .w(gpui::relative(0.48))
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
                        .children(self.updates_bar(cx))
                        .child(div().flex_1().min_h_0().child(self.list(cx))),
                )
                .when(!th.cards, |d| {
                    d.child(div().w(px(1.)).h_full().bg(th.fg(0.12)))
                })
                .child(div().flex_1().min_w_0().h_full().child(self.inspector(cx)))
                .into_any_element()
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
                    .pb(r(14.))
                    .child(div().flex_none().child(self.header(window, cx)))
                    .child(div().flex_none().child(self.tabs(cx)))
                    .child(div().flex_none().child(self.client_chips(cx)))
                    .child(body)
                    .children(self.version_notice(cx))
                    .child(div().flex_none().child(self.footer())),
            )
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
