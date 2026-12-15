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
    /// An entry of a plugin's contents list in the inspector.
    Content(usize),
    /// The reader pane (the wheel scrolls it).
    Reader,
    /// A file in the reader's file list, by its index in the listing.
    ReaderFile(usize),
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

/// Fill of a selected tab or chip: the accent tint in a theme, reversed
/// otherwise (a partial underline never marks the selection).
fn selected_fill(p: Palette) -> Style {
    if p.filled() {
        p.bg(p.tint_bg)
    } else {
        Style::default().add_modifier(Modifier::REVERSED)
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
    constraints.push(Constraint::Length(if split_tabs { 2 } else { 1 })); // tabs
    // On tall terminals a blank row keeps the tabs apart from the chips.
    let tab_gap = bar && tall;
    if tab_gap {
        constraints.push(Constraint::Length(1));
    }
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
    if tab_gap {
        next.next();
    }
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
    draw_scan_toast(frame, margin(body), app, p);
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

mod client_bar;
mod footer;
mod glyphs;
mod header;
mod inspector;
mod list;
mod overlays;
mod overview;
mod reader;

use client_bar::*;
use footer::*;
use glyphs::*;
use header::*;
use inspector::*;
use list::*;
use overlays::*;
use overview::*;
pub(crate) use reader::reader_has_column;
use reader::*;

#[cfg(test)]
mod tests;
