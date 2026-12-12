//! The overview shown in the inspector pane when nothing is selected.

use super::*;

pub(super) fn draw_overview(frame: &mut Frame<'_>, area: Rect, app: &App, p: Palette) {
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
            let mut spans = chip_spans(
                &[(mark, row.client.clone())],
                &BTreeSet::new(),
                app.logos.as_ref(),
                p,
            );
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
