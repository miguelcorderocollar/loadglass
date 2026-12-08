//! Settings → "Agents shown" (ADR-021): hide agents you have installed but
//! do not use. The preference is the shared Loadglass config
//! (`~/.config/loadglass/config.toml`), read and written through
//! `inventory_core`, so the CLI, the TUI, and the Omarchy plugin hide the
//! same agents. A change rescans, with the usual progress.
//!
//! Kept in its own file so the Settings sheet only gains one line.

use super::super::{InventoryApp, Tone, r};
use crate::i18n::{t, tf};
use gpui::{AnyElement, ClickEvent, Context, FontWeight, div, prelude::*};

impl InventoryApp {
    /// Installed agents (and hidden ones); a chip per agent, ✓ while shown.
    pub(super) fn agents_row(&self, cx: &mut Context<Self>) -> AnyElement {
        let th = self.theme;
        let (installed, hidden) = self.inventory.as_ref().map_or_else(
            || (Vec::new(), Vec::new()),
            |inv| (inv.clients.clone(), inv.hidden.clone()),
        );
        let hidden_saved = inventory_core::load_hidden_clients()
            .map(|(_, set)| set)
            .unwrap_or_default();
        let mut agents: Vec<(&str, &str, bool)> = inventory_core::AGENTS
            .iter()
            .map(|(id, name)| {
                let id: &str = id;
                let detected = installed.iter().any(|c| c == id) || hidden.iter().any(|c| c == id);
                (id, *name, detected)
            })
            .collect();
        agents.sort_by(|a, b| {
            b.2.cmp(&a.2)
                .then_with(|| a.1.to_lowercase().cmp(&b.1.to_lowercase()))
        });

        let mut col = div().flex().flex_col().gap(r(6.));
        let group = |items: Vec<(&str, &str, bool)>, col: gpui::Div| {
            let mut flow = div().flex().flex_wrap().gap(r(6.));
            for (id, name, _) in items {
                let shown = !hidden_saved.contains(id);
                let agent = id.to_owned();
                flow = flow.child(
                    div()
                        .id(gpui::SharedString::from(format!("agent-{id}")))
                        .flex()
                        .items_center()
                        .gap(r(6.))
                        .h(r(26.))
                        .px(r(9.))
                        .rounded(r(2.))
                        .border_1()
                        .border_color(if shown { th.fg(0.5) } else { th.fg(0.18) })
                        .when(shown, |d| d.bg(th.surface).font_weight(FontWeight::BOLD))
                        .text_size(r(12.5))
                        .text_color(th.fg(if shown { 1.0 } else { 0.5 }))
                        .cursor_pointer()
                        .hover(|s| s.border_color(th.fg(0.6)))
                        .child(
                            div()
                                .opacity(if shown { 1.0 } else { 0.45 })
                                .child(self.logo(id, 14.)),
                        )
                        .child(if shown {
                            format!("✓ {name}")
                        } else {
                            name.to_owned()
                        })
                        .when(!shown, |d| d.line_through())
                        .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                            this.set_agent_hidden(&agent, shown, cx)
                        })),
                );
            }
            col.child(flow)
        };
        // Only agents installed here, plus any still hidden so it can be
        // shown again: an agent that is not installed has nothing to hide.
        let listed: Vec<_> = agents
            .into_iter()
            .filter(|a| a.2 || hidden_saved.contains(a.0))
            .collect();
        col = group(listed, col);
        // Visible motion while the rescan that applies a change runs.
        let status = if self.job.is_some() {
            div()
                .flex()
                .gap(r(6.))
                .child(div().text_color(th.accent).child(self.spinner()))
                .child(t("settings.agentsSaving"))
        } else {
            div().child(t("settings.agentsHint"))
        };
        let mut hint = div()
            .flex()
            .flex_col()
            .gap(r(6.))
            .text_size(r(11.5))
            .text_color(th.fg(0.5))
            .child(status);
        if !hidden_saved.is_empty() {
            hint = hint.child(
                div().flex().child(
                    self.chip("agents-show-all", t("settings.agentsShowAll"), false, false)
                        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                            let result = inventory_core::show_all_clients().map(|_| ());
                            this.after_agents_change(result, cx);
                        })),
                ),
            );
        }
        self.setting_row(
            t("settings.agents"),
            None,
            col.child(hint).into_any_element(),
        )
    }

    fn set_agent_hidden(&mut self, id: &str, hide: bool, cx: &mut Context<Self>) {
        let result = inventory_core::set_clients_hidden(&[id.to_owned()], hide).map(|_| ());
        self.after_agents_change(result, cx);
    }

    /// Hidden agents are applied at scan time, so a saved change rescans;
    /// a failure says why and what to do.
    fn after_agents_change(&mut self, result: Result<(), String>, cx: &mut Context<Self>) {
        match result {
            Ok(()) => self.rescan(cx),
            Err(error) => self.show_toast(tf("settings.agentsFailed", &[&error]), Tone::Bad, cx),
        }
        cx.notify();
    }
}
