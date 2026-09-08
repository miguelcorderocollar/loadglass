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
    let mut out = Vec::new();
    let global = options.include_global;
    if global {
        let codex_home = env_path(c, "CODEX_HOME").unwrap_or_else(|| c.home.join(".codex"));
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
            codex_home.join("skills"),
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
            "shared",
            "shared",
            c.home.join(".agents/skills"),
            100,
            Some("Shared Agent Skills"),
        );
        add_skill(
            "shared",
            "shared",
            c.home.join(".cloud/skills"),
            100,
            Some("Shared cloud skills"),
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
                // Omarchy supplies system files, but it is not an agent
                // client. Keep the source neutral so surfaces can show the
                // provenance without inventing an Omarchy client identity.
                "shared",
                "system",
                PathBuf::from("/usr/share/omarchy/default/agents/skills"),
                200,
                Some("Omarchy system skills"),
            );
        }
        add_mcp_globals(c, &mut out, options.include_system);
        add_plugin_globals(c, &mut out);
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
    let workspaces = workspace_roots(options);
    for workspace in workspaces {
        let workspace = absolutize(&workspace, &c.cwd);
        let explicit_workspace = !options.workspaces.is_empty();
        let workspace_name = if explicit_workspace || workspace.join(".git").exists() {
            workspace
                .file_name()
                .and_then(|s| s.to_str())
                .map(str::to_owned)
        } else {
            None
        };
        let roots = [
            ("codex", ".codex/skills", "native"),
            ("claude", ".claude/skills", "native"),
            ("copilot", ".github/skills", "native"),
            ("cursor", ".cursor/skills", "native"),
            ("opencode", ".opencode/skills", "native"),
            ("cowork", "Cowork/skills", "native"),
            ("shared", ".agents/skills", "shared"),
        ];
        for (client, rel, origin) in roots {
            if !workspace_client_enabled(options, &workspace, client) {
                continue;
            }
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
            if !workspace_client_enabled(options, &workspace, client) {
                continue;
            }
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
            if !workspace_client_enabled(options, &workspace, client) {
                continue;
            }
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
            if !workspace_client_enabled(options, &workspace, client) {
                continue;
            }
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
        .filter(|source| source_is_observable(&source.path))
        .filter(|s| {
            options
                .clients
                .as_ref()
                .is_none_or(|clients| clients.contains(&s.client))
        })
        .collect()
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
    let codex_home = env_path(c, "CODEX_HOME").unwrap_or_else(|| c.home.join(".codex"));
    let roots = [
        ("codex", c.home.join(".agents/plugins")),
        ("codex", codex_home.join("plugins")),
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
        path: codex_home.join("plugins/cache"),
        kind: SourceKind::Plugin,
        precedence: 110,
        workspace_name: None,
        hint: Some("managed plugin cache".into()),
    });
    add_codex_marketplace_sources(c, out);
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
    out.push(SourceSpec {
        client: "vscode".into(),
        scope: "global".into(),
        origin: "native".into(),
        path: c
            .home
            .join("Library/Application Support/Code/User/settings.json"),
        kind: SourceKind::Plugin,
        precedence: 100,
        workspace_name: None,
        hint: Some("VS Code plugin and marketplace settings".into()),
    });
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
