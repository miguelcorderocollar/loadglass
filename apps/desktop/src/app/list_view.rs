//! The list view: rows, the empty state, and the scan progress shown in it.

use super::*;

/// A row's first line: the name, its badges and agent icons, and the
/// state dot beside it, all centred on this height.
const NAME_LINE: f32 = 22.;

impl InventoryApp {
    fn row_subtitle(inv: &Inventory, r: &Record) -> String {
        if let Some(job) = &r.automation {
            return format!("{} · {}", job.runs_on(), job.schedule());
        }
        let base = match r.kind {
            Kind::Mcp => format!(
                "{} · {}",
                r.transport,
                if r.endpoint.is_empty() {
                    inv.short_path(&r.path)
                } else {
                    inv.short_path(&r.endpoint)
                }
            ),
            _ => {
                let text = r.summary.split_whitespace().collect::<Vec<_>>().join(" ");
                if r.kind == Kind::Skill && r.drift != "none" && r.copy_count > 1 {
                    format!("{} — {text}", copy_root(&inv.short_path(&r.path)))
                } else if text.is_empty() {
                    inv.short_path(&r.path)
                } else {
                    text
                }
            }
        };
        if r.disambiguator.is_empty() {
            base
        } else {
            format!("{} · {base}", r.disambiguator)
        }
    }

    pub(super) fn list(&self, cx: &mut Context<Self>) -> AnyElement {
        if self.inventory.is_none() && self.job.is_some() {
            return self.list_skeleton();
        }
        if self.inventory.is_none() || self.rows.is_empty() {
            return self.empty_state(cx).into_any_element();
        }
        list(
            self.list_state.clone(),
            cx.processor(|this, position: usize, _, cx| this.render_row(position, cx)),
        )
        .size_full()
        .into_any_element()
    }

    /// One list row, with its section header when the section changes.
    fn render_row(&mut self, position: usize, cx: &mut Context<Self>) -> AnyElement {
        let th = self.theme;
        let (Some(inv), Some(row)) = (&self.inventory, self.rows.get(position)) else {
            return div().into_any_element();
        };
        let last_section = if position == 0 {
            ""
        } else {
            self.rows[position - 1].section.as_str()
        };
        let rec = &inv.records[row.index];
        let selected = position == self.selected;
        // A plugin is one line: name, count badges, agent icons. What it
        // says and where it comes from are in the inspector.
        let plugin = (rec.kind == Kind::Plugin).then(|| crate::model::plugin_row(rec));
        let header = (!row.section.is_empty() && row.section != last_section).then(|| {
            div()
                .pt(r(if position == 0 { 6. } else { 18. }))
                .pb(r(6.))
                .px(r(12.))
                .text_size(r(11.5))
                .font_weight(th.strong)
                .text_color(th.fg(0.5))
                .child(row.section.to_uppercase())
                .into_any_element()
        });
        // Per-client view: dim what the filtered client does not load.
        let effective = self.effective_of(rec);
        let loaded = match effective {
            None => true,
            Some(Some(e)) => e.status == "effective",
            Some(None) => false,
        };
        let failed = rec.automation.as_ref().is_some_and(|job| job.failed());
        let dot_color = match rec.kind {
            _ if failed => th.urgent,
            Kind::Issue if rec.status == "error" => th.urgent,
            Kind::Issue => th.warning,
            _ if rec.is_active() && loaded => th.accent,
            _ => th.fg(0.55),
        };
        let badge = match (rec.kind, effective) {
            (Kind::Issue, _) => {
                let label = i18n::t(&format!("badge.{}", rec.status));
                if label.starts_with("badge.") {
                    rec.status.clone()
                } else {
                    label
                }
            }
            _ if failed => t("desktop.automation.failed"),
            (_, Some(Some(e))) if e.status == "shadowed" => t("badge.shadowed"),
            (_, Some(Some(e))) if e.status == "disabled" => t("badge.disabled"),
            (_, Some(Some(e))) if e.status == "inactive" => t("badge.notLoaded"),
            (_, Some(None)) => t("badge.notLoaded"),
            _ if rec.state == "disabled" => t("desktop.status.off"),
            _ if rec.state == "inactive" && self.filter.owner != Owner::Inactive => {
                t("badge.inactive")
            }
            _ => String::new(),
        };
        let badge_tone = match rec.kind {
            _ if failed => widgets::Tone::Bad,
            Kind::Issue if rec.status == "error" => widgets::Tone::Bad,
            Kind::Issue => widgets::Tone::Warn,
            _ => widgets::Tone::Muted,
        };
        let update = self.has_update(rec);
        // Identical copies are not news; only copies that differ get a badge.
        let copies = (rec.copy_count > 1 && rec.drift != "none")
            .then(|| tn("desktop.copies.row", rec.copy_count, &[]));
        let mut logos = div().flex().gap(r(6.)).items_center().flex_none();
        // Agents that have it off while others load it: faded, "Off in X".
        let off = self
            .snapshot
            .as_deref()
            .map(|snapshot| manage::off_clients(rec, snapshot))
            .unwrap_or_default();
        for client in inv.identities(rec).iter().take(6) {
            let is_off = off.iter().any(|c| c == client);
            logos = logos.child(self.agent_icon(
                SharedString::from(format!("row-{position}-{client}")),
                client,
                16.,
                is_off,
                is_off.then(|| t("desktop.agent.off")),
            ));
        }
        // The section header travels inside the row's container, so the
        // virtualized list measures them together.
        div()
            .w_full()
            .pb(r(2.))
            .flex()
            .flex_col()
            .children(header)
            .child(
                div()
                    .id(SharedString::from(format!("row-{position}")))
                    .flex()
                    .gap(r(10.))
                    .w_full()
                    .px(th.space(12.))
                    .py(th.space(7.))
                    .border_l_2()
                    .border_color(if selected && !th.cards {
                        th.accent
                    } else {
                        gpui::transparent_black()
                    })
                    .when(th.cards, |d| d.rounded(th.round(3.)))
                    .when(selected, |d| d.bg(th.selection))
                    .when(!loaded, |d| d.opacity(0.5))
                    .hover(|s| s.bg(th.fg(0.04)))
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, event: &ClickEvent, _, cx| {
                        this.keys_in = side_panel::KeysIn::List;
                        if this.columns.single() {
                            // One column: a click opens the record.
                            this.select(position, cx);
                            this.detail_open = true;
                        } else {
                            this.select(position, cx);
                            if event.click_count() >= 2 {
                                this.open_path(false, cx);
                            }
                        }
                    }))
                    .on_mouse_down(
                        gpui::MouseButton::Right,
                        cx.listener(move |this, event: &gpui::MouseDownEvent, window, cx| {
                            this.open_menu_at(position, event.position, window, cx);
                            cx.stop_propagation();
                        }),
                    )
                    .child(
                        // The state dot, centred on the name's line.
                        div()
                            .h(r(NAME_LINE))
                            .w(r(10.))
                            .flex()
                            .flex_none()
                            .items_center()
                            .justify_center()
                            .child(
                                div()
                                    .size(r(7.))
                                    .rounded_full()
                                    .border_1()
                                    .border_color(dot_color)
                                    .when(rec.is_active() && loaded, |d| d.bg(dot_color)),
                            ),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .overflow_hidden()
                            .flex()
                            .flex_col()
                            .gap(r(2.))
                            .child(
                                div()
                                    .w_full()
                                    .h(r(NAME_LINE))
                                    .flex()
                                    .gap(r(10.))
                                    .items_center()
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .overflow_hidden()
                                            .line_clamp(1)
                                            .text_ellipsis()
                                            .text_size(r(13.5))
                                            .child(rec.name.clone()),
                                    )
                                    .when_some(plugin.as_ref(), |d, p| {
                                        d.children(self.count_badge(
                                            position,
                                            crate::logos::SKILL,
                                            Kind::Skill,
                                            p.skills,
                                        ))
                                        .children(
                                            self.count_badge(
                                                position,
                                                crate::logos::MCP,
                                                Kind::Mcp,
                                                p.mcps,
                                            ),
                                        )
                                    })
                                    .when(rec.has_secret_risk, |d| {
                                        d.child(widgets::badge(
                                            &th,
                                            widgets::Tone::Warn,
                                            t("badge.secret"),
                                        ))
                                    })
                                    .when(!badge.is_empty(), |d| {
                                        d.child(widgets::badge(&th, badge_tone, badge))
                                    })
                                    .when(update, |d| {
                                        d.child(widgets::badge(
                                            &th,
                                            widgets::Tone::Update,
                                            t("manage.update"),
                                        ))
                                    })
                                    .when_some(copies, |d, copies| {
                                        d.child(widgets::badge(&th, widgets::Tone::Warn, copies))
                                    })
                                    .child(logos),
                            )
                            .when(plugin.is_none(), |d| {
                                d.child(
                                    div()
                                        .w_full()
                                        .overflow_hidden()
                                        .line_clamp(1)
                                        .text_ellipsis()
                                        .text_size(r(12.))
                                        .text_color(th.fg(0.55))
                                        .child(Self::row_subtitle(inv, rec)),
                                )
                            }),
                    ),
            )
            .into_any_element()
    }

    /// A count beside a plugin's name: the kind's icon and a number, with
    /// "3 skills" as the tooltip. Nothing for zero.
    fn count_badge(
        &self,
        position: usize,
        icon: &'static str,
        kind: Kind,
        n: usize,
    ) -> Option<AnyElement> {
        let th = self.theme;
        (n > 0).then(|| {
            div()
                .id(SharedString::from(format!(
                    "count-{position}-{}",
                    kind as u8
                )))
                .flex()
                .flex_none()
                .items_center()
                .gap(r(4.))
                .h(r(20.))
                .px(r(6.))
                .rounded_full()
                .bg(th.fg(0.07))
                .text_size(r(11.5))
                .text_color(th.fg(0.7))
                .child(
                    gpui::svg()
                        .path(icon)
                        .size(r(11.))
                        .flex_none()
                        .text_color(th.fg(0.55)),
                )
                .child(n.to_string())
                .tooltip(widgets::tip(kind.count(n), th))
                .into_any_element()
        })
    }

    fn empty_state(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let th = self.theme;
        let scanning = self.inventory.is_none() && self.job.is_some();
        let mut actions: Vec<AnyElement> = Vec::new();
        let (glyph, tone, title, hint): (String, Hsla, String, String) = if scanning {
            (
                self.spinner().into(),
                th.accent,
                t("empty.scanning"),
                self.progress_text(),
            )
        } else if let (None, Some(error)) = (&self.inventory, &self.last_error) {
            actions.push(
                self.button(
                    "retry",
                    t("header.rescan"),
                    cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.rescan(cx);
                        cx.notify();
                    }),
                )
                .into_any_element(),
            );
            ("!".into(), th.urgent, t("empty.failed"), error.clone())
        } else if self.filter.kind == Kind::Issue
            && self.filter.query.is_empty()
            && self.filter.client.is_none()
        {
            (
                "✓".into(),
                th.ok,
                t("empty.noIssues"),
                t("empty.noIssuesHint"),
            )
        } else {
            let query = self.filter.query.trim().to_string();
            let client = self.filter.client.as_deref().map(client_label);
            let mut lines = Vec::new();
            if let Some(inv) = &self.inventory {
                if let Some(client_label) = &client {
                    let without = Filter {
                        client: None,
                        ..self.filter.clone()
                    };
                    let hidden = inv.visible(&without).len();
                    if hidden > 0 {
                        lines.push(tn("empty.hiddenByFilters", hidden, &[client_label]));
                    }
                }
                let elsewhere = inv.search_elsewhere(&self.filter);
                if !query.is_empty() && !elsewhere.is_empty() {
                    lines.push(tf("empty.matchesElsewhere", &[&elsewhere]));
                }
            }
            if lines.is_empty() {
                lines.push(if self.filter.kind.has_owner() {
                    t("empty.switchOwner")
                } else {
                    t("empty.switchKind")
                });
            }
            if self.filter.client.is_some() {
                actions.push(
                    self.button(
                        "clear-filters",
                        t("empty.clearFilters"),
                        cx.listener(|this, _: &ClickEvent, _, cx| this.clear_filters(cx)),
                    )
                    .into_any_element(),
                );
            } else if !query.is_empty() {
                actions.push(
                    self.button(
                        "clear-search",
                        t("empty.clearSearch"),
                        cx.listener(|this, _: &ClickEvent, _, cx| this.set_query("", cx)),
                    )
                    .into_any_element(),
                );
            }
            let title = match (&client, query.is_empty()) {
                (None, true) => t("empty.nothing"),
                (Some(c), true) => tf("empty.nothingFiltered", &[c]),
                (None, false) => tf("empty.noMatch", &[&query]),
                (Some(c), false) => tf("empty.noMatchFiltered", &[c, &query]),
            };
            ("∅".into(), th.accent, title, lines.join("\n"))
        };
        div()
            .size_full()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(r(10.))
            .child(div().text_size(r(22.)).text_color(tone).child(glyph))
            .child(div().text_size(r(15.)).child(title))
            .children(hint.lines().map(|line| {
                div()
                    .text_size(r(12.5))
                    .text_color(th.fg(0.55))
                    .child(line.to_string())
                    .into_any_element()
            }))
            .when(scanning, |d| d.child(self.progress_bar(320.)))
            .when(!actions.is_empty(), |d| {
                d.child(div().pt(r(6.)).flex().gap(r(8.)).children(actions))
            })
    }

    fn progress(&self) -> Option<scan::Progress> {
        self.job
            .as_ref()
            .and_then(|j| j.progress.lock().ok().map(|p| p.clone()))
    }

    /// "Finding sources…", then "Reading 12 of 40 sources".
    pub(super) fn progress_text(&self) -> String {
        let Some(p) = self.progress() else {
            return format!("{}…", t("scan.finding"));
        };
        match (p.phase.as_str(), p.total) {
            ("discover", _) if p.completed == 0 => format!("{}…", t("scan.finding")),
            (_, 0) => format!("{}…", t("scan.reading")),
            _ => tf(
                "desktop.scan.sources",
                &[&p.completed.to_string(), &p.total.to_string()],
            ),
        }
    }

    /// Determinate once the scan knows how many sources there are; until
    /// then a segment slides along the track.
    pub(super) fn progress_bar(&self, width: f32) -> AnyElement {
        let fraction = self
            .progress()
            .filter(|p| p.total > 0)
            .map(|p| p.completed as f32 / p.total as f32);
        match fraction {
            Some(fraction) => bar(&self.theme, width, fraction).into_any_element(),
            None => skeleton::indeterminate_bar(&self.theme, width),
        }
    }
}
