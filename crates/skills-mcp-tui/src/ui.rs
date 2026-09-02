use crate::app::{App, AppStatus};
use ratatui::Frame;
use ratatui::layout::{Constraint, Direction, Layout};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, List, ListItem, ListState, Paragraph, Wrap};

pub fn draw(frame: &mut Frame<'_>, app: &App) {
    let vertical = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3),
            Constraint::Min(4),
            Constraint::Length(2),
        ])
        .split(frame.area());
    draw_header(frame, vertical[0], app);

    let body = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(58), Constraint::Percentage(42)])
        .split(vertical[1]);
    draw_list(frame, body[0], app);
    draw_detail(frame, body[1], app);
    draw_footer(frame, vertical[2], app);
}

fn draw_header(frame: &mut Frame<'_>, area: ratatui::layout::Rect, app: &App) {
    let (status, color) = match app.status {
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
        AppStatus::Error => ("error · last snapshot retained".to_owned(), Color::Red),
    };
    let mut lines = vec![Line::from(vec![
        Span::styled(
            " Skills & MCP Visualizer TUI ",
            Style::default().add_modifier(Modifier::BOLD),
        ),
        Span::styled("  ", Style::default()),
        Span::styled(status, Style::default().fg(color)),
    ])];
    if let Some(message) = &app.message {
        lines.push(Line::from(Span::styled(
            message,
            Style::default().fg(Color::Yellow),
        )));
    }
    frame.render_widget(
        Paragraph::new(lines).block(Block::default().borders(Borders::ALL)),
        area,
    );
}

fn draw_list(frame: &mut Frame<'_>, area: ratatui::layout::Rect, app: &App) {
    let items = app
        .visible_rows
        .iter()
        .map(|row| {
            ListItem::new(Line::from(format!(
                "{:<11} {:<30} {}{}",
                row.kind,
                row.name,
                row.client,
                if row.status.is_empty() {
                    String::new()
                } else {
                    format!(" · {}", row.status)
                }
            )))
        })
        .collect::<Vec<_>>();
    let title = format!(
        "Inventory · {} · {} matches",
        app.kind.label(),
        app.visible_rows.len()
    );
    let list = List::new(items)
        .block(Block::default().title(title).borders(Borders::ALL))
        .highlight_style(Style::default().add_modifier(Modifier::REVERSED));
    let mut state = ListState::default();
    if !app.visible_rows.is_empty() {
        state.select(Some(app.selected));
    }
    frame.render_stateful_widget(list, area, &mut state);
}

fn draw_detail(frame: &mut Frame<'_>, area: ratatui::layout::Rect, app: &App) {
    let lines = if let Some(row) = app.selected_row() {
        vec![
            Line::from(Span::styled(
                row.name.as_str(),
                Style::default().add_modifier(Modifier::BOLD),
            )),
            Line::from(""),
            detail_line("Kind", &row.kind),
            detail_line("ID", &row.id),
            detail_line("Client", &row.client),
            detail_line("Scope", &row.scope),
            detail_line("Status", &row.status),
            detail_line("Origin", &row.origin),
            detail_line("Workspace", &row.workspace),
            detail_line("Transport", &row.transport),
            detail_line("Path", &row.path),
            Line::from(""),
            Line::from(row.summary.as_str()),
        ]
    } else if let Some(message) = &app.message {
        vec![Line::from(message.as_str())]
    } else {
        vec![Line::from("No matching records")]
    };
    frame.render_widget(
        Paragraph::new(lines)
            .block(Block::default().title("Details").borders(Borders::ALL))
            .wrap(Wrap { trim: false }),
        area,
    );
}

fn detail_line(label: &str, value: &str) -> Line<'static> {
    Line::from(vec![
        Span::styled(format!("{label}: "), Style::default().fg(Color::DarkGray)),
        Span::raw(value.to_owned()),
    ])
}

fn draw_footer(frame: &mut Frame<'_>, area: ratatui::layout::Rect, app: &App) {
    let text = if app.search_mode {
        format!(
            "Search: {}  ·  Enter apply  ·  Esc cancel",
            app.search_input
        )
    } else {
        "↑/↓ or j/k navigate  ·  Enter refresh  ·  / search  ·  Tab/F kind  ·  C clear  ·  R refresh  ·  Q quit".into()
    };
    frame.render_widget(
        Paragraph::new(text).block(Block::default().borders(Borders::ALL)),
        area,
    );
}
