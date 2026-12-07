//! The window: header, kind/owner/client tabs, the ownership-first list and
//! the inspector. Layout and wording follow the Omarchy plugin
//! (`apps/omarchy/Inventory*.qml`). Read-only: no manage actions here.

use crate::logos;
use crate::model::{
    self, Filter, Inventory, Kind, Owner, Record, Row, client_label, disable_sentence,
    owner_sentence, plugin_parts, remove_sentence, state_label,
};
use crate::scan::{self, Outcome, ScanJob};
use crate::theme::Theme;
use gpui::{
    AnyElement, App, ClickEvent, Context, FocusHandle, FontWeight, Hsla, KeyDownEvent,
    ListAlignment, ListState, SharedString, Window, div, img, list, prelude::*, px,
};
use std::time::{Duration, Instant};

const SPINNER: [&str; 10] = ["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"];
const TICK: Duration = Duration::from_millis(80);

pub struct Options {
    pub kind: Kind,
    pub owner: Owner,
    pub timing: bool,
    pub process_start: Instant,
}

pub struct InventoryApp {
    theme: Theme,
    font: SharedString,
    inventory: Option<Inventory>,
    filter: Filter,
    rows: Vec<Row>,
    selected: usize,
    job: Option<ScanJob>,
    last_error: Option<String>,
    scan_duration: Option<Duration>,
    scanned_at: String,
    searching: bool,
    focus: FocusHandle,
    list_state: ListState,
    timing: bool,
    process_start: Instant,
    first_frame: bool,
    populated_frame: Option<Instant>,
}

impl InventoryApp {
    pub fn new(options: Options, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        window.focus(&focus);
        // GPUI 0.2.2 does not apply `TitlebarOptions::title` on Wayland.
        window.set_window_title("Skills & MCP");
        let font = pick_font(&cx.text_system().all_font_names());
        let mut app = InventoryApp {
            theme: Theme::load(),
            font,
            inventory: None,
            filter: Filter {
                kind: options.kind,
                owner: options.owner,
                ..Default::default()
            },
            rows: Vec::new(),
            selected: 0,
            job: None,
            last_error: None,
            scan_duration: None,
            scanned_at: String::new(),
            searching: false,
            focus,
            list_state: ListState::new(0, ListAlignment::Top, px(400.)),
            timing: options.timing,
            process_start: options.process_start,
            first_frame: true,
            populated_frame: None,
        };
        app.rescan(cx);
        app
    }

    // ------------------------------------------------------------- scanning

    fn rescan(&mut self, cx: &mut Context<Self>) {
        if self.job.is_some() {
            return;
        }
        self.job = Some(scan::start());
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(TICK).await;
                let done = this.update(cx, |this, cx| {
                    cx.notify();
                    this.poll_scan()
                });
                if !matches!(done, Ok(false)) {
                    break;
                }
            }
        })
        .detach();
    }

    /// Picks up a finished scan; returns true once there is nothing to poll.
    fn poll_scan(&mut self) -> bool {
        let Some(job) = &self.job else { return true };
        let outcome = job.result.lock().ok().and_then(|mut slot| slot.take());
        let Some(outcome) = outcome else { return false };
        self.job = None;
        match outcome {
            Outcome::Done(snapshot, took) => {
                let previous = self.selected_record().map(|r| r.id.clone());
                self.inventory = Some(Inventory::from_snapshot(&snapshot));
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
            }
            Outcome::Failed(message) => self.last_error = Some(message),
        }
        true
    }

    // -------------------------------------------------------------- filters

    fn refresh_rows(&mut self, keep: Option<String>) {
        self.rows = self
            .inventory
            .as_ref()
            .map(|inv| inv.visible(&self.filter))
            .unwrap_or_default();
        let found = keep.and_then(|id| {
            let inv = self.inventory.as_ref()?;
            self.rows.iter().position(|r| inv.records[r.index].id == id)
        });
        self.selected = found.unwrap_or(0).min(self.rows.len().saturating_sub(1));
        self.list_state.reset(self.rows.len());
        self.list_state.scroll_to_reveal_item(self.selected);
    }

    fn selected_record(&self) -> Option<&Record> {
        let inv = self.inventory.as_ref()?;
        self.rows.get(self.selected).map(|r| &inv.records[r.index])
    }

    fn set_kind(&mut self, kind: Kind, cx: &mut Context<Self>) {
        self.filter.kind = kind;
        self.refresh_rows(None);
        cx.notify();
    }

    fn set_owner(&mut self, owner: Owner, cx: &mut Context<Self>) {
        self.filter.owner = owner;
        self.refresh_rows(None);
        cx.notify();
    }

    fn set_client(&mut self, client: Option<String>, cx: &mut Context<Self>) {
        self.filter.client = client;
        self.refresh_rows(None);
        cx.notify();
    }

    fn select(&mut self, index: usize, cx: &mut Context<Self>) {
        if self.rows.is_empty() {
            return;
        }
        self.selected = index.min(self.rows.len() - 1);
        self.list_state.scroll_to_reveal_item(self.selected);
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

    fn cycle_owner(&mut self, cx: &mut Context<Self>) {
        let tabs = self.owner_tabs();
        let i = tabs
            .iter()
            .position(|o| *o == self.filter.owner)
            .unwrap_or(0);
        self.set_owner(tabs[(i + 1) % tabs.len()], cx);
    }

    fn owner_tabs(&self) -> Vec<Owner> {
        let unknown = self
            .inventory
            .as_ref()
            .map(|inv| {
                inv.records
                    .iter()
                    .any(|r| r.kind == self.filter.kind && r.owner == Owner::Unknown)
            })
            .unwrap_or(false);
        Owner::TABS
            .iter()
            .copied()
            .filter(|o| *o != Owner::Unknown || unknown)
            .collect()
    }

    // ------------------------------------------------------------- keyboard

    fn on_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let key = event.keystroke.key.as_str();
        let mods = &event.keystroke.modifiers;
        if mods.control && key == "q" {
            cx.quit();
            return;
        }
        if self.searching {
            match key {
                "escape" => {
                    if self.filter.query.is_empty() {
                        self.searching = false;
                    }
                    self.filter.query.clear();
                }
                "enter" | "down" | "up" => self.searching = false,
                "backspace" => {
                    self.filter.query.pop();
                }
                _ if !mods.control && !mods.platform => {
                    if let Some(ch) = event.keystroke.key_char.as_deref() {
                        self.filter.query.push_str(ch);
                    }
                }
                _ => return,
            }
            self.refresh_rows(None);
            cx.notify();
            return;
        }
        match key {
            "j" | "down" => self.select(self.selected + 1, cx),
            "k" | "up" => self.select(self.selected.saturating_sub(1), cx),
            "home" | "g" => self.select(0, cx),
            "end" => self.select(usize::MAX, cx),
            "l" | "right" | "tab" => self.cycle_kind(1, cx),
            "h" | "left" => self.cycle_kind(-1, cx),
            "o" => self.cycle_owner(cx),
            "r" => {
                self.rescan(cx);
                cx.notify();
            }
            "/" => {
                self.searching = true;
                cx.notify();
            }
            "escape" => {
                if !self.filter.query.is_empty() || self.filter.client.is_some() {
                    self.filter.query.clear();
                    self.filter.client = None;
                    self.refresh_rows(None);
                    cx.notify();
                } else {
                    window.remove_window();
                }
            }
            "x" => self.set_client(None, cx),
            _ => {}
        }
    }

    // ------------------------------------------------------------ rendering

    fn spinner(&self) -> &'static str {
        let ms = self
            .job
            .as_ref()
            .map_or(0, |j| j.started.elapsed().as_millis());
        SPINNER[(ms / TICK.as_millis()) as usize % SPINNER.len()]
    }

    fn logo(&self, client: &str, size: f32) -> AnyElement {
        match logos::source(client) {
            Some(source) => img(source).size(px(size)).flex_none().into_any_element(),
            None => div()
                .size(px(size))
                .flex_none()
                .rounded(px(3.))
                .bg(self.theme.fg(0.2))
                .into_any_element(),
        }
    }

    fn header(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let t = self.theme;
        let query = self.filter.query.clone();
        let search_text: AnyElement = if query.is_empty() && !self.searching {
            div()
                .text_color(t.fg(0.4))
                .child("Search names, descriptions, paths…   /")
                .into_any_element()
        } else {
            div()
                .flex()
                .child(div().text_color(t.foreground).child(query))
                .when(self.searching, |d| {
                    d.child(div().w(px(2.)).h(px(16.)).bg(t.accent))
                })
                .into_any_element()
        };
        let scanning = self.job.is_some();
        div()
            .flex()
            .items_center()
            .gap(px(12.))
            .child(
                div()
                    .flex()
                    .gap(px(8.))
                    .items_center()
                    .flex_none()
                    .child(div().text_color(t.accent).child("✦"))
                    .child(
                        div()
                            .text_size(px(17.))
                            .font_weight(FontWeight::BOLD)
                            .child("Skills & MCP"),
                    ),
            )
            .child(
                div()
                    .id("search")
                    .flex_1()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .h(px(38.))
                    .px(px(12.))
                    .border_1()
                    .border_color(if self.searching { t.accent } else { t.fg(0.15) })
                    .bg(t.fg(0.03))
                    .text_size(px(13.))
                    .cursor_text()
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.searching = true;
                        cx.notify();
                    }))
                    .child(div().text_color(t.fg(0.45)).child("⌕"))
                    .child(search_text),
            )
            .child(
                div()
                    .id("rescan")
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .h(px(34.))
                    .px(px(12.))
                    .border_1()
                    .border_color(t.fg(0.35))
                    .text_size(px(13.))
                    .font_weight(FontWeight::MEDIUM)
                    .cursor_pointer()
                    .hover(|s| s.bg(t.fg(0.06)))
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.rescan(cx);
                        cx.notify();
                    }))
                    .when(scanning, |d| {
                        d.child(div().text_color(t.accent).child(self.spinner()))
                    })
                    .child(if scanning { "Scanning" } else { "Rescan" }),
            )
    }

    fn tab(
        &self,
        id: SharedString,
        label: &'static str,
        count: usize,
        selected: bool,
        enabled: bool,
        on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> AnyElement {
        let t = self.theme;
        let dim = if enabled { 1.0 } else { 0.35 };
        let zero = count == 0 && !selected;
        div()
            .id(id)
            .flex()
            .flex_col()
            .px(px(10.))
            .pt(px(6.))
            .rounded(px(2.))
            .cursor_pointer()
            .when(selected, |d| d.bg(t.surface))
            .hover(|s| s.bg(t.fg(0.05)))
            .on_click(on_click)
            .child(
                div()
                    .flex()
                    .items_baseline()
                    .gap(px(6.))
                    .text_size(px(14.))
                    .text_color(t.fg(if selected {
                        1.0
                    } else if zero {
                        0.4
                    } else {
                        0.85
                    } * dim))
                    .when(selected, |d| d.font_weight(FontWeight::BOLD))
                    .child(label)
                    .child(
                        div()
                            .text_size(px(11.))
                            .text_color(if selected { t.accent } else { t.fg(0.45 * dim) })
                            .child(count.to_string()),
                    ),
            )
            .child(
                div()
                    .mt(px(4.))
                    .h(px(2.))
                    .rounded(px(1.))
                    .when(selected, |d| d.bg(t.accent)),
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
        let mut left = div().flex().gap(px(4.));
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
        let mut right = div().flex().gap(px(4.));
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
                cx.listener(move |this, _: &ClickEvent, _, cx| this.set_owner(owner, cx)),
            ));
        }
        div()
            .flex()
            .justify_between()
            .items_end()
            .child(left)
            .child(right)
    }

    fn client_chips(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let t = self.theme;
        let clients = self
            .inventory
            .as_ref()
            .map(|i| i.clients.clone())
            .unwrap_or_default();
        let show_labels = clients.len() <= 10;
        let chip = |id: SharedString, selected: bool| {
            div()
                .id(id)
                .flex()
                .flex_col()
                .px(px(8.))
                .pt(px(5.))
                .rounded(px(2.))
                .cursor_pointer()
                .when(selected, |d| d.bg(t.surface))
                .hover(|s| s.bg(t.fg(0.05)))
        };
        let underline = |selected: bool| {
            div()
                .mt(px(4.))
                .h(px(2.))
                .when(selected, |d| d.bg(t.accent))
        };
        let all_selected = self.filter.client.is_none();
        let mut row = div()
            .flex()
            .flex_wrap()
            .gap(px(4.))
            .text_size(px(12.5))
            .child(
                chip("client-all".into(), all_selected)
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.set_client(None, cx)))
                    .child(
                        div()
                            .text_color(t.fg(if all_selected { 1.0 } else { 0.8 }))
                            .when(all_selected, |d| d.font_weight(FontWeight::BOLD))
                            .child("All clients"),
                    )
                    .child(underline(all_selected)),
            );
        for client in clients {
            let selected = self.filter.client.as_deref() == Some(client.as_str());
            let value = client.clone();
            row = row.child(
                chip(format!("client-{client}").into(), selected)
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        let next = if this.filter.client.as_deref() == Some(value.as_str()) {
                            None
                        } else {
                            Some(value.clone())
                        };
                        this.set_client(next, cx)
                    }))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(7.))
                            .child(self.logo(&client, 15.))
                            .when(show_labels, |d| {
                                d.child(
                                    div()
                                        .text_color(t.fg(if selected { 1.0 } else { 0.8 }))
                                        .when(selected, |d| d.font_weight(FontWeight::BOLD))
                                        .child(client_label(&client)),
                                )
                            }),
                    )
                    .child(underline(selected)),
            );
        }
        row
    }

    fn row_subtitle(inv: &Inventory, r: &Record) -> String {
        let base = match r.kind {
            Kind::Plugin => {
                let mut parts = plugin_parts(r);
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
        if self.inventory.is_none() || self.rows.is_empty() {
            return self.empty_state().into_any_element();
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
        let t = self.theme;
        let (Some(inv), Some(row)) = (&self.inventory, self.rows.get(position)) else {
            return div().into_any_element();
        };
        let last_section = if position == 0 {
            ""
        } else {
            self.rows[position - 1].section.as_str()
        };
        {
            let r = &inv.records[row.index];
            let selected = position == self.selected;
            let mut header: Option<AnyElement> = None;
            if !row.section.is_empty() && row.section != last_section {
                header = Some(
                    div()
                        .pt(px(if position == 0 { 6. } else { 18. }))
                        .pb(px(6.))
                        .px(px(12.))
                        .text_size(px(11.5))
                        .font_weight(FontWeight::BOLD)
                        .text_color(t.fg(0.5))
                        .child(row.section.to_uppercase())
                        .into_any_element(),
                );
            }
            let dot_color = match r.kind {
                Kind::Issue if r.status == "error" => t.urgent,
                Kind::Issue => t.warning,
                _ if r.is_active() => t.accent,
                _ => t.fg(0.55),
            };
            let badge = match r.kind {
                Kind::Issue => r.status.clone(),
                _ if r.state == "disabled" => "disabled".into(),
                _ if r.state == "inactive" && self.filter.owner != Owner::Inactive => {
                    "inactive".into()
                }
                _ => String::new(),
            };
            let count = r.copy_count.max(r.locations.len());
            let copies = if count >= 2 {
                format!(
                    "×{count}{}",
                    if r.copy_count > 1 && r.drift != "none" {
                        " ≠"
                    } else {
                        ""
                    }
                )
            } else {
                String::new()
            };
            let mut logos = div().flex().gap(px(6.)).items_center().flex_none();
            for client in inv.identities(r).iter().take(6) {
                logos = logos.child(self.logo(client, 15.));
            }
            // The section header travels inside the row's container, so the
            // virtualized list measures them together.
            let item =
                div()
                    .w_full()
                    .pb(px(2.))
                    .flex()
                    .flex_col()
                    .children(header)
                    .child(
                        div()
                            .id(SharedString::from(format!("row-{position}")))
                            .flex()
                            .gap(px(10.))
                            .w_full()
                            .px(px(12.))
                            .py(px(7.))
                            .border_l_2()
                            .border_color(if selected {
                                t.accent
                            } else {
                                gpui::transparent_black()
                            })
                            .when(selected, |d| d.bg(t.selection))
                            .hover(|s| s.bg(t.fg(0.04)))
                            .cursor_pointer()
                            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                                this.select(position, cx)
                            }))
                            .child(
                                div()
                                    .pt(px(1.))
                                    .text_size(px(11.))
                                    .text_color(dot_color)
                                    .child(if r.is_active() { "●" } else { "○" }),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .overflow_hidden()
                                    .flex()
                                    .flex_col()
                                    .gap(px(2.))
                                    .child(
                                        div()
                                            .w_full()
                                            .flex()
                                            .gap(px(10.))
                                            .items_center()
                                            .child(
                                                div()
                                                    .flex_1()
                                                    .min_w_0()
                                                    .overflow_hidden()
                                                    .line_clamp(1)
                                                    .text_ellipsis()
                                                    .text_size(px(13.5))
                                                    .child(r.name.clone()),
                                            )
                                            .when(r.has_secret_risk, |d| {
                                                d.child(
                                                    div()
                                                        .flex_none()
                                                        .text_size(px(12.))
                                                        .text_color(t.warning)
                                                        .child("⚠ secret"),
                                                )
                                            })
                                            .when(!badge.is_empty(), |d| {
                                                d.child(
                                                    div()
                                                        .flex_none()
                                                        .text_size(px(12.))
                                                        .text_color(t.fg(0.55))
                                                        .child(badge),
                                                )
                                            })
                                            .when(!copies.is_empty(), |d| {
                                                d.child(
                                                    div()
                                                        .flex_none()
                                                        .text_size(px(12.))
                                                        .text_color(t.fg(0.45))
                                                        .child(copies),
                                                )
                                            })
                                            .child(logos),
                                    )
                                    .child(
                                        div()
                                            .w_full()
                                            .overflow_hidden()
                                            .line_clamp(1)
                                            .text_ellipsis()
                                            .text_size(px(12.))
                                            .text_color(t.fg(0.55))
                                            .child(Self::row_subtitle(inv, r)),
                                    ),
                            ),
                    );
            item.into_any_element()
        }
    }

    fn empty_state(&self) -> impl IntoElement {
        let t = self.theme;
        let (glyph, tone, title, hint): (String, Hsla, String, String) =
            if self.inventory.is_none() && self.job.is_some() {
                (
                    self.spinner().into(),
                    t.accent,
                    "Scanning your skills, MCP servers, and plugins…".into(),
                    self.progress_text(),
                )
            } else if let (None, Some(error)) = (&self.inventory, &self.last_error) {
                (
                    "!".into(),
                    t.urgent,
                    "The scan failed.".into(),
                    format!("{error}\nPress r to try again."),
                )
            } else if self.filter.kind == Kind::Issue
                && self.filter.query.is_empty()
                && self.filter.client.is_none()
            {
                (
                    "✓".into(),
                    t.ok,
                    "No issues.".into(),
                    "Every config the last scan read parsed cleanly.".into(),
                )
            } else {
                let query = self.filter.query.trim().to_string();
                let mut lines = Vec::new();
                if let Some(client) = &self.filter.client {
                    lines.push(format!(
                        "Filtered to {} · x clears the client filter",
                        client_label(client)
                    ));
                }
                let elsewhere = self
                    .inventory
                    .as_ref()
                    .map(|i| i.search_elsewhere(&self.filter))
                    .unwrap_or_default();
                if !query.is_empty() && !elsewhere.is_empty() {
                    lines.push(format!(
                        "Matches elsewhere: {elsewhere} · ←→ switches kind, o owner group"
                    ));
                }
                if !query.is_empty() && lines.is_empty() {
                    lines.push("Esc clears the search.".into());
                }
                if lines.is_empty() {
                    lines.push(if self.filter.kind.has_owner() {
                        "o switches owner group, ←→ switches kind.".into()
                    } else {
                        "←→ switches kind.".into()
                    });
                }
                let subject = if query.is_empty() {
                    "Nothing here".to_string()
                } else {
                    format!("Nothing matches “{query}”")
                };
                (
                    "∅".into(),
                    t.accent,
                    format!("{subject}."),
                    lines.join("\n"),
                )
            };
        let scanning = self.inventory.is_none() && self.job.is_some();
        div()
            .size_full()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(10.))
            .child(div().text_size(px(22.)).text_color(tone).child(glyph))
            .child(div().text_size(px(15.)).child(title))
            .children(hint.lines().map(|line| {
                div()
                    .text_size(px(12.5))
                    .text_color(t.fg(0.55))
                    .child(line.to_string())
                    .into_any_element()
            }))
            .when(scanning, |d| d.child(self.progress_bar(320.)))
    }

    fn progress(&self) -> Option<scan::Progress> {
        self.job
            .as_ref()
            .and_then(|j| j.progress.lock().ok().map(|p| p.clone()))
    }

    fn progress_text(&self) -> String {
        let Some(p) = self.progress() else {
            return String::new();
        };
        let path = if p.path.is_empty() {
            String::new()
        } else {
            let home = std::env::var("HOME").unwrap_or_default();
            match p.path.strip_prefix(&home) {
                Some(rest) if !home.is_empty() => format!("~{rest}"),
                _ => p.path.clone(),
            }
        };
        match (p.phase.as_str(), p.total) {
            ("discover", _) if p.completed == 0 => "Finding sources…".into(),
            (_, 0) => format!("Reading {path}"),
            _ => format!("Source {}/{} · {path}", p.completed, p.total),
        }
    }

    fn progress_bar(&self, width: f32) -> impl IntoElement {
        let t = self.theme;
        let fraction = self
            .progress()
            .filter(|p| p.total > 0)
            .map(|p| p.completed as f32 / p.total as f32)
            .unwrap_or(0.0)
            .clamp(0.0, 1.0);
        div()
            .w(px(width))
            .h(px(3.))
            .rounded(px(2.))
            .bg(t.fg(0.1))
            .child(
                div()
                    .h_full()
                    .rounded(px(2.))
                    .bg(t.accent)
                    .w(px(width * fraction)),
            )
    }

    fn section(&self, label: &str) -> AnyElement {
        div()
            .pt(px(18.))
            .pb(px(6.))
            .text_size(px(11.5))
            .font_weight(FontWeight::BOLD)
            .text_color(self.theme.fg(0.5))
            .child(label.to_uppercase())
            .into_any_element()
    }

    fn field(&self, label: &str, value: impl IntoElement) -> AnyElement {
        div()
            .flex()
            .gap(px(12.))
            .py(px(3.))
            .text_size(px(12.5))
            .child(
                div()
                    .w(px(130.))
                    .flex_none()
                    .text_color(self.theme.fg(0.55))
                    .child(label.to_string()),
            )
            .child(div().flex_1().min_w_0().child(value))
            .into_any_element()
    }

    fn text_field(&self, label: &str, value: String) -> Option<AnyElement> {
        (!value.is_empty()).then(|| self.field(label, value))
    }

    fn inspector(&self) -> AnyElement {
        let t = self.theme;
        let (Some(inv), Some(r)) = (&self.inventory, self.selected_record()) else {
            return div().into_any_element();
        };
        let mut col = div()
            .id("inspector")
            .size_full()
            .flex()
            .flex_col()
            .overflow_y_scroll()
            .pr(px(8.));

        // Title, state pill, kind.
        let state = state_label(&r.state);
        let mut kind_line = r.kind.label().to_string();
        if r.kind == Kind::Mcp && !r.transport.is_empty() {
            kind_line = format!("{kind_line}  ·  {}", r.transport);
        }
        col = col
            .child(
                div()
                    .text_size(px(17.))
                    .font_weight(FontWeight::BOLD)
                    .child(r.name.clone()),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .pt(px(5.))
                    .text_size(px(12.5))
                    .when(
                        r.kind != Kind::Catalog && r.kind != Kind::Issue && !state.is_empty(),
                        |d| {
                            let tone = if r.is_active() { t.accent } else { t.fg(0.6) };
                            d.child(
                                div()
                                    .px(px(7.))
                                    .py(px(1.))
                                    .rounded_full()
                                    .border_1()
                                    .border_color(tone)
                                    .bg(Hsla { a: 0.18, ..tone })
                                    .text_color(t.foreground)
                                    .font_weight(FontWeight::BOLD)
                                    .child(state),
                            )
                        },
                    )
                    .child(div().text_color(t.fg(0.55)).child(kind_line)),
            );

        // Description.
        if !r.summary.is_empty() && r.kind != Kind::Mcp && r.kind != Kind::Issue {
            col = col.child(
                div()
                    .pt(px(16.))
                    .text_size(px(13.5))
                    .line_height(px(21.))
                    .child(r.summary.clone()),
            );
        }

        // Ownership.
        if r.kind.has_owner() {
            col = col
                .child(self.section("Ownership"))
                .child(self.field("Installed by", owner_sentence(r)))
                .child(self.field("Can disable", disable_sentence(r)))
                .child(self.field("Can remove", remove_sentence(r)));
            if !r.how.is_empty() {
                let mut label = "TO DISABLE".to_string();
                if !r.config_path.is_empty() {
                    label = format!("{label}  ·  {}", inv.short_path(&r.config_path));
                }
                col = col.child(
                    div()
                        .mt(px(10.))
                        .p(px(11.))
                        .rounded(px(3.))
                        .bg(t.fg(0.05))
                        .border_1()
                        .border_color(t.fg(0.10))
                        .text_size(px(12.5))
                        .flex()
                        .flex_col()
                        .gap(px(5.))
                        .child(
                            div()
                                .text_color(t.fg(0.5))
                                .overflow_hidden()
                                .line_clamp(1)
                                .text_ellipsis()
                                .child(label),
                        )
                        .child(div().text_color(t.fg(0.9)).child(r.how.clone())),
                );
            }
        }

        // Kind-specific.
        match r.kind {
            Kind::Mcp => {
                col = col.child(self.section("Connection"));
                col = col.children(self.text_field("Transport", r.transport.clone()));
                col = col.children(self.text_field("Endpoint", inv.short_path(&r.endpoint)));
                col = col.children(self.text_field("Env keys", r.environment_keys.join(", ")));
                if r.has_secret_risk {
                    col = col.child(self.field(
                        "Warning",
                        div().text_color(t.warning).child(
                            "A literal secret is written in this config (value hidden). Move it to an environment variable.",
                        ),
                    ));
                }
            }
            Kind::Plugin => {
                let parts = plugin_parts(r);
                col = col.child(self.section("Contents"));
                col = col.child(self.field(
                    "Brings",
                    if parts.is_empty() {
                        "Nothing itemized".to_string()
                    } else {
                        parts.join(" · ")
                    },
                ));
                col = col.children(self.text_field("Catalog", r.marketplace_name.clone()));
                col = col.children(self.text_field("Version", r.version.clone()));
            }
            Kind::Issue => {
                col = col.child(
                    div()
                        .pt(px(16.))
                        .text_size(px(13.5))
                        .child(r.summary.clone()),
                );
                col = col.child(self.section("Issue"));
                col = col.child(
                    self.field(
                        "Severity",
                        div()
                            .text_color(if r.status == "error" {
                                t.urgent
                            } else {
                                t.warning
                            })
                            .child(r.status.clone()),
                    ),
                );
                col = col.children(self.text_field("Fix", r.recovery.clone()));
            }
            _ => {}
        }

        // Clients.
        if r.kind != Kind::Issue {
            let (installed, absent) = inv.readers_of(r);
            if !installed.is_empty() || !absent.is_empty() || r.always_on_tokens.is_some() {
                col = col.child(self.section("Clients"));
            }
            if !installed.is_empty() || !absent.is_empty() {
                let mut chips = div().flex().flex_wrap().gap(px(14.));
                for client in &installed {
                    chips = chips.child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(7.))
                            .child(self.logo(client, 14.))
                            .child(client_label(client)),
                    );
                }
                for client in &absent {
                    chips = chips.child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(7.))
                            .text_color(t.fg(0.5))
                            .child(self.logo(client, 14.))
                            .child(format!("{} · not installed", client_label(client))),
                    );
                }
                col = col.child(self.field("Read by", chips));
            }
            if let (Some(always), Some(full)) = (r.always_on_tokens, r.full_tokens) {
                col = col.child(self.field(
                    "Context",
                    format!("~{always} tokens always loaded · ~{full} when used"),
                ));
            }
        }

        // Locations.
        if !r.locations.is_empty() {
            let heading = if r.locations.len() > 1 {
                format!("Locations ({})", r.locations.len())
            } else {
                "Location".to_string()
            };
            col = col.child(self.section(&heading));
            for location in &r.locations {
                col = col.child(
                    div()
                        .flex()
                        .gap(px(10.))
                        .py(px(2.))
                        .text_size(px(12.5))
                        .child(div().min_w_0().child(inv.short_path(&location.path)))
                        .when(location.is_symlink, |d| {
                            d.child(div().flex_none().text_color(t.fg(0.45)).child("link"))
                        }),
                );
            }
            let targets: Vec<&model::Location> = r
                .locations
                .iter()
                .filter(|l| {
                    l.is_symlink && !l.canonical_path.is_empty() && l.canonical_path != l.path
                })
                .collect();
            if let Some(first) = targets.first() {
                col = col.child(
                    div()
                        .pt(px(6.))
                        .child(self.field("Points to", inv.short_path(&first.canonical_path))),
                );
            }
        }
        col.into_any_element()
    }

    fn footer(&self) -> impl IntoElement {
        let t = self.theme;
        let mut left = div()
            .flex()
            .items_center()
            .gap(px(8.))
            .min_w_0()
            .text_color(t.fg(0.55));
        if self.job.is_some() {
            left = left
                .child(div().text_color(t.accent).child(self.spinner()))
                .child(div().overflow_hidden().line_clamp(1).text_ellipsis().child(
                    if self.inventory.is_some() {
                        format!("Rescanning · {}", self.progress_text())
                    } else {
                        self.progress_text()
                    },
                ))
                .when(self.inventory.is_some(), |d| {
                    d.child(self.progress_bar(120.))
                });
        } else if let Some(inv) = &self.inventory {
            let mut parts = vec![
                format!("Scanned {}", self.scanned_at),
                format!("{} shown", self.rows.len()),
            ];
            let tokens = inv.always_on_tokens(&self.rows);
            if tokens > 0 {
                parts.push(format!("~{tokens} tokens always loaded"));
            }
            left = left.child(parts.join(" · "));
            if inv.status == "partial" {
                let issues = inv.records.iter().filter(|r| r.kind == Kind::Issue).count();
                left = left.child(div().text_color(t.warning).child(format!(
                    "· partial scan: {issues} issue{} (see Issues)",
                    if issues == 1 { "" } else { "s" }
                )));
            }
        }
        if let (Some(error), true) = (&self.last_error, self.inventory.is_some()) {
            left = left.child(
                div()
                    .text_color(t.urgent)
                    .overflow_hidden()
                    .line_clamp(1)
                    .text_ellipsis()
                    .child(format!("· Rescan failed: {error}")),
            );
        }
        let hints = if self.searching {
            vec!["type to filter", "enter done", "esc clear"]
        } else {
            vec![
                "↑↓ move",
                "←→ kind",
                "o owner",
                "/ search",
                "x all clients",
                "r rescan",
                "esc clear",
            ]
        };
        let mut right = div().flex().flex_none().gap(px(18.)).text_color(t.fg(0.45));
        for hint in hints {
            right = right.child(hint);
        }
        div()
            .flex()
            .justify_between()
            .items_center()
            .gap(px(16.))
            .text_size(px(12.))
            .child(left)
            .child(right)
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
        let t = self.theme;
        let issues_only = self.filter.kind == Kind::Issue && self.rows.is_empty();
        let body: AnyElement = if issues_only || self.inventory.is_none() {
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
                .gap(px(18.))
                .child(
                    div()
                        .w(gpui::relative(0.48))
                        .h_full()
                        .min_w_0()
                        .child(self.list(cx)),
                )
                .child(div().w(px(1.)).h_full().bg(t.fg(0.12)))
                .child(div().flex_1().min_w_0().h_full().child(self.inspector()))
                .into_any_element()
        };
        div()
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::on_key))
            .size_full()
            .flex()
            .flex_col()
            .gap(px(12.))
            .px(px(26.))
            .pt(px(22.))
            .pb(px(14.))
            .bg(t.background)
            .text_color(t.foreground)
            .font_family(self.font.clone())
            .text_size(px(13.))
            .child(self.header(cx))
            .child(self.tabs(cx))
            .child(self.client_chips(cx))
            .child(body)
            .child(self.footer())
    }
}

impl Drop for InventoryApp {
    /// Stop a running scan when the window goes away.
    fn drop(&mut self) {
        if let Some(job) = &self.job {
            job.cancel.store(true, std::sync::atomic::Ordering::Relaxed);
        }
    }
}

/// The folder a skill copy lives in, e.g. "~/.claude/skills".
fn copy_root(path: &str) -> String {
    match path.rfind("/skills/") {
        Some(i) if i > 0 => path[..i + "/skills".len()].to_string(),
        _ => path.to_string(),
    }
}

/// First installed monospace family the plugin's look relies on.
fn pick_font(available: &[String]) -> SharedString {
    const CANDIDATES: [&str; 7] = [
        "JetBrainsMono Nerd Font",
        "JetBrains Mono",
        "SF Mono",
        "Menlo",
        "Cascadia Mono",
        "Consolas",
        "DejaVu Sans Mono",
    ];
    if let Ok(family) = std::env::var("SKILLS_MCP_FONT") {
        return family.into();
    }
    CANDIDATES
        .iter()
        .find(|c| available.iter().any(|a| a == *c))
        .map(|c| SharedString::from(*c))
        .unwrap_or_else(|| ".SystemUIFont".into())
}
