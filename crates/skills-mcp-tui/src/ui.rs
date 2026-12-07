//! Rendering. Layout and wording follow the Omarchy plugin
//! (`apps/omarchy/Inventory*.qml`): a header strip with the scan status,
//! kind and owner tabs with counts, a search field, one line per record, and
//! an inspector pane with OWNERSHIP / CLIENTS / LOCATION sections.
//!
//! With an Omarchy theme the panes are filled with the theme's backgrounds
//! (no box drawing) and the selected row is a `selection` bar with an accent
//! marker. With the ANSI palette nothing is filled, so the terminal's own
//! background shows; `NO_COLOR` uses only bold, dim, and reverse.

use crate::app::{App, AppStatus};
use crate::effective::Effective;
use crate::forms::{Form, FormKind, Picker};
use crate::manage;
use crate::model::{
    Owner, Page, PathContext, Row, client_label, disable_sentence, has_owner, kind_label,
    owner_sentence, remove_sentence, state_label,
};
use crate::theme::Palette;
use ratatui::Frame;
use ratatui::buffer::Buffer;
use ratatui::layout::{Alignment, Constraint, Direction, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Borders, Clear, Padding, Paragraph, Wrap};
use std::collections::BTreeSet;

/// Wide enough for the list and inspector side by side.
const SPLIT_WIDTH: u16 = 100;
/// Width of the label column in the inspector.
const LABEL_WIDTH: usize = 16;
/// Horizontal padding inside strips and panes.
const PAD: u16 = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tone {
    Text,
    Warn,
    Error,
    Muted,
}

fn tone(p: Palette, tone: Tone) -> Style {
    match tone {
        Tone::Text => p.text(),
        Tone::Warn => p.warn(),
        Tone::Error => p.error(),
        Tone::Muted => p.muted(),
    }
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

/// Word wrap; words longer than a line (paths) break anywhere.
fn wrap(text: &str, width: usize) -> Vec<String> {
    let width = width.max(1);
    let mut lines = Vec::new();
    for paragraph in text.split('\n') {
        let mut line = String::new();
        for word in paragraph.split_whitespace() {
            let word_len = word.chars().count();
            let line_len = line.chars().count();
            if line_len > 0 && line_len + 1 + word_len > width {
                lines.push(std::mem::take(&mut line));
            }
            if word_len > width {
                if !line.is_empty() {
                    lines.push(std::mem::take(&mut line));
                }
                let chars = word.chars().collect::<Vec<_>>();
                let mut chunks = chars.chunks(width).peekable();
                while let Some(chunk) = chunks.next() {
                    let chunk = chunk.iter().collect::<String>();
                    if chunks.peek().is_some() {
                        lines.push(chunk);
                    } else {
                        line = chunk;
                    }
                }
            } else {
                if !line.is_empty() {
                    line.push(' ');
                }
                line.push_str(word);
            }
        }
        lines.push(line);
    }
    lines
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

fn inset(area: Rect, horizontal: u16, vertical: u16) -> Rect {
    Rect {
        x: area.x + horizontal.min(area.width / 2),
        y: area.y + vertical.min(area.height / 2),
        width: area.width.saturating_sub(horizontal * 2),
        height: area.height.saturating_sub(vertical * 2),
    }
}

fn fill(frame: &mut Frame<'_>, area: Rect, style: Style) {
    frame.render_widget(Block::default().style(style), area);
}

/// Overlay or card container: a filled pane with a theme, else a rounded
/// border in the muted colour.
fn card(p: Palette) -> Block<'static> {
    if p.filled() {
        Block::default()
            .style(p.bg(p.panel_bg))
            .padding(Padding::new(PAD, PAD, 1, 1))
    } else {
        Block::default()
            .borders(Borders::ALL)
            .border_type(BorderType::Rounded)
            .border_style(p.muted())
            .padding(Padding::horizontal(1))
    }
}

/// Help and views overlays: one step lighter than the inspector so they
/// stand apart from it.
fn overlay(p: Palette) -> Block<'static> {
    if p.filled() {
        card(p).style(p.bg(p.selection_bg))
    } else {
        card(p)
    }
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
    let p = app.palette;
    let area = frame.area();
    fill(frame, area, p.bg(p.base_bg).patch(p.text()));
    let content_width = area.width.saturating_sub(PAD * 2) as usize;
    let header = header_lines(app, p, content_width);
    let header_height = header.len() as u16 + if p.filled() { 2 } else { 1 };
    let vertical = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(header_height),
            Constraint::Min(3),
            Constraint::Length(1),
        ])
        .split(area);
    draw_header(frame, vertical[0], header, p);
    if app.page == Page::Overview {
        draw_overview(frame, vertical[1], app, p);
    } else {
        draw_inventory(frame, vertical[1], app, p);
    }
    fill(frame, vertical[2], p.bg(p.strip_bg));
    frame.render_widget(
        Paragraph::new(footer_line(app, p, content_width)),
        inset(vertical[2], PAD, 0),
    );
    if app.views_open {
        draw_views_menu(frame, area, app, p);
    }
    if app.help_open {
        draw_help(frame, area, p);
    }
    if let Some(picker) = &app.picker {
        draw_picker(frame, area, picker, p);
    }
    if let Some(form) = &app.form {
        draw_form(frame, area, form, p);
    }
}

// ------------------------------------------------------------------ header

fn draw_header(frame: &mut Frame<'_>, area: Rect, lines: Vec<Line<'static>>, p: Palette) {
    fill(frame, area, p.bg(p.strip_bg));
    let inner = if p.filled() {
        inset(area, PAD, 1)
    } else {
        Rect {
            height: area.height.saturating_sub(1),
            ..inset(area, PAD, 0)
        }
    };
    // The search field is the last header line; give it its own fill.
    if let Some(last) = inner.height.checked_sub(1) {
        let field = Rect {
            x: inner.x.saturating_sub(1),
            y: inner.y + last,
            width: inner.width + 2,
            height: 1,
        };
        fill(frame, field, p.bg(p.panel_bg));
    }
    frame.render_widget(Paragraph::new(lines), inner);
    if !p.filled() {
        let rule = Rect {
            y: area.y + area.height.saturating_sub(1),
            height: 1,
            ..area
        };
        frame.render_widget(
            Paragraph::new(Span::styled("─".repeat(rule.width as usize), p.muted())),
            rule,
        );
    }
}

fn header_lines(app: &App, p: Palette, width: usize) -> Vec<Line<'static>> {
    let mut title = vec![
        Span::styled("✦ ", p.accent()),
        Span::styled("Skills & MCP", p.text().add_modifier(Modifier::BOLD)),
    ];
    if !app.page.is_kind() {
        title.push(Span::styled(
            format!("  ·  {}", app.page.label()),
            p.muted(),
        ));
    }
    let mut status = status_spans(app, p, false);
    if width_of(&title) + width_of(&status) + 2 > width {
        status = status_spans(app, p, true);
    }
    let mut lines = vec![spread(title, status, width)];

    let kinds = kind_tabs(app, p);
    let owners = owner_tabs(app, p);
    if owners.is_empty() {
        lines.push(Line::from(fit(kinds, width)));
    } else if width_of(&kinds) + width_of(&owners) + 4 <= width {
        lines.push(spread(kinds, owners, width));
    } else {
        lines.push(Line::from(fit(kinds, width)));
        lines.push(Line::from(fit(owners, width)));
    }
    lines.push(spread(search_spans(app, p), notice_spans(app, p), width));
    lines
}

/// Whether the scan step is shown in the middle of the screen (first scan,
/// nothing to list yet); the header and inspector then show only a spinner.
fn scan_in_centre(app: &App) -> bool {
    app.status == AppStatus::Scanning && app.records.is_empty()
}

/// Right side of the title line: scan status, then what the list shows.
/// `compact` leaves out the context estimate on narrow terminals.
fn status_spans(app: &App, p: Palette, compact: bool) -> Vec<Span<'static>> {
    let mut spans = Vec::new();
    match app.status {
        AppStatus::Scanning => {
            spans.push(Span::styled(format!("{} ", app.spinner()), p.accent()));
            if scan_in_centre(app) {
                spans.push(Span::styled("Scanning…", p.text()));
            } else {
                spans.push(Span::styled(
                    format!("Rescanning · {}", app.progress),
                    p.text(),
                ));
            }
            return spans;
        }
        AppStatus::Empty => {
            spans.push(Span::styled("No scan yet · press r to scan", p.muted()));
            return spans;
        }
        AppStatus::Error => {
            spans.push(Span::styled("! Scan failed · press r to retry", p.error()));
        }
        AppStatus::Cancelled => spans.push(Span::styled("Scan cancelled", p.warn())),
        AppStatus::Timeout => spans.push(Span::styled("Scan timed out", p.warn())),
        AppStatus::Ready | AppStatus::Partial => {}
    }
    if let Some(snapshot) = &app.snapshot {
        if !spans.is_empty() {
            spans.push(Span::styled(" · showing previous · ", p.muted()));
        }
        let time = scan_time(&snapshot.scan.completed_at, app.utc_offset);
        let shown = app.visible_rows.len();
        let mut text = if time.is_empty() {
            "Scanned".to_owned()
        } else {
            format!("Scanned {time}")
        };
        text.push_str(&format!(" · {shown} shown"));
        // What is actually in effect, when that is not simply everything.
        if app.page.has_owners() && shown > 0 {
            let active = app.active_count();
            match app.filters.client.as_deref() {
                Some(client) => {
                    text.push_str(&format!(" · {active} loaded by {}", client_label(client)));
                }
                None if active != shown => text.push_str(&format!(" · {active} active")),
                None => {}
            }
        }
        if !compact {
            text.push_str(&app.context_summary());
        }
        spans.push(Span::styled(text, p.muted()));
        if snapshot.scan.status == "partial" {
            spans.push(Span::styled(" · some sources had issues", p.warn()));
        }
    }
    if app.queued_refresh {
        spans.push(Span::styled(" · rescan queued", p.warn()));
    }
    spans
}

/// Tab count: matches, or `matches/total` while a search or facet hides
/// some records.
fn tab_count(count: usize, total: usize, filtering: bool) -> String {
    if filtering && count != total {
        format!("{count}/{total}")
    } else {
        count.to_string()
    }
}

/// A text tab like the plugin's: bold with an accent underline when active,
/// the count dimmed.
fn tab(label: &str, count: String, selected: bool, dim: bool, p: Palette) -> Vec<Span<'static>> {
    let style = if selected {
        let style = p.text().add_modifier(Modifier::BOLD | Modifier::UNDERLINED);
        match p.accent().fg {
            Some(color) => style.underline_color(color),
            None => style,
        }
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
    let filtering = app.is_filtering();
    let totals = app.kind_totals();
    let mut spans = Vec::new();
    for (index, (page, count)) in app.kind_counts().into_iter().enumerate() {
        if index > 0 {
            spans.push(Span::raw("    "));
        }
        let total = totals.get(index).map_or(count, |(_, total)| *total);
        spans.extend(tab(
            page.label(),
            tab_count(count, total, filtering),
            page == app.page,
            count == 0,
            p,
        ));
    }
    spans
}

/// Owner tabs: empty groups are hidden except Yours, All and the current one,
/// like the plugin. A group stays visible while a search hides its records,
/// so the tabs do not jump while typing.
fn owner_tabs(app: &App, p: Palette) -> Vec<Span<'static>> {
    if !app.page.has_owners() {
        return Vec::new();
    }
    let filtering = app.is_filtering();
    let totals = app.owner_totals();
    let mut spans = Vec::new();
    for (index, (owner, count)) in app.owner_counts().into_iter().enumerate() {
        let total = totals.get(index).map_or(count, |(_, total)| *total);
        let shown = total > 0 || matches!(owner, Owner::Mine | Owner::All) || owner == app.owner;
        if !shown {
            continue;
        }
        if !spans.is_empty() {
            spans.push(Span::raw("   "));
        }
        spans.extend(tab(
            owner.label(),
            tab_count(count, total, filtering),
            owner == app.owner,
            owner == Owner::Inactive || count == 0,
            p,
        ));
    }
    spans
}

fn search_spans(app: &App, p: Palette) -> Vec<Span<'static>> {
    if app.search_mode {
        return vec![
            Span::styled("⌕ ", p.accent()),
            Span::styled(app.search_input.clone(), p.text()),
            Span::styled("▏", p.accent()),
        ];
    }
    if app.search.is_empty() {
        vec![
            Span::styled("⌕ ", p.muted()),
            Span::styled("Search names, descriptions, paths…   /", p.muted()),
        ]
    } else {
        vec![
            Span::styled("⌕ ", p.accent()),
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
        spans.push(Span::styled(app.paths.text(message), style));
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
    } else if spans
        .last()
        .is_some_and(|last| last.content.trim().is_empty())
    {
        spans.pop();
    }
    spans
}

// ------------------------------------------------------------------ body

fn draw_inventory(frame: &mut Frame<'_>, area: Rect, app: &App, p: Palette) {
    if area.width >= SPLIT_WIDTH {
        let horizontal = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([Constraint::Percentage(56), Constraint::Percentage(44)])
            .split(area);
        draw_list(frame, horizontal[0], app, p);
        draw_detail(frame, horizontal[1], app, p, false);
    } else if app.detail_open && app.selected_row().is_some() {
        draw_detail(frame, area, app, p, true);
    } else {
        draw_list(frame, area, app, p);
    }
}

/// Heading above the list, or `None` when the section headers already name
/// the owner groups (the All tab). Counts live in the title line.
fn list_title(app: &App, p: Palette) -> Option<Line<'static>> {
    let sectioned =
        app.owner == Owner::All && app.visible_rows.iter().any(|row| !row.section.is_empty());
    if sectioned {
        return None;
    }
    let heading = if app.page.is_kind() && app.page.has_owners() {
        app.owner.title()
    } else {
        app.page.label()
    };
    Some(Line::from(Span::styled(
        heading.to_uppercase(),
        p.muted().add_modifier(Modifier::BOLD),
    )))
}

/// One rendered list line; `row` is the index of the record it belongs to.
struct ListLine {
    line: Line<'static>,
    row: Option<usize>,
}

fn draw_list(frame: &mut Frame<'_>, area: Rect, app: &App, p: Palette) {
    // Column 0 holds the selection marker; text starts after the padding.
    let content = Rect {
        x: area.x + PAD,
        y: area.y + 1,
        width: area.width.saturating_sub(PAD * 2),
        height: area.height.saturating_sub(1),
    };
    if content.height < 3 || content.width < 10 {
        return;
    }
    let body = match list_title(app, p) {
        Some(title) => {
            frame.render_widget(
                Paragraph::new(title),
                Rect {
                    height: 1,
                    ..content
                },
            );
            Rect {
                y: content.y + 2,
                height: content.height.saturating_sub(2),
                ..content
            }
        }
        None => content,
    };
    if app.visible_rows.is_empty() {
        draw_empty_state(frame, body, app, p);
        return;
    }
    let lines = list_lines(app, p, body.width as usize);
    let selected = lines
        .iter()
        .enumerate()
        .filter(|(_, line)| line.row == Some(app.selected))
        .map(|(index, _)| index)
        .collect::<Vec<_>>();
    let first = selected.first().copied().unwrap_or(0);
    let last = selected.last().copied().unwrap_or(0);
    let height = body.height as usize;
    let mut offset = app.list_offset.get();
    // Keep a section header above the first row of a section in view.
    let lead = if first > 0 && lines[first - 1].row.is_none() {
        first - 1
    } else {
        first
    };
    if lead < offset {
        offset = lead;
    }
    if last + 1 > offset + height {
        offset = last + 1 - height;
    }
    offset = offset.min(lines.len().saturating_sub(height));
    app.list_offset.set(offset);

    let buffer = frame.buffer_mut();
    for (index, line) in lines.iter().enumerate().skip(offset).take(height) {
        let y = body.y + (index - offset) as u16;
        let is_selected = line.row == Some(app.selected);
        if is_selected {
            paint_selection(buffer, Rect::new(area.x, y, area.width, 1), p);
        }
        buffer.set_line(body.x, y, &line.line, body.width);
        if is_selected && p.is_plain() {
            buffer.set_style(
                Rect::new(body.x, y, body.width, 1),
                Style::default().add_modifier(Modifier::REVERSED),
            );
        }
    }
}

/// Full-width selection bar with a one-column accent marker on its left.
fn paint_selection(buffer: &mut Buffer, row: Rect, p: Palette) {
    buffer.set_style(row, p.bg(p.selection_bg));
    if row.width > 0 {
        buffer.set_string(row.x, row.y, "▌", p.accent());
    }
}

fn list_lines(app: &App, p: Palette, width: usize) -> Vec<ListLine> {
    let badges = app
        .visible_rows
        .iter()
        .map(|row| badges(row, app.effective_of(row), app.owner))
        .collect::<Vec<_>>();
    let marks = app
        .visible_rows
        .iter()
        .map(client_marks)
        .collect::<Vec<_>>();
    let column = |pick: fn(&Badges) -> &Option<(String, Tone)>| {
        badges
            .iter()
            .filter_map(|badges| pick(badges).as_ref())
            .map(|(text, _)| text.chars().count())
            .max()
            .unwrap_or(0)
    };
    let badge_widths = [
        column(|b| &b.state),
        column(|b| &b.warning),
        column(|b| &b.copies),
    ];
    let marks_width = marks.iter().map(|m| chips_width(m)).max().unwrap_or(0);
    let show_summary = width >= 60;
    let mut lines = Vec::new();
    for (index, row) in app.visible_rows.iter().enumerate() {
        let previous = index.checked_sub(1).and_then(|i| app.visible_rows.get(i));
        if !row.section.is_empty() && previous.is_none_or(|prev| prev.section != row.section) {
            if !lines.is_empty() {
                lines.push(ListLine {
                    line: Line::from(""),
                    row: None,
                });
            }
            lines.push(ListLine {
                line: Line::from(Span::styled(
                    row.section.to_uppercase(),
                    p.muted().add_modifier(Modifier::BOLD),
                )),
                row: None,
            });
        }
        let selected = index == app.selected;
        lines.push(ListLine {
            line: row_line(
                row,
                app.effective_of(row),
                &badges[index],
                &marks[index],
                &RowLayout {
                    width,
                    copy_root: drifted(row).then(|| app.paths.copy_root(&row.path)),
                    badge_widths,
                    marks_width,
                },
                selected,
                p,
            ),
            row: Some(index),
        });
        if selected && show_summary {
            let subtitle = subtitle(row, &app.paths);
            if !subtitle.is_empty() {
                lines.push(ListLine {
                    line: Line::from(Span::styled(
                        format!("  {}", truncate(&subtitle, width.saturating_sub(4))),
                        p.muted(),
                    )),
                    row: Some(index),
                });
            }
        }
    }
    lines
}

struct RowLayout {
    width: usize,
    /// Folder of a copy whose content differs from same-named copies.
    copy_root: Option<String>,
    /// Widths of the state, warning, and copies columns (0 = no column).
    badge_widths: [usize; 3],
    marks_width: usize,
}

/// One line per record: state mark and name, then right-aligned badge and
/// client chips.
fn row_line(
    row: &Row,
    effective: Option<&Effective>,
    badges: &Badges,
    marks: &[(String, String)],
    layout: &RowLayout,
    selected: bool,
    p: Palette,
) -> Line<'static> {
    let faded = row.state == "inactive"
        || effective.is_some_and(|e| matches!(e.status, "shadowed" | "inactive"));
    let (mark, mark_style) = state_mark(row, effective, p);
    let mut name_style = if faded { p.muted() } else { p.text() };
    if selected {
        name_style = name_style.add_modifier(Modifier::BOLD);
    }
    let name = if row.name.is_empty() {
        "Unnamed"
    } else {
        &row.name
    };
    let mut right = Vec::new();
    for (column, badge) in [&badges.state, &badges.warning, &badges.copies]
        .into_iter()
        .enumerate()
    {
        let width = layout.badge_widths[column];
        if width == 0 {
            continue;
        }
        if !right.is_empty() {
            right.push(Span::raw("  "));
        }
        let (text, badge_tone) = badge.clone().unwrap_or((String::new(), Tone::Muted));
        right.push(Span::styled(format!("{text:>width$}"), tone(p, badge_tone)));
    }
    if layout.marks_width > 0 {
        right.push(Span::raw("  "));
        right.extend(chip_spans(marks, selected, p));
        let used = chips_width(marks);
        right.push(Span::raw(" ".repeat(layout.marks_width - used)));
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
    if let Some(root) = &layout.copy_root {
        let room = name_room.saturating_sub(used);
        if room > 8 {
            let root = truncate(&format!("  {root}"), room);
            used += root.chars().count();
            spans.push(Span::styled(root, p.muted()));
        }
    }
    spans.push(Span::raw(
        " ".repeat(layout.width.saturating_sub(used + right_width)),
    ));
    spans.extend(right);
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
        Some("disabled") => return ("○", p.text()),
        _ => {}
    }
    match row.state.as_str() {
        "disabled" => ("○", p.text()),
        "inactive" => ("◌", p.muted()),
        _ => ("●", p.accent()),
    }
}

/// Trailing columns of a row, as in the plugin list (shared glossary):
/// the state word when it is not the normal loaded state, a warning glyph
/// and word, and the copies notation.
#[derive(Debug, Default)]
struct Badges {
    state: Option<(String, Tone)>,
    warning: Option<(String, Tone)>,
    copies: Option<(String, Tone)>,
}

/// State word (`disabled`, `inactive`, `not loaded`, `shadowed`; nothing
/// when loaded or when the owner tab already says it), `⚠ secret`, and
/// `×N` / `×N ≠`.
fn badges(row: &Row, effective: Option<&Effective>, owner: Owner) -> Badges {
    let mut badges = Badges::default();
    match row.kind.as_str() {
        "diagnostic" => {
            let tone = if row.status == "error" {
                Tone::Error
            } else {
                Tone::Warn
            };
            badges.state = Some((row.status.clone(), tone));
            return badges;
        }
        "client" | "workspace" => {
            badges.state = Some((row.status.clone(), Tone::Muted));
            return badges;
        }
        "source" | "marketplace" => {
            let quiet = matches!(
                row.status.as_str(),
                "" | "available" | "configured" | "present" | "found" | "complete"
            );
            badges.state = (!quiet).then(|| (row.status.clone(), Tone::Muted));
            return badges;
        }
        _ => {}
    }
    badges.state = match effective.map(|e| e.status) {
        Some("shadowed") => Some(("shadowed".into(), Tone::Muted)),
        Some("inactive") => Some(("not loaded".into(), Tone::Muted)),
        Some("disabled") => Some(("disabled".into(), Tone::Text)),
        _ if row.state == "disabled" => Some(("disabled".into(), Tone::Text)),
        _ if row.state == "inactive" && owner != Owner::Inactive => {
            Some(("inactive".into(), Tone::Muted))
        }
        _ => None,
    };
    if row.has_secret_risk {
        badges.warning = Some(("⚠ secret".into(), Tone::Warn));
    }
    badges.copies = if drifted(row) {
        Some((format!("×{} ≠", row.copy_count), Tone::Warn))
    } else if row.locations.len() > 1 {
        Some((format!("×{}", row.locations.len()), Tone::Muted))
    } else if row.copy_count > 1 {
        Some((format!("×{}", row.copy_count), Tone::Muted))
    } else {
        None
    };
    badges
}

/// Client monograms with the client id they stand for, deduplicated; at
/// most three plus `+N`. A shared copy lists its readers.
fn client_marks(row: &Row) -> Vec<(String, String)> {
    let mut marks: Vec<(String, String)> = Vec::new();
    for client in row.clients.iter().chain(&row.compatible) {
        if client.is_empty() || client == "shared" || client == "omarchy" {
            continue;
        }
        let mark = client_mark(client);
        if !marks.iter().any(|(existing, _)| *existing == mark) {
            marks.push((mark, client.clone()));
        }
    }
    if marks.is_empty() && (row.client == "shared" || row.clients.iter().any(|c| c == "shared")) {
        marks.push(("SH".into(), "shared".into()));
    }
    if marks.len() > 3 {
        let extra = marks.len() - 3;
        marks.truncate(3);
        marks.push((format!("+{extra}"), String::new()));
    }
    marks
}

fn chips_width(marks: &[(String, String)]) -> usize {
    marks
        .iter()
        .map(|(mark, client)| {
            if client.is_empty() {
                mark.chars().count()
            } else {
                mark.chars().count() + 2
            }
        })
        .sum::<usize>()
        + marks.len().saturating_sub(1)
}

/// Small coloured chips: the client's colour on a slightly different
/// background; `+N` stays plain.
fn chip_spans(marks: &[(String, String)], selected: bool, p: Palette) -> Vec<Span<'static>> {
    let chip_bg = p.bg(if selected { p.strip_bg } else { p.panel_bg });
    let mut spans = Vec::new();
    for (index, (mark, client)) in marks.iter().enumerate() {
        if index > 0 {
            spans.push(Span::raw(" "));
        }
        if client.is_empty() {
            spans.push(Span::styled(mark.clone(), p.muted()));
        } else {
            spans.push(Span::styled(
                format!(" {mark} "),
                p.client(client).patch(chip_bg),
            ));
        }
    }
    spans
}

/// A skill whose same-named copies have different content or versions.
fn drifted(row: &Row) -> bool {
    row.kind == "skill" && row.copy_count > 1 && !matches!(row.drift.as_str(), "" | "none")
}

/// Dim second line of the selected row, like the plugin's subtitle.
fn subtitle(row: &Row, paths: &PathContext) -> String {
    let endpoint = paths.text(&row.endpoint);
    let text = match row.kind.as_str() {
        "mcp" => [row.transport.as_str(), endpoint.as_str()]
            .into_iter()
            .filter(|v| !v.is_empty())
            .collect::<Vec<_>>()
            .join(" · "),
        "plugin" => {
            let mut head = row.parts.clone();
            if !row.marketplace.is_empty() {
                head.push(row.marketplace.clone());
            }
            match (head.join(" · "), row.summary.is_empty()) {
                (head, true) => head,
                (head, false) if head.is_empty() => row.summary.clone(),
                (head, false) => format!("{head} — {}", row.summary),
            }
        }
        _ => row.summary.clone(),
    };
    let text = paths.text(&text);
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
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
    } else if !query.is_empty() || app.filters.active_count() > 0 {
        // Name what narrows the list so an empty result is never a mystery.
        let facets = app.filter_phrase();
        let headline = match (query.is_empty(), facets.is_empty()) {
            (false, true) => format!("Nothing matches “{query}”."),
            (false, false) => format!("Nothing matches “{query}” {facets}."),
            (true, _) => format!("Nothing here {facets}."),
        };
        let elsewhere = app.search_elsewhere();
        let mut hint = String::new();
        if !elsewhere.is_empty() {
            hint.push_str(&format!(
                "Found elsewhere: {elsewhere}.\nPress ←→ to switch kind or o to switch owner group.\n"
            ));
        }
        hint.push_str(match (query.is_empty(), facets.is_empty()) {
            (false, true) if elsewhere.is_empty() => {
                "Press Esc to clear the search, or o to look in other owner groups."
            }
            (false, true) => "",
            (false, false) => "x clears filters · Esc clears the search",
            (true, _) => "x clears filters",
        });
        ("∅".to_owned(), p.accent(), headline, hint)
    } else if app.page == Page::Diagnostics && has_records {
        (
            "✓".to_owned(),
            p.accent(),
            "No issues".to_owned(),
            "The last scan parsed every config.".to_owned(),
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
    let width = area.width.min(84);
    let text_height = lines
        .iter()
        .map(|line| (plain(line).chars().count().max(1) as u16).div_ceil(width.max(1)))
        .sum::<u16>();
    let target = centered(area, width, text_height + 1);
    frame.render_widget(
        Paragraph::new(lines)
            .alignment(Alignment::Center)
            .wrap(Wrap { trim: true }),
        target,
    );
}

fn draw_detail(frame: &mut Frame<'_>, area: Rect, app: &App, p: Palette, full: bool) {
    fill(frame, area, p.bg(p.panel_bg));
    if !p.filled() && !full {
        let rule = Rect { width: 1, ..area };
        frame.render_widget(
            Paragraph::new(
                (0..rule.height)
                    .map(|_| Line::from(Span::styled("│", p.muted())))
                    .collect::<Vec<_>>(),
            ),
            rule,
        );
    }
    let inner = inset(area, PAD + 1, 1);
    let width = inner.width as usize;
    let mut lines = if let Some(row) = app.selected_row() {
        let effective = app
            .filters
            .client
            .as_deref()
            .map(|client| (client, app.effective_of(row)));
        let related = Related {
            plugin: app.plugin_of(row),
            children: app.plugin_children(row),
            keys: app.snapshot_keys(row),
        };
        detail_lines(row, &app.paths, effective, &related, p, width)
    } else if app.status == AppStatus::Scanning {
        // The step is shown once, in the list or the title line.
        vec![Line::from(vec![
            Span::styled(format!("{} ", app.spinner()), p.accent()),
            Span::styled("Scanning…", p.muted()),
        ])]
    } else {
        wrap(
            "Select a record to see who installed it and how to turn it off.",
            width,
        )
        .into_iter()
        .map(|line| Line::from(Span::styled(line, p.muted())))
        .collect()
    };
    if full {
        lines.insert(
            0,
            Line::from(Span::styled("Enter back to the list", p.muted())),
        );
        lines.insert(1, Line::from(""));
    }
    let scroll = if full { app.detail_scroll } else { 0 };
    frame.render_widget(Paragraph::new(lines).scroll((scroll, 0)), inner);
}

/// `label  value`, the value wrapped under itself.
fn field_lines(
    label: &str,
    value: &str,
    style: Style,
    p: Palette,
    width: usize,
) -> Vec<Line<'static>> {
    let label_width = LABEL_WIDTH.max(label.chars().count() + 2);
    let room = width.saturating_sub(label_width).max(12);
    wrap(value, room)
        .into_iter()
        .enumerate()
        .map(|(index, chunk)| {
            let lead = if index == 0 {
                Span::styled(format!("{label:<label_width$}"), p.muted())
            } else {
                Span::raw(" ".repeat(label_width))
            };
            Line::from(vec![lead, Span::styled(chunk, style)])
        })
        .collect()
}

fn section(text: &str, p: Palette) -> [Line<'static>; 2] {
    [
        Line::from(""),
        Line::from(Span::styled(
            text.to_uppercase(),
            p.muted().add_modifier(Modifier::BOLD),
        )),
    ]
}

/// A subtle inset card (the "How" instruction).
fn card_lines(text: &str, p: Palette, width: usize) -> Vec<Line<'static>> {
    if !p.filled() {
        return wrap(text, width.saturating_sub(2))
            .into_iter()
            .map(|chunk| {
                Line::from(vec![
                    Span::styled("│ ", p.accent()),
                    Span::styled(chunk, p.text()),
                ])
            })
            .collect();
    }
    let inner = width.saturating_sub(4).max(8);
    let card_bg = p.bg(p.card_bg);
    let blank = Line::from(Span::styled(" ".repeat(width), card_bg));
    let mut lines = vec![blank.clone()];
    for chunk in wrap(text, inner) {
        let pad = width.saturating_sub(chunk.chars().count() + 2);
        lines.push(Line::from(vec![
            Span::styled("  ", card_bg),
            Span::styled(chunk, p.text().patch(card_bg)),
            Span::styled(" ".repeat(pad), card_bg),
        ]));
    }
    lines.push(blank);
    lines
}

fn push_wrapped(lines: &mut Vec<Line<'static>>, text: &str, style: Style, width: usize) {
    for chunk in wrap(text, width) {
        lines.push(Line::from(Span::styled(chunk, style)));
    }
}

/// Containment links of a record (ADR-019): the plugin a skill or MCP
/// server came with, or what a plugin contains.
#[derive(Default)]
pub(crate) struct Related<'a> {
    pub plugin: Option<&'a Row>,
    pub children: Vec<&'a Row>,
    /// Manage keys that depend on the snapshot (`L` link, `U` unlink).
    pub keys: Vec<(&'static str, &'static str)>,
}

/// Inspector. `effective` is the client facet and what that client does with
/// the record, when a client is chosen.
pub(crate) fn detail_lines(
    row: &Row,
    paths: &PathContext,
    effective: Option<(&str, Option<&Effective>)>,
    related: &Related<'_>,
    p: Palette,
    width: usize,
) -> Vec<Line<'static>> {
    if has_owner(&row.kind) {
        return owned_detail_lines(row, paths, effective, related, p, width);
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
        push_wrapped(&mut lines, &paths.text(&row.summary), p.text(), width);
    }
    if row.kind == "diagnostic" {
        lines.extend(section("Issue", p));
        let style = if row.status == "error" {
            p.error()
        } else {
            p.warn()
        };
        lines.extend(field_lines("Severity", &row.status, style, p, width));
        if !row.recovery.is_empty() {
            lines.extend(field_lines(
                "Fix",
                &paths.text(&row.recovery),
                p.text(),
                p,
                width,
            ));
        }
    }
    lines.extend(section("Details", p));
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
            lines.extend(field_lines(label, value, p.text(), p, width));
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
    related: &Related<'_>,
    p: Palette,
    width: usize,
) -> Vec<Line<'static>> {
    let state = state_label(&row.state);
    let state_style = match row.state.as_str() {
        "disabled" => p.text(),
        "inactive" => p.muted(),
        _ => p.accent(),
    };
    let owner = Owner::from_id(&row.owner).map_or("", Owner::title);
    let pill = if p.filled() {
        Span::styled(
            format!(" {state} "),
            state_style.patch(p.bg(p.selection_bg)),
        )
    } else {
        Span::styled(state.to_owned(), state_style)
    };
    let mut lines = vec![
        Line::from(vec![
            Span::styled(row.name.clone(), p.text().add_modifier(Modifier::BOLD)),
            Span::raw("  "),
            pill,
        ]),
        Line::from(Span::styled(
            format!("{}  ·  {owner}", kind_label(&row.kind)),
            p.muted(),
        )),
    ];
    if row.kind != "mcp" && !row.summary.is_empty() {
        lines.push(Line::from(""));
        push_wrapped(&mut lines, &paths.text(&row.summary), p.text(), width);
    }

    lines.extend(section("Ownership", p));
    if let Some(control) = &row.control {
        lines.extend(field_lines(
            "Installed by",
            &owner_sentence(row),
            p.text(),
            p,
            width,
        ));
        lines.extend(field_lines("State", state, state_style, p, width));
        lines.extend(field_lines(
            "Can disable",
            disable_sentence(row),
            p.text(),
            p,
            width,
        ));
        lines.extend(field_lines(
            "Can remove",
            &remove_sentence(row),
            p.text(),
            p,
            width,
        ));
        if let Some(path) = control.config_path.as_deref().filter(|p| !p.is_empty()) {
            lines.extend(field_lines(
                "Controlled in",
                &paths.display(path),
                p.text(),
                p,
                width,
            ));
        }
        if let Some(plugin) = related.plugin {
            lines.push(Line::from(vec![
                Span::styled(format!("{:<LABEL_WIDTH$}", "Part of"), p.muted()),
                Span::styled(plugin.name.clone(), p.accent().add_modifier(Modifier::BOLD)),
                Span::styled("  ·  ", p.muted()),
                Span::styled("p", p.accent().add_modifier(Modifier::BOLD)),
                Span::styled(" jumps there", p.muted()),
            ]));
        }
        let keys = manage_keys(row, &related.keys);
        if !keys.is_empty() {
            let mut spans = vec![Span::styled(
                format!("{:<LABEL_WIDTH$}", "Manage"),
                p.muted(),
            )];
            for (index, (key, label)) in keys.iter().enumerate() {
                if index > 0 {
                    spans.push(Span::styled("  ·  ", p.muted()));
                }
                spans.push(Span::styled(*key, p.accent().add_modifier(Modifier::BOLD)));
                spans.push(Span::styled(format!(" {label}"), p.text()));
            }
            lines.push(Line::from(spans));
        }
        if let Some(how) = control.how.as_deref() {
            lines.push(Line::from(""));
            lines.extend(card_lines(&paths.text(how), p, width));
        }
    } else {
        lines.extend(field_lines("State", state, state_style, p, width));
        lines.extend(field_lines(
            "Installed by",
            "No control evidence in this snapshot (older CLI)",
            p.text(),
            p,
            width,
        ));
    }

    if row.kind == "mcp" {
        lines.extend(section("Connection", p));
        let endpoint = paths.text(&row.endpoint);
        for (label, value) in [
            ("Transport", row.transport.as_str()),
            ("Endpoint", endpoint.as_str()),
        ] {
            if !value.is_empty() {
                lines.extend(field_lines(label, value, p.text(), p, width));
            }
        }
        if !row.environment_keys.is_empty() {
            lines.extend(field_lines(
                "Env keys",
                &row.environment_keys.join(", "),
                p.text(),
                p,
                width,
            ));
        }
        if row.has_secret_risk {
            lines.extend(field_lines("⚠ Secret", SECRET_WARNING, p.warn(), p, width));
        }
    }

    lines.extend(section("Clients", p));
    if let Some((client, outcome)) = effective {
        let (text, style) = match outcome {
            Some(outcome) => (
                paths.text(&outcome.sentence()),
                match outcome.status {
                    "effective" => p.accent(),
                    "disabled" => p.text(),
                    _ => p.muted(),
                },
            ),
            None => ("Not read by this client".to_owned(), p.muted()),
        };
        lines.extend(field_lines(
            &format!("For {}", client_label(client)),
            &text,
            style,
            p,
            width,
        ));
    }
    // Installed readers, always labelled "Read by" (shared glossary), then
    // the clients it was placed for that are not installed.
    let readers = row
        .clients
        .iter()
        .chain(&row.compatible)
        .filter(|client| {
            !client.is_empty()
                && *client != "shared"
                && *client != "omarchy"
                && !row.absent.contains(client)
        })
        .map(|client| client_label(client))
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect::<Vec<_>>()
        .join(", ");
    let readers = if !readers.is_empty() {
        readers
    } else if !row.absent.is_empty() {
        "No installed client".to_owned()
    } else {
        "Every client that reads the shared ~/.agents folder".to_owned()
    };
    lines.extend(field_lines("Read by", &readers, p.text(), p, width));
    if !row.absent.is_empty() {
        let absent = row
            .absent
            .iter()
            .map(|client| client_label(client))
            .collect::<Vec<_>>()
            .join(", ");
        lines.extend(field_lines(
            "Placed for",
            &format!("{absent} (not installed)"),
            p.muted(),
            p,
            width,
        ));
    }
    if let Some((always, full)) = row.context {
        lines.extend(field_lines(
            "Context",
            &format!("~{always} tokens always loaded · ~{full} when used"),
            p.text(),
            p,
            width,
        ));
    }
    if !row.lock_source.is_empty() {
        lines.extend(field_lines("Source", &row.lock_source, p.text(), p, width));
    }
    if !row.lock_file.is_empty() {
        let hash = match row.lock_hash.as_str() {
            "match" => " · matches the lock hash",
            "modified" => " · modified since install",
            _ => "",
        };
        lines.extend(field_lines(
            "Lockfile",
            &format!("{}{hash}", paths.display(&row.lock_file)),
            if row.lock_hash == "modified" {
                p.warn()
            } else {
                p.text()
            },
            p,
            width,
        ));
    }
    if row.copy_count > 1 {
        let drift = match row.drift.as_str() {
            "version" => "declared versions differ",
            "content" => "their contents differ",
            _ => "identical",
        };
        lines.extend(field_lines(
            "Copies",
            &format!(
                "{} separate files share this name — {drift}",
                row.copy_count
            ),
            if drifted(row) { p.warn() } else { p.text() },
            p,
            width,
        ));
    }
    if !row.marketplace.is_empty() {
        lines.extend(field_lines(
            "Marketplace",
            &row.marketplace,
            p.text(),
            p,
            width,
        ));
    }
    if !row.workspace.is_empty() {
        lines.extend(field_lines("Workspace", &row.workspace, p.text(), p, width));
    }

    if row.kind == "plugin" {
        lines.extend(section("Contents", p));
        if row.parts.is_empty() {
            push_wrapped(
                &mut lines,
                "No skills or MCP servers found in this plugin",
                p.muted(),
                width,
            );
        } else {
            let mut text = row.parts.join(", ");
            if !related.children.is_empty() {
                text.push_str(". Disabling the plugin turns all of these off.");
            }
            push_wrapped(&mut lines, &text, p.text(), width);
        }
        for child in &related.children {
            let (mark, style) = state_mark(child, None, p);
            lines.push(Line::from(vec![
                Span::styled(format!("{mark} "), style),
                Span::styled(format!("{:<12}", kind_label(&child.kind)), p.muted()),
                Span::styled(truncate(&child.name, width.saturating_sub(14)), p.text()),
            ]));
        }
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
                "Locations  ·  {}{}",
                row.locations.len(),
                if targets.len() == 1 {
                    " links to one file"
                } else {
                    " copies"
                }
            )
        } else {
            "Location".to_owned()
        };
        lines.extend(section(&heading, p));
        for location in &row.locations {
            let path = paths.display(&location.path);
            let link = if location.is_symlink { "  link" } else { "" };
            let mut wrapped = wrap(&path, width.saturating_sub(link.len()));
            let last = wrapped.pop().unwrap_or_default();
            for chunk in wrapped {
                lines.push(Line::from(Span::styled(chunk, p.text())));
            }
            lines.push(Line::from(vec![
                Span::styled(last, p.text()),
                Span::styled(link, p.muted()),
            ]));
        }
        if targets.len() == 1 {
            if let Some(target) = targets.into_iter().next() {
                if row.locations.iter().any(|l| l.path != target) {
                    lines.extend(field_lines(
                        "Points to",
                        &paths.display(target),
                        p.text(),
                        p,
                        width,
                    ));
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

/// Manage keys for a record, safe to destructive: link, update, unlink,
/// remove.
fn manage_keys(
    row: &Row,
    snapshot_keys: &[(&'static str, &'static str)],
) -> Vec<(&'static str, &'static str)> {
    let mut keys = manage::row_keys(row)
        .into_iter()
        .chain(snapshot_keys.iter().copied())
        .collect::<Vec<_>>();
    let rank = |key: &str| match key {
        "L" => 0,
        "u" => 1,
        "U" => 2,
        "D" => 3,
        _ => 4,
    };
    keys.sort_by_key(|(key, _)| rank(key));
    keys
}

pub(crate) const SECRET_WARNING: &str = "A literal secret is written in this config (value hidden). Move it to an environment variable.";

// ------------------------------------------------------------------ overview

fn draw_overview(frame: &mut Frame<'_>, area: Rect, app: &App, p: Palette) {
    let area = inset(area, PAD - 1, 1);
    let vertical = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(5),
            Constraint::Length(1),
            Constraint::Min(5),
        ])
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
        .spacing(1)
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
        frame.render_widget(Paragraph::new(content).block(card(p)), *rect);
    }

    let (clients_area, scan_area) = if vertical[2].width >= 90 {
        let horizontal = Layout::default()
            .direction(Direction::Horizontal)
            .spacing(1)
            .constraints([Constraint::Percentage(52), Constraint::Percentage(48)])
            .split(vertical[2]);
        (Some(horizontal[0]), horizontal[1])
    } else {
        (None, vertical[2])
    };
    if let Some(area) = clients_area {
        let rows = app
            .snapshot
            .as_ref()
            .map(|snapshot| crate::model::rows_for_page(snapshot, Page::Clients))
            .unwrap_or_default();
        let mut lines = vec![
            Line::from(Span::styled(
                "CLIENT COVERAGE",
                p.muted().add_modifier(Modifier::BOLD),
            )),
            Line::from(""),
        ];
        if rows.is_empty() {
            lines.push(Line::from(Span::styled(
                "No client evidence in this snapshot",
                p.muted(),
            )));
        }
        for row in rows {
            let mark = client_mark(&row.client);
            let mut spans = chip_spans(&[(mark, row.client.clone())], false, p);
            spans.push(Span::raw("  "));
            spans.push(Span::styled(
                format!("{:<16}", client_label(&row.name)),
                p.text().add_modifier(Modifier::BOLD),
            ));
            spans.push(Span::styled(row.summary, p.muted()));
            lines.push(Line::from(spans));
        }
        frame.render_widget(
            Paragraph::new(lines)
                .block(card(p))
                .wrap(Wrap { trim: false }),
            area,
        );
    }
    let width = scan_area.width.saturating_sub(PAD * 2 + 2) as usize;
    let mut lines = vec![
        Line::from(Span::styled(
            "SCAN & SAFETY",
            p.muted().add_modifier(Modifier::BOLD),
        )),
        Line::from(""),
    ];
    if let Some(snapshot) = &app.snapshot {
        if snapshot.scan.status == "partial" {
            lines.push(Line::from(Span::styled(
                "Partial snapshot: some sources could not be read",
                p.warn(),
            )));
        }
        for (label, value) in [
            ("Status", snapshot.scan.status.clone()),
            (
                "Producer",
                format!("{} {}", snapshot.producer.name, snapshot.producer.version),
            ),
            (
                "Host",
                format!("{} / {}", snapshot.producer.os, snapshot.producer.arch),
            ),
            ("Sources", snapshot.scan.scanned_sources.to_string()),
            ("Workspaces", snapshot.scan.workspaces.len().to_string()),
            (
                "Issues",
                format!("{} (press 5 to review)", snapshot.diagnostics.len()),
            ),
        ] {
            lines.extend(field_lines(label, &value, p.text(), p, width));
        }
        lines.push(Line::from(""));
        lines.push(Line::from(Span::styled(
            "Read-only · secrets redacted · static evidence",
            p.muted(),
        )));
    } else {
        lines.push(Line::from(vec![
            Span::styled(format!("{} ", app.spinner()), p.accent()),
            Span::styled(app.progress.clone(), p.text()),
        ]));
    }
    frame.render_widget(Paragraph::new(lines).block(card(p)), scan_area);
}

// ------------------------------------------------------------------ footer & overlays

fn footer_line(app: &App, p: Palette, width: usize) -> Line<'static> {
    let narrow = width + (PAD as usize * 2) < SPLIT_WIDTH as usize;
    let manage_hint: String;
    let mut hints: Vec<(&str, &str)> = Vec::new();
    if app.form.is_some() {
        hints.push(("Enter", "show plan"));
        hints.push(("Tab ↑↓", "next field"));
        hints.push(("Space", "toggle client"));
        hints.push(("a", "all clients"));
        hints.push(("Esc", "cancel"));
    } else if app.picker.is_some() {
        hints.push(("↑↓", "choose"));
        hints.push(("Enter", "show plan"));
        hints.push(("Esc", "cancel"));
    } else if app.help_open {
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
            if app
                .selected_row()
                .is_some_and(|row| app.plugin_of(row).is_some())
            {
                hints.push(("p", "plugin"));
            }
            hints.push(("g", "views"));
            // The selection's manage keys in one hint (safe to destructive),
            // then the add key for this kind; `?` lists the rest (K, A).
            let keys = app
                .selected_row()
                .map(|row| manage_keys(row, &app.snapshot_keys(row)))
                .unwrap_or_default();
            if !keys.is_empty() {
                manage_hint = keys
                    .iter()
                    .map(|(key, _)| *key)
                    .collect::<Vec<_>>()
                    .join(" ");
                hints.push((manage_hint.as_str(), "manage"));
            }
            if app.page == Page::Mcps {
                hints.push(("M", "add MCP"));
            } else {
                hints.push(("a", "add skill"));
            }
        }
        hints.push(("?", "help"));
        hints.push(("q", "quit"));
    }
    let render = |hints: &[(&str, &str)]| {
        let mut spans = Vec::new();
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
                "Next / previous owner group (Yours, From plugins, Built-in…)",
            ),
            ("Enter", "Open the inspector (narrow terminals)"),
            ("p", "Jump from a skill or MCP server to its plugin"),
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
            (
                "s  O  v  t",
                "Scope, origin, status, transport facets; x clears",
            ),
        ],
    ),
    (
        "Act",
        &[
            ("a  M", "Add skill; add MCP"),
            (
                "L  u  U  D",
                "Link, update, unlink, remove; D also removes an MCP you added",
            ),
            (
                "K  A",
                "Check skills for updates / update all global skills",
            ),
            ("y  e", "Copy / open the selected source path"),
            ("r", "Rescan; Esc cancels a running scan"),
            ("?  q", "This help; quit"),
        ],
    ),
];

fn draw_help(frame: &mut Frame<'_>, area: Rect, p: Palette) {
    let entries = HELP.iter().map(|(_, keys)| keys.len() + 1).sum::<usize>() + 2;
    let chrome: u16 = 2;
    // Blank lines between groups only when the terminal is tall enough.
    let roomy = usize::from(area.height) >= entries + HELP.len() + 1 + usize::from(chrome) + 2;
    let mut lines = vec![Line::from(vec![
        Span::styled("Keys", p.text().add_modifier(Modifier::BOLD)),
        Span::styled(" · any key closes", p.muted()),
    ])];
    for (heading, keys) in HELP {
        if roomy {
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
        "Changes show the CLI's plan and ask first; MCP servers are never run.",
        p.muted(),
    )));
    let height = lines.len() as u16 + chrome;
    let target = centered(area, 80, height);
    frame.render_widget(Clear, target);
    frame.render_widget(
        Paragraph::new(lines)
            .block(overlay(p))
            .wrap(Wrap { trim: false }),
        target,
    );
}

/// Bold title, muted subtitle, blank line: the head of every manage overlay.
fn overlay_head(title: &str, hint: &str, p: Palette, width: usize) -> Vec<Line<'static>> {
    let mut lines = vec![Line::from(Span::styled(
        truncate(title, width),
        p.text().add_modifier(Modifier::BOLD),
    ))];
    for chunk in wrap(hint, width) {
        lines.push(Line::from(Span::styled(chunk, p.muted())));
    }
    lines.push(Line::from(""));
    lines
}

/// Inner text width of an overlay of `width` columns.
fn overlay_inner(width: u16, p: Palette) -> usize {
    let chrome = if p.filled() { PAD * 2 } else { 4 };
    usize::from(width.saturating_sub(chrome)).max(10)
}

fn choice_line(label: String, focused: bool, p: Palette) -> Line<'static> {
    let (marker, style) = if focused {
        ("› ", p.accent().add_modifier(Modifier::BOLD))
    } else {
        ("  ", p.text())
    };
    Line::from(vec![
        Span::styled(marker, p.accent()),
        Span::styled(label, style),
    ])
}

fn draw_picker(frame: &mut Frame<'_>, area: Rect, picker: &Picker, p: Palette) {
    let width = 56;
    let inner = overlay_inner(width, p);
    let mut lines = overlay_head(&picker.title, &picker.hint, p, inner);
    for (index, client) in picker.options.iter().enumerate() {
        let label = format!("{}  {}", client_label(client), client);
        lines.push(choice_line(
            truncate(&label, inner - 2),
            index == picker.selected,
            p,
        ));
    }
    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled(
        "Enter shows the plan; nothing changes until you confirm.",
        p.muted(),
    )));
    let target = centered(area, width, lines.len() as u16 + 2);
    frame.render_widget(Clear, target);
    frame.render_widget(
        Paragraph::new(lines)
            .block(overlay(p))
            .wrap(Wrap { trim: false }),
        target,
    );
}

fn draw_form(frame: &mut Frame<'_>, area: Rect, form: &Form, p: Palette) {
    let width = 64;
    let inner = overlay_inner(width, p);
    let hint = match form.kind {
        FormKind::InstallSkill => {
            "Runs `manage skills add … --global` for the clients below; you see the plan first."
        }
        FormKind::AddMcp => {
            "Runs `manage mcp add … --global` for the clients below; you see the plan first. Secrets are never passed."
        }
    };
    let mut lines = overlay_head(form.title(), hint, p, inner);
    let input = if p.filled() {
        p.text().patch(p.bg(p.base_bg))
    } else {
        p.text().add_modifier(Modifier::UNDERLINED)
    };
    for (index, field) in form.fields.iter().enumerate() {
        let focused = form.focus == index;
        let label_style = if focused {
            p.accent().add_modifier(Modifier::BOLD)
        } else {
            p.muted()
        };
        lines.push(Line::from(Span::styled(field.label, label_style)));
        let room = inner.saturating_sub(2);
        let mut spans = vec![Span::styled(" ", input)];
        if field.value.is_empty() && !focused {
            spans.push(Span::styled(
                truncate(field.placeholder, room),
                p.muted().patch(p.bg(p.base_bg)),
            ));
        } else {
            // Keep the end of long values (and the cursor) in view.
            let count = field.value.chars().count();
            let shown: String = field
                .value
                .chars()
                .skip(count.saturating_sub(room.saturating_sub(1)))
                .collect();
            spans.push(Span::styled(shown, input));
            if focused {
                spans.push(Span::styled("█", p.accent().patch(p.bg(p.base_bg))));
            }
        }
        let used = width_of(&spans);
        if used < inner {
            spans.push(Span::styled(" ".repeat(inner - used), input));
        }
        lines.push(Line::from(spans));
        if focused && field.value.is_empty() {
            lines.push(Line::from(Span::styled(
                truncate(field.placeholder, inner),
                p.muted(),
            )));
        }
        lines.push(Line::from(""));
    }
    lines.push(Line::from(vec![
        Span::styled(
            "Clients",
            if form.client_focus().is_some() {
                p.accent().add_modifier(Modifier::BOLD)
            } else {
                p.muted()
            },
        ),
        Span::styled("  ·  Space toggles, a all", p.muted()),
    ]));
    if form.clients.is_empty() {
        lines.push(Line::from(Span::styled(
            "No installed client is supported; the tool picks its default.",
            p.warn(),
        )));
    }
    for (index, (client, on)) in form.clients.iter().enumerate() {
        let focused = form.client_focus() == Some(index);
        let label = format!("[{}] {}", if *on { "x" } else { " " }, client_label(client));
        let mut line = choice_line(label, focused, p);
        if !focused {
            if let Some(span) = line.spans.get_mut(1) {
                span.style = if *on { p.text() } else { p.muted() };
            }
        }
        lines.push(line);
    }
    lines.push(Line::from(""));
    match &form.error {
        Some(error) => {
            for chunk in wrap(error, inner) {
                lines.push(Line::from(Span::styled(chunk, p.error())));
            }
        }
        None => lines.push(Line::from(Span::styled(
            "Enter shows the plan · Esc cancels",
            p.muted(),
        ))),
    }
    let target = centered(area, width, lines.len() as u16 + 2);
    frame.render_widget(Clear, target);
    frame.render_widget(Paragraph::new(lines).block(overlay(p)), target);
}

fn draw_views_menu(frame: &mut Frame<'_>, area: Rect, app: &App, p: Palette) {
    let mut lines = vec![
        Line::from(Span::styled("Go to", p.text().add_modifier(Modifier::BOLD))),
        Line::from(""),
    ];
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
    let target = centered(area, 32, lines.len() as u16 + 2);
    frame.render_widget(Clear, target);
    frame.render_widget(Paragraph::new(lines).block(overlay(p)), target);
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
    } else if value == "grok-bot" {
        // Both Grok labels start "Grok B…"; keep their marks apart.
        "GB"
    } else if value == "grok-build" {
        "GR"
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
