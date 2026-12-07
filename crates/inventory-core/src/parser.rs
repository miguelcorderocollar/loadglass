//! Parsers and redaction helpers for untrusted source content.

use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

pub(crate) fn parse_frontmatter(text: &str) -> BTreeMap<String, String> {
    let mut result = BTreeMap::new();
    let mut lines = text.lines();
    if lines.next().map(str::trim) != Some("---") {
        return result;
    }
    let body: Vec<&str> = lines.take_while(|line| line.trim() != "---").collect();
    let mut index = 0;
    while index < body.len() {
        let line = body[index];
        index += 1;
        // Only top-level keys describe the skill; nested maps such as
        // `metadata:` must not override them.
        if line.starts_with([' ', '\t']) {
            continue;
        }
        let Some((key, value)) = line.trim().split_once(':') else {
            continue;
        };
        let key = key.trim().to_ascii_lowercase();
        if !["name", "description", "version"].contains(&key.as_str()) {
            continue;
        }
        let value = value.trim();
        // YAML block scalars (`>`, `|`, with optional chomping) and plain
        // values continued on indented lines.
        let block = value.is_empty() || value.starts_with(['>', '|']);
        if block {
            let folded = !value.starts_with('|');
            let mut parts = Vec::new();
            while index < body.len()
                && (body[index].starts_with([' ', '\t']) || body[index].trim().is_empty())
            {
                parts.push(body[index].trim());
                index += 1;
            }
            let joined = if folded {
                parts
                    .iter()
                    .filter(|part| !part.is_empty())
                    .copied()
                    .collect::<Vec<_>>()
                    .join(" ")
            } else {
                parts.join("\n").trim().to_owned()
            };
            result.insert(key, joined);
        } else {
            result.insert(key, unquote(value).to_owned());
        }
    }
    result
}

pub(crate) fn parse_json_mcps(text: &str) -> Result<Vec<(String, Value)>, String> {
    let value: Value = serde_json::from_str(&strip_jsonc(text)).map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for container in [
        value.get("mcpServers"),
        value.get("servers"),
        value.get("mcp"),
        value.get("context_servers"),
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

pub(crate) fn parse_toml_mcps(text: &str) -> Result<Vec<(String, Value)>, String> {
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

pub(crate) fn mcp_details(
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
        .or_else(|| value.get("serverUrl"))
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

pub(crate) fn sanitize_command(value: Option<&Value>) -> String {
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

pub(crate) fn shell_words(value: &str) -> Vec<String> {
    value
        .split_whitespace()
        .map(|s| s.trim_matches(['\'', '"']).to_owned())
        .collect()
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

pub(crate) fn compatible_clients(primary: &str) -> Vec<String> {
    // A shared Agent Skills directory does not establish a native owner. It
    // is intentionally compatible with every client supported by the
    // inventory contract, while the UI renders its `shared` identity without
    // client branding.
    const ALL_CLIENTS: &[&str] = &["claude", "codex", "copilot", "cursor", "opencode", "vscode"];
    let clients: &[&str] = match primary {
        "shared" => ALL_CLIENTS,
        "codex" => &["codex", "copilot", "vscode", "cursor", "opencode"],
        "claude" => &["claude", "copilot", "vscode", "cursor", "opencode"],
        "copilot" => &["copilot", "vscode"],
        "cursor" => &["cursor"],
        "vscode" => &["vscode"],
        "opencode" => &["opencode"],
        "gemini-cli" => &["gemini-cli"],
        "pi" => &["pi"],
        "windsurf" => &["windsurf"],
        "grok-build" => &["grok-build"],
        "kiro-cli" => &["kiro-cli"],
        "cowork" => &["cowork"],
        _ => &[],
    };
    clients.iter().map(|client| (*client).to_owned()).collect()
}

pub(crate) fn sanitize_text(value: &str) -> String {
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
pub(crate) fn unquote(value: &str) -> &str {
    value
        .strip_prefix('"')
        .and_then(|v| v.strip_suffix('"'))
        .or_else(|| value.strip_prefix('\'').and_then(|v| v.strip_suffix('\'')))
        .unwrap_or(value)
}

pub(crate) fn strip_jsonc(input: &str) -> String {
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
mod frontmatter_tests {
    use super::parse_frontmatter;

    #[test]
    fn reads_folded_literal_and_plain_values_but_not_nested_keys() {
        let parsed = parse_frontmatter(
            "---\nname: demo\ndescription: >\n  First line\n  second line.\nmetadata:\n  version: 9\nversion: \"1.2\"\n---\nbody\n",
        );
        assert_eq!(parsed["name"], "demo");
        assert_eq!(parsed["description"], "First line second line.");
        assert_eq!(parsed["version"], "1.2");
        let literal = parse_frontmatter("---\ndescription: |-\n  a\n  b\n---\n");
        assert_eq!(literal["description"], "a\nb");
    }
}
