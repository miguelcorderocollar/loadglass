//! Parsers and redaction helpers for untrusted source content.

use serde_json::Value;
use std::collections::BTreeSet;
use std::path::Path;

/// A problem found while interpreting an MCP configuration.
///
/// Every shape the parser reads but cannot interpret becomes an issue, so the
/// scanner reports it as a diagnostic instead of silently dropping the entry
/// (#21). Issues describe static configuration evidence only; they never claim
/// that a server failed to connect.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct McpIssue {
    /// Server name the issue belongs to, or `None` for a file-level issue.
    pub entry: Option<String>,
    /// `error` marks the entry `invalid`; `warning` keeps its status.
    pub severity: &'static str,
    pub code: &'static str,
    pub message: String,
    pub recovery: &'static str,
}

impl McpIssue {
    /// Attach an entry-level issue from `mcp_details` to its server name.
    pub(crate) fn for_entry(self, name: &str) -> Self {
        Self {
            entry: Some(name.to_owned()),
            message: format!("MCP server `{name}`: {}", self.message),
            ..self
        }
    }

    fn file(
        severity: &'static str,
        code: &'static str,
        message: String,
        recovery: &'static str,
    ) -> Self {
        Self {
            entry: None,
            severity,
            code,
            message,
            recovery,
        }
    }

    fn entry(
        name: &str,
        severity: &'static str,
        code: &'static str,
        message: String,
        recovery: &'static str,
    ) -> Self {
        Self {
            entry: Some(name.to_owned()),
            severity,
            code,
            message: format!("MCP server `{name}`: {message}"),
            recovery,
        }
    }
}

/// Server entries read from one MCP configuration file, plus the parts of
/// the file that could not be interpreted.
#[derive(Debug, Default)]
pub(crate) struct ParsedMcps {
    pub entries: Vec<(String, Value)>,
    pub issues: Vec<McpIssue>,
}

/// Every JSON container key the scanner understands.
const JSON_CONTAINERS: &[&str] = &[
    "mcpServers",
    "servers",
    "mcp",
    "context_servers",
    "amp.mcpServers",
];

/// Top-level keys that can sit beside servers without being servers.
const NON_SERVER_KEYS: &[&str] = &["$schema", "inputs"];

/// The container key(s) a client documents for its MCP servers. Reading only
/// these keeps unrelated settings (for example Gemini CLI's `mcp.allowed`
/// list) from being mistaken for servers.
fn json_containers(client: &str) -> &'static [&'static str] {
    match client {
        // https://code.claude.com/docs/en/mcp (`.mcp.json`, `~/.claude.json`)
        // https://docs.github.com/en/copilot/how-tos/copilot-cli/customize-copilot/add-mcp-servers
        "claude" | "copilot" | "cursor" | "gemini-cli" | "pi" | "windsurf" | "kiro-cli"
        | "cline-cli" => &["mcpServers"],
        // https://modelcontextprotocol.io/docs/develop/connect-local-servers
        // https://docs.factory.ai/cli/configuration/mcp
        // https://qwenlm.github.io/qwen-code-docs/en/users/features/mcp/
        // https://junie.jetbrains.com/docs/junie-cli-mcp-configuration.html
        // https://antigravity.google/docs/mcp
        // https://docs.roocode.com/features/mcp/using-mcp-in-roo
        "claude-desktop" | "factory-droid" | "qwen-code" | "junie" | "antigravity" | "roo-code" => {
            &["mcpServers"]
        }
        // https://crush.charm.land/integrations/mcps (legacy `crush.json`)
        // https://kilo.ai/docs/automate/mcp/using-in-cli
        "crush" | "kilo-code" => &["mcp"],
        // Amp settings use flat dotted keys: https://ampcode.com/docs/cli/settings
        "amp" => &["amp.mcpServers"],
        // https://code.visualstudio.com/docs/agents/reference/mcp-configuration
        "vscode" => &["servers"],
        // https://opencode.ai/v2/docs/mcp-servers/ (`mcp.servers`; v1 used `mcp`)
        "opencode" => &["mcp"],
        // https://zed.dev/docs/reference/all-settings#context-servers
        "zed" => &["context_servers"],
        // Plugin bundles and clients without a published shape.
        _ => JSON_CONTAINERS,
    }
}

/// GitHub Copilot CLI documents that per-repository `.mcp.json` and
/// `.github/mcp.json` files may use either a top-level `mcpServers` object or
/// a bare top-level map whose keys are server names:
/// https://docs.github.com/en/copilot/how-tos/copilot-cli/customize-copilot/add-mcp-servers#adding-per-repository-mcp-servers
fn allows_bare_map(client: &str, path: &Path) -> bool {
    let file = path.file_name().and_then(|name| name.to_str());
    match client {
        "copilot" => matches!(file, Some(".mcp.json" | "mcp.json")),
        // Cursor plugins ship `mcp.json` both wrapped and as a bare map of
        // servers (the official notion-workspace plugin uses the bare form).
        // The user's own ~/.cursor/mcp.json keeps the `mcpServers` wrapper.
        "cursor" => {
            file == Some("mcp.json")
                && path
                    .components()
                    .any(|component| component.as_os_str() == "plugins")
        }
        _ => false,
    }
}

/// A file whose only job is MCP configuration, as opposed to a general
/// settings file (`~/.claude.json`, `opencode.json`, Zed `settings.json`)
/// where the absence of servers is normal.
fn is_dedicated_mcp_file(path: &Path) -> bool {
    path.file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| name.to_ascii_lowercase().contains("mcp"))
}

/// Parse one MCP configuration file for `client`. A syntax error is returned
/// as `Err`; every other problem is reported in `ParsedMcps::issues`.
pub(crate) fn parse_mcp_config(
    client: &str,
    path: &Path,
    text: &str,
) -> Result<ParsedMcps, String> {
    if path.extension().and_then(|ext| ext.to_str()) == Some("toml") {
        parse_toml_config(text)
    } else {
        parse_json_config(client, path, text)
    }
}

fn parse_json_config(client: &str, path: &Path, text: &str) -> Result<ParsedMcps, String> {
    let value: Value = serde_json::from_str(&strip_jsonc(text)).map_err(|e| e.to_string())?;
    let mut parsed = ParsedMcps::default();
    let Some(root) = value.as_object() else {
        parsed.issues.push(McpIssue::file(
            "error",
            "mcp-invalid-root",
            "The top-level value is not a JSON object, so no MCP servers were read".into(),
            "Wrap the configuration in a JSON object",
        ));
        return Ok(parsed);
    };
    let containers = json_containers(client);
    let mut found = false;
    for key in containers {
        let Some(container) = root.get(*key) else {
            continue;
        };
        found = true;
        let Some(object) = container.as_object() else {
            parsed.issues.push(McpIssue::file(
                "error",
                "mcp-invalid-container",
                format!("`{key}` is not an object, so its MCP servers were not read"),
                "Make the container an object keyed by server name",
            ));
            continue;
        };
        // OpenCode v2 nests servers under `mcp.servers`; v1 put them directly
        // under `mcp` (https://opencode.ai/v2/docs/mcp-servers/).
        let object = match object.get("servers") {
            Some(Value::Object(nested)) => nested,
            Some(_) => {
                parsed.issues.push(McpIssue::file(
                    "error",
                    "mcp-invalid-container",
                    format!("`{key}.servers` is not an object, so its MCP servers were not read"),
                    "Make the container an object keyed by server name",
                ));
                continue;
            }
            None => object,
        };
        collect_json_entries(object, &mut parsed);
        if !parsed.entries.is_empty() {
            break;
        }
    }
    if let Some(projects) = root.get("projects").and_then(Value::as_object) {
        // `~/.claude.json` keeps local-scope servers per project path.
        for project in projects.values() {
            match project.get("mcpServers") {
                Some(Value::Object(object)) => collect_json_entries(object, &mut parsed),
                Some(_) => parsed.issues.push(McpIssue::file(
                    "error",
                    "mcp-invalid-container",
                    "A project's `mcpServers` is not an object, so its MCP servers were not read"
                        .into(),
                    "Make the container an object keyed by server name",
                )),
                None => {}
            }
        }
    }
    if found {
        return Ok(parsed);
    }
    let other: Vec<&str> = JSON_CONTAINERS
        .iter()
        .copied()
        .filter(|key| !containers.contains(key) && root.contains_key(*key))
        .collect();
    if allows_bare_map(client, path) && other.is_empty() {
        let servers: serde_json::Map<String, Value> = root
            .iter()
            .filter(|(key, _)| !NON_SERVER_KEYS.contains(&key.as_str()))
            .map(|(key, value)| (key.clone(), value.clone()))
            .collect();
        collect_json_entries(&servers, &mut parsed);
        return Ok(parsed);
    }
    if let Some(key) = other.first() {
        parsed.issues.push(McpIssue::file(
            "warning",
            "mcp-unread-container",
            format!(
                "MCP servers are under `{key}`, which this client does not read; it reads `{}`",
                containers.join("` or `")
            ),
            "Move the servers under the container this client documents",
        ));
    } else if is_dedicated_mcp_file(path)
        && root
            .keys()
            .any(|key| !NON_SERVER_KEYS.contains(&key.as_str()) && key != "projects")
    {
        parsed.issues.push(McpIssue::file(
            "warning",
            "mcp-unrecognized-shape",
            format!(
                "No `{}` container was found, so no MCP servers were read",
                containers.join("` or `")
            ),
            "Put the servers under the container this client documents",
        ));
    }
    Ok(parsed)
}

fn collect_json_entries(object: &serde_json::Map<String, Value>, parsed: &mut ParsedMcps) {
    for (name, value) in object {
        if value.is_object() {
            parsed.entries.push((name.clone(), value.clone()));
        } else {
            parsed.issues.push(McpIssue::entry(
                &sanitize_text(name),
                "error",
                "mcp-invalid-entry",
                "the entry is not an object, so it was not read".into(),
                "Describe each server as an object with its transport fields",
            ));
        }
    }
}

/// One readable line for a TOML syntax error. The library's own text spans
/// several lines (a source excerpt, then the reason), and a diagnostic must
/// stay one line without gluing the reason and the hint together.
fn toml_error_message(text: &str, error: &toml::de::Error) -> String {
    let reason = error
        .message()
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect::<Vec<_>>()
        .join("; ");
    match error.span() {
        Some(span) => {
            let before = text.get(..span.start).unwrap_or(text);
            let line = before.matches('\n').count() + 1;
            let column = before
                .rsplit('\n')
                .next()
                .map_or(0, |tail| tail.chars().count())
                + 1;
            format!("TOML syntax error at line {line}, column {column}: {reason}")
        }
        None => format!("TOML syntax error: {reason}"),
    }
}

fn parse_toml_config(text: &str) -> Result<ParsedMcps, String> {
    let value: toml::Value = text
        .parse()
        .map_err(|e: toml::de::Error| toml_error_message(text, &e))?;
    let mut parsed = ParsedMcps::default();
    // Codex: https://learn.chatgpt.com/docs/extend/mcp?surface=cli
    let Some(raw) = value.get("mcp_servers") else {
        return Ok(parsed);
    };
    let Some(table) = raw.as_table() else {
        parsed.issues.push(McpIssue::file(
            "error",
            "mcp-invalid-container",
            "`mcp_servers` is not a table, so its MCP servers were not read".into(),
            "Declare each server as a `[mcp_servers.<name>]` table",
        ));
        return Ok(parsed);
    };
    for (name, entry) in table {
        let Some(entry) = entry.as_table() else {
            parsed.issues.push(McpIssue::entry(
                &sanitize_text(name),
                "error",
                "mcp-invalid-entry",
                "the entry is not a table, so it was not read".into(),
                "Declare each server as a `[mcp_servers.<name>]` table",
            ));
            continue;
        };
        let mut object = serde_json::Map::new();
        for (key, value) in entry {
            if matches!(
                key.as_str(),
                "env" | "headers" | "http_headers" | "env_http_headers"
            ) {
                // The values stay in this transient entry only so
                // `mcp_details` can judge them; only key names and a risk
                // flag ever leave it.
                object.insert(key.clone(), toml_to_json(value));
            } else {
                object.insert(key.clone(), toml_to_json(value));
            }
        }
        parsed.entries.push((name.clone(), Value::Object(object)));
    }
    Ok(parsed)
}

#[cfg(test)]
pub(crate) fn parse_toml_mcps(text: &str) -> Result<Vec<(String, Value)>, String> {
    parse_toml_config(text).map(|parsed| parsed.entries)
}

pub(crate) fn toml_to_json(value: &toml::Value) -> Value {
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

/// Redacted, display-ready facts about one MCP server entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct McpDetails {
    pub transport: String,
    pub endpoint: String,
    pub env_keys: Vec<String>,
    pub header_keys: Vec<String>,
    pub query_keys: Vec<String>,
    pub secret_risk: bool,
    pub status: String,
    pub issues: Vec<McpIssue>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Transport {
    Stdio,
    Http,
    Sse,
    WebSocket,
    /// Claude Code `sdk` servers are registered by an SDK host and skipped
    /// in configuration files.
    Sdk,
}

impl Transport {
    fn as_str(self) -> &'static str {
        match self {
            Self::Stdio => "stdio",
            Self::Http => "http",
            Self::Sse => "sse",
            Self::WebSocket => "webSocket",
            Self::Sdk => "unknown",
        }
    }
}

/// Map a `type` value to a transport. Spellings come from the client docs:
/// `stdio`/`http`/`streamable-http`/`sse`/`ws`/`sdk` (Claude Code,
/// https://code.claude.com/docs/en/mcp), `local`/`remote` (OpenCode,
/// https://opencode.ai/v2/docs/mcp-servers/), `local`/`stdio`/`http`/`sse`
/// (Copilot CLI), `stdio`/`http`/`sse` (VS Code), and Cline's
/// `streamableHttp`.
fn transport_for_type(value: &str) -> Option<Transport> {
    match value.to_ascii_lowercase().as_str() {
        "stdio" | "local" => Some(Transport::Stdio),
        "http" | "streamable-http" | "streamablehttp" | "streamable_http" | "remote" => {
            Some(Transport::Http)
        }
        "sse" => Some(Transport::Sse),
        "ws" | "websocket" => Some(Transport::WebSocket),
        "sdk" => Some(Transport::Sdk),
        _ => None,
    }
}

/// The `type` values a client documents, or `None` when it publishes no
/// closed list (any recognized spelling is then accepted).
fn documented_types(client: &str) -> Option<&'static [&'static str]> {
    match client {
        // https://code.claude.com/docs/en/mcp
        "claude" => Some(&["stdio", "http", "streamable-http", "sse", "ws", "sdk"]),
        // https://opencode.ai/v2/docs/mcp-servers/
        "opencode" => Some(&["local", "remote"]),
        // https://docs.github.com/en/copilot/how-tos/copilot-cli/customize-copilot/add-mcp-servers
        "copilot" => Some(&["local", "stdio", "http", "sse"]),
        // https://code.visualstudio.com/docs/agents/reference/mcp-configuration
        "vscode" => Some(&["stdio", "http", "sse"]),
        // https://crush.charm.land/integrations/mcps
        "crush" => Some(&["stdio", "http", "sse"]),
        _ => None,
    }
}

/// Normalize Cline's alternate entry shapes to the flat one its extension
/// uses: the nested `{"transport": {"type", "url" | "command", ...}}` form
/// written by `cline mcp add`, and the legacy `transportType` key. Returns
/// `None` when the entry is already flat.
fn cline_flatten(value: &Value) -> Option<Value> {
    let object = value.as_object()?;
    if let Some(Value::Object(transport)) = object.get("transport") {
        let mut merged = object.clone();
        merged.remove("transport");
        merged.extend(transport.clone());
        return Some(Value::Object(merged));
    }
    if object.get("type").is_none() {
        if let Some(legacy @ Value::String(_)) = object.get("transportType") {
            let mut merged = object.clone();
            merged.insert("type".into(), legacy.clone());
            return Some(Value::Object(merged));
        }
    }
    None
}

/// URL keys in priority order: `url` (most clients), `serverUrl` (Windsurf),
/// and `httpUrl` (Gemini CLI Streamable HTTP).
const URL_KEYS: &[&str] = &["url", "serverUrl", "httpUrl"];

/// Interpret one MCP server entry for `client`.
///
/// The transport comes from the documented `type` when present and is
/// otherwise inferred from the fields. Missing required fields, unsupported
/// `type` values, and contradictory field combinations become issues, and an
/// `error` issue makes the entry `invalid`. `toml` marks a Codex-style
/// `config.toml` entry, which has no `type` key.
pub(crate) fn mcp_details(client: &str, toml: bool, value: &Value) -> McpDetails {
    let cline_flat;
    let value = if client == "cline-cli" {
        cline_flat = cline_flatten(value);
        cline_flat.as_ref().unwrap_or(value)
    } else {
        value
    };
    let mut issues = Vec::new();
    let mut env_keys = key_names(value.get("env").or_else(|| value.get("environment")));
    let mut header_keys = Vec::new();
    for key in ["headers", "header", "http_headers", "env_http_headers"] {
        header_keys.extend(key_names(value.get(key)));
    }
    header_keys.sort();
    header_keys.dedup();

    // Endpoint and command fields.
    let mut query_keys = Vec::new();
    let mut url_endpoint = None;
    let url_field = URL_KEYS
        .iter()
        .find_map(|key| value.get(*key).map(|v| (*key, v)));
    if let Some((key, url_value)) = url_field {
        match url_value.as_str().map(str::trim) {
            Some(url) if !url.is_empty() => {
                let (safe, keys) = sanitize_url(url);
                if !url.contains("://") && !url.contains('{') {
                    issues.push(McpIssue {
                        entry: None,
                        severity: "warning",
                        code: "mcp-invalid-url",
                        message: format!("`{key}` is not an absolute URL"),
                        recovery: "Use an absolute http(s) endpoint URL",
                    });
                }
                url_endpoint = Some(safe);
                query_keys = keys;
            }
            _ => error(
                &mut issues,
                "mcp-invalid-url",
                format!("`{key}` must be a non-empty string"),
                "Set the endpoint URL as a string",
            ),
        }
    }
    let command = value.get("command");
    let mut command_endpoint = None;
    if let Some(command) = command {
        let valid = match command {
            Value::String(s) => !s.trim().is_empty(),
            Value::Array(items) => {
                !items.is_empty()
                    && items.iter().all(Value::is_string)
                    && items[0].as_str().is_some_and(|s| !s.trim().is_empty())
            }
            // Zed's older `command: { path, args, env }` form.
            Value::Object(object) if client == "zed" => object
                .get("path")
                .and_then(Value::as_str)
                .is_some_and(|s| !s.trim().is_empty()),
            _ => false,
        };
        if !valid {
            error(
                &mut issues,
                "mcp-invalid-command",
                "`command` must be a non-empty string or array of strings".into(),
                "Set `command` to the executable to launch",
            );
        } else if client == "opencode" && !command.is_array() {
            // OpenCode: "command (array: executable followed by its args)".
            error(
                &mut issues,
                "mcp-invalid-command",
                "OpenCode expects `command` as an array of the executable and its arguments".into(),
                "Write `command` as an array, for example [\"npx\", \"-y\", \"server\"]",
            );
        }
        if let Value::Object(object) = command {
            env_keys.extend(key_names(object.get("env")));
            env_keys.sort();
            env_keys.dedup();
        }
        command_endpoint = Some(sanitize_command(Some(command)));
    }
    let has_url = url_endpoint.is_some();
    let has_command = command_endpoint.is_some();

    // Declared `type`.
    let mut declared = None;
    let mut unknown_type = false;
    match value.get("type") {
        // Codex selects the transport from `command` or `url`; its
        // config.toml has no `type` key
        // (https://learn.chatgpt.com/docs/extend/mcp?surface=cli).
        Some(_) if toml => issues.push(McpIssue {
            entry: None,
            severity: "warning",
            code: "mcp-unexpected-field",
            message:
                "Codex config.toml has no `type` key; the transport comes from `command` or `url`"
                    .into(),
            recovery: "Remove `type`; use `command` for stdio or `url` for HTTP",
        }),
        Some(Value::String(raw)) => {
            let transport = transport_for_type(raw);
            let documented = documented_types(client);
            if transport.is_none() || documented.is_some_and(|types| !types.contains(&raw.as_str()))
            {
                unknown_type = transport.is_none();
                let expected = documented
                    .map(|types| format!(" (expected {})", types.join(", ")))
                    .unwrap_or_default();
                error(
                    &mut issues,
                    "mcp-unsupported-type",
                    format!(
                        "`type` \"{}\" is not a documented value for this client{expected}",
                        sanitize_text(raw)
                    ),
                    "Use a transport type this client documents",
                );
            }
            declared = transport;
        }
        Some(_) => {
            unknown_type = true;
            error(
                &mut issues,
                "mcp-unsupported-type",
                "`type` must be a string".into(),
                "Use a transport type this client documents",
            );
        }
        None => {}
    }

    let mut status_unknown = false;
    let transport = match declared {
        Some(Transport::Stdio) => {
            if !has_command && value.get("command").is_none() {
                error(
                    &mut issues,
                    "mcp-missing-command",
                    "a stdio/local server needs `command`".into(),
                    "Add the executable to launch as `command`",
                );
            }
            if has_url {
                conflict(&mut issues, "a stdio/local server ignores the URL field");
            }
            Some(Transport::Stdio)
        }
        Some(transport @ (Transport::Http | Transport::Sse | Transport::WebSocket)) => {
            if url_field.is_none() {
                error(
                    &mut issues,
                    "mcp-missing-url",
                    "a remote server needs `url`".into(),
                    "Add the server endpoint as `url`",
                );
            }
            if has_command {
                conflict(&mut issues, "a remote server ignores `command`");
            }
            Some(transport)
        }
        Some(Transport::Sdk) => {
            status_unknown = true;
            issues.push(McpIssue {
                entry: None,
                severity: "warning",
                code: "mcp-sdk-entry",
                message: "Claude Code skips `sdk` servers in configuration files; only an SDK host can register them".into(),
                recovery: "Register the server from the SDK host, or use stdio/http",
            });
            Some(Transport::Sdk)
        }
        None if unknown_type => None,
        None => {
            if value.get("type").is_none() && !toml && client == "opencode" {
                // The OpenCode field tables mark `type` as required.
                error(
                    &mut issues,
                    "mcp-missing-type",
                    "OpenCode requires `type` (\"local\" or \"remote\")".into(),
                    "Add \"type\": \"local\" for `command` or \"type\": \"remote\" for `url`",
                );
            }
            match (url_field.is_some(), value.get("command").is_some()) {
                // Claude Code reads an entry with no `type` as stdio, so the
                // URL is ignored (https://code.claude.com/docs/en/mcp).
                (true, true) if client == "claude" => {
                    conflict(
                        &mut issues,
                        "without `type`, Claude Code starts `command` as stdio and ignores the URL",
                    );
                    Some(Transport::Stdio)
                }
                (true, true) => {
                    error(
                        &mut issues,
                        "mcp-ambiguous-transport",
                        "both a URL and `command` are set without a `type`".into(),
                        "Keep one of `url` or `command`, or set `type`",
                    );
                    None
                }
                (true, false) => {
                    if client == "claude" {
                        error(
                            &mut issues,
                            "mcp-missing-type",
                            "Claude Code reads an entry without `type` as stdio, so this URL-only server cannot load".into(),
                            "Add \"type\": \"http\" (or \"sse\") next to `url`",
                        );
                    }
                    // Gemini CLI and its fork Qwen Code: `url` is an SSE
                    // endpoint and `httpUrl` is Streamable HTTP
                    // (https://github.com/google-gemini/gemini-cli/blob/main/docs/tools/mcp-server.md,
                    // https://qwenlm.github.io/qwen-code-docs/en/users/features/mcp/).
                    // Cline also reads a URL-only entry as SSE for backward
                    // compatibility (its config schema lists SSE before
                    // Streamable HTTP:
                    // https://github.com/cline/cline/blob/main/apps/vscode/src/services/mcp/schemas.ts).
                    match url_field {
                        Some(("url", _))
                            if matches!(client, "gemini-cli" | "qwen-code" | "cline-cli") =>
                        {
                            Some(Transport::Sse)
                        }
                        _ => Some(Transport::Http),
                    }
                }
                (false, true) => Some(Transport::Stdio),
                (false, false) => {
                    if client == "zed"
                        && value.get("source").and_then(Value::as_str) == Some("extension")
                    {
                        // A Zed extension supplies the launch command.
                        status_unknown = true;
                    } else {
                        error(
                            &mut issues,
                            "mcp-missing-transport",
                            "neither `command` nor a URL is set, so the transport is unknown"
                                .into(),
                            "Add `command` for a local server or `url` for a remote one",
                        );
                    }
                    None
                }
            }
        }
    };

    let endpoint = match transport {
        Some(Transport::Stdio) => command_endpoint.unwrap_or_default(),
        _ => url_endpoint.or(command_endpoint).unwrap_or_default(),
    };
    for (key, label) in [("disabled", true), ("enabled", false)] {
        if value.get(key).is_some_and(|v| !v.is_boolean()) {
            issues.push(McpIssue {
                entry: None,
                severity: "warning",
                code: "mcp-invalid-flag",
                message: format!("`{key}` is not a boolean, so it was ignored"),
                recovery: if label {
                    "Set `disabled` to true or false"
                } else {
                    "Set `enabled` to true or false"
                },
            });
        }
    }
    // OpenCode v2 documents `disabled`; Codex and OpenCode v1 use
    // `enabled = false`.
    let disabled = value.get("disabled").and_then(Value::as_bool) == Some(true)
        || value.get("enabled").and_then(Value::as_bool) == Some(false);
    // Judged by value: a key name alone says nothing about its contents.
    let secret_risk = crate::secrets::has_literal_secret(value);
    let has_error = issues.iter().any(|issue| issue.severity == "error");
    let status = if disabled {
        "disabled"
    } else if has_error || (transport.is_none() && !status_unknown) {
        "invalid"
    } else if status_unknown {
        "unknown"
    } else {
        "configured"
    };
    McpDetails {
        transport: transport.map_or("unknown", Transport::as_str).into(),
        endpoint,
        env_keys,
        header_keys,
        query_keys,
        secret_risk,
        status: status.into(),
        issues,
    }
}

fn error(issues: &mut Vec<McpIssue>, code: &'static str, message: String, recovery: &'static str) {
    issues.push(McpIssue {
        entry: None,
        severity: "error",
        code,
        message,
        recovery,
    });
}

fn conflict(issues: &mut Vec<McpIssue>, message: &str) {
    issues.push(McpIssue {
        entry: None,
        severity: "warning",
        code: "mcp-conflicting-fields",
        message: message.into(),
        recovery: "Remove the field the selected transport does not use",
    });
}

pub(crate) fn sanitize_command(value: Option<&Value>) -> String {
    let args: Vec<String> = match value {
        Some(Value::String(s)) => shell_words(s),
        Some(Value::Array(a)) => a
            .iter()
            .filter_map(Value::as_str)
            .map(str::to_owned)
            .collect(),
        // Zed's older `command: { path, args }` form.
        Some(Value::Object(o)) => o
            .get("path")
            .into_iter()
            .chain(
                o.get("args")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten(),
            )
            .filter_map(Value::as_str)
            .map(str::to_owned)
            .collect(),
        _ => Vec::new(),
    };
    if args.is_empty() {
        return String::new();
    }
    let runner = crate::secrets::is_package_runner(&args[0]);
    let mut out = Vec::new();
    let mut redact_next = false;
    // After a bare `Authorization:` the credential is the word after the
    // scheme (`Bearer`, `Basic`), so the scheme is skipped too.
    let mut header_value = false;
    for arg in args {
        if redact_next {
            out.push("[redacted]".into());
            let scheme = matches!(
                arg.to_ascii_lowercase().as_str(),
                "bearer" | "basic" | "token"
            );
            redact_next = header_value && scheme;
            header_value = redact_next;
            continue;
        }
        let lower = arg.to_ascii_lowercase();
        let (name, inline) = match arg.split_once('=') {
            Some((name, value)) => (name, Some(value)),
            None => (arg.as_str(), None),
        };
        if matches!(lower.as_str(), "--header" | "--headers" | "-h") {
            out.push(arg);
            redact_next = true;
        } else if let Some(header) = crate::secrets::secret_header_name(&arg) {
            // `Authorization: Bearer …` in one argument.
            out.push(format!("{}: [redacted]", sanitize_text(header)));
        } else if lower.contains("token")
            || lower.contains("secret")
            || lower.contains("password")
            || lower.contains("api-key")
            || lower.contains("authorization")
            || lower.contains("bearer")
            || crate::secrets::flag_takes_secret(name, runner)
        {
            // The flag or variable name stays; its value, inline or in the
            // next argument, never prints.
            if arg.ends_with(':') {
                out.push(format!(
                    "{} [redacted]",
                    sanitize_text(arg.trim_end_matches(':'))
                ));
                header_value = true;
            } else {
                out.push(sanitize_text(name));
            }
            if inline.is_none() {
                redact_next = true;
            }
        } else if crate::secrets::value_has_secret(&arg) {
            // A token shape, a URL with a password, a `Password=` pair.
            out.push(match inline {
                Some(_) if !name.contains("://") => format!("{}=[redacted]", sanitize_text(name)),
                _ => "[redacted]".into(),
            });
        } else if arg.len() > 80 && !is_plain_path(&arg) {
            // A long opaque argument is more likely a credential than a
            // path, which stays readable (log and cache paths carry UUIDs).
            out.push("[redacted]".into());
        } else {
            out.push(sanitize_text(&arg));
        }
    }
    out.join(" ")
}

/// A filesystem path argument: absolute, home-relative, or dot-relative, with
/// no spaces or `=` and no credential-shaped segment.
fn is_plain_path(arg: &str) -> bool {
    let rooted = arg.starts_with('/')
        || arg.starts_with("~/")
        || arg.starts_with("./")
        || arg.starts_with("../");
    rooted
        && !arg.contains(|c: char| c.is_whitespace() || c == '=')
        && !crate::secrets::has_token_shape(arg)
}

/// Split a command line into words, honouring single quotes, double quotes
/// and backslash escapes, so `--api-key "abc def"` is two words, not three.
pub(crate) fn shell_words(value: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut word = String::new();
    let mut started = false;
    let mut quote: Option<char> = None;
    let mut chars = value.chars();
    while let Some(c) = chars.next() {
        match (quote, c) {
            (Some(open), c) if c == open => quote = None,
            (Some('"'), '\\') | (None, '\\') => match chars.next() {
                Some(next) => word.push(next),
                None => word.push('\\'),
            },
            (Some(_), c) => word.push(c),
            (None, '\'' | '"') => {
                quote = Some(c);
                started = true;
            }
            (None, c) if c.is_whitespace() => {
                if started || !word.is_empty() {
                    words.push(std::mem::take(&mut word));
                    started = false;
                }
            }
            (None, c) => word.push(c),
        }
    }
    if started || !word.is_empty() {
        words.push(word);
    }
    words
}

pub(crate) fn sanitize_url(value: &str) -> (String, Vec<String>) {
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

pub(crate) fn sanitize_source(value: &str) -> String {
    let value = sanitize_text(value);
    if value.contains("://") {
        sanitize_url(&value).0
    } else {
        value
    }
}

pub(crate) fn key_names(value: Option<&Value>) -> Vec<String> {
    let mut keys = value
        .and_then(Value::as_object)
        .map(|m| m.keys().map(|k| sanitize_key(k)).collect::<Vec<_>>())
        .unwrap_or_default();
    keys.sort();
    keys.dedup();
    keys
}

pub(crate) fn sanitize_key(key: &str) -> String {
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

/// Clients that read a record found under `primary`'s folders, narrowed by
/// where it was found: some cross-client reads are documented only for
/// workspace folders, and none of them reach into another client's plugin
/// cache.
pub(crate) fn compatible_clients_for(primary: &str, scope: &str, from_plugin: bool) -> Vec<String> {
    let mut clients = compatible_clients(primary);
    clients.retain(|client| match (primary, client.as_str()) {
        // Crush reads `.cursor/skills` and Cline `.claude/skills` in a
        // workspace only.
        ("cursor", "crush") | ("claude", "cline-cli") => scope == "workspace" && !from_plugin,
        // Grok Bot reads the home `~/.cursor` root, not project folders.
        ("cursor", "grok-bot") => scope == "global",
        // The Grok Build TUI reads `~/.agents/skills` but not a project's
        // `.agents/skills`, and Cursor's and Claude's skill folders only in
        // a project (its compatibility scanners); see docs/cli.md.
        ("shared", "grok-build") => scope == "global",
        ("cursor", "grok-build") | ("claude", "grok-build") => scope == "workspace" && !from_plugin,
        // Amp and Crush read Claude's skill folders, not its plugin cache.
        ("claude", "amp") | ("claude", "crush") => !from_plugin,
        _ => true,
    });
    clients
}

pub(crate) fn compatible_clients(primary: &str) -> Vec<String> {
    // A shared Agent Skills directory does not establish a native owner. It
    // is intentionally compatible with every client supported by the
    // inventory contract, while the UI renders its `shared` identity without
    // client branding.
    // Factory Droid, Amp, Junie, Crush, and the Grok Build TUI document
    // `~/.agents/skills` as a skill root (see docs/cli.md for the citations).
    const ALL_CLIENTS: &[&str] = &[
        "amp",
        "claude",
        "codex",
        "copilot",
        "crush",
        "cursor",
        "factory-droid",
        "grok-build",
        "junie",
        "opencode",
        "vscode",
    ];
    let clients: &[&str] = match primary {
        "shared" => ALL_CLIENTS,
        "codex" => &["codex", "copilot", "vscode", "cursor", "opencode"],
        // Amp and Crush also read `~/.claude/skills` and `.claude/skills`;
        // Cline and the Grok Build TUI read workspace `.claude/skills`.
        "claude" => &[
            "claude",
            "copilot",
            "vscode",
            "cursor",
            "opencode",
            "amp",
            "crush",
            "cline-cli",
            "grok-build",
        ],
        "copilot" => &["copilot", "vscode"],
        // Crush and the Grok Build TUI read workspace `.cursor/skills`.
        // Grok Bot (xAI's desktop agent) runs Cursor's agent runtime with
        // `~/.cursor` as its data root, so it shares Cursor's user skills
        // and plugins.
        "cursor" => &["cursor", "crush", "grok-bot", "grok-build"],
        "vscode" => &["vscode"],
        "opencode" => &["opencode"],
        "gemini-cli" => &["gemini-cli"],
        "pi" => &["pi"],
        "windsurf" => &["windsurf"],
        "grok-build" => &["grok-build"],
        "kiro-cli" => &["kiro-cli"],
        "cowork" => &["cowork"],
        "cline-cli" => &["cline-cli"],
        "zed" => &["zed"],
        "claude-desktop" => &["claude-desktop"],
        "factory-droid" => &["factory-droid"],
        "qwen-code" => &["qwen-code"],
        "crush" => &["crush"],
        "amp" => &["amp"],
        "junie" => &["junie"],
        "kilo-code" => &["kilo-code"],
        "antigravity" => &["antigravity"],
        "roo-code" => &["roo-code"],
        _ => &[],
    };
    clients.iter().map(|client| (*client).to_owned()).collect()
}

pub(crate) fn sanitize_text(value: &str) -> String {
    // Line breaks and tabs become spaces so words on either side stay apart;
    // every other control character (escape sequences included) is dropped.
    let value = value
        .chars()
        .map(|c| {
            if matches!(c, '\n' | '\r' | '\t') {
                ' '
            } else {
                c
            }
        })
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

pub(crate) fn is_sensitive_key(key: &str) -> bool {
    let key = key.trim_matches(['-', '"', '\'']).to_ascii_lowercase();
    key.contains("token")
        || key.contains("secret")
        || key.contains("password")
        || key.contains("api-key")
        || key.contains("apikey")
        || key.contains("authorization")
}
pub(crate) fn first_content_line(text: &str) -> String {
    text.lines()
        .map(str::trim)
        .find(|line| !line.is_empty() && *line != "---" && !line.starts_with('#'))
        .map(sanitize_text)
        .unwrap_or_else(|| "No description".into())
}
pub fn strip_jsonc(input: &str) -> String {
    // Editors on Windows often save JSON with a UTF-8 byte order mark, which
    // serde_json rejects.
    let input = input.strip_prefix('\u{feff}').unwrap_or(input);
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

#[cfg(test)]
mod command_redaction_tests {
    use super::{sanitize_command, shell_words};
    use serde_json::json;

    fn shown(command: serde_json::Value) -> String {
        sanitize_command(Some(&command))
    }

    #[test]
    fn shell_words_honour_quotes_and_escapes() {
        assert_eq!(
            shell_words(r#"srv --name "a b" 'c d' e\ f "" x"#),
            ["srv", "--name", "a b", "c d", "e f", "", "x"]
        );
        assert_eq!(shell_words("  "), Vec::<String>::new());
    }

    #[test]
    fn anything_flagged_as_a_secret_is_redacted_in_the_output() {
        let cases = [
            ("API_KEY=abcdef12345 srv", "abcdef12345"),
            (r#"srv --api-key "abc def" --x"#, "def"),
            (r#"srv -H "Authorization: Bearer zzz999""#, "zzz999"),
            ("srv Authorization: Bearer zzz999", "zzz999"),
            ("srv --token=zzz999", "zzz999"),
            ("srv postgres://u:pw1234@h/db", "pw1234"),
            ("srv DB_PWD=pw1234", "pw1234"),
        ];
        for (command, secret) in cases {
            let out = shown(json!(command));
            assert!(!out.contains(secret), "{command:?} printed {out:?}");
        }
        for (command, secret) in [
            (json!(["mysql", "-p", "hunter2x"]), "hunter2x"),
            (json!(["srv", "--password", "pw 1234"]), "1234"),
            (json!(["srv", "Authorization: Bearer zzz999"]), "zzz999"),
        ] {
            let out = shown(command.clone());
            assert!(!out.contains(secret), "{command} printed {out:?}");
        }
    }

    #[test]
    fn ordinary_arguments_stay_readable() {
        assert_eq!(
            shown(json!(["npx", "-p", "typescript", "tsc"])),
            "npx -p typescript tsc"
        );
        assert_eq!(
            shown(json!("node server.js --port 8080")),
            "node server.js --port 8080"
        );
    }
}
