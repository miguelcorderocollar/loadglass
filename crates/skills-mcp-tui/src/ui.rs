use crate::app::{App, AppStatus};
use crate::model::{
    Facet, Owner, Page, Row, client_label, disable_sentence, has_owner, kind_label, owner_sentence,
    remove_sentence, short_path, state_label,
};
use ratatui::Frame;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span, Text};
use ratatui::widgets::{Block, Borders, List, ListItem, ListState, Paragraph, Wrap};
use std::collections::BTreeSet;

pub fn draw(frame: &mut Frame<'_>, app: &App) {
    let width = frame.area().width.saturating_sub(2);
    let header_height = header_height(app, width);
    let footer_height = footer_height(app, width);
    let vertical = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(header_height),
            Constraint::Min(6),
            Constraint::Length(footer_height),
        ])
        .split(frame.area());
    draw_header(frame, vertical[0], app);

    if app.page == Page::Overview {
        draw_overview(frame, vertical[1], app);
    } else {
        draw_inventory(frame, vertical[1], app);
    }
    draw_footer(frame, vertical[2], app);
}

fn draw_header(frame: &mut Frame<'_>, area: Rect, app: &App) {
    let block = Block::default()
        .borders(Borders::ALL)
        .title(" Skills & MCP Visualizer ");
    let inner = block.inner(area);
    frame.render_widget(block, area);
    if inner.height == 0 {
        return;
    }

    let status = status_line(app);
    let status_height = wrapped_line_count(&status, inner.width).min(inner.height);
    frame.render_widget(
        Paragraph::new(status).wrap(Wrap { trim: false }),
        Rect {
            height: status_height,
            ..inner
        },
    );
    if inner.height <= status_height {
        return;
    }

    let tabs = tab_lines(app, inner.width);
    let tabs_height = tabs
        .len()
        .min(inner.height.saturating_sub(status_height + 1) as usize) as u16;
    if tabs_height == 0 {
        return;
    }
    let tabs_area = Rect {
        y: inner.y + status_height,
        height: tabs_height,
        ..inner
    };
    frame.render_widget(Paragraph::new(tabs), tabs_area);

    let mut used = status_height + tabs_height;
    if let Some(owners) = owner_line(app) {
        let owner_height =
            wrapped_line_count(&owners, inner.width).min(inner.height.saturating_sub(used + 1));
        frame.render_widget(
            Paragraph::new(owners).wrap(Wrap { trim: false }),
            Rect {
                y: inner.y + used,
                height: owner_height,
                ..inner
            },
        );
        used += owner_height;
    }

    let filters_area = Rect {
        y: inner.y + used,
        height: inner.height.saturating_sub(used),
        ..inner
    };
    let filters = filter_line(app);
    frame.render_widget(
        Paragraph::new(filters).wrap(Wrap { trim: false }),
        filters_area,
    );
}

fn header_height(app: &App, width: u16) -> u16 {
    let width = width.max(1);
    let status_rows = wrapped_line_count(&status_line(app), width);
    let tab_rows = tab_lines(app, width).len() as u16;
    let filter_rows = wrapped_line_count(&filter_line(app), width);
    let owner_rows = owner_line(app).map_or(0, |line| wrapped_line_count(&line, width));
    2u16.saturating_add(status_rows)
        .saturating_add(owner_rows)
        .saturating_add(tab_rows)
        .saturating_add(filter_rows)
}

fn footer_height(app: &App, width: u16) -> u16 {
    let width = width.max(1);
    let rows = wrapped_line_count(&Line::from(footer_text(app)), width);
    rows.saturating_add(2)
}

fn wrapped_line_count(line: &Line<'_>, width: u16) -> u16 {
    let width = usize::from(width.max(1));
    line.width().max(1).div_ceil(width) as u16
}

fn status_line(app: &App) -> Line<'static> {
    let (label, color) = match app.status {
        AppStatus::Empty => ("ready to scan".to_owned(), Color::DarkGray),
        AppStatus::Scanning => (format!("{} {}", app.spinner(), app.progress), Color::Yellow),
        AppStatus::Ready => ("complete".to_owned(), Color::Green),
        AppStatus::Partial => ("⚠ PARTIAL snapshot".to_owned(), Color::Yellow),
        AppStatus::Cancelled => (
            "cancelled · previous snapshot retained".to_owned(),
            Color::Yellow,
        ),
        AppStatus::Timeout => (
            "timed out · previous snapshot retained".to_owned(),
            Color::Yellow,
        ),
        AppStatus::Error => ("error · previous snapshot retained".to_owned(), Color::Red),
    };
    let mut spans = vec![Span::styled(label, Style::default().fg(color))];
    if app.queued_refresh {
        spans.push(Span::styled(
            "  · refresh queued",
            Style::default().fg(Color::Yellow),
        ));
    }
    if let Some(message) = &app.message {
        spans.push(Span::styled(
            format!("  · {message}"),
            Style::default().fg(Color::Yellow),
        ));
    }
    Line::from(spans)
}

fn tab_lines(app: &App, width: u16) -> Vec<Line<'static>> {
    let mut lines = Vec::new();
    let mut spans = Vec::new();
    let mut used = 0u16;
    let width = width.max(1);
    for page in Page::ALL {
        let label = format!("[{}] {}", page.key(), compact_page_label(page));
        let label_width = label.len() as u16;
        let separator_width = if spans.is_empty() { 0 } else { 2 };
        let needed = separator_width + label_width;
        if used + needed > width && !spans.is_empty() {
            lines.push(Line::from(spans));
            spans = Vec::new();
            used = 0;
        }
        if !spans.is_empty() {
            spans.push(Span::raw("  "));
            used += 2;
        }
        let style = if page == app.page {
            Style::default()
                .fg(Color::Cyan)
                .add_modifier(Modifier::BOLD | Modifier::REVERSED)
        } else {
            Style::default().fg(Color::DarkGray)
        };
        spans.push(Span::styled(label, style));
        used += label_width;
    }
    if !spans.is_empty() {
        lines.push(Line::from(spans));
    }
    lines
}

/// Owner tabs with counts, shown on pages that list owned records.
fn owner_line(app: &App) -> Option<Line<'static>> {
    if !app.page.has_owners() {
        return None;
    }
    let mut spans = vec![Span::styled(
        "Owner (o): ",
        Style::default().fg(Color::DarkGray),
    )];
    for (index, (owner, count)) in app.owner_counts().into_iter().enumerate() {
        if index > 0 {
            spans.push(Span::raw("  "));
        }
        let style = if owner == app.owner {
            Style::default()
                .fg(Color::Cyan)
                .add_modifier(Modifier::BOLD | Modifier::REVERSED)
        } else {
            Style::default().fg(Color::Gray)
        };
        spans.push(Span::styled(format!("{} {count}", owner.label()), style));
    }
    Some(Line::from(spans))
}

fn compact_page_label(page: Page) -> &'static str {
    match page {
        Page::Marketplaces => "Market.",
        Page::Diagnostics => "Diag",
        _ => page.label(),
    }
}

fn filter_line(app: &App) -> Line<'static> {
    let query = if app.search.is_empty() {
        "—".to_owned()
    } else {
        app.search.clone()
    };
    let mut spans = vec![Span::styled(
        format!("Search: {query}"),
        Style::default().fg(if app.search.is_empty() {
            Color::DarkGray
        } else {
            Color::White
        }),
    )];
    for (facet, label, value) in [
        (Facet::Client, "client", app.filters.client.as_deref()),
        (Facet::Scope, "scope", app.filters.scope.as_deref()),
        (Facet::Origin, "origin", app.filters.origin.as_deref()),
        (Facet::Status, "status", app.filters.status.as_deref()),
        (
            Facet::Transport,
            "transport",
            app.filters.transport.as_deref(),
        ),
    ] {
        let _ = facet;
        spans.push(Span::raw("  [".to_owned()));
        spans.push(Span::styled(
            format!("{label}: {}", value.unwrap_or("—")),
            Style::default().fg(value.map_or(Color::DarkGray, |_| Color::LightCyan)),
        ));
        spans.push(Span::raw("]".to_owned()));
    }
    spans.push(Span::styled(
        format!(
            "  · {} active · {} matches",
            app.filters.active_count(),
            app.visible_rows.len()
        ),
        Style::default().fg(Color::DarkGray),
    ));
    Line::from(spans)
}

fn draw_inventory(frame: &mut Frame<'_>, area: Rect, app: &App) {
    if area.width >= 96 {
        let horizontal = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([Constraint::Percentage(54), Constraint::Percentage(46)])
            .split(area);
        draw_list(frame, horizontal[0], app);
        draw_detail(frame, horizontal[1], app);
    } else {
        let vertical = Layout::default()
            .direction(Direction::Vertical)
            .constraints([Constraint::Percentage(53), Constraint::Percentage(47)])
            .split(area);
        draw_list(frame, vertical[0], app);
        draw_detail(frame, vertical[1], app);
    }
}

fn draw_list(frame: &mut Frame<'_>, area: Rect, app: &App) {
    let items = app
        .visible_rows
        .iter()
        .enumerate()
        .map(|(index, row)| {
            let previous = index
                .checked_sub(1)
                .and_then(|previous| app.visible_rows.get(previous));
            let header = (!row.section.is_empty()
                && previous.is_none_or(|previous| previous.section != row.section))
            .then_some(row.section.as_str());
            list_item(row, header)
        })
        .collect::<Vec<_>>();
    let owner = if app.page.has_owners() {
        format!(" · {}", app.owner.label())
    } else {
        String::new()
    };
    let title = format!(
        " {}{owner} · {} of {} ",
        app.page.label(),
        app.visible_rows.len(),
        app.all_rows.len()
    );
    let list = List::new(items)
        .block(Block::default().title(title).borders(Borders::ALL))
        .highlight_style(Style::default().add_modifier(Modifier::REVERSED))
        .highlight_symbol("▶ ");
    let mut state = ListState::default();
    if !app.visible_rows.is_empty() {
        state.select(Some(app.selected));
    }
    frame.render_stateful_widget(list, area, &mut state);
}

fn list_item(row: &Row, section: Option<&str>) -> ListItem<'static> {
    let glyph = kind_glyph(&row.kind);
    let kind_style = Style::default().fg(kind_color(&row.kind));
    let name = if row.name.is_empty() {
        "Unnamed"
    } else {
        &row.name
    };
    let mut first = vec![Span::styled(format!("{glyph} "), kind_style)];
    first.push(Span::styled(
        name.to_owned(),
        Style::default().add_modifier(Modifier::BOLD),
    ));
    if !row.category.is_empty() {
        first.push(Span::styled(
            format!("  · {}", row.category),
            Style::default().fg(Color::DarkGray),
        ));
    }
    if has_owner(&row.kind) {
        let state = if row.state.is_empty() {
            "active"
        } else {
            row.state.as_str()
        };
        first.push(Span::styled(
            format!("  {} {state}", state_mark(state)),
            Style::default().fg(state_color(state)),
        ));
        if let Some(owner) = Owner::from_id(&row.owner) {
            first.push(Span::styled(
                format!("  · {}", owner.label()),
                Style::default().fg(Color::DarkGray),
            ));
        }
    } else if !row.status.is_empty() {
        first.push(Span::styled(
            format!("  [{}]", row.status),
            Style::default().fg(status_color(&row.status)),
        ));
    }
    let mut second = Vec::new();
    if !row.client.is_empty() {
        second.push(Span::styled(
            format!("[{}]", client_mark(&row.client)),
            Style::default().fg(client_color(&row.client)),
        ));
        second.push(Span::styled(
            format!(" {}", row.client),
            Style::default().fg(client_color(&row.client)),
        ));
    }
    for (value, color) in [
        (&row.scope, Color::LightBlue),
        (&row.origin, Color::LightMagenta),
        (&row.transport, Color::LightYellow),
    ] {
        if value.is_empty() {
            continue;
        }
        if !second.is_empty() {
            second.push(Span::styled(" · ", Style::default().fg(Color::DarkGray)));
        }
        second.push(Span::styled(value.clone(), Style::default().fg(color)));
    }
    if !row.workspace.is_empty() {
        if !second.is_empty() {
            second.push(Span::styled(" · ", Style::default().fg(Color::DarkGray)));
        }
        second.push(Span::styled(
            format!("⌂ {}", row.workspace),
            Style::default().fg(Color::Green),
        ));
    }
    let mut lines = Vec::with_capacity(3);
    if let Some(section) = section {
        lines.push(Line::from(Span::styled(
            format!("── {section} ──"),
            Style::default()
                .fg(Color::LightCyan)
                .add_modifier(Modifier::BOLD),
        )));
    }
    lines.push(Line::from(first));
    lines.push(Line::from(second));
    ListItem::new(Text::from(lines))
}

fn draw_detail(frame: &mut Frame<'_>, area: Rect, app: &App) {
    let lines = if let Some(row) = app.selected_row() {
        detail_lines(row, &app.home)
    } else if app.status == AppStatus::Scanning {
        vec![
            Line::from(Span::styled(
                format!("{} Scanning inventory", app.spinner()),
                Style::default().fg(Color::Yellow),
            )),
            Line::from(""),
            Line::from(app.progress.as_str()),
        ]
    } else if let Some(message) = &app.message {
        vec![Line::from(message.as_str())]
    } else {
        vec![Line::from("No matching records")]
    };
    frame.render_widget(
        Paragraph::new(lines)
            .block(Block::default().title(" Details ").borders(Borders::ALL))
            .wrap(Wrap { trim: false }),
        area,
    );
}

pub(crate) fn detail_lines(row: &Row, home: &str) -> Vec<Line<'static>> {
    if has_owner(&row.kind) {
        return owned_detail_lines(row, home);
    }
    let mut lines = vec![Line::from(vec![
        Span::styled(
            format!("{} ", kind_glyph(&row.kind)),
            Style::default().fg(kind_color(&row.kind)),
        ),
        Span::styled(
            row.name.clone(),
            Style::default().add_modifier(Modifier::BOLD),
        ),
    ])];
    lines.push(Line::from(format!(
        "{}  ·  {}  ·  {}",
        kind_label(&row.kind).to_uppercase(),
        if row.status.is_empty() {
            "unknown"
        } else {
            &row.status
        },
        if row.category.is_empty() {
            "record"
        } else {
            &row.category
        }
    )));
    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled(
        "Read-only evidence · values redacted",
        Style::default().fg(Color::LightGreen),
    )));
    let path = short_path(&row.path, home);
    for (label, value) in [
        ("ID", row.id.as_str()),
        ("Client", row.client.as_str()),
        ("Scope", row.scope.as_str()),
        ("Origin", row.origin.as_str()),
        ("Workspace", row.workspace.as_str()),
        ("Path", path.as_str()),
    ] {
        if !value.is_empty() {
            lines.push(detail_line(label, value));
        }
    }
    if row.kind == "diagnostic" {
        lines.push(Line::from(""));
        lines.push(section_label("ISSUE"));
        lines.push(detail_line("Severity", &row.status));
        if !row.recovery.is_empty() {
            lines.push(detail_line("Fix", &row.recovery));
        }
    }
    if !row.summary.is_empty() {
        lines.push(Line::from(""));
        lines.push(Line::from(Span::styled(
            row.summary.clone(),
            Style::default().fg(Color::LightCyan),
        )));
    }
    lines
}

/// Inspector for skills, MCP servers and plugins. Sections and labels match
/// the plugin inspector (InventoryDetail.qml): what it is, who put it here,
/// is it on, how to turn it off, and where it lives.
fn owned_detail_lines(row: &Row, home: &str) -> Vec<Line<'static>> {
    let state = state_label(&row.state);
    let mut lines = vec![Line::from(vec![
        Span::styled(
            format!("{} ", kind_glyph(&row.kind)),
            Style::default().fg(kind_color(&row.kind)),
        ),
        Span::styled(
            row.name.clone(),
            Style::default().add_modifier(Modifier::BOLD),
        ),
        Span::styled(
            format!("  {state}"),
            Style::default().fg(state_color(&row.state)),
        ),
    ])];
    let owner = Owner::from_id(&row.owner).map_or("", Owner::title);
    lines.push(Line::from(Span::styled(
        format!("{}  ·  {owner}", kind_label(&row.kind)),
        Style::default().fg(Color::DarkGray),
    )));
    if row.kind != "mcp" && !row.summary.is_empty() {
        lines.push(Line::from(""));
        lines.push(Line::from(row.summary.clone()));
    }

    lines.push(Line::from(""));
    lines.push(section_label("OWNERSHIP"));
    if row.control.is_some() {
        lines.push(detail_line("Installed by", &owner_sentence(row)));
        lines.push(detail_line("State", state));
        lines.push(detail_line("Can disable", disable_sentence(row)));
        lines.push(detail_line("Can remove", &remove_sentence(row)));
        if let Some(how) = row.control.as_ref().and_then(|c| c.how.as_deref()) {
            lines.push(Line::from(vec![
                Span::styled("How: ", Style::default().fg(Color::DarkGray)),
                Span::styled(how.to_owned(), Style::default().fg(Color::LightYellow)),
            ]));
        }
        if let Some(path) = row
            .control
            .as_ref()
            .and_then(|c| c.config_path.as_deref())
            .filter(|path| !path.is_empty())
        {
            lines.push(detail_line("Controlled in", &short_path(path, home)));
        }
    } else {
        lines.push(detail_line("State", state));
        lines.push(detail_line(
            "Installed by",
            "No control evidence in this snapshot (older CLI)",
        ));
    }

    if row.kind == "mcp" {
        lines.push(Line::from(""));
        lines.push(section_label("CONNECTION"));
        for (label, value) in [
            ("Transport", row.transport.as_str()),
            ("Endpoint", row.endpoint.as_str()),
        ] {
            if !value.is_empty() {
                lines.push(detail_line(label, value));
            }
        }
        if !row.environment_keys.is_empty() {
            lines.push(detail_line("Env keys", &row.environment_keys.join(", ")));
        }
        if row.has_secret_risk {
            lines.push(Line::from(vec![
                Span::styled("Warning: ", Style::default().fg(Color::DarkGray)),
                Span::styled(
                    SECRET_WARNING.to_owned(),
                    Style::default().fg(Color::Yellow),
                ),
            ]));
        }
    }

    lines.push(Line::from(""));
    lines.push(section_label("CLIENTS"));
    let clients = row
        .clients
        .iter()
        .filter(|client| !client.is_empty() && *client != "shared" && *client != "omarchy")
        .map(|client| client_label(client))
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect::<Vec<_>>()
        .join(", ");
    let client_field = if row.client == "shared" {
        "Read by"
    } else {
        "Client"
    };
    lines.push(detail_line(
        client_field,
        if clients.is_empty() {
            "Shared"
        } else {
            &clients
        },
    ));
    if !row.marketplace.is_empty() {
        lines.push(detail_line("Marketplace", &row.marketplace));
    }
    if !row.workspace.is_empty() {
        lines.push(detail_line("Workspace", &row.workspace));
    }

    if !row.locations.is_empty() {
        lines.push(Line::from(""));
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
        lines.push(section_label(&if row.locations.len() > 1 {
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
        }));
        for location in &row.locations {
            let mut spans = vec![Span::raw(short_path(&location.path, home))];
            if location.is_symlink {
                spans.push(Span::styled("  link", Style::default().fg(Color::DarkGray)));
            }
            lines.push(Line::from(spans));
        }
        if targets.len() == 1 {
            if let Some(target) = targets.into_iter().next() {
                if row.locations.iter().any(|l| l.path != target) {
                    lines.push(detail_line("Points to", &short_path(target, home)));
                }
            }
        }
    }
    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled(
        "Read-only evidence · values redacted",
        Style::default().fg(Color::LightGreen),
    )));
    lines
}

pub(crate) const SECRET_WARNING: &str = "A literal secret is written in this config (value hidden). Move it to an environment variable.";

fn section_label(text: &str) -> Line<'static> {
    Line::from(Span::styled(
        text.to_owned(),
        Style::default()
            .fg(Color::Gray)
            .add_modifier(Modifier::BOLD),
    ))
}

fn state_mark(state: &str) -> &'static str {
    match state {
        "disabled" => "○",
        "inactive" => "◌",
        _ => "●",
    }
}

fn state_color(state: &str) -> Color {
    match state {
        "disabled" => Color::Yellow,
        "inactive" => Color::DarkGray,
        _ => Color::Green,
    }
}

fn detail_line(label: &str, value: &str) -> Line<'static> {
    Line::from(vec![
        Span::styled(format!("{label}: "), Style::default().fg(Color::DarkGray)),
        Span::raw(value.to_owned()),
    ])
}

fn draw_overview(frame: &mut Frame<'_>, area: Rect, app: &App) {
    let vertical = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(5), Constraint::Min(7)])
        .split(area);
    draw_metrics(frame, vertical[0], app);

    if vertical[1].width >= 90 {
        let horizontal = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([Constraint::Percentage(52), Constraint::Percentage(48)])
            .split(vertical[1]);
        draw_client_summary(frame, horizontal[0], app);
        draw_scan_summary(frame, horizontal[1], app);
    } else {
        draw_scan_summary(frame, vertical[1], app);
    }
}

fn draw_metrics(frame: &mut Frame<'_>, area: Rect, app: &App) {
    let widths = [
        app.page_count(Page::Skills),
        app.page_count(Page::Mcps),
        app.page_count(Page::Plugins),
        app.page_count(Page::Marketplaces),
        app.page_count(Page::Clients),
        app.page_count(Page::Workspaces),
    ];
    let constraints = [
        Constraint::Percentage(17),
        Constraint::Percentage(17),
        Constraint::Percentage(17),
        Constraint::Percentage(17),
        Constraint::Percentage(16),
        Constraint::Percentage(16),
    ];
    let cards = Layout::default()
        .direction(Direction::Horizontal)
        .constraints(constraints)
        .split(area);
    for ((rect, page), count) in cards
        .iter()
        .zip([
            Page::Skills,
            Page::Mcps,
            Page::Plugins,
            Page::Marketplaces,
            Page::Clients,
            Page::Workspaces,
        ])
        .zip(widths)
    {
        let color = page_color(page);
        let content = vec![
            Line::from(Span::styled(
                format!("{count}"),
                Style::default().fg(color).add_modifier(Modifier::BOLD),
            )),
            Line::from(page.label()),
        ];
        frame.render_widget(
            Paragraph::new(content).block(
                Block::default()
                    .borders(Borders::ALL)
                    .title(page.key().to_string()),
            ),
            *rect,
        );
    }
}

fn draw_client_summary(frame: &mut Frame<'_>, area: Rect, app: &App) {
    let rows = app
        .snapshot
        .as_ref()
        .map(|snapshot| crate::model::rows_for_page(snapshot, Page::Clients))
        .unwrap_or_default();
    let lines = if rows.is_empty() {
        vec![Line::from("No client evidence in this snapshot")]
    } else {
        rows.into_iter()
            .map(|row| {
                Line::from(vec![
                    Span::styled(
                        format!("[{}] ", client_mark(&row.client)),
                        Style::default().fg(client_color(&row.client)),
                    ),
                    Span::styled(row.name, Style::default().add_modifier(Modifier::BOLD)),
                    Span::raw(format!("  · {}", row.summary)),
                ])
            })
            .collect()
    };
    frame.render_widget(
        Paragraph::new(lines)
            .block(
                Block::default()
                    .title(" Client coverage ")
                    .borders(Borders::ALL),
            )
            .wrap(Wrap { trim: false }),
        area,
    );
}

fn draw_scan_summary(frame: &mut Frame<'_>, area: Rect, app: &App) {
    let lines = if let Some(snapshot) = &app.snapshot {
        vec![
            Line::from(Span::styled(
                if snapshot.scan.status == "partial" {
                    "⚠ Partial snapshot: some sources could not be read"
                } else {
                    "Latest snapshot"
                },
                Style::default().add_modifier(Modifier::BOLD),
            )),
            detail_line("Status", &snapshot.scan.status),
            detail_line(
                "Producer",
                &format!("{} {}", snapshot.producer.name, snapshot.producer.version),
            ),
            detail_line(
                "Host",
                &format!("{} / {}", snapshot.producer.os, snapshot.producer.arch),
            ),
            detail_line("Sources", &snapshot.scan.scanned_sources.to_string()),
            detail_line("Workspaces", &snapshot.scan.workspaces.len().to_string()),
            detail_line(
                "Diagnostics",
                &format!("{} (press 0 to review)", snapshot.diagnostics.len()),
            ),
            Line::from(""),
            Line::from(Span::styled(
                "Read-only · secrets redacted · static evidence",
                Style::default().fg(Color::LightGreen),
            )),
        ]
    } else {
        vec![
            Line::from(Span::styled(
                format!("{} No snapshot yet — scanning", app.spinner()),
                Style::default().fg(Color::Yellow),
            )),
            Line::from(app.progress.clone()),
        ]
    };
    frame.render_widget(
        Paragraph::new(lines)
            .block(
                Block::default()
                    .title(" Scan & safety ")
                    .borders(Borders::ALL),
            )
            .wrap(Wrap { trim: false }),
        area,
    );
}

fn draw_footer(frame: &mut Frame<'_>, area: Rect, app: &App) {
    let text = footer_text(app);
    frame.render_widget(
        Paragraph::new(text)
            .block(Block::default().borders(Borders::ALL))
            .style(Style::default().fg(Color::DarkGray))
            .wrap(Wrap { trim: false }),
        area,
    );
}

fn footer_text(app: &App) -> String {
    if app.search_mode {
        format!(
            "Search: {}  ·  Enter apply  ·  Esc cancel",
            app.search_input
        )
    } else {
        let actions = app
            .selected_row()
            .filter(|row| !row.path.is_empty())
            .map_or("", |_| " · y copy path · e open path");
        format!(
            "1-0 sections · Tab/Shift-Tab pages · f kind · o/I owner · ↑↓/j/k move · / search · c client · s scope · O origin · v status · t transport · C clear search · x clear facets · r refresh · Esc cancel · q quit{actions}"
        )
    }
}

fn kind_glyph(kind: &str) -> &'static str {
    match kind {
        "skill" => "✦",
        "mcp" => "◆",
        "plugin" => "◇",
        "marketplace" => "▦",
        "source" => "⌂",
        "diagnostic" => "!",
        "client" => "●",
        "workspace" => "▰",
        _ => "·",
    }
}

fn kind_color(kind: &str) -> Color {
    match kind {
        "skill" => Color::Magenta,
        "mcp" => Color::Blue,
        "plugin" => Color::Cyan,
        "marketplace" => Color::Yellow,
        "source" => Color::DarkGray,
        "diagnostic" => Color::Red,
        "client" => Color::Green,
        "workspace" => Color::LightGreen,
        _ => Color::Gray,
    }
}

fn page_color(page: Page) -> Color {
    match page {
        Page::Skills => Color::Magenta,
        Page::Mcps => Color::Blue,
        Page::Plugins => Color::Cyan,
        Page::Marketplaces => Color::Yellow,
        Page::Sources => Color::DarkGray,
        Page::Diagnostics => Color::Red,
        Page::Clients => Color::Green,
        Page::Workspaces => Color::LightGreen,
        _ => Color::White,
    }
}

fn status_color(status: &str) -> Color {
    let value = status.to_ascii_lowercase();
    if value.contains("invalid") || value.contains("error") || value.contains("critical") {
        Color::Red
    } else if value.contains("disabled") || value.contains("missing") || value.contains("warn") {
        Color::Yellow
    } else if value.contains("available")
        || value.contains("complete")
        || value.contains("configured")
    {
        Color::Green
    } else {
        Color::DarkGray
    }
}

fn client_color(client: &str) -> Color {
    let value = client.to_ascii_lowercase();
    if value == "shared" || value == "shared / neutral" {
        Color::Gray
    } else if value.contains("codex") {
        Color::LightCyan
    } else if value.contains("claude") {
        Color::LightMagenta
    } else if value.contains("cursor") {
        Color::LightGreen
    } else if value.contains("code") || value.contains("copilot") {
        Color::LightBlue
    } else if value.contains("open") {
        Color::LightYellow
    } else {
        Color::White
    }
}

// Terminals cannot depend on inline SVG/image protocols, so use stable ASCII
// monograms alongside the full client name. This preserves a visual identity
// cue over SSH, tmux, and plain ANSI terminals without adding a renderer.
fn client_mark(client: &str) -> &'static str {
    let value = client.to_ascii_lowercase();
    if value == "shared" || value == "shared / neutral" {
        "SH"
    } else if value == "claude-desktop" {
        // Checked before the `claude` substring so Claude Desktop is not
        // shown as Claude Code.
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
        "??"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_app() -> App {
        // The UI helpers only need navigation state. The short-lived scan is
        // cancelled when the test app is dropped.
        App::new("definitely-not-installed-skills-cli".into(), None)
    }

    #[test]
    fn tabs_wrap_without_hiding_pages() {
        let app = test_app();
        let lines = tab_lines(&app, 40);
        let labels = lines
            .iter()
            .flat_map(|line| line.spans.iter())
            .map(|span| span.content.as_ref())
            .collect::<String>();

        assert!(
            lines.len() > 1,
            "narrow tabs should wrap onto multiple rows"
        );
        for page in Page::ALL {
            assert!(
                labels.contains(&format!("[{}]", page.key())),
                "missing {} tab",
                page.label()
            );
        }
    }

    #[test]
    fn layout_helpers_grow_for_wrapped_content() {
        let app = test_app();
        assert!(header_height(&app, 80) > header_height(&app, 240));
        assert!(footer_height(&app, 80) > footer_height(&app, 240));
    }

    #[test]
    fn client_marks_are_stable_and_terminal_safe() {
        assert_eq!(client_mark("github-copilot"), "CP");
        assert_eq!(client_mark("claude-code"), "CL");
        assert_eq!(client_mark("OpenCode"), "OC");
        assert_eq!(client_mark("shared"), "SH");
        assert_eq!(client_mark("unknown-client"), "??");
    }

    fn detail_text(name: &str, page: Page) -> String {
        let snapshot = crate::fixture::snapshot("complete");
        let rows = crate::model::rows_for_page(&snapshot, page);
        let row = rows.iter().find(|row| row.name == name).expect("record");
        detail_lines(row, crate::fixture::HOME)
            .iter()
            .map(|line| {
                line.spans
                    .iter()
                    .map(|span| span.content.as_ref())
                    .collect::<String>()
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    #[test]
    fn mcp_detail_uses_plugin_wording_and_hides_secret_values() {
        let text = detail_text("github", Page::Mcps);
        for expected in [
            "Disabled",
            "OWNERSHIP",
            "Installed by: The github plugin",
            "Can disable: Only by disabling its plugin",
            "Can remove: Only by uninstalling its plugin",
            "CONNECTION",
            "Transport: http",
            "Env keys: GITHUB_TOKEN",
            SECRET_WARNING,
            "Client: Claude Code",
            "~/.claude/plugins/github/.mcp.json",
        ] {
            assert!(text.contains(expected), "missing `{expected}` in:\n{text}");
        }
        assert!(!text.contains("/home/tester"), "home must be shortened");
    }

    #[test]
    fn skill_detail_shows_control_how_and_every_location() {
        let text = detail_text("imagegen", Page::Skills);
        assert!(text.contains("Installed by: Codex, built in"), "{text}");
        assert!(text.contains("Can disable: Per client"));
        assert!(text.contains("Can remove: No"));
        assert!(text.contains("How: Set enabled = false under [[skills.config]] in config.toml"));
        assert!(text.contains("Controlled in: ~/.codex/config.toml"));

        let text = detail_text("deploy", Page::Skills);
        assert!(text.contains("Installed by: You"), "{text}");
        assert!(text.contains("LOCATIONS  ·  2 LINKS TO ONE FILE"));
        assert!(text.contains("~/.claude/skills/deploy/SKILL.md  link"));
        assert!(text.contains("Client: Claude Code, Codex"));
    }

    #[test]
    fn diagnostic_detail_shows_fix() {
        let text = detail_text("unreadable-source", Page::Diagnostics);
        assert!(text.contains("Severity: warning"));
        assert!(text.contains("Fix: Check file permissions"));
    }
}
