//! Rendering. Layout and wording follow the Omarchy plugin
//! (`apps/omarchy/Inventory*.qml`): a title line with the scan status, kind
//! and owner tabs with counts, one line per record, and an inspector with
//! OWNERSHIP / CLIENTS / LOCATION sections.
//!
//! Colours come only from the terminal's 16 ANSI slots, so the TUI follows
//! the user's theme, and `NO_COLOR` turns them into bold/dim modifiers.

use crate::app::{App, AppStatus};
use crate::effective::Effective;
use crate::model::{
    Owner, Page, PathContext, Row, client_label, disable_sentence, has_owner, kind_label,
    owner_sentence, remove_sentence, state_label,
};
use ratatui::Frame;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{
    Block, BorderType, Borders, Clear, HighlightSpacing, List, ListItem, ListState, Paragraph, Wrap,
};
use std::collections::BTreeSet;

/// Wide enough for the list and inspector side by side.
const SPLIT_WIDTH: u16 = 100;
/// Width of the label column in the inspector.
const LABEL_WIDTH: usize = 14;

// ------------------------------------------------------------------ palette

/// Restrained palette: accent, warning, error and muted, from ANSI colours.
#[derive(Debug, Clone, Copy)]
pub struct Palette {
    color: bool,
}

impl Palette {
    pub const fn new(color: bool) -> Self {
        Self { color }
    }

    fn text(self) -> Style {
        Style::default()
    }

    fn accent(self) -> Style {
        if self.color {
            Style::default().fg(Color::Cyan)
        } else {
            Style::default().add_modifier(Modifier::BOLD)
        }
    }

    fn warn(self) -> Style {
        if self.color {
            Style::default().fg(Color::Yellow)
        } else {
            Style::default()
        }
    }

    fn error(self) -> Style {
        if self.color {
            Style::default().fg(Color::Red)
        } else {
            Style::default().add_modifier(Modifier::BOLD)
        }
    }

    fn muted(self) -> Style {
        if self.color {
            Style::default().fg(Color::DarkGray)
        } else {
            Style::default().add_modifier(Modifier::DIM)
        }
    }

    /// Muted text on the selected (reversed) row: dim, never a colour.
    fn muted_on(self, selected: bool) -> Style {
        if selected {
            Style::default().add_modifier(Modifier::DIM)
        } else {
            self.muted()
        }
    }

    fn border(self) -> Style {
        self.muted()
    }

    /// One selected-row style for every theme: the row is reversed and bold,
    /// and its spans drop their colours so the bar is a single colour.
    fn selected(self) -> Style {
        Style::default().add_modifier(Modifier::REVERSED | Modifier::BOLD)
    }

    fn tone(self, tone: Tone) -> Style {
        match tone {
            Tone::Warn => self.warn(),
            Tone::Error => self.error(),
            Tone::Muted => self.muted(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tone {
    Warn,
    Error,
    Muted,
}

// ------------------------------------------------------------------ helpers

fn width_of(spans: &[Span<'_>]) -> usize {
    spans.iter().map(|span| span.content.chars().count()).sum()
}

fn truncate(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_owned();
    }
    if max == 0 {
        return String::new();
    }
    let mut out = text.chars().take(max - 1).collect::<String>();
    out.push('…');
    out
}

/// Cuts spans to `max` characters, ending with `…` when something was cut.
fn fit(spans: Vec<Span<'static>>, max: usize) -> Vec<Span<'static>> {
    if width_of(&spans) <= max {
        return spans;
    }
    let mut out = Vec::new();
    let mut left = max;
    for span in spans {
        let len = span.content.chars().count();
        if len < left {
            left -= len;
            out.push(span);
        } else {
            out.push(Span::styled(truncate(&span.content, left), span.style));
            break;
        }
    }
    out
}

/// `left` flush left and `right` flush right on one line of `width`.
fn spread(left: Vec<Span<'static>>, right: Vec<Span<'static>>, width: usize) -> Line<'static> {
    let left = fit(left, width);
    let used = width_of(&left);
    let room = width.saturating_sub(used + 2);
    let mut spans = left;
    if room >= 8 && !right.is_empty() {
        let right = fit(right, room);
        let pad = width - used - width_of(&right);
        spans.push(Span::raw(" ".repeat(pad)));
        spans.extend(right);
    }
    Line::from(spans)
}

fn plain(line: &Line<'_>) -> String {
    line.spans
        .iter()
        .map(|span| span.content.as_ref())
        .collect()
}

fn centered(area: Rect, width: u16, height: u16) -> Rect {
    let width = width.min(area.width);
    let height = height.min(area.height);
    Rect {
        x: area.x + (area.width - width) / 2,
        y: area.y + (area.height - height) / 2,
        width,
        height,
    }
}

fn panel(title: Vec<Span<'static>>, p: Palette) -> Block<'static> {
    Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(p.border())
        .title(Line::from(title))
}

/// `HH:MM` of an RFC 3339 timestamp, shifted to local time when the offset
/// is known and the timestamp is UTC.
pub(crate) fn scan_time(completed_at: &str, utc_offset: Option<i32>) -> String {
    let (Some(hours), Some(minutes)) = (completed_at.get(11..13), completed_at.get(14..16)) else {
        return String::new();
    };
    let (Ok(hours), Ok(minutes)) = (hours.parse::<i32>(), minutes.parse::<i32>()) else {
        return String::new();
    };
    if !completed_at.ends_with('Z') {
        return format!("{hours:02}:{minutes:02}");
    }
    match utc_offset {
        Some(offset) => {
            let total = (hours * 60 + minutes + offset).rem_euclid(24 * 60);
            format!("{:02}:{:02}", total / 60, total % 60)
        }
        None => format!("{hours:02}:{minutes:02} UTC"),
    }
}

// ------------------------------------------------------------------ frame

pub fn draw(frame: &mut Frame<'_>, app: &App) {
    let p = Palette::new(app.color);
    let area = frame.area();
    let header = header_lines(app, p, area.width as usize);
    let vertical = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(header.len() as u16),
            Constraint::Min(3),
            Constraint::Length(1),
        ])
        .split(area);
    frame.render_widget(Paragraph::new(header), vertical[0]);
    if app.page == Page::Overview {
        draw_overview(frame, vertical[1], app, p);
    } else {
        draw_inventory(frame, vertical[1], app, p);
    }
    frame.render_widget(
        Paragraph::new(footer_line(app, p, area.width as usize)),
        vertical[2],
    );
    if app.views_open {
        draw_views_menu(frame, area, app, p);
    }
    if app.help_open {
        draw_help(frame, area, p);
    }
}

// ------------------------------------------------------------------ header

fn header_lines(app: &App, p: Palette, width: usize) -> Vec<Line<'static>> {
    let mut title = vec![Span::styled(
        " ✦ Skills & MCP",
        p.accent().add_modifier(Modifier::BOLD),
    )];
    if !app.page.is_kind() {
        title.push(Span::styled(format!("  ·  {}", app.page.label()), p.text()));
    }
    let mut lines = vec![spread(title, status_spans(app, p), width.saturating_sub(1))];

    let kinds = kind_tabs(app, p);
    let owners = owner_tabs(app, p);
    let kinds_width = width_of(&kinds);
    let owners_width = width_of(&owners);
    if owners.is_empty() {
        lines.push(Line::from(fit(kinds, width)));
    } else if kinds_width + owners_width + 4 <= width {
        lines.push(spread(kinds, owners, width.saturating_sub(1)));
    } else {
        lines.push(Line::from(fit(kinds, width)));
        lines.push(Line::from(fit(owners, width)));
    }
    lines.push(spread(
        search_spans(app, p),
        notice_spans(app, p),
        width.saturating_sub(1),
    ));
    lines
}

fn status_spans(app: &App, p: Palette) -> Vec<Span<'static>> {
    let mut spans = Vec::new();
    match app.status {
        AppStatus::Scanning => {
            spans.push(Span::styled(format!("{} ", app.spinner()), p.accent()));
            spans.push(Span::styled(app.progress.clone(), p.text()));
            return spans;
        }
        AppStatus::Empty => {
            spans.push(Span::styled("No scan yet · press r to scan", p.muted()));
            return spans;
        }
        AppStatus::Error => {
            spans.push(Span::styled("! Scan failed · press r to retry", p.error()));
        }
        AppStatus::Cancelled => {
            spans.push(Span::styled("Scan cancelled", p.warn()));
        }
        AppStatus::Timeout => {
            spans.push(Span::styled("Scan timed out", p.warn()));
        }
        AppStatus::Ready | AppStatus::Partial => {}
    }
    if let Some(snapshot) = &app.snapshot {
        if !spans.is_empty() {
            spans.push(Span::styled(" · showing previous · ", p.muted()));
        }
        let time = scan_time(&snapshot.scan.completed_at, app.utc_offset);
        spans.push(Span::styled(
            format!(
                "{} · {} shown{}",
                if time.is_empty() {
                    "Scanned".to_owned()
                } else {
                    format!("Scanned {time}")
                },
                app.visible_rows.len(),
                app.context_summary()
            ),
            p.muted(),
        ));
        if snapshot.scan.status == "partial" {
            spans.push(Span::styled(" · some sources had issues", p.warn()));
        }
    }
    if app.queued_refresh {
        spans.push(Span::styled(" · rescan queued", p.warn()));
    }
    spans
}

fn tab(label: &str, count: usize, selected: bool, dim: bool, p: Palette) -> Vec<Span<'static>> {
    let style = if selected {
        p.accent()
            .add_modifier(Modifier::BOLD | Modifier::UNDERLINED)
    } else if dim {
        p.muted()
    } else {
        p.text()
    };
    vec![
        Span::styled(label.to_owned(), style),
        Span::styled(
            format!(" {count}"),
            if selected { p.accent() } else { p.muted() },
        ),
    ]
}

fn kind_tabs(app: &App, p: Palette) -> Vec<Span<'static>> {
    let mut spans = vec![Span::raw(" ")];
    for (index, (page, count)) in app.kind_counts().into_iter().enumerate() {
        if index > 0 {
            spans.push(Span::raw("   "));
        }
        spans.extend(tab(page.label(), count, page == app.page, count == 0, p));
    }
    spans
}

/// Owner tabs: empty groups are hidden except Yours, All and the current one,
/// like the plugin.
fn owner_tabs(app: &App, p: Palette) -> Vec<Span<'static>> {
    if !app.page.has_owners() {
        return Vec::new();
    }
    let mut spans = vec![Span::styled(" owner  ", p.muted())];
    let mut first = true;
    for (owner, count) in app.owner_counts() {
        let shown = count > 0 || matches!(owner, Owner::Mine | Owner::All) || owner == app.owner;
        if !shown {
            continue;
        }
        if !first {
            spans.push(Span::raw("  "));
        }
        first = false;
        spans.extend(tab(
            owner.label(),
            count,
            owner == app.owner,
            owner == Owner::Inactive,
            p,
        ));
    }
    spans
}

fn search_spans(app: &App, p: Palette) -> Vec<Span<'static>> {
    if app.search_mode {
        return vec![
            Span::styled(" / ", p.accent()),
            Span::styled(app.search_input.clone(), p.text()),
            Span::styled("▏", p.accent()),
        ];
    }
    if app.search.is_empty() {
        vec![
            Span::styled(" / ", p.muted()),
            Span::styled("search names, descriptions, paths", p.muted()),
        ]
    } else {
        vec![
            Span::styled(" / ", p.accent()),
            Span::styled(app.search.clone(), p.text()),
            Span::styled("   Esc clears", p.muted()),
        ]
    }
}

/// Active facets as chips, then the latest message.
fn notice_spans(app: &App, p: Palette) -> Vec<Span<'static>> {
    let mut spans = Vec::new();
    if let Some(message) = &app.message {
        let style = if app.status == AppStatus::Error {
            p.error()
        } else {
            p.warn()
        };
        spans.push(Span::styled(message.clone(), style));
        spans.push(Span::raw("   "));
    }
    let filters = &app.filters;
    for (label, value) in [
        ("client", filters.client.as_deref().map(client_label)),
        ("scope", filters.scope.clone()),
        ("origin", filters.origin.clone()),
        ("status", filters.status.clone()),
        ("transport", filters.transport.clone()),
    ] {
        if let Some(value) = value {
            spans.push(Span::styled(format!("{label} "), p.muted()));
            spans.push(Span::styled(value, p.accent()));
            spans.push(Span::raw("  "));
        }
    }
    if filters.active_count() > 0 {
        spans.push(Span::styled("x clears", p.muted()));
    } else if let Some(last) = spans.last() {
        if last.content.trim().is_empty() {
            spans.pop();
        }
    }
    spans
}

// ------------------------------------------------------------------ body

fn draw_inventory(frame: &mut Frame<'_>, area: Rect, app: &App, p: Palette) {
    if area.width >= SPLIT_WIDTH {
        let horizontal = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([Constraint::Percentage(55), Constraint::Percentage(45)])
            .split(area);
        draw_list(frame, horizontal[0], app, p);
        draw_detail(frame, horizontal[1], app, p, false);
    } else if app.detail_open && app.selected_row().is_some() {
        draw_detail(frame, area, app, p, true);
    } else {
        draw_list(frame, area, app, p);
    }
}

fn list_title(app: &App, p: Palette) -> Vec<Span<'static>> {
    let heading = if app.page.is_kind() && app.page.has_owners() {
        app.owner.title()
    } else {
        app.page.label()
    };
    let mut title = vec![
        Span::styled(
            format!(" {heading} "),
            p.text().add_modifier(Modifier::BOLD),
        ),
        Span::styled(format!("· {} shown ", app.visible_rows.len()), p.muted()),
    ];
    if app.page.has_owners() && !app.visible_rows.is_empty() {
        let active = app.active_count();
        let text = match app.filters.client.as_deref() {
            Some(client) => format!("· {active} loaded by {} ", client_label(client)),
            None => format!("· {active} active "),
        };
        title.push(Span::styled(text, p.muted()));
    }
    title
}

fn draw_list(frame: &mut Frame<'_>, area: Rect, app: &App, p: Palette) {
    let block = panel(list_title(app, p), p);
    let inner = block.inner(area);
    if app.visible_rows.is_empty() {
        frame.render_widget(block, area);
        draw_empty_state(frame, inner, app, p);
        return;
    }
    // Two columns for the selection marker, one as a right margin.
    let width = (inner.width as usize).saturating_sub(3);
    let badges = app
        .visible_rows
        .iter()
        .map(|row| badge(row, app.effective_of(row)))
        .collect::<Vec<_>>();
    let marks = app
        .visible_rows
        .iter()
        .map(client_marks)
        .collect::<Vec<_>>();
    let badge_width = badges
        .iter()
        .flatten()
        .map(|(text, _)| text.chars().count())
        .max()
        .unwrap_or(0);
    let marks_width = marks.iter().map(|m| m.chars().count()).max().unwrap_or(0);
    let show_summary = width >= 60;

    let mut items = Vec::new();
    let mut selected_item = 0;
    for (index, row) in app.visible_rows.iter().enumerate() {
        let previous = index.checked_sub(1).and_then(|i| app.visible_rows.get(i));
        if !row.section.is_empty() && previous.is_none_or(|prev| prev.section != row.section) {
            if !items.is_empty() {
                items.push(ListItem::new(Line::from("")));
            }
            items.push(ListItem::new(Line::from(Span::styled(
                row.section.to_uppercase(),
                p.muted().add_modifier(Modifier::BOLD),
            ))));
        }
        let selected = index == app.selected;
        if selected {
            selected_item = items.len();
        }
        let mut lines = vec![row_line(
            row,
            app.effective_of(row),
            badges[index].as_ref(),
            &marks[index],
            RowLayout {
                width,
                copy_root: drifted(row).then(|| app.paths.copy_root(&row.path)),
                badge_width,
                marks_width,
            },
            selected,
            p,
        )];
        if selected && show_summary {
            let subtitle = subtitle(row, &app.paths);
            if !subtitle.is_empty() {
                lines.push(Line::from(Span::styled(
                    format!("  {}", truncate(&subtitle, width.saturating_sub(2))),
                    p.muted_on(true),
                )));
            }
        }
        items.push(ListItem::new(lines));
    }
    let list = List::new(items)
        .block(block)
        .highlight_style(p.selected())
        .highlight_symbol("› ")
        .highlight_spacing(HighlightSpacing::Always);
    let mut state = ListState::default();
    state.select(Some(selected_item));
    frame.render_stateful_widget(list, area, &mut state);
}

#[derive(Clone)]
struct RowLayout {
    width: usize,
    /// Folder of a copy whose content differs from same-named copies.
    copy_root: Option<String>,
    badge_width: usize,
    marks_width: usize,
}

/// One line per record: state mark and name, then right-aligned badge and
/// client marks.
fn row_line(
    row: &Row,
    effective: Option<&Effective>,
    badge: Option<&(String, Tone)>,
    marks: &str,
    layout: RowLayout,
    selected: bool,
    p: Palette,
) -> Line<'static> {
    let faded = row.state == "inactive"
        || effective.is_some_and(|e| matches!(e.status, "shadowed" | "inactive"));
    let (mark, mark_style) = state_mark(row, effective, p);
    let name_style = if faded {
        p.muted_on(selected)
    } else {
        p.text()
    };
    let name = if row.name.is_empty() {
        "Unnamed"
    } else {
        &row.name
    };
    let mut right = Vec::new();
    if layout.badge_width > 0 {
        let (text, tone) = badge.cloned().unwrap_or((String::new(), Tone::Muted));
        let style = if tone == Tone::Muted {
            p.muted_on(selected)
        } else {
            p.tone(tone)
        };
        right.push(Span::styled(
            format!("{text:>width$}", width = layout.badge_width),
            style,
        ));
    }
    if layout.marks_width > 0 {
        right.push(Span::styled(
            format!("  {marks:<width$}", width = layout.marks_width),
            p.muted_on(selected),
        ));
    }
    let right_width = width_of(&right);
    let name_room = layout.width.saturating_sub(right_width + 4);
    let name = truncate(name, name_room);
    let mut used = 2 + name.chars().count();
    let mut spans = vec![
        Span::styled(format!("{mark} "), mark_style),
        Span::styled(name, name_style),
    ];
    // Same-named copies with different content: say where this one lives.
    if let Some(root) = layout.copy_root {
        let room = name_room.saturating_sub(used);
        if room > 8 {
            let root = truncate(&format!("  {root}"), room);
            used += root.chars().count();
            spans.push(Span::styled(root, p.muted_on(selected)));
        }
    }
    spans.push(Span::raw(
        " ".repeat(layout.width.saturating_sub(used + right_width)),
    ));
    spans.extend(right);
    if selected {
        // Plain spans on the reversed bar; dim text stays dim.
        for span in &mut spans {
            let dim = span.style.add_modifier.contains(Modifier::DIM);
            span.style = if dim {
                Style::default().add_modifier(Modifier::DIM)
            } else {
                Style::default()
            };
        }
    }
    Line::from(spans)
}

fn state_mark(row: &Row, effective: Option<&Effective>, p: Palette) -> (&'static str, Style) {
    if row.kind == "diagnostic" {
        return if row.status == "error" {
            ("!", p.error())
        } else {
            ("!", p.warn())
        };
    }
    if !has_owner(&row.kind) {
        return (kind_glyph(&row.kind), p.muted());
    }
    match effective.map(|e| e.status) {
        Some("shadowed") | Some("inactive") => return ("◌", p.muted()),
        Some("disabled") => return ("○", p.warn()),
        _ => {}
    }
    match row.state.as_str() {
        "disabled" => ("○", p.warn()),
        "inactive" => ("◌", p.muted()),
        _ => ("●", p.accent()),
    }
}

/// Short trailing badge, as in the plugin list: the state only when it is
/// not the normal active state, then drift, mounts, and copies.
fn badge(row: &Row, effective: Option<&Effective>) -> Option<(String, Tone)> {
    match row.kind.as_str() {
        "diagnostic" => {
            let tone = if row.status == "error" {
                Tone::Error
            } else {
                Tone::Warn
            };
            return Some((row.status.clone(), tone));
        }
        "client" | "workspace" => return Some((row.status.clone(), Tone::Muted)),
        "source" | "marketplace" => {
            let quiet = matches!(
                row.status.as_str(),
                "" | "available" | "configured" | "present" | "found" | "complete"
            );
            return (!quiet).then(|| (row.status.clone(), Tone::Muted));
        }
        _ => {}
    }
    match effective.map(|e| e.status) {
        Some("shadowed") => return Some(("shadowed".into(), Tone::Muted)),
        Some("inactive") => return Some(("not loaded".into(), Tone::Muted)),
        Some("disabled") => return Some(("disabled".into(), Tone::Warn)),
        _ => {}
    }
    if row.state == "disabled" {
        return Some(("disabled".into(), Tone::Warn));
    }
    if row.state == "inactive" {
        return Some(("inactive".into(), Tone::Muted));
    }
    if row.has_secret_risk {
        return Some(("secret".into(), Tone::Warn));
    }
    if row.copy_count > 1 && row.drift != "none" && !row.drift.is_empty() {
        return Some((format!("{} copies ≠", row.copy_count), Tone::Warn));
    }
    if row.locations.len() > 1 {
        return Some((format!("×{}", row.locations.len()), Tone::Muted));
    }
    if row.copy_count > 1 {
        return Some((format!("{} copies", row.copy_count), Tone::Muted));
    }
    None
}

/// Client monograms, deduplicated; a shared copy lists its readers.
fn client_marks(row: &Row) -> String {
    let mut marks = Vec::new();
    for client in row.clients.iter().chain(&row.compatible) {
        if client.is_empty() || client == "shared" || client == "omarchy" {
            continue;
        }
        let mark = client_mark(client);
        if !marks.contains(&mark) {
            marks.push(mark);
        }
    }
    if marks.is_empty() && (row.client == "shared" || row.clients.iter().any(|c| c == "shared")) {
        marks.push("SH".into());
    }
    if marks.len() > 3 {
        let extra = marks.len() - 3;
        marks.truncate(3);
        marks.push(format!("+{extra}"));
    }
    marks.join(" ")
}

/// A skill whose same-named copies have different content or versions.
fn drifted(row: &Row) -> bool {
    row.kind == "skill" && row.copy_count > 1 && !matches!(row.drift.as_str(), "" | "none")
}

/// Dim second line of the selected row, like the plugin's subtitle.
fn subtitle(row: &Row, paths: &PathContext) -> String {
    let text = match row.kind.as_str() {
        "mcp" => [row.transport.as_str(), row.endpoint.as_str()]
            .into_iter()
            .filter(|v| !v.is_empty())
            .collect::<Vec<_>>()
            .join(" · "),
        "plugin" if !row.marketplace.is_empty() => {
            if row.summary.is_empty() {
                row.marketplace.clone()
            } else {
                format!("{} — {}", row.marketplace, row.summary)
            }
        }
        _ => row.summary.clone(),
    };
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    // Copies with different content share a name; lead with where each lives.
    if drifted(row) {
        let root = paths.copy_root(&row.path);
        return if text.is_empty() {
            root
        } else {
            format!("{root} — {text}")
        };
    }
    if text.is_empty() && !row.path.is_empty() {
        paths.display(&row.path)
    } else {
        text
    }
}

/// Explains an empty list: scanning, failed, no search match (and where it
/// does match), or an empty owner group.
fn draw_empty_state(frame: &mut Frame<'_>, area: Rect, app: &App, p: Palette) {
    let has_records = !app.records.is_empty();
    let query = app.search.trim();
    let (glyph, glyph_style, headline, hint) = if app.status == AppStatus::Scanning && !has_records
    {
        (
            app.spinner().to_owned(),
            p.accent(),
            "Scanning your skills, MCP servers, and plugins…".to_owned(),
            app.progress.clone(),
        )
    } else if app.status == AppStatus::Error && !has_records {
        (
            "!".to_owned(),
            p.error(),
            "The scan failed.".to_owned(),
            format!(
                "{}\nCheck that skills-mcp-visualizer is installed, then press r.",
                app.message.as_deref().unwrap_or("")
            ),
        )
    } else if !query.is_empty() {
        let elsewhere = app.search_elsewhere();
        (
            "∅".to_owned(),
            p.accent(),
            format!("Nothing matches “{query}”."),
            if elsewhere.is_empty() {
                "Press Esc to clear the search, or o to look in other owner groups.".to_owned()
            } else {
                format!(
                    "Found elsewhere: {elsewhere}.\nPress ←→ to switch kind or o to switch owner group."
                )
            },
        )
    } else {
        (
            "∅".to_owned(),
            p.accent(),
            "Nothing here.".to_owned(),
            if app.page.has_owners() {
                "Press o to switch owner group, or ←→ to switch kind.".to_owned()
            } else {
                "Press ←→ to switch kind, or g for other views.".to_owned()
            },
        )
    };
    let mut lines = vec![
        Line::from(Span::styled(glyph, glyph_style)),
        Line::from(""),
        Line::from(Span::styled(headline, p.text())),
    ];
    for hint in hint.lines().filter(|line| !line.is_empty()) {
        lines.push(Line::from(Span::styled(hint.to_owned(), p.muted())));
    }
    let width = area.width.saturating_sub(4).min(84);
    let text_height = lines
        .iter()
        .map(|line| (plain(line).chars().count().max(1) as u16).div_ceil(width.max(1)))
        .sum::<u16>();
    let target = centered(area, width, text_height + 1);
    frame.render_widget(
        Paragraph::new(lines)
            .alignment(ratatui::layout::Alignment::Center)
            .wrap(Wrap { trim: true }),
        target,
    );
}

fn draw_detail(frame: &mut Frame<'_>, area: Rect, app: &App, p: Palette, full: bool) {
    let mut title = vec![Span::styled(
        " Details ",
        p.text().add_modifier(Modifier::BOLD),
    )];
    if full {
        title.push(Span::styled("· Enter back ", p.muted()));
    }
    let block = panel(title, p);
    let lines = if let Some(row) = app.selected_row() {
        let effective = app
            .filters
            .client
            .as_deref()
            .map(|client| (client, app.effective_of(row)));
        detail_lines(row, &app.paths, effective, p)
    } else if app.status == AppStatus::Scanning {
        vec![
            Line::from(vec![
                Span::styled(format!("{} ", app.spinner()), p.accent()),
                Span::styled("Scanning inventory", p.text()),
            ]),
            Line::from(Span::styled(app.progress.clone(), p.muted())),
        ]
    } else {
        vec![Line::from(Span::styled(
            "Select a record to see who installed it and how to turn it off.",
            p.muted(),
        ))]
    };
    let scroll = if full { app.detail_scroll } else { 0 };
    frame.render_widget(
        Paragraph::new(lines)
            .block(block.padding(ratatui::widgets::Padding::horizontal(1)))
            .wrap(Wrap { trim: false })
            .scroll((scroll, 0)),
        area,
    );
}

fn field(label: &str, value: &str, p: Palette) -> Line<'static> {
    field_styled(label, value, p.text(), p)
}

fn field_styled(label: &str, value: &str, style: Style, p: Palette) -> Line<'static> {
    let label = if label.chars().count() >= LABEL_WIDTH {
        format!("{label}  ")
    } else {
        format!("{label:<LABEL_WIDTH$}")
    };
    Line::from(vec![
        Span::styled(label, p.muted()),
        Span::styled(value.to_owned(), style),
    ])
}

fn section(text: &str, p: Palette) -> [Line<'static>; 2] {
    [
        Line::from(""),
        Line::from(Span::styled(
            text.to_owned(),
            p.muted().add_modifier(Modifier::BOLD),
        )),
    ]
}

/// Inspector. `effective` is the client facet and what that client does with
/// the record, when a client is chosen.
pub(crate) fn detail_lines(
    row: &Row,
    paths: &PathContext,
    effective: Option<(&str, Option<&Effective>)>,
    p: Palette,
) -> Vec<Line<'static>> {
    if has_owner(&row.kind) {
        return owned_detail_lines(row, paths, effective, p);
    }
    let mut lines = vec![
        Line::from(Span::styled(
            row.name.clone(),
            p.text().add_modifier(Modifier::BOLD),
        )),
        Line::from(Span::styled(
            [
                kind_label(&row.kind),
                row.category.as_str(),
                row.status.as_str(),
            ]
            .into_iter()
            .filter(|v| !v.is_empty())
            .collect::<Vec<_>>()
            .join("  ·  "),
            p.muted(),
        )),
    ];
    if !row.summary.is_empty() {
        lines.push(Line::from(""));
        lines.push(Line::from(row.summary.clone()));
    }
    if row.kind == "diagnostic" {
        lines.extend(section("ISSUE", p));
        let style = if row.status == "error" {
            p.error()
        } else {
            p.warn()
        };
        lines.push(field_styled("Severity", &row.status, style, p));
        if !row.recovery.is_empty() {
            lines.push(field("Fix", &row.recovery, p));
        }
    }
    lines.extend(section("DETAILS", p));
    let path = paths.display(&row.path);
    let client = if row.client.is_empty() {
        String::new()
    } else {
        client_label(&row.client)
    };
    for (label, value) in [
        ("Client", client.as_str()),
        ("Scope", row.scope.as_str()),
        ("Origin", row.origin.as_str()),
        ("Workspace", row.workspace.as_str()),
        ("Path", path.as_str()),
        ("ID", row.id.as_str()),
    ] {
        if !value.is_empty() {
            lines.push(field(label, value, p));
        }
    }
    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled(
        "Read-only evidence · values redacted",
        p.muted(),
    )));
    lines
}

/// Inspector for skills, MCP servers and plugins, with the plugin's
/// sections: what it is, who put it here, is it on, and where it lives.
fn owned_detail_lines(
    row: &Row,
    paths: &PathContext,
    effective: Option<(&str, Option<&Effective>)>,
    p: Palette,
) -> Vec<Line<'static>> {
    let state = state_label(&row.state);
    let state_style = match row.state.as_str() {
        "disabled" => p.warn(),
        "inactive" => p.muted(),
        _ => p.accent(),
    };
    let owner = Owner::from_id(&row.owner).map_or("", Owner::title);
    let mut lines = vec![
        Line::from(vec![
            Span::styled(row.name.clone(), p.text().add_modifier(Modifier::BOLD)),
            Span::raw("  "),
            Span::styled(state.to_owned(), state_style),
        ]),
        Line::from(Span::styled(
            format!("{}  ·  {owner}", kind_label(&row.kind)),
            p.muted(),
        )),
    ];
    if row.kind != "mcp" && !row.summary.is_empty() {
        lines.push(Line::from(""));
        lines.push(Line::from(row.summary.clone()));
    }

    lines.extend(section("OWNERSHIP", p));
    if let Some(control) = &row.control {
        lines.push(field("Installed by", &owner_sentence(row), p));
        lines.push(field_styled("State", state, state_style, p));
        lines.push(field("Can disable", disable_sentence(row), p));
        lines.push(field("Can remove", &remove_sentence(row), p));
        if let Some(how) = control.how.as_deref() {
            lines.push(field_styled("How", how, p.accent(), p));
        }
        if let Some(path) = control.config_path.as_deref().filter(|p| !p.is_empty()) {
            lines.push(field("Controlled in", &paths.display(path), p));
        }
    } else {
        lines.push(field_styled("State", state, state_style, p));
        lines.push(field(
            "Installed by",
            "No control evidence in this snapshot (older CLI)",
            p,
        ));
    }

    if row.kind == "mcp" {
        lines.extend(section("CONNECTION", p));
        for (label, value) in [
            ("Transport", row.transport.as_str()),
            ("Endpoint", row.endpoint.as_str()),
        ] {
            if !value.is_empty() {
                lines.push(field(label, value, p));
            }
        }
        if !row.environment_keys.is_empty() {
            lines.push(field("Env keys", &row.environment_keys.join(", "), p));
        }
        if row.has_secret_risk {
            lines.push(field_styled("Warning", SECRET_WARNING, p.warn(), p));
        }
    }

    lines.extend(section("CLIENTS", p));
    if let Some((client, outcome)) = effective {
        let (text, style) = match outcome {
            Some(outcome) => (
                outcome.sentence(),
                match outcome.status {
                    "effective" => p.accent(),
                    "disabled" => p.warn(),
                    _ => p.muted(),
                },
            ),
            None => ("Not read by this client".to_owned(), p.muted()),
        };
        lines.push(field_styled(
            &format!("For {}", client_label(client)),
            &text,
            style,
            p,
        ));
    }
    let clients = row
        .clients
        .iter()
        .chain(&row.compatible)
        .filter(|client| !client.is_empty() && *client != "shared" && *client != "omarchy")
        .map(|client| client_label(client))
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect::<Vec<_>>()
        .join(", ");
    if row.client == "shared" {
        lines.push(field(
            "Read by",
            if clients.is_empty() {
                "Every client that reads the shared ~/.agents folder"
            } else {
                &clients
            },
            p,
        ));
    } else {
        lines.push(field(
            "Client",
            if clients.is_empty() {
                "Shared"
            } else {
                &clients
            },
            p,
        ));
    }
    if let Some((always, full)) = row.context {
        lines.push(field(
            "Context",
            &format!("~{always} tokens always loaded · ~{full} when used"),
            p,
        ));
    }
    if !row.lock_source.is_empty() {
        lines.push(field("Source", &row.lock_source, p));
    }
    if !row.lock_file.is_empty() {
        let hash = match row.lock_hash.as_str() {
            "match" => " · matches the lock hash",
            "modified" => " · modified since install",
            _ => "",
        };
        lines.push(field_styled(
            "Lockfile",
            &format!("{}{hash}", paths.display(&row.lock_file)),
            if row.lock_hash == "modified" {
                p.warn()
            } else {
                p.text()
            },
            p,
        ));
    }
    if row.copy_count > 1 {
        let drift = match row.drift.as_str() {
            "version" => "declared versions differ",
            "content" => "their contents differ",
            _ => "identical",
        };
        lines.push(field_styled(
            "Copies",
            &format!(
                "{} separate files share this name — {drift}",
                row.copy_count
            ),
            if matches!(row.drift.as_str(), "version" | "content") {
                p.warn()
            } else {
                p.text()
            },
            p,
        ));
    }
    if !row.marketplace.is_empty() {
        lines.push(field("Marketplace", &row.marketplace, p));
    }
    if !row.workspace.is_empty() {
        lines.push(field("Workspace", &row.workspace, p));
    }

    if !row.locations.is_empty() {
        let targets = row
            .locations
            .iter()
            .map(|l| {
                if l.canonical_path.is_empty() {
                    l.path.as_str()
                } else {
                    l.canonical_path.as_str()
                }
            })
            .collect::<BTreeSet<_>>();
        let heading = if row.locations.len() > 1 {
            format!(
                "LOCATIONS  ·  {}{}",
                row.locations.len(),
                if targets.len() == 1 {
                    " LINKS TO ONE FILE"
                } else {
                    " COPIES"
                }
            )
        } else {
            "LOCATION".to_owned()
        };
        lines.extend(section(&heading, p));
        for location in &row.locations {
            let mut spans = vec![Span::raw(paths.display(&location.path))];
            if location.is_symlink {
                spans.push(Span::styled("  link", p.muted()));
            }
            lines.push(Line::from(spans));
        }
        if targets.len() == 1 {
            if let Some(target) = targets.into_iter().next() {
                if row.locations.iter().any(|l| l.path != target) {
                    lines.push(field("Points to", &paths.display(target), p));
                }
            }
        }
    }
    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled(
        "Read-only evidence · values redacted",
        p.muted(),
    )));
    lines
}

pub(crate) const SECRET_WARNING: &str = "A literal secret is written in this config (value hidden). Move it to an environment variable.";

// ------------------------------------------------------------------ overview

fn draw_overview(frame: &mut Frame<'_>, area: Rect, app: &App, p: Palette) {
    let vertical = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(4), Constraint::Min(5)])
        .split(area);
    let pages = [
        Page::Skills,
        Page::Mcps,
        Page::Plugins,
        Page::Marketplaces,
        Page::Clients,
        Page::Workspaces,
    ];
    let cards = Layout::default()
        .direction(Direction::Horizontal)
        .constraints(pages.map(|_| Constraint::Ratio(1, pages.len() as u32)))
        .split(vertical[0]);
    for (rect, page) in cards.iter().zip(pages) {
        let content = vec![
            Line::from(Span::styled(
                app.page_count(page).to_string(),
                p.accent().add_modifier(Modifier::BOLD),
            )),
            Line::from(Span::styled(page.label(), p.muted())),
        ];
        frame.render_widget(
            Paragraph::new(content)
                .block(panel(Vec::new(), p).padding(ratatui::widgets::Padding::horizontal(1))),
            *rect,
        );
    }

    let (clients_area, scan_area) = if vertical[1].width >= 90 {
        let horizontal = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([Constraint::Percentage(52), Constraint::Percentage(48)])
            .split(vertical[1]);
        (Some(horizontal[0]), horizontal[1])
    } else {
        (None, vertical[1])
    };
    if let Some(area) = clients_area {
        let rows = app
            .snapshot
            .as_ref()
            .map(|snapshot| crate::model::rows_for_page(snapshot, Page::Clients))
            .unwrap_or_default();
        let lines = if rows.is_empty() {
            vec![Line::from(Span::styled(
                "No client evidence in this snapshot",
                p.muted(),
            ))]
        } else {
            rows.into_iter()
                .map(|row| {
                    Line::from(vec![
                        Span::styled(format!("{:<3}", client_mark(&row.client)), p.muted()),
                        Span::styled(
                            format!("{:<16}", client_label(&row.name)),
                            p.text().add_modifier(Modifier::BOLD),
                        ),
                        Span::styled(row.summary, p.muted()),
                    ])
                })
                .collect()
        };
        frame.render_widget(
            Paragraph::new(lines)
                .block(
                    panel(vec![Span::raw(" Client coverage ")], p)
                        .padding(ratatui::widgets::Padding::horizontal(1)),
                )
                .wrap(Wrap { trim: false }),
            area,
        );
    }
    let lines = if let Some(snapshot) = &app.snapshot {
        let mut lines = vec![
            field("Status", &snapshot.scan.status, p),
            field(
                "Producer",
                &format!("{} {}", snapshot.producer.name, snapshot.producer.version),
                p,
            ),
            field(
                "Host",
                &format!("{} / {}", snapshot.producer.os, snapshot.producer.arch),
                p,
            ),
            field("Sources", &snapshot.scan.scanned_sources.to_string(), p),
            field("Workspaces", &snapshot.scan.workspaces.len().to_string(), p),
            field(
                "Issues",
                &format!("{} (press 5 to review)", snapshot.diagnostics.len()),
                p,
            ),
            Line::from(""),
            Line::from(Span::styled(
                "Read-only · secrets redacted · static evidence",
                p.muted(),
            )),
        ];
        if snapshot.scan.status == "partial" {
            lines.insert(
                0,
                Line::from(Span::styled(
                    "Partial snapshot: some sources could not be read",
                    p.warn(),
                )),
            );
        }
        lines
    } else {
        vec![Line::from(vec![
            Span::styled(format!("{} ", app.spinner()), p.accent()),
            Span::styled(app.progress.clone(), p.text()),
        ])]
    };
    frame.render_widget(
        Paragraph::new(lines)
            .block(
                panel(vec![Span::raw(" Scan & safety ")], p)
                    .padding(ratatui::widgets::Padding::horizontal(1)),
            )
            .wrap(Wrap { trim: false }),
        scan_area,
    );
}

// ------------------------------------------------------------------ footer & overlays

fn footer_line(app: &App, p: Palette, width: usize) -> Line<'static> {
    let narrow = width < SPLIT_WIDTH as usize;
    let mut hints: Vec<(&str, &str)> = Vec::new();
    if app.help_open {
        hints.push(("Esc", "close help"));
    } else if app.views_open {
        hints.push(("o a s c w", "open view"));
        hints.push(("k", "back to Skills"));
        hints.push(("Esc", "close"));
    } else if app.search_mode {
        hints.push(("type", "to filter"));
        hints.push(("Enter", "apply"));
        hints.push(("Esc", "cancel"));
    } else {
        if app.is_scanning() {
            hints.push(("Esc", "cancel scan"));
        }
        if narrow && app.detail_open {
            hints.push(("↑↓", "scroll"));
            hints.push(("Enter", "back to list"));
            hints.push(("y", "copy path"));
            hints.push(("e", "open"));
        } else {
            hints.push(("↑↓", "move"));
            hints.push(("←→", "kind"));
            if app.page.has_owners() {
                hints.push(("o", "owner"));
            }
            hints.push(("/", "search"));
            if narrow {
                hints.push(("Enter", "details"));
            } else {
                hints.push(("c", "client"));
            }
            hints.push(("g", "views"));
        }
        hints.push(("?", "help"));
        hints.push(("q", "quit"));
    }
    let render = |hints: &[(&str, &str)]| {
        let mut spans = vec![Span::raw(" ")];
        for (index, (key, label)) in hints.iter().enumerate() {
            if index > 0 {
                spans.push(Span::raw("   "));
            }
            spans.push(Span::styled(
                (*key).to_owned(),
                p.text().add_modifier(Modifier::BOLD),
            ));
            spans.push(Span::styled(format!(" {label}"), p.muted()));
        }
        spans
    };
    // Drop the least important hints (just before `? help`) until they fit.
    while hints.len() > 3 && width_of(&render(&hints)) > width {
        let index = hints.len().saturating_sub(3);
        hints.remove(index);
    }
    Line::from(fit(render(&hints), width))
}

const HELP: &[(&str, &[(&str, &str)])] = &[
    (
        "Browse",
        &[
            ("↑ ↓  j k", "Move; PgUp PgDn by ten, Home End to the ends"),
            (
                "← →  Tab",
                "Switch kind: Skills, MCP, Plugins, Catalogs, Issues",
            ),
            ("1 – 5", "Jump to a kind"),
            (
                "o  I",
                "Next / previous owner group (Yours, Plugins, Built-in…)",
            ),
            ("f", "Cycle Skills → MCP → Plugins"),
            ("Enter", "Open the inspector (narrow terminals)"),
            (
                "g",
                "Other views: Overview, All, Sources, Clients, Workspaces",
            ),
        ],
    ),
    (
        "Filter",
        &[
            ("/", "Search names, descriptions, paths; Esc clears"),
            ("c", "Client facet: shows what that client actually loads"),
            ("s  O  v  t", "Scope, origin, status, transport facets"),
            ("x", "Clear every facet"),
        ],
    ),
    (
        "Act",
        &[
            ("y  e", "Copy / open the selected source path"),
            ("r", "Rescan; Esc cancels a running scan"),
            ("?  q", "This help; quit"),
        ],
    ),
];

fn draw_help(frame: &mut Frame<'_>, area: Rect, p: Palette) {
    let mut lines = Vec::new();
    // Blank lines between groups only when the terminal is tall enough.
    let entries = HELP.iter().map(|(_, keys)| keys.len() + 1).sum::<usize>() + 1;
    let roomy = usize::from(area.height) > entries + HELP.len() + 2;
    for (index, (heading, keys)) in HELP.iter().enumerate() {
        if index > 0 && roomy {
            lines.push(Line::from(""));
        }
        lines.push(Line::from(Span::styled(
            heading.to_uppercase(),
            p.muted().add_modifier(Modifier::BOLD),
        )));
        for (key, text) in *keys {
            lines.push(Line::from(vec![
                Span::styled(format!("{key:<12}"), p.accent()),
                Span::styled((*text).to_owned(), p.text()),
            ]));
        }
    }
    if roomy {
        lines.push(Line::from(""));
    }
    lines.push(Line::from(Span::styled(
        "Read-only: never runs MCP commands or contacts endpoints.",
        p.muted(),
    )));
    let height = lines.len() as u16 + 2;
    let target = centered(area, 78, height);
    frame.render_widget(Clear, target);
    frame.render_widget(
        Paragraph::new(lines)
            .block(
                panel(
                    vec![
                        Span::styled(" Keys ", p.text().add_modifier(Modifier::BOLD)),
                        Span::styled("· any key closes ", p.muted()),
                    ],
                    p,
                )
                .padding(ratatui::widgets::Padding::horizontal(1)),
            )
            .wrap(Wrap { trim: false }),
        target,
    );
}

fn draw_views_menu(frame: &mut Frame<'_>, area: Rect, app: &App, p: Palette) {
    let mut lines = Vec::new();
    for page in Page::VIEWS {
        let style = if page == app.page {
            p.accent().add_modifier(Modifier::BOLD)
        } else {
            p.text()
        };
        lines.push(Line::from(vec![
            Span::styled(format!("{}  ", page.key()), p.accent()),
            Span::styled(page.label(), style),
        ]));
    }
    lines.push(Line::from(vec![
        Span::styled("k  ", p.accent()),
        Span::styled("Back to Skills", p.text()),
    ]));
    let target = centered(area, 30, lines.len() as u16 + 2);
    frame.render_widget(Clear, target);
    frame.render_widget(
        Paragraph::new(lines).block(
            panel(
                vec![Span::styled(
                    " Go to ",
                    p.text().add_modifier(Modifier::BOLD),
                )],
                p,
            )
            .padding(ratatui::widgets::Padding::horizontal(1)),
        ),
        target,
    );
}

// ------------------------------------------------------------------ glyphs

fn kind_glyph(kind: &str) -> &'static str {
    match kind {
        "marketplace" => "▦",
        "source" => "⌂",
        "client" => "●",
        "workspace" => "▰",
        _ => "·",
    }
}

/// Stable two-letter client monograms: terminals cannot rely on inline image
/// protocols, and letters survive SSH, tmux, and `NO_COLOR`.
fn client_mark(client: &str) -> String {
    let value = client.to_ascii_lowercase();
    let known = if value == "shared" || value == "shared / neutral" {
        "SH"
    } else if value == "claude-desktop" {
        // Before the `claude` substring so Claude Desktop is not Claude Code.
        "CD"
    } else if value.contains("codex") {
        "CX"
    } else if value.contains("claude") {
        "CL"
    } else if value.contains("cursor") {
        "CU"
    } else if value.contains("copilot") {
        "CP"
    } else if value.contains("opencode") {
        "OC"
    } else if value.contains("vscode") || value.contains("visual studio code") {
        "VS"
    } else {
        ""
    };
    if !known.is_empty() {
        return known.to_owned();
    }
    // Initials of the human label: "Gemini CLI" → GC, "Windsurf" → WI.
    let label = client_label(client);
    let words = label
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect::<Vec<_>>();
    let mark = match words.as_slice() {
        [] => "??".to_owned(),
        [one] => one.chars().take(2).collect(),
        [first, second, ..] => first
            .chars()
            .take(1)
            .chain(second.chars().take(1))
            .collect(),
    };
    mark.to_ascii_uppercase()
}

#[cfg(test)]
mod tests;
