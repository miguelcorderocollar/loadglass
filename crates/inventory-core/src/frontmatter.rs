//! `SKILL.md` frontmatter: the small YAML subset skills actually use.
//!
//! Only the top-level `name`, `description`, and `version` keys matter. They
//! may be plain, single- or double-quoted, folded or literal block scalars,
//! and may continue on indented lines. Anything the parser cannot read is
//! reported as a `problem` instead of leaking half-parsed text into the
//! listing: the caller keeps the skill and falls back to its folder name.

use std::collections::BTreeMap;

/// What was read from the top of a `SKILL.md`.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Frontmatter {
    /// `name`, `description`, and `version` values that parsed cleanly.
    pub values: BTreeMap<String, String>,
    /// First problems found, joined with `; `. `None` when the frontmatter is
    /// well-formed or absent.
    pub problem: Option<String>,
    /// Byte offset where the body starts (after the closing `---`), or 0 when
    /// there is no complete frontmatter block.
    pub body_start: usize,
}

impl Frontmatter {
    /// The text after the frontmatter block (the whole text when there is
    /// none), without a leading byte order mark.
    pub(crate) fn body<'a>(&self, text: &'a str) -> &'a str {
        let text = text.strip_prefix('\u{feff}').unwrap_or(text);
        text.get(self.body_start..).unwrap_or(text)
    }
}

const WANTED: [&str; 3] = ["name", "description", "version"];

pub(crate) fn parse_frontmatter(text: &str) -> Frontmatter {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut result = Frontmatter::default();
    let mut offset = 0;
    let mut lines = text.split_inclusive('\n');
    match lines.next() {
        Some(first) if first.trim() == "---" => offset += first.len(),
        _ => return result,
    }
    let mut body = Vec::new();
    let mut closed = false;
    for raw in lines {
        offset += raw.len();
        let line = raw.trim_end_matches(['\n', '\r']);
        if line.trim_end() == "---" || line.trim_end() == "..." {
            closed = true;
            break;
        }
        body.push(line);
    }
    if !closed {
        // Without a closing line a harness reads no frontmatter at all, so
        // body text such as `name: x` must not be mistaken for fields.
        result.problem =
            Some("the frontmatter has no closing `---` line, so no fields were read".into());
        return result;
    }
    result.body_start = offset;
    let mut problems: Vec<String> = Vec::new();
    let mut index = 0;
    while index < body.len() {
        let line_number = index + 2;
        let line = body[index];
        index += 1;
        let trimmed = line.trim();
        // Nested maps (`metadata:`), list items, comments, and continuation
        // lines of keys we do not read never describe the skill.
        if trimmed.is_empty()
            || trimmed.starts_with('#')
            || line.starts_with([' ', '\t'])
            || line.starts_with("- ")
            || line == "-"
        {
            continue;
        }
        let Some((key, rest)) = split_key(line) else {
            problems.push(format!("line {line_number} is not a `key: value` pair"));
            continue;
        };
        let key = key.trim().to_ascii_lowercase();
        if !WANTED.contains(&key.as_str()) {
            continue;
        }
        match parse_value(rest, &body, &mut index) {
            Ok(value) => {
                result.values.insert(key, value);
            }
            Err(message) => problems.push(format!("`{key}`: {message}")),
        }
    }
    if !problems.is_empty() {
        problems.truncate(3);
        result.problem = Some(problems.join("; "));
    }
    result
}

/// Split `key: rest` at the first `:` that ends the key (followed by a space,
/// tab, or end of line), as YAML does.
fn split_key(line: &str) -> Option<(&str, &str)> {
    let mut chars = line.char_indices().peekable();
    while let Some((at, c)) = chars.next() {
        if c == ':'
            && chars
                .peek()
                .is_none_or(|(_, next)| matches!(next, ' ' | '\t'))
        {
            return Some((&line[..at], &line[at + 1..]));
        }
    }
    None
}

fn is_continuation(line: &str) -> bool {
    line.starts_with([' ', '\t'])
}

/// Everything before an unquoted ` #` comment.
fn strip_comment(value: &str) -> &str {
    let bytes = value.as_bytes();
    for (at, byte) in bytes.iter().enumerate() {
        if *byte == b'#' && (at == 0 || matches!(bytes[at - 1], b' ' | b'\t')) {
            return value[..at].trim_end();
        }
    }
    value.trim_end()
}

fn is_block_header(head: &str) -> bool {
    let mut chars = head.chars();
    if !matches!(chars.next(), Some('>' | '|')) {
        return false;
    }
    let rest: Vec<char> = chars.collect();
    rest.len() <= 2 && rest.iter().all(|c| matches!(c, '+' | '-' | '0'..='9'))
}

fn parse_value(rest: &str, body: &[&str], index: &mut usize) -> Result<String, String> {
    let rest = rest.trim();
    let head = strip_comment(rest);
    if head.is_empty() || is_block_header(head) {
        // A block scalar, or a plain value that starts on the next line.
        let folded = !head.starts_with('|');
        let mut parts = Vec::new();
        while *index < body.len()
            && (is_continuation(body[*index]) || body[*index].trim().is_empty())
        {
            parts.push(body[*index].trim());
            *index += 1;
        }
        return Ok(if folded {
            parts
                .iter()
                .filter(|part| !part.is_empty())
                .copied()
                .collect::<Vec<_>>()
                .join(" ")
        } else {
            parts.join("\n").trim().to_owned()
        });
    }
    match head.chars().next() {
        Some('"') => quoted(rest, '"', body, index),
        Some('\'') => quoted(rest, '\'', body, index),
        Some('[' | '{') => flow_collection(head, body, index),
        _ => {
            // Plain scalar, optionally continued on indented lines.
            let mut value = head.to_owned();
            while *index < body.len()
                && is_continuation(body[*index])
                && !body[*index].trim().is_empty()
                && !body[*index].trim_start().starts_with('#')
            {
                value.push(' ');
                value.push_str(strip_comment(body[*index].trim()));
                *index += 1;
            }
            Ok(value)
        }
    }
}

/// A quoted scalar, possibly folded across indented lines.
fn quoted(rest: &str, quote: char, body: &[&str], index: &mut usize) -> Result<String, String> {
    let mut text = rest[1..].to_owned();
    loop {
        match close_quote(&text, quote) {
            Some((value, tail)) => {
                let tail = tail.trim();
                if tail.is_empty() || tail.starts_with('#') {
                    return Ok(value);
                }
                return Err("unexpected text after the closing quote".into());
            }
            None => {
                if *index < body.len() && is_continuation(body[*index]) {
                    text.push(' ');
                    text.push_str(body[*index].trim());
                    *index += 1;
                } else {
                    return Err(format!("unterminated {quote}-quoted string"));
                }
            }
        }
    }
}

/// The decoded value and the text after the closing quote, if the quote
/// closes within `text` (which starts after the opening quote).
fn close_quote(text: &str, quote: char) -> Option<(String, &str)> {
    let mut value = String::new();
    let mut chars = text.char_indices();
    while let Some((at, c)) = chars.next() {
        if quote == '\'' {
            if c == '\'' {
                if text[at + 1..].starts_with('\'') {
                    value.push('\'');
                    chars.next();
                    continue;
                }
                return Some((value, &text[at + 1..]));
            }
            value.push(c);
        } else if c == '"' {
            return Some((value, &text[at + 1..]));
        } else if c == '\\' {
            let escaped = chars.next().map(|(_, escaped)| escaped)?;
            let digits = match escaped {
                'x' => 2,
                'u' => 4,
                'U' => 8,
                _ => 0,
            };
            if digits > 0 {
                // `\xNN`, `\uNNNN`, `\UNNNNNNNN`; a malformed code point
                // keeps its text instead of failing the whole value.
                let mut code = 0u32;
                let mut raw = String::new();
                for _ in 0..digits {
                    let (_, digit) = chars.next()?;
                    raw.push(digit);
                    code = code.wrapping_mul(16) + digit.to_digit(16).unwrap_or(0);
                }
                match char::from_u32(code) {
                    Some(decoded) if raw.chars().all(|d| d.is_ascii_hexdigit()) => {
                        value.push(decoded)
                    }
                    _ => {
                        value.push('\\');
                        value.push(escaped);
                        value.push_str(&raw);
                    }
                }
            } else {
                value.push(match escaped {
                    'n' => '\n',
                    't' => '\t',
                    'r' => '\r',
                    '0' => '\0',
                    'a' => '\u{7}',
                    'b' => '\u{8}',
                    'v' => '\u{b}',
                    'f' => '\u{c}',
                    'e' => '\u{1b}',
                    'N' => '\u{85}',
                    '_' => '\u{a0}',
                    'L' => '\u{2028}',
                    'P' => '\u{2029}',
                    // `\"`, `\/`, `\\`, `\ `, and anything unknown.
                    other => other,
                });
            }
        } else {
            value.push(c);
        }
    }
    None
}

/// An inline `[a, b]` or `{a: b}` collection. It is not a usable name or
/// description, but a balanced one is valid YAML, so it is kept verbatim.
fn flow_collection(head: &str, body: &[&str], index: &mut usize) -> Result<String, String> {
    let mut text = head.to_owned();
    loop {
        match flow_balance(&text) {
            Some(true) => return Ok(text),
            Some(false) => {}
            // Not valid flow YAML, but plain text that happens to start with
            // a bracket (`[WIP] fix ]`): keep it rather than lose the field.
            None => return Ok(text),
        }
        if *index < body.len() && is_continuation(body[*index]) {
            text.push(' ');
            text.push_str(strip_comment(body[*index].trim()));
            *index += 1;
        } else {
            let opener = head.chars().next().unwrap_or('[');
            return Err(format!("unclosed `{opener}`"));
        }
    }
}

/// `Some(true)` when every bracket opened is closed, `Some(false)` while
/// some are still open, `None` when a closer has no opener. A quote only
/// opens a quoted item at the start of an item (after `[`, `{`, `,` or `:`),
/// so the apostrophe in `[Internal] Don't use` is plain text.
fn flow_balance(text: &str) -> Option<bool> {
    let mut stack = Vec::new();
    let mut quote: Option<char> = None;
    let mut previous: Option<char> = None;
    let mut escaped = false;
    for c in text.chars() {
        if let Some(open) = quote {
            if escaped {
                escaped = false;
            } else if open == '"' && c == '\\' {
                escaped = true;
            } else if c == open {
                quote = None;
                previous = Some(c);
            }
            continue;
        }
        if c.is_whitespace() {
            continue;
        }
        match c {
            '"' | '\'' if matches!(previous, Some('[' | '{' | ',' | ':')) => quote = Some(c),
            '[' | '{' => stack.push(c),
            ']' | '}' => {
                let wanted = if c == ']' { '[' } else { '{' };
                let opened = stack.pop();
                if opened != Some(wanted) {
                    return None;
                }
            }
            _ => {}
        }
        if quote.is_none() {
            previous = Some(c);
        }
    }
    Some(stack.is_empty() && quote.is_none())
}

#[cfg(test)]
mod tests {
    use super::parse_frontmatter;

    #[test]
    fn reads_folded_literal_and_plain_values_but_not_nested_keys() {
        let parsed = parse_frontmatter(
            "---\nname: demo\ndescription: >\n  First line\n  second line.\nmetadata:\n  version: 9\nversion: \"1.2\"\n---\nbody\n",
        );
        assert_eq!(parsed.problem, None);
        assert_eq!(parsed.values["name"], "demo");
        assert_eq!(parsed.values["description"], "First line second line.");
        assert_eq!(parsed.values["version"], "1.2");
        let literal = parse_frontmatter("---\ndescription: |-\n  a\n  b\n---\n");
        assert_eq!(literal.values["description"], "a\nb");
    }

    #[test]
    fn trailing_comments_are_not_part_of_the_value() {
        let parsed = parse_frontmatter(
            "---\nname: pdf-tools # the folder\ndescription: \"Use for C# and F#\" # note\nversion: '1.0' #x\n---\n",
        );
        assert_eq!(parsed.problem, None);
        assert_eq!(parsed.values["name"], "pdf-tools");
        assert_eq!(parsed.values["description"], "Use for C# and F#");
        assert_eq!(parsed.values["version"], "1.0");
        // `#` inside a word is part of the value.
        let hash = parse_frontmatter("---\ndescription: C# helper, see issue#4\n---\n");
        assert_eq!(hash.values["description"], "C# helper, see issue#4");
    }

    #[test]
    fn malformed_values_are_reported_and_dropped() {
        let parsed = parse_frontmatter("---\nname: [unclosed\ndescription: \"oops\n---\nbody\n");
        assert!(!parsed.values.contains_key("name"));
        assert!(!parsed.values.contains_key("description"));
        let problem = parsed.problem.unwrap();
        assert!(problem.contains("`name`") && problem.contains("unclosed"));
        assert!(problem.contains("`description`") && problem.contains("unterminated"));
        let trailing = parse_frontmatter("---\nname: \"a\" b\n---\n");
        assert!(
            trailing
                .problem
                .unwrap()
                .contains("after the closing quote")
        );
        let stray = parse_frontmatter("---\nname: ok\njust some text\n---\n");
        assert_eq!(stray.values["name"], "ok");
        assert!(stray.problem.unwrap().contains("line 3"));
    }

    #[test]
    fn frontmatter_without_a_closing_line_reads_no_fields() {
        let parsed = parse_frontmatter("---\nname: demo\n\n# Body\nversion: 3\n");
        assert!(parsed.values.is_empty());
        assert!(parsed.problem.unwrap().contains("no closing"));
        assert_eq!(parsed.body_start, 0);
    }

    #[test]
    fn double_quoted_escapes_decode() {
        let parsed = parse_frontmatter(
            "---\nname: \"Caf\\u00e9 \\x41 \\U0001F600\"\ndescription: \"tab\\there \\\\ \\\" \\/ \\e\"\n---\n",
        );
        assert_eq!(parsed.problem, None);
        assert_eq!(parsed.values["name"], "Café A 😀");
        assert_eq!(parsed.values["description"], "tab\there \\ \" / \u{1b}");
        // A bad code point keeps its text instead of failing the field.
        let bad = parse_frontmatter("---\nname: \"x\\uZZZZy\"\n---\n");
        assert_eq!(bad.problem, None);
        assert_eq!(bad.values["name"], "x\\uZZZZy");
    }

    #[test]
    fn plain_text_starting_with_a_bracket_is_kept() {
        let parsed = parse_frontmatter(
            "---\ndescription: [Internal] Don't use this\nname: [WIP] fix ]\nversion: [a, 'b]', \"c\"]\n---\n",
        );
        assert_eq!(parsed.problem, None);
        assert_eq!(parsed.values["description"], "[Internal] Don't use this");
        assert_eq!(parsed.values["name"], "[WIP] fix ]");
        assert_eq!(parsed.values["version"], "[a, 'b]', \"c\"]");
        let open = parse_frontmatter("---\nname: [unclosed\n---\n");
        assert!(open.problem.unwrap().contains("unclosed"));
    }

    #[test]
    fn absent_frontmatter_is_not_a_problem() {
        let parsed = parse_frontmatter("# Heading\nname: not a field\n");
        assert!(parsed.values.is_empty());
        assert_eq!(parsed.problem, None);
    }

    #[test]
    fn multi_line_quoted_and_flow_values_parse() {
        let parsed = parse_frontmatter(
            "---\ndescription: \"first\n  second \\\"q\\\"\"\nname: 'it''s'\nversion: [1,\n  2]\n---\nbody",
        );
        assert_eq!(parsed.problem, None);
        assert_eq!(parsed.values["description"], "first second \"q\"");
        assert_eq!(parsed.values["name"], "it's");
        assert_eq!(parsed.values["version"], "[1, 2]");
    }

    #[test]
    fn crlf_and_bom_are_accepted_and_body_offset_points_past_the_block() {
        let text = "\u{feff}---\r\nname: win\r\n---\r\nBody line\r\n";
        let parsed = parse_frontmatter(text);
        assert_eq!(parsed.values["name"], "win");
        assert_eq!(parsed.problem, None);
        assert_eq!(
            &text.strip_prefix('\u{feff}').unwrap()[parsed.body_start..],
            "Body line\r\n"
        );
    }
}
