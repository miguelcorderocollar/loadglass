//! Cross-platform source-path discovery.

use crate::model::{HostContext, ScanOptions, SourceKind, SourceSpec};
use crate::util::{absolutize, env_path, split_paths, workspace_roots, xdg_config};
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

const MAX_CODEX_CONFIG_BYTES: u64 = 2_000_000;

/// Return configured source candidates backed by local evidence.
///
/// A supported client is not evidence that the client is installed. Missing
/// paths are omitted so every frontend can show only clients present on this
/// host while still retaining inaccessible paths for diagnostics.
pub fn discover_sources(options: &ScanOptions) -> Vec<SourceSpec> {
    let c = &options.context;
    let workspaces = workspace_roots(options);
    let mut out = Vec::new();
    let mut marketplace_helpers_added = false;

    for entry in crate::registry::ENTRIES {
        if entry.scope == "global" && !options.include_global {
            continue;
        }
        if entry.system_only && !options.include_system {
            continue;
        }
        let Some(resolved) = resolve_entry(entry, c, None) else {
            continue;
        };
        if entry.scope == "global" {
            out.push(SourceSpec {
                client: entry.client.into(),
                scope: entry.scope.into(),
                origin: entry.origin.into(),
                path: resolved.clone(),
                kind: entry.kind,
                precedence: entry.precedence,
                workspace_name: None,
                hint: Some(entry.hint.into()),
            });
            if entry.client == "opencode"
                && entry.kind == SourceKind::Skill
                && entry.precedence == 110
            {
                if let Some(extra) = c.env.get("COPILOT_SKILLS_DIRS") {
                    for path in split_paths(extra, ',') {
                        out.push(SourceSpec {
                            client: "copilot".into(),
                            scope: "global".into(),
                            origin: "authorized".into(),
                            path,
                            kind: SourceKind::Skill,
                            precedence: 120,
                            workspace_name: None,
                            hint: Some("COPILOT_SKILLS_DIRS".into()),
                        });
                    }
                }
            }
            if entry.client == "vscode" && entry.kind == SourceKind::Mcp {
                add_vscode_profiles(&mut out, entry, &resolved);
            }
            if entry.client == "codex"
                && entry.kind == SourceKind::Plugin
                && entry.origin == "managed"
                && !marketplace_helpers_added
            {
                add_codex_marketplace_sources(c, &mut out);
                marketplace_helpers_added = true;
            }
        }
    }

    for root in &options.skill_roots {
        let root = absolutize(root, &c.cwd);
        let skills_root = if root.file_name().and_then(|name| name.to_str()) == Some("skills") {
            root
        } else {
            root.join("skills")
        };
        out.push(SourceSpec {
            client: "cowork".into(),
            scope: "global".into(),
            origin: "authorized".into(),
            path: skills_root,
            kind: SourceKind::Skill,
            precedence: 300,
            workspace_name: None,
            hint: Some("Authorized Cowork folder".into()),
        });
    }

    for workspace in &workspaces {
        let workspace = absolutize(workspace, &c.cwd);
        let explicit_workspace = !options.workspaces.is_empty();
        let workspace_name = if explicit_workspace || workspace.join(".git").exists() {
            workspace
                .file_name()
                .and_then(|s| s.to_str())
                .map(str::to_owned)
        } else {
            None
        };
        for entry in crate::registry::ENTRIES
            .iter()
            .filter(|entry| entry.scope == "workspace")
        {
            if !workspace_client_enabled(options, &workspace, entry.client) {
                continue;
            }
            out.push(SourceSpec {
                client: entry.client.into(),
                scope: entry.scope.into(),
                origin: entry.origin.into(),
                path: resolve_entry(entry, c, Some(&workspace))
                    .expect("workspace registry entries always have a workspace base"),
                kind: entry.kind,
                precedence: entry.precedence,
                workspace_name: workspace_name.clone(),
                hint: Some(entry.hint.into()),
            });
        }
    }

    // Two registry entries can resolve to one location (OpenCode's XDG and
    // ~/.config entries when XDG_CONFIG_HOME is unset); scan it once, keeping
    // the first entry in registry order.
    let mut seen = std::collections::HashSet::new();
    out.into_iter()
        .filter(|source| {
            seen.insert((
                source.client.clone(),
                source.scope.clone(),
                source.kind,
                source.path.clone(),
            ))
        })
        .filter(|source| source_is_observable(&source.path))
        .filter(|source| {
            options
                .clients
                .as_ref()
                .is_none_or(|clients| clients.contains(&source.client))
        })
        .collect()
}

/// Every client id the registry knows, whether or not it is installed.
pub fn registry_clients() -> BTreeSet<&'static str> {
    crate::registry::ENTRIES.iter().map(|e| e.client).collect()
}

/// A client's primary global (user-level, non-system) skills directory,
/// resolved for `context` without touching the filesystem.
pub fn global_skill_dir(context: &HostContext, client: &str) -> Option<PathBuf> {
    crate::registry::ENTRIES
        .iter()
        .filter(|e| e.client == client && e.kind == SourceKind::Skill && e.scope == "global")
        .filter(|e| !e.system_only && e.origin != "compatibility")
        .find_map(|e| resolve_entry(e, context, None))
}

fn resolve_entry(
    entry: &crate::registry::Entry,
    context: &HostContext,
    workspace: Option<&Path>,
) -> Option<PathBuf> {
    use crate::registry::Base;
    let base = match entry.base {
        Base::Home => context.home.clone(),
        Base::Xdg => xdg_config(context),
        Base::Env(name, fallback) => {
            env_path(context, name).unwrap_or_else(|| context.home.join(fallback))
        }
        Base::EnvPath(name) => {
            let path = env_path(context, name)?;
            // An override that names a directory (e.g. CRUSH_GLOBAL_CONFIG)
            // carries the file name in `entry.path`.
            return Some(if entry.path.is_empty() {
                path
            } else {
                path.join(entry.path)
            });
        }
        Base::Workspace => workspace.unwrap_or(&context.cwd).to_path_buf(),
        Base::MacApplicationSupport if context.os == "macos" => {
            context.home.join("Library/Application Support")
        }
        Base::MacApplicationSupport => return None,
    };
    // Defaults such as GEMINI_CLI_HOME="." must not leave `/./` in paths
    // (they leak into ids and every surface's display).
    Some(
        base.join(entry.path)
            .components()
            .filter(|part| !matches!(part, std::path::Component::CurDir))
            .collect(),
    )
}

fn add_vscode_profiles(
    out: &mut Vec<SourceSpec>,
    entry: &crate::registry::Entry,
    config_path: &Path,
) {
    let Some(user_dir) = config_path.parent() else {
        return;
    };
    let Ok(profiles) = fs::read_dir(user_dir.join("profiles")) else {
        return;
    };
    for profile in profiles.flatten() {
        let path = profile.path();
        if path.is_dir() {
            out.push(SourceSpec {
                client: entry.client.into(),
                scope: entry.scope.into(),
                origin: entry.origin.into(),
                path: path.join("mcp.json"),
                kind: entry.kind,
                precedence: entry.precedence,
                workspace_name: None,
                hint: Some(format!("{} profile", entry.hint)),
            });
        }
    }
}

fn source_is_observable(path: &Path) -> bool {
    match fs::metadata(path) {
        Ok(_) => true,
        Err(error) => error.kind() == std::io::ErrorKind::PermissionDenied,
    }
}

fn workspace_client_enabled(options: &ScanOptions, workspace: &Path, client: &str) -> bool {
    options
        .workspace_clients
        .get(&absolutize(workspace, &options.context.cwd))
        .map(|clients| clients.contains(client))
        .unwrap_or(true)
}

/// Codex marketplace roots are not all below `~/.agents/plugins`.
///
/// User/team marketplaces are registered in `config.toml` and may point at a
/// local checkout anywhere on disk. The CLI also provisions bundled and
/// curated catalogs below its own runtime directory. Keep this discovery
/// read-only and bounded: only local paths already present on disk are added,
/// and no marketplace source is fetched here.
fn add_codex_marketplace_sources(c: &HostContext, out: &mut Vec<SourceSpec>) {
    let codex_home = env_path(c, "CODEX_HOME").unwrap_or_else(|| c.home.join(".codex"));
    let mut seen = BTreeSet::new();

    let mut add = |path: PathBuf, precedence: i32, hint: String| {
        if !seen.insert(path.clone()) {
            return;
        }
        out.push(SourceSpec {
            client: "codex".into(),
            scope: "global".into(),
            origin: "marketplace".into(),
            path,
            kind: SourceKind::Marketplace,
            precedence,
            workspace_name: None,
            hint: Some(hint),
        });
    };

    add(
        c.home.join(".agents/plugins/marketplace.json"),
        100,
        "Codex personal marketplace".into(),
    );

    for (path, name) in configured_codex_marketplaces(&codex_home) {
        add(path, 100, format!("Codex configured marketplace: {name}"));
    }

    // These roots are used by the installed Codex CLI for provisioned
    // marketplaces that do not have a user-authored `[marketplaces.*]` table.
    add(
        codex_home.join(".tmp/plugins"),
        110,
        "Codex curated marketplace root".into(),
    );
    add(
        codex_home.join(".tmp/bundled-marketplaces"),
        110,
        "Codex bundled marketplace root".into(),
    );
    add(
        codex_home.join(".tmp/marketplaces"),
        110,
        "Codex installed Git marketplace root".into(),
    );
    add(
        codex_home.join("plugins/marketplaces"),
        100,
        "Codex installed marketplace roots".into(),
    );
}

fn configured_codex_marketplaces(codex_home: &Path) -> Vec<(PathBuf, String)> {
    let config_path = codex_home.join("config.toml");
    let Ok(metadata) = fs::metadata(&config_path) else {
        return Vec::new();
    };
    if metadata.len() > MAX_CODEX_CONFIG_BYTES {
        return Vec::new();
    }
    let Ok(text) = fs::read_to_string(config_path) else {
        return Vec::new();
    };
    let Ok(value) = text.parse::<toml::Value>() else {
        return Vec::new();
    };
    let Some(marketplaces) = value.get("marketplaces").and_then(toml::Value::as_table) else {
        return Vec::new();
    };

    marketplaces
        .iter()
        .filter_map(|(name, entry)| {
            let table = entry.as_table()?;
            let source_type = table
                .get("source_type")
                .and_then(toml::Value::as_str)
                .unwrap_or("local");
            if source_type != "local" {
                return None;
            }
            let source = table.get("source").and_then(toml::Value::as_str)?;
            let path = PathBuf::from(source);
            let path = if path.is_absolute() {
                path
            } else {
                codex_home.join(path)
            };
            Some((path, name.clone()))
        })
        .collect()
}
