//! Rendering. Layout and wording follow the Omarchy plugin
//! (`apps/omarchy/Inventory*.qml`): a header with the title, a rounded
//! search field and `+ Add` / `Rescan` buttons; kind tabs and owner tabs
//! with counts and an accent underline; a bar of client chips; two-line
//! list rows (name, then the description) with a full-width selection bar;
//! an inspector with a state pill and OWNERSHIP / CLIENTS / LOCATION
//! sections; and a footer of keycaps next to the scan status.
//!
//! With a truecolor theme (Omarchy's `colors.toml`, or the built-in one) the
//! whole screen is painted in the theme's colours and client logos are real
//! images where the terminal supports them ([`crate::logos`]). With the ANSI
//! palette nothing is filled, so the terminal's own background shows;
//! `NO_COLOR` uses only bold, dim, and reverse.
//!
//! Every clickable element registers a [`Hit`] while it is drawn, so mouse
//! clicks resolve against exactly what is on screen.

use crate::app::{App, AppStatus};
use crate::effective::Effective;
use crate::forms::{Form, FormKind, Picker, PickerAction};
use crate::logos::{LOGO_COLS, Logos};
use crate::manage::{self, ReaderState};
use crate::menu::{ActionsMenu, MenuGroup};
use crate::model::{
    Facet, Owner, Page, PathContext, Row, client_label, facet_values, has_owner, kind_label,
    owner_sentence, state_label,
};
use crate::theme::Palette;
use ratatui::Frame;
use ratatui::buffer::Buffer;
use ratatui::layout::{Alignment, Constraint, Direction, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Borders, Clear, Padding, Paragraph, Wrap};
use std::collections::{BTreeMap, BTreeSet};

/// Wide enough for the list and inspector side by side.
pub const SPLIT_WIDTH: u16 = 100;
/// Tall enough for the boxed search field and roomy list rows.
const TALL_HEIGHT: u16 = 30;
/// Width of the label column in the inspector.
const LABEL_WIDTH: usize = 16;
/// Horizontal padding inside panes and overlays.
const PAD: u16 = 2;
/// Left and right margin of the whole screen.
const MARGIN: u16 = 2;

/// Rounded pill ends (Powerline half circles).
const ROUND_LEFT: &str = "\u{e0b6}";
const ROUND_RIGHT: &str = "\u{e0b4}";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tone {
    Warn,
    Error,
    Muted,
    /// An update is available.
    Accent,
}

fn tone(p: Palette, tone: Tone) -> Style {
    match tone {
        Tone::Warn => p.warn(),
        Tone::Error => p.error(),
        Tone::Muted => p.muted(),
        Tone::Accent => p.accent(),
    }
}

/// A clickable region of the last frame.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Hit {
    /// A record in the list (any of its lines).
    Row(usize),
    /// The list pane (wheel scrolls the selection).
    List,
    /// The inspector pane (wheel scrolls it on narrow terminals).
    Detail,
    Kind(Page),
    Owner(Owner),
    /// A client chip; `None` is "All clients".
    Client(Option<String>),
    /// "x clears" next to the facet chips.
    ClearFacets,
    Search,
    Add,
    Rescan,
    /// Inside an open overlay; clicks there do not fall through.
    Overlay,
}

fn hit(app: &App, area: Rect, target: Hit) {
    if area.width > 0 && area.height > 0 {
        app.hits.borrow_mut().push((area, target));
    }
}

/// The topmost clickable element at a cell of the last frame.
pub fn hit_at(app: &App, x: u16, y: u16) -> Option<Hit> {
    app.hits
        .borrow()
        .iter()
        .rev()
        .find(|(area, _)| {
            x >= area.x && x < area.x + area.width && y >= area.y && y < area.y + area.height
        })
        .map(|(_, target)| target.clone())
}

// ------------------------------------------------------------------ helpers

fn width_of(spans: &[Span<'_>]) -> usize {
    spans.iter().map(|span| span.width()).sum()
}

fn truncate(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_owned();
    }
    if max == 0 {
        return String::new();
    }
    let mut out = text.chars().take(max - 1).collect::<String>();
    out.push('…');
    out
}

/// Cuts spans to `max` columns, ending with `…` when something was cut.
/// Logo spans are never split: they are dropped whole.
fn fit(spans: Vec<Span<'static>>, max: usize) -> Vec<Span<'static>> {
    if width_of(&spans) <= max {
        return spans;
    }
    let mut out = Vec::new();
    let mut left = max;
    for span in spans {
        let len = span.width();
        if len < left {
            left -= len;
            out.push(span);
        } else {
            if !is_logo(&span) {
                out.push(Span::styled(truncate(&span.content, left), span.style));
            }
            break;
        }
    }
    out
}

fn is_logo(span: &Span<'_>) -> bool {
    span.content.starts_with('\u{10EEEE}')
}

/// `left` flush left and `right` flush right on one line of `width`.
fn spread(left: Vec<Span<'static>>, right: Vec<Span<'static>>, width: usize) -> Line<'static> {
    let left = fit(left, width);
    let used = width_of(&left);
    let room = width.saturating_sub(used + 2);
    let mut spans = left;
    if room >= 8 && !right.is_empty() {
        let right = fit(right, room);
        let pad = width - used - width_of(&right);
        spans.push(Span::raw(" ".repeat(pad)));
        spans.extend(right);
    }
    Line::from(spans)
}

/// Text of a line with logo images shown as `[]`.
fn plain(line: &Line<'_>) -> String {
    line.spans
        .iter()
        .map(|span| {
            if is_logo(span) {
                "[]".to_owned()
            } else {
                span.content.to_string()
            }
        })
        .collect()
}

/// Word wrap; words longer than a line (paths) break anywhere.
fn wrap(text: &str, width: usize) -> Vec<String> {
    let width = width.max(1);
    let mut lines = Vec::new();
    for paragraph in text.split('\n') {
        let mut line = String::new();
        for word in paragraph.split_whitespace() {
            let word_len = word.chars().count();
            let line_len = line.chars().count();
            if line_len > 0 && line_len + 1 + word_len > width {
                lines.push(std::mem::take(&mut line));
            }
            if word_len > width {
                if !line.is_empty() {
                    lines.push(std::mem::take(&mut line));
                }
                let chars = word.chars().collect::<Vec<_>>();
                let mut chunks = chars.chunks(width).peekable();
                while let Some(chunk) = chunks.next() {
                    let chunk = chunk.iter().collect::<String>();
                    if chunks.peek().is_some() {
                        lines.push(chunk);
                    } else {
                        line = chunk;
                    }
                }
            } else {
                if !line.is_empty() {
                    line.push(' ');
                }
                line.push_str(word);
            }
        }
        lines.push(line);
    }
    lines
}

fn centered(area: Rect, width: u16, height: u16) -> Rect {
    let width = width.min(area.width);
    let height = height.min(area.height);
    Rect {
        x: area.x + (area.width - width) / 2,
        y: area.y + (area.height - height) / 2,
        width,
        height,
    }
}

fn inset(area: Rect, horizontal: u16, vertical: u16) -> Rect {
    Rect {
        x: area.x + horizontal.min(area.width / 2),
        y: area.y + vertical.min(area.height / 2),
        width: area.width.saturating_sub(horizontal * 2),
        height: area.height.saturating_sub(vertical * 2),
    }
}

fn fill(frame: &mut Frame<'_>, area: Rect, style: Style) {
    frame.render_widget(Block::default().style(style), area);
}

/// Draws `spans` at `(x, y)` within `max` columns; returns the drawn area.
fn put(buffer: &mut Buffer, x: u16, y: u16, spans: Vec<Span<'static>>, max: u16) -> Rect {
    let line = Line::from(fit(spans, usize::from(max)));
    let width = (line.width() as u16).min(max);
    buffer.set_line(x, y, &line, max);
    Rect::new(x, y, width, 1)
}

/// Overview cards: a rounded hairline border, filled in a theme.
fn card(p: Palette) -> Block<'static> {
    let block = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(p.line())
        .padding(Padding::horizontal(1));
    if p.filled() {
        block.style(p.bg(p.base_bg))
    } else {
        block
    }
}

/// Help, views, and manage overlays: a raised sheet with a rounded border.
fn overlay(p: Palette) -> Block<'static> {
    let block = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .padding(Padding::new(PAD, PAD, 1, 1));
    if p.filled() {
        block
            .border_style(p.fg(p.accent_color()).patch(p.bg(p.panel_bg)))
            .style(p.bg(p.panel_bg))
    } else {
        block
            .border_style(p.muted())
            .padding(Padding::horizontal(1))
    }
}

/// Fades everything already drawn so an overlay stands out (logo cells keep
/// their colour: it is their image id).
fn scrim(buffer: &mut Buffer, p: Palette) {
    if !p.filled() {
        return;
    }
    let muted = p.muted().fg;
    for cell in buffer.content.iter_mut() {
        if cell.symbol().starts_with('\u{10EEEE}') {
            continue;
        }
        if let Some(color) = muted {
            cell.set_fg(crate::theme::mix(cell.fg, color, 0.6));
        }
        cell.set_bg(crate::theme::mix(cell.bg, p.strip_bg, 0.5));
    }
}

/// A key drawn as a small keycap: a pill on the card colour in a theme,
/// bold accent text otherwise.
fn keycap(key: &str, p: Palette) -> Vec<Span<'static>> {
    if !p.filled() {
        return vec![Span::styled(
            key.to_owned(),
            p.accent().add_modifier(Modifier::BOLD),
        )];
    }
    pill(key, p.text().add_modifier(Modifier::BOLD), p.card_bg, p)
}

/// `text` on a `bg` pill, with rounded ends where the terminal draws them.
fn pill(text: &str, style: Style, bg: ratatui::style::Color, p: Palette) -> Vec<Span<'static>> {
    let body = style.patch(p.bg(bg));
    if p.rounded {
        let edge = p.fg(bg);
        vec![
            Span::styled(ROUND_LEFT, edge),
            Span::styled(text.to_owned(), body),
            Span::styled(ROUND_RIGHT, edge),
        ]
    } else {
        vec![Span::styled(format!(" {text} "), body)]
    }
}

/// A client's logo: the bundled image when the terminal shows images, its
/// Nerd Font mark in glyph mode, else its two-letter monogram in the
/// client's colour. `dim` fades it for a client that has the item off.
fn logo(app_logos: Option<&Logos>, client: &str, p: Palette, dim: bool) -> Span<'static> {
    if let Some(span) = app_logos.and_then(|logos| logos.span(client, dim)) {
        return span;
    }
    let style = p.client(client).add_modifier(Modifier::BOLD);
    let style = if dim {
        style.add_modifier(Modifier::DIM)
    } else {
        style
    };
    if let Some(glyph) = app_logos.and_then(|logos| logos.glyph(client)) {
        return Span::styled(
            format!("{glyph:<width$}", width = LOGO_COLS as usize),
            style,
        );
    }
    let mark = client_mark(client);
    if dim {
        return Span::styled(
            format!("{mark:<width$}", width = LOGO_COLS as usize),
            p.muted().add_modifier(Modifier::DIM),
        );
    }
    let style = if p.filled() {
        style.patch(p.bg(p.card_bg))
    } else {
        style
    };
    Span::styled(format!("{mark:<width$}", width = LOGO_COLS as usize), style)
}

/// `HH:MM` of an RFC 3339 timestamp, shifted to local time when the offset
/// is known and the timestamp is UTC.
pub(crate) fn scan_time(completed_at: &str, utc_offset: Option<i32>) -> String {
    let (Some(hours), Some(minutes)) = (completed_at.get(11..13), completed_at.get(14..16)) else {
        return String::new();
    };
    let (Ok(hours), Ok(minutes)) = (hours.parse::<i32>(), minutes.parse::<i32>()) else {
        return String::new();
    };
    if !completed_at.ends_with('Z') {
        return format!("{hours:02}:{minutes:02}");
    }
    match utc_offset {
        Some(offset) => {
            let total = (hours * 60 + minutes + offset).rem_euclid(24 * 60);
            format!("{:02}:{:02}", total / 60, total % 60)
        }
        None => format!("{hours:02}:{minutes:02} UTC"),
    }
}

// ------------------------------------------------------------------ frame

pub fn draw(frame: &mut Frame<'_>, app: &App) {
    app.hits.borrow_mut().clear();
    let p = app.palette;
    let area = frame.area();
    fill(frame, area, p.bg(p.base_bg).patch(p.text()));
    if area.width < 20 || area.height < 8 {
        return;
    }
    let tall = area.height >= TALL_HEIGHT;
    let inner_width = area.width.saturating_sub(MARGIN * 2);
    let split_tabs = tabs_split(app, p, inner_width);
    let bar = client_bar_visible(app);
    let footer = footer_height(app, p, inner_width);
    let mut constraints = vec![];
    if tall {
        constraints.push(Constraint::Length(1)); // top margin
    }
    constraints.push(Constraint::Length(if tall { 3 } else { 1 })); // header
    constraints.push(Constraint::Length(1)); // gap
    constraints.push(Constraint::Length(if split_tabs { 4 } else { 2 })); // tabs
    if bar {
        constraints.push(Constraint::Length(1));
    }
    constraints.push(Constraint::Length(1)); // gap
    constraints.push(Constraint::Min(3)); // body
    constraints.push(Constraint::Length(footer));
    let rows = Layout::default()
        .direction(Direction::Vertical)
        .constraints(constraints)
        .split(area);
    let mut next = rows.iter().copied();
    if tall {
        next.next();
    }
    let header = next.next().unwrap_or_default();
    next.next();
    let tabs = next.next().unwrap_or_default();
    let bar_area = if bar { next.next() } else { None };
    next.next();
    let body = next.next().unwrap_or_default();
    let footer_area = next.next().unwrap_or_default();
    let margin = |rect: Rect| Rect {
        x: rect.x + MARGIN,
        width: rect.width.saturating_sub(MARGIN * 2),
        ..rect
    };
    draw_header(frame, margin(header), app, p);
    // Tabs and chips have a one-column pad; pull them left so their text
    // lines up with the title.
    let outdent = |rect: Rect| Rect {
        x: rect.x.saturating_sub(1),
        width: rect.width + 1,
        ..rect
    };
    draw_tabs(frame, outdent(margin(tabs)), app, p, split_tabs);
    if let Some(bar_area) = bar_area {
        draw_client_bar(frame, outdent(margin(bar_area)), app, p);
    }
    if app.page == Page::Overview {
        draw_overview(frame, margin(body), app, p);
    } else {
        draw_inventory(frame, margin(body), app, p);
    }
    draw_footer(frame, margin(footer_area), app, p);
    let open = app.views_open
        || app.help_open
        || app.picker.is_some()
        || app.form.is_some()
        || app.menu.is_some();
    if open {
        scrim(frame.buffer_mut(), p);
    }
    if app.views_open {
        draw_views_menu(frame, area, app, p);
    }
    if app.help_open {
        draw_help(frame, area, app, p);
    }
    if let Some(picker) = &app.picker {
        draw_picker(frame, area, app, picker, p);
    }
    if let Some(form) = &app.form {
        draw_form(frame, area, app, form, p);
    }
    if let Some(menu) = &app.menu {
        draw_menu(frame, area, app, menu, p);
    }
}

// ------------------------------------------------------------------ header

/// Title, search field, and buttons. On tall terminals the field and the
/// buttons are rounded boxes three rows high; otherwise one row.
fn draw_header(frame: &mut Frame<'_>, area: Rect, app: &App, p: Palette) {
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
fn tabs_split(app: &App, p: Palette, width: u16) -> bool {
    let owners = owner_tabs(app, p);
    !owners.is_empty()
        && tabs_width(&kind_tabs(app, p)) + tabs_width(&owners) + 4 > usize::from(width)
}

/// Whether the screen is drawn without a header status line: the scan step
/// is shown in the middle of the screen (first scan, nothing to list yet).
fn scan_in_centre(app: &App) -> bool {
    app.status == AppStatus::Scanning && app.records.is_empty()
}

/// Scan status for the footer: spinner and step while scanning, then the
/// scan time and what the list shows. `compact` leaves out the context
/// estimate.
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

fn status_spans(app: &App, p: Palette, compact: bool) -> Vec<Span<'static>> {
    // The update hint leads; the scan status after it reads as before.
    let mut spans = update_spans(app, p, compact);
    spans.extend(scan_status_spans(app, p, compact));
    spans
}

fn scan_status_spans(app: &App, p: Palette, compact: bool) -> Vec<Span<'static>> {
    let mut spans = Vec::new();
    match app.status {
        AppStatus::Scanning => {
            spans.push(Span::styled(format!("{} ", app.spinner()), p.accent()));
            if scan_in_centre(app) {
                spans.push(Span::styled("Scanning…", p.text()));
            } else {
                spans.push(Span::styled(
                    format!("Rescanning · {}", app.progress),
                    p.text(),
                ));
            }
            return spans;
        }
        AppStatus::Empty => {
            spans.push(Span::styled("No scan yet · press r to scan", p.muted()));
            return spans;
        }
        AppStatus::Error => {
            spans.push(Span::styled("! Scan failed · press r to retry", p.error()));
        }
        AppStatus::Cancelled => spans.push(Span::styled("Scan cancelled", p.warn())),
        AppStatus::Timeout => spans.push(Span::styled("Scan timed out", p.warn())),
        AppStatus::Ready | AppStatus::Partial => {}
    }
    if let Some(snapshot) = &app.snapshot {
        if !spans.is_empty() {
            spans.push(Span::styled(" · showing previous · ", p.muted()));
        }
        let time = scan_time(&snapshot.scan.completed_at, app.utc_offset);
        let shown = app.listed_rows().len();
        let mut text = if time.is_empty() {
            "Scanned".to_owned()
        } else {
            format!("Scanned {time}")
        };
        text.push_str(&format!(" · {shown} shown"));
        // What is actually in effect, when that is not simply everything.
        if app.page.has_owners() && shown > 0 {
            let active = app.active_count();
            match app.filters.client.as_deref() {
                Some(client) => {
                    text.push_str(&format!(" · {active} loaded by {}", client_label(client)));
                }
                None if active != shown => text.push_str(&format!(" · {active} active")),
                None => {}
            }
        }
        if !compact {
            text.push_str(&app.context_summary());
        }
        spans.push(Span::styled(text, p.muted()));
        if snapshot.scan.status == "partial" {
            spans.push(Span::styled(" · some sources had issues", p.warn()));
        }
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
/// tab is bold on a raised fill with an accent underline (drawn by
/// [`draw_tab_row`]).
struct Tab {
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
        let bg = if self.selected && p.filled() {
            p.bg(p.card_bg)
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

/// Kind tabs on the left and owner tabs on the right (or on the next row
/// pair when they do not fit), each row with its underline row below.
fn draw_tabs(frame: &mut Frame<'_>, area: Rect, app: &App, p: Palette, split: bool) {
    let kinds = kind_tabs(app, p);
    let owners = owner_tabs(app, p);
    draw_tab_row(frame, area.x, area.y, area.width, &kinds, app, p);
    if owners.is_empty() {
        return;
    }
    if split {
        draw_tab_row(frame, area.x, area.y + 2, area.width, &owners, app, p);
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
        hit(app, Rect { height: 2, ..drawn }, tab.target.clone());
        if tab.selected {
            let under = drawn.width.saturating_sub(2);
            frame.buffer_mut().set_string(
                drawn.x + 1,
                y + 1,
                "▔".repeat(usize::from(under)),
                p.accent(),
            );
        }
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

// ------------------------------------------------------------------ client bar

/// Client filter values offered on this page.
fn client_choices(app: &App) -> Vec<String> {
    let mut values = facet_values(&app.all_rows, Facet::Client);
    if let Some(current) = &app.filters.client {
        if !values
            .iter()
            .any(|value| value.eq_ignore_ascii_case(current))
        {
            values.push(current.clone());
        }
    }
    values
}

/// Other facets than the client one, as `(name, value)`.
fn other_facets(app: &App) -> Vec<(&'static str, String)> {
    let filters = &app.filters;
    [
        ("scope", filters.scope.clone()),
        ("origin", filters.origin.clone()),
        ("status", filters.status.clone()),
        ("transport", filters.transport.clone()),
    ]
    .into_iter()
    .filter_map(|(label, value)| value.map(|value| (label, value)))
    .collect()
}

fn client_bar_visible(app: &App) -> bool {
    (app.page.has_owners() && !client_choices(app).is_empty()) || app.filters.active_count() > 0
}

/// "All clients" and one chip per installed client (logo, and the name when
/// the row has room), like the plugin's filter bar; other facets on the
/// right with "x clears".
fn draw_client_bar(frame: &mut Frame<'_>, area: Rect, app: &App, p: Palette) {
    let logos = app.logos.as_ref();
    let mut right = Vec::new();
    for (label, value) in other_facets(app) {
        right.push(Span::styled(format!("{label} "), p.muted()));
        right.push(Span::styled(value, p.accent()));
        right.push(Span::raw("  "));
    }
    if app.filters.active_count() > 0 {
        right.push(Span::styled("x clears", p.muted()));
    }
    let right_width = width_of(&right) as u16;
    let right_x = area.x + area.width.saturating_sub(right_width);
    if !right.is_empty() {
        let drawn = put(frame.buffer_mut(), right_x, area.y, right, right_width);
        let clear_width = 8.min(drawn.width);
        hit(
            app,
            Rect::new(drawn.x + drawn.width - clear_width, area.y, clear_width, 1),
            Hit::ClearFacets,
        );
    }
    let room = area.width.saturating_sub(right_width + 2);
    let choices = if app.page.has_owners() {
        client_choices(app)
    } else {
        Vec::new()
    };
    if choices.is_empty() {
        return;
    }
    let selected = app.filters.client.as_deref();
    let chip = |label: Option<&str>, client: Option<&str>, on: bool| {
        let bg = if on && p.filled() {
            p.bg(p.tint_bg)
        } else {
            Style::default()
        };
        let text = if on {
            p.text().add_modifier(Modifier::BOLD)
        } else {
            p.text()
        };
        let mut spans = vec![Span::styled(" ", bg)];
        if let Some(client) = client {
            spans.push(logo(logos, client, p, false));
            if label.is_some() {
                spans.push(Span::styled(" ", bg));
            }
        }
        if let Some(label) = label {
            spans.push(Span::styled(label.to_owned(), text.patch(bg)));
        }
        if on && client.is_some() {
            spans.push(Span::styled("  ✕", p.muted().patch(bg)));
        }
        spans.push(Span::styled(" ", bg));
        spans
    };
    let labels = choices.iter().map(|c| client_label(c)).collect::<Vec<_>>();
    let labelled_width = 13
        + choices
            .iter()
            .zip(&labels)
            .map(|(_, label)| label.chars().count() + 2 + 1 + 2 + 1)
            .sum::<usize>();
    let labelled = labelled_width <= usize::from(room);
    let mut x = area.x;
    let end = area.x + room;
    let all = chip(Some("All clients"), None, selected.is_none());
    let drawn = put(frame.buffer_mut(), x, area.y, all, end.saturating_sub(x));
    hit(app, drawn, Hit::Client(None));
    x += drawn.width + 1;
    for (client, label) in choices.iter().zip(&labels) {
        let on = selected.is_some_and(|s| s.eq_ignore_ascii_case(client));
        let spans = chip((labelled || on).then_some(label.as_str()), Some(client), on);
        let width = width_of(&spans) as u16;
        if x + width > end {
            break;
        }
        let drawn = put(frame.buffer_mut(), x, area.y, spans, width);
        hit(app, drawn, Hit::Client(Some(client.clone())));
        x += drawn.width + 1;
    }
}

// ------------------------------------------------------------------ body

fn draw_inventory(frame: &mut Frame<'_>, area: Rect, app: &App, p: Palette) {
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
struct ListLine {
    line: Line<'static>,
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

fn list_lines(app: &App, p: Palette, width: usize, roomy: bool) -> Vec<ListLine> {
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
fn state_mark(row: &Row, effective: Option<&Effective>, p: Palette) -> (&'static str, Style) {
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
struct Badges {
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
fn badges(row: &Row, effective: Option<&Effective>, owner: Owner) -> Badges {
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
fn chip_spans(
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
fn drifted(row: &Row) -> bool {
    row.kind == "skill" && row.copy_count > 1 && !matches!(row.drift.as_str(), "" | "none")
}

/// Dim second line of the selected row, like the plugin's subtitle.
fn subtitle(row: &Row, paths: &PathContext) -> String {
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

fn draw_detail(frame: &mut Frame<'_>, area: Rect, app: &App, p: Palette, full: bool) {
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
    let mut lines = if let Some(row) = app.selected_row() {
        let effective = app
            .filters
            .client
            .as_deref()
            .map(|client| (client, app.effective_of(row)));
        let related = Related {
            plugin: app.plugin_of(row),
            children: app.plugin_children(row),
            logos: app.logos.as_ref(),
            readers: app.reader_states(row),
            update: app.has_update(row),
        };
        detail_lines(row, &app.paths, effective, &related, p, width)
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
    if full {
        let mut back = keycap("Enter", p);
        back.push(Span::styled(" back to the list", p.muted()));
        lines.insert(0, Line::from(back));
        lines.insert(1, Line::from(""));
    }
    let scroll = if full { app.detail_scroll } else { 0 };
    frame.render_widget(Paragraph::new(lines).scroll((scroll, 0)), inner);
}

/// `label  value`, the value wrapped under itself.
fn field_lines(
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

fn section(text: &str, p: Palette) -> [Line<'static>; 2] {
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

fn push_wrapped(lines: &mut Vec<Line<'static>>, text: &str, style: Style, width: usize) {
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
        lines.extend(contents_lines(row, related, p, width));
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
fn updated_value(updated: &str, installed: &str) -> Option<String> {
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

/// A plugin's contents: the counts, then each bundled record with its state.
fn contents_lines(
    row: &Row,
    related: &Related<'_>,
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
    for child in &related.children {
        let (mark, style) = state_mark(child, None, p);
        lines.push(Line::from(vec![
            Span::raw(" ".repeat(LABEL_WIDTH)),
            Span::styled(format!("{mark} "), style),
            Span::styled(format!("{:<12}", kind_label(&child.kind)), p.muted()),
            Span::styled(
                truncate(&child.name, width.saturating_sub(LABEL_WIDTH + 14)),
                p.text(),
            ),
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

// ------------------------------------------------------------------ overview

fn draw_overview(frame: &mut Frame<'_>, area: Rect, app: &App, p: Palette) {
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

// ------------------------------------------------------------------ footer & overlays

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

fn footer_height(app: &App, p: Palette, width: u16) -> u16 {
    let (status, keys) = footer_parts(app, p, usize::from(width));
    if width_of(&status) + 4 + keys.width() <= usize::from(width) {
        1
    } else {
        2
    }
}

fn draw_footer(frame: &mut Frame<'_>, area: Rect, app: &App, p: Palette) {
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

fn footer_line(app: &App, p: Palette, width: usize) -> Line<'static> {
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

const HELP: &[(&str, &[(&str, &str)])] = &[
    (
        "Browse",
        &[
            ("↑ ↓  j k", "Move; PgUp PgDn by ten, Home End to the ends"),
            (
                "← →  Tab",
                "Switch kind; on Plugins, → ← open or close a plugin",
            ),
            ("1 – 5", "Jump to a kind"),
            (
                "o  I",
                "Next / previous owner group (Yours, From plugins, Built-in…)",
            ),
            ("Enter", "Open the inspector (narrow terminals)"),
            ("p", "Jump from a skill or MCP server to its plugin"),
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

fn draw_help(frame: &mut Frame<'_>, area: Rect, app: &App, p: Palette) {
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

fn choice_line(label: String, focused: bool, p: Palette) -> Line<'static> {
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
fn draw_menu(frame: &mut Frame<'_>, area: Rect, app: &App, menu: &ActionsMenu, p: Palette) {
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

fn draw_picker(frame: &mut Frame<'_>, area: Rect, app: &App, picker: &Picker, p: Palette) {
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

fn draw_form(frame: &mut Frame<'_>, area: Rect, app: &App, form: &Form, p: Palette) {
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

fn draw_views_menu(frame: &mut Frame<'_>, area: Rect, app: &App, p: Palette) {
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

// ------------------------------------------------------------------ glyphs

fn kind_glyph(kind: &str) -> &'static str {
    match kind {
        "marketplace" => "▦",
        "source" => "⌂",
        "client" => "●",
        "workspace" => "▰",
        _ => "·",
    }
}

/// Stable two-letter client monograms: terminals cannot rely on inline image
/// protocols, and letters survive SSH, tmux, and `NO_COLOR`.
fn client_mark(client: &str) -> String {
    let value = client.to_ascii_lowercase();
    let known = if value == "shared" || value == "shared / neutral" {
        "SH"
    } else if value == "claude-desktop" {
        // Before the `claude` substring so Claude Desktop is not Claude Code.
        "CD"
    } else if value.contains("codex") {
        "CX"
    } else if value.contains("claude") {
        "CL"
    } else if value.contains("cursor") {
        "CU"
    } else if value == "grok-bot" {
        // Both Grok labels start "Grok B…"; keep their marks apart.
        "GB"
    } else if value == "grok-build" {
        "GR"
    } else if value.contains("copilot") {
        "CP"
    } else if value.contains("opencode") {
        "OC"
    } else if value.contains("vscode") || value.contains("visual studio code") {
        "VS"
    } else {
        ""
    };
    if !known.is_empty() {
        return known.to_owned();
    }
    // Initials of the human label: "Gemini CLI" → GC, "Windsurf" → WI.
    let label = client_label(client);
    let words = label
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect::<Vec<_>>();
    let mark = match words.as_slice() {
        [] => "??".to_owned(),
        [one] => one.chars().take(2).collect(),
        [first, second, ..] => first
            .chars()
            .take(1)
            .chain(second.chars().take(1))
            .collect(),
    };
    mark.to_ascii_uppercase()
}

#[cfg(test)]
mod tests;
