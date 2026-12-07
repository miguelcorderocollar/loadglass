//! Update or remove a skill the `skills` CLI installed, like the plugin's
//! inspector buttons: show the dry-run plan from
//! `skills-mcp-visualizer manage`, ask, then run it with `--yes`. Only
//! validated names and fixed flags reach argv; nothing goes through a shell.

use crate::model::Row;
use std::io::{self, BufRead, Write};
use std::process::Command;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ManageAction {
    Update,
    Remove,
}

impl ManageAction {
    pub const fn verb(self) -> &'static str {
        match self {
            Self::Update => "update",
            Self::Remove => "remove",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ManageRequest {
    pub action: ManageAction,
    pub name: String,
    /// Arguments after `manage`, without `--yes`.
    pub args: Vec<String>,
}

/// `^[A-Za-z0-9._-]{1,100}$`
pub fn is_safe_name(value: &str) -> bool {
    (1..=100).contains(&value.len())
        && value
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
}

/// The skills-CLI name of a record: its display name, else its folder.
pub fn manage_name(row: &Row) -> Option<String> {
    if is_safe_name(&row.name) {
        return Some(row.name.clone());
    }
    let folder = row.path.rsplit('/').nth(1).unwrap_or_default();
    is_safe_name(folder).then(|| folder.to_owned())
}

pub fn can_manage(row: &Row) -> bool {
    row.kind == "skill"
        && row.installer() == "skills"
        && row.owner != "inactive"
        && manage_name(row).is_some()
}

pub fn request(row: &Row, action: ManageAction) -> Option<ManageRequest> {
    if !can_manage(row) {
        return None;
    }
    let name = manage_name(row)?;
    let mut args = vec!["skills".to_owned(), action.verb().to_owned(), name.clone()];
    if row.lock_scope == "global" {
        args.push("--global".to_owned());
    }
    Some(ManageRequest { action, name, args })
}

fn ask(prompt: &str) -> io::Result<String> {
    print!("{prompt}");
    io::stdout().flush()?;
    let mut answer = String::new();
    io::stdin().lock().read_line(&mut answer)?;
    Ok(answer)
}

/// Runs the plan on the normal screen: dry run, confirm, run, wait for Enter.
/// Returns a one-line outcome for the status line.
pub fn run_in_terminal(cli: &str, request: &ManageRequest) -> String {
    let label = format!("{} {}", request.action.verb(), request.name);
    println!("\n  Skills & MCP · {label}\n");
    let shown = std::env::var("HOME")
        .ok()
        .filter(|home| !home.is_empty())
        .and_then(|home| cli.strip_prefix(&home).map(|rest| format!("~{rest}")))
        .unwrap_or_else(|| cli.to_owned());
    println!("  $ {shown} manage {}\n", request.args.join(" "));
    let outcome = match Command::new(cli).arg("manage").args(&request.args).status() {
        Err(error) => format!("could not start {cli}: {error}"),
        Ok(status) if !status.success() => format!(
            "{label}: the plan failed (exit {})",
            status.code().unwrap_or(-1)
        ),
        Ok(_) => match ask("\nRun it now? [y/N] ") {
            Ok(answer) if answer.trim().eq_ignore_ascii_case("y") => {
                match Command::new(cli)
                    .arg("manage")
                    .args(&request.args)
                    .arg("--yes")
                    .status()
                {
                    Ok(status) if status.success() => format!("{label} finished · rescanning"),
                    Ok(status) => format!(
                        "{label} did not complete (exit {})",
                        status.code().unwrap_or(-1)
                    ),
                    Err(error) => format!("could not start {cli}: {error}"),
                }
            }
            Ok(_) => {
                println!("Nothing was run.");
                format!("{label}: nothing was run")
            }
            Err(error) => format!("{label}: could not read the answer: {error}"),
        },
    };
    let _ = ask("\nPress Enter to return ");
    outcome
}

#[cfg(test)]
mod tests {
    use super::*;
    use inventory_core::ControlRecord;

    fn row(name: &str, path: &str, installer: &str, scope: &str) -> Row {
        Row {
            kind: "skill".into(),
            name: name.into(),
            path: path.into(),
            owner: "mine".into(),
            lock_scope: scope.into(),
            control: Some(ControlRecord {
                installed_by: "skills-cli".into(),
                installer: Some(installer.into()),
                state: "active".into(),
                enabled: None,
                can_disable: "yes".into(),
                can_remove: "yes".into(),
                how: None,
                config_path: None,
                plugin_id: None,
            }),
            ..Row::default()
        }
    }

    #[test]
    fn names_are_validated_with_a_folder_fallback() {
        assert!(is_safe_name("pdf-tools_2.1"));
        assert!(!is_safe_name("pdf tools"));
        assert!(!is_safe_name("$(rm -rf ~)"));
        assert!(!is_safe_name(&"a".repeat(101)));
        assert!(!is_safe_name(""));
        let spaced = row(
            "PDF Tools",
            "/h/.agents/skills/pdf-tools/SKILL.md",
            "skills",
            "",
        );
        assert_eq!(manage_name(&spaced).as_deref(), Some("pdf-tools"));
        let hostile = row("x; rm", "/h/.agents/skills/a b/SKILL.md", "skills", "");
        assert_eq!(manage_name(&hostile), None);
        assert!(!can_manage(&hostile));
    }

    #[test]
    fn requests_add_global_only_for_global_locks() {
        let global = row(
            "pdf-tools",
            "/h/.agents/skills/pdf-tools/SKILL.md",
            "skills",
            "global",
        );
        assert_eq!(
            request(&global, ManageAction::Update).map(|r| r.args),
            Some(vec![
                "skills".into(),
                "update".into(),
                "pdf-tools".into(),
                "--global".into()
            ])
        );
        let project = row(
            "lint",
            "/w/.agents/skills/lint/SKILL.md",
            "skills",
            "project",
        );
        assert_eq!(
            request(&project, ManageAction::Remove).map(|r| r.args),
            Some(vec!["skills".into(), "remove".into(), "lint".into()])
        );
        let other = row("lint", "/w/.agents/skills/lint/SKILL.md", "omarchy", "");
        assert_eq!(request(&other, ManageAction::Update), None);
        let mut stale = global.clone();
        stale.owner = "inactive".into();
        assert!(!can_manage(&stale));
    }
}
