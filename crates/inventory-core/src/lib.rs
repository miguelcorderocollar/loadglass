//! Shared, read-only Skills and MCP inventory engine.
//!
//! The core deliberately has no process execution, networking, or UI
//! dependencies. Frontends provide a `ScanOptions` value and consume the
//! versioned `InventorySnapshot` contract.

pub mod agents;
mod control;
pub mod dedupe;
mod discovery;
mod frontmatter;
mod groups;
#[cfg(test)]
mod harness_tests;
mod model;
mod owners;
mod parser;
mod plugin_manage;
mod preferences;
pub mod reader;
mod registry;
mod scanner;
mod secrets;
pub use secrets::mask_secrets;
mod skillhash;
pub mod update;
mod util;
mod visibility;

pub use agents::{
    AGENTS, AgentInfo, agent_for_name, agent_info, agent_label, client_catalog, is_known_agent,
    snapshot_client,
};
pub use control::{SKILL_SWITCH_CLIENTS, mcp_switch, skill_switch_file};
pub use discovery::{discover_sources, global_skill_dir, registry_clients};
pub use model::{
    ClientInfoRecord, ContextCostRecord, ControlRecord, Diagnostic, HOME_PATH_OVERRIDES,
    HostContext, IdentityRecord, InventorySnapshot, MarketplaceRecord, McpRecord, PRODUCER_NAME,
    PluginRecord, Producer, ProgressEvent, SCHEMA_VERSION, ScanError, ScanLimits, ScanMetadata,
    ScanOptions, SkillGroupRecord, SkillLockProvenanceRecord, SkillRecord, SourceKind,
    SourceRecord, SourceSpec, isolate_env,
};
pub use owners::{OWNER_GROUPS, OwnerGroup, owner_group};
pub use parser::strip_jsonc;
pub use plugin_manage::{
    PLUGIN_ACTIONS, PluginCommand, agent_name, is_safe_plugin_name, manual_steps, plugin_command,
};
pub use preferences::{
    UpdatePrefs, apply_hidden_preference, load_hidden_clients, load_update_prefs, preferences_path,
    preferences_path_in, save_hidden_clients, save_update_prefs, scope_preferences_to_home,
    set_clients_hidden, show_all_clients,
};
pub use scanner::{is_informational_diagnostic, scan};
pub use visibility::hide_clients;

#[cfg(test)]
pub(crate) use parser::{mcp_details, parse_mcp_config, parse_toml_mcps};
pub use util::now_rfc3339;
#[cfg(test)]
pub(crate) use util::stable_id;

#[cfg(test)]
mod tests;
