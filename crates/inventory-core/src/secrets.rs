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
            Value::String(text) => args.extend(crate::parser::shell_words(text)),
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
        .any(|map| map_has_secret(map, false))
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

/// `text` with every secret [`secret_spans`] finds replaced by dots, for
/// showing free text such as a log line.
pub fn mask_secrets(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    for span in secret_spans(text) {
        if span.start < at {
            continue;
        }
        out.push_str(&text[at..span.start]);
        out.push_str("••••");
        at = span.end;
    }
    out.push_str(&text[at..]);
    out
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

/// `is_header` maps also treat `Bearer <literal>` as a secret under any name.
fn map_has_secret(map: &Value, is_header: bool) -> bool {
    let Some(object) = map.as_object() else {
        return false;
    };
    object.iter().any(|(key, value)| {
        let Some(value) = value.as_str() else {
            return false;
        };
        value_has_secret(value)
            || (is_secret_name(key) && is_literal(value))
            || (is_header && auth_scheme_literal(value))
    })
}

/// Secrets recognizable from a value alone: token shapes, URLs carrying
/// credentials (`DATABASE_URL=postgres://u:pw@host/db`, whatever the key is
/// called), and `Password=…` pairs inside connection strings.
pub(crate) fn value_has_secret(value: &str) -> bool {
    has_token_shape(value)
        || (value.contains("://") && url_has_secret(value))
        || (value.contains(';') && pairs_have_secret(value))
}

/// `Server=x;Password=abc;` style pairs.
fn pairs_have_secret(value: &str) -> bool {
    value.split(';').any(|pair| {
        pair.split_once('=')
            .is_some_and(|(key, value)| is_secret_name(key.trim()) && is_literal(value))
    })
}

/// `Bearer abc123` or `Basic dXNlcjpwdw==`: a credential whatever the header
/// is called.
fn auth_scheme_literal(value: &str) -> bool {
    value
        .trim()
        .split_once(char::is_whitespace)
        .is_some_and(|(scheme, rest)| {
            matches!(scheme.to_ascii_lowercase().as_str(), "bearer" | "basic") && is_literal(rest)
        })
}

/// Names that hold credentials. Matching ignores case and `_`, `-`, `.`.
pub(crate) fn is_secret_name(name: &str) -> bool {
    // Words split at separators and at camelCase boundaries (`sshKey`).
    let mut words: Vec<String> = Vec::new();
    let mut previous_lower = false;
    for c in name.chars() {
        if !c.is_ascii_alphanumeric() {
            previous_lower = false;
            words.push(String::new());
            continue;
        }
        if c.is_ascii_uppercase() && previous_lower {
            words.push(String::new());
        }
        if words.is_empty() {
            words.push(String::new());
        }
        words
            .last_mut()
            .expect("a word was just pushed")
            .push(c.to_ascii_lowercase());
        previous_lower = c.is_ascii_lowercase();
    }
    words.retain(|word| !word.is_empty());
    let flat: String = words.concat();
    // `TOKEN_FILE`, `OAUTH_CLIENT_ID`, `AUTH_PORT`, `MAX_TOKENS`,
    // `TOKEN_TYPE`, `SECRET_NAME`: where a credential lives, who it belongs
    // to, or a setting about it, not the credential.
    const NOT_CREDENTIALS: [&str; 25] = [
        "file",
        "path",
        "env",
        "id",
        "url",
        "dir",
        "port",
        "host",
        "type",
        "mode",
        "method",
        "name",
        "domain",
        "limit",
        "tokens",
        "tokenizer",
        "count",
        "size",
        "enabled",
        "timeout",
        "ttl",
        "expiry",
        "version",
        "format",
        "scheme",
    ];
    if flat.is_empty() || NOT_CREDENTIALS.iter().any(|suffix| flat.ends_with(suffix)) {
        return false;
    }
    // `GIT_AUTHOR_*` is not `auth`, while `authorization` still is.
    let masked = flat.replace("authorization", "").replace("author", "");
    flat.contains("authorization")
        || masked.contains("auth")
        || [
            "token",
            "secret",
            "passw",
            "apikey",
            "credential",
            "privatekey",
            "accesskey",
            "bearer",
            "cookie",
            "signature",
            "connectionstring",
        ]
        .iter()
        .any(|needle| flat.contains(needle))
        || flat.ends_with("dsn")
        || words
            .last()
            .is_some_and(|last| matches!(last.as_str(), "key" | "sig" | "pat" | "pwd"))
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
        || [
            "changeme",
            "change_me",
            "change-me",
            "replaceme",
            "replace_me",
            "replace-me",
        ]
        .iter()
        .any(|marker| lower.contains(marker))
        || matches!(
            lower.as_str(),
            "placeholder" | "redacted" | "[redacted]" | "todo"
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
/// boolean or a plain number (`AUTH_ENABLED=true`, `TOKEN_TTL=3600`).
fn is_literal(value: &str) -> bool {
    let value = value.trim();
    if is_reference(value) {
        return false;
    }
    let lower = value.to_ascii_lowercase();
    if matches!(
        lower.as_str(),
        "true" | "false" | "yes" | "no" | "on" | "off" | "none" | "null"
    ) || value
        .chars()
        .all(|c| c.is_ascii_digit() || matches!(c, '.' | '-'))
    {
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
        ("sk_test_", 16),
        ("rk_test_", 16),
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
    let runner = args.first().is_some_and(|first| is_package_runner(first));
    let mut index = 0;
    while index < args.len() {
        let arg = args[index].as_str();
        index += 1;
        if value_has_secret(arg) {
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
        if !flag_takes_secret(name, runner) {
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

/// `npx -p typescript tsc`: `-p` names a package for these runners, but is a
/// password flag (`mysql -p`) for everything else.
pub(crate) fn is_package_runner(program: &str) -> bool {
    let program = program.rsplit('/').next().unwrap_or(program);
    matches!(
        program,
        "npx"
            | "pnpx"
            | "bunx"
            | "uvx"
            | "npm"
            | "pnpm"
            | "yarn"
            | "bun"
            | "uv"
            | "pip"
            | "pipx"
            | "deno"
            | "docker"
            | "podman"
    )
}

/// A flag or variable name whose value is a credential.
pub(crate) fn flag_takes_secret(name: &str, runner: bool) -> bool {
    (!runner && name == "-p") || is_secret_name(name.trim_start_matches('-'))
}

/// The header name of a `Name: value` argument that carries a credential.
pub(crate) fn secret_header_name(arg: &str) -> Option<&str> {
    let (name, value) = arg.split_once(':')?;
    (!name.contains(char::is_whitespace)
        && !value.is_empty()
        && ((is_secret_name(name) && is_literal(value)) || auth_scheme_literal(value)))
    .then_some(name)
}

/// `Name: value` where the name is secret-looking and the value literal.
fn header_has_secret(text: &str) -> bool {
    secret_header_name(text).is_some()
}

/// Byte ranges of literal secrets inside free text, such as a file in a
/// skill folder: well-known token shapes anywhere, literal values after a
/// secret-looking name (`API_KEY=…`, `"token": "…"`, `password: …`),
/// `Bearer …` credentials, and passwords or secret query values inside URLs.
/// The ranges never split a character, are sorted, and do not overlap. Only
/// the value is covered, so `API_KEY=` stays readable around a masked value.
pub(crate) fn secret_spans(text: &str) -> Vec<std::ops::Range<usize>> {
    let mut spans = Vec::new();
    token_spans(text, &mut spans);
    private_key_spans(text, &mut spans);
    let mut offset = 0;
    for line in text.split_inclusive('\n') {
        assignment_spans(line, offset, &mut spans);
        url_spans(line, offset, &mut spans);
        offset += line.len();
    }
    spans.sort_by_key(|span| (span.start, std::cmp::Reverse(span.end)));
    let mut merged: Vec<std::ops::Range<usize>> = Vec::with_capacity(spans.len());
    for span in spans {
        match merged.last_mut() {
            Some(last) if span.start <= last.end => last.end = last.end.max(span.end),
            _ => merged.push(span),
        }
    }
    merged
}

/// PEM private keys: every line between `-----BEGIN … PRIVATE KEY-----`
/// and its `-----END` line. The marker lines stay readable so a person can
/// see what was hidden; a block without an end is masked to the end.
fn private_key_spans(text: &str, spans: &mut Vec<std::ops::Range<usize>>) {
    let mut offset = 0;
    let mut inside = false;
    for line in text.split_inclusive('\n') {
        let trimmed = line.trim();
        if !inside {
            inside = trimmed.starts_with("-----BEGIN") && trimmed.ends_with("PRIVATE KEY-----");
        } else if trimmed.starts_with("-----END") {
            inside = false;
        } else {
            // Each line on its own: masking must never touch a line break.
            let content = line.trim_end_matches(['\n', '\r']).len();
            if content > 0 {
                spans.push(offset..offset + content);
            }
        }
        offset += line.len();
    }
}

fn is_word_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-' | b'.')
}

/// Token-shaped words (`ghp_…`, `sk-…`, JWTs, AWS key ids).
fn token_spans(text: &str, spans: &mut Vec<std::ops::Range<usize>>) {
    let bytes = text.as_bytes();
    let mut start = None;
    for index in 0..=bytes.len() {
        let inside = index < bytes.len() && is_word_byte(bytes[index]);
        match (inside, start) {
            (true, None) => start = Some(index),
            (false, Some(begin)) => {
                start = None;
                // A sentence's full stop is not part of the token.
                let word = text[begin..index].trim_end_matches('.');
                if word_is_token(word) {
                    spans.push(begin..begin + word.len());
                }
            }
            _ => {}
        }
    }
}

/// The value that starts at `from` in `line`: a quoted string (without its
/// quotes) or a bare word that ends at whitespace or `,;}]`.
fn value_at(line: &str, from: usize) -> Option<std::ops::Range<usize>> {
    let rest = &line[from..];
    let trimmed = rest.trim_start_matches([' ', '\t']);
    let start = from + (rest.len() - trimmed.len());
    let mut chars = trimmed.chars();
    match chars.next()? {
        quote @ ('"' | '\'' | '`') => {
            let inner = &trimmed[1..];
            let end = inner.find(quote)?;
            Some(start + 1..start + 1 + end)
        }
        _ => {
            let end = trimmed
                .find(|c: char| c.is_whitespace() || matches!(c, ',' | ';' | '}' | ']' | ')'))
                .unwrap_or(trimmed.len());
            (end > 0).then_some(start..start + end)
        }
    }
}

/// The name that ends just before `end` in `line`, without quotes, `export`,
/// or surrounding spaces.
fn name_before(line: &str, end: usize) -> &str {
    let head = line[..end].trim_end_matches([' ', '\t']);
    let head = head.trim_end_matches(['"', '\'']);
    // `rfind` gives where the separator character starts; step over the
    // whole character, which may be several bytes (`Größe:`, `値=`).
    let start = head
        .char_indices()
        .rev()
        .find(|(_, c)| !(c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.')))
        .map_or(0, |(index, c)| index + c.len_utf8());
    &head[start..]
}

/// `NAME=value`, `NAME: value`, `"name": "value"`, `--token value`, and
/// `Bearer value`: literal values under secret-looking names. Values with
/// spaces are prose (`password: use the one from the vault`), not secrets.
fn assignment_spans(line: &str, offset: usize, spans: &mut Vec<std::ops::Range<usize>>) {
    let mut push = |range: std::ops::Range<usize>| {
        let value = &line[range.clone()];
        let quoted =
            range.start > 0 && matches!(line.as_bytes()[range.start - 1], b'"' | b'\'' | b'`');
        if value.len() >= 4
            && !value.contains(char::is_whitespace)
            && is_literal(value)
            && (quoted || bare_value_is_secret(value))
        {
            spans.push(offset + range.start..offset + range.end);
        }
    };
    for (index, c) in line.char_indices() {
        if !matches!(c, '=' | ':') {
            continue;
        }
        // `://` belongs to a URL, `==` and `:=` to code, not an assignment.
        let next = line[index + 1..].chars().next();
        if matches!(next, Some('/' | '=')) || line[..index].ends_with([':', '=', '!', '<', '>']) {
            continue;
        }
        let name = name_before(line, index);
        if name.is_empty() || !is_secret_name(name.trim_start_matches('-')) {
            continue;
        }
        if let Some(range) = value_at(line, index + 1) {
            push(range);
        }
    }
    // `--token value` and `Bearer value`.
    let mut words = line
        .split_ascii_whitespace()
        .map(|word| (word.as_ptr() as usize - line.as_ptr() as usize, word));
    while let Some((_, word)) = words.next() {
        let flag = word.starts_with("--") && is_secret_name(word.trim_start_matches('-'));
        let scheme = matches!(word.to_ascii_lowercase().as_str(), "bearer" | "basic");
        if !(flag || scheme) || word.contains('=') {
            continue;
        }
        if let Some((start, _)) = words.next() {
            if let Some(range) = value_at(line, start) {
                push(range);
            }
        }
    }
}

/// An unquoted value in code is usually an expression (`os.environ["X"]`,
/// `getpass()`, `config.token`), not a secret. Count it only when it holds no
/// call, index, or member syntax and looks random: a digit, or 16+ characters.
fn bare_value_is_secret(value: &str) -> bool {
    !value.contains(['(', ')', '[', ']', '{', '}', '.'])
        && (value.chars().any(|c| c.is_ascii_digit()) || value.len() >= 16)
}

/// Passwords in `scheme://user:password@host` and secret query values.
fn url_spans(line: &str, offset: usize, spans: &mut Vec<std::ops::Range<usize>>) {
    let mut search = 0;
    while let Some(found) = line[search..].find("://") {
        let rest_start = search + found + 3;
        let rest = &line[rest_start..];
        let url_end = rest
            .find(|c: char| c.is_whitespace() || matches!(c, '"' | '\'' | '`' | '<' | '>' | ')'))
            .unwrap_or(rest.len());
        let url = &rest[..url_end];
        let authority_end = url.find(['/', '?', '#']).unwrap_or(url.len());
        if let Some(at) = url[..authority_end].rfind('@') {
            if let Some(colon) = url[..at].find(':') {
                let password = &url[colon + 1..at];
                if is_literal(password) {
                    let start = offset + rest_start + colon + 1;
                    spans.push(start..start + password.len());
                }
            }
        }
        if let Some(question) = url.find('?') {
            let query_end = url.find('#').unwrap_or(url.len()).max(question + 1);
            let mut pair_start = question + 1;
            for pair in url[question + 1..query_end].split('&') {
                if let Some((key, value)) = pair.split_once('=') {
                    if is_secret_name(key) && is_literal(value) && !value.is_empty() {
                        let start = offset + rest_start + pair_start + key.len() + 1;
                        spans.push(start..start + value.len());
                    }
                }
                pair_start += pair.len() + 1;
            }
        }
        search = rest_start + url_end;
        if search >= line.len() {
            break;
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn masks_secrets_in_free_text() {
        assert_eq!(
            mask_secrets("16:00 rsync failed (1)"),
            "16:00 rsync failed (1)"
        );
        let token = concat!("gh", "p_", "0123456789abcdefghijABCDEFGHIJ012345");
        let masked = mask_secrets(&format!("login with {token} failed"));
        assert!(
            !masked.contains(token) && masked.contains("••••"),
            "{masked}"
        );
        assert!(masked.starts_with("login with ") && masked.ends_with(" failed"));
    }

    #[test]
    fn secret_spans_handle_non_ascii_names_and_values() {
        for line in [
            "Größe: 10",
            "Größe=10",
            "Configuración: usa el valor",
            "contraseña: hunter22x",
            "パスワード: abc123def",
            "设置=值",
            "🔑: secret-value-1",
            "token🔑=abc123def",
            "ключ: значение",
            "éa:b=c:é",
        ] {
            let spans = secret_spans(line);
            for span in &spans {
                assert!(
                    line.is_char_boundary(span.start) && line.is_char_boundary(span.end),
                    "{line}"
                );
            }
        }
        // A secret-looking name after a non-ASCII word is still found.
        let text = "Größe API_KEY=abc123def456";
        let spans = secret_spans(text);
        assert_eq!(spans.len(), 1);
        assert_eq!(&text[spans[0].clone()], "abc123def456");
    }

    #[test]
    fn secret_spans_never_panic_on_mixed_utf8() {
        // A small deterministic generator: mixes ASCII separators, secret
        // names, and multi-byte characters at every position.
        let pieces = [
            "é",
            "ß",
            "値",
            "🔑",
            "Ж",
            " ",
            ":",
            "=",
            "\"",
            "'",
            "`",
            "@",
            "?",
            "&",
            "/",
            "://",
            "token",
            "password",
            "Bearer",
            "--api-key",
            "abc123def456",
            "\n",
            "-----BEGIN RSA PRIVATE KEY-----",
            ",",
            ";",
            "}",
        ];
        let mut seed: u64 = 0x2545_f491_4f6c_dd1d;
        for _ in 0..4_000 {
            let mut text = String::new();
            for _ in 0..12 {
                seed ^= seed << 13;
                seed ^= seed >> 7;
                seed ^= seed << 17;
                text.push_str(pieces[(seed % pieces.len() as u64) as usize]);
            }
            for span in secret_spans(&text) {
                assert!(
                    text.is_char_boundary(span.start) && text.is_char_boundary(span.end),
                    "{text:?}"
                );
                assert!(!text[span].contains('\n'), "{text:?}");
            }
        }
    }

    #[test]
    fn pem_private_key_bodies_are_masked_line_by_line() {
        let body = [
            "MIIEowIBAAKCAQEA1234567890abcdef",
            "ZmFrZS1rZXktZm9yLXRlc3Rz",
        ];
        let text = format!(
            "key:\n-----BEGIN RSA PRIVATE KEY-----\n{}\n{}\n-----END RSA PRIVATE KEY-----\nafter\n",
            body[0], body[1]
        );
        let spans = secret_spans(&text);
        let masked: Vec<&str> = spans.iter().map(|span| &text[span.clone()]).collect();
        assert_eq!(masked, body);
        // A public key or certificate is not a secret.
        assert!(secret_spans("-----BEGIN PUBLIC KEY-----\nMIIBIjANBgkqhkiG9w0BAQEFAAOCAQ8A\n-----END PUBLIC KEY-----\n").is_empty());
        // No end marker: masked to the end.
        let open = "-----BEGIN OPENSSH PRIVATE KEY-----\nb3BlbnNzaC1rZXktdjE\n";
        assert_eq!(secret_spans(open).len(), 1);
    }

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

    #[test]
    fn urls_and_connection_strings_with_credentials_are_secrets_under_any_name() {
        for (key, value) in [
            ("DATABASE_URL", "postgres://u:PW1234@h/db"),
            ("REDIS_URL", "redis://:hunter2@cache:6379"),
            ("MONGODB_URI", "mongodb://admin:s3cret@m/db"),
            ("CONNECTION_STRING", "Server=x;Database=y;Password=abc123"),
            ("DB", "Server=x;Pwd=abc123;"),
            ("SENTRY_DSN", "https://abcdef0123@o1.ingest.example.test/1"),
        ] {
            let entry = json!({"command":"srv","env":{key: value}});
            assert!(has_literal_secret(&entry), "{key} was not flagged");
        }
        for (key, value) in [
            ("DATABASE_URL", "postgres://u@h/db"),
            ("DATABASE_URL", "postgres://u:${PW}@h/db"),
            ("API_URL", "https://api.example.test/v1"),
            ("CONNECTION_STRING", "Server=x;Password=${DB_PASSWORD}"),
        ] {
            let entry = json!({"command":"srv","env":{key: value}});
            assert!(!has_literal_secret(&entry), "{key}={value} was flagged");
        }
    }

    #[test]
    fn more_secret_names_and_shapes_are_recognised() {
        for key in [
            "SSH_KEY",
            "ENCRYPTION_KEY",
            "NOTION_KEY",
            "SERVICE_KEY",
            "GITHUB_PAT",
            "DB_PWD",
            "sshKey",
        ] {
            let entry = json!({"command":"srv","env":{key: "abcDEF123xyz"}});
            assert!(has_literal_secret(&entry), "{key} was not flagged");
        }
        let stripe = format!("sk{}_{}_{}", "", "test", "A1B2C3D4E5F6G7H8I9");
        assert!(has_token_shape(&stripe));
        assert!(has_literal_secret(
            &json!({"command":"srv","args":["--flag", stripe]})
        ));
        // `Bearer <literal>` is a credential under any header name.
        assert!(has_literal_secret(
            &json!({"url":"https://h/mcp","headers":{"X-Custom":"Bearer abc123def"}})
        ));
        assert!(!has_literal_secret(
            &json!({"url":"https://h/mcp","headers":{"X-Custom":"Bearer ${TOKEN}"}})
        ));
        assert!(has_literal_secret(
            &json!({"command":"mysql","args":["-h","db","-p","hunter2x"]})
        ));
        assert!(!has_literal_secret(
            &json!({"command":"npx","args":["-p","typescript","tsc"]})
        ));
        assert!(!has_literal_secret(
            &json!({"command":"srv","args":["-p","8080"]})
        ));
    }

    #[test]
    fn settings_that_merely_mention_auth_or_tokens_are_not_secrets() {
        for (key, value) in [
            ("MAX_TOKENS", "4096"),
            ("GIT_AUTHOR_NAME", "Ada Lovelace"),
            ("GIT_AUTHOR_EMAIL", "ada@example.test"),
            ("AUTH_PORT", "8080"),
            ("AUTH_MODE", "oauth"),
            ("AUTH_HOST", "localhost"),
            ("TOKEN_TYPE", "bearer"),
            ("SECRET_NAME", "prod-db"),
            ("COOKIE_DOMAIN", "example.test"),
            ("TOKEN_TTL", "3600"),
            ("API_KEY", "CHANGE_ME"),
            ("API_KEY", "REPLACE_ME"),
            ("PASSWORD", "1234"),
        ] {
            let entry = json!({"command":"srv","env":{key: value}});
            assert!(!has_literal_secret(&entry), "{key}={value} was flagged");
        }
        for args in [
            json!(["--max-tokens", "4096"]),
            json!(["--tokenizer", "cl100k"]),
            json!(["--auth-type", "oauth"]),
            json!(["--auth-port=8080"]),
        ] {
            assert!(
                !has_literal_secret(&json!({"command":"srv","args":args})),
                "{args}"
            );
        }
    }
}
