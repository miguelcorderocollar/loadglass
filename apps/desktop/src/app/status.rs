//! Scan status without a footer: the clock button in the header (when the
//! last scan ran, with details on hover; a click rescans) and the toasts in
//! the bottom-right corner (scan progress with Cancel, a failed scan with
//! Rescan, and short messages such as "Copied" or the zoom level).

use super::*;

/// The toasts' width, in px at 100 %.
const TOAST_WIDTH: f32 = 320.;

impl InventoryApp {
    /// What the clock button's tooltip says: when the scan ran and what it
    /// found, then how to rescan.
    fn scan_summary(&self) -> String {
        let Some(inv) = &self.inventory else {
            return self
                .last_error
                .clone()
                .unwrap_or_else(|| t("footer.noScan"));
        };
        let mut lines = vec![tf("footer.scannedAt", &[&self.scanned_at])];
        let tokens = inv.always_on_tokens(&self.rows);
        if tokens > 0 {
            lines.push(tn("footer.alwaysLoaded", tokens as usize, &[]));
        }
        if let (Some((client, map)), true) = (
            &self.effective,
            matches!(self.filter.kind, Kind::Skill | Kind::Mcp),
        ) {
            let loads = self
                .rows
                .iter()
                .filter(|row| {
                    let rec = &inv.records[row.index];
                    let ids = std::iter::once(rec.id.as_str())
                        .chain(rec.locations.iter().map(|l| l.id.as_str()));
                    effective::for_ids(map, ids).is_some_and(|e| e.status == "effective")
                })
                .count();
            lines.push(tn("filter.loads", loads, &[&client_label(client)]));
        }
        if inv.status == "partial" {
            let issues = inv.records.iter().filter(|r| r.kind == Kind::Issue).count();
            lines.push(format!(
                "⚠ {} ({})",
                t("footer.partial"),
                Kind::Issue.count(issues)
            ));
        }
        lines.push(format!("{} · r", t("header.rescan")));
        lines.join("\n")
    }

    /// The header's scan control: "◷ 21:45" (amber when some sources had
    /// issues) that rescans on click. While a scan runs the clock turns
    /// into a spinner; Cancel is in the scan toast (and on Esc), not here.
    pub(super) fn scan_button(&self, cx: &mut Context<Self>) -> AnyElement {
        let th = self.theme;
        let scanning = self.job.is_some();
        let partial = self
            .inventory
            .as_ref()
            .is_some_and(|inv| inv.status == "partial");
        let failed = self.last_error.is_some();
        let label = if self.scanned_at.is_empty() && !scanning {
            t("header.rescan")
        } else {
            self.scanned_at.clone()
        };
        let button = self.button(
            "rescan",
            String::new(),
            cx.listener(|this, _: &ClickEvent, _, cx| {
                // `rescan` does nothing while a scan runs.
                this.rescan(cx);
                cx.notify();
            }),
        );
        let icon_color = if failed {
            th.urgent
        } else if partial {
            th.warning
        } else {
            th.fg(0.6)
        };
        button
            .h(r(34.))
            .gap(r(7.))
            .child(if scanning {
                widgets::spinner_icon("scan-button-spinner", 14., th.accent)
            } else {
                gpui::svg()
                    .path(logos::CLOCK)
                    .size(r(14.))
                    .flex_none()
                    .text_color(icon_color)
                    .into_any_element()
            })
            .when(!label.is_empty(), |d| {
                d.child(
                    div()
                        .when(!self.scanned_at.is_empty(), |d| {
                            d.font_family(th.mono).text_size(r(12.))
                        })
                        .child(label),
                )
            })
            .when(!scanning, |d| {
                d.tooltip(widgets::tip(self.scan_summary(), th))
            })
            .into_any_element()
    }

    fn toast_card(&self) -> gpui::Div {
        let th = self.theme;
        div()
            .w(r(TOAST_WIDTH))
            .flex()
            .flex_col()
            .gap(r(8.))
            .px(r(14.))
            .py(r(11.))
            .rounded(th.round(4.))
            .bg(th.panel)
            .border_1()
            .border_color(th.fg(0.16))
            .shadow_lg()
            .text_size(r(12.5))
    }

    /// A text button inside a toast.
    fn toast_action(
        &self,
        id: &'static str,
        label: String,
        on_click: impl Fn(&mut Self, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let th = self.theme;
        div()
            .id(id)
            .flex_none()
            .px(r(6.))
            .py(r(2.))
            .rounded(th.round(2.))
            .text_color(th.accent)
            .cursor_pointer()
            .hover(|s| s.bg(th.fg(0.07)))
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                on_click(this, cx);
                cx.notify();
            }))
            .child(label)
            .into_any_element()
    }

    /// Scan progress: spinner, the current step, a bar and Cancel.
    fn scan_toast(&self, cx: &mut Context<Self>) -> AnyElement {
        let th = self.theme;
        self.toast_card()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(r(8.))
                    .child(widgets::spinner_icon("scan-toast-spinner", 14., th.accent))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .font_weight(th.strong)
                            .child(t("footer.scanning")),
                    )
                    .child(self.toast_action(
                        "toast-cancel",
                        t("header.cancel"),
                        |this, _| this.cancel_scan(),
                        cx,
                    )),
            )
            .child(
                div()
                    .pl(r(22.))
                    .text_color(th.fg(0.6))
                    .overflow_hidden()
                    .line_clamp(1)
                    .text_ellipsis()
                    .child(self.progress_text()),
            )
            .child(
                div()
                    .pl(r(22.))
                    .child(self.progress_bar(TOAST_WIDTH - 28. - 22.)),
            )
            .into_any_element()
    }

    /// A failed rescan over records still shown: the error, Rescan and ✕.
    fn error_toast(&self, error: &str, cx: &mut Context<Self>) -> AnyElement {
        let th = self.theme;
        self.toast_card()
            .border_color(Hsla {
                a: 0.45,
                ..th.urgent
            })
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(r(8.))
                    .child(
                        div()
                            .w(r(14.))
                            .flex()
                            .justify_center()
                            .text_color(th.urgent)
                            .font_weight(th.strong)
                            .child("!"),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .font_weight(th.strong)
                            .child(t("empty.failed")),
                    )
                    .child(self.toast_action(
                        "toast-rescan",
                        t("header.rescan"),
                        |this, cx| this.rescan(cx),
                        cx,
                    ))
                    .child(self.toast_action(
                        "toast-dismiss",
                        "✕".into(),
                        |this, _| this.last_error = None,
                        cx,
                    )),
            )
            .child(
                div()
                    .pl(r(22.))
                    .text_color(th.fg(0.7))
                    .overflow_hidden()
                    .line_clamp(3)
                    .text_ellipsis()
                    .child(error.to_string()),
            )
            .into_any_element()
    }

    /// Settings → Keyboard → "Show keyboard hints": one quiet line of the
    /// main keys under the panes, ending in `?` for the rest. Nothing while
    /// hints are off (the default).
    pub(super) fn key_hints(&self) -> Option<AnyElement> {
        if !self.hints() {
            return None;
        }
        let th = self.theme;
        let hints: [(&str, String); 7] = [
            ("↑↓", t("hint.move")),
            ("←→", t("hint.kind")),
            ("o", t("hint.owner")),
            ("/", t("hint.search")),
            ("a", t("hint.add")),
            ("r", t("hint.rescan")),
            ("?", t("hint.shortcuts")),
        ];
        Some(
            div()
                .flex()
                .flex_none()
                .flex_wrap()
                .items_center()
                .gap_x(r(14.))
                .gap_y(r(4.))
                .text_size(r(12.))
                .text_color(th.fg(0.45))
                .children(hints.into_iter().map(|(key, label)| {
                    div()
                        .flex()
                        .items_center()
                        .gap(r(5.))
                        .child(keycap(&th, key))
                        .child(label)
                        .into_any_element()
                }))
                .into_any_element(),
        )
    }

    /// The bottom-right stack, or nothing. They float over the panes, so
    /// no row is kept for them.
    pub(super) fn toasts(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let th = self.theme;
        let mut items: Vec<AnyElement> = Vec::new();
        if let Some(toast) = &self.toast {
            let color = match toast.tone {
                Tone::Normal => th.accent,
                Tone::Good => th.ok,
                Tone::Bad => th.urgent,
            };
            items.push(
                self.toast_card()
                    .w_auto()
                    .max_w(r(TOAST_WIDTH))
                    .py(r(8.))
                    .text_color(color)
                    .child(
                        div()
                            .overflow_hidden()
                            .line_clamp(2)
                            .text_ellipsis()
                            .child(toast.text.clone()),
                    )
                    .into_any_element(),
            );
        }
        if self.job.is_some() {
            items.push(self.scan_toast(cx));
        } else if let (Some(error), Some(_)) = (&self.last_error, &self.inventory) {
            items.push(self.error_toast(error, cx));
        }
        if items.is_empty() {
            return None;
        }
        Some(
            div()
                .absolute()
                // Inside the panes' bottom-right corner, clear of their edges.
                .bottom(r(34.))
                .right(r(40.))
                .flex()
                .flex_col()
                .items_end()
                .gap(r(8.))
                .children(items)
                .into_any_element(),
        )
    }
}
