//! Shared, read-only Skills and MCP inventory engine.
//!
//! The core deliberately has no process execution, networking, or UI
//! dependencies.  Frontends provide a `ScanOptions` value and consume the
//! versioned `InventorySnapshot` contract.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use thiserror::Error;

pub const SCHEMA_VERSION: u8 = 3;
// Keep the v3 producer identity stable across the executable rename. This
// lets existing snapshots remain consumable by the new `skills-mcp-visualizer`
// command and by every frontend adapter.
pub const PRODUCER_NAME: &str = "skills-mcp";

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
    pub workspaces: Vec<String>,
    pub limits: ScanLimits,
    #[serde(rename = "scannedSources")]
    pub scanned_sources: usize,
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SourceKind {
    Skill,
    Mcp,
    Plugin,
    Marketplace,
}

fn source_kind_name(kind: SourceKind) -> &'static str {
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

impl HostContext {
    pub fn from_env() -> Result<Self, ScanError> {
        Self::from_env_with_home(None)
    }

    pub fn from_env_with_home(home_override: Option<&Path>) -> Result<Self, ScanError> {
        let cwd = std::env::current_dir().map_err(|e| ScanError::Io {
            path: PathBuf::from("."),
            source: e,
        })?;
        let env = std::env::vars().collect();
        let home = home_override
            .map(Path::to_path_buf)
            .or_else(|| std::env::var_os("HOME").map(PathBuf::from))
            .ok_or(ScanError::NoHome)?;
        Ok(Self {
            home,
            cwd,
            env,
            os: current_os(),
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
struct WalkContext {
    options: ScanOptions,
    started: Instant,
    diagnostics: Vec<Diagnostic>,
    sources: Vec<SourceRecord>,
    skills: Vec<SkillRecord>,
    mcps: Vec<McpRecord>,
    plugins: Vec<PluginRecord>,
    marketplaces: Vec<MarketplaceRecord>,
}

/// Return all configured source candidates. Missing paths are intentional and
/// are retained in the final snapshot so a frontend can explain coverage.
pub fn discover_sources(options: &ScanOptions) -> Vec<SourceSpec> {
    let c = &options.context;
    let mut out = Vec::new();
    let global = options.include_global;
    if global {
        let mut add_skill =
            |client: &str, origin: &str, path: PathBuf, precedence: i32, hint: Option<&str>| {
                out.push(SourceSpec {
                    client: client.into(),
                    scope: "global".into(),
                    origin: origin.into(),
                    path,
                    kind: SourceKind::Skill,
                    precedence,
                    workspace_name: None,
                    hint: hint.map(str::to_owned),
                });
            };
        add_skill(
            "codex",
            "installer",
            c.home.join(".codex/skills"),
            100,
            Some("Codex user skills"),
        );
        add_skill(
            "claude",
            "native",
            c.home.join(".claude/skills"),
            100,
            Some("Claude Code user skills"),
        );
        add_skill(
            "copilot",
            "native",
            c.home.join(".copilot/skills"),
            100,
            Some("GitHub Copilot user skills"),
        );
        add_skill(
            "cursor",
            "native",
            c.home.join(".cursor/skills"),
            100,
            Some("Cursor user skills"),
        );
        add_skill(
            "codex",
            "native",
            c.home.join(".agents/skills"),
            100,
            Some("Shared Agent Skills"),
        );
        let xdg = xdg_config(c).join("opencode/skills");
        add_skill("opencode", "native", xdg, 100, Some("OpenCode XDG skills"));
        add_skill(
            "opencode",
            "compatibility",
            c.home.join(".config/opencode/skills"),
            110,
            Some("OpenCode fallback skills"),
        );
        if let Some(extra) = c.env.get("COPILOT_SKILLS_DIRS") {
            for path in split_paths(extra, ',') {
                add_skill(
                    "copilot",
                    "authorized",
                    path,
                    120,
                    Some("COPILOT_SKILLS_DIRS"),
                );
            }
        }
        if options.include_system {
            add_skill(
                "codex",
                "system",
                PathBuf::from("/etc/codex/skills"),
                200,
                Some("System Codex skills"),
            );
            add_skill(
                "claude",
                "system",
                PathBuf::from("/etc/claude-code/.claude/skills"),
                200,
                Some("System Claude Code skills"),
            );
            add_skill(
                "omarchy",
                "system",
                PathBuf::from("/usr/share/omarchy/default/agents/skills"),
                200,
                Some("Omarchy system skills"),
            );
        }
        add_mcp_globals(c, &mut out, options.include_system);
        add_plugin_globals(c, &mut out);
    }
    let workspaces = workspace_roots(options);
    for workspace in workspaces {
        let workspace = absolutize(&workspace, &c.cwd);
        let workspace_name = workspace
            .file_name()
            .and_then(|s| s.to_str())
            .map(str::to_owned);
        let roots = [
            ("codex", ".codex/skills", "native"),
            ("claude", ".claude/skills", "native"),
            ("copilot", ".github/skills", "native"),
            ("cursor", ".cursor/skills", "native"),
            ("opencode", ".opencode/skills", "native"),
            ("cowork", "Cowork/skills", "native"),
            ("codex", ".agents/skills", "native"),
        ];
        for (client, rel, origin) in roots {
            out.push(SourceSpec {
                client: client.into(),
                scope: "workspace".into(),
                origin: origin.into(),
                path: workspace.join(rel),
                kind: SourceKind::Skill,
                precedence: 0,
                workspace_name: workspace_name.clone(),
                hint: Some(format!("{client} workspace skills")),
            });
        }
        for (client, rel, origin, kind) in [
            ("codex", ".codex/config.toml", "native", SourceKind::Mcp),
            ("claude", ".mcp.json", "native", SourceKind::Mcp),
            ("cursor", ".cursor/mcp.json", "native", SourceKind::Mcp),
            ("vscode", ".vscode/mcp.json", "native", SourceKind::Mcp),
            ("copilot", ".mcp.json", "compatibility", SourceKind::Mcp),
            ("copilot", ".github/mcp.json", "native", SourceKind::Mcp),
            ("opencode", "opencode.json", "native", SourceKind::Mcp),
            ("opencode", "opencode.jsonc", "native", SourceKind::Mcp),
        ] {
            out.push(SourceSpec {
                client: client.into(),
                scope: "workspace".into(),
                origin: origin.into(),
                path: workspace.join(rel),
                kind,
                precedence: 0,
                workspace_name: workspace_name.clone(),
                hint: Some(format!("{client} workspace configuration")),
            });
        }
        for (client, rel, origin) in [
            ("claude", ".claude-plugin/plugin.json", "plugin"),
            ("cursor", ".cursor-plugin/plugin.json", "plugin"),
            ("copilot", ".github/plugin/plugin.json", "plugin"),
            ("opencode", ".opencode/plugin.json", "plugin"),
        ] {
            out.push(SourceSpec {
                client: client.into(),
                scope: "workspace".into(),
                origin: origin.into(),
                path: workspace.join(rel),
                kind: SourceKind::Plugin,
                precedence: 0,
                workspace_name: workspace_name.clone(),
                hint: Some("workspace plugin manifest".into()),
            });
        }
        for (client, rel) in [
            ("codex", ".agents/plugins/marketplace.json"),
            ("claude", ".claude-plugin/marketplace.json"),
            ("copilot", ".github/plugin/marketplace.json"),
            ("vscode", ".github/plugins/marketplace.json"),
        ] {
            out.push(SourceSpec {
                client: client.into(),
                scope: "workspace".into(),
                origin: "marketplace".into(),
                path: workspace.join(rel),
                kind: SourceKind::Marketplace,
                precedence: 0,
                workspace_name: workspace_name.clone(),
                hint: Some("workspace marketplace manifest".into()),
            });
        }
    }
    out.into_iter()
        .filter(|s| {
            options
                .clients
                .as_ref()
                .is_none_or(|clients| clients.contains(&s.client))
        })
        .collect()
}

fn add_mcp_globals(c: &HostContext, out: &mut Vec<SourceSpec>, include_system: bool) {
    let xdg = xdg_config(c);
    let mut add = |client: &str, origin: &str, path: PathBuf, precedence: i32, hint: &str| {
        out.push(SourceSpec {
            client: client.into(),
            scope: "global".into(),
            origin: origin.into(),
            path,
            kind: SourceKind::Mcp,
            precedence,
            workspace_name: None,
            hint: Some(hint.into()),
        })
    };
    let codex_home = env_path(c, "CODEX_HOME").unwrap_or_else(|| c.home.join(".codex"));
    add(
        "codex",
        "native",
        codex_home.join("config.toml"),
        100,
        "Codex config.toml",
    );
    let claude_home = env_path(c, "CLAUDE_CONFIG_DIR").unwrap_or_else(|| c.home.clone());
    add(
        "claude",
        "native",
        claude_home.join(".claude.json"),
        100,
        "Claude Code global config",
    );
    add(
        "cursor",
        "native",
        c.home.join(".cursor/mcp.json"),
        100,
        "Cursor global MCP config",
    );
    let copilot_home = env_path(c, "COPILOT_HOME").unwrap_or_else(|| c.home.join(".copilot"));
    add(
        "copilot",
        "native",
        copilot_home.join("mcp-config.json"),
        100,
        "GitHub Copilot MCP config",
    );
    add(
        "opencode",
        "native",
        xdg.join("opencode/opencode.json"),
        100,
        "OpenCode XDG config",
    );
    add(
        "opencode",
        "native",
        xdg.join("opencode/opencode.jsonc"),
        100,
        "OpenCode XDG JSONC config",
    );
    if let Some(path) = env_path(c, "OPENCODE_CONFIG") {
        add("opencode", "authorized", path, 120, "OPENCODE_CONFIG");
    }
    if include_system {
        add(
            "codex",
            "system",
            PathBuf::from("/etc/codex/config.toml"),
            200,
            "System Codex config",
        );
    }
    for (name, rel) in [
        ("vscode", "Code/User"),
        ("vscode", "Code - Insiders/User"),
        ("vscode", "VSCodium/User"),
    ] {
        add_vscode_mcp_sources(
            out,
            name,
            &xdg.join(rel),
            100,
            "VS Code Linux user MCP config",
        );
        if c.os == "macos" {
            add_vscode_mcp_sources(
                out,
                name,
                &c.home.join("Library/Application Support").join(rel),
                100,
                "VS Code macOS user MCP config",
            );
        }
    }
}

fn add_vscode_mcp_sources(
    out: &mut Vec<SourceSpec>,
    client: &str,
    user_dir: &Path,
    precedence: i32,
    hint: &str,
) {
    out.push(SourceSpec {
        client: client.into(),
        scope: "global".into(),
        origin: "native".into(),
        path: user_dir.join("mcp.json"),
        kind: SourceKind::Mcp,
        precedence,
        workspace_name: None,
        hint: Some(hint.into()),
    });
    let profiles = user_dir.join("profiles");
    let Ok(entries) = fs::read_dir(&profiles) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            out.push(SourceSpec {
                client: client.into(),
                scope: "global".into(),
                origin: "native".into(),
                path: path.join("mcp.json"),
                kind: SourceKind::Mcp,
                precedence,
                workspace_name: None,
                hint: Some(format!("{hint} profile")),
            });
        }
    }
}

fn add_plugin_globals(c: &HostContext, out: &mut Vec<SourceSpec>) {
    let roots = [
        ("codex", c.home.join(".agents/plugins")),
        ("codex", c.home.join(".codex/plugins")),
        ("claude", c.home.join(".claude/plugins")),
        ("copilot", c.home.join(".copilot/installed-plugins")),
        ("cursor", c.home.join(".cursor/plugins")),
        ("opencode", xdg_config(c).join("opencode/plugins")),
    ];
    for (client, root) in roots {
        out.push(SourceSpec {
            client: client.into(),
            scope: "global".into(),
            origin: "plugin".into(),
            path: root,
            kind: SourceKind::Plugin,
            precedence: 100,
            workspace_name: None,
            hint: Some("installed plugin manifests".into()),
        });
    }
    out.push(SourceSpec {
        client: "codex".into(),
        scope: "global".into(),
        origin: "managed".into(),
        path: c.home.join(".codex/plugins/cache"),
        kind: SourceKind::Plugin,
        precedence: 110,
        workspace_name: None,
        hint: Some("managed plugin cache".into()),
    });
    out.push(SourceSpec {
        client: "codex".into(),
        scope: "global".into(),
        origin: "marketplace".into(),
        path: c.home.join(".agents/plugins/marketplace.json"),
        kind: SourceKind::Marketplace,
        precedence: 100,
        workspace_name: None,
        hint: Some("Codex personal marketplace".into()),
    });
    out.push(SourceSpec {
        client: "claude".into(),
        scope: "global".into(),
        origin: "marketplace".into(),
        path: c.home.join(".claude/plugins/marketplaces"),
        kind: SourceKind::Marketplace,
        precedence: 100,
        workspace_name: None,
        hint: Some("Claude Code marketplaces".into()),
    });
}

/// Scan all selected sources without ever executing a discovered command or
/// contacting a discovered endpoint.
pub fn scan(options: ScanOptions) -> Result<InventorySnapshot, ScanError> {
    let started = Instant::now();
    let start_time = now_rfc3339();
    let cwd = absolutize(&options.context.cwd, &options.context.cwd);
    let workspace_paths: Vec<String> = workspace_roots(&options)
        .iter()
        .map(|path| path.display().to_string())
        .collect();
    let mut walk = WalkContext {
        options: options.clone(),
        started,
        diagnostics: Vec::new(),
        sources: Vec::new(),
        skills: Vec::new(),
        mcps: Vec::new(),
        plugins: Vec::new(),
        marketplaces: Vec::new(),
    };
    let specs = discover_sources(&options);
    emit(
        &walk.options,
        ProgressEvent {
            phase: "discover".into(),
            status: "started".into(),
            path: None,
            message: Some(format!("{} source candidates", specs.len())),
            completed: Some(0),
        },
    );
    for (index, spec) in specs.iter().enumerate() {
        if should_stop(&walk) {
            emit_cancelled(&walk);
            return Err(ScanError::Cancelled);
        }
        let status = source_status(&spec.path);
        let canonical = fs::canonicalize(&spec.path)
            .ok()
            .map(|p| p.display().to_string());
        walk.sources.push(SourceRecord {
            id: stable_id(
                "source",
                &format!("{}|{}|{}", spec.client, spec.scope, spec.path.display()),
            ),
            client: spec.client.clone(),
            scope: spec.scope.clone(),
            origin: spec.origin.clone(),
            kind: source_kind_name(spec.kind).into(),
            path: spec.path.display().to_string(),
            canonical_path: canonical,
            workspace_name: spec.workspace_name.clone(),
            source_precedence: spec.precedence,
            status: status.clone(),
            hint: spec.hint.clone(),
        });
        emit(
            &walk.options,
            ProgressEvent {
                phase: "scan".into(),
                status: status.clone(),
                path: Some(spec.path.display().to_string()),
                message: Some(format!("{}/{}", index + 1, specs.len())),
                completed: Some(index + 1),
            },
        );
        match spec.kind {
            SourceKind::Skill => scan_skill_source(&mut walk, spec),
            SourceKind::Mcp => scan_mcp_source(&mut walk, spec),
            SourceKind::Plugin => scan_plugin_source(&mut walk, spec),
            SourceKind::Marketplace => scan_marketplace_source(&mut walk, spec),
        }
    }
    sort_snapshot(&mut walk);
    let status = if !walk.diagnostics.is_empty() {
        "partial"
    } else {
        "complete"
    };
    emit(
        &walk.options,
        ProgressEvent {
            phase: "scan".into(),
            status: status.into(),
            path: None,
            message: Some("scan complete".into()),
            completed: Some(specs.len()),
        },
    );
    Ok(InventorySnapshot {
        schema_version: SCHEMA_VERSION,
        producer: Producer {
            name: PRODUCER_NAME.into(),
            version: env!("CARGO_PKG_VERSION").into(),
            os: walk.options.context.os.clone(),
            arch: walk.options.context.arch.clone(),
        },
        scan: ScanMetadata {
            status: status.into(),
            started_at: start_time,
            completed_at: now_rfc3339(),
            cwd: cwd.display().to_string(),
            workspaces: workspace_paths,
            limits: walk.options.limits.clone(),
            scanned_sources: walk.sources.len(),
        },
        sources: walk.sources,
        skills: walk.skills,
        mcps: walk.mcps,
        plugins: walk.plugins,
        marketplaces: walk.marketplaces,
        diagnostics: walk.diagnostics,
    })
}

fn scan_skill_source(walk: &mut WalkContext, spec: &SourceSpec) {
    if !spec.path.is_dir() {
        return;
    }
    let workspace_root = if spec.scope == "workspace" {
        workspace_roots(&walk.options)
            .iter()
            .map(PathBuf::clone)
            .find(|root| spec.path.starts_with(root))
    } else {
        None
    };
    if let Some(root) = workspace_root.as_ref() {
        let canonical_root = fs::canonicalize(root).unwrap_or_else(|_| root.clone());
        let canonical_source = fs::canonicalize(&spec.path).unwrap_or_else(|_| spec.path.clone());
        if !canonical_source.starts_with(&canonical_root) {
            mark_source_status(walk, spec, "unsupported");
            add_diag(
                walk,
                "warning",
                "workspace-symlink-escape",
                &spec.client,
                &spec.path,
                "workspace source resolves outside the selected workspace".into(),
                Some("Add the target directory as an explicit workspace if it is trusted"),
            );
            return;
        }
    }
    let mut visited = HashSet::new();
    let mut files = Vec::new();
    walk_files(
        &spec.path,
        0,
        &mut visited,
        &mut files,
        &walk.options,
        &mut walk.diagnostics,
        workspace_root.as_deref(),
    );
    for path in files {
        if should_stop(walk) {
            return;
        }
        let Some(name) = path.file_name().and_then(|x| x.to_str()) else {
            continue;
        };
        if name != "SKILL.md" {
            continue;
        }
        let metadata = match fs::metadata(&path) {
            Ok(m) => m,
            Err(e) => {
                add_diag(
                    walk,
                    "warning",
                    "skill-inaccessible",
                    &spec.client,
                    &path,
                    e.to_string(),
                    Some("Check file permissions"),
                );
                continue;
            }
        };
        if metadata.len() > walk.options.limits.max_file_bytes {
            add_diag(
                walk,
                "warning",
                "file-too-large",
                &spec.client,
                &path,
                "SKILL.md exceeds the configured size limit".into(),
                Some("Increase --max-file-bytes only for trusted input"),
            );
            continue;
        }
        let text = match fs::read_to_string(&path) {
            Ok(v) => v,
            Err(e) => {
                add_diag(
                    walk,
                    "warning",
                    "skill-inaccessible",
                    &spec.client,
                    &path,
                    e.to_string(),
                    Some("Check file encoding and permissions"),
                );
                continue;
            }
        };
        let parsed = parse_frontmatter(&text);
        let canonical = fs::canonicalize(&path).unwrap_or_else(|_| path.clone());
        let name_value = parsed
            .get("name")
            .cloned()
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| {
                path.parent()
                    .and_then(|p| p.file_name())
                    .and_then(|x| x.to_str())
                    .unwrap_or("Unnamed skill")
                    .to_owned()
            });
        let summary = parsed
            .get("description")
            .cloned()
            .unwrap_or_else(|| first_content_line(&text));
        let version = parsed.get("version").cloned();
        let compatible = compatible_clients(&spec.client);
        let fingerprint = stable_id(
            "skill-fingerprint",
            &format!("{}|{}|{}", canonical.display(), name_value, summary),
        );
        walk.skills.push(SkillRecord {
            id: stable_id(
                "skill",
                &format!("{}|{}|{}", spec.client, spec.scope, path.display()),
            ),
            name: sanitize_text(&name_value),
            summary: sanitize_text(&summary),
            version: version.map(|v| sanitize_text(&v)),
            primary_client: spec.client.clone(),
            compatible_clients: compatible,
            scope: spec.scope.clone(),
            status: "available".into(),
            path: path.display().to_string(),
            canonical_path: canonical.display().to_string(),
            workspace_name: spec.workspace_name.clone(),
            is_symlink: is_symlink(&path),
            origin: spec.origin.clone(),
            source_precedence: spec.precedence,
            fingerprint,
        });
    }
}

fn scan_mcp_source(walk: &mut WalkContext, spec: &SourceSpec) {
    if !spec.path.is_file() {
        return;
    }
    let metadata = match fs::metadata(&spec.path) {
        Ok(m) => m,
        Err(e) => {
            add_diag(
                walk,
                "warning",
                "mcp-inaccessible",
                &spec.client,
                &spec.path,
                e.to_string(),
                Some("Check file permissions"),
            );
            return;
        }
    };
    if metadata.len() > walk.options.limits.max_file_bytes {
        add_diag(
            walk,
            "warning",
            "file-too-large",
            &spec.client,
            &spec.path,
            "MCP config exceeds the configured size limit".into(),
            Some("Use a smaller config or adjust the limit"),
        );
        return;
    }
    let text = match fs::read_to_string(&spec.path) {
        Ok(v) => v,
        Err(e) => {
            add_diag(
                walk,
                "warning",
                "mcp-inaccessible",
                &spec.client,
                &spec.path,
                e.to_string(),
                Some("Check file encoding and permissions"),
            );
            return;
        }
    };
    let extension = spec
        .path
        .extension()
        .and_then(|x| x.to_str())
        .unwrap_or_default();
    let entries = if extension == "toml" {
        parse_toml_mcps(&text)
    } else {
        parse_json_mcps(&text)
    };
    let entries = match entries {
        Ok(v) => v,
        Err(e) => {
            mark_source_status(walk, spec, "invalid");
            add_diag(
                walk,
                "error",
                "invalid-mcp-config",
                &spec.client,
                &spec.path,
                e,
                Some("The source was skipped; fix syntax to restore inventory"),
            );
            return;
        }
    };
    for (name, value) in entries {
        let (transport, endpoint, env_keys, header_keys, query_keys, secret_risk, status) =
            mcp_details(&value);
        let name = sanitize_text(&name);
        let fingerprint = stable_id(
            "mcp-fingerprint",
            &format!(
                "{}|{}|{}|{:?}|{:?}|{:?}",
                name, spec.client, transport, env_keys, header_keys, query_keys
            ),
        );
        walk.mcps.push(McpRecord {
            id: stable_id(
                "mcp",
                &format!(
                    "{}|{}|{}|{}",
                    spec.client,
                    spec.scope,
                    spec.path.display(),
                    name
                ),
            ),
            name,
            client: spec.client.clone(),
            scope: spec.scope.clone(),
            status,
            transport,
            endpoint,
            path: spec.path.display().to_string(),
            workspace_name: spec.workspace_name.clone(),
            environment_keys: env_keys,
            header_keys,
            query_keys,
            has_secret_risk: secret_risk,
            origin: spec.origin.clone(),
            source_precedence: spec.precedence,
            fingerprint,
        });
    }
}

fn scan_plugin_source(walk: &mut WalkContext, spec: &SourceSpec) {
    if spec.path.is_file() {
        parse_plugin_manifest(walk, spec, &spec.path);
        return;
    }
    if !spec.path.is_dir() {
        return;
    }
    let mut visited = HashSet::new();
    let mut files = Vec::new();
    walk_files(
        &spec.path,
        0,
        &mut visited,
        &mut files,
        &walk.options,
        &mut walk.diagnostics,
        None,
    );
    for path in files {
        let is_manifest = path.file_name().and_then(|x| x.to_str()) == Some("plugin.json")
            || path.file_name().and_then(|x| x.to_str()) == Some("marketplace.json");
        if is_manifest && path.file_name().and_then(|x| x.to_str()) == Some("plugin.json") {
            parse_plugin_manifest(walk, spec, &path);
        }
    }
}

fn scan_marketplace_source(walk: &mut WalkContext, spec: &SourceSpec) {
    if spec.path.is_file() {
        parse_marketplace_manifest(walk, spec, &spec.path);
        return;
    }
    if !spec.path.is_dir() {
        return;
    }
    let mut visited = HashSet::new();
    let mut files = Vec::new();
    walk_files(
        &spec.path,
        0,
        &mut visited,
        &mut files,
        &walk.options,
        &mut walk.diagnostics,
        None,
    );
    for path in files {
        if path.file_name().and_then(|x| x.to_str()) == Some("marketplace.json") {
            parse_marketplace_manifest(walk, spec, &path);
        }
    }
}

fn parse_plugin_manifest(walk: &mut WalkContext, spec: &SourceSpec, path: &Path) {
    if let Ok(metadata) = fs::metadata(path) {
        if metadata.len() > walk.options.limits.max_file_bytes {
            add_diag(
                walk,
                "warning",
                "file-too-large",
                &spec.client,
                path,
                "plugin manifest exceeds the configured size limit".into(),
                Some("Use a smaller manifest or adjust the limit"),
            );
            return;
        }
    }
    let text = match fs::read_to_string(path) {
        Ok(v) => v,
        Err(e) => {
            add_diag(
                walk,
                "warning",
                "plugin-inaccessible",
                &spec.client,
                path,
                e.to_string(),
                None,
            );
            return;
        }
    };
    let value: Value = match serde_json::from_str(&strip_jsonc(&text)) {
        Ok(v) => v,
        Err(e) => {
            add_diag(
                walk,
                "warning",
                "invalid-plugin-manifest",
                &spec.client,
                path,
                e.to_string(),
                Some("Fix plugin.json syntax"),
            );
            return;
        }
    };
    let name = value
        .get("name")
        .and_then(Value::as_str)
        .or_else(|| value.get("id").and_then(Value::as_str))
        .or_else(|| {
            path.parent()
                .and_then(|p| p.file_name())
                .and_then(|x| x.to_str())
        })
        .unwrap_or("Unnamed plugin");
    let summary = value
        .get("description")
        .and_then(Value::as_str)
        .map(sanitize_text);
    let version = value
        .get("version")
        .and_then(Value::as_str)
        .map(str::to_owned);
    let canonical = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    walk.plugins.push(PluginRecord {
        id: stable_id(
            "plugin",
            &format!("{}|{}|{}", spec.client, spec.scope, path.display()),
        ),
        name: sanitize_text(name),
        summary,
        version,
        client: spec.client.clone(),
        scope: spec.scope.clone(),
        status: "available".into(),
        path: path.parent().unwrap_or(path).display().to_string(),
        origin: spec.origin.clone(),
        source_precedence: spec.precedence,
        fingerprint: stable_id("plugin-fingerprint", &canonical.display().to_string()),
    });
}

fn parse_marketplace_manifest(walk: &mut WalkContext, spec: &SourceSpec, path: &Path) {
    if let Ok(metadata) = fs::metadata(path) {
        if metadata.len() > walk.options.limits.max_file_bytes {
            add_diag(
                walk,
                "warning",
                "file-too-large",
                &spec.client,
                path,
                "marketplace manifest exceeds the configured size limit".into(),
                Some("Use a smaller manifest or adjust the limit"),
            );
            return;
        }
    }
    let text = match fs::read_to_string(path) {
        Ok(v) => v,
        Err(e) => {
            add_diag(
                walk,
                "warning",
                "marketplace-inaccessible",
                &spec.client,
                path,
                e.to_string(),
                None,
            );
            return;
        }
    };
    let value: Value = match serde_json::from_str(&strip_jsonc(&text)) {
        Ok(v) => v,
        Err(e) => {
            add_diag(
                walk,
                "warning",
                "invalid-marketplace-manifest",
                &spec.client,
                path,
                e.to_string(),
                Some("Fix marketplace.json syntax"),
            );
            return;
        }
    };
    let name = value
        .get("name")
        .and_then(Value::as_str)
        .or_else(|| {
            path.parent()
                .and_then(|p| p.file_name())
                .and_then(|x| x.to_str())
        })
        .unwrap_or("Unnamed marketplace");
    let canonical = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    walk.marketplaces.push(MarketplaceRecord {
        id: stable_id(
            "marketplace",
            &format!("{}|{}|{}", spec.client, spec.scope, path.display()),
        ),
        name: sanitize_text(name),
        client: spec.client.clone(),
        scope: spec.scope.clone(),
        status: "available".into(),
        path: path.display().to_string(),
        origin: spec.origin.clone(),
        source_precedence: spec.precedence,
        fingerprint: stable_id("marketplace-fingerprint", &canonical.display().to_string()),
    });
}

fn walk_files(
    root: &Path,
    depth: usize,
    visited: &mut HashSet<PathBuf>,
    files: &mut Vec<PathBuf>,
    options: &ScanOptions,
    diagnostics: &mut Vec<Diagnostic>,
    workspace_root: Option<&Path>,
) {
    if depth > options.limits.max_depth || files.len() >= options.limits.max_entries_per_source {
        return;
    }
    let canonical = fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
    if !visited.insert(canonical.clone()) {
        return;
    }
    let entries = match fs::read_dir(root) {
        Ok(v) => v,
        Err(e) => {
            if root.exists() {
                diagnostics.push(Diagnostic {
                    id: stable_id("diagnostic", &format!("walk|{}", root.display())),
                    severity: "warning".into(),
                    code: "source-inaccessible".into(),
                    client: None,
                    message: e.to_string(),
                    path: root.display().to_string(),
                    recovery: Some("Check permissions".into()),
                });
            }
            return;
        }
    };
    for entry in entries.take(options.limits.max_entries_per_source) {
        if options.cancellation.load(Ordering::Relaxed) {
            break;
        }
        if files.len() >= options.limits.max_entries_per_source {
            break;
        }
        let Ok(entry) = entry else {
            continue;
        };
        let path = entry.path();
        let metadata = match fs::symlink_metadata(&path) {
            Ok(v) => v,
            Err(_) => continue,
        };
        if metadata.file_type().is_symlink() {
            let target = fs::canonicalize(&path).ok();
            if let (Some(root), Some(target)) = (workspace_root, target.as_ref()) {
                let root = fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
                if !target.starts_with(&root) {
                    continue;
                }
            }
        }
        if path.is_dir() {
            walk_files(
                &path,
                depth + 1,
                visited,
                files,
                options,
                diagnostics,
                workspace_root,
            );
        } else if path.is_file() {
            files.push(path);
        }
    }
    // Keep this set as an active recursion stack rather than a global
    // canonical-dedup set. A symlinked directory may intentionally expose the
    // same skill occurrence through multiple source paths; those occurrences
    // must remain visible while true cycles are still stopped.
    visited.remove(&canonical);
}

fn parse_frontmatter(text: &str) -> BTreeMap<String, String> {
    let mut result = BTreeMap::new();
    let mut lines = text.lines();
    if lines.next().map(str::trim) != Some("---") {
        return result;
    }
    for line in lines {
        let trimmed = line.trim();
        if trimmed == "---" {
            break;
        }
        let Some((key, value)) = trimmed.split_once(':') else {
            continue;
        };
        let key = key.trim().to_ascii_lowercase();
        if ["name", "description", "version"].contains(&key.as_str()) {
            result.insert(key, unquote(value.trim()).to_owned());
        }
    }
    result
}

fn parse_json_mcps(text: &str) -> Result<Vec<(String, Value)>, String> {
    let value: Value = serde_json::from_str(&strip_jsonc(text)).map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for container in [
        value.get("mcpServers"),
        value.get("servers"),
        value.get("mcp"),
    ] {
        if let Some(object) = container.and_then(Value::as_object) {
            let nested = object.get("servers").and_then(Value::as_object);
            let object = nested.unwrap_or(object);
            for (name, value) in object {
                if value.is_object() {
                    out.push((name.clone(), value.clone()));
                }
            }
            if !out.is_empty() {
                break;
            }
        }
    }
    if let Some(projects) = value.get("projects").and_then(Value::as_object) {
        for project in projects.values() {
            if let Some(object) = project.get("mcpServers").and_then(Value::as_object) {
                for (name, value) in object {
                    out.push((name.clone(), value.clone()));
                }
            }
        }
    }
    Ok(out)
}

fn parse_toml_mcps(text: &str) -> Result<Vec<(String, Value)>, String> {
    let value: toml::Value = text.parse().map_err(|e: toml::de::Error| e.to_string())?;
    let Some(table) = value.get("mcp_servers").and_then(toml::Value::as_table) else {
        return Ok(Vec::new());
    };
    let mut out = Vec::new();
    for (name, entry) in table {
        let Some(entry) = entry.as_table() else {
            continue;
        };
        let mut object = serde_json::Map::new();
        for (key, value) in entry {
            if key == "env" || key == "headers" {
                let mut nested = serde_json::Map::new();
                if let Some(t) = value.as_table() {
                    for (k, _) in t {
                        nested.insert(k.clone(), Value::String("[redacted]".into()));
                    }
                }
                object.insert(key.clone(), Value::Object(nested));
            } else {
                object.insert(key.clone(), toml_to_json(value));
            }
        }
        out.push((name.clone(), Value::Object(object)));
    }
    Ok(out)
}

fn toml_to_json(value: &toml::Value) -> Value {
    match value {
        toml::Value::String(v) => Value::String(v.clone()),
        toml::Value::Integer(v) => Value::Number((*v).into()),
        toml::Value::Float(v) => serde_json::Number::from_f64(*v)
            .map(Value::Number)
            .unwrap_or(Value::Null),
        toml::Value::Boolean(v) => Value::Bool(*v),
        toml::Value::Datetime(v) => Value::String(v.to_string()),
        toml::Value::Array(v) => Value::Array(v.iter().map(toml_to_json).collect()),
        toml::Value::Table(v) => Value::Object(
            v.iter()
                .map(|(k, v)| (k.clone(), toml_to_json(v)))
                .collect(),
        ),
    }
}

fn mcp_details(
    value: &Value,
) -> (
    String,
    String,
    Vec<String>,
    Vec<String>,
    Vec<String>,
    bool,
    String,
) {
    let env_keys = key_names(value.get("env").or_else(|| value.get("environment")));
    let header_keys = key_names(value.get("headers").or_else(|| value.get("header")));
    let mut query_keys = Vec::new();
    let mut endpoint = String::new();
    let transport;
    if let Some(url_value) = value
        .get("url")
        .or_else(|| value.get("httpUrl"))
        .and_then(Value::as_str)
    {
        let (safe, keys) = sanitize_url(url_value);
        endpoint = safe;
        query_keys = keys;
        transport = if value
            .get("type")
            .and_then(Value::as_str)
            .map(|s| s.eq_ignore_ascii_case("sse"))
            .unwrap_or(false)
        {
            "sse"
        } else if value
            .get("type")
            .and_then(Value::as_str)
            .map(|s| s.eq_ignore_ascii_case("websocket") || s.eq_ignore_ascii_case("webSocket"))
            .unwrap_or(false)
        {
            "webSocket"
        } else {
            "http"
        };
    } else if value.get("command").is_some() {
        transport = "stdio";
        endpoint = sanitize_command(value.get("command"));
    } else {
        transport = "unknown";
    }
    let disabled = value
        .get("disabled")
        .and_then(Value::as_bool)
        .unwrap_or(false)
        || value.get("enabled").and_then(Value::as_bool) == Some(false);
    let secret_risk = !env_keys.is_empty()
        || !header_keys.is_empty()
        || !query_keys.is_empty()
        || endpoint.contains("[redacted]");
    (
        transport.into(),
        endpoint,
        env_keys,
        header_keys,
        query_keys,
        secret_risk,
        if disabled {
            "disabled".into()
        } else if transport == "unknown" {
            "invalid".into()
        } else {
            "configured".into()
        },
    )
}

fn sanitize_command(value: Option<&Value>) -> String {
    let args: Vec<String> = match value {
        Some(Value::String(s)) => shell_words(s),
        Some(Value::Array(a)) => a
            .iter()
            .filter_map(Value::as_str)
            .map(str::to_owned)
            .collect(),
        _ => Vec::new(),
    };
    if args.is_empty() {
        return String::new();
    }
    let mut out = Vec::new();
    let mut redact_next = false;
    for arg in args {
        if redact_next {
            out.push("[redacted]".into());
            redact_next = false;
            continue;
        }
        let lower = arg.to_ascii_lowercase();
        if lower.contains("token")
            || lower.contains("secret")
            || lower.contains("password")
            || lower.contains("api-key")
            || lower.contains("authorization")
            || lower.contains("bearer")
            || lower == "--header"
            || lower == "-h"
        {
            out.push(arg.split('=').next().unwrap_or("[redacted]").to_owned());
            if !arg.contains('=') {
                redact_next = true;
            }
        } else if arg.len() > 80 {
            out.push("[redacted]".into());
        } else {
            out.push(sanitize_text(&arg));
        }
    }
    out.join(" ")
}

fn shell_words(value: &str) -> Vec<String> {
    value
        .split_whitespace()
        .map(|s| s.trim_matches(['\'', '"']).to_owned())
        .collect()
}

fn sanitize_url(value: &str) -> (String, Vec<String>) {
    let Some((scheme, remainder)) = value.split_once("://") else {
        return ("[redacted URL]".into(), Vec::new());
    };
    if scheme.is_empty() || remainder.is_empty() {
        return ("[redacted URL]".into(), Vec::new());
    }
    let authority_end = remainder.find(['/', '?', '#']).unwrap_or(remainder.len());
    let authority = &remainder[..authority_end];
    let authority = authority
        .rsplit_once('@')
        .map(|(_, host)| host)
        .unwrap_or(authority);
    if authority.is_empty() {
        return ("[redacted URL]".into(), Vec::new());
    }
    let suffix = &remainder[authority_end..];
    let (path, query) = match suffix.split_once('?') {
        Some((path, query)) => (
            path.split_once('#').map(|(p, _)| p).unwrap_or(path),
            Some(query.split_once('#').map(|(q, _)| q).unwrap_or(query)),
        ),
        None => (
            suffix.split_once('#').map(|(p, _)| p).unwrap_or(suffix),
            None,
        ),
    };
    let keys = query
        .unwrap_or_default()
        .split('&')
        .filter_map(|pair| {
            pair.split_once('=')
                .map(|(key, _)| key)
                .or_else(|| (!pair.is_empty()).then_some(pair))
        })
        .map(sanitize_key)
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect::<Vec<_>>();
    let endpoint = if keys.is_empty() {
        format!("{scheme}://{authority}{path}")
    } else {
        format!("{scheme}://{authority}{path}?[redacted]")
    };
    (endpoint, keys)
}

fn key_names(value: Option<&Value>) -> Vec<String> {
    let mut keys = value
        .and_then(Value::as_object)
        .map(|m| m.keys().map(|k| sanitize_key(k)).collect::<Vec<_>>())
        .unwrap_or_default();
    keys.sort();
    keys.dedup();
    keys
}

fn sanitize_key(key: &str) -> String {
    key.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' || c == '-' || c == '.' {
                c
            } else {
                '_'
            }
        })
        .collect()
}

fn compatible_clients(primary: &str) -> Vec<String> {
    let clients: &[&str] = match primary {
        "codex" => &["codex", "copilot", "vscode", "cursor", "opencode"],
        "claude" => &["claude", "copilot", "vscode", "cursor", "opencode"],
        "copilot" => &["copilot", "vscode"],
        "cursor" => &["cursor"],
        "vscode" => &["vscode"],
        "opencode" => &["opencode"],
        "cowork" => &["cowork"],
        _ => &["unknown"],
    };
    clients.iter().map(|client| (*client).to_owned()).collect()
}

fn sanitize_text(value: &str) -> String {
    let value = value
        .chars()
        .filter(|c| !c.is_control())
        .take(500)
        .collect::<String>()
        .trim()
        .to_owned();
    value
        .split_whitespace()
        .map(|word| {
            let lower = word.to_ascii_lowercase();
            if let Some((key, _)) = word.split_once('=') {
                if is_sensitive_key(key) {
                    return format!("{key}=[redacted]");
                }
            }
            if lower.starts_with("bearer:") || lower.starts_with("authorization:") {
                return format!(
                    "{}[redacted]",
                    word.split_once(':').map(|(key, _)| key).unwrap_or(word)
                );
            }
            word.to_owned()
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn is_sensitive_key(key: &str) -> bool {
    let key = key.trim_matches(['-', '"', '\'']).to_ascii_lowercase();
    key.contains("token")
        || key.contains("secret")
        || key.contains("password")
        || key.contains("api-key")
        || key.contains("apikey")
        || key.contains("authorization")
}
fn first_content_line(text: &str) -> String {
    text.lines()
        .map(str::trim)
        .find(|line| !line.is_empty() && *line != "---" && !line.starts_with('#'))
        .map(sanitize_text)
        .unwrap_or_else(|| "No description".into())
}
fn unquote(value: &str) -> &str {
    value
        .strip_prefix('"')
        .and_then(|v| v.strip_suffix('"'))
        .or_else(|| value.strip_prefix('\'').and_then(|v| v.strip_suffix('\'')))
        .unwrap_or(value)
}

fn strip_jsonc(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let chars: Vec<char> = input.chars().collect();
    let mut i = 0;
    let mut string = false;
    let mut escape = false;
    while i < chars.len() {
        let c = chars[i];
        if string {
            out.push(c);
            if escape {
                escape = false;
            } else if c == '\\' {
                escape = true;
            } else if c == '"' {
                string = false;
            }
            i += 1;
            continue;
        }
        if c == '"' {
            string = true;
            out.push(c);
            i += 1;
            continue;
        }
        if c == '/' && i + 1 < chars.len() && chars[i + 1] == '/' {
            i += 2;
            while i < chars.len() && chars[i] != '\n' {
                i += 1;
            }
            continue;
        }
        if c == '/' && i + 1 < chars.len() && chars[i + 1] == '*' {
            i += 2;
            while i + 1 < chars.len() && !(chars[i] == '*' && chars[i + 1] == '/') {
                i += 1;
            }
            i = (i + 2).min(chars.len());
            continue;
        }
        out.push(c);
        i += 1;
    }
    let mut cleaned = String::with_capacity(out.len());
    let chars: Vec<char> = out.chars().collect();
    let mut string = false;
    let mut escape = false;
    for (index, c) in chars.iter().enumerate() {
        if *c == '"' && !escape {
            string = !string;
        }
        if !string && *c == ',' {
            let mut j = index + 1;
            while j < chars.len() && chars[j].is_whitespace() {
                j += 1;
            }
            if j < chars.len() && (chars[j] == '}' || chars[j] == ']') {
                continue;
            }
        }
        cleaned.push(*c);
        escape = *c == '\\' && !escape;
        if *c != '\\' {
            escape = false;
        }
    }
    cleaned
}

fn source_status(path: &Path) -> String {
    match fs::metadata(path) {
        Ok(m) if m.is_dir() || m.is_file() => "present".into(),
        Ok(_) => "unsupported".into(),
        Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => "inaccessible".into(),
        Err(_) => "missing".into(),
    }
}
fn is_symlink(path: &Path) -> bool {
    fs::symlink_metadata(path)
        .map(|m| m.file_type().is_symlink())
        .unwrap_or(false)
}
fn split_paths(value: &str, separator: char) -> Vec<PathBuf> {
    value
        .split(separator)
        .filter(|s| !s.trim().is_empty())
        .map(|s| PathBuf::from(s.trim()))
        .collect()
}
fn workspace_roots(options: &ScanOptions) -> Vec<PathBuf> {
    if !options.workspaces.is_empty() {
        return options
            .workspaces
            .iter()
            .map(|path| absolutize(path, &options.context.cwd))
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
    }
    let cwd = absolutize(&options.context.cwd, &options.context.cwd);
    let mut current = cwd.clone();
    let mut chain = Vec::new();
    let mut found_git_root = false;
    loop {
        chain.push(current.clone());
        if current.join(".git").exists() {
            found_git_root = true;
            break;
        }
        let Some(parent) = current.parent() else {
            break;
        };
        if parent == current {
            break;
        }
        current = parent.to_path_buf();
    }
    if found_git_root { chain } else { vec![cwd] }
}
fn env_path(context: &HostContext, key: &str) -> Option<PathBuf> {
    context
        .env
        .get(key)
        .filter(|value| !value.trim().is_empty())
        .map(PathBuf::from)
}
fn xdg_config(c: &HostContext) -> PathBuf {
    env_path(c, "XDG_CONFIG_HOME").unwrap_or_else(|| c.home.join(".config"))
}
fn absolutize(path: &Path, cwd: &Path) -> PathBuf {
    if path.is_absolute() {
        path.to_path_buf()
    } else {
        cwd.join(path)
    }
}
fn current_os() -> String {
    match std::env::consts::OS {
        "macos" => "macos",
        "linux" => "linux",
        _ => "unknown",
    }
    .into()
}
fn stable_id(prefix: &str, value: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(prefix.as_bytes());
    hasher.update([0]);
    hasher.update(value.as_bytes());
    format!("{}-{}", prefix, hex_lower(&hasher.finalize()[..16]))
}
fn hex_lower(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    let mut output = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        write!(&mut output, "{byte:02x}").expect("writing to a String cannot fail");
    }
    output
}

fn now_rfc3339() -> String {
    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64;
    let days = seconds.div_euclid(86_400);
    let day_seconds = seconds.rem_euclid(86_400);
    let (year, month, day) = civil_from_days(days);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        day_seconds / 3600,
        (day_seconds % 3600) / 60,
        day_seconds % 60
    )
}
fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z = z + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = mp + if mp < 10 { 3 } else { -9 };
    (y + if m <= 2 { 1 } else { 0 }, m, d)
}

fn should_stop(walk: &WalkContext) -> bool {
    walk.options.cancellation.load(Ordering::Relaxed)
        || walk.started.elapsed() >= Duration::from_millis(walk.options.limits.timeout_ms)
}
fn emit(options: &ScanOptions, event: ProgressEvent) {
    if let Some(callback) = &options.progress {
        callback(event);
    }
}
fn emit_cancelled(walk: &WalkContext) {
    emit(
        &walk.options,
        ProgressEvent {
            phase: "scan".into(),
            status: "cancelled".into(),
            path: None,
            message: Some("scan cancelled or timed out".into()),
            completed: None,
        },
    );
}
fn add_diag(
    walk: &mut WalkContext,
    severity: &str,
    code: &str,
    client: &str,
    path: &Path,
    message: String,
    recovery: Option<&str>,
) {
    walk.diagnostics.push(Diagnostic {
        id: stable_id("diagnostic", &format!("{code}|{}", path.display())),
        severity: severity.into(),
        code: code.into(),
        client: Some(client.into()),
        message: sanitize_text(&message),
        path: path.display().to_string(),
        recovery: recovery.map(str::to_owned),
    });
}

fn mark_source_status(walk: &mut WalkContext, spec: &SourceSpec, status: &str) {
    if let Some(source) = walk.sources.iter_mut().find(|source| {
        source.client == spec.client
            && source.scope == spec.scope
            && source.path == spec.path.display().to_string()
    }) {
        source.status = status.to_owned();
    }
}
fn sort_snapshot(walk: &mut WalkContext) {
    walk.sources.sort_by(|a, b| a.id.cmp(&b.id));
    walk.skills.sort_by(|a, b| a.id.cmp(&b.id));
    walk.mcps.sort_by(|a, b| a.id.cmp(&b.id));
    walk.plugins.sort_by(|a, b| a.id.cmp(&b.id));
    walk.marketplaces.sort_by(|a, b| a.id.cmp(&b.id));
    walk.diagnostics.sort_by(|a, b| a.id.cmp(&b.id));
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs::{create_dir_all, write};

    fn context(root: &Path) -> HostContext {
        HostContext {
            home: root.join("home"),
            cwd: root.join("workspace"),
            env: BTreeMap::from([(
                "XDG_CONFIG_HOME".into(),
                root.join("home/.config").display().to_string(),
            )]),
            os: "linux".into(),
            arch: "x86_64".into(),
        }
    }

    #[test]
    fn scans_skill_and_jsonc_mcp_without_exposing_secret_values() {
        let root = std::env::temp_dir().join(format!(
            "skills-mcp-test-{}",
            stable_id("tmp", &now_rfc3339())
        ));
        let _ = fs::remove_dir_all(&root);
        create_dir_all(root.join("home/.codex/skills/demo")).unwrap();
        create_dir_all(root.join("home/.config/opencode")).unwrap();
        create_dir_all(root.join("workspace")).unwrap();
        write(
            root.join("home/.codex/skills/demo/SKILL.md"),
            "---\nname: Demo\ndescription: A useful demo\n---\n# Details\n",
        )
        .unwrap();
        write(root.join("home/.config/opencode/opencode.jsonc"), "{ // comment\n  \"mcp\": {\"servers\": {\"demo\": {\"url\": \"https://user:secret@example.test/mcp?token=abc\", \"headers\": {\"Authorization\": \"secret\"}}}}\n}").unwrap();
        let mut options = ScanOptions::new(context(&root));
        options.workspaces = vec![root.join("workspace")];
        let snapshot = scan(options).unwrap();
        assert_eq!(snapshot.schema_version, 3);
        assert_eq!(snapshot.skills.len(), 1);
        assert_eq!(snapshot.mcps.len(), 1);
        let encoded = serde_json::to_string(&snapshot).unwrap();
        assert!(!encoded.contains("secret"));
        assert!(snapshot.mcps[0].endpoint.contains("[redacted]"));
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn checked_in_fixture_matches_portable_golden_expectations() {
        let repository = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let fixture_home = repository.join("../../fixtures/inventory/fake-home");
        let fixture_workspace = repository.join("../../fixtures/inventory/fake-workspace");
        let context = HostContext {
            home: fixture_home.clone(),
            cwd: fixture_workspace.clone(),
            env: BTreeMap::from([(
                "XDG_CONFIG_HOME".into(),
                fixture_home.join(".config").display().to_string(),
            )]),
            os: "linux".into(),
            arch: "test".into(),
        };
        let mut options = ScanOptions::new(context);
        options.workspaces = vec![fixture_workspace];
        let snapshot = scan(options).unwrap();
        assert_eq!(snapshot.schema_version, 3);
        assert!(
            snapshot
                .skills
                .iter()
                .any(|skill| skill.name == "Fixture Demo")
        );
        assert!(
            snapshot
                .skills
                .iter()
                .any(|skill| skill.name == "Workspace Demo")
        );
        assert!(
            snapshot
                .mcps
                .iter()
                .any(|mcp| mcp.name == "fixture" && mcp.transport == "stdio")
        );
        assert!(
            snapshot
                .mcps
                .iter()
                .any(|mcp| mcp.name == "fixture-http" && mcp.endpoint.contains("[redacted]"))
        );
        assert!(
            snapshot
                .plugins
                .iter()
                .any(|plugin| plugin.name == "fixture-plugin")
        );
        assert!(
            snapshot
                .marketplaces
                .iter()
                .any(|marketplace| marketplace.name == "fixture-marketplace")
        );
        let encoded = serde_json::to_string(&snapshot).unwrap();
        assert!(!encoded.contains("not-a-secret"));
    }

    #[test]
    fn file_limits_produce_partial_snapshot_and_actionable_diagnostic() {
        let root = std::env::temp_dir().join(format!(
            "skills-mcp-limit-{}",
            stable_id("tmp", &now_rfc3339())
        ));
        let _ = fs::remove_dir_all(&root);
        create_dir_all(root.join("workspace/.agents/skills/large")).unwrap();
        write(
            root.join("workspace/.agents/skills/large/SKILL.md"),
            "---\nname: Large\n---\nThis is larger than one byte.\n",
        )
        .unwrap();
        let mut options = ScanOptions::new(context(&root));
        options.include_global = false;
        options.workspaces = vec![root.join("workspace")];
        options.limits.max_file_bytes = 1;
        let snapshot = scan(options).unwrap();
        assert_eq!(snapshot.scan.status, "partial");
        assert!(
            snapshot
                .diagnostics
                .iter()
                .any(|diagnostic| diagnostic.code == "file-too-large")
        );
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn pre_cancelled_scan_does_not_read_sources() {
        let root = std::env::temp_dir().join("skills-mcp-cancel-test");
        let options = ScanOptions::new(context(&root));
        options.cancellation.store(true, Ordering::Relaxed);
        assert!(matches!(scan(options), Err(ScanError::Cancelled)));
    }

    #[test]
    fn parses_toml_nested_servers_as_single_entries() {
        let entries = parse_toml_mcps("[mcp_servers.demo]\ncommand = [\"node\", \"server.js\"]\n[mcp_servers.demo.env]\nTOKEN = \"secret\"\n").unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].0, "demo");
        assert_eq!(mcp_details(&entries[0].1).0, "stdio");
    }

    #[test]
    fn source_resolution_honors_xdg_and_copilot_lists() {
        let root = std::env::temp_dir().join("skills-mcp-resolution-test");
        let mut c = context(&root);
        c.env
            .insert("COPILOT_SKILLS_DIRS".into(), "/one,/two".into());
        let options = ScanOptions::new(c);
        let sources = discover_sources(&options);
        assert!(sources.iter().any(|s| s.path == Path::new("/one")));
        assert!(
            sources
                .iter()
                .any(|s| s.path.ends_with(".config/opencode/skills"))
        );
    }

    #[test]
    fn source_resolution_includes_macos_vscode_location() {
        let root = std::env::temp_dir().join("skills-mcp-macos-resolution-test");
        let mut c = context(&root);
        c.os = "macos".into();
        let sources = discover_sources(&ScanOptions::new(c));
        assert!(sources.iter().any(|source| {
            source
                .path
                .ends_with("Library/Application Support/Code/User/mcp.json")
        }));
    }

    #[test]
    fn vscode_profile_mcp_sources_are_discovered_without_opening_configs() {
        let root = std::env::temp_dir().join("skills-mcp-profile-resolution-test");
        let _ = fs::remove_dir_all(&root);
        create_dir_all(root.join("home/.config/Code/User/profiles/Profile One")).unwrap();
        let context = context(&root);
        let sources = discover_sources(&ScanOptions::new(context));
        assert!(
            sources
                .iter()
                .any(|source| source.path.ends_with("profiles/Profile One/mcp.json"))
        );
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn default_workspace_discovery_walks_to_git_root() {
        let root = std::env::temp_dir().join("skills-mcp-ancestor-resolution-test");
        let _ = fs::remove_dir_all(&root);
        create_dir_all(root.join("workspace/project/deep")).unwrap();
        create_dir_all(root.join("workspace/project/.git")).unwrap();
        let mut c = context(&root);
        c.cwd = root.join("workspace/project/deep");
        let sources = discover_sources(&ScanOptions::new(c));
        assert!(
            sources
                .iter()
                .any(|source| source.path == root.join("workspace/project/.codex/skills"))
        );
        assert!(
            sources
                .iter()
                .any(|source| source.path == root.join("workspace/project/deep/.codex/skills"))
        );
        let _ = fs::remove_dir_all(root);
    }

    #[cfg(unix)]
    #[test]
    fn workspace_skill_symlink_cannot_escape_selected_root() {
        use std::os::unix::fs::symlink;
        let root = std::env::temp_dir().join(format!(
            "skills-mcp-symlink-{}",
            stable_id("tmp", &now_rfc3339())
        ));
        let _ = fs::remove_dir_all(&root);
        create_dir_all(root.join("home")).unwrap();
        create_dir_all(root.join("workspace/.agents")).unwrap();
        create_dir_all(root.join("outside/escape")).unwrap();
        write(
            root.join("outside/escape/SKILL.md"),
            "---\nname: Escape\n---\n",
        )
        .unwrap();
        symlink(root.join("outside"), root.join("workspace/.agents/skills")).unwrap();
        let context = context(&root);
        let mut options = ScanOptions::new(context);
        options.include_global = false;
        options.workspaces = vec![root.join("workspace")];
        let snapshot = scan(options).unwrap();
        assert!(snapshot.skills.is_empty());
        assert!(
            snapshot
                .diagnostics
                .iter()
                .any(|diagnostic| diagnostic.code == "workspace-symlink-escape")
        );
        let _ = fs::remove_dir_all(root);
    }

    #[cfg(unix)]
    #[test]
    fn global_symlink_aliases_preserve_distinct_skill_occurrences() {
        use std::os::unix::fs::symlink;
        let root = std::env::temp_dir().join(format!(
            "skills-mcp-alias-{}",
            stable_id("tmp", &now_rfc3339())
        ));
        let _ = fs::remove_dir_all(&root);
        create_dir_all(root.join("home/.agents/skills/primary")).unwrap();
        create_dir_all(root.join("workspace")).unwrap();
        write(
            root.join("home/.agents/skills/primary/SKILL.md"),
            "---\nname: Shared\n---\n",
        )
        .unwrap();
        symlink(
            root.join("home/.agents/skills/primary"),
            root.join("home/.agents/skills/alias"),
        )
        .unwrap();
        let mut options = ScanOptions::new(context(&root));
        options.workspaces = vec![root.join("workspace")];
        let snapshot = scan(options).unwrap();
        let occurrences: Vec<_> = snapshot
            .skills
            .iter()
            .filter(|skill| skill.name == "Shared")
            .collect();
        assert_eq!(occurrences.len(), 2);
        assert_ne!(occurrences[0].id, occurrences[1].id);
        let _ = fs::remove_dir_all(root);
    }
}
