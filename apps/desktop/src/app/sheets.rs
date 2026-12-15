//! Small read-only sheets: "How to turn it off…" (the instruction no command
//! can carry out, with Copy), the copies of a skill, and the keyboard
//! shortcuts list built from the key table.

use super::keymap::{BINDINGS, Group};
use super::{InventoryApp, Overlay, r};
use crate::i18n::{t, tf, tn};
use crate::manage::{self, AgentSwitch};
use crate::model::{self, Record};
use gpui::{AnyElement, ClickEvent, Context, SharedString, Window, div, prelude::*};

impl InventoryApp {
    pub(super) fn record_by_id(&self, id: &str) -> Option<&Record> {
        self.inventory.as_ref()?.records.iter().find(|r| r.id == id)
    }

    pub(super) fn howto_title(&self, id: &str) -> String {
        let Some(rec) = self.record_by_id(id) else {
            return String::new();
        };
        match manage::plugin_steps(rec) {
            Some(steps) => steps.title,
            None => tf("desktop.how.title", &[&rec.name]),
        }
    }

    /// The instruction (or an agent's manual steps), with Copy.
    pub(super) fn howto_sheet(&self, id: &str, cx: &mut Context<Self>) -> AnyElement {
        let th = self.theme;
        let Some(rec) = self.record_by_id(id) else {
            return div().into_any_element();
        };
        if let Some(steps) = manage::plugin_steps(rec) {
            return self.steps_card(steps);
        }
        let how = rec.how.clone();
        let mut col = div().flex().flex_col().gap(r(10.)).text_size(r(13.));
        col = col.child(
            div()
                .line_height(r(20.))
                .child(self.prose_with_code(&rec.how, th.foreground)),
        );
        if !rec.config_path.is_empty() {
            let path = self.inventory.as_ref().map_or_else(
                || rec.config_path.clone(),
                |i| i.short_path(&rec.config_path),
            );
            col = col.child(
                div()
                    .flex()
                    .gap(r(10.))
                    .text_size(r(12.5))
                    .child(
                        div()
                            .text_color(th.fg(0.55))
                            .child(t("detail.controlledIn")),
                    )
                    .child(div().font_family(th.mono).child(path)),
            );
        }
        col.child(div().flex().pt(r(4.)).child(self.button(
            "copy-how",
            t("detail.copyInstruction"),
            cx.listener(move |this, _: &ClickEvent, _, cx| {
                this.copy_text(how.clone(), t("action.copiedInstruction"), cx)
            }),
        )))
        .into_any_element()
    }

    pub(super) fn copies_title(&self, id: &str) -> String {
        let Some(rec) = self.record_by_id(id) else {
            return String::new();
        };
        tf("desktop.copies.title", &[&rec.name])
    }

    /// Every location: copies with their own content, or one folder and the
    /// links that reach it (source first, links indented).
    pub(super) fn copies_sheet(&self, id: &str, cx: &mut Context<Self>) -> AnyElement {
        let th = self.theme;
        let (Some(inv), Some(rec)) = (&self.inventory, self.record_by_id(id)) else {
            return div().into_any_element();
        };
        let n = rec.locations.len();
        // Separate copies (same content or not) versus one folder and the
        // links that reach it.
        let copies = rec.copy_count > 1;
        let heading = if copies {
            tn("detail.section.copies", n, &[])
        } else {
            tn("detail.section.linked", n.saturating_sub(1), &[])
        };
        let mut col = div()
            .flex()
            .flex_col()
            .gap(r(4.))
            .text_size(r(12.5))
            .child(div().pb(r(6.)).text_color(th.fg(0.55)).child(heading));
        let linked = n > 1 && !copies;
        let keepable = self.keepable(rec);
        let cursor = keepable
            .get(self.sheet_cursor.min(keepable.len().saturating_sub(1)))
            .cloned();
        for location in ordered_locations(rec) {
            let indent = location.is_symlink && linked;
            // This copy can become the one the others link to (dry run
            // first).
            let keep = keepable.contains(&location.id);
            let focused = keep && cursor.as_deref() == Some(location.id.as_str());
            let location_id = location.id.clone();
            col = col.child(
                div()
                    .flex()
                    .gap(r(10.))
                    .py(r(3.))
                    .px(r(6.))
                    .rounded(th.round(2.))
                    .when(focused, |d| d.bg(th.selection))
                    .when(indent, |d| d.pl(r(20.)))
                    .child(
                        div()
                            .min_w_0()
                            .font_family(th.mono)
                            .text_color(th.fg(0.85))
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
                        d.child(div().flex_1()).child(
                            div()
                                .id(SharedString::from(format!("keep-{}", location.id)))
                                .flex_none()
                                .text_color(th.accent)
                                .cursor_pointer()
                                .hover(|s| s.underline())
                                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                                    this.keep_copy(Some(&location_id), cx)
                                }))
                                .child(t("detail.keepThisCopy")),
                        )
                    }),
            );
        }
        if copies {
            // Same strings as the plugin's inspector (shared catalogs).
            let (key, color) = if rec.drift == "none" {
                ("detail.copiesSame", th.fg(0.6))
            } else {
                ("detail.copiesDiffer", th.warning)
            };
            col = col.child(
                div()
                    .pt(r(8.))
                    .text_color(color)
                    .child(tn(key, rec.copy_count, &[])),
            );
        }
        col.into_any_element()
    }

    /// Settings → Keyboard shortcuts / `?`: the key table, grouped.
    pub(super) fn shortcuts_sheet(&self) -> AnyElement {
        let th = self.theme;
        let mut col = div().flex().flex_col().gap(r(2.)).text_size(r(12.5));
        for group in Group::ALL {
            col = col.child(
                div()
                    .pt(r(if group == Group::Browse { 0. } else { 12. }))
                    .pb(r(4.))
                    .text_size(r(11.5))
                    .font_weight(th.strong)
                    .text_color(th.fg(0.55))
                    .child(t(group.label_key())),
            );
            for binding in BINDINGS.iter().filter(|b| b.group == group) {
                col = col.child(
                    div()
                        .flex()
                        .gap(r(14.))
                        .py(r(3.))
                        .child(
                            div()
                                .w(r(170.))
                                .flex_none()
                                .font_family(th.mono)
                                .text_size(r(12.))
                                .text_color(th.accent)
                                .child(binding.shown),
                        )
                        .child(div().flex_1().min_w_0().child(t(binding.label))),
                );
            }
        }
        col.child(
            div()
                .pt(r(14.))
                .text_size(r(11.5))
                .text_color(th.fg(0.5))
                .child(t("desktop.shortcuts.lead")),
        )
        .into_any_element()
    }

    /// `?` from the main view, or the Settings button (Esc then returns
    /// to Settings).
    pub(super) fn open_shortcuts(&mut self, from_settings: bool, cx: &mut Context<Self>) {
        self.overlay = Overlay::Shortcuts { from_settings };
        cx.notify();
    }

    pub(super) fn toggles_title(&self, id: &str) -> String {
        self.record_by_id(id)
            .map(|rec| tf("desktop.toggles.title", &[&rec.name]))
            .unwrap_or_default()
    }

    /// One row per agent with a switch for this record: icon, name, and an
    /// on/off switch. A flip goes through the usual dry run → confirm.
    pub(super) fn toggles_sheet(&self, id: &str, cx: &mut Context<Self>) -> AnyElement {
        let th = self.theme;
        let (Some(rec), Some(snapshot)) = (self.record_by_id(id), self.snapshot.as_deref()) else {
            return div().into_any_element();
        };
        let mut col = div().flex().flex_col().gap(r(4.)).text_size(r(13.)).child(
            div()
                .pb(r(6.))
                .text_size(r(12.5))
                .text_color(th.fg(0.65))
                .child(t("desktop.toggles.lead")),
        );
        let rows = manage::switchable_clients(rec, snapshot);
        let cursor = self.sheet_cursor.min(rows.len().saturating_sub(1));
        for (i, (client, state)) in rows.into_iter().enumerate() {
            let on = state == AgentSwitch::On;
            let (record_id, agent) = (rec.id.clone(), client.clone());
            col = col.child(
                div()
                    .flex()
                    .items_center()
                    .gap(r(10.))
                    .py(r(6.))
                    .px(r(8.))
                    .rounded(th.round(3.))
                    .when(i == cursor, |d| d.bg(th.selection))
                    .child(self.logo(&client, 20.))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(super::widgets::agent_name(&client)),
                    )
                    .child(
                        self.switch(SharedString::from(format!("toggle-{client}")), on)
                            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                                this.switch_agent(&record_id, &agent, cx)
                            })),
                    ),
            );
        }
        col.into_any_element()
    }

    /// Location ids of a record that "Keep this one" can act on, in the
    /// order the copies sheet lists them.
    fn keepable(&self, rec: &Record) -> Vec<String> {
        let Some(snapshot) = self.snapshot.as_deref() else {
            return Vec::new();
        };
        ordered_locations(rec)
            .into_iter()
            .filter(|l| crate::dedupe::can_keep(rec, l, snapshot))
            .map(|l| l.id.clone())
            .collect()
    }

    /// Moves a sheet's row cursor by `step` over `n` rows, wrapping.
    fn step_cursor(&mut self, n: usize, step: isize) {
        if n > 0 {
            let at = self.sheet_cursor.min(n - 1) as isize;
            self.sheet_cursor = (at + step).rem_euclid(n as isize) as usize;
        }
    }

    /// The toggles sheet: ↑↓ picks an agent, Space/Enter flips it.
    pub(super) fn toggles_key(
        &mut self,
        id: &str,
        key: &str,
        typed: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let rows: Vec<String> = match (self.record_by_id(id), self.snapshot.as_deref()) {
            (Some(rec), Some(snapshot)) => manage::switchable_clients(rec, snapshot)
                .into_iter()
                .map(|(client, _)| client)
                .collect(),
            _ => Vec::new(),
        };
        match (key, typed) {
            ("escape", _) | (_, "q") => self.close_overlay(window, cx),
            ("down", _) | (_, "j") | ("tab", _) => self.step_cursor(rows.len(), 1),
            ("up", _) | (_, "k") => self.step_cursor(rows.len(), -1),
            ("enter", _) | ("space", _) => {
                let Some(client) = rows.get(self.sheet_cursor.min(rows.len().saturating_sub(1)))
                else {
                    self.close_overlay(window, cx);
                    return true;
                };
                let client = client.clone();
                self.switch_agent(id, &client, cx);
            }
            _ => return false,
        }
        cx.notify();
        true
    }

    /// The copies sheet: ↑↓ picks a copy that can be kept, Space/Enter
    /// keeps it (dry run first). With none, Enter closes.
    pub(super) fn copies_key(
        &mut self,
        id: &str,
        key: &str,
        typed: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let keepable = self
            .record_by_id(id)
            .map(|rec| self.keepable(rec))
            .unwrap_or_default();
        match (key, typed) {
            ("escape", _) | (_, "q") => self.close_overlay(window, cx),
            ("down", _) | (_, "j") | ("tab", _) if !keepable.is_empty() => {
                self.step_cursor(keepable.len(), 1)
            }
            ("up", _) | (_, "k") if !keepable.is_empty() => self.step_cursor(keepable.len(), -1),
            ("enter", _) | ("space", _) => {
                match keepable.get(self.sheet_cursor.min(keepable.len().saturating_sub(1))) {
                    Some(location) => {
                        let location = location.clone();
                        self.keep_copy(Some(&location), cx);
                    }
                    None if key == "enter" => self.close_overlay(window, cx),
                    None => return false,
                }
            }
            _ => return false,
        }
        cx.notify();
        true
    }
}

/// Source folders first, then the links that reach them.
fn ordered_locations(rec: &Record) -> Vec<&model::Location> {
    let mut ordered: Vec<&model::Location> = rec.locations.iter().collect();
    ordered.sort_by_key(|l| l.is_symlink);
    ordered
}
