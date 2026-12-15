//! The inspector pane: the selected record's state, ownership, clients and
//! location, plus the reader and source sections.

use super::*;

pub(super) fn draw_detail(frame: &mut Frame<'_>, area: Rect, app: &App, p: Palette, full: bool) {
    hit(app, area, Hit::Detail);
    let inner = if full {
        inset(area, 1, 1)
    } else {
        Rect {
            x: area.x + PAD,
            y: area.y,
            width: area.width.saturating_sub(PAD + 1),
            height: area.height,
        }
    };
    let width = inner.width as usize;
    let mut head = Vec::new();
    // A plugin's contents entry, opened in the inspector's place.
    let entry = app
        .contents
        .filter(|c| c.entry_open)
        .and_then(|_| app.contents_entry());
    if let (Some(_), Some(plugin)) = (entry, app.selected_row()) {
        let mut back = keycap("Esc", p);
        back.push(Span::styled(
            format!(
                " back to {}",
                truncate(&plugin.name, width.saturating_sub(14))
            ),
            p.muted(),
        ));
        head.push(Line::from(back));
        head.push(Line::from(""));
    } else if full {
        let mut back = keycap("Esc", p);
        back.push(Span::styled(" back to the list", p.muted()));
        head.push(Line::from(back));
        head.push(Line::from(""));
    }
    let related_for = |row| Related {
        plugin: app.plugin_of(row),
        children: app.plugin_children(row),
        logos: app.logos.as_ref(),
        readers: app.reader_states(row),
        update: app.has_update(row),
        cursor: if entry.is_none() {
            app.contents.map(|c| c.cursor)
        } else {
            None
        },
        ..Related::default()
    };
    let shown = entry.or_else(|| app.selected_row());
    let mut cursor_line = None;
    let mut entry_lines = Vec::new();
    let body = if let Some(row) = shown {
        let effective = app
            .filters
            .client
            .as_deref()
            .map(|client| (client, app.effective_of(row)));
        let related = related_for(row);
        let lines = detail_lines(row, &app.paths, effective, &related, p, width);
        cursor_line = related.cursor_line.get();
        entry_lines = related.entry_lines.take();
        lines
    } else if app.status == AppStatus::Scanning {
        // The step is shown once, in the list or the status line.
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
    let lead = head.len();
    let mut lines = head;
    lines.extend(body);
    // Keep the contents cursor in view; otherwise scroll by hand (narrow
    // inspector, an open entry).
    let height = usize::from(inner.height);
    let scroll = match cursor_line {
        Some(line) => (lead + line + 2).saturating_sub(height) as u16,
        None if full || entry.is_some() => app.detail_scroll,
        None => 0,
    };
    for (line, index) in entry_lines {
        let y = (lead + line) as i64 - i64::from(scroll);
        if y >= 0 && (y as usize) < height {
            hit(
                app,
                Rect::new(inner.x, inner.y + y as u16, inner.width, 1),
                Hit::Content(index),
            );
        }
    }
    frame.render_widget(Paragraph::new(lines).scroll((scroll, 0)), inner);
}

/// `label  value`, the value wrapped under itself.
pub(super) fn field_lines(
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

pub(super) fn section(text: &str, p: Palette) -> [Line<'static>; 2] {
    [
        Line::from(""),
        Line::from(Span::styled(
            text.to_uppercase(),
            p.muted().add_modifier(Modifier::BOLD),
        )),
    ]
}

/// `label  [logo] Name  [logo] Name`, wrapping under the value column.
/// Logo + name chips (`logos: None` for plain names joined by `, `, as
/// without colour); `style` styles each client's name.
fn logo_chip_lines(
    label: &str,
    clients: &BTreeMap<String, String>,
    logos: Option<Option<&Logos>>,
    style: impl Fn(&str) -> Style,
    p: Palette,
    width: usize,
) -> Vec<Line<'static>> {
    let room = width.saturating_sub(LABEL_WIDTH).max(12);
    let gap = if logos.is_some() { "   " } else { ", " };
    let mut lines = Vec::new();
    let mut spans: Vec<Span<'static>> =
        vec![Span::styled(format!("{label:<LABEL_WIDTH$}"), p.muted())];
    let mut used = 0;
    for (name, client) in clients {
        let chip = match logos {
            Some(logos) => vec![
                logo(
                    logos,
                    client,
                    p,
                    style(client).add_modifier.contains(Modifier::DIM),
                ),
                Span::styled(format!(" {name}"), style(client)),
            ],
            None => vec![Span::styled(name.clone(), style(client))],
        };
        let chip_width = width_of(&chip);
        if used > 0 && used + gap.len() + chip_width > room {
            if logos.is_none() {
                spans.push(Span::raw(gap.trim_end().to_owned()));
            }
            lines.push(Line::from(std::mem::take(&mut spans)));
            spans.push(Span::raw(" ".repeat(LABEL_WIDTH)));
            used = 0;
        }
        if used > 0 {
            spans.push(Span::raw(gap));
            used += gap.len();
        }
        spans.extend(chip);
        used += chip_width;
    }
    lines.push(Line::from(spans));
    lines
}

pub(super) fn push_wrapped(lines: &mut Vec<Line<'static>>, text: &str, style: Style, width: usize) {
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
    /// Client logos, when the terminal shows images.
    pub logos: Option<&'a Logos>,
    /// Per-agent switch state of each reader (`T`); readers without a
    /// switch are absent and render as plain chips.
    pub readers: BTreeMap<String, ReaderState>,
    /// The last update check found an update for it (`u` runs it).
    pub update: bool,
    /// A plugin's contents cursor, while the contents list has focus.
    pub cursor: Option<usize>,
    /// Set while drawing: the line of the cursor's entry.
    pub cursor_line: std::cell::Cell<Option<usize>>,
    /// Set while drawing: the line of each contents entry, with its index.
    pub entry_lines: std::cell::RefCell<Vec<(usize, usize)>>,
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

/// Inspector for skills, MCP servers and plugins: information only, in the
/// order of the shared spec (what it is, who reads it, where it came from,
/// what it costs, where it lives). Actions live in the `.` menu.
fn owned_detail_lines(
    row: &Row,
    paths: &PathContext,
    effective: Option<(&str, Option<&Effective>)>,
    related: &Related<'_>,
    p: Palette,
    width: usize,
) -> Vec<Line<'static>> {
    let mut lines = vec![
        Line::from(Span::styled(
            row.name.clone(),
            p.text().add_modifier(Modifier::BOLD),
        )),
        Line::from(head_spans(row, p)),
    ];
    if related.update {
        let mut spans = vec![Span::styled(
            "↑ Update available  ",
            p.accent().add_modifier(Modifier::BOLD),
        )];
        spans.extend(keycap("u", p));
        spans.push(Span::styled(" update", p.muted()));
        lines.push(Line::from(spans));
    }
    if row.kind == "mcp" && row.has_secret_risk {
        push_wrapped(
            &mut lines,
            "⚠ Secret in config (value hidden). Move it to an environment variable.",
            p.warn(),
            width,
        );
    }
    if row.kind != "mcp" && !row.summary.is_empty() {
        lines.push(Line::from(""));
        push_wrapped(&mut lines, &paths.text(&row.summary), p.text(), width);
    }
    lines.push(Line::from(""));

    lines.extend(reader_lines(row, related, p, width));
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

    if row.kind == "mcp" {
        let endpoint = paths.text(&row.endpoint);
        if !endpoint.is_empty() {
            let label = if row.transport == "stdio" {
                "Command"
            } else {
                "URL"
            };
            lines.extend(field_lines(label, &endpoint, p.text(), p, width));
        }
        if !row.environment_keys.is_empty() {
            let label = if row.transport == "stdio" {
                "Env keys"
            } else {
                "Keys"
            };
            lines.extend(field_lines(
                label,
                &row.environment_keys.join(", "),
                p.text(),
                p,
                width,
            ));
        }
    }
    if row.kind == "plugin" {
        let start = lines.len();
        lines.extend(contents_lines(row, related, start, p, width));
    }

    lines.extend(source_lines(row, related, p, width));
    if let Some(updated) = updated_value(&row.lock_updated, &row.lock_installed) {
        lines.extend(field_lines("Updated", &updated, p.text(), p, width));
    }
    if let Some((always, full)) = row.context {
        lines.extend(field_lines(
            "Context",
            &format!("~{always} tokens always · ~{full} when used"),
            p.text(),
            p,
            width,
        ));
    }
    if row.copy_count > 1 {
        let (text, style) = match row.drift.as_str() {
            "version" => (
                format!("⚠ {} copies, versions differ", row.copy_count),
                p.warn(),
            ),
            "content" => (
                format!("⚠ {} copies, contents differ", row.copy_count),
                p.warn(),
            ),
            _ => (format!("{} copies (same)", row.copy_count), p.text()),
        };
        lines.extend(field_lines("Copies", &text, style, p, width));
    }
    lines.extend(location_lines(row, paths, p, width));
    lines
}

/// `✓ Active  Skill · Global · v1.4`: the state badge, then what it is.
fn head_spans(row: &Row, p: Palette) -> Vec<Span<'static>> {
    let (glyph, style) = match row.state.as_str() {
        "disabled" => ("✕", p.muted()),
        "inactive" => ("✕", p.muted()),
        _ => ("✓", p.accent()),
    };
    let state = state_label(&row.state);
    let badge = if state.is_empty() {
        String::new()
    } else {
        format!("{glyph} {state}")
    };
    let mut spans = if badge.is_empty() {
        Vec::new()
    } else if p.filled() {
        let bg = if style == p.accent() {
            p.tint_bg
        } else {
            p.card_bg
        };
        pill(&badge, style.add_modifier(Modifier::BOLD), bg, p)
    } else {
        vec![Span::styled(badge, style.add_modifier(Modifier::BOLD))]
    };
    let scope = if !row.workspace.is_empty() {
        format!("Project {}", row.workspace)
    } else {
        capitalize(&row.scope)
    };
    let mut parts = vec![kind_label(&row.kind).to_owned()];
    match row.kind.as_str() {
        "mcp" => parts.extend([row.transport.clone(), scope]),
        "plugin" => {
            parts.push(client_label(&row.client));
            if !row.workspace.is_empty() {
                parts.push(scope);
            }
        }
        _ => parts.push(scope),
    }
    if !row.version.is_empty() {
        parts.push(format!("v{}", row.version.trim_start_matches('v')));
    }
    let text = parts
        .into_iter()
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(" · ");
    if !spans.is_empty() {
        spans.push(Span::raw("  "));
    }
    spans.push(Span::styled(text, p.muted()));
    spans
}

fn capitalize(text: &str) -> String {
    let mut chars = text.chars();
    chars.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(chars).collect()
    })
}

/// `Read by` chips (an agent with the record off is dimmed), then
/// `Off in Codex` and the clients it was placed for that are not installed.
fn reader_lines(row: &Row, related: &Related<'_>, p: Palette, width: usize) -> Vec<Line<'static>> {
    let mut lines = Vec::new();
    let mut seen = BTreeSet::new();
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
        .map(|client| (client_label(client), client.clone()))
        .filter(|(label, _)| seen.insert(label.clone()))
        .collect::<BTreeMap<_, _>>();
    if readers.is_empty() {
        let text = if !row.absent.is_empty() {
            "No installed client"
        } else {
            "Every client that reads the shared ~/.agents folder"
        };
        lines.extend(field_lines("Read by", text, p.text(), p, width));
    } else {
        let style = |client: &str| match related.readers.get(client) {
            Some(ReaderState::Off | ReaderState::PluginOff) => {
                p.muted().add_modifier(Modifier::DIM)
            }
            _ => p.text(),
        };
        lines.extend(logo_chip_lines(
            "Read by",
            &readers,
            (!p.is_plain()).then_some(related.logos),
            style,
            p,
            width,
        ));
    }
    let off = |wanted: ReaderState| {
        related
            .readers
            .iter()
            .filter(|(_, state)| **state == wanted)
            .map(|(client, _)| client_label(client))
            .collect::<Vec<_>>()
    };
    let (own, plugin) = (off(ReaderState::Off), off(ReaderState::PluginOff));
    if !own.is_empty() {
        lines.extend(field_lines(
            "",
            &format!("Off in {}", own.join(", ")),
            p.muted(),
            p,
            width,
        ));
    }
    if !plugin.is_empty() {
        lines.extend(field_lines(
            "",
            &format!("Off in {} (its plugin is off)", plugin.join(", ")),
            p.muted(),
            p,
            width,
        ));
    }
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
    lines
}

/// `Source  You · skills CLI · acme/skills  ✓ matches source`: who put it
/// here and where from, in one row.
fn source_lines(row: &Row, related: &Related<'_>, p: Palette, width: usize) -> Vec<Line<'static>> {
    let mut parts = Vec::new();
    match &row.control {
        Some(control) => {
            let skills_cli = control.installed_by == "skills-cli" || row.installer() == "skills";
            if skills_cli {
                parts.push("You · skills CLI".to_owned());
            } else if control.installed_by == "plugin" {
                let name = related
                    .plugin
                    .map_or(row.installer(), |plugin| &plugin.name);
                parts.push(format!("Plugin {name}"));
            } else {
                parts.push(owner_sentence(row));
            }
        }
        None => parts.push("No control evidence in this snapshot (older CLI)".to_owned()),
    }
    if !row.lock_source.is_empty() {
        parts.push(short_source(&row.lock_source));
    }
    if row.kind == "plugin" && !row.marketplace.is_empty() {
        parts.push(row.marketplace.clone());
    }
    let mut lines = field_lines("Source", &parts.join(" · "), p.text(), p, width);
    let badge = match row.lock_hash.as_str() {
        "match" => Some(("✓ matches source", p.accent())),
        "modified" => Some(("⚠ edited locally", p.warn())),
        _ => None,
    };
    if let Some((text, style)) = badge {
        let fits = lines
            .last()
            .is_some_and(|line| line.width() + 2 + text.chars().count() <= width);
        if let (true, Some(line)) = (fits, lines.last_mut()) {
            line.spans.push(Span::raw("  "));
            line.spans.push(Span::styled(text, style));
        } else {
            lines.extend(field_lines("", text, style, p, width));
        }
    }
    lines
}

/// The `Updated` row from the skills lock: the `updatedAt` day, plus
/// `installed …` when that was another day. `None` when the lock records
/// neither (or something that is not an RFC 3339 date).
pub(super) fn updated_value(updated: &str, installed: &str) -> Option<String> {
    let installed = lock_day(installed);
    let updated = lock_day(updated).or(installed)?;
    Some(match installed {
        Some(day) if day != updated => format!("{updated} · installed {day}"),
        _ => updated.to_owned(),
    })
}

/// `2026-12-01T18:40:12.000Z` → `2026-12-01`, the day as the lock records it.
fn lock_day(value: &str) -> Option<&str> {
    let day = value.trim().get(..10)?;
    let b = day.as_bytes();
    let digits = |r: std::ops::Range<usize>| b[r].iter().all(u8::is_ascii_digit);
    (digits(0..4) && b[4] == b'-' && digits(5..7) && b[7] == b'-' && digits(8..10)).then_some(day)
}

/// `https://github.com/acme/skills.git` → `acme/skills`; other sources as
/// they are.
fn short_source(source: &str) -> String {
    let trimmed = source.trim_end_matches('/').trim_end_matches(".git");
    trimmed
        .strip_prefix("https://github.com/")
        .or_else(|| trimmed.strip_prefix("github.com/"))
        .unwrap_or(trimmed)
        .to_owned()
}

/// A plugin's contents: its parts, then a list of its skills and MCP
/// servers under their own headings. With the cursor (→ on the Plugins
/// page), the entry under it is marked; Enter opens it. `start` is the
/// first line's index in the inspector, for the cursor and clicks.
fn contents_lines(
    row: &Row,
    related: &Related<'_>,
    start: usize,
    p: Palette,
    width: usize,
) -> Vec<Line<'static>> {
    let text = if row.parts.is_empty() {
        "No skills or MCP servers found".to_owned()
    } else {
        row.parts.join(" · ")
    };
    let style = if row.parts.is_empty() {
        p.muted()
    } else {
        p.text()
    };
    let mut lines = field_lines("Contents", &text, style, p, width);
    let mut kind = "";
    for (index, child) in related.children.iter().enumerate() {
        if child.kind != kind {
            kind = &child.kind;
            let heading = if kind == "skill" {
                "Skills"
            } else {
                "MCP servers"
            };
            lines.push(Line::from(vec![
                Span::raw(" ".repeat(LABEL_WIDTH)),
                Span::styled(
                    heading.to_uppercase(),
                    p.muted().add_modifier(Modifier::BOLD),
                ),
            ]));
        }
        let on = related.cursor == Some(index);
        if on {
            related.cursor_line.set(Some(start + lines.len()));
        }
        related
            .entry_lines
            .borrow_mut()
            .push((start + lines.len(), index));
        let (mark, mark_style) = state_mark(child, None, p);
        let fill = if on && p.filled() {
            p.bg(p.selection_bg)
        } else {
            Style::default()
        };
        let mut name = p.text().patch(fill);
        if on {
            name = name.add_modifier(Modifier::BOLD);
            if p.is_plain() {
                name = name.add_modifier(Modifier::REVERSED);
            }
        }
        let room = width.saturating_sub(LABEL_WIDTH + 4);
        let label = truncate(&child.name, room);
        let pad = room.saturating_sub(label.chars().count());
        lines.push(Line::from(vec![
            Span::raw(" ".repeat(LABEL_WIDTH - 2)),
            Span::styled(if on { "▎ " } else { "  " }, p.accent().patch(fill)),
            Span::styled(format!("{mark} "), mark_style.patch(fill)),
            Span::styled(label, name),
            Span::styled(" ".repeat(pad), fill),
        ]));
    }
    lines
}

/// `Location` (one path), or the file several links point to with each
/// link under `Linked from`, or every copy under `Locations`.
fn location_lines(row: &Row, paths: &PathContext, p: Palette, width: usize) -> Vec<Line<'static>> {
    let target_of = |l: &crate::model::Location| {
        if l.canonical_path.is_empty() {
            l.path.clone()
        } else {
            l.canonical_path.clone()
        }
    };
    let targets = row.locations.iter().map(target_of).collect::<BTreeSet<_>>();
    let mut lines = Vec::new();
    match (row.locations.len(), targets.len()) {
        (0, _) => {}
        (1, _) => {
            let location = &row.locations[0];
            let mut text = paths.display(&location.path);
            if location.is_symlink {
                text.push_str("  link");
            }
            lines.extend(field_lines("Location", &text, p.text(), p, width));
        }
        (_, 1) => {
            let target = targets.into_iter().next().unwrap_or_default();
            lines.extend(field_lines(
                "Location",
                &paths.display(&target),
                p.text(),
                p,
                width,
            ));
            for (index, location) in row
                .locations
                .iter()
                .filter(|l| l.path != target)
                .enumerate()
            {
                let label = if index == 0 { "Linked from" } else { "" };
                lines.extend(field_lines(
                    label,
                    &paths.display(&location.path),
                    p.text(),
                    p,
                    width,
                ));
            }
        }
        _ => {
            for (index, location) in row.locations.iter().enumerate() {
                let label = if index == 0 { "Locations" } else { "" };
                let mut text = paths.display(&location.path);
                if location.is_symlink {
                    text.push_str("  link");
                }
                lines.extend(field_lines(label, &text, p.text(), p, width));
            }
        }
    }
    lines
}
