//! Settings → "Agents shown" (ADR-021): hide agents you have installed but
//! do not use. The preference is the shared Loadglass config
//! (`~/.config/loadglass/config.toml`), read and written through
//! `inventory_core`, so the CLI, the TUI, and the Omarchy plugin hide the
//! same agents. A change rescans, with the usual progress.
//!
//! Kept in its own file so the Settings sheet only gains one line.

use super::super::{InventoryApp, Overlay, Tone, r};
use crate::i18n::{t, tf};
use gpui::{AnyElement, ClickEvent, Context, SharedString, div, prelude::*};
use std::collections::BTreeSet;

/// The saved preference as last read (never read during render), and
/// whether a save is waiting for its rescan.
#[derive(Default)]
pub struct AgentsState {
    /// The hidden agents, or why the config could not be read.
    hidden: Option<Result<BTreeSet<String>, String>>,
    /// A save happened; its rescan has not finished yet.
    saving: bool,
    /// A save happened while another scan ran: rescan once that one ends.
    rescan_queued: bool,
}

impl InventoryApp {
    /// Opens Settings, reading the hidden agents once.
    pub(in crate::app) fn open_settings(&mut self) {
        self.overlay = Overlay::Settings;
        self.reload_agents();
    }

    fn reload_agents(&mut self) {
        self.agents.hidden = Some(inventory_core::load_hidden_clients().map(|(_, set)| set));
    }

    /// Called when any scan ends: run a rescan a save queued, else the save
    /// is applied.
    pub(in crate::app) fn agents_scan_finished(&mut self, cx: &mut Context<Self>) {
        if self.agents.rescan_queued {
            self.agents.rescan_queued = false;
            self.rescan(cx);
        } else {
            self.agents.saving = false;
        }
    }

    /// Installed agents (and hidden ones); a chip per agent, ✓ while shown.
    pub(super) fn agents_row(&self, cx: &mut Context<Self>) -> AnyElement {
        let th = self.theme;
        let hidden_saved = match &self.agents.hidden {
            Some(Ok(set)) => set.clone(),
            Some(Err(error)) => {
                // A broken config: say so instead of showing every chip as
                // "shown".
                let body = div()
                    .flex()
                    .flex_col()
                    .gap(r(6.))
                    .text_size(r(11.5))
                    .child(
                        div()
                            .text_color(th.urgent)
                            .child(tf("settings.agentsFailed", &[error])),
                    )
                    .child(
                        div().flex().child(
                            self.chip("agents-reset", t("settings.agentsShowAll"), false, false)
                                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                                    let result = inventory_core::show_all_clients().map(|_| ());
                                    this.after_agents_change(result, cx);
                                })),
                        ),
                    );
                return self.setting_row(t("settings.agents"), None, body.into_any_element());
            }
            None => BTreeSet::new(),
        };
        let (installed, hidden) = self.inventory.as_ref().map_or_else(
            || (Vec::new(), Vec::new()),
            |inv| (inv.clients.clone(), inv.hidden.clone()),
        );
        // Only agents installed here, plus any still hidden so it can be
        // shown again: an agent that is not installed has nothing to hide.
        let mut agents: Vec<(&str, &str)> = inventory_core::AGENTS
            .iter()
            .map(|agent| (agent.id, agent.label))
            .filter(|(id, _)| {
                installed.iter().any(|c| c == id)
                    || hidden.iter().any(|c| c == id)
                    || hidden_saved.contains(*id)
            })
            .collect();
        agents.sort_by_key(|(_, name)| name.to_lowercase());

        let mut flow = div().flex().flex_wrap().gap(r(6.));
        for (id, name) in agents {
            let shown = !hidden_saved.contains(id);
            let agent = id.to_owned();
            flow = flow.child(
                // Same shape as the theme chips: mark first, then the name.
                self.chip(
                    SharedString::from(format!("agent-{id}")),
                    String::new(),
                    shown,
                    false,
                )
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
                .when(!shown, |d| d.line_through().text_color(th.fg(0.5)))
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    this.set_agent_hidden(&agent, shown, cx)
                })),
            );
        }
        // Visible motion while the rescan that applies a save runs.
        let status = if self.agents.saving {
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
        let body = div().flex().flex_col().gap(r(6.)).child(flow).child(hint);
        self.setting_row(t("settings.agents"), None, body.into_any_element())
    }

    fn set_agent_hidden(&mut self, id: &str, hide: bool, cx: &mut Context<Self>) {
        let result = inventory_core::set_clients_hidden(&[id.to_owned()], hide).map(|_| ());
        self.after_agents_change(result, cx);
    }

    /// Hidden agents are applied at scan time, so a saved change rescans
    /// (after the running scan, if one is running); a failure says why.
    fn after_agents_change(&mut self, result: Result<(), String>, cx: &mut Context<Self>) {
        self.reload_agents();
        match result {
            Ok(()) => {
                self.agents.saving = true;
                if self.job.is_some() {
                    self.agents.rescan_queued = true;
                } else {
                    self.rescan(cx);
                }
            }
            Err(error) => self.show_toast(tf("settings.agentsFailed", &[&error]), Tone::Bad, cx),
        }
        cx.notify();
    }
}
