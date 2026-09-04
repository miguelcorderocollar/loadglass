use crate::app::{App, AppStatus};
use crate::model::{Facet, Page, Row};
use ratatui::Frame;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span, Text};
use ratatui::widgets::{Block, Borders, List, ListItem, ListState, Paragraph, Wrap};

pub fn draw(frame: &mut Frame<'_>, app: &App) {
    let vertical = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(if app.search_mode { 6 } else { 5 }),
            Constraint::Min(6),
            Constraint::Length(if app.search_mode { 3 } else { 5 }),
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
    frame.render_widget(Paragraph::new(status), Rect { height: 1, ..inner });
    if inner.height < 2 {
        return;
    }

    let tabs_area = Rect {
        y: inner.y + 1,
        height: 1,
        ..inner
    };
    frame.render_widget(Paragraph::new(tab_line(app, tabs_area.width)), tabs_area);
    if inner.height < 3 {
        return;
    }

    let filters_area = Rect {
        y: inner.y + 2,
        height: inner.height.saturating_sub(2),
        ..inner
    };
    let filters = filter_line(app);
    frame.render_widget(Paragraph::new(filters), filters_area);
}

fn status_line(app: &App) -> Line<'static> {
    let (label, color) = match app.status {
        AppStatus::Empty => ("ready to scan".to_owned(), Color::DarkGray),
        AppStatus::Scanning => (format!("{} {}", app.spinner(), app.progress), Color::Yellow),
        AppStatus::Ready => (
            format!("complete · {} records", app.total_count()),
            Color::Green,
        ),
        AppStatus::Partial => (
            format!("partial · {} records", app.total_count()),
            Color::Yellow,
        ),
        AppStatus::Cancelled => (
            format!("cancelled · {} records retained", app.total_count()),
            Color::Yellow,
        ),
        AppStatus::Timeout => (
            format!("timed out · {} records retained", app.total_count()),
            Color::Yellow,
        ),
        AppStatus::Error => (
            "error · last complete snapshot retained".to_owned(),
            Color::Red,
        ),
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

fn tab_line(app: &App, width: u16) -> Line<'static> {
    let mut spans = Vec::new();
    let mut used = 0u16;
    for page in Page::ALL {
        let label = format!("[{}] {}", page.key(), compact_page_label(page));
        let separator = if spans.is_empty() { "" } else { "  " };
        let needed = separator.len() as u16 + label.len() as u16;
        if used + needed > width && !spans.is_empty() {
            spans.push(Span::styled("  ···", Style::default().fg(Color::DarkGray)));
            break;
        }
        if !separator.is_empty() {
            spans.push(Span::raw(separator.to_owned()));
        }
        let style = if page == app.page {
            Style::default()
                .fg(Color::Cyan)
                .add_modifier(Modifier::BOLD | Modifier::REVERSED)
        } else {
            Style::default().fg(Color::DarkGray)
        };
        spans.push(Span::styled(label, style));
        used += needed;
    }
    Line::from(spans)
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
        spans.push(Span::raw("  ".to_owned()));
        spans.push(Span::styled(
            format!("{label}: {}", value.unwrap_or("—")),
            Style::default().fg(value.map_or(Color::DarkGray, |_| Color::LightCyan)),
        ));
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
    let items = app.visible_rows.iter().map(list_item).collect::<Vec<_>>();
    let title = format!(
        " {} · {} of {} ",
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

fn list_item(row: &Row) -> ListItem<'static> {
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
    if !row.status.is_empty() {
        first.push(Span::styled(
            format!("  [{}]", row.status),
            Style::default().fg(status_color(&row.status)),
        ));
    }
    let mut second = Vec::new();
    for (value, color) in [
        (&row.client, client_color(&row.client)),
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
        second.push(Span::styled("  ", Style::default()));
        second.push(Span::styled(
            format!("⌂ {}", row.workspace),
            Style::default().fg(Color::Green),
        ));
    }
    ListItem::new(Text::from(vec![Line::from(first), Line::from(second)]))
}

fn draw_detail(frame: &mut Frame<'_>, area: Rect, app: &App) {
    let lines = if let Some(row) = app.selected_row() {
        detail_lines(row)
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

fn detail_lines(row: &Row) -> Vec<Line<'static>> {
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
        row.kind.to_uppercase(),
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
    for (label, value) in [
        ("ID", row.id.as_str()),
        ("Client", row.client.as_str()),
        ("Scope", row.scope.as_str()),
        ("Origin", row.origin.as_str()),
        ("Workspace", row.workspace.as_str()),
        ("Transport", row.transport.as_str()),
        ("Path", row.path.as_str()),
    ] {
        if !value.is_empty() {
            lines.push(detail_line(label, value));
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
                    Span::styled("● ", Style::default().fg(client_color(&row.client))),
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
                "Last complete snapshot",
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
            detail_line("Diagnostics", &snapshot.diagnostics.len().to_string()),
            Line::from(""),
            Line::from(Span::styled(
                "Read-only · secrets redacted · static evidence",
                Style::default().fg(Color::LightGreen),
            )),
        ]
    } else {
        vec![Line::from(
            "No snapshot yet — the first scan is in progress",
        )]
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
    let text = if app.search_mode {
        format!(
            "Search: {}  ·  Enter apply  ·  Esc cancel",
            app.search_input
        )
    } else {
        "1-0 sections · Tab/Shift-Tab pages · ↑↓/j/k move · / search · c client · s scope · o origin · v status · t transport · C clear search · x clear facets · r refresh · Esc cancel · q quit".to_owned()
    };
    frame.render_widget(
        Paragraph::new(text)
            .block(Block::default().borders(Borders::ALL))
            .style(Style::default().fg(Color::DarkGray))
            .wrap(Wrap { trim: false }),
        area,
    );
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
    if value.contains("codex") {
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
