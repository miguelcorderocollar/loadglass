//! Removing, disabling, and enabling installed plugins, per agent.
//!
//! Loadglass never deletes or edits plugin files itself: each agent keeps
//! its own registry, and several re-download a deleted cache folder. So a
//! plugin action is always the agent's own official, non-interactive
//! command (ADR-018, ADR-022). Agents without one get exact manual steps.
//!
//! | Agent       | Remove                           | Disable / enable                    |
//! |-------------|----------------------------------|-------------------------------------|
//! | Claude Code | `claude plugin uninstall`        | `claude plugin disable` / `enable`  |
//! | Copilot CLI | `copilot plugin uninstall`       | `copilot plugin disable` / `enable` |
//! | Codex       | `codex plugin remove`            | `/plugins` menu or `config.toml`    |
//! | Gemini CLI  | `gemini extensions uninstall`    | `gemini extensions disable/enable`  |
//! | Cursor      | in Cursor only                   | in Cursor only                      |
//!
//! The control pass (`control.rs`) decides which actions a record offers
//! (`ControlRecord::manage_actions`); this module turns an offered action
//! into an argv, and explains refusals.

use crate::model::PluginRecord;

/// Every plugin action, in the order surfaces show them.
pub const PLUGIN_ACTIONS: [&str; 3] = ["remove", "disable", "enable"];

/// The agent's own command for one plugin action. No shell is involved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PluginCommand {
    pub program: String,
    pub argv: Vec<String>,
}

/// Plugin and marketplace names the agents accept, and that are safe in an
/// argv: `^[A-Za-z0-9._-]{1,100}$`, not starting with `-`, not `.`/`..`.
pub fn is_safe_plugin_name(value: &str) -> bool {
    (1..=100).contains(&value.len())
        && !value.starts_with('-')
        && value != "."
        && value != ".."
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
}

/// Human name of the agent that owns a plugin record.
pub fn agent_name(client: &str) -> &str {
    match client {
        "claude" => "Claude Code",
        "copilot" => "GitHub Copilot CLI",
        "codex" => "Codex",
        "cursor" => "Grok Build or Grok Bot",
        "gemini-cli" => "Gemini CLI",
        "opencode" => "OpenCode",
        "vscode" => "VS Code",
        other => other,
    }
}

/// `name@marketplace` where the agent wants it, else the bare name.
fn selector(plugin: &PluginRecord) -> Option<String> {
    if !is_safe_plugin_name(&plugin.name) {
        return None;
    }
    match plugin.marketplace_name.as_deref() {
        Some(market) if is_safe_plugin_name(market) => Some(format!("{}@{market}", plugin.name)),
        Some(_) => None,
        None => Some(plugin.name.clone()),
    }
}

/// The exact argv for `action` on `plugin`, or why there is none (with the
/// manual steps). Only actions the control pass offered are built.
pub fn plugin_command(plugin: &PluginRecord, action: &str) -> Result<PluginCommand, String> {
    if !PLUGIN_ACTIONS.contains(&action) {
        return Err(format!(
            "unknown plugin action `{action}`; use remove, disable, or enable"
        ));
    }
    let offered = plugin
        .control
        .as_ref()
        .is_some_and(|control| control.manage_actions.iter().any(|a| a == action));
    if !offered {
        return Err(refusal(plugin, action));
    }
    let selector = selector(plugin).ok_or_else(|| {
        format!(
            "`{}` is not a plugin name Loadglass passes to a command; {}",
            plugin.name,
            manual_steps(plugin, action).join(" ")
        )
    })?;
    let words = |parts: &[&str]| parts.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
    let (program, argv) = match (plugin.client.as_str(), action) {
        // `--scope user`: the control pass only offers user-scope installs,
        // and `enable`/`disable` would otherwise auto-detect the scope.
        ("claude", "remove") => (
            "claude",
            words(&["plugin", "uninstall", &selector, "--scope", "user"]),
        ),
        ("claude", verb) => (
            "claude",
            words(&["plugin", verb, &selector, "--scope", "user"]),
        ),
        ("copilot", "remove") => ("copilot", words(&["plugin", "uninstall", &selector])),
        ("copilot", verb) => ("copilot", words(&["plugin", verb, &selector])),
        ("codex", "remove") => ("codex", words(&["plugin", "remove", &selector])),
        ("gemini-cli", "remove") => ("gemini", words(&["extensions", "uninstall", &selector])),
        ("gemini-cli", verb) => (
            "gemini",
            words(&["extensions", verb, &selector, "--scope", "user"]),
        ),
        _ => return Err(refusal(plugin, action)),
    };
    Ok(PluginCommand {
        program: program.to_owned(),
        argv,
    })
}

fn refusal(plugin: &PluginRecord, action: &str) -> String {
    let agent = agent_name(&plugin.client);
    let control = plugin.control.as_ref();
    let state = control.map_or("", |c| c.state.as_str());
    let name = &plugin.name;
    // Already in the requested state: say so plainly, with no steps.
    if plugin.is_installed && action == "enable" && state == "active" {
        return format!("`{name}` is already on in {agent}. Nothing to do.");
    }
    if plugin.is_installed && action == "disable" && state == "disabled" {
        return format!("`{name}` is already off in {agent}. Nothing to do.");
    }
    let stale = !plugin.is_installed || state == "inactive";
    let why = if stale {
        format!(
            "`{name}` is not installed in {agent} (a stale cache or catalog entry); nothing loads it"
        )
    } else if control.is_some_and(|c| c.installed_by == "harness") && action == "remove" {
        format!("`{name}` ships with {agent} and cannot be removed; disable it instead")
    } else {
        format!("{agent} has no command Loadglass can run to {action} `{name}`")
    };
    let steps = if stale {
        Vec::new()
    } else {
        manual_steps(plugin, action)
    };
    if steps.is_empty() {
        format!("refusing to {action} `{name}`: {why}.")
    } else {
        let numbered: Vec<String> = steps
            .iter()
            .enumerate()
            .map(|(index, step)| format!("  {}. {step}", index + 1))
            .collect();
        format!(
            "refusing to {action} `{name}`: {why}. Do it in {agent} instead:\n{}",
            numbered.join("\n")
        )
    }
}

/// Exact steps for doing `action` by hand, for agents (or records) without
/// a command. English; the surfaces translate their own copy.
pub fn manual_steps(plugin: &PluginRecord, action: &str) -> Vec<String> {
    let name = &plugin.name;
    let key = match plugin.marketplace_name.as_deref() {
        Some(market) => format!("{name}@{market}"),
        None => name.clone(),
    };
    match (plugin.client.as_str(), action) {
        ("cursor", _) => vec![
            "Open Grok Build (formerly Cursor) or Grok Bot, whichever installed it, then Settings → Plugins.".into(),
            format!("Find `{name}` and switch it off, or choose Uninstall."),
            "Or run `cursor-agent`, type /plugins, and uninstall it there.".into(),
            "Deleting its cache folder does not remove it: the app can download it again.".into(),
        ],
        ("codex", "remove") => vec![
            "Run `codex` and type /plugins.".into(),
            format!("Select `{name}` and choose Uninstall plugin."),
        ],
        ("codex", _) => vec![
            "Run `codex` and type /plugins.".into(),
            format!("Select `{name}` and press Space to turn it on or off."),
            format!(
                "Or set enabled = false (or true) under [plugins.\"{key}\"] in ~/.codex/config.toml."
            ),
        ],
        ("vscode", _) => vec![
            "Open VS Code's Agent Customizations editor, then Plugins.".into(),
            format!("Open `{name}` and use its switch, or choose Uninstall."),
        ],
        ("opencode", "remove") => vec![format!(
            "Delete `{name}` from ~/.config/opencode/plugins, or remove its entry from the plugin list in opencode.json."
        )],
        // Project and local installs only; user installs have commands.
        ("claude", _)
            if plugin
                .control
                .as_ref()
                .is_some_and(|c| c.manage_actions.is_empty()) =>
        {
            vec![
                format!(
                    "Run `claude plugin {} {key}` in the project that installed it, with its --scope.",
                    match action {
                        "remove" => "uninstall",
                        other => other,
                    }
                ),
                "Or run /plugin in Claude Code and use the Installed tab.".into(),
            ]
        }
        _ => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::ControlRecord;

    fn plugin(client: &str, name: &str, market: Option<&str>, actions: &[&str]) -> PluginRecord {
        PluginRecord {
            id: format!("plugin-{name}"),
            name: name.into(),
            summary: None,
            version: None,
            client: client.into(),
            scope: "global".into(),
            status: "available".into(),
            path: format!("/home/u/.{client}/plugins/{name}"),
            origin: "plugin".into(),
            source_precedence: 100,
            fingerprint: "fp".into(),
            compatible_clients: Vec::new(),
            manifest_path: None,
            workspace_name: None,
            marketplace_name: market.map(str::to_owned),
            source: None,
            source_kind: None,
            capabilities: Vec::new(),
            enabled: None,
            is_installed: true,
            control: Some(ControlRecord {
                installed_by: "user".into(),
                group: None,
                linked_from: None,
                installer: None,
                state: "active".into(),
                enabled: Some(true),
                can_disable: "yes".into(),
                can_remove: "yes".into(),
                how: None,
                config_path: None,
                plugin_id: None,
                disabled_for: None,
                manage_actions: actions.iter().map(|a| (*a).to_owned()).collect(),
                toggle_for: None,
            }),
        }
    }

    fn argv(command: &PluginCommand) -> String {
        format!("{} {}", command.program, command.argv.join(" "))
    }

    #[test]
    fn builds_each_agents_own_command() {
        let claude = plugin(
            "claude",
            "superpowers",
            Some("claude-plugins-official"),
            &["remove", "disable"],
        );
        assert_eq!(
            argv(&plugin_command(&claude, "remove").unwrap()),
            "claude plugin uninstall superpowers@claude-plugins-official --scope user"
        );
        assert_eq!(
            argv(&plugin_command(&claude, "disable").unwrap()),
            "claude plugin disable superpowers@claude-plugins-official --scope user"
        );
        let copilot = plugin(
            "copilot",
            "arch",
            Some("awesome-copilot"),
            &["remove", "enable"],
        );
        assert_eq!(
            argv(&plugin_command(&copilot, "remove").unwrap()),
            "copilot plugin uninstall arch@awesome-copilot"
        );
        assert_eq!(
            argv(&plugin_command(&copilot, "enable").unwrap()),
            "copilot plugin enable arch@awesome-copilot"
        );
        let codex = plugin("codex", "slack", Some("openai-curated"), &["remove"]);
        assert_eq!(
            argv(&plugin_command(&codex, "remove").unwrap()),
            "codex plugin remove slack@openai-curated"
        );
        let gemini = plugin("gemini-cli", "conductor", None, &["remove", "disable"]);
        assert_eq!(
            argv(&plugin_command(&gemini, "remove").unwrap()),
            "gemini extensions uninstall conductor"
        );
        assert_eq!(
            argv(&plugin_command(&gemini, "disable").unwrap()),
            "gemini extensions disable conductor --scope user"
        );
    }

    #[test]
    fn refuses_actions_the_control_pass_did_not_offer_with_steps() {
        let mut cursor = plugin("cursor", "figma", None, &[]);
        cursor.control.as_mut().unwrap().can_remove = "in-client".into();
        let error = plugin_command(&cursor, "remove").unwrap_err();
        assert!(
            error.starts_with("refusing to remove `figma`: Grok Build or Grok Bot has no command"),
            "{error}"
        );
        assert!(
            error.contains("  1. Open Grok Build (formerly Cursor) or Grok Bot"),
            "{error}"
        );
        assert!(error.contains("download it again"), "{error}");

        let codex = plugin("codex", "slack", Some("openai-curated"), &["remove"]);
        let error = plugin_command(&codex, "disable").unwrap_err();
        assert!(error.contains("Codex has no command"), "{error}");
        assert!(
            error.contains("[plugins.\"slack@openai-curated\"]"),
            "{error}"
        );

        let mut harness = plugin("codex", "browser", Some("openai-bundled"), &[]);
        harness.control.as_mut().unwrap().installed_by = "harness".into();
        let error = plugin_command(&harness, "remove").unwrap_err();
        assert!(
            error.contains("ships with Codex and cannot be removed"),
            "{error}"
        );

        let mut stale = plugin(
            "claude",
            "code-review",
            Some("claude-plugins-official"),
            &[],
        );
        stale.is_installed = false;
        stale.control.as_mut().unwrap().state = "inactive".into();
        let error = plugin_command(&stale, "remove").unwrap_err();
        assert!(error.contains("is not installed in Claude Code"), "{error}");
        assert!(
            !error.contains("1."),
            "a stale cache has nothing to do: {error}"
        );

        let claude = plugin("claude", "superpowers", Some("m"), &["remove", "disable"]);
        let error = plugin_command(&claude, "enable").unwrap_err();
        assert_eq!(
            error,
            "`superpowers` is already on in Claude Code. Nothing to do."
        );
        let mut off = plugin("claude", "superpowers", Some("m"), &["remove", "enable"]);
        off.control.as_mut().unwrap().state = "disabled".into();
        let error = plugin_command(&off, "disable").unwrap_err();
        assert_eq!(
            error,
            "`superpowers` is already off in Claude Code. Nothing to do."
        );
        assert!(
            plugin_command(&claude, "purge")
                .unwrap_err()
                .contains("unknown plugin action")
        );
    }

    #[test]
    fn unsafe_names_never_reach_an_argv() {
        for name in ["-rf", "a b", "x;y", "..", "", "ä"] {
            let record = plugin("claude", name, Some("m"), &["remove"]);
            assert!(plugin_command(&record, "remove").is_err(), "{name:?}");
        }
        let record = plugin("claude", "ok", Some("--scope"), &["remove"]);
        assert!(plugin_command(&record, "remove").is_err());
    }
}
