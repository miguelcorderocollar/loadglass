//! `loadglass agents`: list, hide, and show agents (ADR-021). The preference
//! file itself is owned by `inventory_core::preferences`; surfaces that do
//! not link the core (the Omarchy plugin, the TUI) change it through here.

use crate::args::{AgentsAction, AgentsArgs, AgentsChangeArgs, AgentsListArgs, CommonArgs};
use crate::commands::{read_snapshot, scan_for_cli};
use inventory_core::{
    AGENTS, InventorySnapshot, agent_label, load_hidden_clients, set_clients_hidden,
    show_all_clients,
};
use serde::Serialize;
use std::collections::BTreeSet;

/// Apply the hidden-agents preference to a snapshot about to be shown.
/// Agents named with `--client` or in `explicit` (`ls --for`) always show,
/// and `--show-hidden` turns hiding off.
pub(crate) fn apply_visibility(
    snapshot: &mut InventorySnapshot,
    common: &CommonArgs,
    explicit: &[&str],
) {
    if common.show_hidden {
        return;
    }
    scope_preferences(common);
    let keep: Vec<&str> = common
        .client
        .iter()
        .map(String::as_str)
        .chain(explicit.iter().copied())
        .collect();
    inventory_core::apply_hidden_preference(snapshot, &keep);
}

/// Hidden agents for commands that filter sources before scanning.
pub(crate) fn hidden_for(common: &CommonArgs) -> BTreeSet<String> {
    if common.show_hidden {
        return BTreeSet::new();
    }
    scope_preferences(common);
    let mut hidden = match load_hidden_clients() {
        Ok((_, hidden)) => hidden,
        Err(message) => {
            eprintln!("loadglass: hidden agents were not applied: {message}");
            BTreeSet::new()
        }
    };
    for client in &common.client {
        hidden.remove(&client.to_ascii_lowercase());
    }
    hidden
}

/// With `--home`, the hidden-agents preference lives under that home too.
fn scope_preferences(common: &CommonArgs) {
    if let Some(home) = common.home.as_deref() {
        let cwd = std::env::current_dir().unwrap_or_default();
        inventory_core::scope_preferences_to_home(&crate::util::absolutize(home, &cwd));
    }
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
    scope_preferences(&args.common);
    let (path, hidden) = load_hidden_clients()?;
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
        .map(|agent| AgentRow {
            id: agent.id,
            name: agent.label,
            detected: detected.contains(agent.id),
            hidden: hidden.contains(agent.id),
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
    let (path, hidden) = if !hide && args.all {
        (show_all_clients()?, Default::default())
    } else if args.ids.is_empty() {
        return Err(if hide {
            "name at least one agent id to hide, for example `loadglass agents hide cursor`".into()
        } else {
            "name at least one agent id, or pass --all".into()
        });
    } else {
        // `unhide` of an agent that is not hidden is fine, but say so.
        let before = load_hidden_clients()?.1;
        let result = set_clients_hidden(&args.ids, hide)?;
        if !hide {
            for id in &args.ids {
                let id = id.trim().to_ascii_lowercase();
                if !before.contains(&id) {
                    eprintln!("{id} was not hidden.");
                }
            }
        }
        result
    };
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
