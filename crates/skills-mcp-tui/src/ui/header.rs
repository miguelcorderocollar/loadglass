//! Header: the title row, search field, kind and owner tabs, and the
//! scan and update status shown beside them.

use super::*;

/// Title, search field, and buttons. On tall terminals the field and the
/// buttons are rounded boxes three rows high; otherwise one row.
pub(super) fn draw_header(frame: &mut Frame<'_>, area: Rect, app: &App, p: Palette) {
    let tall = area.height >= 3;
    let mid = area.y + area.height / 2;
    let show_title = area.width >= 56;
    let show_buttons = area.width >= 64;
    let mut x = area.x;
    if show_title {
        let mut title = vec![
            Span::styled("◒ ", p.accent()),
            Span::styled("Loadglass", p.text().add_modifier(Modifier::BOLD)),
        ];
        if !app.page.is_kind() {
            title.push(Span::styled(
                format!("  ·  {}", app.page.label()),
                p.muted(),
            ));
        }
        let title_width = width_of(&title) as u16;
        let drawn = put(frame.buffer_mut(), x, mid, title, title_width);
        x = drawn.x + drawn.width + 2;
    }
    let scanning = app.is_scanning();
    let rescan_label = if scanning {
        format!("{} Scan", app.spinner())
    } else {
        "Rescan".to_owned()
    };
    let buttons: Vec<(Hit, Vec<Span<'static>>)> = vec![
        (
            Hit::Add,
            vec![
                Span::styled("+", p.accent().add_modifier(Modifier::BOLD)),
                Span::styled(" Add", p.text()),
            ],
        ),
        (
            Hit::Rescan,
            vec![Span::styled(
                rescan_label,
                if scanning { p.accent() } else { p.text() },
            )],
        ),
    ];
    let buttons_width: u16 = if show_buttons {
        buttons
            .iter()
            .map(|(_, label)| width_of(label) as u16 + 4 + 1)
            .sum()
    } else {
        0
    };
    let right = area.x + area.width;
    let search = Rect {
        x,
        y: area.y,
        width: right.saturating_sub(x + buttons_width),
        height: area.height,
    };
    draw_search(frame, search, app, p, tall);
    if show_buttons {
        let mut bx = search.x + search.width + 1;
        for (target, label) in buttons {
            let width = width_of(&label) as u16 + 4;
            let rect = Rect::new(bx, area.y, width, area.height);
            if tall {
                frame.render_widget(
                    Paragraph::new(Line::from(label)).block(
                        Block::bordered()
                            .border_type(BorderType::Rounded)
                            .border_style(p.line())
                            .padding(Padding::horizontal(1)),
                    ),
                    rect,
                );
            } else if p.filled() {
                let mut spans = vec![Span::styled(" ", p.bg(p.card_bg))];
                spans.extend(label.into_iter().map(|s| {
                    let style = s.style.patch(p.bg(p.card_bg));
                    s.style(style)
                }));
                spans.push(Span::styled(" ", p.bg(p.card_bg)));
                put(frame.buffer_mut(), bx + 1, mid, spans, width - 1);
            } else {
                let mut spans = vec![Span::styled("[", p.line())];
                spans.extend(label);
                spans.push(Span::styled("]", p.line()));
                put(frame.buffer_mut(), bx + 1, mid, spans, width - 1);
            }
            hit(app, rect, target);
            bx += width + 1;
        }
    }
}

fn draw_search(frame: &mut Frame<'_>, area: Rect, app: &App, p: Palette, tall: bool) {
    if area.width < 8 {
        return;
    }
    hit(app, area, Hit::Search);
    let border = if app.search_mode {
        p.accent()
    } else {
        p.line()
    };
    let field_bg = p.bg(p.strip_bg);
    let inner = if tall {
        frame.render_widget(
            Block::bordered()
                .border_type(BorderType::Rounded)
                .border_style(border)
                .style(field_bg),
            area,
        );
        inset(area, 2, 1)
    } else {
        let row = Rect {
            y: area.y + area.height / 2,
            height: 1,
            ..area
        };
        fill(frame, row, field_bg);
        inset(row, 1, 0)
    };
    let width = usize::from(inner.width);
    let mut spans = search_spans(app, p);
    if !app.search_mode && app.search.is_empty() && width_of(&spans) > width {
        spans = vec![
            Span::styled("⌕ ", p.muted()),
            Span::styled("Search   /", p.muted()),
        ];
    }
    let line = spread(spans, search_hint(app, p), width);
    frame.render_widget(Paragraph::new(line), inner);
}

/// Whether owner tabs go on their own row (they do not fit beside the
/// kind tabs).
pub(super) fn tabs_split(app: &App, p: Palette, width: u16) -> bool {
    let owners = owner_tabs(app, p);
    !owners.is_empty()
        && tabs_width(&kind_tabs(app, p)) + tabs_width(&owners) + 4 > usize::from(width)
}

/// Whether the screen is drawn without a header status line: the scan step
/// is shown in the middle of the screen (first scan, nothing to list yet).
fn scan_in_centre(app: &App) -> bool {
    app.status == AppStatus::Scanning && app.records.is_empty()
}

/// The update check while it runs ("⠋ Checking for updates · step 3 of 4 ·
/// Checking skills from source: …"), else "↑ 3 updates · A update all ·
/// checked 5 min ago" on the Skills page when the last check found some.
fn update_spans(app: &App, p: Palette, compact: bool) -> Vec<Span<'static>> {
    if let Some(check) = &app.update_check {
        let number = crate::updates::STEPS
            .iter()
            .position(|s| *s == check.step)
            .unwrap_or(0)
            + 1;
        let mut text = format!(
            "Checking for updates · step {number} of {}",
            crate::updates::STEPS.len()
        );
        if !compact && !check.detail.is_empty() {
            text.push_str(&format!(" · {}", app.paths.text(&check.detail)));
        }
        return vec![
            Span::styled(format!("{} ", app.spinner()), p.accent()),
            Span::styled(text, p.text()),
            Span::styled("  ·  ", p.muted()),
        ];
    }
    let count = app.update_count();
    let failed = app.updates.as_ref().and_then(|u| u.failed_line());
    if app.page != Page::Skills || (count == 0 && failed.is_none()) {
        return Vec::new();
    }
    let mut spans = Vec::new();
    if count > 0 {
        spans.push(Span::styled(
            format!("↑ {count} update{}", if count == 1 { "" } else { "s" }),
            p.accent().add_modifier(Modifier::BOLD),
        ));
        spans.push(Span::styled(" · ", p.muted()));
        spans.extend(keycap("A", p));
        spans.push(Span::styled(" update all", p.muted()));
    } else {
        spans.push(Span::styled(
            "✓ All checked skills are up to date",
            p.muted(),
        ));
    }
    if let Some(failed) = failed {
        spans.push(Span::styled(" · ", p.muted()));
        spans.push(Span::styled(app.paths.text(&failed), p.warn()));
    }
    let ago = app
        .updates
        .as_ref()
        .and_then(|u| u.checked_ago(crate::updates::now_seconds()));
    if let Some(ago) = ago {
        spans.push(Span::styled(format!(" · {ago}"), p.muted()));
    }
    spans.push(Span::styled("  ·  ", p.muted()));
    spans
}

pub(super) fn status_spans(app: &App, p: Palette, compact: bool) -> Vec<Span<'static>> {
    // The update hint leads; the scan status after it reads as before.
    let mut spans = crate::version::spans(app.new_version.as_deref(), p, compact);
    spans.extend(update_spans(app, p, compact));
    spans.extend(scan_status_spans(app, p, compact));
    spans
}

/// The scan in a few words: the last scan time (amber when partial), or
/// why there is none. A running rescan is the bottom-right overlay
/// ([`draw_scan_toast`]); the first scan is in the middle of the screen.
fn scan_status_spans(app: &App, p: Palette, _compact: bool) -> Vec<Span<'static>> {
    let mut spans = Vec::new();
    match app.status {
        AppStatus::Scanning if scan_in_centre(app) => {
            spans.push(Span::styled(format!("{} ", app.spinner()), p.accent()));
            spans.push(Span::styled("Scanning…", p.text()));
            return spans;
        }
        AppStatus::Empty => {
            spans.push(Span::styled("No scan yet · press r to scan", p.muted()));
            return spans;
        }
        AppStatus::Error if app.snapshot.is_none() => {
            spans.push(Span::styled("! Scan failed · press r to retry", p.error()));
            return spans;
        }
        _ => {}
    }
    if let Some(snapshot) = &app.snapshot {
        let time = scan_time(&snapshot.scan.completed_at, app.utc_offset);
        let text = if time.is_empty() {
            "Scanned".to_owned()
        } else {
            format!("Scanned {time}")
        };
        let style = match app.status {
            AppStatus::Error => p.error(),
            AppStatus::Partial | AppStatus::Cancelled | AppStatus::Timeout => p.warn(),
            _ if snapshot.scan.status == "partial" => p.warn(),
            _ => p.muted(),
        };
        spans.push(Span::styled(text, style));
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

/// A tab like the plugin's: the label with its count dimmed; the selected
/// tab is one pill, bold on the accent tint (reversed without a theme), the
/// same selected state as the desktop app's tabs and client chips.
pub(super) struct Tab {
    target: Hit,
    label: String,
    count: String,
    selected: bool,
    dim: bool,
}

impl Tab {
    fn width(&self) -> usize {
        self.label.chars().count() + 1 + self.count.chars().count() + 2
    }

    fn spans(&self, p: Palette) -> Vec<Span<'static>> {
        let (label, count) = if self.selected {
            (
                p.text().add_modifier(Modifier::BOLD),
                p.accent().add_modifier(Modifier::BOLD),
            )
        } else if self.dim {
            (p.muted(), p.muted())
        } else {
            (p.text(), p.muted())
        };
        let bg = if self.selected {
            selected_fill(p)
        } else {
            Style::default()
        };
        vec![
            Span::styled(" ", bg),
            Span::styled(self.label.clone(), label.patch(bg)),
            Span::styled(format!(" {}", self.count), count.patch(bg)),
            Span::styled(" ", bg),
        ]
    }
}

fn tabs_width(tabs: &[Tab]) -> usize {
    tabs.iter().map(Tab::width).sum::<usize>() + tabs.len().saturating_sub(1)
}

fn kind_tabs(app: &App, _p: Palette) -> Vec<Tab> {
    let filtering = app.is_filtering();
    let totals = app.kind_totals();
    app.kind_counts()
        .into_iter()
        .enumerate()
        .map(|(index, (page, count))| {
            let total = totals.get(index).map_or(count, |(_, total)| *total);
            Tab {
                target: Hit::Kind(page),
                label: page.label().to_owned(),
                count: tab_count(count, total, filtering),
                selected: page == app.page,
                dim: count == 0,
            }
        })
        .collect()
}

/// Owner tabs: empty groups are hidden except Yours, All and the current one,
/// like the plugin. A group stays visible while a search hides its records,
/// so the tabs do not jump while typing.
fn owner_tabs(app: &App, _p: Palette) -> Vec<Tab> {
    if !app.page.has_owners() {
        return Vec::new();
    }
    let filtering = app.is_filtering();
    let totals = app.owner_totals();
    app.owner_counts()
        .into_iter()
        .enumerate()
        .filter_map(|(index, (owner, count))| {
            let total = totals.get(index).map_or(count, |(_, total)| *total);
            let shown =
                total > 0 || matches!(owner, Owner::Mine | Owner::All) || owner == app.owner;
            shown.then(|| Tab {
                target: Hit::Owner(owner),
                label: owner.label().to_owned(),
                count: tab_count(count, total, filtering),
                selected: owner == app.owner,
                dim: owner == Owner::Inactive || count == 0,
            })
        })
        .collect()
}

/// Kind tabs on the left and owner tabs on the right, on one row; when they
/// do not fit, the owner group moves to the next row, left-aligned under
/// the kinds.
pub(super) fn draw_tabs(frame: &mut Frame<'_>, area: Rect, app: &App, p: Palette, split: bool) {
    let kinds = kind_tabs(app, p);
    let owners = owner_tabs(app, p);
    draw_tab_row(frame, area.x, area.y, area.width, &kinds, app, p);
    if owners.is_empty() {
        return;
    }
    if split {
        draw_tab_row(frame, area.x, area.y + 1, area.width, &owners, app, p);
    } else {
        let width = tabs_width(&owners) as u16;
        let x = area.x + area.width.saturating_sub(width);
        draw_tab_row(frame, x, area.y, width, &owners, app, p);
    }
}

fn draw_tab_row(
    frame: &mut Frame<'_>,
    x: u16,
    y: u16,
    max: u16,
    tabs: &[Tab],
    app: &App,
    p: Palette,
) {
    let right = x + max;
    let mut cx = x;
    for tab in tabs {
        if cx >= right {
            break;
        }
        let room = right - cx;
        let drawn = put(frame.buffer_mut(), cx, y, tab.spans(p), room);
        hit(app, drawn, tab.target.clone());
        cx += drawn.width + 1;
    }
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
        ]
    }
}

/// Right end of the search field: how to leave or clear it.
fn search_hint(app: &App, p: Palette) -> Vec<Span<'static>> {
    if app.search_mode {
        vec![Span::styled("Enter apply · Esc cancel", p.muted())]
    } else if !app.search.is_empty() {
        vec![Span::styled("Esc clears  ✕", p.muted())]
    } else {
        Vec::new()
    }
}
