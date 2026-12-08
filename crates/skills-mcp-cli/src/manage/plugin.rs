//! `manage plugin remove|disable|enable NAME [--client CLIENT]`.
//!
//! Resolves NAME against the current scan, then delegates to the agent's
//! own command (`inventory_core::plugin_command`). Loadglass never deletes
//! plugin files: agents keep their own registries, and some download a
//! deleted cache folder again. Agents without a command are refused, with
//! the exact steps to do it in the agent instead.

use super::{CHILD_ENV, CommandPlan, Plan, Registry, validate_client, validate_name};
use crate::args::ManagePlugin;
use inventory_core::{InventorySnapshot, PluginRecord, agent_name, plugin_command};
use std::collections::BTreeSet;

pub(super) fn plan(
    action: &ManagePlugin,
    registry: &Registry,
    snapshot: &InventorySnapshot,
) -> Result<Plan, String> {
    let (verb, target) = action.parts();
    let name = validate_name("plugin name", &target.name)?;
    let client = target
        .client
        .as_deref()
        .map(|client| validate_client(registry, client))
        .transpose()?;
    let record = resolve(snapshot, name, client)?;
    let command = plugin_command(record, verb)?;
    let agent = agent_name(&record.client);
    let contents = contents(snapshot, record);
    let explanation = match verb {
        "remove" => format!(
            "Uninstall `{name}` from {agent} with {agent}'s own command{}.",
            contents
                .as_deref()
                .map(|c| format!("; this also removes its {c}"))
                .unwrap_or_default()
        ),
        "disable" => format!(
            "Turn `{name}` off in {agent} with {agent}'s own command{}. Nothing is deleted.",
            contents
                .as_deref()
                .map(|c| format!("; its {c} stop loading too"))
                .unwrap_or_default()
        ),
        _ => format!(
            "Turn `{name}` back on in {agent} with {agent}'s own command{}.",
            contents
                .as_deref()
                .map(|c| format!("; its {c} load again"))
                .unwrap_or_default()
        ),
    };
    let mut notes = vec![format!(
        "{agent} sessions that are already open pick this up after a restart."
    )];
    if record.client == "claude" {
        notes.push("Only the user-scope install is changed (--scope user).".into());
    }
    Ok(Plan {
        action: format!("plugin.{verb}"),
        explanation,
        command: Some(CommandPlan {
            program: command.program,
            argv: command.argv,
            env: CHILD_ENV
                .iter()
                .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
                .collect(),
            // The agents change local files; nothing is downloaded.
            network: false,
            informational_exit_codes: Vec::new(),
        }),
        link: None,
        notes,
    })
}

fn is_live(plugin: &PluginRecord) -> bool {
    plugin.is_installed
        && plugin
            .control
            .as_ref()
            .is_none_or(|control| control.state != "inactive")
}

/// The one plugin NAME means: installed ones first, then stale ones (so the
/// refusal can say it is not installed). Several agents need `--client`.
fn resolve<'a>(
    snapshot: &'a InventorySnapshot,
    name: &str,
    client: Option<&str>,
) -> Result<&'a PluginRecord, String> {
    let named: Vec<&PluginRecord> = snapshot
        .plugins
        .iter()
        .filter(|plugin| plugin.name == name)
        .filter(|plugin| client.is_none_or(|client| plugin.client == client))
        .collect();
    let live: Vec<&PluginRecord> = named.iter().copied().filter(|p| is_live(p)).collect();
    let pool = if live.is_empty() { &named } else { &live };
    match pool.as_slice() {
        [] => Err(match client {
            Some(client) => format!(
                "no plugin named `{name}` for `{client}` in the current scan; check `loadglass ls plugins`"
            ),
            None => format!(
                "no plugin named `{name}` in the current scan; check `loadglass ls plugins`"
            ),
        }),
        [one] => Ok(one),
        several => {
            let clients: BTreeSet<&str> = several.iter().map(|p| p.client.as_str()).collect();
            if clients.len() > 1 {
                Err(format!(
                    "`{name}` is installed in several agents ({}); add --client with one of them",
                    clients.into_iter().collect::<Vec<_>>().join(", ")
                ))
            } else {
                Err(format!(
                    "{} has several plugins named `{name}`; use the agent's own plugin command",
                    agent_name(several[0].client.as_str())
                ))
            }
        }
    }
}

/// "7 skills and 1 MCP server" bundled by the plugin, when it has any.
pub(crate) fn contents(snapshot: &InventorySnapshot, plugin: &PluginRecord) -> Option<String> {
    let owned = |control: Option<&inventory_core::ControlRecord>| {
        control.and_then(|c| c.plugin_id.as_deref()) == Some(plugin.id.as_str())
    };
    let skills: BTreeSet<&str> = snapshot
        .skills
        .iter()
        .filter(|skill| owned(skill.control.as_ref()))
        .map(|skill| skill.name.as_str())
        .collect();
    let mcps: BTreeSet<&str> = snapshot
        .mcps
        .iter()
        .filter(|mcp| owned(mcp.control.as_ref()))
        .map(|mcp| mcp.name.as_str())
        .collect();
    let count =
        |n: usize, one: &str, many: &str| format!("{n} {}", if n == 1 { one } else { many });
    match (skills.len(), mcps.len()) {
        (0, 0) => None,
        (s, 0) => Some(count(s, "skill", "skills")),
        (0, m) => Some(count(m, "MCP server", "MCP servers")),
        (s, m) => Some(format!(
            "{} and {}",
            count(s, "skill", "skills"),
            count(m, "MCP server", "MCP servers")
        )),
    }
}

/// The `Manage:` line `show` prints for a plugin.
pub(crate) fn suggestion(plugin: &PluginRecord) -> Option<String> {
    let control = plugin.control.as_ref()?;
    if !control.manage_actions.is_empty() && validate_name("plugin name", &plugin.name).is_ok() {
        return Some(
            control
                .manage_actions
                .iter()
                .map(|action| {
                    format!(
                        "loadglass manage plugin {action} {} --client {}",
                        plugin.name, plugin.client
                    )
                })
                .collect::<Vec<_>>()
                .join(" · "),
        );
    }
    (control.can_remove == "in-client" || control.can_disable == "in-client").then(|| {
        format!(
            "only in {} (no command exists); see How",
            agent_name(&plugin.client)
        )
    })
}
