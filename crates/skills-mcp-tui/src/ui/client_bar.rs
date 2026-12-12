//! The bar of client chips and facet filters under the tabs.

use super::*;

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

pub(super) fn client_bar_visible(app: &App) -> bool {
    (app.page.has_owners() && !client_choices(app).is_empty()) || app.filters.active_count() > 0
}

/// "All clients" and one chip per installed client (logo, and the name when
/// the row has room), like the plugin's filter bar; other facets on the
/// right with "x clears".
pub(super) fn draw_client_bar(frame: &mut Frame<'_>, area: Rect, app: &App, p: Palette) {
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
