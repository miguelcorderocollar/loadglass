//! Remove: choose where. One row per place the record lives (a link in one
//! agent's folder, a skills-CLI install that every agent reading the folder
//! shares, an MCP entry in one config, a plugin), each with the method that
//! will be used. Places no command can change are listed, disabled, with
//! the reason. The chosen place goes through the usual dry run → confirm.

use super::{InventoryApp, Overlay, Tone, copy_root, r};
use crate::i18n::{t, tf};
use crate::manage::{self, AgentSwitch, ManageAction, ManageRequest};
use crate::model::{Kind, Record, client_label, remove_sentence};
use gpui::{
    AnyElement, ClickEvent, Context, Hsla, KeyDownEvent, SharedString, Window, div, prelude::*,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Place {
    /// The agents this place serves (removing it removes it for all).
    pub clients: Vec<String>,
    /// Where it is, shortened (`~/.claude/skills/grill-me`).
    pub location: String,
    /// How it would be removed, or why it cannot be here.
    pub method: String,
    /// `None`: listed for completeness, cannot be removed here.
    pub request: Option<ManageRequest>,
}

pub struct RemoveSheet {
    pub name: String,
    pub places: Vec<Place>,
    pub selected: usize,
    /// "Removing figma also removes 7 skills…", for plugins.
    pub effect: String,
}

impl InventoryApp {
    /// Every place the record lives, removable first.
    pub(super) fn remove_places(&self, rec: &Record) -> Vec<Place> {
        let (Some(inv), Some(snapshot)) = (&self.inventory, self.snapshot.as_deref()) else {
            return Vec::new();
        };
        let short = |p: &str| inv.short_path(p);
        let mut places = Vec::new();
        match rec.kind {
            Kind::Skill => {
                let unlinks = manage::unlink_sources(rec, snapshot);
                let name = manage::manage_name(rec).unwrap_or_else(|| rec.name.clone());
                for client in &unlinks {
                    let location = snapshot
                        .scan
                        .client_skill_dirs
                        .get(client)
                        .map(|dir| format!("{}/{name}", short(dir)))
                        .unwrap_or_default();
                    places.push(Place {
                        clients: vec![client.clone()],
                        location,
                        method: t("desktop.remove.unlink"),
                        request: manage::unlink_request(rec, snapshot, client),
                    });
                }
                let (readers, _) = inv.readers_of(rec);
                let rest: Vec<String> = readers
                    .into_iter()
                    .filter(|c| !unlinks.contains(c))
                    .collect();
                let folder = std::path::Path::new(&rec.path)
                    .parent()
                    .map(|p| short(&p.display().to_string()))
                    .unwrap_or_default();
                if manage::can_manage(rec) {
                    places.push(Place {
                        clients: rest,
                        location: folder,
                        method: t("desktop.remove.skillsCli"),
                        request: manage::request(rec, ManageAction::Remove),
                    });
                } else if !rest.is_empty() {
                    places.push(Place {
                        clients: rest,
                        location: copy_root(&folder),
                        method: tf("desktop.remove.cannot", &[&no_command_reason(rec)]),
                        request: None,
                    });
                }
            }
            Kind::Mcp => {
                let (request, method) = match manage::mcp_remove_request(rec, &self.cwd) {
                    Ok(request) => (
                        Some(request),
                        tf("desktop.remove.mcp", &[&client_label(&rec.client)]),
                    ),
                    Err(reason) => (None, tf("desktop.remove.cannot", &[&reason])),
                };
                places.push(Place {
                    clients: vec![rec.client.clone()],
                    location: short(&rec.path),
                    method,
                    request,
                });
            }
            Kind::Plugin => {
                let request = manage::plugin_request(rec, "remove");
                let method = if request.is_some() {
                    tf("desktop.remove.plugin", &[&client_label(&rec.client)])
                } else {
                    let reason = manage::plugin_steps(rec)
                        .map(|s| s.reason)
                        .unwrap_or_else(|| no_command_reason(rec));
                    tf("desktop.remove.cannot", &[&reason])
                };
                places.push(Place {
                    clients: vec![rec.client.clone()],
                    location: short(&rec.path),
                    method,
                    request,
                });
            }
            Kind::Catalog | Kind::Issue => {}
        }
        places.sort_by_key(|p| p.request.is_none());
        places
    }

    /// The agents of a place that could just turn it off instead (#83's
    /// per-agent switch): a reversible alternative to removing.
    fn turn_off_instead(&self, rec: &Record, place: &Place) -> Vec<String> {
        let Some(snapshot) = self.snapshot.as_deref() else {
            return Vec::new();
        };
        place
            .clients
            .iter()
            .filter(|c| manage::agent_switch(rec, snapshot, c) == Some(AgentSwitch::On))
            .cloned()
            .collect()
    }

    /// `D` or the menu's Remove…: the "remove from where" sheet. Nothing
    /// removable says why in a toast instead.
    pub(super) fn open_remove(&mut self, cx: &mut Context<Self>) {
        let Some(rec) = self.selected_record().cloned() else {
            return;
        };
        let places = self.remove_places(&rec);
        if !places.iter().any(|p| p.request.is_some()) {
            let reason = places
                .iter()
                .find(|p| p.request.is_none())
                .map(|p| p.method.clone())
                .unwrap_or_else(|| no_command_reason(&rec));
            return self.show_toast(reason, Tone::Bad, cx);
        }
        let effect = manage::plugin_remove_effect(&rec);
        self.overlay = Overlay::Remove(RemoveSheet {
            name: rec.name.clone(),
            places,
            selected: 0,
            effect,
        });
        cx.notify();
    }

    fn confirm_remove(&mut self, cx: &mut Context<Self>) {
        let Overlay::Remove(sheet) = &self.overlay else {
            return;
        };
        if let Some(request) = sheet
            .places
            .get(sheet.selected)
            .and_then(|p| p.request.clone())
        {
            self.start_manage(request, cx);
        }
    }

    pub(super) fn remove_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let key = event.keystroke.key.as_str();
        let typed = event.keystroke.key_char.clone().unwrap_or_default();
        let Overlay::Remove(sheet) = &mut self.overlay else {
            return false;
        };
        let enabled: Vec<usize> = sheet
            .places
            .iter()
            .enumerate()
            .filter(|(_, p)| p.request.is_some())
            .map(|(i, _)| i)
            .collect();
        let at = enabled
            .iter()
            .position(|i| *i == sheet.selected)
            .unwrap_or(0);
        match (key, typed.as_str()) {
            ("escape", _) | (_, "q") => self.close_overlay(window, cx),
            ("down", _) | (_, "j") | ("tab", _) => {
                sheet.selected = enabled[(at + 1) % enabled.len()];
            }
            ("up", _) | (_, "k") => {
                sheet.selected = enabled[(at + enabled.len() - 1) % enabled.len()];
            }
            ("enter", _) => self.confirm_remove(cx),
            _ => return false,
        }
        cx.notify();
        true
    }

    pub(super) fn remove_sheet(&self, cx: &mut Context<Self>) -> AnyElement {
        let th = self.theme;
        let Overlay::Remove(sheet) = &self.overlay else {
            return div().into_any_element();
        };
        let rec = self.selected_record().cloned();
        let mut col = div()
            .flex()
            .flex_col()
            .gap(r(8.))
            .text_size(r(12.5))
            .child(div().text_color(th.fg(0.7)).child(t("desktop.remove.lead")));
        for (i, place) in sheet.places.iter().enumerate() {
            let enabled = place.request.is_some();
            let selected = enabled && i == sheet.selected;
            let mut icons = div().flex().gap(r(6.)).flex_none().items_center();
            for client in &place.clients {
                icons = icons.child(self.agent_icon(
                    SharedString::from(format!("remove-{i}-{client}")),
                    client,
                    18.,
                    !enabled,
                    None,
                ));
            }
            let names = place
                .clients
                .iter()
                .map(|c| client_label(c))
                .collect::<Vec<_>>()
                .join(", ");
            let shared = enabled && place.clients.len() > 1;
            let instead = match (&rec, enabled) {
                (Some(rec), true) => self.turn_off_instead(rec, place),
                _ => Vec::new(),
            };
            col = col.child(
                div()
                    .id(SharedString::from(format!("remove-place-{i}")))
                    .flex()
                    .gap(r(12.))
                    .items_start()
                    .px(r(12.))
                    .py(r(10.))
                    .rounded(th.round(3.))
                    .border_1()
                    .border_color(if selected { th.urgent } else { th.fg(0.14) })
                    .when(selected, |d| {
                        d.bg(Hsla {
                            a: 0.08,
                            ..th.urgent
                        })
                    })
                    .when(enabled, |d| {
                        d.cursor_pointer()
                            .hover(|s| s.border_color(th.fg(0.45)))
                            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                                if let Overlay::Remove(sheet) = &mut this.overlay {
                                    sheet.selected = i;
                                }
                                cx.notify();
                            }))
                    })
                    .child(
                        // A radio mark: one place per run.
                        div()
                            .mt(r(2.))
                            .size(r(16.))
                            .flex_none()
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded_full()
                            .border_1()
                            .border_color(if selected {
                                th.urgent
                            } else {
                                th.fg(if enabled { 0.4 } else { 0.15 })
                            })
                            .when(selected, |d| {
                                d.child(div().size(r(8.)).rounded_full().bg(th.urgent))
                            }),
                    )
                    .child(icons)
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(r(3.))
                            .when(!enabled, |d| d.text_color(th.fg(0.5)))
                            .child(div().font_weight(th.strong).child(names))
                            .when(!place.location.is_empty(), |d| {
                                d.child(
                                    div()
                                        .font_family(th.mono)
                                        .text_size(r(11.5))
                                        .text_color(th.fg(0.6))
                                        .overflow_hidden()
                                        .text_ellipsis()
                                        .child(place.location.clone()),
                                )
                            })
                            .child(
                                div()
                                    .text_color(th.fg(if enabled { 0.75 } else { 0.5 }))
                                    .child(place.method.clone()),
                            )
                            .when(shared, |d| {
                                d.child(
                                    div()
                                        .text_color(th.warning)
                                        .child(t("desktop.remove.sameFolder")),
                                )
                            })
                            .children(instead.into_iter().map(|client| {
                                let record_id =
                                    rec.as_ref().map(|r| r.id.clone()).unwrap_or_default();
                                let agent = client.clone();
                                div()
                                    .id(SharedString::from(format!("instead-{i}-{client}")))
                                    .text_color(th.accent)
                                    .cursor_pointer()
                                    .hover(|s| s.underline())
                                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                                        this.switch_agent(&record_id, &agent, cx)
                                    }))
                                    .child(tf("desktop.remove.instead", &[&client_label(&client)]))
                                    .into_any_element()
                            })),
                    ),
            );
        }
        if !sheet.effect.is_empty() {
            col = col.child(
                div()
                    .flex()
                    .gap(r(8.))
                    .text_color(th.warning)
                    .child("⚠")
                    .child(sheet.effect.clone()),
            );
        }
        let can_run = sheet
            .places
            .get(sheet.selected)
            .is_some_and(|p| p.request.is_some());
        col.child(
            div()
                .flex()
                .justify_end()
                .gap(r(8.))
                .pt(r(8.))
                .child(
                    self.button(
                        "remove-cancel",
                        t("desktop.cancel"),
                        cx.listener(|this, _: &ClickEvent, window, cx| {
                            this.close_overlay(window, cx)
                        }),
                    )
                    .children(self.hint("Esc")),
                )
                .when(can_run, |d| {
                    d.child(
                        self.button(
                            "remove-review",
                            t("desktop.reviewPlan"),
                            cx.listener(|this, _: &ClickEvent, _, cx| this.confirm_remove(cx)),
                        )
                        .text_color(th.background)
                        .font_weight(th.strong)
                        .bg(th.urgent)
                        .border_color(th.urgent)
                        .children(self.hint("↵")),
                    )
                }),
        )
        .into_any_element()
    }
}

/// Why no command can remove it: the scan's own sentence ("Returns with
/// Omarchy", "In Cursor's settings"), or, when it says a person can remove
/// it, that Loadglass has no command for it.
fn no_command_reason(rec: &Record) -> String {
    match rec.can_remove.as_str() {
        "yes" | "" | "unknown" => t("desktop.remove.noCommand"),
        _ => remove_sentence(rec),
    }
}
