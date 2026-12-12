//! The window header: client logo, buttons, the kind and owner tabs, and the
//! client chips.

use super::*;

impl InventoryApp {
    pub(super) fn logo(&self, client: &str, size: f32) -> AnyElement {
        match logos::source(client, !self.theme.dark) {
            Some(source) => img(source).size(r(size)).flex_none().into_any_element(),
            None => div()
                .size(r(size))
                .flex_none()
                .rounded(self.theme.round(3.))
                .bg(self.theme.fg(0.2))
                .into_any_element(),
        }
    }

    /// A bordered text button (the plugin's `Button { bordered: true }`).
    pub(super) fn button(
        &self,
        id: impl Into<SharedString>,
        label: String,
        on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> gpui::Stateful<gpui::Div> {
        let th = self.theme;
        div()
            .id(id.into())
            .flex()
            .flex_none()
            .items_center()
            .gap(r(6.))
            .h(r(28.))
            .px(r(11.))
            .border_1()
            .border_color(th.fg(0.3))
            .rounded(th.round(2.))
            .text_size(r(12.5))
            .cursor_pointer()
            .hover(|s| s.bg(th.fg(0.07)).border_color(th.fg(0.6)))
            .on_click(on_click)
            .child(label)
    }

    pub(super) fn header(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement {
        let th = self.theme;
        let scanning = self.job.is_some();
        let focused = self.search_focused(window, cx);
        div()
            .flex()
            .items_center()
            .gap(r(12.))
            .child(
                div()
                    .flex()
                    .gap(r(8.))
                    .items_center()
                    .flex_none()
                    .child(if th.cards {
                        img(logos::brand())
                            .size(r(22.))
                            .flex_none()
                            .into_any_element()
                    } else {
                        div().text_color(th.accent).child("◒").into_any_element()
                    })
                    .child(
                        div()
                            .text_size(r(17.))
                            .font_weight(th.strong)
                            .child("Loadglass"),
                    ),
            )
            .child(
                div()
                    .id("search")
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .gap(r(8.))
                    .h(r(38.))
                    .px(r(12.))
                    .border_1()
                    .border_color(if focused { th.accent } else { th.fg(0.15) })
                    .bg(if th.cards { th.panel } else { th.fg(0.03) })
                    .when(th.cards, |d| d.rounded(th.round(3.)))
                    .text_size(r(13.))
                    .cursor_text()
                    .child(div().text_color(th.fg(0.45)).child("⌕"))
                    .child(self.search.clone())
                    .when(!self.filter.query.is_empty(), |d| {
                        d.child(
                            div()
                                .id("search-clear")
                                .flex_none()
                                .px(r(4.))
                                .text_color(th.fg(0.5))
                                .cursor_pointer()
                                .hover(|s| s.text_color(th.foreground))
                                .on_click(
                                    cx.listener(|this, _: &ClickEvent, _, cx| {
                                        this.set_query("", cx)
                                    }),
                                )
                                .child("✕"),
                        )
                    }),
            )
            .child(
                self.button(
                    "add",
                    format!("+ {}", t("header.add")),
                    cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.open_form(FormKind::InstallSkill, cx);
                        cx.notify();
                    }),
                )
                .h(r(34.)),
            )
            .child({
                let label = if scanning {
                    t("header.cancel")
                } else {
                    t("header.rescan")
                };
                self.button(
                    "rescan",
                    String::new(),
                    cx.listener(|this, _: &ClickEvent, _, cx| {
                        if this.job.is_some() {
                            this.cancel_scan();
                        } else {
                            this.rescan(cx);
                        }
                        cx.notify();
                    }),
                )
                .h(r(34.))
                .when(scanning, |d| {
                    d.child(div().text_color(th.accent).child(self.spinner()))
                })
                .child(label)
            })
            .child(
                div()
                    .id("settings")
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_center()
                    .size(r(34.))
                    .border_1()
                    .border_color(th.fg(0.3))
                    .rounded(th.round(2.))
                    .text_size(r(15.))
                    .cursor_pointer()
                    .hover(|s| s.bg(th.fg(0.07)).border_color(th.fg(0.6)))
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.open_settings();
                        cx.notify();
                    }))
                    .child("⚙"),
            )
    }

    fn tab(
        &self,
        id: SharedString,
        label: String,
        count: usize,
        selected: bool,
        enabled: bool,
        on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> AnyElement {
        let th = self.theme;
        let dim = if enabled { 1.0 } else { 0.35 };
        let zero = count == 0 && !selected;
        div()
            .id(id)
            .flex()
            .flex_col()
            .px(r(10.))
            .pt(r(6.))
            .rounded(th.round(2.))
            .cursor_pointer()
            .when(selected, |d| d.bg(th.surface))
            .hover(|s| s.bg(th.fg(0.05)))
            .on_click(on_click)
            .child(
                div()
                    .flex()
                    .items_baseline()
                    .gap(r(6.))
                    .text_size(r(14.))
                    .text_color(th.fg(if selected {
                        1.0
                    } else if zero {
                        0.4
                    } else {
                        0.85
                    } * dim))
                    .when(selected, |d| d.font_weight(th.strong))
                    .child(label)
                    .child(
                        div()
                            .text_size(r(11.))
                            .text_color(if selected {
                                th.accent
                            } else {
                                th.fg(0.45 * dim)
                            })
                            .when(self.inventory.is_some(), |d| d.child(count.to_string()))
                            .when(self.inventory.is_none(), |d| {
                                d.child(
                                    widgets::skeleton_bar(&th, r(14.).into(), 9.).rounded_full(),
                                )
                            }),
                    ),
            )
            .child(
                div()
                    .mt(r(4.))
                    .h(r(2.))
                    .rounded(th.round(1.))
                    .when(selected, |d| d.bg(th.accent)),
            )
            .into_any_element()
    }

    pub(super) fn tabs(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let (kinds, owners) = self
            .inventory
            .as_ref()
            .map(|inv| inv.counts(&self.filter))
            .unwrap_or_default();
        let owner_enabled = self.filter.kind.has_owner();
        let mut left = div().flex().gap(r(4.));
        for kind in Kind::ALL {
            left = left.child(self.tab(
                format!("kind-{kind:?}").into(),
                kind.tab_label(),
                kinds.get(&kind).copied().unwrap_or(0),
                self.filter.kind == kind,
                true,
                cx.listener(move |this, _: &ClickEvent, _, cx| this.set_kind(kind, cx)),
            ));
        }
        let mut right = div().flex().flex_wrap().gap(r(4.));
        for owner in self.owner_tabs() {
            let count = if owner_enabled {
                owners.get(&owner).copied().unwrap_or(0)
            } else if owner == Owner::All {
                owners.get(&Owner::All).copied().unwrap_or(0)
            } else {
                0
            };
            right = right.child(self.tab(
                format!("owner-{owner:?}").into(),
                owner.tab_label(),
                count,
                if owner_enabled {
                    self.filter.owner == owner
                } else {
                    owner == Owner::All
                },
                owner_enabled,
                cx.listener(move |this, _: &ClickEvent, _, cx| {
                    if this.filter.kind.has_owner() {
                        this.set_owner(owner, cx)
                    }
                }),
            ));
        }
        // The kinds keep their width; the owner groups wrap to a second
        // line, right-aligned, when the window is narrow.
        div()
            .flex()
            .justify_between()
            .items_end()
            .gap(r(8.))
            .child(left.flex_none())
            .child(right.flex_1().min_w_0().justify_end())
    }

    /// The agent filter: "All agents" as text, then one icon per agent
    /// (20 px in a 32 px target, 8 px apart) with its name as a tooltip.
    /// The row keeps one height and scrolls sideways instead of wrapping.
    pub(super) fn client_chips(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let th = self.theme;
        let clients = self
            .inventory
            .as_ref()
            .map(|i| i.clients.clone())
            .unwrap_or_default();
        let all_selected = self.filter.client.is_none();
        let underline = |selected: bool| {
            div()
                .absolute()
                .bottom_0()
                .left(r(6.))
                .right(r(6.))
                .h(r(2.))
                .rounded(th.round(1.))
                .when(selected, |d| d.bg(th.accent))
        };
        let mut row = div()
            .id("client-row")
            .h(r(36.))
            .flex()
            .flex_none()
            .items_center()
            .gap(r(8.))
            .overflow_x_scroll()
            .text_size(r(12.5))
            .child(
                div()
                    .id("client-all")
                    .relative()
                    .h(r(32.))
                    .px(r(10.))
                    .flex()
                    .flex_none()
                    .items_center()
                    .rounded(th.round(3.))
                    .cursor_pointer()
                    .when(all_selected, |d| d.bg(th.surface))
                    .hover(|s| s.bg(th.fg(0.05)))
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.set_client(None, cx)))
                    .child(
                        div()
                            .text_color(th.fg(if all_selected { 1.0 } else { 0.75 }))
                            .when(all_selected, |d| d.font_weight(th.strong))
                            .child(t("filter.allClients")),
                    )
                    .child(underline(all_selected)),
            );
        if self.inventory.is_none() && self.job.is_some() {
            // First scan: placeholders where the agents will be.
            let dots = div().flex().gap(r(20.)).pl(r(6.)).children((0..5).map(|_| {
                widgets::skeleton_bar(&th, r(20.).into(), 20.)
                    .rounded_full()
                    .into_any_element()
            }));
            return row.child(widgets::shimmer("client-skeleton", dots));
        }
        for client in clients {
            let selected = self.filter.client.as_deref() == Some(client.as_str());
            let value = client.clone();
            row = row.child(
                self.agent_icon(format!("client-{client}"), &client, 20., false, None)
                    .relative()
                    .size(r(32.))
                    .rounded_full()
                    .cursor_pointer()
                    .when(selected, |d| {
                        d.bg(Hsla {
                            a: 0.16,
                            ..th.accent
                        })
                    })
                    .hover(|s| s.bg(th.fg(0.07)))
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        let next = if this.filter.client.as_deref() == Some(value.as_str()) {
                            None
                        } else {
                            Some(value.clone())
                        };
                        this.set_client(next, cx)
                    }))
                    .child(underline(selected)),
            );
        }
        // The selected agent's name, since its icon alone is not enough.
        if let Some(client) = &self.filter.client {
            row = row.child(
                div()
                    .flex_none()
                    .pl(r(4.))
                    .font_weight(th.strong)
                    .child(widgets::agent_name(client)),
            );
        }
        row
    }
}
