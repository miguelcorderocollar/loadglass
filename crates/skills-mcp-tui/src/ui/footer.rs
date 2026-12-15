//! The footer: the scan time and messages beside a few keycap hints (`?`
//! lists the rest), and the bottom-right overlay of a running or failed
//! rescan.

use super::*;

/// Space between footer hints.
const HINT_GAP: &str = "   ";

/// Status and message on the left, keycaps on the right; two rows when
/// they do not fit side by side.
fn footer_parts(app: &App, p: Palette, width: usize) -> (Vec<Span<'static>>, Line<'static>) {
    let mut status = Vec::new();
    // A failed rescan's error is in its overlay, with the action.
    let message = app.message.as_ref().filter(|_| !error_toast(app));
    if let Some(message) = message {
        let style = if app.status == AppStatus::Error {
            p.error()
        } else {
            p.warn()
        };
        status.push(Span::styled(app.paths.text(message), style));
        status.push(Span::styled("  ·  ", p.muted()));
    }
    let full = status_spans(app, p, false);
    let compact = status_spans(app, p, true);
    let keys = footer_line(app, p, width);
    if width_of(&status) + width_of(&full) + 4 + keys.width() <= width {
        status.extend(full);
    } else {
        status.extend(compact);
    }
    (status, keys)
}

pub(super) fn footer_height(app: &App, p: Palette, width: u16) -> u16 {
    let (status, keys) = footer_parts(app, p, usize::from(width));
    if width_of(&status) + 4 + keys.width() <= usize::from(width) {
        1
    } else {
        2
    }
}

pub(super) fn draw_footer(frame: &mut Frame<'_>, area: Rect, app: &App, p: Palette) {
    let width = usize::from(area.width);
    let (status, keys) = footer_parts(app, p, width);
    let buffer = frame.buffer_mut();
    if area.height >= 2 {
        put(buffer, area.x, area.y, status, area.width);
        buffer.set_line(area.x, area.y + 1, &keys, area.width);
    } else {
        let keys_width = keys.width() as u16;
        buffer.set_line(
            area.x + area.width.saturating_sub(keys_width),
            area.y,
            &keys,
            keys_width,
        );
        put(
            buffer,
            area.x,
            area.y,
            status,
            area.width.saturating_sub(keys_width + 4),
        );
    }
}

pub(super) fn footer_line(app: &App, p: Palette, width: usize) -> Line<'static> {
    let narrow = width + (MARGIN as usize * 2) < SPLIT_WIDTH as usize;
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
    } else if app.menu.as_ref().is_some_and(|menu| menu.info.is_some()) {
        hints.push(("any key", "back"));
    } else if app.menu.is_some() {
        hints.push(("↑↓", "choose"));
        hints.push(("Enter", "run"));
        hints.push(("Esc", "close"));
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
    } else if app.reader.is_some() {
        hints.extend(reader_hints(app, width));
    } else {
        // A rescan's cancel key is in its overlay; the first scan's is here.
        if app.is_scanning() && app.records.is_empty() {
            hints.push(("Esc", "cancel scan"));
        }
        let contents = app.contents.as_ref();
        if contents.is_some_and(|c| c.entry_open) {
            hints.push(("↑↓", "scroll"));
            hints.push(("Esc", "back"));
        } else if contents.is_some() {
            hints.push(("↑↓", "choose"));
            hints.push(("Enter", "open"));
            hints.push(("Esc", "back"));
        } else if narrow && app.detail_open {
            hints.push(("↑↓", "scroll"));
            if app.selected_has_contents() {
                hints.push(("→", "contents"));
            }
            hints.push(("Esc", "back"));
        } else {
            hints.push(("↑↓", "move"));
            hints.push(("←→", "kind"));
            hints.push(("/", "search"));
            if app.selected_row().is_some_and(|row| row.kind == "skill") {
                hints.push(("Space", "read"));
            }
            if narrow && app.selected_row().is_some() {
                hints.push(("Enter", "details"));
            } else if app.selected_has_contents() {
                hints.push(("→", "contents"));
            }
            // One hint for every action of the selection: the `.` menu
            // lists them with their direct keys; `?` lists the rest.
            if app.selected_row().is_some() {
                hints.push((".", "actions"));
            }
        }
        hints.push(("?", "keys"));
    }
    let render = |hints: &[(&str, &str)]| {
        let mut spans = Vec::new();
        for (index, (key, label)) in hints.iter().enumerate() {
            if index > 0 {
                spans.push(Span::raw(HINT_GAP));
            }
            spans.extend(keycap(key, p));
            spans.push(Span::styled(format!(" {label}"), p.muted()));
        }
        spans
    };
    // Drop the least important hints (just before `? keys`) until they fit.
    while hints.len() > 2 && width_of(&render(&hints)) > width {
        let index = hints.len().saturating_sub(2);
        hints.remove(index);
    }
    Line::from(fit(render(&hints), width))
}

/// Reader keys: scroll, the previous and next file, the file picker when
/// the file column does not fit, open, and close.
fn reader_hints(app: &App, width: usize) -> Vec<(&'static str, &'static str)> {
    let Some(reader) = app.reader.as_ref() else {
        return Vec::new();
    };
    if reader.picker.is_some() {
        return vec![("↑↓", "choose"), ("Enter", "open"), ("Esc", "back")];
    }
    let mut hints = vec![("↑↓", "scroll")];
    if reader.files.len() > 1 {
        hints.push(("[ ]", "file"));
        if !reader_has_column(width + MARGIN as usize * 2) {
            hints.push(("f", "files"));
        }
    }
    if reader.openable() {
        hints.push(("e", "open"));
    }
    hints.push(("Esc", "close"));
    hints
}

/// Whether the rescan failed while an older snapshot is still shown, and
/// the overlay saying so was not dismissed.
pub(super) fn error_toast(app: &App) -> bool {
    app.status == AppStatus::Error && app.snapshot.is_some() && !app.toast_dismissed
}

/// The bottom-right overlay of a rescan: a spinner, the step, a sliding
/// progress bar and the cancel key; or, after a failed rescan, the error
/// with Rescan and dismiss keys. The first scan shows in the middle of the
/// screen instead.
pub(super) fn draw_scan_toast(frame: &mut Frame<'_>, body: Rect, app: &App, p: Palette) {
    let scanning = app.is_scanning() && !app.records.is_empty();
    let failed = error_toast(app);
    if !scanning && !failed {
        return;
    }
    let width = body.width.min(48);
    if width < 24 || body.height < 6 {
        return;
    }
    let inner = usize::from(width.saturating_sub(4));
    let mut lines = Vec::new();
    if scanning {
        let mut head = vec![
            Span::styled(format!("{} ", app.spinner()), p.accent()),
            Span::styled("Scanning…", p.text().add_modifier(Modifier::BOLD)),
        ];
        let mut cancel = keycap("Esc", p);
        cancel.push(Span::styled(" cancel", p.muted()));
        head = spread(head, cancel, inner).spans;
        lines.push(Line::from(head));
        let step = match app.message.as_deref() {
            Some(message) if message.starts_with("Cancelling") => message.to_owned(),
            _ => app.progress.clone(),
        };
        lines.push(Line::from(Span::styled(truncate(&step, inner), p.muted())));
        lines.push(progress_bar(app.tick, inner, p));
    } else {
        lines.push(Line::from(vec![
            Span::styled("! ", p.error()),
            Span::styled("Rescan failed", p.text().add_modifier(Modifier::BOLD)),
        ]));
        let message = app
            .message
            .as_deref()
            .map(|message| app.paths.text(message))
            .unwrap_or_default();
        for chunk in wrap(&message, inner).into_iter().take(3) {
            lines.push(Line::from(Span::styled(chunk, p.muted())));
        }
        let mut keys = keycap("r", p);
        keys.push(Span::styled(" rescan   ", p.muted()));
        keys.extend(keycap("Esc", p));
        keys.push(Span::styled(" dismiss", p.muted()));
        lines.push(Line::from(keys));
    }
    let height = lines.len() as u16 + 2;
    let area = Rect {
        x: body.x + body.width - width,
        y: body.y + body.height.saturating_sub(height),
        width,
        height,
    };
    frame.render_widget(Clear, area);
    let mut block = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .padding(Padding::horizontal(1))
        .border_style(if failed { p.error() } else { p.line() });
    if p.filled() {
        block = block
            .style(p.bg(p.panel_bg))
            .border_style(if failed { p.error() } else { p.line() }.patch(p.bg(p.panel_bg)));
    }
    hit(app, area, Hit::Overlay);
    frame.render_widget(Paragraph::new(lines).block(block), area);
}
