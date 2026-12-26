//! The inspector's `⋯` actions menu: every secondary action for the
//! selected record, in three groups (change · open · remove). Items appear
//! only when the snapshot says they apply; Remove is last, set apart and
//! red, and opens the "remove from where" sheet. `.` opens it from the
//! keyboard; ↑↓ / j k move, Enter runs, Esc closes.

use super::keymap::{self, Command};
use super::{InventoryApp, Overlay, PickerAction, r};
use crate::i18n::t;
use crate::manage::{self, ManageAction};
use crate::model::{Kind, Record};
use gpui::{
    AnyElement, ClickEvent, Context, Corner, Hsla, KeyDownEvent, Pixels, Point, SharedString,
    Window, anchored, deferred, div, point, prelude::*, px,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuAction {
    Update,
    AddTo,
    /// "Turn on or off for an agent…": the toggles sheet.
    Toggles,
    /// "Keep this copy…": the others link to the selected copy.
    Keep,
    HowTo,
    Disable,
    Enable,
    OpenFolder,
    OpenFile,
    CopyPath,
    CopyEndpoint,
    CopyFix,
    Remove,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MenuItem {
    pub action: MenuAction,
    pub label: String,
    /// 0 change, 1 open, 2 danger: a separator goes between groups.
    pub group: u8,
    pub key: Option<&'static str>,
}

pub struct Menu {
    pub record_id: String,
    pub items: Vec<MenuItem>,
    pub selected: usize,
    /// Where a right-click on a list row opened it (window coordinates);
    /// `None` when it hangs below the inspector's `⋯`.
    pub at: Option<Point<Pixels>>,
}

fn item(action: MenuAction, label: String, group: u8, command: Option<Command>) -> MenuItem {
    MenuItem {
        action,
        label,
        group,
        key: command.and_then(keymap::shown_for),
    }
}

/// What the menu offers for a record (pure; the snapshot decides).
pub fn items_for(
    rec: &Record,
    snapshot: Option<&inventory_core::InventorySnapshot>,
    has_remove_place: bool,
) -> Vec<MenuItem> {
    use MenuAction as A;
    let mut items = Vec::new();
    let has_path = !rec.path.is_empty();
    let is_dir = has_path && std::path::Path::new(&rec.path).is_dir();
    match rec.kind {
        Kind::Skill => {
            if manage::can_manage(rec) {
                items.push(item(
                    A::Update,
                    t("manage.update"),
                    0,
                    Some(Command::Update),
                ));
            }
            if snapshot.is_some_and(|s| !manage::link_targets(rec, s).is_empty()) {
                items.push(item(
                    A::AddTo,
                    t("desktop.menu.addTo"),
                    0,
                    Some(Command::Link),
                ));
            }
            let switchable =
                snapshot.is_some_and(|s| !manage::switchable_clients(rec, s).is_empty());
            if switchable {
                items.push(item(A::Toggles, t("desktop.menu.toggles"), 0, None));
            }
            if snapshot.is_some_and(|s| crate::dedupe::keep_selected(rec, s).is_some()) {
                items.push(item(
                    A::Keep,
                    t("desktop.menu.keep"),
                    0,
                    Some(Command::KeepCopy),
                ));
            }
            if !switchable && !rec.how.is_empty() {
                items.push(item(A::HowTo, t("desktop.menu.howOff"), 0, None));
            }
        }
        Kind::Mcp => {
            if snapshot.is_some_and(|s| !manage::switchable_clients(rec, s).is_empty()) {
                items.push(item(A::Toggles, t("desktop.menu.toggles"), 0, None));
            } else if !rec.how.is_empty() {
                items.push(item(A::HowTo, t("desktop.menu.howOff"), 0, None));
            }
        }
        Kind::Plugin => {
            let actions = manage::plugin_actions(rec);
            for verb in &actions {
                match *verb {
                    "disable" => items.push(item(
                        A::Disable,
                        t("manage.disable"),
                        0,
                        Some(Command::TogglePlugin),
                    )),
                    "enable" => items.push(item(
                        A::Enable,
                        t("manage.enable"),
                        0,
                        Some(Command::TogglePlugin),
                    )),
                    _ => {}
                }
            }
            if let Some(steps) = manage::plugin_steps(rec) {
                items.push(item(A::HowTo, format!("{}…", steps.title), 0, None));
            } else if actions.is_empty() && !rec.how.is_empty() {
                items.push(item(A::HowTo, t("desktop.menu.howOff"), 0, None));
            }
        }
        Kind::Automation | Kind::Catalog | Kind::Issue => {}
    }
    if has_path {
        match rec.kind {
            Kind::Mcp | Kind::Catalog | Kind::Issue => items.push(item(
                A::OpenFile,
                t(if rec.kind == Kind::Mcp {
                    "desktop.menu.openConfig"
                } else {
                    "desktop.openFile"
                }),
                1,
                Some(Command::OpenFile),
            )),
            _ => {
                items.push(item(
                    A::OpenFolder,
                    t("menu.openFolder"),
                    1,
                    Some(Command::OpenFolder),
                ));
                if !is_dir {
                    items.push(item(
                        A::OpenFile,
                        t("desktop.openFile"),
                        1,
                        Some(Command::OpenFile),
                    ));
                }
            }
        }
        items.push(item(
            A::CopyPath,
            t("menu.copyPath"),
            1,
            Some(Command::CopyPath),
        ));
    }
    if rec.kind == Kind::Mcp && !rec.endpoint.is_empty() {
        let key = if rec.transport == "stdio" {
            "desktop.menu.copyCommand"
        } else {
            "desktop.menu.copyUrl"
        };
        items.push(item(A::CopyEndpoint, t(key), 1, None));
    }
    if rec.kind == Kind::Issue && !rec.recovery.is_empty() {
        items.push(item(A::CopyFix, t("desktop.menu.copyFix"), 1, None));
    }
    if has_remove_place {
        items.push(item(
            A::Remove,
            t("manage.remove"),
            2,
            Some(Command::Remove),
        ));
    }
    items
}

impl InventoryApp {
    /// The `⋯` menu's items for the selected record.
    pub(super) fn menu_items(&self, rec: &Record) -> Vec<MenuItem> {
        let places = self.remove_places(rec);
        items_for(
            rec,
            self.snapshot.as_deref(),
            places.iter().any(|p| p.request.is_some()),
        )
    }

    /// `.` or a click on `⋯`: opens the menu (or closes it when open).
    pub(super) fn toggle_menu(&mut self, cx: &mut Context<Self>) {
        if matches!(self.overlay, Overlay::Actions(_)) {
            self.overlay = Overlay::None;
            cx.notify();
            return;
        }
        let Some(rec) = self.selected_record().cloned() else {
            return;
        };
        let items = self.menu_items(&rec);
        if items.is_empty() {
            return;
        }
        self.overlay = Overlay::Actions(Menu {
            record_id: rec.id.clone(),
            items,
            selected: 0,
            at: None,
        });
        cx.notify();
    }

    /// A right-click on list row `position`: selects it (so the inspector
    /// matches) and opens its actions menu at the pointer.
    pub(super) fn open_menu_at(
        &mut self,
        position: usize,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !matches!(
            self.overlay,
            Overlay::None | Overlay::Actions(_) | Overlay::Agent(_)
        ) {
            return;
        }
        window.focus(&self.focus);
        self.select(position, cx);
        self.overlay = Overlay::None;
        let Some(rec) = self.selected_record().cloned() else {
            return;
        };
        let items = self.menu_items(&rec);
        if !items.is_empty() {
            self.overlay = Overlay::Actions(Menu {
                record_id: rec.id.clone(),
                items,
                selected: 0,
                at: Some(at),
            });
        }
        cx.notify();
    }

    /// The menu opened by a right-click, drawn at the pointer.
    pub(super) fn pointer_menu(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let Overlay::Actions(Menu { at: Some(at), .. }) = &self.overlay else {
            return None;
        };
        Some(
            deferred(
                anchored()
                    .position(*at)
                    .snap_to_window_with_margin(px(8.))
                    .child(self.menu_panel(cx)),
            )
            .with_priority(2)
            .into_any_element(),
        )
    }

    pub(super) fn run_menu_action(
        &mut self,
        action: MenuAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.overlay = Overlay::None;
        window.focus(&self.focus);
        let Some(rec) = self.selected_record().cloned() else {
            return;
        };
        match action {
            MenuAction::Update => self.request_manage(ManageAction::Update, cx),
            MenuAction::AddTo => self.open_picker(PickerAction::Link, cx),
            MenuAction::Toggles => self.overlay = Overlay::Toggles(rec.id.clone()),
            MenuAction::Keep => self.keep_copy(None, cx),
            MenuAction::HowTo => self.overlay = Overlay::HowTo(rec.id.clone()),
            MenuAction::Disable => self.request_plugin_verb(&rec.id, "disable", cx),
            MenuAction::Enable => self.request_plugin_verb(&rec.id, "enable", cx),
            MenuAction::OpenFolder => self.open_path(false, cx),
            MenuAction::OpenFile => self.open_path(true, cx),
            MenuAction::CopyPath => self.copy_path(cx),
            MenuAction::CopyEndpoint => {
                let text = rec.endpoint.clone();
                self.copy_text(text, t("desktop.copied"), cx)
            }
            MenuAction::CopyFix => {
                let text = rec.recovery.clone();
                self.copy_text(text, t("desktop.copied"), cx)
            }
            MenuAction::Remove => self.open_remove(cx),
        }
        cx.notify();
    }

    /// Keys while the menu is open; true when handled.
    pub(super) fn menu_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let key = event.keystroke.key.as_str();
        let typed = event.keystroke.key_char.clone().unwrap_or_default();
        let Overlay::Actions(menu) = &mut self.overlay else {
            return false;
        };
        let n = menu.items.len();
        match (key, typed.as_str()) {
            ("escape", _) | (_, ".") => {
                self.overlay = Overlay::None;
            }
            ("down", _) | (_, "j") | ("tab", _) => menu.selected = (menu.selected + 1) % n,
            ("up", _) | (_, "k") => menu.selected = (menu.selected + n - 1) % n,
            ("home", _) => menu.selected = 0,
            ("end", _) => menu.selected = n - 1,
            ("enter", _) | ("space", _) => {
                let action = menu.items[menu.selected].action;
                self.run_menu_action(action, window, cx);
            }
            _ => return false,
        }
        cx.notify();
        true
    }

    /// The `⋯` button and, while open, its menu hanging below it.
    pub(super) fn menu_button(&self, rec: &Record, cx: &mut Context<Self>) -> AnyElement {
        let th = self.theme;
        let open =
            matches!(&self.overlay, Overlay::Actions(m) if m.record_id == rec.id && m.at.is_none());
        let mut button = div()
            .id("actions")
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .size(r(32.))
            .rounded(th.round(3.))
            .border_1()
            .border_color(if open { th.accent } else { th.fg(0.18) })
            .when(open, |d| d.bg(th.fg(0.07)))
            .text_size(r(16.))
            .text_color(th.fg(0.8))
            .cursor_pointer()
            .hover(|s| s.bg(th.fg(0.07)).border_color(th.fg(0.5)))
            .on_click(cx.listener(|this, event: &ClickEvent, _, cx| {
                // The press that closed the menu lands here too.
                if !this.reopens_dismissed("actions", event) {
                    this.toggle_menu(cx)
                }
            }))
            .child("⋯");
        if !open {
            let label = match self.hints() {
                true => format!("{}  .", t("desktop.actions")),
                false => t("desktop.actions"),
            };
            button = button.tooltip(super::widgets::tip(label, th));
        }
        div()
            .relative()
            .flex_none()
            .child(button)
            .when(open, |d| {
                d.child(
                    div().absolute().right_0().top(r(36.)).child(
                        deferred(
                            anchored()
                                .anchor(Corner::TopRight)
                                .offset(point(px(0.), px(0.)))
                                .snap_to_window_with_margin(px(8.))
                                .child(self.menu_panel(cx)),
                        )
                        .with_priority(2),
                    ),
                )
            })
            .into_any_element()
    }

    fn menu_panel(&self, cx: &mut Context<Self>) -> AnyElement {
        let th = self.theme;
        let Overlay::Actions(menu) = &self.overlay else {
            return div().into_any_element();
        };
        let mut panel = div()
            .id("actions-menu")
            .occlude()
            .min_w(r(220.))
            .py(r(5.))
            .flex()
            .flex_col()
            .bg(th.panel)
            .border_1()
            .border_color(th.fg(0.18))
            .rounded(th.round(4.))
            .shadow_lg()
            .font_family(th.ui)
            .text_size(r(13.))
            .on_mouse_down_out(cx.listener(|this, event: &gpui::MouseDownEvent, _, cx| {
                if matches!(this.overlay, Overlay::Actions(_)) {
                    this.dismiss_popover("actions".into(), event.position);
                    cx.notify();
                }
            }));
        let mut last_group = None;
        for (i, entry) in menu.items.iter().enumerate() {
            if last_group.is_some_and(|g| g != entry.group) {
                panel = panel.child(div().my(r(4.)).h(px(1.)).bg(th.fg(0.1)));
            }
            last_group = Some(entry.group);
            let danger = entry.action == MenuAction::Remove;
            let selected = i == menu.selected;
            let action = entry.action;
            let color = if danger { th.urgent } else { th.foreground };
            panel = panel.child(
                div()
                    .id(SharedString::from(format!("menu-{i}")))
                    .mx(r(5.))
                    .px(r(10.))
                    .h(r(30.))
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(r(18.))
                    .rounded(th.round(2.))
                    .text_color(color)
                    .when(danger, |d| d.font_weight(th.strong))
                    .when(selected, |d| {
                        d.bg(if danger {
                            Hsla {
                                a: 0.12,
                                ..th.urgent
                            }
                        } else {
                            th.selection
                        })
                    })
                    .cursor_pointer()
                    .hover(|s| s.bg(th.fg(0.06)))
                    .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                        this.run_menu_action(action, window, cx)
                    }))
                    .child(entry.label.clone())
                    .when_some(entry.key.filter(|_| self.hints()), |d, key| {
                        d.child(
                            div()
                                .font_family(th.mono)
                                .text_size(r(11.))
                                .text_color(th.fg(0.45))
                                .child(key),
                        )
                    }),
            );
        }
        panel.into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Owner;

    fn record(kind: Kind) -> Record {
        let mut rec = Record::new(kind, "id", "demo", None);
        rec.path = "/nonexistent/demo/SKILL.md".into();
        rec
    }

    fn actions(items: &[MenuItem]) -> Vec<MenuAction> {
        items.iter().map(|i| i.action).collect()
    }

    #[test]
    fn remove_is_last_and_alone() {
        let mut rec = record(Kind::Skill);
        rec.installer = "skills".into();
        rec.owner = Owner::Mine;
        let items = items_for(&rec, None, true);
        assert_eq!(items.last().map(|i| i.action), Some(MenuAction::Remove));
        assert_eq!(items.last().map(|i| i.group), Some(2));
        assert_eq!(items[0].action, MenuAction::Update);
        assert!(!actions(&items_for(&rec, None, false)).contains(&MenuAction::Remove));
    }

    #[test]
    fn per_kind_items() {
        let mut mcp = record(Kind::Mcp);
        mcp.endpoint = "npx demo".into();
        mcp.transport = "stdio".into();
        assert_eq!(
            actions(&items_for(&mcp, None, false)),
            vec![
                MenuAction::OpenFile,
                MenuAction::CopyPath,
                MenuAction::CopyEndpoint
            ]
        );
        let mut issue = record(Kind::Issue);
        issue.recovery = "run it".into();
        assert!(actions(&items_for(&issue, None, false)).contains(&MenuAction::CopyFix));
        let mut plugin = record(Kind::Plugin);
        plugin.owner = Owner::Mine;
        plugin.client = "claude".into();
        plugin.manage_actions = vec!["disable".into(), "remove".into()];
        let items = actions(&items_for(&plugin, None, true));
        assert_eq!(items[0], MenuAction::Disable);
        assert!(!items.contains(&MenuAction::Enable));
        assert!(!items.contains(&MenuAction::HowTo));
        let empty = Record::new(Kind::Catalog, "c", "c", None);
        assert!(items_for(&empty, None, false).is_empty());
    }
}
