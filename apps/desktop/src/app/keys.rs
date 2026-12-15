//! Keyboard dispatch: raw key events become [`Command`]s (see `keymap`), and
//! commands run against the window.

use super::*;

impl InventoryApp {
    /// → ← and Enter in the Plugins tab: open and close plugins like a
    /// tree. True when handled.
    fn plugin_tree_key(&mut self, key: &str, cx: &mut Context<Self>) -> bool {
        if self.filter.kind != Kind::Plugin {
            return false;
        }
        let Some(row) = self.rows.get(self.selected) else {
            return false;
        };
        let child = row.depth > 0;
        let open = !child
            && self
                .inventory
                .as_ref()
                .is_some_and(|inv| self.expanded_plugins.contains(&inv.records[row.index].id));
        match key {
            "right" if !child && !open => self.set_plugin_open(self.selected, Some(true), cx),
            "right" if !child => {
                if self
                    .rows
                    .get(self.selected + 1)
                    .is_some_and(|r| r.depth > 0)
                {
                    self.select(self.selected + 1, cx);
                }
            }
            "right" => {}
            "left" if child => {
                if let Some(parent) = self.parent_row(self.selected) {
                    self.set_plugin_open(parent, Some(false), cx);
                }
            }
            "left" => {
                if open {
                    self.set_plugin_open(self.selected, Some(false), cx);
                }
            }
            "enter" if !child => self.set_plugin_open(self.selected, None, cx),
            _ => return false,
        }
        true
    }

    pub(super) fn search_focused(&self, window: &Window, cx: &App) -> bool {
        self.search.focus_handle(cx).is_focused(window)
    }

    pub(super) fn on_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let keystroke = &event.keystroke;
        let key = keystroke.key.as_str();
        let mods = &keystroke.modifiers;
        let primary = mods.control || mods.platform;
        if let Some(command) = zoom::command_for(key, primary) {
            self.zoom_by(command, cx);
            cx.stop_propagation();
            return;
        }
        if primary && key == "q" {
            cx.quit();
            return;
        }
        if self.welcome.is_some() {
            if self.welcome_key(event, window, cx) {
                cx.stop_propagation();
            }
            return;
        }
        if matches!(self.overlay, Overlay::Agent(_)) {
            // The agent popover closes on any key; only Esc stops there,
            // every other key still does its usual job.
            self.overlay = Overlay::None;
            cx.notify();
            if key == "escape" {
                cx.stop_propagation();
                return;
            }
        }
        if !matches!(self.overlay, Overlay::None) {
            let scrolls = !matches!(self.overlay, Overlay::Form(_) | Overlay::Picker(_));
            if self.overlay_key(event, window, cx) || (scrolls && self.scroll_sheet(key, cx)) {
                cx.stop_propagation();
            }
            return;
        }
        if self.search_focused(window, cx) {
            match key {
                "escape" => {
                    if self.filter.query.is_empty() {
                        window.focus(&self.focus);
                    } else {
                        self.set_query("", cx);
                    }
                }
                "enter" | "down" | "up" | "tab" => {
                    window.focus(&self.focus);
                    self.remember_browse_state();
                    if key == "down" {
                        self.select(self.selected + 1, cx);
                    }
                }
                _ => return,
            }
            cx.stop_propagation();
            cx.notify();
            return;
        }
        if primary && key == "f" {
            window.focus(&self.search.focus_handle(cx));
            cx.notify();
            return;
        }
        if primary || mods.alt {
            return;
        }
        // Printable keys by the character typed ("D", "?", ","), others by
        // name; the table in `keymap.rs` (also the shortcuts list) decides.
        let typed = keystroke
            .key_char
            .as_deref()
            .filter(|c| c.chars().count() == 1 && *c != " ");
        let name = match typed.unwrap_or(key) {
            "tab" if mods.shift => "shift-tab",
            other => other,
        };
        // One column: Enter opens the selected record over the list.
        if name == "enter" && self.columns.single() && !self.detail_open {
            if self.selected_record().is_some() {
                self.detail_open = true;
            }
            cx.notify();
            return;
        }
        if self.plugin_tree_key(name, cx) {
            cx.notify();
            return;
        }
        let Some(command) = keymap::command_for(name) else {
            return;
        };
        self.run_command(command, window, cx);
        cx.notify();
    }

    fn run_command(&mut self, command: Command, window: &mut Window, cx: &mut Context<Self>) {
        match command {
            Command::Down => self.select(self.selected + 1, cx),
            Command::Up => self.select(self.selected.saturating_sub(1), cx),
            Command::PageDown => self.select(self.selected + 10, cx),
            Command::PageUp => self.select(self.selected.saturating_sub(10), cx),
            Command::First => self.select(0, cx),
            Command::Last => self.select(usize::MAX, cx),
            Command::NextKind => self.cycle_kind(1, cx),
            Command::PrevKind => self.cycle_kind(-1, cx),
            Command::NextOwner => self.cycle_owner(1, cx),
            Command::PrevOwner => self.cycle_owner(-1, cx),
            Command::Rescan => self.rescan(cx),
            Command::Search => window.focus(&self.search.focus_handle(cx)),
            Command::ClearFilters => self.clear_filters(cx),
            Command::ClearSearch => self.set_query("", cx),
            Command::CopyPath => self.copy_path(cx),
            Command::OpenFolder => self.open_path(false, cx),
            Command::OpenFile => self.open_path(true, cx),
            Command::JumpToPlugin => {
                if let Some(id) = self
                    .selected_record()
                    .and_then(|r| self.plugin_of(r))
                    .map(|p| p.id.clone())
                {
                    self.jump_to(&id, cx);
                }
            }
            Command::Actions => self.toggle_menu(cx),
            Command::Update => self.request_manage(ManageAction::Update, cx),
            Command::Remove => self.open_remove(cx),
            Command::TogglePlugin => self.request_plugin_toggle(cx),
            Command::Link => self.open_picker(PickerAction::Link, cx),
            Command::Unlink => self.open_picker(PickerAction::Unlink, cx),
            Command::KeepCopy => self.keep_copy(None, cx),
            Command::AddSkill => self.open_form(FormKind::InstallSkill, cx),
            Command::AddMcp => self.open_form(FormKind::AddMcp, cx),
            Command::Check => self.start_manage(manage::check_request(), cx),
            Command::UpdateAll => self.start_manage(manage::update_all_request(), cx),
            Command::Settings => self.open_settings(),
            Command::Shortcuts => self.open_shortcuts(false, cx),
            Command::Escape => {
                if self.columns.single() && self.detail_open {
                    self.detail_open = false;
                } else if self.job.is_some() && self.inventory.is_none() {
                    self.cancel_scan();
                } else if !self.filter.query.is_empty() || self.filter.client.is_some() {
                    self.clear_filters(cx);
                } else {
                    window.remove_window();
                }
            }
        }
    }
}
