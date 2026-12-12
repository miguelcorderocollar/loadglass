//! Decide whether an MCP entry carries a literal secret, judged by value.
//!
//! A key *name* such as `API_KEY` says nothing about whether the value is a
//! secret: `${API_KEY}` and `<your-token>` are references and placeholders,
//! while `--token xoxb-…` in an argument list is a secret with no key at all.
//! Values are inspected here, never copied out: the result is one boolean.

use serde_json::Value;

/// Whether `entry` holds a literal secret: a non-placeholder value under a
/// secret-looking key (env, headers, query, command flags), a well-known
/// token shape anywhere, or a password in a URL.
pub(crate) fn has_literal_secret(entry: &Value) -> bool {
    let mut maps = vec![entry.get("env"), entry.get("environment")];
    let mut args: Vec<String> = Vec::new();
    if let Some(command) = entry.get("command") {
        match command {
            Value::String(text) => args.extend(text.split_whitespace().map(unquote_word)),
            Value::Array(items) => {
                args.extend(items.iter().filter_map(Value::as_str).map(str::to_owned))
            }
            // Zed's older `command: { path, args, env }` form.
            Value::Object(object) => {
                maps.push(object.get("env"));
                args.extend(string_items(object.get("path")));
                args.extend(string_items(object.get("args")));
            }
            _ => {}
        }
    }
    args.extend(string_items(entry.get("args")));
    if maps
        .into_iter()
        .flatten()
        .any(|map| map_has_secret(map, true))
    {
        return true;
    }
    // `env_http_headers` maps a header to the *name* of an environment
    // variable, so its values are references by construction.
    if ["headers", "header", "http_headers"]
        .iter()
        .filter_map(|key| entry.get(*key))
        .any(|map| map_has_secret(map, true))
    {
        return true;
    }
    if ["url", "serverUrl", "httpUrl"]
        .iter()
        .filter_map(|key| entry.get(*key).and_then(Value::as_str))
        .any(url_has_secret)
    {
        return true;
    }
    args_have_secret(&args)
}

fn string_items(value: Option<&Value>) -> Vec<String> {
    match value {
        Some(Value::String(text)) => vec![text.clone()],
        Some(Value::Array(items)) => items
            .iter()
            .filter_map(Value::as_str)
            .map(str::to_owned)
            .collect(),
        _ => Vec::new(),
    }
}

fn unquote_word(word: &str) -> String {
    word.trim_matches(['\'', '"']).to_owned()
}

fn map_has_secret(map: &Value, by_name: bool) -> bool {
    let Some(object) = map.as_object() else {
        return false;
    };
    object.iter().any(|(key, value)| {
        let Some(value) = value.as_str() else {
            return false;
        };
        has_token_shape(value) || (by_name && is_secret_name(key) && is_literal(value))
    })
}

/// Names that hold credentials. Matching ignores case and `_`, `-`, `.`.
pub(crate) fn is_secret_name(name: &str) -> bool {
    let flat: String = name
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|c| c.to_ascii_lowercase())
        .collect();
    // `TOKEN_FILE`, `OAUTH_CLIENT_ID`, `AUTH_URL` name where a credential
    // lives or who it belongs to, not the credential.
    if flat.is_empty()
        || ["file", "path", "env", "id", "url", "dir"]
            .iter()
            .any(|suffix| flat.ends_with(suffix))
    {
        return false;
    }
    [
        "token",
        "secret",
        "passw",
        "apikey",
        "authorization",
        "credential",
        "privatekey",
        "accesskey",
        "bearer",
        "cookie",
        "signature",
        "auth",
    ]
    .iter()
    .any(|needle| flat.contains(needle))
        || flat == "key"
        || flat == "sig"
}

/// True when `value` stands for a reference or placeholder instead of the
/// secret itself: `${API_KEY}`, `$TOKEN`, `{{ token }}`, `{env:TOKEN}`,
/// `<your-token>`, `%TOKEN%`, `YOUR_API_KEY`, and the like.
pub(crate) fn is_reference(value: &str) -> bool {
    let value = value.trim();
    if value.is_empty() {
        return true;
    }
    let lower = value.to_ascii_lowercase();
    if lower.contains("${")
        || lower.contains("{{")
        || lower.contains("{env:")
        || lower.contains("{file:")
        || lower.contains("{secret:")
        || lower.contains("{var:")
        || lower.contains("{input:")
        || lower.starts_with("your-")
        || lower.starts_with("your_")
        || lower.starts_with("your ")
        || lower.ends_with("_here")
        || lower.ends_with("-here")
        || matches!(
            lower.as_str(),
            "changeme" | "change-me" | "placeholder" | "redacted" | "[redacted]" | "todo"
        )
    {
        return true;
    }
    // Runs of `x`, `*`, `.` or `-` stand in for a hidden value.
    if value.len() >= 3
        && value
            .chars()
            .all(|c| matches!(c, 'x' | 'X' | '*' | '.' | '-' | '_'))
    {
        return true;
    }
    value.split_whitespace().any(|word| {
        let mut chars = word.chars();
        match chars.next() {
            Some('$') => chars
                .next()
                .is_some_and(|next| next.is_ascii_alphabetic() || matches!(next, '_' | '{' | '(')),
            Some('<') => word.len() > 2 && word.ends_with('>'),
            Some('{') => word.len() > 2 && word.ends_with('}'),
            Some('%') => word.len() > 2 && word.ends_with('%'),
            _ => false,
        }
    })
}

/// A real value under a secret-looking name: not a reference, not a
/// filesystem path (`GOOGLE_APPLICATION_CREDENTIALS=/etc/key.json`), and not a
/// boolean flag (`AUTH_ENABLED=true`).
fn is_literal(value: &str) -> bool {
    let value = value.trim();
    if is_reference(value) {
        return false;
    }
    let lower = value.to_ascii_lowercase();
    if matches!(
        lower.as_str(),
        "true" | "false" | "yes" | "no" | "on" | "off" | "0" | "1" | "none" | "null"
    ) {
        return false;
    }
    let path_like = !value.contains(char::is_whitespace)
        && (value.starts_with('/')
            || value.starts_with("~/")
            || value.starts_with("./")
            || value.starts_with("../"));
    !path_like || has_token_shape(value)
}

/// A well-known credential format anywhere in `text`. Recognized prefixes
/// need a long, random-looking tail, so a name like `sk-learn` is not one.
pub(crate) fn has_token_shape(text: &str) -> bool {
    text.split(|c: char| !(c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.')))
        .any(word_is_token)
}

fn word_is_token(word: &str) -> bool {
    let tail_ok = |tail: &str, min: usize| {
        tail.len() >= min
            && tail
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-'))
    };
    for (prefix, min) in [
        ("ghp_", 30),
        ("gho_", 30),
        ("ghu_", 30),
        ("ghs_", 30),
        ("ghr_", 30),
        ("github_pat_", 30),
        ("glpat-", 20),
        ("sk_live_", 16),
        ("rk_live_", 16),
        ("AIza", 30),
        ("npm_", 30),
        ("hf_", 30),
        ("pypi-", 40),
    ] {
        if word
            .strip_prefix(prefix)
            .is_some_and(|tail| tail_ok(tail, min))
        {
            return true;
        }
    }
    // OpenAI and Anthropic keys: `sk-…`, `sk-proj-…`, `sk-ant-…`.
    if let Some(tail) = word.strip_prefix("sk-") {
        if tail_ok(tail, 20) && tail.chars().any(|c| c.is_ascii_digit()) {
            return true;
        }
    }
    // Slack: `xoxb-`, `xoxp-`, `xoxa-`, `xoxr-`, `xoxs-`.
    if let Some(tail) = word.strip_prefix("xox") {
        let mut chars = tail.chars();
        if chars.next().is_some_and(|kind| "abprs".contains(kind))
            && chars.next() == Some('-')
            && tail_ok(chars.as_str(), 10)
        {
            return true;
        }
    }
    // AWS access key ids.
    if word.len() == 20
        && (word.starts_with("AKIA") || word.starts_with("ASIA"))
        && word
            .chars()
            .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit())
    {
        return true;
    }
    // JSON Web Tokens: three base64url segments, the first a `{"` header.
    if word.starts_with("eyJ") {
        let parts: Vec<&str> = word.split('.').collect();
        return parts.len() == 3
            && parts[0].len() >= 10
            && parts[1].len() >= 10
            && parts
                .iter()
                .all(|part| !part.is_empty() && tail_ok(part, 1));
    }
    false
}

/// A URL with a literal password, a token in its user info, a token shape
/// anywhere, or a literal value under a secret-looking query key.
fn url_has_secret(url: &str) -> bool {
    if has_token_shape(url) {
        return true;
    }
    let Some((_, rest)) = url.split_once("://") else {
        return false;
    };
    let authority_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    if let Some((userinfo, _)) = rest[..authority_end].rsplit_once('@') {
        if let Some((_, password)) = userinfo.split_once(':') {
            if is_literal(password) {
                return true;
            }
        }
    }
    let Some((_, query)) = rest.split_once('?') else {
        return false;
    };
    let query = query.split_once('#').map_or(query, |(query, _)| query);
    query.split('&').any(|pair| {
        pair.split_once('=')
            .is_some_and(|(key, value)| is_secret_name(key) && is_literal(value))
    })
}

/// Command-line arguments: `--token VALUE`, `--api-key=VALUE`, `-H
/// "Authorization: Bearer VALUE"`, `KEY=VALUE`, URLs with passwords, and bare
/// token shapes.
fn args_have_secret(args: &[String]) -> bool {
    let mut index = 0;
    while index < args.len() {
        let arg = args[index].as_str();
        index += 1;
        if has_token_shape(arg) || (arg.contains("://") && url_has_secret(arg)) {
            return true;
        }
        let lower = arg.to_ascii_lowercase();
        if matches!(lower.as_str(), "-h" | "--header" | "--headers") {
            if args.get(index).is_some_and(|next| header_has_secret(next)) {
                return true;
            }
            continue;
        }
        if header_has_secret(arg) {
            return true;
        }
        // A header split by whitespace (`Authorization: Bearer abc` from a
        // string command): the name ends with `:`, the value follows.
        if let Some(name) = arg.strip_suffix(':') {
            if is_secret_name(name) {
                let value = args[index..].iter().find(|word| {
                    !matches!(
                        word.to_ascii_lowercase().as_str(),
                        "bearer" | "basic" | "token"
                    )
                });
                if value.is_some_and(|word| is_literal(word)) {
                    return true;
                }
            }
            continue;
        }
        let (name, inline) = match arg.split_once('=') {
            Some((name, value)) => (name, Some(value)),
            None => (arg, None),
        };
        if !is_secret_name(name.trim_start_matches('-')) {
            continue;
        }
        match inline {
            Some(value) if is_literal(value) => return true,
            Some(_) => {}
            None if arg.starts_with('-')
                && args
                    .get(index)
                    .is_some_and(|next| !next.starts_with('-') && is_literal(next)) =>
            {
                return true;
            }
            None => {}
        }
    }
    false
}

/// `Name: value` where the name is secret-looking and the value literal.
fn header_has_secret(text: &str) -> bool {
    text.split_once(':').is_some_and(|(name, value)| {
        !name.contains(char::is_whitespace) && is_secret_name(name) && is_literal(value)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// Token-shaped strings are built at run time so the source never holds a
    /// complete lookalike credential that secret scanners would flag.
    fn github_token() -> String {
        format!("gh{}_{}", "p", "A1".repeat(18))
    }

    fn slack_token() -> String {
        format!("xox{}-{}", "b", "1234567890-abcdefghij")
    }

    fn aws_key() -> String {
        format!("AK{}{}", "IA", "ABCDEFGH12345678")
    }

    #[test]
    fn references_and_placeholders_are_not_secrets() {
        for value in [
            "${API_KEY}",
            "$OTHER",
            "<your-token>",
            "{{API_KEY}}",
            "{env:API_KEY}",
            "%API_KEY%",
            "YOUR_API_KEY",
            "your-token-here",
            "Bearer ${TOKEN}",
            "Bearer $TOKEN",
            "xxxxxxxx",
            "",
        ] {
            let entry = json!({"command":"srv","env":{"API_KEY": value},"headers":{"Authorization": value}});
            assert!(!has_literal_secret(&entry), "{value:?} was flagged");
        }
    }

    #[test]
    fn plain_values_under_ordinary_keys_are_not_secrets() {
        let entry =
            json!({"command":"srv","env":{"K":"plain","NODE_ENV":"production","DEBUG":"1"}});
        assert!(!has_literal_secret(&entry));
        let entry = json!({"url":"https://example.test/mcp?page=2&format=json","headers":{"Accept":"application/json"}});
        assert!(!has_literal_secret(&entry));
        let paths = json!({"command":"srv","env":{"GOOGLE_APPLICATION_CREDENTIALS":"/etc/sa.json","AUTH_ENABLED":"true","TOKEN_FILE":"x"}});
        assert!(!has_literal_secret(&paths));
    }

    #[test]
    fn literal_values_under_secret_keys_are_secrets() {
        assert!(has_literal_secret(
            &json!({"command":"srv","env":{"API_KEY":"hunter2hunter2"}})
        ));
        assert!(has_literal_secret(
            &json!({"command":"srv","environment":{"DB_PASSWORD":"pw"}})
        ));
        assert!(has_literal_secret(
            &json!({"url":"https://h/mcp","headers":{"Authorization":"Bearer abc123"}})
        ));
        assert!(has_literal_secret(
            &json!({"url":"https://h/mcp","http_headers":{"X-Api-Key":"abc123"}})
        ));
        assert!(has_literal_secret(
            &json!({"url":"https://h/mcp?api_key=abc123"})
        ));
        assert!(has_literal_secret(
            &json!({"command":{"path":"zed-mcp","env":{"TOKEN":"x1"}}})
        ));
    }

    #[test]
    fn env_http_headers_hold_variable_names_not_secrets() {
        let entry =
            json!({"url":"https://h/mcp","env_http_headers":{"Authorization":"MY_TOKEN_VAR"}});
        assert!(!has_literal_secret(&entry));
    }

    #[test]
    fn token_shapes_are_found_anywhere() {
        let gh = github_token();
        let slack = slack_token();
        let aws = aws_key();
        assert!(has_literal_secret(
            &json!({"command":"srv","env":{"HARMLESS": gh}})
        ));
        assert!(has_literal_secret(
            &json!({"url":"https://h/mcp","headers":{"X-Thing": format!("Bearer {slack}")}})
        ));
        assert!(has_literal_secret(
            &json!({"command":["npx","srv","--token", slack]})
        ));
        assert!(has_literal_secret(
            &json!({"command":"npx","args":["--api-key=".to_owned() + &aws]})
        ));
        assert!(has_literal_secret(
            &json!({"command":"npx","args":["srv", gh]})
        ));
        assert!(has_literal_secret(
            &json!({"command": format!("npx srv --token {slack}")})
        ));
        assert!(has_literal_secret(
            &json!({"url": format!("https://h/mcp/{gh}/sse")})
        ));
        assert!(!has_token_shape("sk-learn"));
        assert!(!has_token_shape("ghp_short"));
    }

    #[test]
    fn flag_values_are_judged_by_value() {
        assert!(has_literal_secret(
            &json!({"command":"npx","args":["srv","--password","hunter2"]})
        ));
        assert!(has_literal_secret(
            &json!({"command":"npx","args":["srv","-H","Authorization: Bearer abc123"]})
        ));
        assert!(has_literal_secret(
            &json!({"command":"npx srv -H 'Authorization: Bearer abc123'"})
        ));
        assert!(has_literal_secret(
            &json!({"command":"npx","args":["srv","API_KEY=abc123"]})
        ));
        assert!(!has_literal_secret(
            &json!({"command":"npx","args":["srv","--token","${TOKEN}"]})
        ));
        assert!(!has_literal_secret(
            &json!({"command":"npx","args":["srv","--token=$TOKEN"]})
        ));
        assert!(!has_literal_secret(
            &json!({"command":"npx","args":["srv","--token-file","/run/secrets/t"]})
        ));
        assert!(!has_literal_secret(
            &json!({"command":"npx","args":["srv","--token","--verbose"]})
        ));
        assert!(!has_literal_secret(
            &json!({"command":"npx","args":["-y","@scope/pkg@1.2.3","--port","8080"]})
        ));
    }

    #[test]
    fn url_passwords_are_secrets_but_users_and_placeholders_are_not() {
        assert!(has_literal_secret(
            &json!({"url":"https://u:pass123@host.test/mcp"})
        ));
        assert!(!has_literal_secret(
            &json!({"url":"https://u:${PASS}@host.test/mcp"})
        ));
        assert!(!has_literal_secret(
            &json!({"url":"https://user@host.test/mcp"})
        ));
        assert!(!has_literal_secret(
            &json!({"url":"https://host.test/mcp?token=${TOKEN}"})
        ));
        assert!(!has_literal_secret(
            &json!({"url":"https://host.test/mcp?token={TOKEN}"})
        ));
    }
}
