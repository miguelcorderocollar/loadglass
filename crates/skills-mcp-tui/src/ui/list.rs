//! The record list: rows with state marks, badges and client chips, the
//! progress line, and the explanation shown when the list is empty.

use super::*;

pub(super) fn draw_inventory(frame: &mut Frame<'_>, area: Rect, app: &App, p: Palette) {
    // Like the plugin: with nothing to inspect, the empty state gets the
    // whole width instead of sharing it with an idle inspector.
    if app.visible_rows.is_empty() {
        draw_list(frame, area, app, p);
    } else if area.width + MARGIN * 2 >= SPLIT_WIDTH {
        let list_width = area.width * 52 / 100;
        let list = Rect {
            width: list_width,
            ..area
        };
        let divider = Rect::new(area.x + list_width + 1, area.y, 1, area.height);
        let detail = Rect {
            x: divider.x + 1,
            width: area.width.saturating_sub(list_width + 2),
            ..area
        };
        draw_list(frame, list, app, p);
        for y in divider.y..divider.y + divider.height {
            frame.buffer_mut().set_string(divider.x, y, "│", p.line());
        }
        draw_detail(frame, detail, app, p, false);
    } else if app.detail_open && app.selected_row().is_some() {
        draw_detail(frame, area, app, p, true);
    } else {
        draw_list(frame, area, app, p);
    }
}

/// One rendered list line; `row` is the index of the record it belongs to.
pub(super) struct ListLine {
    pub(super) line: Line<'static>,
    row: Option<usize>,
}

fn draw_list(frame: &mut Frame<'_>, area: Rect, app: &App, p: Palette) {
    if area.height < 3 || area.width < 16 {
        return;
    }
    hit(app, area, Hit::List);
    if app.visible_rows.is_empty() {
        draw_empty_state(frame, area, app, p);
        return;
    }
    let roomy = area.height >= 20;
    let lines = list_lines(app, p, usize::from(area.width), roomy);
    let selected = lines
        .iter()
        .enumerate()
        .filter(|(_, line)| line.row == Some(app.selected))
        .map(|(index, _)| index)
        .collect::<Vec<_>>();
    let first = selected.first().copied().unwrap_or(0);
    let last = selected.last().copied().unwrap_or(0);
    // One blank line between the last row and the footer.
    let height = usize::from(area.height.saturating_sub(1)).max(1);
    let mut offset = app.list_offset.get();
    // Keep a section header above the first row of a section in view.
    let mut lead = first;
    while lead > 0 && lines[lead - 1].row.is_none() && first - lead < 3 {
        lead -= 1;
    }
    if lead < offset {
        offset = lead;
    }
    if last + 1 > offset + height {
        offset = last + 1 - height;
    }
    offset = offset.min(lines.len().saturating_sub(height));
    app.list_offset.set(offset);

    for (index, line) in lines.iter().enumerate().skip(offset).take(height) {
        let y = area.y + (index - offset) as u16;
        let is_selected = line.row == Some(app.selected);
        let rect = Rect::new(area.x, y, area.width, 1);
        let buffer = frame.buffer_mut();
        if is_selected {
            paint_selection(buffer, rect, p);
        }
        buffer.set_line(area.x + 1, y, &line.line, area.width.saturating_sub(1));
        if is_selected && p.is_plain() {
            buffer.set_style(
                Rect::new(area.x + 1, y, area.width.saturating_sub(1), 1),
                Style::default().add_modifier(Modifier::REVERSED),
            );
        }
        if let Some(row) = line.row {
            hit(app, rect, Hit::Row(row));
        }
    }
}

/// Full-width selection bar with a thin accent bar on its left.
fn paint_selection(buffer: &mut Buffer, row: Rect, p: Palette) {
    buffer.set_style(row, p.bg(p.selection_bg));
    if row.width > 0 {
        buffer.set_string(row.x, row.y, "▎", p.accent());
    }
}

pub(super) fn list_lines(app: &App, p: Palette, width: usize, roomy: bool) -> Vec<ListLine> {
    // Text starts one column in, after the selection bar.
    let width = width.saturating_sub(2);
    let logos = app.logos.as_ref();
    // One index per frame, not a snapshot scan per row.
    let index = app.snapshot.as_ref().map(manage::RecordIndex::new);
    let badges = app
        .visible_rows
        .iter()
        .map(|row| {
            let mut badges = badges(row, app.effective_of(row), app.owner);
            if app.has_update(row) {
                badges.update = Some(("↑ update".into(), Tone::Accent));
            }
            badges.off = index
                .as_ref()
                .map(|index| manage::reader_states_in(row, index))
                .unwrap_or_default()
                .into_iter()
                .filter(|(_, state)| *state != ReaderState::On)
                .map(|(client, _)| client)
                .collect();
            badges
        })
        .collect::<Vec<_>>();
    // A plugin's contents load with it: its row shows the agents once.
    let marks = app
        .visible_rows
        .iter()
        .map(|row| {
            if row.depth > 0 {
                Vec::new()
            } else {
                client_marks(row)
            }
        })
        .collect::<Vec<_>>();
    // Plugins that open get a chevron; their contents are indented.
    let tree = app.page == Page::Plugins;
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
        column(|b| &b.update),
    ];
    let marks_width = marks.iter().map(|m| chips_width(m)).max().unwrap_or(0);
    let mut lines = Vec::new();
    for (index, row) in app.visible_rows.iter().enumerate() {
        let previous = index.checked_sub(1).and_then(|i| app.visible_rows.get(i));
        if !row.section.is_empty() && previous.is_none_or(|prev| prev.section != row.section) {
            if !lines.is_empty() && !roomy {
                lines.push(ListLine {
                    line: Line::from(""),
                    row: None,
                });
            }
            lines.push(ListLine {
                line: Line::from(Span::styled(
                    format!(" {}", row.section.to_uppercase()),
                    p.muted().add_modifier(Modifier::BOLD),
                )),
                row: None,
            });
            if roomy {
                lines.push(ListLine {
                    line: Line::from(""),
                    row: None,
                });
            }
        }
        let selected = index == app.selected;
        let lead = match (tree, row.depth > 0) {
            (false, _) => "",
            (true, true) => "    ",
            (true, false) if !app.plugin_opens(row) => "  ",
            (true, false) if app.expanded_plugins.contains(&row.id) => "▾ ",
            (true, false) => "▸ ",
        };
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
                    lead,
                },
                selected,
                logos,
                p,
            ),
            row: Some(index),
        });
        let subtitle = if row.depth > 0 {
            format!("{} · {}", kind_label(&row.kind), subtitle(row, &app.paths))
        } else {
            subtitle(row, &app.paths)
        };
        let indent = lead.chars().count();
        lines.push(ListLine {
            line: Line::from(Span::styled(
                format!(
                    "   {}{}",
                    " ".repeat(indent),
                    truncate(&subtitle, width.saturating_sub(marks_width + 6 + indent))
                ),
                p.muted(),
            )),
            row: Some(index),
        });
        // Under an open plugin's last row: what has no row of its own.
        let next = app.visible_rows.get(index + 1);
        let group_end = next.is_none_or(|next| next.depth == 0)
            && (row.depth > 0 || (tree && app.expanded_plugins.contains(&row.id)));
        let plugin = if row.depth > 0 {
            (0..index)
                .rev()
                .find(|&i| app.visible_rows[i].depth == 0)
                .map(|i| &app.visible_rows[i])
        } else {
            Some(row)
        };
        let extras = plugin
            .filter(|_| group_end)
            .map(crate::model::plugin_extras)
            .unwrap_or_default();
        if !extras.is_empty() {
            lines.push(ListLine {
                line: Line::from(Span::styled(
                    format!(
                        "       {}",
                        truncate(&extras.join(" · "), width.saturating_sub(8))
                    ),
                    p.muted(),
                )),
                row: Some(index),
            });
        }
        if roomy {
            lines.push(ListLine {
                line: Line::from(""),
                row: None,
            });
        }
    }
    lines
}

struct RowLayout {
    width: usize,
    /// Folder of a copy whose content differs from same-named copies.
    copy_root: Option<String>,
    /// Widths of the state, warning, copies, and update columns (0 = no
    /// column).
    badge_widths: [usize; 4],
    marks_width: usize,
    /// Before the state mark: a plugin's chevron, or the indent of what
    /// an open plugin brings.
    lead: &'static str,
}

/// The first line of a record: state mark and name, then right-aligned
/// badges and client logos.
#[allow(clippy::too_many_arguments)]
fn row_line(
    row: &Row,
    effective: Option<&Effective>,
    badges: &Badges,
    marks: &[(String, String)],
    layout: &RowLayout,
    selected: bool,
    logos: Option<&Logos>,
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
    for (column, badge) in [
        &badges.state,
        &badges.warning,
        &badges.copies,
        &badges.update,
    ]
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
        let used = chips_width(marks);
        right.push(Span::raw(" ".repeat(2 + layout.marks_width - used)));
        right.extend(chip_spans(marks, &badges.off, logos, p));
    }
    let right_width = width_of(&right);
    let lead = layout.lead.chars().count();
    let name_room = layout.width.saturating_sub(right_width + 4 + lead);
    let name = truncate(name, name_room);
    let mut used = 2 + lead + name.chars().count();
    let mut spans = vec![
        Span::styled(layout.lead, p.muted()),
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
pub(super) fn state_mark(
    row: &Row,
    effective: Option<&Effective>,
    p: Palette,
) -> (&'static str, Style) {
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
pub(super) struct Badges {
    state: Option<(String, Tone)>,
    warning: Option<(String, Tone)>,
    copies: Option<(String, Tone)>,
    /// `↑ update` after a check found one.
    update: Option<(String, Tone)>,
    /// Readers with the record turned off: their marks are dimmed.
    off: BTreeSet<String>,
}

/// State word (`disabled`, `inactive`, `not loaded`, `shadowed`; nothing
/// when loaded or when the owner tab already says it), `⚠ secret`, and
/// `×N` / `×N ≠`.
pub(super) fn badges(row: &Row, effective: Option<&Effective>, owner: Owner) -> Badges {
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
        Some("disabled") => Some(("✕ off".into(), Tone::Muted)),
        _ if row.state == "disabled" => Some(("✕ off".into(), Tone::Muted)),
        _ if row.state == "inactive" && owner != Owner::Inactive => {
            Some(("inactive".into(), Tone::Muted))
        }
        _ => None,
    };
    if row.has_secret_risk {
        badges.warning = Some(("⚠ secret".into(), Tone::Warn));
    }
    // Identical copies and links are not news; the inspector still says so.
    badges.copies = drifted(row).then(|| (format!("{} copies ≠", row.copy_count), Tone::Warn));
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
    if marks.len() > 4 {
        let extra = marks.len() - 4;
        marks.truncate(4);
        marks.push((format!("+{extra}"), String::new()));
    }
    marks
}

/// Width of a row's logo chips: two columns each, a space between.
fn chips_width(marks: &[(String, String)]) -> usize {
    marks
        .iter()
        .map(|(mark, client)| {
            if client.is_empty() {
                mark.chars().count()
            } else {
                LOGO_COLS as usize
            }
        })
        .sum::<usize>()
        + marks.len().saturating_sub(1)
}

/// Client logos side by side, like the plugin's logo stack; `+N` stays
/// plain text.
/// A reader with the record off shows its logo faded (an image at reduced
/// opacity, a dim Nerd Font mark, or a muted monogram).
pub(super) fn chip_spans(
    marks: &[(String, String)],
    off: &BTreeSet<String>,
    logos: Option<&Logos>,
    p: Palette,
) -> Vec<Span<'static>> {
    let mut spans = Vec::new();
    for (index, (mark, client)) in marks.iter().enumerate() {
        if index > 0 {
            spans.push(Span::raw(" "));
        }
        if client.is_empty() {
            spans.push(Span::styled(mark.clone(), p.muted()));
        } else {
            spans.push(logo(logos, client, p, off.contains(client)));
        }
    }
    spans
}

/// A skill whose same-named copies have different content or versions.
pub(super) fn drifted(row: &Row) -> bool {
    row.kind == "skill" && row.copy_count > 1 && !matches!(row.drift.as_str(), "" | "none")
}

/// Dim second line of the selected row, like the plugin's subtitle.
pub(super) fn subtitle(row: &Row, paths: &PathContext) -> String {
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

/// An indeterminate progress bar: an accent segment sliding along a
/// hairline track, advanced by the event loop's tick.
fn progress_bar(tick: usize, width: usize, p: Palette) -> Line<'static> {
    let segment = (width / 4).max(3);
    let travel = width.saturating_sub(segment).max(1);
    let step = tick % (travel * 2);
    let start = if step <= travel {
        step
    } else {
        travel * 2 - step
    };
    Line::from(vec![
        Span::styled("─".repeat(start), p.line()),
        Span::styled("━".repeat(segment), p.accent()),
        Span::styled("─".repeat(width - start - segment), p.line()),
    ])
}

/// Explains an empty list, centred like the plugin: a glyph, a headline,
/// and hints. Scanning, failed, no search match (and where it does match),
/// or an empty owner group.
fn draw_empty_state(frame: &mut Frame<'_>, area: Rect, app: &App, p: Palette) {
    let has_records = !app.records.is_empty();
    let query = app.search.trim();
    let scanning = app.status == AppStatus::Scanning && !has_records;
    let (glyph, glyph_style, headline, hint) = if scanning {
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
                "{}\nCheck that loadglass is installed, then press r.",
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
    let width = area.width.min(84);
    let mut lines = vec![
        Line::from(Span::styled(
            glyph,
            glyph_style.add_modifier(Modifier::BOLD),
        )),
        Line::from(""),
        Line::from(Span::styled(
            headline,
            p.text().add_modifier(Modifier::BOLD),
        )),
    ];
    for hint in hint.lines().filter(|line| !line.is_empty()) {
        lines.push(Line::from(Span::styled(hint.to_owned(), p.muted())));
    }
    if scanning {
        lines.push(Line::from(""));
        lines.push(progress_bar(app.tick, usize::from(width.min(32)), p));
    }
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
