//! Overlay state for manage actions that need input: a single-choice client
//! picker (`L` link, `U` unlink, `T` per-agent on/off) and a form with text fields and a client
//! multi-select (`a` install skill, `M` add MCP server). Pure state; drawing
//! lives in `ui.rs` and keys are routed from `main.rs`.

use crate::manage::{self, ManageRequest};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PickerAction {
    /// `manage link SKILL --to <choice>`, built from the row it was opened on.
    Link,
    /// `manage unlink SKILL --from <choice>`.
    Unlink,
    /// `manage skills|mcp disable|enable NAME --client <choice>`.
    Toggle,
    /// `D` on a skill: one of `manage::remove_places`.
    Remove,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Picker {
    pub action: PickerAction,
    pub title: String,
    pub hint: String,
    pub options: Vec<String>,
    /// Entry text per option; empty shows `<client label>  <client id>`.
    pub labels: Vec<String>,
    pub selected: usize,
    /// Id of the row the picker was opened on.
    pub row_id: String,
}

impl Picker {
    pub fn move_by(&mut self, delta: isize) {
        if self.options.is_empty() {
            return;
        }
        let last = self.options.len() as isize - 1;
        self.selected = (self.selected as isize + delta).clamp(0, last) as usize;
    }

    pub fn choice(&self) -> Option<&str> {
        self.options.get(self.selected).map(String::as_str)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FormKind {
    InstallSkill,
    AddMcp,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Field {
    pub label: &'static str,
    pub placeholder: &'static str,
    pub value: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Form {
    pub kind: FormKind,
    pub fields: Vec<Field>,
    /// Installed clients the tool supports, and whether each is selected.
    pub clients: Vec<(String, bool)>,
    /// Fields first, then clients.
    pub focus: usize,
    pub error: Option<String>,
}

impl Form {
    pub fn new(kind: FormKind, clients: Vec<String>) -> Self {
        let fields = match kind {
            FormKind::InstallSkill => vec![Field {
                label: "Source",
                placeholder: "owner/repo, https URL, or local path",
                value: String::new(),
            }],
            FormKind::AddMcp => vec![
                Field {
                    label: "Target",
                    placeholder: "https URL or npm package",
                    value: String::new(),
                },
                Field {
                    label: "Name",
                    placeholder: "optional; add-mcp infers one",
                    value: String::new(),
                },
            ],
        };
        Self {
            kind,
            fields,
            clients: clients.into_iter().map(|client| (client, true)).collect(),
            focus: 0,
            error: None,
        }
    }

    pub const fn title(&self) -> &'static str {
        match self.kind {
            FormKind::InstallSkill => "Install skill",
            FormKind::AddMcp => "Add MCP server",
        }
    }

    fn slots(&self) -> usize {
        self.fields.len() + self.clients.len()
    }

    pub fn focus_by(&mut self, delta: isize) {
        let slots = self.slots() as isize;
        self.focus = (self.focus as isize + delta).rem_euclid(slots.max(1)) as usize;
    }

    /// The focused text field, if the focus is on one.
    pub fn field_mut(&mut self) -> Option<&mut Field> {
        self.fields.get_mut(self.focus)
    }

    /// Index into `clients` of the focused client, if any.
    pub fn client_focus(&self) -> Option<usize> {
        self.focus
            .checked_sub(self.fields.len())
            .filter(|index| *index < self.clients.len())
    }

    pub fn type_char(&mut self, value: char) {
        if let Some(field) = self.field_mut() {
            if !value.is_control() && field.value.chars().count() < 512 {
                field.value.push(value);
            }
            self.error = None;
        } else if value == ' ' {
            self.toggle_client();
        } else if value == 'a' {
            self.toggle_all();
        }
    }

    pub fn backspace(&mut self) {
        if let Some(field) = self.field_mut() {
            field.value.pop();
            self.error = None;
        }
    }

    pub fn toggle_client(&mut self) {
        if let Some(index) = self.client_focus() {
            self.clients[index].1 = !self.clients[index].1;
            self.error = None;
        }
    }

    /// Select all, or none when all are selected.
    pub fn toggle_all(&mut self) {
        let all = self.clients.iter().all(|(_, on)| *on);
        for (_, on) in &mut self.clients {
            *on = !all;
        }
        self.error = None;
    }

    pub fn selected_clients(&self) -> Vec<String> {
        self.clients
            .iter()
            .filter(|(_, on)| *on)
            .map(|(client, _)| client.clone())
            .collect()
    }

    /// Validates the input and builds the request; the error is shown in
    /// the form.
    pub fn submit(&self, home: &str) -> Result<ManageRequest, String> {
        let clients = self.selected_clients();
        if !self.clients.is_empty() && clients.is_empty() {
            return Err("Select at least one client (Space toggles, a selects all)".into());
        }
        let value = |index: usize| self.fields[index].value.trim();
        match self.kind {
            FormKind::InstallSkill => manage::install_skill_request(value(0), &clients, home),
            FormKind::AddMcp => manage::add_mcp_request(value(0), value(1), &clients),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn form_focus_typing_and_toggles() {
        let mut form = Form::new(FormKind::AddMcp, vec!["claude".into(), "codex".into()]);
        for c in "@acme/mcp".chars() {
            form.type_char(c);
        }
        form.focus_by(1);
        form.type_char('a');
        form.backspace();
        form.focus_by(1);
        assert_eq!(form.client_focus(), Some(0));
        form.type_char(' ');
        assert_eq!(form.selected_clients(), vec!["codex".to_owned()]);
        form.type_char('a');
        assert_eq!(form.selected_clients().len(), 2, "a selects all");
        form.type_char('a');
        assert!(form.selected_clients().is_empty(), "a again selects none");
        assert!(
            form.submit("/h")
                .unwrap_err()
                .contains("at least one client")
        );
        form.toggle_all();
        let request = form.submit("/h").expect("valid");
        assert_eq!(
            request.args,
            [
                "mcp",
                "add",
                "@acme/mcp",
                "--global",
                "--agent",
                "claude",
                "--agent",
                "codex"
            ]
        );
        form.focus_by(2);
        assert_eq!(form.focus, 0, "focus wraps");
        form.focus_by(-1);
        assert_eq!(form.client_focus(), Some(1));
    }

    #[test]
    fn form_reports_invalid_input() {
        let mut form = Form::new(FormKind::InstallSkill, vec!["claude".into()]);
        assert!(form.submit("/h").unwrap_err().contains("empty"));
        for c in "-rf".chars() {
            form.type_char(c);
        }
        assert!(form.submit("/h").unwrap_err().contains("`-`"));
    }

    #[test]
    fn picker_moves_within_bounds() {
        let mut picker = Picker {
            action: PickerAction::Link,
            title: String::new(),
            hint: String::new(),
            options: vec!["a".into(), "b".into()],
            labels: Vec::new(),
            selected: 0,
            row_id: String::new(),
        };
        picker.move_by(-1);
        assert_eq!(picker.choice(), Some("a"));
        picker.move_by(5);
        assert_eq!(picker.choice(), Some("b"));
    }
}
