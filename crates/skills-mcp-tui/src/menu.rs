//! `.` actions menu: every action the selected record offers, in one list,
//! grouped change · open · danger, each with the direct key that runs it.
//! The items come from the same manage keys the key handler routes, so the
//! menu cannot offer something the key would refuse. Pure state; drawing
//! lives in `ui.rs` and keys are routed from `main.rs`.

use crate::manage;
use crate::model::{Row, has_owner};

/// What an item does when chosen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MenuAction {
    /// Run the direct key, as if it had been pressed in the list.
    Key(char),
    /// Show the instruction for turning the record off by hand, and the
    /// file it applies to when known.
    HowTo { text: String, file: Option<String> },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum MenuGroup {
    Change,
    Open,
    Danger,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MenuItem {
    pub action: MenuAction,
    pub label: String,
    pub group: MenuGroup,
}

impl MenuItem {
    /// The direct key shown on the right, when there is one.
    pub fn key(&self) -> Option<char> {
        match self.action {
            MenuAction::Key(key) => Some(key),
            MenuAction::HowTo { .. } => None,
        }
    }
}

/// The instruction and the file to edit, both ready to show (`~` paths).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HowTo {
    pub text: String,
    pub file: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActionsMenu {
    pub title: String,
    pub items: Vec<MenuItem>,
    pub selected: usize,
    /// The "How to turn it off…" view, shown in place of the list.
    pub info: Option<HowTo>,
}

impl ActionsMenu {
    pub fn move_by(&mut self, delta: isize) {
        if self.items.is_empty() {
            return;
        }
        let last = self.items.len() as isize - 1;
        self.selected = (self.selected as isize + delta).clamp(0, last) as usize;
    }

    pub fn current(&self) -> Option<&MenuItem> {
        self.items.get(self.selected)
    }

    /// The item a direct key runs, when the menu lists it.
    pub fn by_key(&self, key: char) -> Option<&MenuItem> {
        self.items.iter().find(|item| item.key() == Some(key))
    }
}

/// Order of the manage keys, safe to destructive.
pub fn rank(key: &str) -> u8 {
    match key {
        "u" => 0,
        "L" => 1,
        "T" => 2,
        "S" => 3,
        "U" => 4,
        "D" => 5,
        _ => 6,
    }
}

/// Menu label of a manage key on `row`; `label` is the key's own short
/// text (`disable`, `enable` for a plugin's `T`).
fn manage_label(row: &Row, key: &str, label: &str) -> String {
    match key {
        "u" => "Update".into(),
        "L" => "Add to agent…".into(),
        "T" if row.kind == "plugin" => capitalize(label),
        "T" => "Turn on or off for an agent…".into(),
        "S" => "Keep this copy, link the others…".into(),
        "U" => "Unlink from agent…".into(),
        "D" => "Remove…".into(),
        _ => capitalize(label),
    }
}

fn group_of(key: &str) -> MenuGroup {
    match key {
        "U" | "D" => MenuGroup::Danger,
        _ => MenuGroup::Change,
    }
}

fn capitalize(text: &str) -> String {
    let mut chars = text.chars();
    chars.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(chars).collect()
    })
}

/// Items for `row`. `snapshot_keys` are the manage keys that need the
/// snapshot (`L`, `U`, …); `plugin` is the plugin it came with.
pub fn items(
    row: &Row,
    snapshot_keys: &[(&'static str, &'static str)],
    plugin: Option<&Row>,
) -> Vec<MenuItem> {
    let mut keys = manage::row_keys(row)
        .into_iter()
        .chain(snapshot_keys.iter().copied())
        .collect::<Vec<_>>();
    keys.sort_by_key(|(key, _)| rank(key));
    keys.dedup_by_key(|(key, _)| *key);
    let mut items = Vec::new();
    for (key, label) in &keys {
        let Some(char) = key.chars().next() else {
            continue;
        };
        items.push(MenuItem {
            action: MenuAction::Key(char),
            label: manage_label(row, key, label),
            group: group_of(key),
        });
    }
    // No command turns it off: the instruction moves here from the body.
    let switch = keys.iter().any(|(key, _)| *key == "T");
    if has_owner(&row.kind) && !switch {
        if let Some(control) = row.control.as_ref() {
            if let Some(how) = control.how.clone() {
                let file = control.config_path.clone().filter(|path| !path.is_empty());
                items.push(MenuItem {
                    action: MenuAction::HowTo { text: how, file },
                    label: "How to turn it off…".into(),
                    group: MenuGroup::Change,
                });
            }
        }
    }
    if let Some(plugin) = plugin {
        items.push(MenuItem {
            action: MenuAction::Key('p'),
            label: format!("Go to plugin {}", plugin.name),
            group: MenuGroup::Open,
        });
    }
    if !row.path.is_empty() {
        let open = match row.kind.as_str() {
            "mcp" => "Open config file",
            "plugin" | "skill" => "Open folder",
            _ => "Open file",
        };
        items.push(MenuItem {
            action: MenuAction::Key('e'),
            label: open.into(),
            group: MenuGroup::Open,
        });
        items.push(MenuItem {
            action: MenuAction::Key('y'),
            label: "Copy path".into(),
            group: MenuGroup::Open,
        });
    }
    items.sort_by_key(|item| item.group);
    items
}

#[cfg(test)]
mod tests {
    use super::*;
    use inventory_core::ControlRecord;

    fn skill(installer: Option<&str>, how: Option<&str>) -> Row {
        Row {
            kind: "skill".into(),
            name: "deploy".into(),
            path: "/home/u/.agents/skills/deploy/SKILL.md".into(),
            owner: "mine".into(),
            lock_scope: "global".into(),
            control: Some(ControlRecord {
                installed_by: "user".into(),
                group: None,
                linked_from: None,
                installer: installer.map(str::to_owned),
                state: "active".into(),
                enabled: None,
                can_disable: "no".into(),
                can_remove: "yes".into(),
                how: how.map(str::to_owned),
                config_path: None,
                plugin_id: None,
                disabled_for: None,
                manage_actions: Vec::new(),
                toggle_for: None,
            }),
            ..Row::default()
        }
    }

    fn keys(items: &[MenuItem]) -> Vec<Option<char>> {
        items.iter().map(MenuItem::key).collect()
    }

    #[test]
    fn groups_run_change_then_open_then_danger() {
        let row = skill(Some("skills"), None);
        let items = items(&row, &[("U", "unlink"), ("L", "link to client")], None);
        assert_eq!(
            keys(&items),
            [
                Some('u'),
                Some('L'),
                Some('e'),
                Some('y'),
                Some('U'),
                Some('D')
            ]
        );
        assert_eq!(items.last().map(|i| i.label.as_str()), Some("Remove…"));
        assert!(
            items
                .iter()
                .filter(|i| i.group == MenuGroup::Danger)
                .all(|i| matches!(i.key(), Some('U' | 'D')))
        );
    }

    #[test]
    fn how_to_appears_only_without_a_switch() {
        let row = skill(None, Some("Set enabled = false"));
        let items = items(&row, &[], None);
        assert!(items.iter().any(
            |i| matches!(&i.action, MenuAction::HowTo { text, .. } if text == "Set enabled = false")
        ));
        let items = super::items(&row, &[("T", "on/off per agent")], None);
        assert!(items.iter().all(|i| i.key().is_some()));
        assert!(
            items
                .iter()
                .any(|i| i.label == "Turn on or off for an agent…")
        );
    }

    #[test]
    fn plugin_link_and_moves() {
        let plugin = Row {
            kind: "plugin".into(),
            name: "github".into(),
            ..Row::default()
        };
        let row = skill(None, None);
        let mut menu = ActionsMenu {
            title: String::new(),
            items: items(&row, &[], Some(&plugin)),
            selected: 0,
            info: None,
        };
        assert_eq!(
            menu.current().map(|i| i.label.as_str()),
            Some("Go to plugin github")
        );
        menu.move_by(10);
        assert_eq!(menu.current().and_then(MenuItem::key), Some('y'));
        menu.move_by(-10);
        assert_eq!(menu.selected, 0);
        assert!(menu.by_key('e').is_some() && menu.by_key('D').is_none());
    }
}
