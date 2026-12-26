//! The inspector shows information; actions live in its `⋯` menu
//! (`app/menu.rs`). Layout, top to bottom: name and `⋯`, a subtitle
//! (kind · scope · version) with a state badge, the description, the agents
//! that read it (icons; faded = off or not installed; `+` adds it to another
//! agent), then a few label/value rows that only appear when they have a
//! value. See docs/design/ui-simplification.md. One exception: when the
//! last update check found an update, a small "↑ Update" sits beside the
//! state badge (issue #106).

use super::widgets::{self, Tone, badge, skeleton_bar};
use super::{InventoryApp, Overlay, PickerAction, r};
use crate::i18n::{t, tf, tn};
use crate::manage::{self, AgentSwitch};
use crate::model::{
    Kind, Record, agent_app_name, client_label, owner_sentence, plugin_extras, staging_root,
    state_label, updated_value,
};
use gpui::{
    AnyElement, ClickEvent, Context, Corner, Hsla, IntoElement, SharedString, anchored, deferred,
    div, prelude::*, relative,
};

/// Env keys shown before "N env keys ▸" collapses the rest.
const ENV_SHOWN: usize = 4;
/// Longer descriptions are clamped to two lines with a "More" link.
const LONG_DESCRIPTION: usize = 170;

impl InventoryApp {
    pub(super) fn field(&self, label: &str, value: impl IntoElement) -> AnyElement {
        div()
            .flex()
            .gap(r(12.))
            .py(r(4.))
            .text_size(r(12.5))
            .child(
                div()
                    .w(r(96.))
                    .flex_none()
                    .text_color(self.theme.fg(0.55))
                    .child(label.to_string()),
            )
            .child(div().flex_1().min_w_0().child(value))
            .into_any_element()
    }

    /// Prose with `backticked` commands: the commands in monospace, the
    /// prose in the interface font. Unbalanced backticks, or a monospace
    /// interface font, keep the text as it is.
    pub(super) fn prose_with_code(&self, text: &str, color: Hsla) -> gpui::StyledText {
        let th = self.theme;
        let parts: Vec<&str> = text.split('`').collect();
        if th.ui == th.mono || parts.len() % 2 == 0 {
            return gpui::StyledText::new(text.to_owned());
        }
        let mut plain = String::with_capacity(text.len());
        let mut runs = Vec::new();
        for (i, part) in parts.iter().enumerate() {
            if part.is_empty() {
                continue;
            }
            plain.push_str(part);
            runs.push(gpui::TextRun {
                len: part.len(),
                font: gpui::font(if i % 2 == 1 { th.mono } else { th.ui }),
                color,
                background_color: None,
                underline: None,
                strikethrough: None,
            });
        }
        gpui::StyledText::new(plain).with_runs(runs)
    }

    /// One line of monospace text, ellipsized, with the full text in a
    /// tooltip; a click copies it.
    pub(super) fn copy_line(&self, id: &str, value: String, cx: &mut Context<Self>) -> AnyElement {
        let th = self.theme;
        let copied = value.clone();
        div()
            .id(SharedString::from(format!("copy-{id}")))
            .font_family(th.mono)
            .text_color(th.fg(0.85))
            .overflow_hidden()
            .line_clamp(1)
            .text_ellipsis()
            .cursor_pointer()
            .hover(|s| s.text_color(th.accent))
            .tooltip(widgets::tip(
                format!("{value}  ·  {}", t("desktop.clickToCopy")),
                th,
            ))
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                this.copy_text(copied.clone(), t("desktop.copied"), cx)
            }))
            .child(value)
            .into_any_element()
    }

    /// A record chip that jumps to it (the plugin's `LinkChip`).
    fn link_chip(&self, target: &Record, prefix: &str, cx: &mut Context<Self>) -> AnyElement {
        let th = self.theme;
        let id = target.id.clone();
        div()
            .id(SharedString::from(format!("jump-{}", target.id)))
            .flex()
            .items_center()
            .gap(r(5.))
            .h(r(24.))
            .px(r(8.))
            .rounded(th.round(2.))
            .border_1()
            .border_color(th.fg(0.18))
            .text_size(r(12.))
            .cursor_pointer()
            .hover(|s| s.border_color(th.fg(0.6)).bg(th.fg(0.05)))
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.jump_to(&id, cx)))
            .child(div().text_color(th.accent).child(prefix.to_string()))
            .child(target.name.clone())
            .into_any_element()
    }

    /// An agent with no command for this (Cursor): the exact steps to do it
    /// there. Never a fake action. Shown from the menu's "How to …" item.
    pub(super) fn steps_card(&self, steps: manage::PluginSteps) -> AnyElement {
        let th = self.theme;
        let mut card = div()
            .text_size(r(12.5))
            .flex()
            .flex_col()
            .gap(r(8.))
            .child(div().text_color(th.fg(0.9)).child(steps.reason));
        for (index, step) in steps.steps.into_iter().enumerate() {
            card = card.child(
                div()
                    .flex()
                    .gap(r(8.))
                    .child(
                        div()
                            .w(r(14.))
                            .flex_none()
                            .text_color(th.accent)
                            .font_weight(th.strong)
                            .child((index + 1).to_string()),
                    )
                    .child(div().flex_1().min_w_0().text_color(th.fg(0.9)).child(step)),
            );
        }
        if !steps.note.is_empty() {
            card = card.child(div().text_color(th.warning).child(steps.note));
        }
        card.into_any_element()
    }

    /// The badge beside the subtitle: ✓ Active, ✕ Disabled, …
    pub(super) fn state_badge(&self, rec: &Record) -> Option<gpui::Div> {
        let th = &self.theme;
        if rec.kind == Kind::Issue {
            let label = t(&format!("badge.{}", rec.status));
            let tone = if rec.status == "error" {
                Tone::Bad
            } else {
                Tone::Warn
            };
            return Some(badge(th, tone, label));
        }
        let label = state_label(&rec.state);
        if label.is_empty() || rec.kind == Kind::Catalog {
            return None;
        }
        let tone = match rec.state.as_str() {
            "active" => Tone::Good,
            "disabled" | "inactive" => Tone::Off,
            _ => Tone::Muted,
        };
        Some(badge(th, tone, label))
    }

    /// Kind · scope (or transport) · version.
    pub(super) fn subtitle(&self, rec: &Record) -> String {
        let mut parts = vec![rec.kind.label()];
        if rec.kind == Kind::Mcp && !rec.transport.is_empty() {
            parts.push(rec.transport.clone());
        }
        if rec.kind == Kind::Plugin && !rec.client.is_empty() {
            parts.push(agent_app_name(&rec.client));
        } else if !rec.scope.is_empty() && rec.kind != Kind::Issue {
            let scope = t(&format!("scope.{}", rec.scope));
            if !scope.starts_with("scope.") {
                parts.push(scope);
            }
        }
        if !rec.version.is_empty() {
            let v = rec.version.trim_start_matches('v');
            parts.push(format!("v{v}"));
        }
        parts.join(" · ")
    }

    /// The agents that read it: icons with tooltips; faded when not
    /// installed; `+` opens the link picker when another agent could read
    /// it too. A click on an icon opens a small popover.
    fn agents_line(&self, rec: &Record, cx: &mut Context<Self>) -> Option<AnyElement> {
        let th = self.theme;
        let inv = self.inventory.as_ref()?;
        let (installed, absent) = inv.readers_of(rec);
        let can_add = self
            .snapshot
            .as_deref()
            .is_some_and(|s| !manage::link_targets(rec, s).is_empty());
        if installed.is_empty() && absent.is_empty() && !can_add {
            return None;
        }
        let popover = match &self.overlay {
            Overlay::Agent(client) => Some(client.clone()),
            _ => None,
        };
        let off = self
            .snapshot
            .as_deref()
            .map(|s| manage::off_clients(rec, s))
            .unwrap_or_default();
        let mut row = div().flex().flex_wrap().items_center().gap(r(8.));
        let entries = installed
            .iter()
            .map(|c| (c, false))
            .chain(absent.iter().map(|c| (c, true)));
        for (client, missing) in entries {
            let is_off = off.iter().any(|c| c == client);
            let note = if missing {
                Some(t("desktop.agent.notInstalled"))
            } else if is_off {
                Some(t("desktop.agent.off"))
            } else {
                None
            };
            let value = client.clone();
            let open = popover.as_deref() == Some(client.as_str());
            let icon = self
                .agent_icon(
                    SharedString::from(format!("reader-{client}")),
                    client,
                    20.,
                    missing || is_off,
                    note,
                )
                .size(r(32.))
                .rounded(th.round(3.))
                .when(open, |d| d.bg(th.fg(0.08)))
                .cursor_pointer()
                .hover(|s| s.bg(th.fg(0.06)))
                .on_click(cx.listener(move |this, event: &ClickEvent, _, cx| {
                    if this.reopens_dismissed(&format!("agent:{value}"), event) {
                        return;
                    }
                    this.overlay = match &this.overlay {
                        Overlay::Agent(c) if *c == value => Overlay::None,
                        _ => Overlay::Agent(value.clone()),
                    };
                    cx.notify();
                }));
            let mut slot = div().relative().child(icon);
            if open {
                slot = slot.child(
                    div().absolute().left_0().top(r(36.)).child(
                        deferred(
                            anchored()
                                .anchor(Corner::TopLeft)
                                .snap_to_window_with_margin(gpui::px(8.))
                                .child(self.agent_popover(rec, client, missing, cx)),
                        )
                        .with_priority(2),
                    ),
                );
            }
            row = row.child(slot);
        }
        if can_add {
            row = row.child(
                div()
                    .id("reader-add")
                    .flex()
                    .items_center()
                    .justify_center()
                    .size(r(32.))
                    .rounded(th.round(3.))
                    .border_1()
                    .border_dashed()
                    .border_color(th.fg(0.25))
                    .text_size(r(16.))
                    .text_color(th.fg(0.6))
                    .cursor_pointer()
                    .hover(|s| s.border_color(th.accent).text_color(th.accent))
                    .tooltip(widgets::tip(t("desktop.menu.addTo"), th))
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.open_picker(PickerAction::Link, cx);
                        cx.notify();
                    }))
                    .child("+"),
            );
        }
        // "Off in Codex": still active for others, off for these.
        let off_line = (!off.is_empty() && rec.state != "disabled").then(|| {
            let labels: Vec<String> = off.iter().map(|c| client_label(c)).collect();
            tf("detail.offIn", &[&labels.join(", ")])
        });
        // Pull the 32 px hit targets back so the 20 px icons line up with
        // the text above.
        Some(
            div()
                .flex()
                .flex_col()
                .gap(r(4.))
                .child(div().ml(-r(6.)).child(row))
                .when_some(off_line, |d, line| {
                    d.child(div().text_size(r(12.5)).text_color(th.fg(0.6)).child(line))
                })
                .into_any_element(),
        )
    }

    /// The popover under an agent icon: its name, whether it reads the item
    /// and why ("through the shared ~/.agents folder").
    fn agent_popover(
        &self,
        rec: &Record,
        client: &str,
        missing: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let th = self.theme;
        let switch = self
            .snapshot
            .as_deref()
            .and_then(|s| manage::agent_switch(rec, s, client));
        let off_here = self
            .snapshot
            .as_deref()
            .is_some_and(|s| manage::off_clients(rec, s).iter().any(|c| c == client));
        let status = if missing {
            badge(&th, Tone::Off, t("desktop.agent.notInstalled"))
        } else if off_here || matches!(switch, Some(AgentSwitch::Off | AgentSwitch::OffViaPlugin)) {
            badge(&th, Tone::Off, t("desktop.status.off"))
        } else {
            badge(&th, Tone::Good, t("desktop.agent.reads"))
        };
        let label = client_label(client);
        let action: Option<AnyElement> = match switch {
            Some(AgentSwitch::OffViaPlugin) => Some(
                div()
                    .text_color(th.fg(0.65))
                    .child(t("detail.switchPluginOff"))
                    .into_any_element(),
            ),
            Some(state) => {
                let key = if state == AgentSwitch::On {
                    "detail.switchOff"
                } else {
                    "detail.switchOn"
                };
                let (id, agent) = (rec.id.clone(), client.to_owned());
                Some(
                    div()
                        .flex()
                        .child(self.button(
                            "agent-switch",
                            tf(key, &[&label]),
                            cx.listener(move |this, _: &ClickEvent, _, cx| {
                                this.overlay = Overlay::None;
                                this.switch_agent(&id, &agent, cx)
                            }),
                        ))
                        .into_any_element(),
                )
            }
            None => None,
        };
        let via = if rec.client == "shared" {
            tf("desktop.agent.via", &[&t("detail.sharedFolder")])
        } else if rec.client == client || rec.clients.iter().any(|c| c == client) {
            tf("desktop.agent.own", &[&client_label(client)])
        } else {
            String::new()
        };
        div()
            .id("agent-popover")
            .occlude()
            .w(r(260.))
            .p(r(12.))
            .flex()
            .flex_col()
            .gap(r(8.))
            .bg(th.panel)
            .border_1()
            .border_color(th.fg(0.18))
            .rounded(th.round(4.))
            .shadow_lg()
            .font_family(th.ui)
            .text_size(r(12.5))
            .on_mouse_down_out(cx.listener(|this, event: &gpui::MouseDownEvent, _, cx| {
                if let Overlay::Agent(client) = &this.overlay {
                    let key = format!("agent:{client}");
                    this.dismiss_popover(key, event.position);
                    cx.notify();
                }
            }))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(r(8.))
                    .child(self.logo(client, 18.))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .font_weight(th.strong)
                            .child(widgets::agent_name(client)),
                    )
                    .child(status),
            )
            .when(!via.is_empty(), |d| {
                d.child(div().text_color(th.fg(0.65)).child(via))
            })
            .children(action)
            .into_any_element()
    }

    /// A switch click: the usual dry run → confirm → run.
    pub(super) fn switch_agent(&mut self, record_id: &str, client: &str, cx: &mut Context<Self>) {
        let (Some(inv), Some(snapshot)) = (&self.inventory, &self.snapshot) else {
            return;
        };
        let Some(record) = inv.records.iter().find(|r| r.id == record_id) else {
            return;
        };
        match manage::toggle_request(record, snapshot, client) {
            Some(request) => self.start_manage(request, cx),
            None => self.show_toast(t("desktop.cannotManage"), super::Tone::Bad, cx),
        }
    }

    /// Loading: a title bar and three lines at their final size.
    fn inspector_skeleton(&self) -> AnyElement {
        let th = self.theme;
        let body = div()
            .flex()
            .flex_col()
            .gap(r(12.))
            .child(skeleton_bar(&th, relative(0.45), 20.))
            .child(skeleton_bar(&th, relative(0.3), 12.))
            .child(div().h(r(6.)))
            .child(skeleton_bar(&th, relative(0.9), 12.))
            .child(skeleton_bar(&th, relative(0.75), 12.))
            .child(div().flex().gap(r(8.)).pt(r(4.)).children((0..3).map(|_| {
                skeleton_bar(&th, r(20.).into(), 20.)
                    .rounded_full()
                    .into_any_element()
            })))
            .child(skeleton_bar(&th, relative(0.6), 12.));
        self.inspector_frame()
            .child(widgets::shimmer("inspector-skeleton", body))
            .into_any_element()
    }

    fn inspector_frame(&self) -> gpui::Stateful<gpui::Div> {
        self.pane_frame("inspector")
    }

    /// A scrolling pane: the inspector, the side panel.
    pub(super) fn pane_frame(&self, id: &'static str) -> gpui::Stateful<gpui::Div> {
        let th = self.theme;
        div()
            .id(id)
            .size_full()
            .flex()
            .flex_col()
            .overflow_y_scroll()
            .pr(r(8.))
            .when(th.cards, |d| {
                d.bg(th.panel)
                    .rounded(th.round(4.))
                    .border_1()
                    .border_color(th.border())
                    .px(th.space(20.))
                    .py(th.space(16.))
            })
    }

    /// A ✕ that goes back one step (as Esc does), with a tooltip.
    pub(super) fn close_button(
        &self,
        id: &'static str,
        on_click: impl Fn(&mut Self, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let th = self.theme;
        div()
            .id(id)
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .size(r(32.))
            .rounded(th.round(3.))
            .border_1()
            .border_color(th.fg(0.18))
            .text_color(th.fg(0.8))
            .cursor_pointer()
            .hover(|s| s.bg(th.fg(0.07)).border_color(th.fg(0.5)))
            .tooltip(widgets::tip(format!("{} · Esc", t("desktop.close")), th))
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                on_click(this, cx);
                cx.notify();
            }))
            .child(
                gpui::svg()
                    .path(crate::logos::CLOSE)
                    .size(r(14.))
                    .text_color(th.fg(0.8)),
            )
            .into_any_element()
    }

    pub(super) fn inspector(&self, cx: &mut Context<Self>) -> AnyElement {
        let th = self.theme;
        if self.inventory.is_none() && self.job.is_some() {
            return self.inspector_skeleton();
        }
        let (Some(inv), Some(rec)) = (&self.inventory, self.selected_record()) else {
            return div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .text_color(th.fg(0.5))
                .child(t("detail.selectPrompt"))
                .into_any_element();
        };
        // One column that never shrinks: inside a scrolling flex column,
        // shrinking children get their text measured at the wrong width
        // and gain gaps once the content is taller than the pane.
        let mut col = div().flex().flex_col().flex_none();

        // Name and the actions menu.
        let has_menu = !self.menu_items(rec).is_empty();
        col = col.child(
            div()
                .flex()
                .items_start()
                .gap(r(12.))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .pt(r(3.))
                        .text_size(r(if th.cards { 19. } else { 17. }))
                        .font_weight(th.strong)
                        .child(rec.name.clone()),
                )
                .when(rec.kind == Kind::Skill, |d| {
                    // The skill reader, in the side panel's place (#130).
                    let id = rec.id.clone();
                    d.child(
                        self.button(
                            "inspector-read",
                            t("desktop.reader.read"),
                            cx.listener(move |this, _: &ClickEvent, _, cx| {
                                if this.reader_showing() {
                                    this.close_side(cx);
                                } else {
                                    this.open_reader(&id, None, cx);
                                }
                            }),
                        )
                        .h(r(32.))
                        .when(self.reader_showing(), |d| d.bg(th.surface))
                        .tooltip(widgets::tip(
                            format!("{} · Space", t("desktop.key.read")),
                            th,
                        ))
                        .children(self.hint("Space")),
                    )
                })
                .when(has_menu, |d| d.child(self.menu_button(rec, cx)))
                .when(self.columns.single(), |d| {
                    d.child(self.close_button(
                        "close-detail",
                        |this, _| {
                            this.detail_open = false;
                            this.leave_contents();
                        },
                        cx,
                    ))
                }),
        );
        col = col.child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(r(10.))
                .pt(r(4.))
                .text_size(r(12.5))
                .child(div().text_color(th.fg(0.6)).child(self.subtitle(rec)))
                .children(self.state_badge(rec))
                .when(rec.has_secret_risk, |d| {
                    d.child(badge(&th, Tone::Warn, t("desktop.secretBadge")))
                })
                .when(self.has_update(rec), |d| {
                    // The update the last check found: one click runs the
                    // usual dry-run-first `manage skills update NAME`.
                    d.child(
                        badge(&th, Tone::Update, t("manage.update"))
                            .id("inspector-update")
                            .cursor_pointer()
                            .border_1()
                            .border_color(gpui::Hsla {
                                a: 0.35,
                                ..th.accent
                            })
                            .hover(|s| {
                                s.bg(gpui::Hsla {
                                    a: 0.24,
                                    ..th.accent
                                })
                            })
                            .tooltip(widgets::tip(t("manage.updateTooltip"), th))
                            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                                this.request_manage(crate::manage::ManageAction::Update, cx)
                            })),
                    )
                }),
        );

        // Description (an issue's message).
        if !rec.summary.is_empty() && rec.kind != Kind::Mcp {
            let long = rec.summary.chars().count() > LONG_DESCRIPTION;
            let open = self.more_description.as_deref() == Some(rec.id.as_str());
            let id = rec.id.clone();
            col = col.child(
                div()
                    .pt(r(12.))
                    .text_size(r(13.5))
                    .line_height(r(21.))
                    .child(
                        div()
                            .when(long && !open, |d| d.line_clamp(2))
                            .child(rec.summary.clone()),
                    )
                    .when(long, |d| {
                        d.child(
                            div()
                                .id("more-description")
                                .text_size(r(12.5))
                                .text_color(th.accent)
                                .cursor_pointer()
                                .hover(|s| s.underline())
                                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                                    this.more_description =
                                        if open { None } else { Some(id.clone()) };
                                    cx.notify();
                                }))
                                .child(t(if open { "desktop.less" } else { "desktop.more" })),
                        )
                    }),
            );
        }

        // Agents.
        if rec.kind != Kind::Issue {
            if let Some(line) = self.agents_line(rec, cx) {
                col = col.child(div().pt(r(12.)).child(line));
            }
        }

        // A plugin's skills and MCP servers: a list whose items open in
        // the side panel.
        if let Some(contents) = self.plugin_contents(rec, cx) {
            col = col.child(contents);
        }

        let mut rows = div().flex().flex_col().pt(r(12.));

        // What the filtered client does with it.
        if let (Some(effective), Some(client)) = (self.effective_of(rec), &self.filter.client) {
            let (tone, text) = match effective {
                Some(e) if e.status == "effective" => (Tone::Good, e.sentence()),
                Some(e) => (Tone::Warn, e.sentence()),
                None => (Tone::Off, t("detail.notRead")),
            };
            rows = rows.child(self.field(
                &tf("detail.forClient", &[&client_label(client)]),
                div().flex().child(badge(&th, tone, text)),
            ));
        }

        match rec.kind {
            Kind::Mcp => {
                if !rec.endpoint.is_empty() {
                    let label = t(if rec.transport == "stdio" {
                        "desktop.mcp.command"
                    } else {
                        "desktop.mcp.url"
                    });
                    rows = rows.child(self.field(
                        &label,
                        self.copy_line("endpoint", inv.short_path(&rec.endpoint), cx),
                    ));
                }
                if !rec.environment_keys.is_empty() {
                    rows = rows.child(self.field(&t("detail.envKeys"), self.env_keys(rec, cx)));
                }
            }
            // With skills or MCP servers, the contents list carries these
            // notes; without, they are the Contents row.
            Kind::Plugin if self.plugin_children(rec).is_empty() => {
                let mut notes = self.plugin_notes(rec);
                if plugin_extras(rec).is_empty() {
                    notes.insert(0, t("detail.contentsEmpty").into_any_element());
                }
                rows = rows.child(self.field(
                    &t("desktop.contents"),
                    div().flex().flex_col().gap(r(4.)).children(notes),
                ));
            }
            Kind::Automation => {
                if let Some(job) = &rec.automation {
                    rows = rows.children(self.automation_fields(job, inv, cx));
                }
            }
            Kind::Issue if !rec.recovery.is_empty() => {
                rows = rows.child(self.field(
                    &t("detail.fix"),
                    self.prose_with_code(&rec.recovery, th.foreground),
                ));
            }
            _ => {}
        }

        // Source: who put it there, and from where.
        if rec.kind.has_owner() || rec.kind == Kind::Catalog {
            let mut source = div().flex().flex_wrap().items_center().gap(r(8.));
            let mut parts = Vec::new();
            if rec.kind.has_owner() {
                parts.push(owner_sentence(rec));
            }
            if rec.kind == Kind::Plugin && !rec.marketplace_name.is_empty() {
                parts.push(rec.marketplace_name.clone());
            }
            if !rec.lock_source.is_empty() {
                parts.push(rec.lock_source.clone());
            }
            source = source.child(parts.join(" · "));
            if let Some(plugin) = self.plugin_of(rec) {
                source = source.child(self.link_chip(plugin, "⧉", cx));
            }
            rows = rows.child(self.field(&t("detail.source"), source));
        }

        // Updated: the skills lock's day, plus the install day when it differs.
        if let Some(updated) = updated_value(&rec.lock_updated, &rec.lock_installed) {
            rows = rows.child(self.field(&t("detail.updated"), updated));
        }

        if let (Some(always), Some(full)) = (rec.always_on_tokens, rec.full_tokens) {
            rows = rows.child(self.field(
                &t("detail.context"),
                tf(
                    "detail.contextValue",
                    &[&always.to_string(), &full.to_string()],
                ),
            ));
        }

        // Copies: only when there is more than one place.
        let n = rec.locations.len().max(rec.copy_count);
        if n > 1 {
            let differ = rec.copy_count > 1 && rec.drift != "none";
            let value = if differ {
                badge(
                    &th,
                    Tone::Warn,
                    tf("desktop.copies.differ", &[&n.to_string()]),
                )
            } else if rec.copy_count > 1 {
                badge(&th, Tone::Muted, tn("desktop.copies.same", n, &[]))
            } else {
                badge(&th, Tone::Muted, tn("desktop.copies.linked", n, &[]))
            };
            let id = rec.id.clone();
            rows = rows.child(
                self.field(
                    &t("detail.copies"),
                    div().flex().child(
                        div()
                            .id("copies")
                            .flex()
                            .items_center()
                            .gap(r(6.))
                            .cursor_pointer()
                            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                                this.overlay = Overlay::Copies(id.clone());
                                cx.notify();
                            }))
                            .child(value)
                            .child(
                                div()
                                    .text_color(th.accent)
                                    .text_size(r(12.))
                                    .child(t("desktop.show")),
                            ),
                    ),
                ),
            );
        }

        // Location: one line; a click copies it. A single link also says
        // where it points.
        if !rec.path.is_empty() {
            rows = rows.child(self.field(
                &t("desktop.location"),
                self.copy_line("location", inv.short_path(&rec.path), cx),
            ));
        }
        if let [only] = rec.locations.as_slice() {
            if !only.canonical_path.is_empty() && only.canonical_path != only.path {
                rows = rows.child(self.field(
                    &t("detail.pointsTo"),
                    self.copy_line("points-to", inv.short_path(&only.canonical_path), cx),
                ));
            }
        }

        // Leftover staging folders (same rule as `doctor`).
        let mut roots: Vec<&str> = rec
            .locations
            .iter()
            .filter_map(|l| staging_root(&l.path))
            .collect();
        roots.dedup();
        for root in roots {
            let client = if rec.client.is_empty() {
                t("desktop.stagingClient")
            } else {
                client_label(&rec.client)
            };
            rows = rows.child(
                self.field(
                    &t("desktop.note"),
                    div()
                        .text_color(th.warning)
                        .child(tf("desktop.staging", &[&client, &inv.short_path(root)])),
                ),
            );
        }

        self.inspector_frame()
            .child(col.child(rows))
            .into_any_element()
    }

    /// When, where and how well a scheduled job runs.
    fn automation_fields(
        &self,
        job: &crate::automations::Automation,
        inv: &crate::model::Inventory,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let th = self.theme;
        let last_run = div()
            .when(job.failed(), |d| d.text_color(th.urgent))
            .child(job.last_run());
        let mut fields = vec![
            self.field(&t("desktop.automation.runsOn"), job.runs_on()),
            self.field(&t("desktop.automation.schedule"), job.schedule()),
            self.field(&t("desktop.automation.lastRun"), last_run),
        ];
        if !job.log_line.is_empty() {
            let line = div()
                .flex()
                .flex_col()
                .child(job.log_line.clone())
                .child(div().text_color(th.fg(0.55)).child(job.log_time.clone()));
            fields.push(self.field(&t("desktop.automation.lastLog"), line));
        }
        if !job.log.is_empty() {
            let path = self.copy_line("log", inv.short_path(&job.log), cx);
            fields.push(self.field(&t("desktop.automation.logFile"), path));
        }
        fields
    }

    /// What a plugin brings that has no entry in its contents list
    /// (commands, agents, hooks), and the formats its manifest also fits.
    pub(super) fn plugin_notes(&self, rec: &Record) -> Vec<AnyElement> {
        let th = self.theme;
        let mut notes = Vec::new();
        let extras = plugin_extras(rec);
        if !extras.is_empty() {
            notes.push(div().child(extras.join(" · ")).into_any_element());
        }
        if !rec.compatible.is_empty() {
            let names: Vec<String> = rec.compatible.iter().map(|c| client_label(c)).collect();
            notes.push(
                div()
                    .text_size(r(12.))
                    .text_color(th.fg(0.55))
                    .child(tf("detail.formatAlsoWorks", &[&names.join(", ")]))
                    .into_any_element(),
            );
        }
        notes
    }

    /// Env / header keys as chips; more than four collapse to "6 env keys ▸".
    /// Values are never shown.
    pub(super) fn env_keys(&self, rec: &Record, cx: &mut Context<Self>) -> AnyElement {
        let th = self.theme;
        let keys = &rec.environment_keys;
        let open = self.more_env.as_deref() == Some(rec.id.as_str());
        let chip = |key: &str| {
            div()
                .px(r(6.))
                .h(r(20.))
                .flex()
                .items_center()
                .rounded(th.round(2.))
                .bg(th.fg(0.06))
                .font_family(th.mono)
                .text_size(r(11.5))
                .child(key.to_string())
                .into_any_element()
        };
        let mut flow = div().flex().flex_wrap().gap(r(6.));
        if keys.len() <= ENV_SHOWN || open {
            for key in keys {
                flow = flow.child(chip(key));
            }
        }
        if keys.len() > ENV_SHOWN {
            let id = rec.id.clone();
            flow = flow.child(
                div()
                    .id("env-more")
                    .text_size(r(12.))
                    .text_color(th.accent)
                    .cursor_pointer()
                    .hover(|s| s.underline())
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        this.more_env = if open { None } else { Some(id.clone()) };
                        cx.notify();
                    }))
                    .child(format!(
                        "{} {}",
                        tn("desktop.envKeys", keys.len(), &[]),
                        if open { "▾" } else { "▸" }
                    )),
            );
        }
        flow.into_any_element()
    }
}
