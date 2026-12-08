//! The user's Loadglass preferences (ADR-021), shared by every surface.
//!
//! One small TOML file, `$XDG_CONFIG_HOME/loadglass/config.toml`
//! (`~/.config/loadglass/config.toml`), overridable with `LOADGLASS_CONFIG`.
//! Surfaces never write it themselves: they call `loadglass agents hide` and
//! `unhide`, so hiding an agent in one app hides it everywhere.

use crate::args::{AgentsAction, AgentsArgs, AgentsChangeArgs, AgentsListArgs, CommonArgs};
use crate::commands::{read_snapshot, scan_for_cli};
use crate::util::atomic_write;
use inventory_core::{AGENTS, Diagnostic, InventorySnapshot, agent_label, is_known_agent};
use serde::Serialize;
use std::collections::BTreeSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

const HIDDEN_KEY: &str = "hidden_clients";

/// Where the config lives. `LOADGLASS_CONFIG` wins, then `XDG_CONFIG_HOME`,
/// then `~/.config`.
pub(crate) fn config_path() -> Result<PathBuf, String> {
    if let Some(path) = std::env::var_os("LOADGLASS_CONFIG").filter(|v| !v.is_empty()) {
        return Ok(PathBuf::from(path));
    }
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| {
            std::env::var_os("HOME")
                .filter(|v| !v.is_empty())
                .map(|home| PathBuf::from(home).join(".config"))
        })
        .ok_or(
            "cannot find the config directory: set HOME, XDG_CONFIG_HOME, or LOADGLASS_CONFIG",
        )?;
    Ok(base.join("loadglass").join("config.toml"))
}

fn read_table(path: &Path) -> Result<toml::Table, String> {
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(toml::Table::new()),
        Err(error) => return Err(format!("could not read {}: {error}", path.display())),
    };
    text.parse::<toml::Table>().map_err(|error| {
        format!(
            "{} is not valid TOML ({}). Fix or delete it",
            path.display(),
            error.message()
        )
    })
}

fn hidden_from(table: &toml::Table, path: &Path) -> Result<BTreeSet<String>, String> {
    let Some(value) = table.get(HIDDEN_KEY) else {
        return Ok(BTreeSet::new());
    };
    let invalid = || {
        format!(
            "`{HIDDEN_KEY}` in {} must be a list of agent ids, such as [\"cursor\"]. Fix it, or run `loadglass agents unhide --all`",
            path.display()
        )
    };
    value
        .as_array()
        .ok_or_else(invalid)?
        .iter()
        .map(|item| {
            item.as_str()
                .map(|id| id.trim().to_ascii_lowercase())
                .ok_or_else(invalid)
        })
        .filter(|id| id.as_ref().map_or(true, |id| !id.is_empty()))
        .collect()
}

/// The agents the user hid. A missing file means nothing is hidden.
pub(crate) fn load_hidden() -> Result<(PathBuf, BTreeSet<String>), String> {
    let path = config_path()?;
    let table = read_table(&path)?;
    let hidden = hidden_from(&table, &path)?;
    Ok((path, hidden))
}

fn save_hidden(path: &Path, hidden: &BTreeSet<String>) -> Result<(), String> {
    // Keep any other keys a later version (or the user) put in the file.
    let mut table = read_table(path)?;
    if hidden.is_empty() {
        table.remove(HIDDEN_KEY);
    } else {
        table.insert(
            HIDDEN_KEY.into(),
            toml::Value::Array(hidden.iter().cloned().map(toml::Value::String).collect()),
        );
    }
    let mut text =
        String::from("# Loadglass preferences. Edit with `loadglass agents hide|unhide`.\n");
    text.push_str(&toml::to_string(&table).map_err(|e| e.to_string())?);
    atomic_write(path, text.as_bytes())
}

/// Apply the hidden-agents preference to a snapshot about to be shown.
///
/// Explicit requests win: an agent named with `--client` or in `explicit`
/// (`ls --for`) is never hidden, and `--show-hidden` turns hiding off. A
/// config that cannot be read hides nothing and becomes a warning diagnostic,
/// so a typo never blanks the inventory.
pub(crate) fn apply_visibility(
    snapshot: &mut InventorySnapshot,
    common: &CommonArgs,
    explicit: &[&str],
) {
    if common.show_hidden {
        return;
    }
    let mut hidden = match load_hidden() {
        Ok((_, hidden)) => hidden,
        Err(message) => {
            let path = config_path()
                .map(|p| p.display().to_string())
                .unwrap_or_default();
            if !snapshot.diagnostics.iter().any(|d| d.code == "config") {
                snapshot.diagnostics.push(Diagnostic {
                    id: "diagnostic-loadglass-config".into(),
                    severity: "warning".into(),
                    code: "config".into(),
                    client: None,
                    message: format!("Hidden agents were not applied: {message}"),
                    path,
                    recovery: Some(
                        "Fix the file, or run `loadglass agents unhide --all` to reset it.".into(),
                    ),
                });
                snapshot.scan.status = "partial".into();
            }
            return;
        }
    };
    for client in common
        .client
        .iter()
        .map(String::as_str)
        .chain(explicit.iter().copied())
    {
        hidden.remove(&client.to_ascii_lowercase());
    }
    inventory_core::hide_clients(snapshot, &hidden);
}

/// Hidden agents for commands that filter sources before scanning.
pub(crate) fn hidden_for(common: &CommonArgs) -> BTreeSet<String> {
    if common.show_hidden {
        return BTreeSet::new();
    }
    let mut hidden = load_hidden().map(|(_, h)| h).unwrap_or_default();
    for client in &common.client {
        hidden.remove(&client.to_ascii_lowercase());
    }
    hidden
}

#[derive(Serialize)]
struct AgentRow {
    id: &'static str,
    name: &'static str,
    detected: bool,
    hidden: bool,
}

#[derive(Serialize)]
struct AgentsReport {
    #[serde(rename = "configPath")]
    config_path: String,
    #[serde(rename = "hiddenClients")]
    hidden_clients: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    agents: Option<Vec<AgentRow>>,
}

pub(crate) fn run_agents(args: AgentsArgs) -> Result<(), String> {
    match args.action {
        None => list(args.list),
        Some(AgentsAction::List(list_args)) => list(list_args),
        Some(AgentsAction::Hide(change)) => change_hidden(change, true),
        Some(AgentsAction::Unhide(change)) => change_hidden(change, false),
    }
}

fn list(args: AgentsListArgs) -> Result<(), String> {
    let (path, hidden) = load_hidden()?;
    // Detection comes from a complete (unhidden) snapshot: hidden agents
    // are in `hiddenClients`, the rest in `detectedClients`.
    let snapshot = match args.input.as_deref() {
        Some(input) => read_snapshot(input)?,
        None => scan_for_cli(&args.common, &args.controls, args.progress)?,
    };
    let detected: BTreeSet<&str> = snapshot
        .scan
        .detected_clients
        .iter()
        .chain(snapshot.scan.hidden_clients.iter())
        .map(String::as_str)
        .collect();
    let mut rows: Vec<AgentRow> = AGENTS
        .iter()
        .map(|(id, name)| AgentRow {
            id,
            name,
            detected: detected.contains(id),
            hidden: hidden.contains(*id),
        })
        .collect();
    rows.sort_by(|a, b| {
        b.detected
            .cmp(&a.detected)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    if args.json {
        return print_report(&AgentsReport {
            config_path: path.display().to_string(),
            hidden_clients: hidden.into_iter().collect(),
            agents: Some(rows),
        });
    }
    println!("AGENT\tID\tINSTALLED\tSHOWN");
    for row in &rows {
        println!(
            "{}\t{}\t{}\t{}",
            row.name,
            row.id,
            if row.detected { "yes" } else { "no" },
            if row.hidden { "hidden" } else { "shown" }
        );
    }
    let hidden_count = rows.iter().filter(|r| r.hidden).count();
    if hidden_count > 0 {
        println!(
            "\n{hidden_count} hidden. Show one again with `loadglass agents unhide ID`, or everything with `--show-hidden`."
        );
    } else {
        println!("\nNothing hidden. Hide an agent with `loadglass agents hide ID`.");
    }
    Ok(())
}

fn change_hidden(args: AgentsChangeArgs, hide: bool) -> Result<(), String> {
    let (path, mut hidden) = load_hidden()?;
    let ids: Vec<String> = args
        .ids
        .iter()
        .map(|id| id.trim().to_ascii_lowercase())
        .collect();
    if !hide && args.all {
        hidden.clear();
    } else if ids.is_empty() {
        return Err(if hide {
            "name at least one agent id to hide, for example `loadglass agents hide cursor`".into()
        } else {
            "name at least one agent id, or pass --all".into()
        });
    }
    for id in &ids {
        if !is_known_agent(id) {
            return Err(format!(
                "unknown agent `{id}`. Run `loadglass agents` to list agent ids"
            ));
        }
        if hide {
            hidden.insert(id.clone());
        } else {
            hidden.remove(id);
        }
    }
    save_hidden(&path, &hidden)?;
    if args.json {
        return print_report(&AgentsReport {
            config_path: path.display().to_string(),
            hidden_clients: hidden.into_iter().collect(),
            agents: None,
        });
    }
    if hidden.is_empty() {
        println!("Every agent is shown.");
    } else {
        let names: Vec<&str> = hidden.iter().map(|id| agent_label(id)).collect();
        println!("Hidden: {}.", names.join(", "));
    }
    println!("Saved to {}.", path.display());
    Ok(())
}

fn print_report(report: &AgentsReport) -> Result<(), String> {
    let text = serde_json::to_string_pretty(report).map_err(|e| e.to_string())?;
    println!("{text}");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hidden_list_parses_lowercases_and_rejects_bad_shapes() {
        let path = Path::new("/x/config.toml");
        let table: toml::Table = "hidden_clients = [\"Cursor\", \"zed\", \"\"]"
            .parse()
            .unwrap();
        let hidden = hidden_from(&table, path).unwrap();
        assert_eq!(hidden.into_iter().collect::<Vec<_>>(), ["cursor", "zed"]);
        let table: toml::Table = "hidden_clients = \"cursor\"".parse().unwrap();
        assert!(
            hidden_from(&table, path)
                .unwrap_err()
                .contains("list of agent ids")
        );
        let table: toml::Table = "other = 1".parse().unwrap();
        assert!(hidden_from(&table, path).unwrap().is_empty());
    }
}
