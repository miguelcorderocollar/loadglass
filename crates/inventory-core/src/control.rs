//! Ownership and control evidence.
//!
//! Answers "who installed this, is it active, and how can it be turned off?"
//! for every skill, MCP server, and plugin. The pass only reads small client
//! configuration files that the scanner already treats as sources (plugin
//! registries, settings, `config.toml`, OpenCode config). It never executes a
//! client, edits configuration, or infers enabled state without evidence.

use crate::model::{ControlRecord, HostContext, McpRecord, PluginRecord, SkillRecord, WalkContext};
use crate::util::{absolutize, env_path, workspace_roots, xdg_config};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

const MAX_CONFIG_BYTES: u64 = 2_000_000;

/// The apps that install plugins into `~/.cursor/plugins`.
const CURSOR_PLUGIN_APPS: &str = "Grok Build or Grok Bot";

/// Codex marketplaces that ship with the Codex app/runtime itself rather than
/// being picked by the user from a catalog.
const CODEX_HARNESS_MARKETPLACES: [&str; 2] = ["openai-bundled", "openai-primary-runtime"];

#[derive(Default)]
struct ClientState {
    claude_dir: PathBuf,
    claude_settings: PathBuf,
    /// `name@marketplace` → canonical install paths from `installed_plugins.json`.
    claude_registry: Option<BTreeMap<String, Vec<PathBuf>>>,
    /// Canonical install path → `scope` (`user`, `project`, `local`) from
    /// `installed_plugins.json`.
    claude_scopes: BTreeMap<PathBuf, String>,
    copilot_plugins: PathBuf,
    /// `name@marketplace` and bare names → enabled, from Copilot's
    /// `config.json` `installedPlugins` and `settings.json` `enabledPlugins`.
    copilot_enabled: BTreeMap<String, bool>,
    gemini_extensions: PathBuf,
    /// Gemini's home folder; `--scope user` rules in
    /// `extension-enablement.json` are written for it.
    gemini_home: PathBuf,
    /// Extension name → override rules from `extension-enablement.json`.
    /// `None` when the file exists but cannot be read.
    gemini_enablement: Option<BTreeMap<String, Vec<String>>>,
    cursor_cache: PathBuf,
    claude_enabled: BTreeMap<String, bool>,
    claude_denied_skills: BTreeSet<String>,
    /// Skills set to `"off"` in `skillOverrides` (user settings files).
    claude_skills_off: BTreeSet<String>,
    /// Skill names in Gemini CLI / Qwen Code `skills.disabled` and Crush
    /// `options.disabled_skills` (user configuration).
    gemini_skills_off: BTreeSet<String>,
    qwen_skills_off: BTreeSet<String>,
    crush_skills_off: BTreeSet<String>,
    /// Qwen Code servers listed in `mcp.excluded`, with the settings file.
    qwen_excluded: BTreeMap<String, PathBuf>,
    /// `skill_switch_file` for each of `SKILL_SWITCH_CLIENTS`.
    switch_files: BTreeMap<String, PathBuf>,
    codex_home: PathBuf,
    grok_home: PathBuf,
    codex_config: PathBuf,
    codex_plugins: BTreeMap<String, bool>,
    codex_skill_names: BTreeMap<String, bool>,
    codex_skill_paths: BTreeMap<PathBuf, bool>,
    /// Project `.mcp.json` servers Claude Code is told not to load
    /// (`disabledMcpjsonServers`), with the settings file that says so.
    claude_mcpjson_disabled: BTreeMap<String, PathBuf>,
    /// Gemini CLI servers removed by `mcp.excluded`, or left out of a
    /// non-empty `mcp.allowed` list, with the settings file.
    gemini_excluded: BTreeMap<String, PathBuf>,
    gemini_allowed: Option<(BTreeSet<String>, PathBuf)>,
    opencode_config: Option<PathBuf>,
    opencode_skill_rules: Vec<(String, String)>,
    distro_roots: Vec<(PathBuf, &'static str)>,
    /// The scanned home, resolved, for `~/…` in `linkedFrom`.
    home: PathBuf,
    /// The home as given (it may itself be a link).
    given_home: PathBuf,
    /// Canonical `~/.agents/skills`, the skills CLI's install root.
    agents_root: PathBuf,
}

pub(crate) fn apply(walk: &mut WalkContext) {
    let state = load_state(walk);
    for plugin in &mut walk.plugins {
        plugin.control = Some(plugin_control(&state, plugin));
    }
    let plugins: Vec<PluginRecord> = walk
        .plugins
        .iter()
        .filter(|plugin| plugin.is_installed || plugin_is_stale(plugin))
        .cloned()
        .collect();
    for skill in &mut walk.skills {
        let control = skill_control(&state, &plugins, skill);
        if skill.primary_client == "claude"
            && control.plugin_id.is_some()
            && matches!(control.state.as_str(), "disabled" | "inactive")
        {
            // Cursor imports a Claude Code plugin only while it is enabled
            // in Claude (`enabledPlugins` true in `installed_plugins.json`'s
            // user entries); a turned-off or stale one is not read at all,
            // so it is neither loaded nor "disabled" for Cursor.
            skill.compatible_clients.retain(|client| client != "cursor");
        }
        skill.control = Some(control);
    }
    for mcp in &mut walk.mcps {
        mcp.control = Some(mcp_control(&state, &plugins, mcp));
    }
    fold_stale_versions(walk);
}

/// Clients keep every version they ever downloaded in their plugin cache
/// (`cache/<market>/<plugin>/<version>`). Versions nothing loads add only
/// noise, so keep one inactive record per plugin, say how many versions are
/// on disk, and drop the skills and MCP servers of the folded copies.
fn fold_stale_versions(walk: &mut WalkContext) {
    let mut newest: BTreeMap<(String, String, String, String), (std::time::SystemTime, String)> =
        BTreeMap::new();
    let mut counts: BTreeMap<(String, String, String, String), usize> = BTreeMap::new();
    let key = |plugin: &PluginRecord| {
        (
            plugin.client.clone(),
            plugin.scope.clone(),
            plugin.marketplace_name.clone().unwrap_or_default(),
            plugin.name.clone(),
        )
    };
    for plugin in walk
        .plugins
        .iter()
        .filter(|p| plugin_is_stale(p) && p.marketplace_name.is_some())
    {
        let modified = fs::metadata(&plugin.path)
            .and_then(|metadata| metadata.modified())
            .unwrap_or(std::time::UNIX_EPOCH);
        let k = key(plugin);
        *counts.entry(k.clone()).or_default() += 1;
        let candidate = (modified, plugin.id.clone());
        let entry = newest.entry(k).or_insert_with(|| candidate.clone());
        if candidate > *entry {
            *entry = candidate;
        }
    }
    let mut folded = BTreeSet::new();
    for plugin in &mut walk.plugins {
        if !plugin_is_stale(plugin) || plugin.marketplace_name.is_none() {
            continue;
        }
        let k = key(plugin);
        let count = counts.get(&k).copied().unwrap_or(1);
        if count < 2 {
            continue;
        }
        if newest.get(&k).is_some_and(|(_, id)| *id == plugin.id) {
            if let Some(control) = plugin.control.as_mut() {
                let how = control.how.take().unwrap_or_default();
                control.how = Some(format!(
                    "{count} cached versions are on disk; this is the newest. {how}"
                ));
            }
        } else {
            folded.insert(plugin.id.clone());
        }
    }
    if folded.is_empty() {
        return;
    }
    let owned_by_folded = |control: &Option<ControlRecord>| {
        control
            .as_ref()
            .and_then(|c| c.plugin_id.as_ref())
            .is_some_and(|id| folded.contains(id))
    };
    walk.plugins.retain(|plugin| !folded.contains(&plugin.id));
    walk.skills.retain(|skill| !owned_by_folded(&skill.control));
    walk.mcps.retain(|mcp| !owned_by_folded(&mcp.control));
}

fn plugin_is_stale(plugin: &PluginRecord) -> bool {
    plugin
        .control
        .as_ref()
        .is_some_and(|control| control.state == "inactive")
}

fn load_state(walk: &WalkContext) -> ClientState {
    let c = &walk.options.context;
    let mut state = ClientState {
        claude_dir: env_path(c, "CLAUDE_CONFIG_DIR").unwrap_or_else(|| c.home.join(".claude")),
        claude_settings: env_path(c, "CLAUDE_CONFIG_DIR")
            .unwrap_or_else(|| c.home.join(".claude"))
            .join("settings.json"),
        codex_home: env_path(c, "CODEX_HOME").unwrap_or_else(|| c.home.join(".codex")),
        grok_home: env_path(c, "GROK_HOME").unwrap_or_else(|| c.home.join(".grok")),
        // Resolved, so `~` still applies when the home itself is a link
        // (`/home` -> `/var/home`) and targets come back canonical.
        home: canonical(&c.home),
        given_home: c.home.clone(),
        agents_root: canonical(&c.home.join(".agents/skills")),
        ..ClientState::default()
    };
    state.codex_config = state.codex_home.join("config.toml");
    let copilot_home = env_path(c, "COPILOT_HOME").unwrap_or_else(|| c.home.join(".copilot"));
    state.copilot_plugins = copilot_home.join("installed-plugins");
    load_copilot_enabled(&copilot_home, &mut state.copilot_enabled);
    state.gemini_home = env_path(c, "GEMINI_CLI_HOME").unwrap_or_else(|| c.home.clone());
    state.gemini_extensions = state.gemini_home.join(".gemini/extensions");
    state.gemini_enablement =
        load_gemini_enablement(&state.gemini_extensions.join("extension-enablement.json"));
    state.cursor_cache = c.home.join(".cursor/plugins/cache");

    if let Some(registry) = read_json(&state.claude_dir.join("plugins/installed_plugins.json")) {
        let mut map = BTreeMap::new();
        if let Some(plugins) = registry.get("plugins").and_then(Value::as_object) {
            for (key, entries) in plugins {
                let mut paths = Vec::new();
                for entry in entries.as_array().into_iter().flatten() {
                    let Some(path) = entry.get("installPath").and_then(Value::as_str) else {
                        continue;
                    };
                    let path = canonical(Path::new(path));
                    // Claude Code writes `scope`; entries without one are user installs.
                    let scope = entry.get("scope").and_then(Value::as_str).unwrap_or("user");
                    state.claude_scopes.insert(path.clone(), scope.to_owned());
                    paths.push(path);
                }
                map.insert(key.clone(), paths);
            }
        }
        state.claude_registry = Some(map);
    }
    for name in ["settings.json", "settings.local.json"] {
        let Some(settings) = read_json(&state.claude_dir.join(name)) else {
            continue;
        };
        if let Some(enabled) = settings.get("enabledPlugins").and_then(Value::as_object) {
            for (key, value) in enabled {
                if let Some(flag) = value.as_bool() {
                    state.claude_enabled.insert(key.clone(), flag);
                }
            }
        }
        let deny = settings
            .get("permissions")
            .and_then(|permissions| permissions.get("deny"))
            .and_then(Value::as_array);
        for rule in deny.into_iter().flatten().filter_map(Value::as_str) {
            if let Some(name) = rule
                .strip_prefix("Skill(")
                .and_then(|rest| rest.strip_suffix(')'))
            {
                state.claude_denied_skills.insert(name.trim().to_owned());
            }
        }
        // https://code.claude.com/docs/en/skills: `"off"` hides a skill.
        if let Some(overrides) = settings.get("skillOverrides").and_then(Value::as_object) {
            for (skill, value) in overrides {
                if value.as_str() == Some("off") {
                    state.claude_skills_off.insert(skill.clone());
                } else {
                    state.claude_skills_off.remove(skill);
                }
            }
        }
    }

    // Claude Code: user, then project settings; Gemini CLI: user, then
    // workspace settings (later files add to the lists).
    let workspaces: Vec<PathBuf> = workspace_roots(&walk.options)
        .iter()
        .map(|root| absolutize(root, &c.cwd))
        .collect();
    let mut claude_settings_files: Vec<PathBuf> = ["settings.json", "settings.local.json"]
        .iter()
        .map(|name| state.claude_dir.join(name))
        .collect();
    let gemini_home = env_path(c, "GEMINI_CLI_HOME").unwrap_or_else(|| c.home.clone());
    let mut gemini_settings_files = vec![gemini_home.join(".gemini/settings.json")];
    let mut qwen_settings_files = vec![c.home.join(".qwen/settings.json")];
    for root in &workspaces {
        for name in ["settings.json", "settings.local.json"] {
            claude_settings_files.push(root.join(".claude").join(name));
        }
        gemini_settings_files.push(root.join(".gemini/settings.json"));
        qwen_settings_files.push(root.join(".qwen/settings.json"));
    }
    for (client, set) in [
        ("gemini-cli", &mut state.gemini_skills_off),
        ("qwen-code", &mut state.qwen_skills_off),
        ("crush", &mut state.crush_skills_off),
    ] {
        let Some(file) = skill_switch_file(c, client) else {
            continue;
        };
        state.switch_files.insert(client.to_owned(), file.clone());
        let Some(config) = read_json(&file) else {
            continue;
        };
        let key: &[&str] = if client == "crush" {
            &["options", "disabled_skills"]
        } else {
            &["skills", "disabled"]
        };
        set.extend(string_list(&config, key));
    }
    for file in qwen_settings_files {
        if let Some(settings) = read_json(&file) {
            for name in string_list(&settings, &["mcp", "excluded"]) {
                state.qwen_excluded.insert(name, file.clone());
            }
        }
    }
    for file in claude_settings_files {
        let Some(settings) = read_json(&file) else {
            continue;
        };
        let names = settings
            .get("disabledMcpjsonServers")
            .and_then(Value::as_array);
        for name in names.into_iter().flatten().filter_map(Value::as_str) {
            state
                .claude_mcpjson_disabled
                .insert(name.to_owned(), file.clone());
        }
    }
    for file in gemini_settings_files {
        let Some(settings) = read_json(&file) else {
            continue;
        };
        let Some(mcp) = settings.get("mcp") else {
            continue;
        };
        let list = |key: &str| -> Vec<String> {
            mcp.get(key)
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect()
        };
        for name in list("excluded") {
            state.gemini_excluded.insert(name, file.clone());
        }
        let allowed = list("allowed");
        if !allowed.is_empty() {
            state.gemini_allowed = Some((allowed.into_iter().collect(), file.clone()));
        }
    }

    if let Some(config) = read_toml(&state.codex_config) {
        if let Some(plugins) = config.get("plugins").and_then(toml::Value::as_table) {
            for (key, entry) in plugins {
                let enabled = entry
                    .get("enabled")
                    .and_then(toml::Value::as_bool)
                    .unwrap_or(true);
                state.codex_plugins.insert(key.clone(), enabled);
            }
        }
        let overrides = config
            .get("skills")
            .and_then(|skills| skills.get("config"))
            .and_then(toml::Value::as_array);
        for entry in overrides.into_iter().flatten() {
            let Some(enabled) = entry.get("enabled").and_then(toml::Value::as_bool) else {
                continue;
            };
            if let Some(path) = entry.get("path").and_then(toml::Value::as_str) {
                let path = absolutize(Path::new(path), &state.codex_home);
                state.codex_skill_paths.insert(canonical(&path), enabled);
            } else if let Some(name) = entry.get("name").and_then(toml::Value::as_str) {
                state.codex_skill_names.insert(name.to_owned(), enabled);
            }
        }
    }

    let opencode_dir = xdg_config(c).join("opencode");
    for name in ["opencode.json", "opencode.jsonc"] {
        let path = opencode_dir.join(name);
        let Some(config) = read_json(&path) else {
            continue;
        };
        state.opencode_config = Some(path);
        match config
            .get("permission")
            .and_then(|permission| permission.get("skill"))
        {
            Some(Value::Object(rules)) => {
                for (pattern, action) in rules {
                    if let Some(action) = action.as_str() {
                        state
                            .opencode_skill_rules
                            .push((pattern.clone(), action.to_owned()));
                    }
                }
            }
            Some(Value::String(action)) => {
                state
                    .opencode_skill_rules
                    .push(("*".into(), action.clone()));
            }
            _ => {}
        }
        break;
    }

    state.distro_roots.push((
        PathBuf::from("/usr/share/omarchy/default/agents/skills"),
        "omarchy",
    ));
    if let Some(base) = c.env.get("OMARCHY_PATH").filter(|v| !v.trim().is_empty()) {
        let root = absolutize(Path::new(base), &c.cwd).join("default/agents/skills");
        state.distro_roots.push((canonical(&root), "omarchy"));
    }
    state
}

/// Clients with a documented per-skill switch Loadglass writes:
/// Codex `[[skills.config]]`, Claude Code `skillOverrides`, Gemini CLI and
/// Qwen Code `skills.disabled`, Crush `options.disabled_skills`.
pub const SKILL_SWITCH_CLIENTS: &[&str] = &["claude", "codex", "crush", "gemini-cli", "qwen-code"];

/// The user configuration file that holds `client`'s per-skill switch.
pub fn skill_switch_file(c: &HostContext, client: &str) -> Option<PathBuf> {
    match client {
        "codex" => Some(
            env_path(c, "CODEX_HOME")
                .unwrap_or_else(|| c.home.join(".codex"))
                .join("config.toml"),
        ),
        "claude" => Some(
            env_path(c, "CLAUDE_CONFIG_DIR")
                .unwrap_or_else(|| c.home.join(".claude"))
                .join("settings.json"),
        ),
        "gemini-cli" => Some(
            env_path(c, "GEMINI_CLI_HOME")
                .unwrap_or_else(|| c.home.clone())
                .join(".gemini/settings.json"),
        ),
        "qwen-code" => Some(c.home.join(".qwen/settings.json")),
        "crush" => Some(xdg_config(c).join("crush/crush.json")),
        _ => None,
    }
}

fn string_list(value: &Value, path: &[&str]) -> Vec<String> {
    let mut node = Some(value);
    for key in path {
        node = node.and_then(|v| v.get(key));
    }
    node.and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(str::to_owned)
        .collect()
}

/// Whether `client`'s own configuration turns `skill` off.
fn skill_off_for(state: &ClientState, client: &str, skill: &SkillRecord) -> bool {
    let name = skill.name.as_str();
    match client {
        "codex" => {
            state
                .codex_skill_paths
                .get(&canonical(Path::new(&skill.path)))
                .or_else(|| {
                    state
                        .codex_skill_paths
                        .get(&canonical(Path::new(&skill.canonical_path)))
                })
                .or_else(|| state.codex_skill_names.get(name))
                == Some(&false)
        }
        "claude" => {
            state.claude_denied_skills.contains(name) || state.claude_skills_off.contains(name)
        }
        // Only a skill in OpenCode's own folders is matched by its rules here.
        "opencode" => {
            skill.primary_client == "opencode"
                && opencode_rule(&state.opencode_skill_rules, name) == Some("deny")
        }
        "gemini-cli" => state.gemini_skills_off.contains(name),
        "qwen-code" => state.qwen_skills_off.contains(name),
        "crush" => state.crush_skills_off.contains(name),
        _ => false,
    }
}

/// The clients that load a skill: its owner and the clients that read its
/// folder for compatibility.
fn skill_readers(skill: &SkillRecord) -> Vec<String> {
    let mut readers: Vec<String> = Vec::new();
    for client in std::iter::once(&skill.primary_client).chain(&skill.compatible_clients) {
        if client != "shared" && !readers.contains(client) {
            readers.push(client.clone());
        }
    }
    readers
}

fn plugin_key(plugin: &PluginRecord) -> Option<String> {
    plugin
        .marketplace_name
        .as_ref()
        .map(|market| format!("{}@{}", plugin.name, market))
}

fn plugin_control(state: &ClientState, plugin: &mut PluginRecord) -> ControlRecord {
    let path = PathBuf::from(&plugin.path);
    let key = plugin_key(plugin);
    let mut control = ControlRecord {
        installed_by: "user".into(),
        group: None,
        linked_from: None,
        installer: None,
        state: "installed".into(),
        enabled: None,
        can_disable: "unknown".into(),
        can_remove: "yes".into(),
        how: None,
        config_path: None,
        plugin_id: None,
        disabled_for: None,
        manage_actions: Vec::new(),
        toggle_for: None,
    };
    if !plugin.is_installed {
        control.state = "inactive".into();
        control.can_remove = "no".into();
        control.how = Some("Catalog entry only; install it from the client to use it".into());
        return control;
    }
    match plugin.client.as_str() {
        "claude" if path.starts_with(state.claude_dir.join("plugins/cache")) => {
            control.can_disable = "yes".into();
            control.config_path = Some(state.claude_settings.display().to_string());
            let registered = key.as_ref().and_then(|key| {
                state
                    .claude_registry
                    .as_ref()
                    .map(|registry| registry.get(key))
            });
            match registered {
                // No registry file: keep cache evidence, but do not guess.
                None => {}
                Some(None) => mark_stale(
                    plugin,
                    &mut control,
                    "Not listed in Claude's installed_plugins.json",
                ),
                Some(Some(paths)) if !paths.is_empty() && !paths.contains(&canonical(&path)) => {
                    mark_stale(
                        plugin,
                        &mut control,
                        "An older cached version; Claude uses another installed version",
                    )
                }
                Some(Some(_)) => {
                    let enabled = key
                        .as_ref()
                        .and_then(|key| state.claude_enabled.get(key))
                        .copied();
                    set_enabled(&mut control, enabled);
                    let key = key.clone().unwrap_or_default();
                    let scope = state
                        .claude_scopes
                        .get(&canonical(&path))
                        .map_or("user", String::as_str);
                    if scope == "user" {
                        offer_toggle(&mut control, true);
                        control.how = Some(format!(
                            "Run `claude plugin disable {key}` (or /plugin in Claude Code), or set enabledPlugins[\"{key}\"] = false in settings.json"
                        ));
                    } else {
                        // Project and local installs belong to one project;
                        // its own settings decide, so no command is offered.
                        control.how = Some(format!(
                            "Installed for one project ({scope} scope): run `claude plugin disable {key} --scope {scope}` in that project"
                        ));
                    }
                }
            }
        }
        "codex" if path.starts_with(state.codex_home.join("plugins/cache")) => {
            let market = plugin.marketplace_name.clone().unwrap_or_default();
            if CODEX_HARNESS_MARKETPLACES.contains(&market.as_str()) {
                control.installed_by = "harness".into();
                control.installer = Some("codex".into());
                control.can_remove = "no".into();
            }
            control.can_disable = "yes".into();
            control.config_path = Some(state.codex_config.display().to_string());
            match key.as_ref().and_then(|key| state.codex_plugins.get(key)) {
                Some(enabled) => {
                    set_enabled(&mut control, Some(*enabled));
                    // `codex plugin remove` (verified on codex-cli 0.174.0);
                    // Codex has no command to disable one, only /plugins and
                    // config.toml.
                    if control.can_remove == "yes" {
                        control.manage_actions.push("remove".into());
                    }
                    control.how = Some(format!(
                        "Set enabled = false under [plugins.\"{}\"] in Codex config.toml",
                        key.clone().unwrap_or_default()
                    ));
                }
                None => mark_stale(
                    plugin,
                    &mut control,
                    "Cached by Codex but not enabled in config.toml",
                ),
            }
        }
        "copilot" if path.starts_with(&state.copilot_plugins) => {
            // installed-plugins/<marketplace>/<name>; direct installs have no
            // marketplace folder and are named by their bare name.
            if plugin.marketplace_name.is_none() {
                plugin.marketplace_name = path
                    .strip_prefix(&state.copilot_plugins)
                    .ok()
                    .filter(|rest| rest.components().count() == 2)
                    .and_then(|rest| rest.components().next())
                    .and_then(|market| market.as_os_str().to_str())
                    .filter(|market| !market.starts_with('_'))
                    .map(str::to_owned);
            }
            control.can_disable = "yes".into();
            let enabled = plugin_key(plugin)
                .and_then(|key| state.copilot_enabled.get(&key))
                .or_else(|| state.copilot_enabled.get(&plugin.name))
                .copied();
            set_enabled(&mut control, enabled);
            offer_toggle(&mut control, true);
            let selector = plugin_key(plugin).unwrap_or_else(|| plugin.name.clone());
            control.how = Some(format!(
                "Run `copilot plugin disable {selector}`; `copilot plugin uninstall {selector}` removes it"
            ));
        }
        "gemini-cli" if plugin.scope == "global" && path.starts_with(&state.gemini_extensions) => {
            control.can_disable = "yes".into();
            let enabled = state.gemini_enablement.as_ref().map(|rules| {
                gemini_enabled(
                    rules.get(&plugin.name).map_or(&[][..], Vec::as_slice),
                    &state.gemini_home,
                )
            });
            set_enabled(&mut control, enabled);
            offer_toggle(&mut control, true);
            control.how = Some(format!(
                "Run `gemini extensions disable {}`; `gemini extensions uninstall {}` removes it",
                plugin.name, plugin.name
            ));
        }
        // Marketplace installs: the Grok Build desktop app (formerly Cursor)
        // and Grok Bot share `~/.cursor/plugins`, and the disk does not
        // record which one installed a plugin, so both are named. They keep
        // their own list and can download a deleted cache folder again;
        // there is no command, only their UI.
        "cursor" if path.starts_with(&state.cursor_cache) => {
            control.can_disable = "in-client".into();
            control.can_remove = "in-client".into();
            control.installer = Some(CURSOR_PLUGIN_APPS.into());
            control.how = Some(format!(
                "Installed from {CURSOR_PLUGIN_APPS} (the disk does not record which). In that app: Settings → Plugins, then switch {} off or choose Uninstall. Deleting the cache folder does not remove it",
                plugin.name
            ));
        }
        _ => {}
    }
    control
}

/// Offer `remove` (when `with_remove`) and the toggle that fits the state:
/// `enable` while it is off, otherwise `disable`. When the agent's state
/// cannot be read, only `disable` is offered, never both.
fn offer_toggle(control: &mut ControlRecord, with_remove: bool) {
    if with_remove {
        control.manage_actions.push("remove".into());
    }
    if control.state == "disabled" {
        control.manage_actions.push("enable".into());
    } else {
        control.manage_actions.push("disable".into());
    }
}

/// Copilot CLI keeps installed plugins in `config.json` (`installedPlugins`,
/// each with `name`, `marketplace` and `enabled`) and the declarative
/// `enabledPlugins` map in `settings.json`.
fn load_copilot_enabled(home: &Path, out: &mut BTreeMap<String, bool>) {
    if let Some(config) = read_json(&home.join("config.json")) {
        let list = config
            .get("installedPlugins")
            .or_else(|| config.get("installed_plugins"))
            .and_then(Value::as_array);
        for entry in list.into_iter().flatten() {
            let (Some(name), Some(enabled)) = (
                entry.get("name").and_then(Value::as_str),
                entry.get("enabled").and_then(Value::as_bool),
            ) else {
                continue;
            };
            match entry.get("marketplace").and_then(Value::as_str) {
                Some(market) if !market.is_empty() => {
                    out.insert(format!("{name}@{market}"), enabled);
                }
                _ => {
                    out.insert(name.to_owned(), enabled);
                }
            }
        }
    }
    if let Some(settings) = read_json(&home.join("settings.json")) {
        if let Some(map) = settings.get("enabledPlugins").and_then(Value::as_object) {
            for (key, value) in map {
                if let Some(flag) = value.as_bool() {
                    out.insert(key.clone(), flag);
                }
            }
        }
    }
}

/// A missing file means every extension is on (Gemini's default); a file
/// that exists but does not parse means the state is unknown.
fn load_gemini_enablement(file: &Path) -> Option<BTreeMap<String, Vec<String>>> {
    if !file.exists() {
        return Some(BTreeMap::new());
    }
    let value = read_json(file)?;
    let mut rules = BTreeMap::new();
    for (name, entry) in value.as_object()? {
        let overrides = entry
            .get("overrides")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .map(str::to_owned)
            .collect();
        rules.insert(name.clone(), overrides);
    }
    Some(rules)
}

/// Gemini's own rule: extensions are on by default, and the last override
/// matching the folder wins. `!` disables; a trailing `*` covers subfolders.
fn gemini_enabled(overrides: &[String], home: &Path) -> bool {
    let mut folder = home.display().to_string();
    if !folder.ends_with('/') {
        folder.push('/');
    }
    let mut enabled = true;
    for rule in overrides {
        let (disable, rule) = match rule.strip_prefix('!') {
            Some(rest) => (true, rest),
            None => (false, rule.as_str()),
        };
        let (subdirs, base) = match rule.strip_suffix('*') {
            Some(base) => (true, base),
            None => (false, rule),
        };
        let mut base = base.to_owned();
        if !base.ends_with('/') {
            base.push('/');
        }
        let matches = if subdirs {
            folder.starts_with(&base)
        } else {
            folder == base
        };
        if matches {
            enabled = !disable;
        }
    }
    enabled
}

fn mark_stale(plugin: &mut PluginRecord, control: &mut ControlRecord, why: &str) {
    control.manage_actions.clear();
    plugin.is_installed = false;
    plugin.enabled = None;
    control.state = "inactive".into();
    control.enabled = None;
    control.can_disable = "no".into();
    control.can_remove = "yes".into();
    control.how = Some(format!(
        "{why}. Safe to ignore; the client does not load it"
    ));
}

fn set_enabled(control: &mut ControlRecord, enabled: Option<bool>) {
    control.enabled = enabled;
    control.state = match enabled {
        Some(true) => "active",
        Some(false) => "disabled",
        None => "installed",
    }
    .into();
}

fn owning_plugin<'a>(
    plugins: &'a [PluginRecord],
    client: &str,
    path: &str,
) -> Option<&'a PluginRecord> {
    let path = Path::new(path);
    plugins
        .iter()
        .filter(|plugin| plugin.client == client)
        .filter(|plugin| path.starts_with(&plugin.path))
        .max_by_key(|plugin| plugin.path.len())
}

fn inherit_plugin(control: &mut ControlRecord, plugin: &PluginRecord) {
    let parent = plugin.control.as_ref();
    control.installed_by = match parent.map(|p| p.installed_by.as_str()) {
        Some("harness") => "harness".into(),
        _ => "plugin".into(),
    };
    control.installer = Some(plugin.name.clone());
    control.plugin_id = Some(plugin.id.clone());
    control.state = parent.map_or("installed".into(), |p| p.state.clone());
    control.enabled = parent.and_then(|p| p.enabled);
    control.can_disable = "via-plugin".into();
    control.can_remove = "via-plugin".into();
    control.config_path = parent.and_then(|p| p.config_path.clone());
    control.how = Some(format!(
        "Comes with the {} plugin; disable or uninstall that plugin",
        plugin.name
    ));
}

/// Who put a skill (not from a plugin) on this machine. Evidence, in order:
///
/// 1. Its real file is in a distro root (Omarchy), or a symlink resolves
///    into `/usr/share`, `/opt`, or `/nix/store`: `distro`.
/// 2. A client ships it (Codex `.system`, Grok Build `bundled`): `harness`.
/// 3. A system-scope source: `distro`.
/// 4. A skills CLI lock entry: `skills-cli` (the lock's source is shown).
/// 5. Synced from claude.ai (`~/.claude/skills/synced`): `sync`, its own
///    "From your Claude account" group, whoever authored it.
/// 6. A real folder in the shared `~/.agents/skills` with no lock entry, or
///    a symlink that resolves into one: `user` (put there by hand, or by a
///    repo's own install script) when you own the folder, else `unknown`.
///    A link into the shared root says nothing more than the folder it
///    points at, so it gets no `linkedFrom`.
/// 7. Reached through any other symlink whose target you own: `user`, with
///    `linkedFrom` naming the folder. A target someone else owns: `unknown`.
/// 8. A real folder in a client's own skill folder (`~/.claude/skills`,
///    `~/.codex/skills`, …), a project, or a `--skill-root`: `user`. Those
///    are where people write skills by hand, and no tool we know drops
///    skills there without a lock or a plugin.
fn attribute_skill(state: &ClientState, skill: &SkillRecord, control: &mut ControlRecord) {
    let path = Path::new(&skill.path);
    let canonical_path = Path::new(&skill.canonical_path);
    // A link below the home, not the home itself being a link.
    let unlinked_path = path
        .strip_prefix(&state.given_home)
        .map_or_else(|_| path.to_path_buf(), |rest| state.home.join(rest));
    let linked = skill.is_symlink && canonical_path != unlinked_path;
    if let Some((_, distro)) = state
        .distro_roots
        .iter()
        .find(|(root, _)| canonical_path.starts_with(root))
    {
        control.installed_by = "distro".into();
        control.installer = Some((*distro).into());
        control.can_remove = "via-owner".into();
    } else if let Some(installer) = linked
        .then(|| system_link_owner(canonical_path))
        .flatten()
        // Software you put in /opt yourself is still yours.
        .filter(|_| {
            !(canonical_path.starts_with("/opt") && owned_by_home_user(canonical_path, &state.home))
        })
    {
        control.installed_by = "distro".into();
        control.installer = installer.map(str::to_owned);
        control.can_remove = "via-owner".into();
    } else if skill.primary_client == "codex"
        && path.starts_with(state.codex_home.join("skills/.system"))
    {
        control.installed_by = "harness".into();
        control.installer = Some("codex".into());
        control.can_remove = "no".into();
    } else if skill.primary_client == "grok-build"
        && path.starts_with(state.grok_home.join("bundled/skills"))
    {
        // Shipped inside the Grok Build TUI and replaced by its updater.
        control.installed_by = "harness".into();
        control.installer = Some("grok-build".into());
        control.can_remove = "no".into();
    } else if skill.origin == "system" {
        control.installed_by = "distro".into();
        control.can_remove = "via-owner".into();
    } else if skill.lockfile_provenance.is_some() {
        control.installed_by = "skills-cli".into();
        control.installer = Some("skills".into());
    } else if path.starts_with(state.claude_dir.join("skills/synced")) {
        // claude.ai pushes Anthropic's own skills to every account and the
        // user's uploads alike; both come from the account, not from you
        // on this machine and not from Claude Code.
        control.installed_by = "sync".into();
        control.installer = Some("claude.ai".into());
        control.can_remove = "via-owner".into();
    } else if canonical_path.starts_with(&state.agents_root) {
        // In the shared root without a lock entry, reached directly or
        // through a link: yours when you own the folder.
        let folder = link_source(canonical_path);
        if !owned_by_home_user(folder, &state.home) {
            control.installed_by = "unknown".into();
        }
    } else if linked {
        let target = link_source(canonical_path);
        if owned_by_home_user(target, &state.home) {
            control.linked_from = Some(tilde(target, &state.home));
        } else {
            control.installed_by = "unknown".into();
        }
    }
}

/// What a linked skill points at: the skill folder when the link resolves to
/// a `SKILL.md`, else the file itself (a `SKILL.md` link to `notes/review.md`
/// names that file, not all of `notes/`).
pub(crate) fn link_source(canonical_skill: &Path) -> &Path {
    match (canonical_skill.file_name(), canonical_skill.parent()) {
        (Some(name), Some(parent)) if name.eq_ignore_ascii_case("SKILL.md") => parent,
        _ => canonical_skill,
    }
}

/// A symlink target that a package manager owns, and its name when the
/// path says it.
pub(crate) fn system_link_owner(target: &Path) -> Option<Option<&'static str>> {
    if target.starts_with("/nix/store") {
        Some(Some("nix"))
    } else if target.starts_with("/usr/share") || target.starts_with("/opt") {
        Some(None)
    } else {
        None
    }
}

/// Whether `target` belongs to the person whose home was scanned: the same
/// owner as the home folder (on Unix), else inside it.
fn owned_by_home_user(target: &Path, home: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if let (Ok(target), Ok(home)) = (fs::metadata(target), fs::metadata(home)) {
            return target.uid() == home.uid();
        }
    }
    target.starts_with(home)
}

/// `path` with the home folder shortened to `~`.
pub(crate) fn tilde(path: &Path, home: &Path) -> String {
    match path.strip_prefix(home) {
        Ok(rest) if rest.as_os_str().is_empty() => "~".into(),
        Ok(rest) => format!("~/{}", rest.display()),
        Err(_) => path.display().to_string(),
    }
}

/// Write each record's owner group (`control.group`) once its control
/// evidence is final.
pub(crate) fn assign_groups(walk: &mut WalkContext) {
    let controls = walk
        .skills
        .iter_mut()
        .map(|skill| &mut skill.control)
        .chain(walk.mcps.iter_mut().map(|mcp| &mut mcp.control))
        .chain(walk.plugins.iter_mut().map(|plugin| &mut plugin.control));
    for control in controls.flatten() {
        control.group = Some(crate::owners::owner_group(control).into());
    }
}

fn skill_control(
    state: &ClientState,
    plugins: &[PluginRecord],
    skill: &SkillRecord,
) -> ControlRecord {
    let mut control = ControlRecord {
        installed_by: "user".into(),
        group: None,
        linked_from: None,
        installer: None,
        state: "active".into(),
        enabled: None,
        can_disable: "unknown".into(),
        can_remove: "yes".into(),
        how: None,
        config_path: None,
        plugin_id: None,
        disabled_for: None,
        manage_actions: Vec::new(),
        toggle_for: None,
    };
    if let Some(plugin) = owning_plugin(plugins, &skill.primary_client, &skill.path)
        .or_else(|| owning_plugin(plugins, &skill.primary_client, &skill.canonical_path))
    {
        inherit_plugin(&mut control, plugin);
        if control.state == "installed" {
            control.state = "active".into();
        }
        return control;
    }
    let path = Path::new(&skill.path);
    let canonical_path = Path::new(&skill.canonical_path);
    attribute_skill(state, skill, &mut control);

    let name = skill.name.as_str();
    match skill.primary_client.as_str() {
        "codex" => {
            control.can_disable = "yes".into();
            control.config_path = Some(state.codex_config.display().to_string());
            let enabled = state
                .codex_skill_paths
                .get(&canonical(path))
                .or_else(|| state.codex_skill_paths.get(&canonical(canonical_path)))
                .or_else(|| state.codex_skill_names.get(name))
                .copied();
            apply_skill_enabled(&mut control, enabled);
            control.how = Some(format!(
                "Add [[skills.config]] name = \"{name}\" enabled = false to Codex config.toml"
            ));
        }
        "claude" => {
            control.can_disable = "yes".into();
            control.config_path = Some(state.claude_settings.display().to_string());
            if skill_off_for(state, "claude", skill) {
                apply_skill_enabled(&mut control, Some(false));
            }
            control.how = Some(format!(
                "Set skillOverrides[\"{name}\"] = \"off\" in Claude settings.json"
            ));
        }
        client @ ("gemini-cli" | "qwen-code" | "crush") => {
            control.can_disable = "yes".into();
            control.config_path = state
                .switch_files
                .get(client)
                .map(|path| path.display().to_string());
            if skill_off_for(state, client, skill) {
                apply_skill_enabled(&mut control, Some(false));
            }
            control.how = Some(if client == "crush" {
                format!("Add \"{name}\" to options.disabled_skills in crush.json")
            } else {
                format!("Add \"{name}\" to skills.disabled in settings.json")
            });
        }
        "opencode" => {
            control.can_disable = "yes".into();
            control.config_path = state
                .opencode_config
                .as_ref()
                .map(|p| p.display().to_string());
            if let Some(action) = opencode_rule(&state.opencode_skill_rules, name) {
                apply_skill_enabled(&mut control, Some(action != "deny"));
            }
            control.how = Some(format!(
                "Set permission.skill[\"{name}\"] = \"deny\" in opencode.json"
            ));
        }
        "shared" => {
            control.can_disable = "per-client".into();
            control.how =
                Some("Read by several clients; disable it in each client's own config".into());
        }
        _ => {}
    }
    if control.installer.as_deref() == Some("skills") {
        let global = skill
            .lockfile_provenance
            .as_ref()
            .and_then(|lock| lock.lock_scope.as_deref())
            == Some("global");
        let removal = format!(
            "Remove with `npx skills remove {}{name}`",
            if global { "-g " } else { "" }
        );
        control.how = Some(match control.how.take() {
            Some(how) => format!("{how}. {removal}"),
            None => removal,
        });
    }
    if control.can_remove == "via-owner" {
        let owner = control
            .installer
            .clone()
            .unwrap_or_else(|| "its owner".into());
        let removal = format!("Removing the files is undone when {owner} updates");
        control.how = Some(match control.how.take() {
            Some(how) => format!("{how}. {removal}"),
            None => removal,
        });
    }
    // A skill disable lives in one client's own config (Codex
    // `config.toml`, Claude `skillOverrides`/`permissions.deny`, ...).
    // Other clients that read the same folder do not read that config, so
    // only the clients whose config says so skip it.
    let readers = skill_readers(skill);
    let off: Vec<String> = readers
        .iter()
        .filter(|client| skill_off_for(state, client, skill))
        .cloned()
        .collect();
    if control.state == "disabled" || !off.is_empty() {
        control.state = "disabled".into();
        control.disabled_for = Some(if off.is_empty() {
            vec![skill.primary_client.clone()]
        } else {
            off
        });
    }
    let switchable: Vec<String> = readers
        .into_iter()
        .filter(|client| SKILL_SWITCH_CLIENTS.contains(&client.as_str()))
        .collect();
    if !switchable.is_empty() {
        control.toggle_for = Some(switchable);
    }
    control
}

/// A skill some agents have off stays `active` while an installed agent
/// still loads it; `disabledFor` names the agents that have it off. Only a
/// skill no installed reader loads is `disabled`.
pub(crate) fn settle_shared_state(skills: &mut [SkillRecord], detected: &[String]) {
    for skill in skills {
        let readers = skill_readers(skill);
        let Some(control) = skill.control.as_mut() else {
            continue;
        };
        if control.state != "disabled" || control.plugin_id.is_some() {
            continue;
        }
        let Some(off) = control.disabled_for.as_ref() else {
            continue;
        };
        let still_loaded = readers
            .iter()
            .any(|client| detected.contains(client) && !off.contains(client));
        if still_loaded {
            control.state = "active".into();
        }
    }
}

fn apply_skill_enabled(control: &mut ControlRecord, enabled: Option<bool>) {
    if let Some(enabled) = enabled {
        control.enabled = Some(enabled);
        control.state = if enabled { "active" } else { "disabled" }.into();
    }
}

/// OpenCode applies the most specific matching pattern; `*` is a wildcard.
fn opencode_rule<'a>(rules: &'a [(String, String)], name: &str) -> Option<&'a str> {
    rules
        .iter()
        .filter(|(pattern, _)| wildcard_match(pattern, name))
        .max_by_key(|(pattern, _)| pattern.replace('*', "").len())
        .map(|(_, action)| action.as_str())
}

fn wildcard_match(pattern: &str, value: &str) -> bool {
    match pattern.split_once('*') {
        None => pattern == value,
        Some((prefix, rest)) => {
            value.starts_with(prefix)
                && (rest.is_empty()
                    || (0..=value.len() - prefix.len()).any(|i| {
                        value
                            .get(prefix.len() + i..)
                            .is_some_and(|tail| wildcard_match(rest, tail))
                    }))
        }
    }
}

fn mcp_control(state: &ClientState, plugins: &[PluginRecord], mcp: &McpRecord) -> ControlRecord {
    let mut control = ControlRecord {
        installed_by: "user".into(),
        group: None,
        linked_from: None,
        installer: None,
        state: "active".into(),
        enabled: None,
        can_disable: "unknown".into(),
        can_remove: "yes".into(),
        how: None,
        config_path: Some(mcp.path.clone()),
        plugin_id: None,
        disabled_for: None,
        manage_actions: Vec::new(),
        toggle_for: None,
    };
    if let Some(plugin) = owning_plugin(plugins, &mcp.client, &mcp.path) {
        inherit_plugin(&mut control, plugin);
        if control.state == "installed" {
            control.state = "active".into();
        }
        if mcp.status == "disabled" {
            control.state = "disabled".into();
            control.enabled = Some(false);
        }
        return control;
    }
    if mcp.origin == "system" {
        control.installed_by = "distro".into();
        control.can_remove = "via-owner".into();
    }
    if mcp.status == "disabled" {
        control.state = "disabled".into();
        control.enabled = Some(false);
    }
    let file = Path::new(&mcp.path)
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("its config file")
        .to_owned();
    let name = &mcp.name;
    let how = match mcp.client.as_str() {
        "codex" => Some(format!(
            "Set enabled = false under [mcp_servers.{name}] in {file}"
        )),
        "opencode" => Some(format!("Set mcp.{name}.enabled = false in {file}")),
        "claude" => Some(format!(
            "Toggle it in Claude Code with `/mcp`, or remove \"{name}\" from {file}"
        )),
        "cursor" => Some(format!(
            "Toggle it in Grok Build Settings → MCP, or remove \"{name}\" from {file}"
        )),
        "vscode" | "copilot" => Some(format!("Remove or comment out \"{name}\" in {file}")),
        _ => None,
    };
    control.can_disable = match mcp.client.as_str() {
        "codex" | "opencode" | "claude" | "cursor" => "yes",
        _ => "unknown",
    }
    .into();
    control.how = how;
    // Settings that switch a configured server off without editing it.
    let short = |path: &Path| {
        path.file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("settings")
            .to_owned()
    };
    let switched_off = match mcp.client.as_str() {
        "claude" if file == ".mcp.json" => state.claude_mcpjson_disabled.get(name).map(|path| {
            (
                path,
                format!(
                    "Remove \"{name}\" from disabledMcpjsonServers in {}",
                    short(path)
                ),
            )
        }),
        "qwen-code" => state.qwen_excluded.get(name).map(|path| {
            (
                path,
                format!("Remove \"{name}\" from mcp.excluded in {}", short(path)),
            )
        }),
        "gemini-cli" => state
            .gemini_excluded
            .get(name)
            .map(|path| {
                (
                    path,
                    format!("Remove \"{name}\" from mcp.excluded in {}", short(path)),
                )
            })
            .or_else(|| {
                state
                    .gemini_allowed
                    .as_ref()
                    .filter(|(allowed, _)| !allowed.contains(name))
                    .map(|(_, path)| {
                        (
                            path,
                            format!("Add \"{name}\" to mcp.allowed in {}", short(path)),
                        )
                    })
            }),
        _ => None,
    };
    if let Some((path, how)) = switched_off {
        control.state = "disabled".into();
        control.enabled = Some(false);
        control.can_disable = "yes".into();
        control.config_path = Some(path.display().to_string());
        control.how = Some(how);
        // These lists live in one client's settings; other clients that
        // read the same server file still start it.
        control.disabled_for = Some(vec![mcp.client.clone()]);
    }
    if mcp.origin != "system" && mcp_switch(&mcp.client, &file).is_some() {
        control.toggle_for = Some(vec![mcp.client.clone()]);
    }
    control
}

/// How a client documents turning one MCP server off without removing it,
/// for servers configured in `file`. `None` when it documents no switch
/// Loadglass can write.
pub fn mcp_switch(client: &str, file: &str) -> Option<&'static str> {
    match client {
        // `enabled = false` under `[mcp_servers.<name>]`.
        "codex" if file.ends_with(".toml") => Some("enabled-flag"),
        // OpenCode v1 `enabled: false`, v2 `disabled: true`, per entry.
        "opencode" => Some("enabled-flag"),
        // `"disabled": true` in the server entry.
        "kiro-cli" | "roo-code" | "factory-droid" | "antigravity" => Some("disabled-flag"),
        // Project `.mcp.json` servers: `disabledMcpjsonServers` in settings.
        "claude" if file == ".mcp.json" => Some("claude-mcpjson"),
        // `mcp.excluded` in the settings file that defines the server.
        "gemini-cli" | "qwen-code" => Some("excluded-list"),
        _ => None,
    }
}

fn canonical(path: &Path) -> PathBuf {
    fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

fn read_text(path: &Path) -> Option<String> {
    let metadata = fs::metadata(path).ok()?;
    if !metadata.is_file() || metadata.len() > MAX_CONFIG_BYTES {
        return None;
    }
    fs::read_to_string(path).ok()
}

fn read_json(path: &Path) -> Option<Value> {
    let text = read_text(path)?;
    serde_json::from_str(&crate::parser::strip_jsonc(&text)).ok()
}

fn read_toml(path: &Path) -> Option<toml::Value> {
    read_text(path)?.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::{gemini_enabled, load_gemini_enablement, wildcard_match};
    use std::path::Path;

    #[test]
    fn gemini_extensions_follow_the_last_matching_override() {
        let home = Path::new("/home/u");
        let rules = |list: &[&str]| list.iter().map(|r| (*r).to_owned()).collect::<Vec<_>>();
        assert!(gemini_enabled(&[], home), "on by default");
        assert!(!gemini_enabled(&rules(&["!/home/u/*"]), home));
        assert!(gemini_enabled(&rules(&["!/home/u/*", "/home/u/*"]), home));
        // A rule for one project does not change the user scope.
        assert!(gemini_enabled(&rules(&["!/home/u/work/app/"]), home));
        assert!(!gemini_enabled(&rules(&["!/*"]), home));
    }

    #[test]
    fn unreadable_gemini_enablement_is_unknown_and_missing_is_on() {
        let dir = std::env::temp_dir().join(format!("lg-gemini-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("extension-enablement.json");
        assert_eq!(load_gemini_enablement(&file), Some(Default::default()));
        std::fs::write(&file, "{not json").unwrap();
        assert_eq!(load_gemini_enablement(&file), None);
        std::fs::write(&file, r#"{"conductor":{"overrides":["!/home/u/*"]}}"#).unwrap();
        let rules = load_gemini_enablement(&file).unwrap();
        assert_eq!(rules["conductor"], vec!["!/home/u/*".to_owned()]);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn wildcard_patterns_match_like_opencode() {
        assert!(wildcard_match("*", "anything"));
        assert!(wildcard_match("internal-*", "internal-docs"));
        assert!(!wildcard_match("internal-*", "docs"));
        assert!(wildcard_match("a*c", "abbc"));
        assert!(wildcard_match("exact", "exact"));
        assert!(!wildcard_match("exact", "exactly"));
    }
}
