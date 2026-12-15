//! The window's key table. `on_key` dispatches through [`command_for`], and
//! Settings → Keyboard shortcuts lists [`BINDINGS`], so the list can never
//! drift from what the keys do.

/// What a key does in the main view (sheets have their own keys).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    Down,
    Up,
    PageDown,
    PageUp,
    First,
    Last,
    NextKind,
    PrevKind,
    NextOwner,
    PrevOwner,
    OpenFolder,
    OpenFile,
    CopyPath,
    JumpToPlugin,
    Search,
    ClearFilters,
    ClearSearch,
    Actions,
    AddSkill,
    AddMcp,
    Update,
    Remove,
    TogglePlugin,
    Link,
    Unlink,
    KeepCopy,
    Check,
    UpdateAll,
    Rescan,
    Settings,
    Shortcuts,
    Escape,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Group {
    Browse,
    Filter,
    Act,
    Window,
}

impl Group {
    pub const ALL: [Group; 4] = [Group::Browse, Group::Filter, Group::Act, Group::Window];

    pub fn label_key(self) -> &'static str {
        match self {
            Group::Browse => "desktop.keys.browse",
            Group::Filter => "desktop.keys.filter",
            Group::Act => "desktop.keys.act",
            Group::Window => "desktop.keys.window",
        }
    }
}

pub struct Binding {
    /// Key names `on_key` matches: the typed character for printable keys
    /// ("D", "?", ","), else GPUI's key name ("down", "enter"), with
    /// `shift-tab` for Shift+Tab. Empty for keys handled before the table
    /// (zoom, quit, Ctrl+F), which are listed for reference only.
    pub keys: &'static [&'static str],
    /// How the shortcuts list writes the keys.
    pub shown: &'static str,
    pub command: Option<Command>,
    pub group: Group,
    /// What it does (a catalog key).
    pub label: &'static str,
}

const fn bind(
    keys: &'static [&'static str],
    shown: &'static str,
    command: Command,
    group: Group,
    label: &'static str,
) -> Binding {
    Binding {
        keys,
        shown,
        command: Some(command),
        group,
        label,
    }
}

const fn listed(shown: &'static str, group: Group, label: &'static str) -> Binding {
    Binding {
        keys: &[],
        shown,
        command: None,
        group,
        label,
    }
}

use Command as C;
use Group as G;

pub const BINDINGS: &[Binding] = &[
    bind(
        &["j", "down"],
        "j  ↓",
        C::Down,
        G::Browse,
        "desktop.key.down",
    ),
    bind(&["k", "up"], "k  ↑", C::Up, G::Browse, "desktop.key.up"),
    bind(
        &["pagedown"],
        "PgDn",
        C::PageDown,
        G::Browse,
        "desktop.key.pageDown",
    ),
    bind(
        &["pageup"],
        "PgUp",
        C::PageUp,
        G::Browse,
        "desktop.key.pageUp",
    ),
    bind(
        &["g", "home"],
        "g  Home",
        C::First,
        G::Browse,
        "desktop.key.first",
    ),
    bind(
        &["G", "end"],
        "G  End",
        C::Last,
        G::Browse,
        "desktop.key.last",
    ),
    bind(
        &["l", "right", "tab"],
        "l  →  Tab",
        C::NextKind,
        G::Browse,
        "desktop.key.nextKind",
    ),
    bind(
        &["h", "left", "shift-tab"],
        "h  ←  Shift+Tab",
        C::PrevKind,
        G::Browse,
        "desktop.key.prevKind",
    ),
    bind(
        &["o", "i"],
        "o",
        C::NextOwner,
        G::Browse,
        "desktop.key.nextOwner",
    ),
    bind(
        &["O", "I"],
        "O",
        C::PrevOwner,
        G::Browse,
        "desktop.key.prevOwner",
    ),
    bind(
        &["e", "enter"],
        "e  Enter",
        C::OpenFolder,
        G::Browse,
        "menu.openFolder",
    ),
    bind(&["E"], "E", C::OpenFile, G::Browse, "desktop.openFile"),
    bind(&["y"], "y", C::CopyPath, G::Browse, "menu.copyPath"),
    listed("→  Enter", G::Browse, "desktop.key.expandPlugin"),
    // The skill reader's keys (`reader_pane.rs`).
    listed("Space", G::Browse, "desktop.key.read"),
    listed("t", G::Browse, "desktop.key.readerTree"),
    listed("[  ]", G::Browse, "desktop.key.readerFiles"),
    listed("m", G::Browse, "desktop.key.readerSource"),
    // Esc steps back out of a plugin's contents (see Esc below).
    bind(
        &["p"],
        "p",
        C::JumpToPlugin,
        G::Browse,
        "desktop.key.plugin",
    ),
    bind(
        &["/"],
        "/  Ctrl+F",
        C::Search,
        G::Filter,
        "desktop.key.search",
    ),
    bind(
        &["x", "X"],
        "x",
        C::ClearFilters,
        G::Filter,
        "desktop.key.clear",
    ),
    bind(
        &["C"],
        "C",
        C::ClearSearch,
        G::Filter,
        "desktop.key.clearSearch",
    ),
    bind(&["."], ".", C::Actions, G::Act, "desktop.key.actions"),
    bind(&["a"], "a", C::AddSkill, G::Act, "desktop.key.addSkill"),
    bind(&["M"], "M", C::AddMcp, G::Act, "desktop.key.addMcp"),
    bind(&["u"], "u", C::Update, G::Act, "manage.update"),
    bind(&["D"], "D", C::Remove, G::Act, "manage.remove"),
    bind(
        &["T"],
        "T",
        C::TogglePlugin,
        G::Act,
        "desktop.key.togglePlugin",
    ),
    bind(&["L"], "L", C::Link, G::Act, "desktop.menu.addTo"),
    bind(&["U"], "U", C::Unlink, G::Act, "desktop.key.unlink"),
    bind(&["S"], "S", C::KeepCopy, G::Act, "desktop.menu.keep"),
    bind(&["K"], "K", C::Check, G::Act, "add.checkUpdates"),
    bind(&["A"], "A", C::UpdateAll, G::Act, "add.updateAll"),
    bind(&["r", "R"], "r", C::Rescan, G::Window, "header.rescan"),
    bind(&[","], ",", C::Settings, G::Window, "settings.title"),
    bind(
        &["?"],
        "?",
        C::Shortcuts,
        G::Window,
        "desktop.shortcuts.title",
    ),
    listed("Ctrl+=  Ctrl+−  Ctrl+0", G::Window, "desktop.key.zoom"),
    bind(
        &["escape"],
        "Esc",
        C::Escape,
        G::Window,
        "desktop.key.escape",
    ),
    listed("Ctrl+Q", G::Window, "desktop.key.quit"),
];

/// The command bound to a key name (see [`Binding::keys`]).
pub fn command_for(name: &str) -> Option<Command> {
    BINDINGS
        .iter()
        .find(|b| b.keys.contains(&name))
        .and_then(|b| b.command)
}

/// The keys shown for a command (for hints on menu items).
pub fn shown_for(command: Command) -> Option<&'static str> {
    BINDINGS
        .iter()
        .find(|b| b.command == Some(command))
        .map(|b| b.shown)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_key_maps_to_one_command() {
        let mut seen = std::collections::BTreeSet::new();
        for binding in BINDINGS {
            for key in binding.keys {
                assert!(seen.insert(*key), "{key} is bound twice");
            }
            assert_eq!(binding.command.is_some(), !binding.keys.is_empty());
        }
        assert_eq!(command_for("j"), Some(Command::Down));
        assert_eq!(command_for("shift-tab"), Some(Command::PrevKind));
        assert_eq!(command_for("."), Some(Command::Actions));
        assert_eq!(command_for("?"), Some(Command::Shortcuts));
        assert_eq!(command_for("q"), None);
    }

    #[test]
    fn every_group_is_listed() {
        for group in Group::ALL {
            assert!(BINDINGS.iter().any(|b| b.group == group));
        }
    }
}
