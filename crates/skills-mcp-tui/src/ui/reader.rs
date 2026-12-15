//! The skill reader pane: a title with the file and what it is, the file
//! list (a column, or the `f` picker when narrow), and the content. Markdown
//! is styled (headings, lists, quotes, highlighted code blocks), code gets
//! line numbers and token colours, images and binary files show what they
//! are with an Open key, and masked secrets and truncation are called out.

use super::*;
use crate::skill_reader::Reader;
use inventory_core::reader::{EntryKind, FileContent, ReaderError, SkillFile, TextBody};

/// From this terminal width the reader sits beside the list, in the
/// inspector's place; below it the reader takes the whole width.
pub const READER_SPLIT: u16 = 120;
/// Width of the file column.
const FILES_WIDTH: u16 = 24;

/// Whether the file column fits at this terminal width; narrower terminals
/// use the `f` picker.
pub(crate) fn reader_has_column(terminal_width: usize) -> bool {
    terminal_width >= usize::from(SPLIT_WIDTH)
}

pub(super) fn draw_reader(
    frame: &mut Frame<'_>,
    area: Rect,
    app: &App,
    reader: &Reader,
    p: Palette,
    terminal_width: u16,
) {
    if area.width < 20 || area.height < 4 {
        return;
    }
    hit(app, area, Hit::Reader);
    let inner = Rect {
        x: area.x + 1,
        width: area.width.saturating_sub(2),
        ..area
    };
    let width = usize::from(inner.width);
    let buffer = frame.buffer_mut();
    put(
        buffer,
        inner.x,
        inner.y,
        title_spans(reader, p, width),
        inner.width,
    );
    let body = Rect {
        y: inner.y + 2,
        height: inner.height.saturating_sub(2),
        ..inner
    };
    if let Some(error) = &reader.error {
        if reader.folder.is_none() {
            draw_open_error(frame, body, reader, error, p);
            return;
        }
    }
    if let Some(cursor) = reader.picker {
        draw_picker_list(frame, body, app, reader, cursor, p);
        return;
    }
    let column = reader_has_column(usize::from(terminal_width)) && body.width >= 60;
    let content = if column {
        let files = Rect {
            width: FILES_WIDTH,
            ..body
        };
        draw_file_column(frame, files, app, reader, p);
        let divider = files.x + files.width + 1;
        for y in body.y..body.y + body.height {
            frame.buffer_mut().set_string(divider, y, "│", p.line());
        }
        Rect {
            x: divider + 2,
            width: body.width.saturating_sub(FILES_WIDTH + 3),
            ..body
        }
    } else {
        // One line: which file, and how to reach the others.
        if reader.files.len() > 1 {
            let mut spans = vec![Span::styled(
                format!("File {} of {}   ", reader.current + 1, reader.files.len()),
                p.muted(),
            )];
            spans.extend(keycap("f", p));
            spans.push(Span::styled(" files   ", p.muted()));
            spans.extend(keycap("[ ]", p));
            spans.push(Span::styled(" previous, next", p.muted()));
            put(frame.buffer_mut(), body.x, body.y, spans, body.width);
            Rect {
                y: body.y + 2,
                height: body.height.saturating_sub(2),
                ..body
            }
        } else {
            body
        }
    };
    draw_content(frame, content, app, reader, p);
}

/// `demo › SKILL.md` on the left, `Markdown · 1.2 KB` on the right.
fn title_spans(reader: &Reader, p: Palette, width: usize) -> Vec<Span<'static>> {
    let mut left = vec![
        Span::styled("◆ ", p.accent()),
        Span::styled(reader.name.clone(), p.text().add_modifier(Modifier::BOLD)),
    ];
    if let Some(path) = reader.current_path() {
        left.push(Span::styled("  ›  ", p.muted()));
        left.push(Span::styled(path.to_owned(), p.accent()));
    }
    let meta = match &reader.file {
        Some(Ok(file)) => file_meta(file),
        _ => String::new(),
    };
    let right = if meta.is_empty() {
        Vec::new()
    } else {
        vec![Span::styled(meta, p.muted())]
    };
    spread(left, right, width).spans
}

/// What a file is, in a few words: `Markdown · 1.2 KB`, `Python · 12
/// lines · 340 B`, `PNG image · 3 × 2 px · 69 B`.
pub(super) fn file_meta(file: &SkillFile) -> String {
    let size = human_size(file.size);
    match &file.content {
        FileContent::Markdown { .. } => format!("Markdown · {size}"),
        FileContent::Code { language, text } => {
            format!(
                "{} · {} lines · {size}",
                short_language(language),
                text.lines.len()
            )
        }
        FileContent::Text { text } => format!("Text · {} lines · {size}", text.lines.len()),
        FileContent::Image {
            format,
            width,
            height,
            ..
        } => match (width, height) {
            (Some(w), Some(h)) => {
                format!("{} image · {w} × {h} px · {size}", format.to_uppercase())
            }
            _ => format!("{} image · {size}", format.to_uppercase()),
        },
        FileContent::Binary { mime } => format!("Binary · {mime} · {size}"),
        FileContent::TooLarge { mime, .. } => format!("Too large · {mime} · {size}"),
    }
}

/// `Bourne Again Shell (bash)` → `Bourne Again Shell`.
fn short_language(language: &str) -> &str {
    language.split(" (").next().unwrap_or(language)
}

pub(super) fn human_size(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    let value = bytes as f64;
    if value < KB {
        format!("{bytes} B")
    } else if value < KB * KB {
        format!("{:.1} KB", value / KB)
    } else {
        format!("{:.1} MB", value / KB / KB)
    }
}

/// A folder that could not be opened: an invalid skill (no `SKILL.md`) or
/// a folder that is gone.
fn draw_open_error(
    frame: &mut Frame<'_>,
    area: Rect,
    reader: &Reader,
    error: &ReaderError,
    p: Palette,
) {
    let width = usize::from(area.width.min(72));
    let headline = match error.code() {
        "invalid-skill" => "Invalid skill: no SKILL.md",
        "not-found" => "Skill folder not found",
        _ => "The skill folder could not be opened",
    };
    let mut lines = vec![Line::from(vec![
        Span::styled("! ", p.error()),
        Span::styled(headline, p.error().add_modifier(Modifier::BOLD)),
    ])];
    lines.push(Line::from(""));
    for chunk in wrap(&error.to_string(), width) {
        lines.push(Line::from(Span::styled(chunk, p.text())));
    }
    lines.push(Line::from(""));
    let hint = if error.code() == "invalid-skill" {
        format!(
            "Add a SKILL.md with a name and description to {} so agents load it, or remove the folder.",
            reader.name
        )
    } else {
        "Rescan (r) to refresh the inventory.".to_owned()
    };
    for chunk in wrap(&hint, width) {
        lines.push(Line::from(Span::styled(chunk, p.muted())));
    }
    frame.render_widget(Paragraph::new(lines), area);
}

/// One entry of the file list: indented by depth, folders with a slash,
/// links with an arrow (outside the folder: muted, not readable).
fn entry_spans(reader: &Reader, index: usize, p: Palette) -> (String, Style) {
    let entry = &reader.entries[index];
    let indent = "  ".repeat(entry.depth);
    match &entry.kind {
        EntryKind::File { .. } => (format!("{indent}{}", entry.name), p.text()),
        EntryKind::Folder {
            depth_limited,
            error,
        } => {
            let mut text = format!("{indent}{}/", entry.name);
            if *depth_limited {
                text.push_str(" …");
            }
            if error.is_some() {
                text.push_str(" !");
            }
            (text, p.muted())
        }
        EntryKind::Link { inside: true, .. } => (format!("{indent}↪ {}", entry.name), p.text()),
        EntryKind::Link { inside: false, .. } => {
            (format!("{indent}↪ {} (outside)", entry.name), p.muted())
        }
        EntryKind::Collapsed {
            count,
            count_capped,
        } => (
            format!(
                "{indent}{}/ ({count}{})",
                entry.name,
                if *count_capped { "+" } else { "" }
            ),
            p.muted(),
        ),
    }
}

fn draw_file_column(frame: &mut Frame<'_>, area: Rect, app: &App, reader: &Reader, p: Palette) {
    let height = usize::from(area.height);
    let current = reader.current_entry();
    let rows = reader.entries.len() + usize::from(reader.truncated);
    let at = current.unwrap_or(0);
    let offset = (at + 2)
        .saturating_sub(height)
        .min(rows.saturating_sub(height));
    let buffer = frame.buffer_mut();
    for (line, index) in (offset..reader.entries.len()).take(height).enumerate() {
        let y = area.y + line as u16;
        let rect = Rect::new(area.x, y, area.width, 1);
        let (text, style) = entry_spans(reader, index, p);
        let on = Some(index) == current;
        if on {
            buffer.set_style(rect, p.bg(p.selection_bg));
            buffer.set_string(area.x, y, "▎", p.accent());
        }
        let style = if on {
            style.add_modifier(Modifier::BOLD)
        } else {
            style
        };
        let style = if on && p.is_plain() {
            style.add_modifier(Modifier::REVERSED)
        } else {
            style
        };
        put(
            buffer,
            area.x + 2,
            y,
            vec![Span::styled(text, style)],
            area.width.saturating_sub(2),
        );
        hit(app, rect, Hit::ReaderFile(index));
    }
    if reader.truncated && reader.entries.len() - offset < height {
        let y = area.y + (reader.entries.len() - offset) as u16;
        put(
            buffer,
            area.x + 2,
            y,
            vec![Span::styled("… more not listed", p.muted())],
            area.width.saturating_sub(2),
        );
    }
}

/// The `f` picker of narrow terminals: every readable file, the cursor
/// marked.
fn draw_picker_list(
    frame: &mut Frame<'_>,
    area: Rect,
    app: &App,
    reader: &Reader,
    cursor: usize,
    p: Palette,
) {
    let mut lines = vec![
        Line::from(Span::styled(
            "FILES",
            p.muted().add_modifier(Modifier::BOLD),
        )),
        Line::from(""),
    ];
    let height = usize::from(area.height.saturating_sub(2));
    let offset = (cursor + 1).saturating_sub(height);
    for (position, &index) in reader.files.iter().enumerate().skip(offset).take(height) {
        let entry = &reader.entries[index];
        let on = position == cursor;
        lines.push(choice_line(entry.path.clone(), on, p));
        let y = area.y + 2 + (position - offset) as u16;
        hit(
            app,
            Rect::new(area.x, y, area.width, 1),
            Hit::ReaderFile(index),
        );
    }
    frame.render_widget(Paragraph::new(lines), area);
}

fn draw_content(frame: &mut Frame<'_>, area: Rect, app: &App, reader: &Reader, p: Palette) {
    let width = usize::from(area.width).max(10);
    let lines = match (&reader.file, reader.is_loading()) {
        (_, true) => vec![Line::from(vec![
            Span::styled(format!("{} ", app.spinner()), p.accent()),
            Span::styled(
                format!("Opening {}…", reader.current_path().unwrap_or("the file")),
                p.muted(),
            ),
        ])],
        (Some(Ok(file)), false) => content_lines(file, p, width),
        (Some(Err(error)), false) => error_lines(error, p, width),
        (None, false) => {
            let text = match &reader.error {
                Some(error) => error.to_string(),
                None => "This skill has no files the reader can open.".to_owned(),
            };
            wrap(&text, width)
                .into_iter()
                .map(|line| Line::from(Span::styled(line, p.muted())))
                .collect()
        }
    };
    let max = lines.len().saturating_sub(usize::from(area.height));
    reader.max_scroll.set(max.min(usize::from(u16::MAX)) as u16);
    let scroll = reader.scroll.min(max as u16);
    frame.render_widget(Paragraph::new(lines).scroll((scroll, 0)), area);
}

fn error_lines(error: &ReaderError, p: Palette, width: usize) -> Vec<Line<'static>> {
    let mut lines = Vec::new();
    for (index, chunk) in wrap(&error.to_string(), width.saturating_sub(2))
        .into_iter()
        .enumerate()
    {
        let lead = if index == 0 { "! " } else { "  " };
        lines.push(Line::from(vec![
            Span::styled(lead, p.error()),
            Span::styled(chunk, p.text()),
        ]));
    }
    lines
}

/// The lines of a file: notices (truncated, masked secrets), then the
/// body in its own style.
pub(super) fn content_lines(file: &SkillFile, p: Palette, width: usize) -> Vec<Line<'static>> {
    let mut lines = Vec::new();
    if let Some(text) = file.content.text() {
        lines.extend(notices(file, text, p, width));
    }
    match &file.content {
        FileContent::Markdown { text, .. } => lines.extend(markdown_lines(text, p, width)),
        FileContent::Code { text, .. } => lines.extend(code_lines(text, p, width)),
        FileContent::Text { text } => {
            for line in &text.lines {
                lines.extend(wrap_styled(&styled(text, line, p), width, ""));
            }
        }
        FileContent::Image { .. } | FileContent::Binary { .. } | FileContent::TooLarge { .. } => {
            lines.extend(no_preview_lines(file, p, width));
        }
    }
    lines
}

/// The truncation notice and the masked-secrets notice.
fn notices(file: &SkillFile, text: &TextBody, p: Palette, width: usize) -> Vec<Line<'static>> {
    let mut lines = Vec::new();
    if text.truncated {
        let shown = human_size(inventory_core::reader::MAX_TEXT_BYTES);
        let notice = format!(
            "⚠ Showing the first {shown} of {}. Press e to open the whole file.",
            human_size(file.size)
        );
        for chunk in wrap(&notice, width) {
            lines.push(Line::from(Span::styled(chunk, p.warn())));
        }
    }
    if text.secret_count > 0 && !text.secrets_revealed {
        let count = text.secret_count;
        let notice = format!(
            "⚠ {count} secret{} masked (***). Loadglass never shows secret values.",
            if count == 1 { "" } else { "s" }
        );
        for chunk in wrap(&notice, width) {
            lines.push(Line::from(Span::styled(chunk, p.warn())));
        }
    }
    if !lines.is_empty() {
        lines.push(Line::from(""));
    }
    lines
}

/// Images, binaries, and files too large to open: what the file is, and
/// `e` to open it in the default app.
fn no_preview_lines(file: &SkillFile, p: Palette, width: usize) -> Vec<Line<'static>> {
    let (headline, detail) = match &file.content {
        FileContent::Image {
            format,
            width: w,
            height: h,
            ..
        } => (
            format!("{} image", format.to_uppercase()),
            match (w, h) {
                (Some(w), Some(h)) => format!("{w} × {h} px · {}", human_size(file.size)),
                _ => human_size(file.size),
            },
        ),
        FileContent::Binary { mime } => (
            "Binary file".to_owned(),
            format!("{mime} · {} · not shown here", human_size(file.size)),
        ),
        FileContent::TooLarge { mime, limit } => (
            "Too large to show".to_owned(),
            format!(
                "{mime} · {}; the reader opens files up to {}",
                human_size(file.size),
                human_size(*limit)
            ),
        ),
        _ => (String::new(), String::new()),
    };
    let mut lines = vec![Line::from(Span::styled(
        headline,
        p.text().add_modifier(Modifier::BOLD),
    ))];
    for chunk in wrap(&detail, width) {
        lines.push(Line::from(Span::styled(chunk, p.muted())));
    }
    lines.push(Line::from(""));
    let mut open = keycap("e", p);
    open.push(Span::styled(" open in the default app", p.muted()));
    lines.push(Line::from(open));
    lines
}

/// A line's spans in their token styles; masked secrets in the warning
/// colour.
fn styled(text: &TextBody, line: &inventory_core::reader::Line, p: Palette) -> Vec<Span<'static>> {
    line.spans
        .iter()
        .map(|span| {
            let mut style = span.class.map_or_else(|| p.text(), |class| p.token(class));
            if span.secret {
                style = p.warn();
            }
            Span::styled(text.span_text(span).replace('\t', "    "), style)
        })
        .collect()
}

/// Code: a line-number gutter, token colours, long lines cut.
fn code_lines(text: &TextBody, p: Palette, width: usize) -> Vec<Line<'static>> {
    let digits = text.lines.len().max(1).to_string().len();
    let room = width.saturating_sub(digits + 3);
    text.lines
        .iter()
        .enumerate()
        .map(|(index, line)| {
            let mut spans = vec![Span::styled(
                format!("{:>digits$}  ", index + 1),
                p.muted().add_modifier(Modifier::DIM),
            )];
            spans.extend(fit(styled(text, line, p), room));
            Line::from(spans)
        })
        .collect()
}

/// Markdown: headings without their `#`s, `•` list bullets, quotes with a
/// bar, fenced code with a gutter, the rest wrapped to the width.
fn markdown_lines(text: &TextBody, p: Palette, width: usize) -> Vec<Line<'static>> {
    let mut lines = Vec::new();
    let mut fence: Option<String> = None;
    for line in &text.lines {
        // Tabs are expanded in the spans too, so byte offsets agree.
        let raw = text.line_text(line).replace('\t', "    ");
        let trimmed = raw.trim_start();
        let spans = styled(text, line, p);
        if let Some(marker) = &fence {
            if trimmed.starts_with(marker.as_str()) {
                fence = None;
                lines.push(Line::from(Span::styled(
                    "╰".to_owned() + &"─".repeat(width.saturating_sub(1).min(24)),
                    p.line(),
                )));
            } else {
                let mut row = vec![Span::styled("│ ", p.line())];
                row.extend(fit(spans, width.saturating_sub(2)));
                lines.push(Line::from(row));
            }
            continue;
        }
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            let marker = &trimmed[..3];
            fence = Some(marker.to_owned());
            let language = trimmed
                .trim_start_matches(marker.chars().next().unwrap_or('`'))
                .trim();
            let mut row = vec![Span::styled("╭─ ", p.line())];
            if !language.is_empty() {
                row.push(Span::styled(language.to_owned(), p.muted()));
                row.push(Span::styled(" ", p.line()));
            }
            lines.push(Line::from(row));
            continue;
        }
        let indent = raw.len() - trimmed.len();
        let hashes = trimmed.chars().take_while(|c| *c == '#').count();
        if (1..=6).contains(&hashes) && trimmed[hashes..].starts_with(' ') {
            let style = p.token(inventory_core::reader::TokenClass::Heading);
            let style = if hashes == 1 {
                style.add_modifier(Modifier::UNDERLINED)
            } else {
                style
            };
            let rest: Vec<Span<'static>> = drop_prefix(spans, indent + hashes + 1)
                .into_iter()
                .map(|span| {
                    let patched = span.style.patch(style);
                    span.style(patched)
                })
                .collect();
            lines.extend(wrap_styled(&rest, width, ""));
            continue;
        }
        let bullet = ["- ", "* ", "+ "].iter().any(|b| trimmed.starts_with(b));
        let ordered = trimmed.split_once(". ").is_some_and(|(n, _)| {
            !n.is_empty() && n.len() <= 3 && n.chars().all(|c| c.is_ascii_digit())
        });
        if bullet || ordered {
            let marker_len = if bullet {
                2
            } else {
                trimmed.find(". ").map_or(0, |at| at + 2)
            };
            let marker = if bullet {
                "• ".to_owned()
            } else {
                trimmed[..marker_len].to_owned()
            };
            let pad = " ".repeat(indent);
            let hang = " ".repeat(indent + marker.chars().count());
            let mut row = vec![Span::raw(pad), Span::styled(marker, p.accent())];
            row.extend(drop_prefix(spans, indent + marker_len));
            lines.extend(wrap_styled(&row, width, &hang));
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix('>') {
            let skip = indent + 1 + usize::from(rest.starts_with(' '));
            let mut row = vec![Span::styled("▍ ", p.line())];
            row.extend(drop_prefix(spans, skip).into_iter().map(|span| {
                let patched = span.style.add_modifier(Modifier::ITALIC);
                span.style(patched)
            }));
            lines.extend(wrap_styled(&row, width, "  "));
            continue;
        }
        lines.extend(wrap_styled(&spans, width, ""));
    }
    lines
}

/// `spans` without their first `bytes` bytes.
fn drop_prefix(spans: Vec<Span<'static>>, bytes: usize) -> Vec<Span<'static>> {
    let mut left = bytes;
    let mut out = Vec::new();
    for span in spans {
        let len = span.content.len();
        if left >= len {
            left -= len;
            continue;
        }
        if left > 0 {
            let content = span.content.get(left..).unwrap_or_default().to_owned();
            left = 0;
            out.push(Span::styled(content, span.style));
        } else {
            out.push(span);
        }
    }
    out
}

/// Word-wraps styled spans to `width` columns; continuation lines start
/// with `hang`. Words longer than a line break anywhere.
pub(super) fn wrap_styled(spans: &[Span<'static>], width: usize, hang: &str) -> Vec<Line<'static>> {
    let width = width.max(hang.chars().count() + 4);
    let chars: Vec<(char, Style)> = spans
        .iter()
        .flat_map(|span| span.content.chars().map(move |c| (c, span.style)))
        .collect();
    if chars.is_empty() {
        return vec![Line::from("")];
    }
    let mut rows: Vec<Vec<(char, Style)>> = Vec::new();
    let mut row: Vec<(char, Style)> = Vec::new();
    let mut start = 0;
    let lead = hang.chars().count();
    let mut index = 0;
    while index < chars.len() {
        let room = if rows.is_empty() { width } else { width - lead };
        let end = (start + room).min(chars.len());
        if end == chars.len() {
            row.extend_from_slice(&chars[start..end]);
            rows.push(std::mem::take(&mut row));
            break;
        }
        // Break at the last space within the room, else mid-word.
        let cut = (start + 1..=end)
            .rev()
            .find(|&at| chars[at].0 == ' ')
            .unwrap_or(end);
        row.extend_from_slice(&chars[start..cut]);
        rows.push(std::mem::take(&mut row));
        start = cut;
        while start < chars.len() && chars[start].0 == ' ' {
            start += 1;
        }
        index = start;
    }
    rows.into_iter()
        .enumerate()
        .map(|(number, row)| {
            let mut out: Vec<Span<'static>> = Vec::new();
            if number > 0 && !hang.is_empty() {
                out.push(Span::raw(hang.to_owned()));
            }
            let mut text = String::new();
            let mut style = None;
            for (c, s) in row {
                if style.is_some_and(|current| current != s) {
                    out.push(Span::styled(
                        std::mem::take(&mut text),
                        style.unwrap_or_default(),
                    ));
                }
                style = Some(s);
                text.push(c);
            }
            if !text.is_empty() {
                out.push(Span::styled(text, style.unwrap_or_default()));
            }
            Line::from(out)
        })
        .collect()
}
