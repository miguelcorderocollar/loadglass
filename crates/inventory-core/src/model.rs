//! Data model and scan configuration shared by every frontend.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, atomic::AtomicBool};
use std::time::Instant;
use thiserror::Error;

pub const SCHEMA_VERSION: u8 = 3;
// Keep the v3 producer identity stable across the executable rename. This
// lets existing snapshots remain consumable by the new `loadglass`
// command and by every frontend adapter.
pub const PRODUCER_NAME: &str = "skills-mcp";

fn default_plugin_installed() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct InventorySnapshot {
    #[serde(rename = "schemaVersion")]
    pub schema_version: u8,
    pub producer: Producer,
    pub scan: ScanMetadata,
    pub sources: Vec<SourceRecord>,
    pub skills: Vec<SkillRecord>,
    pub mcps: Vec<McpRecord>,
    pub plugins: Vec<PluginRecord>,
    pub marketplaces: Vec<MarketplaceRecord>,
    pub diagnostics: Vec<Diagnostic>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Producer {
    pub name: String,
    pub version: String,
    pub os: String,
    pub arch: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ScanMetadata {
    pub status: String,
    #[serde(rename = "startedAt")]
    pub started_at: String,
    #[serde(rename = "completedAt")]
    pub completed_at: String,
    pub cwd: String,
    /// Home directory the scan resolved user locations against (`--home`
    /// or the real home), so surfaces can print `~/…`. Absent in older
    /// snapshots.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub home: Option<String>,
    pub workspaces: Vec<String>,
    pub limits: ScanLimits,
    #[serde(rename = "scannedSources")]
    pub scanned_sources: usize,
    /// Clients found on this machine: every client with a present source,
    /// plus clients whose own data folder exists without a scanned source
    /// (Grok Bot reads `~/.cursor` but keeps `~/.grokbot`). Surfaces show
    /// icons and filters only for these. Absent in older snapshots.
    #[serde(
        rename = "detectedClients",
        default,
        skip_serializing_if = "Vec::is_empty"
    )]
    pub detected_clients: Vec<String>,
    /// Global skills directory of each detected client that has one: where
    /// `manage link` would put a skill for it. Absent in older snapshots.
    #[serde(
        rename = "clientSkillDirs",
        default,
        skip_serializing_if = "std::collections::BTreeMap::is_empty"
    )]
    pub client_skill_dirs: std::collections::BTreeMap<String, String>,
    /// Detected clients the user chose to hide (`hidden_clients` in the
    /// Loadglass config). Their records, sources, and diagnostics were
    /// removed from this snapshot and they are not in `detectedClients`.
    /// Absent when nothing is hidden and in older snapshots.
    #[serde(
        rename = "hiddenClients",
        default,
        skip_serializing_if = "Vec::is_empty"
    )]
    pub hidden_clients: Vec<String>,
    /// Every agent the inventory knows, with its display label, fixed
    /// two-letter mark, logo key, and the `manage` targets it supports.
    /// The one table every surface reads instead of keeping its own; it is
    /// a catalog, so it lists agents that are not installed or are hidden.
    /// Absent in older snapshots.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub clients: Vec<ClientInfoRecord>,
}

/// One agent in `scan.clients`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ClientInfoRecord {
    pub id: String,
    pub label: String,
    /// Two capital letters, unique across agents.
    pub mark: String,
    /// Logo file stem every surface shares (`<logo>.svg`).
    pub logo: String,
    /// `manage skills install|link` can target it (the skills CLI has an
    /// `--agent` for it).
    #[serde(rename = "skillsTarget")]
    pub skills_target: bool,
    /// `manage mcp add` can target it (add-mcp has an `--agent` for it).
    #[serde(rename = "mcpTarget")]
    pub mcp_target: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ScanLimits {
    #[serde(rename = "maxFileBytes")]
    pub max_file_bytes: u64,
    #[serde(rename = "maxEntriesPerSource")]
    pub max_entries_per_source: usize,
    #[serde(rename = "maxDepth")]
    pub max_depth: usize,
    #[serde(rename = "timeoutMs")]
    pub timeout_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SourceRecord {
    pub id: String,
    pub client: String,
    pub scope: String,
    pub origin: String,
    pub kind: String,
    pub path: String,
    #[serde(rename = "canonicalPath")]
    pub canonical_path: Option<String>,
    #[serde(rename = "workspaceName", skip_serializing_if = "Option::is_none")]
    pub workspace_name: Option<String>,
    #[serde(rename = "sourcePrecedence")]
    pub source_precedence: i32,
    pub status: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hint: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SkillRecord {
    pub id: String,
    pub name: String,
    pub summary: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    // `shared` means the discovery location does not establish a native
    // client owner. It is deliberately not rendered as a branded client.
    #[serde(rename = "primaryClient")]
    pub primary_client: String,
    #[serde(rename = "compatibleClients")]
    pub compatible_clients: Vec<String>,
    pub scope: String,
    pub status: String,
    pub path: String,
    #[serde(rename = "canonicalPath")]
    pub canonical_path: String,
    #[serde(rename = "workspaceName", skip_serializing_if = "Option::is_none")]
    pub workspace_name: Option<String>,
    #[serde(rename = "isSymlink")]
    pub is_symlink: bool,
    pub origin: String,
    #[serde(rename = "sourcePrecedence")]
    pub source_precedence: i32,
    pub fingerprint: String,
    // This is a per-scan, salted content identity used by frontends to group
    // exact copies without exposing a reusable hash of skill contents.
    #[serde(rename = "contentFingerprint", skip_serializing_if = "Option::is_none")]
    pub content_fingerprint: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub identity: Option<IdentityRecord>,
    #[serde(rename = "sourceHint", skip_serializing_if = "Option::is_none")]
    pub source_hint: Option<String>,
    #[serde(rename = "lockfileProvenance", skip_serializing_if = "Option::is_none")]
    pub lockfile_provenance: Option<SkillLockProvenanceRecord>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub control: Option<ControlRecord>,
    /// Mount, copy, and drift summary for skills sharing this name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<SkillGroupRecord>,
    /// Estimated prompt-context cost of this skill. Absent in older snapshots.
    #[serde(
        rename = "contextCost",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub context_cost: Option<ContextCostRecord>,
}

/// A rough, static estimate of how much model context a skill uses. Harnesses
/// that follow the Agent Skills format keep every skill's `name` and
/// `description` in context so the model can choose one; the rest of
/// `SKILL.md` loads only when the skill is used. Counts are characters / 4,
/// rounded up: not a tokenizer, and bundled resources are not counted.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ContextCostRecord {
    #[serde(rename = "alwaysOnTokens")]
    pub always_on_tokens: u64,
    #[serde(rename = "fullTokens")]
    pub full_tokens: u64,
    /// Always `chars/4` today.
    pub method: String,
}

impl ContextCostRecord {
    pub const METHOD: &'static str = "chars/4";

    /// `name` and `description` are the frontmatter values a harness lists;
    /// `full_text` is the whole `SKILL.md`.
    pub fn estimate(name: &str, description: &str, full_text: &str) -> Self {
        let tokens = |chars: usize| (chars as u64).div_ceil(4);
        Self {
            always_on_tokens: tokens(name.chars().count() + description.chars().count()),
            full_tokens: tokens(full_text.chars().count()),
            method: Self::METHOD.into(),
        }
    }
}

/// Identity evidence is separate from the path that happened to be scanned.
/// `nativeClient` is absent when a location is shared or otherwise does not
/// prove a single owner. Runtime availability is deliberately unobserved in
/// static scans.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct IdentityRecord {
    #[serde(rename = "nativeClient", skip_serializing_if = "Option::is_none")]
    pub native_client: Option<String>,
    #[serde(rename = "discoveredBy")]
    pub discovered_by: Vec<String>,
    #[serde(rename = "compatibleClients")]
    pub compatible_clients: Vec<String>,
    #[serde(rename = "runtimeAvailability")]
    pub runtime_availability: String,
}

/// Who put an artifact on this machine and whether/how it can be turned off.
///
/// Every value comes from local path, lockfile, manifest, or client-config
/// evidence. `enabled` is only set when a client configuration states it.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ControlRecord {
    /// `user`, `skills-cli`, `sync`, `plugin`, `harness`, `distro`, or `unknown`.
    #[serde(rename = "installedBy")]
    pub installed_by: String,
    /// The owner group surfaces list this record under: `mine`, `account`,
    /// `plugin`, `harness`, `distro`, `unknown`, or `inactive` (see
    /// `owner_group`). Absent in older snapshots; derive it with
    /// `owner_group` then.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<String>,
    /// For a skill reached through a symlink you made: the folder it is
    /// linked from, home shortened to `~` (`~/src/skills/deploy`).
    #[serde(
        rename = "linkedFrom",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub linked_from: Option<String>,
    /// The concrete installer: a plugin name, harness client, or distro name.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub installer: Option<String>,
    /// `active`, `disabled`, `inactive` (not registered/stale), or `installed`
    /// (present, but the client does not state an enabled flag).
    pub state: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub enabled: Option<bool>,
    /// `yes`, `via-plugin`, `per-client`, `in-client` (only in the agent's
    /// own app or menu), `no`, or `unknown`.
    #[serde(rename = "canDisable")]
    pub can_disable: String,
    /// `yes`, `via-plugin`, `via-owner`, `in-client` (only in the agent's
    /// own app or menu), or `no`.
    #[serde(rename = "canRemove")]
    pub can_remove: String,
    /// Short, redacted instruction describing how to disable or remove it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub how: Option<String>,
    /// The configuration file that controls the enabled state, when known.
    #[serde(rename = "configPath", skip_serializing_if = "Option::is_none")]
    pub config_path: Option<String>,
    /// The owning plugin record for bundled skills and MCP servers.
    #[serde(rename = "pluginId", skip_serializing_if = "Option::is_none")]
    pub plugin_id: Option<String>,
    /// For a `disabled` record: the clients whose loading the disable
    /// applies to, because they read the configuration it lives in. Other
    /// clients that read the record's folder still load it. Absent means
    /// every client that reads the record honours the disable (plugin
    /// disables, and snapshots written before this field existed).
    #[serde(
        rename = "disabledFor",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub disabled_for: Option<Vec<String>>,
    /// Plugins only: the `loadglass manage plugin` actions available right
    /// now (`remove`, `disable`, `enable`), each delegated to the agent's own
    /// command. Empty when the agent has no command for it, or the record is
    /// not an installed plugin; `canRemove`/`canDisable` and `how` then say
    /// where it can be done instead.
    #[serde(
        rename = "manageActions",
        default,
        skip_serializing_if = "Vec::is_empty"
    )]
    pub manage_actions: Vec<String>,
    /// The clients that read this record and document a per-agent switch
    /// Loadglass can flip in their own configuration
    /// (`loadglass manage skills|mcp disable|enable NAME --client CLIENT`).
    /// Absent when no reader has one (or the record belongs to a plugin,
    /// whose own switch applies).
    #[serde(rename = "toggleFor", default, skip_serializing_if = "Option::is_none")]
    pub toggle_for: Option<Vec<String>>,
}

impl ControlRecord {
    /// Whether this record is turned off for `client`. A disable recorded in
    /// one client's configuration does not reach clients that never read it.
    /// `disabledFor` is authoritative when present: a shared skill stays
    /// `active` while another agent loads it, yet is off for these.
    pub fn disabled_for_client(&self, client: &str) -> bool {
        match self.disabled_for.as_ref() {
            Some(clients) => clients.iter().any(|c| c == client),
            None => self.state == "disabled",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SkillGroupRecord {
    /// Stable across scans for the same (case-insensitive) skill name.
    pub id: String,
    /// Paths, including symlinks, that reach this record's real file.
    #[serde(rename = "mountCount")]
    pub mount_count: usize,
    /// Distinct loaded files that share this skill name.
    #[serde(rename = "copyCount")]
    pub copy_count: usize,
    /// `none`, `content`, or `version`, across loaded copies.
    pub drift: String,
    /// `loadglass manage dedupe` can keep this record's copy and link at
    /// least one other copy to it (snapshot evidence; ADR-024).
    #[serde(rename = "canKeep", default, skip_serializing_if = "is_false")]
    pub can_keep: bool,
}

fn is_false(value: &bool) -> bool {
    !*value
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SkillLockProvenanceRecord {
    pub source: Option<String>,
    #[serde(rename = "sourceURL")]
    pub source_url: Option<String>,
    #[serde(rename = "sourceType")]
    pub source_type: Option<String>,
    pub reference: Option<String>,
    #[serde(rename = "contentHash")]
    pub content_hash: Option<String>,
    #[serde(rename = "skillPath")]
    pub skill_path: Option<String>,
    #[serde(rename = "pluginName")]
    pub plugin_name: Option<String>,
    #[serde(rename = "lockfilePath")]
    pub lockfile_path: String,
    /// Git commit recorded by the `skills` CLI, when the source is Git.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub commit: Option<String>,
    /// `global` for `~/.agents/.skill-lock.json`, `project` for `skills-lock.json`.
    #[serde(rename = "lockScope", default, skip_serializing_if = "Option::is_none")]
    pub lock_scope: Option<String>,
    #[serde(
        rename = "lockVersion",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub lock_version: Option<u64>,
    /// Offline comparison of the on-disk folder with the lock `computedHash`:
    /// `match`, `modified`, or `unknown` (no portable hash to compare).
    #[serde(
        rename = "hashStatus",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub hash_status: Option<String>,
    /// When the skills CLI first installed it (RFC 3339, as the lock
    /// records it). Global lock only; absent when not recorded.
    #[serde(
        rename = "installedAt",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub installed_at: Option<String>,
    /// When the skills CLI last installed or updated it (RFC 3339).
    #[serde(rename = "updatedAt", default, skip_serializing_if = "Option::is_none")]
    pub updated_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct McpRecord {
    pub id: String,
    pub name: String,
    pub client: String,
    pub scope: String,
    pub status: String,
    pub transport: String,
    pub endpoint: String,
    pub path: String,
    #[serde(rename = "workspaceName", skip_serializing_if = "Option::is_none")]
    pub workspace_name: Option<String>,
    #[serde(rename = "environmentKeys")]
    pub environment_keys: Vec<String>,
    #[serde(rename = "headerKeys")]
    pub header_keys: Vec<String>,
    #[serde(rename = "queryKeys")]
    pub query_keys: Vec<String>,
    #[serde(rename = "hasSecretRisk")]
    pub has_secret_risk: bool,
    pub origin: String,
    #[serde(rename = "sourcePrecedence")]
    pub source_precedence: i32,
    pub fingerprint: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub identity: Option<IdentityRecord>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub control: Option<ControlRecord>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PluginRecord {
    pub id: String,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    pub client: String,
    pub scope: String,
    pub status: String,
    pub path: String,
    pub origin: String,
    #[serde(rename = "sourcePrecedence")]
    pub source_precedence: i32,
    pub fingerprint: String,
    #[serde(
        rename = "compatibleClients",
        default,
        skip_serializing_if = "Vec::is_empty"
    )]
    pub compatible_clients: Vec<String>,
    #[serde(rename = "manifestPath", skip_serializing_if = "Option::is_none")]
    pub manifest_path: Option<String>,
    #[serde(rename = "workspaceName", skip_serializing_if = "Option::is_none")]
    pub workspace_name: Option<String>,
    #[serde(rename = "marketplaceName", skip_serializing_if = "Option::is_none")]
    pub marketplace_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    #[serde(rename = "sourceKind", skip_serializing_if = "Option::is_none")]
    pub source_kind: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub capabilities: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub enabled: Option<bool>,
    /// Installed/cache evidence is true; marketplace catalog records are false.
    #[serde(rename = "isInstalled", default = "default_plugin_installed")]
    pub is_installed: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub control: Option<ControlRecord>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct MarketplaceRecord {
    pub id: String,
    pub name: String,
    pub client: String,
    pub scope: String,
    pub status: String,
    pub path: String,
    pub origin: String,
    #[serde(rename = "sourcePrecedence")]
    pub source_precedence: i32,
    pub fingerprint: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub owner: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    #[serde(rename = "pluginNames", default, skip_serializing_if = "Vec::is_empty")]
    pub plugin_names: Vec<String>,
    #[serde(rename = "catalogLoaded", skip_serializing_if = "Option::is_none")]
    pub catalog_loaded: Option<bool>,
    #[serde(rename = "isLocal", skip_serializing_if = "Option::is_none")]
    pub is_local: Option<bool>,
    #[serde(rename = "isRegistered", skip_serializing_if = "Option::is_none")]
    pub is_registered: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Diagnostic {
    pub id: String,
    pub severity: String,
    pub code: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub client: Option<String>,
    pub message: String,
    pub path: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub recovery: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ProgressEvent {
    pub phase: String,
    pub status: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub completed: Option<usize>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SourceKind {
    Skill,
    Mcp,
    Plugin,
    Marketplace,
}

pub(crate) fn source_kind_name(kind: SourceKind) -> &'static str {
    match kind {
        SourceKind::Skill => "skill",
        SourceKind::Mcp => "mcp",
        SourceKind::Plugin => "plugin",
        SourceKind::Marketplace => "marketplace",
    }
}

#[derive(Debug, Clone)]
pub struct SourceSpec {
    pub client: String,
    pub scope: String,
    pub origin: String,
    pub path: PathBuf,
    pub kind: SourceKind,
    pub precedence: i32,
    pub workspace_name: Option<String>,
    pub hint: Option<String>,
}

#[derive(Debug, Clone)]
pub struct HostContext {
    pub home: PathBuf,
    pub cwd: PathBuf,
    pub env: BTreeMap<String, String>,
    pub os: String,
    pub arch: String,
}

/// Environment variables that move a client's or the user's files away from
/// the home folder. With `--home`, each is dropped unless it already points
/// inside that home, so a sandbox scan never reads the real configuration,
/// the skills lock, or the hidden-agents preference.
pub const HOME_PATH_OVERRIDES: &[&str] = &[
    "XDG_CONFIG_HOME",
    "XDG_STATE_HOME",
    "XDG_CACHE_HOME",
    "XDG_DATA_HOME",
    "CLAUDE_CONFIG_DIR",
    "CLINE_MCP_SETTINGS_PATH",
    "CODEX_HOME",
    "COPILOT_HOME",
    "COPILOT_SKILLS_DIRS",
    "CRUSH_GLOBAL_CONFIG",
    "GEMINI_CLI_HOME",
    "GROK_HOME",
    "OPENCODE_CONFIG",
    "PI_CODING_AGENT_DIR",
];

/// Drop [`HOME_PATH_OVERRIDES`] that point outside `home`. A relative value
/// is resolved against `cwd`, as the scan would. `COPILOT_SKILLS_DIRS` is a
/// comma-separated list; it stays only when every entry is inside `home`.
pub fn isolate_env(env: &mut BTreeMap<String, String>, home: &Path, cwd: &Path) {
    let inside = |value: &str| {
        let path = crate::util::absolutize(Path::new(value.trim()), cwd);
        path.starts_with(home)
    };
    env.retain(|key, value| {
        if !HOME_PATH_OVERRIDES.contains(&key.as_str()) {
            return true;
        }
        if key == "COPILOT_SKILLS_DIRS" {
            return value
                .split(',')
                .filter(|part| !part.trim().is_empty())
                .all(inside);
        }
        inside(value)
    });
}

impl HostContext {
    pub fn from_env() -> Result<Self, ScanError> {
        Self::from_env_with_home(None)
    }

    pub fn from_env_with_home(home_override: Option<&Path>) -> Result<Self, ScanError> {
        let cwd = std::env::current_dir().map_err(|e| ScanError::Io {
            path: PathBuf::from("."),
            source: e,
        })?;
        let mut env: BTreeMap<String, String> = std::env::vars().collect();
        // A relative `--home` is relative to where the command started.
        let home = home_override
            .map(|home| cwd.join(home))
            .or_else(|| std::env::var_os("HOME").map(PathBuf::from))
            .ok_or(ScanError::NoHome)?;
        if home_override.is_some() {
            isolate_env(&mut env, &home, &cwd);
        }
        Ok(Self {
            home,
            cwd,
            env,
            os: crate::util::current_os(),
            arch: std::env::consts::ARCH.to_string(),
        })
    }

    pub fn with_home(mut self, home: PathBuf) -> Self {
        self.home = home;
        self
    }
    pub fn with_cwd(mut self, cwd: PathBuf) -> Self {
        self.cwd = cwd;
        self
    }
}

#[derive(Clone)]
pub struct ScanOptions {
    pub context: HostContext,
    pub workspaces: Vec<PathBuf>,
    pub skill_roots: Vec<PathBuf>,
    pub workspace_clients: BTreeMap<PathBuf, BTreeSet<String>>,
    pub include_global: bool,
    pub include_system: bool,
    pub clients: Option<BTreeSet<String>>,
    pub limits: ScanLimits,
    pub cancellation: Arc<AtomicBool>,
    pub progress: Option<Arc<dyn Fn(ProgressEvent) + Send + Sync>>,
}

impl ScanOptions {
    pub fn new(context: HostContext) -> Self {
        Self {
            workspaces: Vec::new(),
            skill_roots: Vec::new(),
            workspace_clients: BTreeMap::new(),
            context,
            include_global: true,
            include_system: false,
            clients: None,
            limits: ScanLimits {
                max_file_bytes: 2_000_000,
                max_entries_per_source: 20_000,
                max_depth: 16,
                timeout_ms: 30_000,
            },
            cancellation: Arc::new(AtomicBool::new(false)),
            progress: None,
        }
    }

    /// The options every surface starts from: global locations, the chosen
    /// `workspaces` (relative paths resolve against the context's cwd; none
    /// means the git repository around it) and the default limits, with
    /// `timeout_ms` as the time budget. The CLI, TUI, Omarchy plugin and
    /// desktop app all build their scan from this, so the same home and
    /// workspaces give the same inventory everywhere (#77).
    pub fn standard(
        context: HostContext,
        workspaces: &[PathBuf],
        include_system: bool,
        timeout_ms: u64,
    ) -> Self {
        let mut options = Self::new(context);
        options.workspaces = workspaces
            .iter()
            .map(|path| crate::util::absolutize(path, &options.context.cwd))
            .collect();
        options.include_system = include_system;
        options.limits.timeout_ms = timeout_ms;
        options
    }
}

#[derive(Debug, Error)]
pub enum ScanError {
    #[error("could not determine the user's home directory")]
    NoHome,
    #[error("I/O error while reading {path}: {source}")]
    Io {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("scan cancelled")]
    Cancelled,
}

#[derive(Clone)]
pub(crate) struct WalkContext {
    pub(crate) options: ScanOptions,
    pub(crate) started: Instant,
    pub(crate) skill_fingerprint_salt: String,
    pub(crate) diagnostics: Vec<Diagnostic>,
    pub(crate) sources: Vec<SourceRecord>,
    pub(crate) skills: Vec<SkillRecord>,
    pub(crate) mcps: Vec<McpRecord>,
    pub(crate) plugins: Vec<PluginRecord>,
    pub(crate) marketplaces: Vec<MarketplaceRecord>,
    /// Entries read from skills lock files, checked against the installed
    /// skills once every source has been walked.
    pub(crate) lock_entries: Vec<LockedSkill>,
}

/// One skill named by a lock file, kept to report when nothing is installed
/// under that name.
#[derive(Clone)]
pub(crate) struct LockedSkill {
    pub(crate) name: String,
    pub(crate) lockfile: PathBuf,
    pub(crate) client: String,
}
