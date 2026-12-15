//! Overlays drawn over the screen: help, the actions menu, pickers, forms and
//! the views menu.

use super::*;

pub(super) const HELP: &[(&str, &[(&str, &str)])] = &[
    (
        "Browse",
        &[
            ("↑ ↓  j k", "Move; PgUp PgDn by ten, Home End to the ends"),
            (
                "← →  1 – 5",
                "Switch kind (Tab too); on Plugins → enters contents, ← leaves",
            ),
            (
                "o  I",
                "Next / previous owner group (Yours, From plugins, Built-in…)",
            ),
            (
                "Enter  Esc",
                "Open the details (narrow) or a contents entry; Esc goes back",
            ),
            ("p", "Jump from a skill or MCP server to its plugin"),
            (
                "Space  [ ]",
                "Read a skill's files: [ ] next file, f list, e open, Esc close",
            ),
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
            (".", "Actions of the selection, each with its key"),
            (
                "L u U T D S",
                "Link, update, unlink, on/off, remove, keep one duplicate",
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

pub(super) fn draw_help(frame: &mut Frame<'_>, area: Rect, app: &App, p: Palette) {
    let entries = HELP.iter().map(|(_, keys)| keys.len() + 1).sum::<usize>() + 2;
    let chrome = overlay_chrome(p);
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
                Span::styled(format!("{key:<13}"), p.accent()),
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
    hit(app, target, Hit::Overlay);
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

/// Rows an overlay adds around its lines (border, and padding in a theme).
fn overlay_chrome(p: Palette) -> u16 {
    if p.filled() { 4 } else { 2 }
}

/// Inner text width of an overlay of `width` columns.
fn overlay_inner(width: u16, p: Palette) -> usize {
    let chrome = if p.filled() { PAD * 2 + 2 } else { 4 };
    usize::from(width.saturating_sub(chrome)).max(10)
}

pub(super) fn choice_line(label: String, focused: bool, p: Palette) -> Line<'static> {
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

/// `.` actions menu: change, open, then danger (red), split by rules,
/// each item with its direct key on the right.
pub(super) fn draw_menu(
    frame: &mut Frame<'_>,
    area: Rect,
    app: &App,
    menu: &ActionsMenu,
    p: Palette,
) {
    let width = 48;
    let inner = overlay_inner(width, p);
    let mut lines;
    if let Some(info) = &menu.info {
        lines = overlay_head(
            &format!("How to turn off {}", menu.title),
            "No command here can do it; do this yourself",
            p,
            inner,
        );
        if let Some(file) = &info.file {
            push_wrapped(&mut lines, &format!("Edit {file}"), p.muted(), inner);
        }
        push_wrapped(&mut lines, &info.text, p.text(), inner);
        lines.push(Line::from(""));
        let mut keys = keycap("y", p);
        keys.push(Span::styled(" copy the instruction   ", p.muted()));
        keys.extend(keycap("any key", p));
        keys.push(Span::styled(" back", p.muted()));
        lines.push(Line::from(keys));
    } else {
        lines = overlay_head(&menu.title, "Actions", p, inner);
        let mut group = None;
        for (index, item) in menu.items.iter().enumerate() {
            if group.is_some_and(|group| group != item.group) {
                lines.push(Line::from(Span::styled(
                    "─".repeat(inner),
                    p.muted().add_modifier(Modifier::DIM),
                )));
            }
            group = Some(item.group);
            let focused = index == menu.selected;
            let danger = item.group == MenuGroup::Danger;
            let style = match (danger, focused) {
                (true, true) => p.error().add_modifier(Modifier::BOLD),
                (true, false) => p.error(),
                (false, true) => p.accent().add_modifier(Modifier::BOLD),
                (false, false) => p.text(),
            };
            let key = item.key().map(String::from).unwrap_or_default();
            let label = truncate(&item.label, inner.saturating_sub(6));
            let pad = inner.saturating_sub(2 + label.chars().count() + key.chars().count());
            lines.push(Line::from(vec![
                Span::styled(if focused { "› " } else { "  " }, p.accent()),
                Span::styled(label, style),
                Span::raw(" ".repeat(pad)),
                Span::styled(key, p.muted()),
            ]));
        }
        // Only menus that can change something run through a plan.
        let changes = menu
            .items
            .iter()
            .any(|item| matches!(item.key(), Some('u' | 'L' | 'T' | 'S' | 'U' | 'D')));
        if changes {
            lines.push(Line::from(""));
            push_wrapped(
                &mut lines,
                "Changes show the plan before anything runs.",
                p.muted(),
                inner,
            );
        }
    }
    let target = centered(area, width, lines.len() as u16 + overlay_chrome(p));
    frame.render_widget(Clear, target);
    hit(app, target, Hit::Overlay);
    frame.render_widget(
        Paragraph::new(lines)
            .block(overlay(p))
            .wrap(Wrap { trim: false }),
        target,
    );
}

pub(super) fn draw_picker(
    frame: &mut Frame<'_>,
    area: Rect,
    app: &App,
    picker: &Picker,
    p: Palette,
) {
    let width = 56;
    let inner = overlay_inner(width, p);
    let mut lines = overlay_head(&picker.title, &picker.hint, p, inner);
    for (index, client) in picker.options.iter().enumerate() {
        let label = picker
            .labels
            .get(index)
            .cloned()
            .unwrap_or_else(|| format!("{}  {}", client_label(client), client));
        let focused = index == picker.selected;
        let mut line = choice_line(truncate(&label, inner - 2), focused, p);
        // Removing is red; the reversible "only turn it off" is not.
        if picker.action == PickerAction::Remove && !client.starts_with("off:") {
            let style = if focused {
                p.error().add_modifier(Modifier::BOLD)
            } else {
                p.error()
            };
            if let Some(span) = line.spans.last_mut() {
                span.style = style;
            }
        }
        lines.push(line);
    }
    lines.push(Line::from(""));
    push_wrapped(
        &mut lines,
        "Enter shows the plan; nothing changes until you confirm.",
        p.muted(),
        inner,
    );
    let target = centered(area, width, lines.len() as u16 + overlay_chrome(p));
    frame.render_widget(Clear, target);
    hit(app, target, Hit::Overlay);
    frame.render_widget(
        Paragraph::new(lines)
            .block(overlay(p))
            .wrap(Wrap { trim: false }),
        target,
    );
}

pub(super) fn draw_form(frame: &mut Frame<'_>, area: Rect, app: &App, form: &Form, p: Palette) {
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
    let target = centered(area, width, lines.len() as u16 + overlay_chrome(p));
    frame.render_widget(Clear, target);
    hit(app, target, Hit::Overlay);
    frame.render_widget(Paragraph::new(lines).block(overlay(p)), target);
}

pub(super) fn draw_views_menu(frame: &mut Frame<'_>, area: Rect, app: &App, p: Palette) {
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
    let target = centered(area, 32, lines.len() as u16 + overlay_chrome(p));
    frame.render_widget(Clear, target);
    hit(app, target, Hit::Overlay);
    frame.render_widget(Paragraph::new(lines).block(overlay(p)), target);
}
