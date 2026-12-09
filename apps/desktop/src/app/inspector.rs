//! The inspector: who installed the selected record, how to turn it off,
//! what it contains, which clients load it, where it lives, and what can be
//! done to it. Mirrors `apps/omarchy/InventoryDetail.qml`.

use super::{InventoryApp, Overlay, keycap, r};
use crate::i18n::{t, tf, tn};
use crate::manage::{self, AgentSwitch, ManageAction};
use crate::model::{
    self, Kind, Record, client_label, disable_sentence, owner_sentence, plugin_parts,
    remove_sentence, staging_root, state_label,
};
use crate::runner::Phase;
use crate::theme::Theme;
use gpui::{
    AnyElement, ClickEvent, Context, Hsla, IntoElement, SharedString, Window, div, prelude::*,
};

/// The hover hint on a reader chip with an on/off switch.
pub(super) struct Tip {
    pub(super) text: SharedString,
    pub(super) theme: Theme,
}

impl Render for Tip {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let th = self.theme;
        div()
            .px(r(8.))
            .py(r(4.))
            .rounded(th.round(2.))
            .bg(th.panel)
            .border_1()
            .border_color(th.fg(0.22))
            .font_family(th.ui)
            .text_size(r(12.))
            .text_color(th.foreground)
            .child(self.text.clone())
    }
}

impl InventoryApp {
    fn section(&self, label: &str) -> AnyElement {
        div()
            .pt(r(18.))
            .pb(r(6.))
            .text_size(r(11.5))
            .font_weight(self.theme.strong)
            .text_color(self.theme.fg(0.5))
            .child(label.to_uppercase())
            .into_any_element()
    }

    fn field(&self, label: &str, value: impl IntoElement) -> AnyElement {
        div()
            .flex()
            .gap(r(12.))
            .py(r(3.))
            .text_size(r(12.5))
            .child(
                div()
                    .w(r(130.))
                    .flex_none()
                    .text_color(self.theme.fg(0.55))
                    .child(label.to_string()),
            )
            .child(div().flex_1().min_w_0().child(value))
            .into_any_element()
    }

    fn text_field(&self, label: &str, value: String) -> Option<AnyElement> {
        (!value.is_empty()).then(|| self.field(label, value))
    }

    /// Prose with `backticked` commands: the commands in monospace, the
    /// prose in the interface font. Unbalanced backticks, or a monospace
    /// interface font, keep the text as it is.
    fn prose_with_code(&self, text: &str, color: Hsla) -> gpui::StyledText {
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

    /// A path, command, or key list: monospace in every theme.
    fn code(&self, value: String) -> gpui::Div {
        div().font_family(self.theme.mono).child(value)
    }

    fn code_field(&self, label: &str, value: String) -> Option<AnyElement> {
        (!value.is_empty()).then(|| self.field(label, self.code(value)))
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
            .border_color(th.fg(0.22))
            .text_size(r(12.))
            .cursor_pointer()
            .hover(|s| s.border_color(th.fg(0.6)).bg(th.fg(0.05)))
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.jump_to(&id, cx)))
            .child(div().text_color(th.accent).child(prefix.to_string()))
            .child(target.name.clone())
            .into_any_element()
    }

    /// Whether the manage flow is turning `client`'s switch for this record
    /// (dry run, `--yes` run, or the rescan after it), so its chip spins.
    fn switch_busy(&self, rec: &Record, client: &str) -> bool {
        let (Overlay::Manage(flow), Some(snapshot)) = (&self.overlay, self.snapshot.as_deref())
        else {
            return false;
        };
        let matches = manage::toggle_request(rec, snapshot, client)
            .is_some_and(|request| request.args == flow.request.args);
        matches
            && match flow.job.phase() {
                Phase::Planning | Phase::Running { .. } => true,
                Phase::Finished(_) => self.job.is_some(),
                Phase::Planned(_) | Phase::PlanFailed(_) => false,
            }
    }

    /// Click on a switchable reader chip: the usual dry run → confirm → run.
    fn switch_agent(&mut self, record_id: &str, client: &str, cx: &mut Context<Self>) {
        let (Some(inv), Some(snapshot)) = (&self.inventory, &self.snapshot) else {
            return;
        };
        let Some(record) = inv.records.iter().find(|r| r.id == record_id) else {
            return;
        };
        if let Some(request) = manage::toggle_request(record, snapshot, client) {
            self.start_manage(request, cx);
        }
    }

    /// One "Read by" chip. Agents without a switch Loadglass can flip look
    /// as they always did; the others get a fixed-width state mark (● on,
    /// ○ off, a spinner while it changes), a muted look when off, and a
    /// click that opens the dry run.
    fn reader_chip(&self, rec: &Record, client: &str, cx: &mut Context<Self>) -> AnyElement {
        let th = self.theme;
        let switch = self
            .snapshot
            .as_deref()
            .and_then(|snapshot| manage::agent_switch(rec, snapshot, client));
        let off_here = self.snapshot.as_deref().is_some_and(|snapshot| {
            manage::off_clients(rec, snapshot)
                .iter()
                .any(|c| c == client)
        });
        let Some(switch) = switch else {
            let chip = div()
                .id(SharedString::from(format!("reader-{client}")))
                .flex()
                .items_center()
                .gap(r(7.))
                .child(
                    div()
                        .opacity(if off_here { 0.45 } else { 1.0 })
                        .child(self.logo(client, 14.)),
                )
                .child(
                    div()
                        .when(off_here, |d| d.line_through().text_color(th.fg(0.5)))
                        .child(client_label(client)),
                );
            if !off_here {
                return chip.into_any_element();
            }
            // Off for this agent, with no switch here: say so on hover.
            let tip: SharedString = tf("detail.offIn", &[&client_label(client)]).into();
            return chip
                .tooltip(move |_, cx| {
                    let text = tip.clone();
                    cx.new(|_| Tip { text, theme: th }).into()
                })
                .into_any_element();
        };
        let label = client_label(client);
        let on = switch == AgentSwitch::On;
        let busy = self.switch_busy(rec, client);
        let mark = if busy {
            div().text_color(th.accent).child(self.spinner())
        } else if on {
            div().text_color(th.accent).child("●")
        } else {
            div().text_color(th.fg(0.45)).child("○")
        };
        let tip: SharedString = match switch {
            AgentSwitch::On => tf("detail.switchOff", &[&label]),
            AgentSwitch::Off => format!(
                "{} · {}",
                tf("detail.offIn", &[&label]),
                tf("detail.switchOn", &[&label])
            ),
            AgentSwitch::OffViaPlugin => t("detail.switchPluginOff"),
        }
        .into();
        let mut chip = div()
            .id(SharedString::from(format!("switch-{client}")))
            .flex()
            .items_center()
            .gap(r(7.))
            // Padding for the hover fill, pulled back so the row keeps
            // today's spacing.
            .px(r(5.))
            .mx(-r(5.))
            .rounded(th.round(2.))
            .child(
                div()
                    .w(r(10.))
                    .flex_none()
                    .flex()
                    .justify_center()
                    .text_size(r(9.))
                    .child(mark),
            )
            .child(
                div()
                    .opacity(if on { 1.0 } else { 0.45 })
                    .child(self.logo(client, 14.)),
            )
            .child(
                div()
                    .when(!on, |d| d.line_through().text_color(th.fg(0.5)))
                    .child(label),
            )
            .tooltip(move |_, cx| {
                let text = tip.clone();
                cx.new(|_| Tip { text, theme: th }).into()
            });
        if switch != AgentSwitch::OffViaPlugin && !busy {
            let id = rec.id.clone();
            let agent = client.to_owned();
            chip =
                chip.cursor_pointer()
                    .hover(|s| s.bg(th.fg(0.07)))
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        this.switch_agent(&id, &agent, cx)
                    }));
        }
        chip.into_any_element()
    }

    /// Copy path / open folder / open file, with their keys.
    fn path_actions(&self, r_: &Record, cx: &mut Context<Self>) -> AnyElement {
        let th = self.theme;
        let has_path = !r_.path.is_empty();
        let mut row = div().flex().flex_wrap().gap(r(8.)).pt(r(12.));
        if !has_path {
            return row.into_any_element();
        }
        let action = |id: &'static str, label: String, key: &'static str| {
            div()
                .id(id)
                .flex()
                .items_center()
                .gap(r(6.))
                .h(r(26.))
                .px(r(9.))
                .rounded(th.round(2.))
                .border_1()
                .border_color(th.fg(0.22))
                .text_size(r(12.))
                .cursor_pointer()
                .hover(|s| s.border_color(th.fg(0.6)).bg(th.fg(0.05)))
                .child(label)
                .child(keycap(&th, key))
        };
        row = row
            .child(
                action("copy-path", t("detail.copyPath"), "y")
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.copy_path(cx))),
            )
            .child(
                action("open-folder", t("detail.openFolder"), "e")
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.open_path(false, cx))),
            );
        if !std::path::Path::new(&r_.path).is_dir() {
            row = row.child(
                action("open-file", t("desktop.openFile"), "E")
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.open_path(true, cx))),
            );
        }
        row.into_any_element()
    }

    /// Manage: link targets ("Add to"), update, remove, unlink. Every button
    /// starts with the dry-run plan; nothing runs before you confirm.
    fn manage_block(&self, rec: &Record, cx: &mut Context<Self>) -> Option<AnyElement> {
        let th = self.theme;
        let snapshot = self.snapshot.as_ref()?;
        let targets = manage::link_targets(rec, snapshot);
        let unlinks = manage::unlink_sources(rec, snapshot);
        let can_manage = manage::can_manage(rec);
        let can_remove_mcp = manage::can_remove_mcp(rec);
        let plugin_actions = manage::plugin_actions(rec);
        if targets.is_empty()
            && unlinks.is_empty()
            && !can_manage
            && !can_remove_mcp
            && plugin_actions.is_empty()
        {
            return None;
        }
        let mut column = div().flex().flex_col().gap(r(8.));
        if !targets.is_empty() {
            let mut flow = div().flex().flex_wrap().items_center().gap(r(6.)).child(
                div()
                    .text_size(r(12.))
                    .text_color(th.fg(0.6))
                    .child(t("detail.addTo")),
            );
            for client in targets {
                let id = rec.id.clone();
                let target = client.clone();
                flow = flow.child(
                    div()
                        .id(SharedString::from(format!("link-{client}")))
                        .flex()
                        .items_center()
                        .gap(r(5.))
                        .h(r(26.))
                        .px(r(7.))
                        .rounded(th.round(2.))
                        .border_1()
                        .border_color(th.fg(0.22))
                        .text_size(r(12.))
                        .cursor_pointer()
                        .hover(|s| s.border_color(th.fg(0.6)))
                        .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                            this.pick(super::PickerAction::Link, &id, &target, cx)
                        }))
                        .child(
                            div()
                                .text_color(th.accent)
                                .font_weight(th.strong)
                                .child("+"),
                        )
                        .child(self.logo(&client, 15.))
                        .child(client_label(&client)),
                );
            }
            column = column.child(flow);
        }
        let mut buttons = div().flex().flex_wrap().gap(r(8.));
        if can_manage {
            buttons = buttons
                .child(
                    self.button(
                        "manage-update",
                        t("manage.update"),
                        cx.listener(|this, _: &ClickEvent, _, cx| {
                            this.request_manage(ManageAction::Update, cx)
                        }),
                    )
                    .child(keycap(&th, "u")),
                )
                .child(
                    self.button(
                        "manage-remove",
                        t("manage.remove"),
                        cx.listener(|this, _: &ClickEvent, _, cx| {
                            this.request_manage(ManageAction::Remove, cx)
                        }),
                    )
                    .map(|b| destructive(b, &th))
                    .child(keycap(&th, "D")),
                );
        } else if can_remove_mcp {
            buttons = buttons.child(
                self.button(
                    "manage-remove",
                    t("manage.remove"),
                    cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.request_manage(ManageAction::Remove, cx)
                    }),
                )
                .map(|b| destructive(b, &th))
                .child(keycap(&th, "D")),
            );
        }
        // Plugins: the agent's own command; toggles first, remove last and red.
        for verb in &plugin_actions {
            let (id, label, key) = match *verb {
                "disable" => ("plugin-disable", t("manage.disable"), "T"),
                "enable" => ("plugin-enable", t("manage.enable"), "T"),
                _ => ("plugin-remove", t("manage.remove"), "D"),
            };
            let mut button = if *verb == "remove" {
                self.button(
                    id,
                    label,
                    cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.request_manage(ManageAction::Remove, cx)
                    }),
                )
                .map(|b| destructive(b, &th))
            } else {
                let verb = *verb;
                let id_ = rec.id.clone();
                self.button(
                    id,
                    label,
                    cx.listener(move |this, _: &ClickEvent, _, cx| {
                        this.request_plugin_verb(&id_, verb, cx)
                    }),
                )
            };
            button = button.child(keycap(&th, key));
            buttons = buttons.child(button);
        }
        for client in unlinks {
            let id = rec.id.clone();
            let from = client.clone();
            buttons = buttons.child(
                self.button(
                    SharedString::from(format!("unlink-{client}")),
                    tf("manage.unlinkFrom", &[&client_label(&client)]),
                    cx.listener(move |this, _: &ClickEvent, _, cx| {
                        this.pick(super::PickerAction::Unlink, &id, &from, cx)
                    }),
                )
                .child(keycap(&th, "U")),
            );
        }
        column = column.child(buttons);
        Some(
            div()
                .flex()
                .gap(r(12.))
                .pt(r(8.))
                .child(
                    div()
                        .w(r(130.))
                        .flex_none()
                        .pt(r(5.))
                        .text_size(r(12.5))
                        .text_color(th.fg(0.55))
                        .child(t("manage.title")),
                )
                .child(div().flex_1().min_w_0().child(column))
                .into_any_element(),
        )
    }

    /// An agent with no command for this (Cursor): the exact steps to do it
    /// there. Never a fake action.
    fn steps_card(&self, steps: manage::PluginSteps) -> AnyElement {
        let th = self.theme;
        let mut card = div()
            .mt(r(10.))
            .p(r(11.))
            .rounded(th.round(3.))
            .bg(if th.cards { th.background } else { th.fg(0.05) })
            .border_1()
            .border_color(th.fg(0.10))
            .text_size(r(12.5))
            .flex()
            .flex_col()
            .gap(r(6.))
            .child(
                div()
                    .text_color(th.fg(0.5))
                    .child(steps.title.to_uppercase()),
            )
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

    pub(super) fn inspector(&self, cx: &mut Context<Self>) -> AnyElement {
        let th = self.theme;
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
        let mut col = div()
            .id("inspector")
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
            });

        // Title, state pill, kind.
        let state = state_label(&rec.state);
        let off_line = match self.snapshot.as_deref() {
            Some(snapshot) if rec.state != "disabled" => {
                let off = manage::off_clients(rec, snapshot);
                if off.is_empty() {
                    String::new()
                } else {
                    let labels: Vec<String> = off.iter().map(|c| client_label(c)).collect();
                    tf("detail.offIn", &[&labels.join(", ")])
                }
            }
            _ => String::new(),
        };
        let mut kind_line = rec.kind.label();
        if rec.kind == Kind::Mcp && !rec.transport.is_empty() {
            kind_line = format!("{kind_line}  ·  {}", rec.transport);
        }
        if !rec.scope.is_empty() && rec.kind != Kind::Issue {
            let scope = t(&format!("scope.{}", rec.scope));
            if !scope.starts_with("scope.") {
                kind_line = format!("{kind_line}  ·  {scope}");
            }
        }
        col = col
            .child(
                div()
                    .text_size(r(if th.cards { 19. } else { 17. }))
                    .font_weight(th.strong)
                    .child(rec.name.clone()),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(r(10.))
                    .pt(r(5.))
                    .text_size(r(12.5))
                    .when(
                        rec.kind != Kind::Catalog && rec.kind != Kind::Issue && !state.is_empty(),
                        |d| {
                            let tone = if rec.is_active() {
                                th.accent
                            } else {
                                th.fg(0.6)
                            };
                            d.child(
                                div()
                                    .px(r(7.))
                                    .py(r(1.))
                                    .rounded_full()
                                    .border_1()
                                    .border_color(tone)
                                    .bg(Hsla { a: 0.18, ..tone })
                                    .text_color(th.foreground)
                                    .font_weight(th.strong)
                                    .child(state),
                            )
                        },
                    )
                    .child(div().text_color(th.fg(0.55)).child(kind_line))
                    // Still active for others, but off for these agents.
                    .when(!off_line.is_empty(), |d| {
                        d.child(div().text_color(th.warning).child(off_line))
                    }),
            )
            .child(self.path_actions(rec, cx));

        // Description.
        if !rec.summary.is_empty() && rec.kind != Kind::Mcp && rec.kind != Kind::Issue {
            col = col.child(
                div()
                    .pt(r(16.))
                    .text_size(r(13.5))
                    .line_height(r(21.))
                    .child(rec.summary.clone()),
            );
        }

        // Ownership.
        if rec.kind.has_owner() {
            col = col
                .child(self.section(&t("detail.section.ownership")))
                .child(self.field(&t("detail.installedBy"), owner_sentence(rec)))
                .child(self.field(&t("detail.canDisable"), disable_sentence(rec)))
                .child(self.field(&t("detail.canRemove"), remove_sentence(rec)));
            let steps = manage::plugin_steps(rec);
            // Hidden when buttons do it, or the steps card says it.
            let has_buttons = !manage::plugin_actions(rec).is_empty();
            if !rec.how.is_empty() && !steps.as_ref().is_some_and(|s| s.hide_how) && !has_buttons {
                let mut label = t("detail.toDisable");
                if !rec.config_path.is_empty() {
                    label = format!("{label}  ·  {}", inv.short_path(&rec.config_path));
                }
                let how = rec.how.clone();
                col = col.child(
                    div()
                        .mt(r(10.))
                        .p(r(11.))
                        .rounded(th.round(3.))
                        .bg(if th.cards { th.background } else { th.fg(0.05) })
                        .border_1()
                        .border_color(th.fg(0.10))
                        .text_size(r(12.5))
                        .flex()
                        .flex_col()
                        .gap(r(5.))
                        .child(
                            div()
                                .flex()
                                .gap(r(8.))
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .text_color(th.fg(0.5))
                                        .overflow_hidden()
                                        .line_clamp(1)
                                        .text_ellipsis()
                                        .child(label),
                                )
                                .child(
                                    div()
                                        .id("copy-how")
                                        .flex_none()
                                        .text_color(th.accent)
                                        .cursor_pointer()
                                        .hover(|s| s.text_color(th.foreground))
                                        .on_click(cx.listener(
                                            move |this, _: &ClickEvent, _, cx| {
                                                this.copy_text(
                                                    how.clone(),
                                                    t("action.copiedInstruction"),
                                                    cx,
                                                )
                                            },
                                        ))
                                        .child(t("detail.copyInstruction")),
                                ),
                        )
                        .child(
                            div()
                                .text_color(th.fg(0.9))
                                .child(self.prose_with_code(&rec.how, th.fg(0.9))),
                        ),
                );
            } else if !rec.config_path.is_empty() {
                col = col.children(
                    self.code_field(&t("detail.controlledIn"), inv.short_path(&rec.config_path)),
                );
            }
            if let Some(plugin) = self.plugin_of(rec) {
                let chip = self.link_chip(plugin, "⧉", cx);
                col = col.child(self.field(&t("detail.partOf"), chip));
            }
            if let Some(block) = self.manage_block(rec, cx) {
                col = col.child(block);
            }
            if let Some(steps) = steps {
                col = col.child(self.steps_card(steps));
            }
        }

        // Kind-specific.
        match rec.kind {
            Kind::Mcp => {
                col = col.child(self.section(&t("detail.section.connection")));
                col = col.children(self.text_field(&t("detail.transport"), rec.transport.clone()));
                col = col.children(
                    self.code_field(&t("detail.endpoint"), inv.short_path(&rec.endpoint)),
                );
                col = col.children(
                    self.code_field(&t("detail.envKeys"), rec.environment_keys.join(", ")),
                );
                if rec.has_secret_risk {
                    col = col.child(
                        self.field(
                            &t("detail.warning"),
                            div()
                                .text_color(th.warning)
                                .child(t("detail.secretWarning")),
                        ),
                    );
                }
            }
            Kind::Plugin => {
                let parts = plugin_parts(rec);
                let children = self.plugin_children(rec);
                col = col.child(self.section(&t("detail.section.contents")));
                let text = if parts.is_empty() {
                    t("detail.contentsEmpty")
                } else if !children.is_empty() {
                    tf("detail.contentsAllOff", &[&parts.join(" · ")])
                } else {
                    parts.join(" · ")
                };
                col = col.child(div().text_size(r(12.5)).text_color(th.fg(0.85)).child(text));
                if !children.is_empty() {
                    let mut flow = div().flex().flex_wrap().gap(r(6.)).pt(r(8.));
                    for child in children {
                        let prefix = if child.kind == Kind::Mcp {
                            "⏚"
                        } else {
                            "◆"
                        };
                        flow = flow.child(self.link_chip(child, prefix, cx));
                    }
                    col = col.child(flow);
                }
                col = col.children(
                    self.text_field(&t("detail.marketplace"), rec.marketplace_name.clone()),
                );
                col = col.children(self.text_field("Version", rec.version.clone()));
            }
            Kind::Issue => {
                col = col.child(
                    div()
                        .pt(r(16.))
                        .text_size(r(13.5))
                        .child(rec.summary.clone()),
                );
                col = col.child(self.section(&t("detail.section.issue")));
                col = col.child(
                    self.field(
                        &t("detail.severity"),
                        div()
                            .text_color(if rec.status == "error" {
                                th.urgent
                            } else {
                                th.warning
                            })
                            .child(rec.status.clone()),
                    ),
                );
                col = col.children(self.text_field(&t("detail.fix"), rec.recovery.clone()));
            }
            _ => {}
        }

        // Clients.
        if rec.kind != Kind::Issue {
            let (installed, absent) = inv.readers_of(rec);
            let effective = self.effective_of(rec);
            if !installed.is_empty()
                || !absent.is_empty()
                || rec.always_on_tokens.is_some()
                || effective.is_some()
            {
                col = col.child(self.section(&t("detail.section.clients")));
            }
            if let (Some(effective), Some(client)) = (effective, &self.filter.client) {
                let (text, color) = match effective {
                    Some(e) if e.status == "effective" => (e.sentence(), th.ok),
                    Some(e) => (e.sentence(), th.warning),
                    None => (t("detail.notRead"), th.fg(0.6)),
                };
                col = col.child(self.field(
                    &tf("detail.forClient", &[&client_label(client)]),
                    div().text_color(color).child(text),
                ));
            }
            if !installed.is_empty() || !absent.is_empty() {
                let mut chips = div().flex().flex_wrap().gap(r(14.));
                for client in &installed {
                    chips = chips.child(self.reader_chip(rec, client, cx));
                }
                for client in &absent {
                    chips = chips.child(
                        div()
                            .flex()
                            .items_center()
                            .gap(r(7.))
                            .text_color(th.fg(0.5))
                            .child(self.logo(client, 14.))
                            .child(tf("detail.clientNotInstalled", &[&client_label(client)])),
                    );
                }
                col = col.child(self.field(&t("detail.readBy"), chips));
            }
            if rec.client == "shared" {
                col = col.child(self.field(&t("detail.via"), t("detail.sharedFolder")));
            }
            if let (Some(always), Some(full)) = (rec.always_on_tokens, rec.full_tokens) {
                col = col.child(self.field(
                    &t("detail.context"),
                    tf(
                        "detail.contextValue",
                        &[&always.to_string(), &full.to_string()],
                    ),
                ));
            }
            col = col.children(self.code_field(&t("detail.source"), rec.lock_source.clone()));
            if rec.copy_count > 1 {
                let key = match rec.drift.as_str() {
                    "version" => "detail.copiesVersion",
                    "content" => "detail.copiesContent",
                    _ => "detail.copiesIdentical",
                };
                let others = rec.copy_count;
                col = col.child(
                    self.field(
                        &t("detail.copies"),
                        div()
                            .when(rec.drift != "none", |d| d.text_color(th.warning))
                            .child(tn(key, others, &[])),
                    ),
                );
            }
        }

        // Locations: copies with different content, or one file and the
        // links that reach it (source first, links indented).
        if !rec.locations.is_empty() {
            let n = rec.locations.len();
            let copies = rec.copy_count > 1 && rec.drift != "none";
            let heading = if n > 1 {
                if copies {
                    tn("detail.section.copies", n, &[])
                } else {
                    tn("detail.section.linked", n - 1, &[])
                }
            } else {
                t("detail.section.location")
            };
            col = col.child(self.section(&heading));
            let mut ordered: Vec<&model::Location> = rec.locations.iter().collect();
            ordered.sort_by_key(|l| l.is_symlink);
            let linked = n > 1 && !copies;
            let keep_key = self
                .snapshot
                .as_ref()
                .and_then(|s| crate::dedupe::keep_selected_location(rec, s).map(|l| l.id.clone()));
            for location in ordered {
                let shows_key = keep_key.as_deref() == Some(location.id.as_str());
                let indent = location.is_symlink && linked;
                // Several copies: this one can become the copy the others
                // link to (`manage dedupe`, dry run first).
                let keep = self
                    .snapshot
                    .as_ref()
                    .is_some_and(|s| crate::dedupe::can_keep(rec, location, s))
                    && !matches!(self.overlay, super::Overlay::Manage(_));
                let location_id = location.id.clone();
                col = col.child(
                    div()
                        .flex()
                        .gap(r(10.))
                        .py(r(2.))
                        .when(indent, |d| d.pl(r(14.)))
                        .text_size(r(12.5))
                        .child(
                            div()
                                .min_w_0()
                                .font_family(th.mono)
                                .text_color(th.fg(0.8))
                                .child(format!(
                                    "{}{}",
                                    if indent { "↳ " } else { "" },
                                    inv.short_path(&location.path)
                                )),
                        )
                        .when(location.is_symlink, |d| {
                            d.child(
                                div()
                                    .flex_none()
                                    .text_color(th.fg(0.45))
                                    .child(t("detail.link")),
                            )
                        })
                        .when(keep, |d| {
                            d.child(
                                div()
                                    .id(SharedString::from(format!("keep-{}", location.id)))
                                    .flex_none()
                                    .flex()
                                    .items_center()
                                    .gap(r(5.))
                                    .text_color(th.accent)
                                    .cursor_pointer()
                                    .hover(|s| s.underline())
                                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                                        this.keep_copy(Some(&location_id), cx)
                                    }))
                                    .child(t("detail.keepThisCopy"))
                                    .when(shows_key, |d| d.child(keycap(&th, "S"))),
                            )
                        }),
                );
            }
            if n == 1 {
                let only = &rec.locations[0];
                if !only.canonical_path.is_empty() && only.canonical_path != only.path {
                    col =
                        col.child(div().pt(r(6.)).children(self.code_field(
                            &t("detail.pointsTo"),
                            inv.short_path(&only.canonical_path),
                        )));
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
                let client = client_label(if rec.client.is_empty() {
                    "the client"
                } else {
                    &rec.client
                });
                col = col.child(
                    self.field(
                        &t("desktop.note"),
                        div()
                            .text_color(th.warning)
                            .child(tf("desktop.staging", &[&client, &inv.short_path(root)])),
                    ),
                );
            }
        }
        col.into_any_element()
    }
}

/// Remove buttons: red text on a red tint, so they read as destructive at a
/// glance. `button` already sets the hover style (gpui allows one).
fn destructive(button: gpui::Stateful<gpui::Div>, th: &Theme) -> gpui::Stateful<gpui::Div> {
    button
        .text_color(th.urgent)
        .font_weight(th.strong)
        .bg(Hsla {
            a: 0.14,
            ..th.urgent
        })
        .border_color(Hsla {
            a: 0.8,
            ..th.urgent
        })
}
