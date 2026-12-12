//! The footer: scan status and messages beside the keycap hints.

use super::*;

/// Space between footer hints.
const HINT_GAP: &str = "   ";

/// Status and message on the left, keycaps on the right; two rows when
/// they do not fit side by side.
fn footer_parts(app: &App, p: Palette, width: usize) -> (Vec<Span<'static>>, Line<'static>) {
    let mut status = Vec::new();
    if let Some(message) = &app.message {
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
            // One hint for every action of the selection: the `.` menu
            // lists them with their direct keys; `?` lists the rest.
            if app.selected_row().is_some() {
                hints.push((".", "actions"));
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
                spans.push(Span::raw(HINT_GAP));
            }
            spans.extend(keycap(key, p));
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
