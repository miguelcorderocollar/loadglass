//! Minimal, format-preserving edits to JSON and JSONC files.
//!
//! The file is parsed into a light tree of byte spans; an edit splices only
//! the bytes it changes, so comments, key order, indentation, and every other
//! key stay exactly as written. Each edit is then checked: the edited text
//! must parse, and must equal the original value with that one change applied
//! (`serde_json` on the comment-stripped text). Anything else is refused.

use serde_json::Value;

/// One change at a key path (`["permissions", "deny"]`).
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum JsonEdit {
    /// Set `path` to `value`, creating missing parent objects.
    Set(Vec<String>, Value),
    /// Remove the member at `path`; nothing to do when it is absent.
    Remove(Vec<String>),
    /// Append `value` to the array at `path` unless it is already there,
    /// creating the array (and parents) when missing.
    Push(Vec<String>, Value),
    /// Remove every element equal to `value` from the array at `path`.
    Pull(Vec<String>, Value),
}

pub(crate) fn parse_value(text: &str) -> Result<Value, String> {
    if text.trim().is_empty() {
        return Ok(Value::Object(serde_json::Map::new()));
    }
    serde_json::from_str(&inventory_core::strip_jsonc(text)).map_err(|e| e.to_string())
}

/// Apply `edit` to `text` and verify the result. Returns the new text (equal
/// to `text` when nothing had to change).
pub(crate) fn apply(text: &str, edit: &JsonEdit) -> Result<String, String> {
    let before = parse_value(text)?;
    let mut expected = before.clone();
    apply_value(&mut expected, edit)?;
    if expected == before {
        return Ok(text.to_owned());
    }
    let source = if text.trim().is_empty() { "{}\n" } else { text };
    let mut edited = Editor::new(source)?.apply(edit)?;
    // A removal that empties its object or list removes that too, so
    // turning something back on leaves no `"skillOverrides": {}` behind.
    if let JsonEdit::Remove(path) | JsonEdit::Pull(path, _) = edit {
        let deepest = if matches!(edit, JsonEdit::Remove(_)) {
            path.len() - 1
        } else {
            path.len()
        };
        for depth in (1..=deepest).rev() {
            let prefix = &path[..depth];
            let pointer: String = prefix.iter().fold(String::new(), |mut out, k| {
                out.push('/');
                out.push_str(&k.replace('~', "~0").replace('/', "~1"));
                out
            });
            let empty = match expected.pointer(&pointer) {
                Some(Value::Object(map)) => map.is_empty(),
                Some(Value::Array(items)) => items.is_empty(),
                _ => false,
            };
            if !empty {
                break;
            }
            apply_value(&mut expected, &JsonEdit::Remove(prefix.to_vec()))?;
            edited = Editor::new(&edited)?.remove(prefix)?;
        }
    }
    let after = parse_value(&edited)
        .map_err(|e| format!("internal error: the edit did not produce valid JSON ({e})"))?;
    if after != expected {
        return Err("internal error: the edit changed more than the requested key".into());
    }
    Ok(edited)
}

/// The same edit on a parsed value: the reference the text edit must match.
pub(crate) fn apply_value(root: &mut Value, edit: &JsonEdit) -> Result<(), String> {
    let (path, leaf) = match edit {
        JsonEdit::Set(path, _)
        | JsonEdit::Remove(path)
        | JsonEdit::Push(path, _)
        | JsonEdit::Pull(path, _) => (path, path.last().ok_or("empty key path")?),
    };
    let create = matches!(edit, JsonEdit::Set(..) | JsonEdit::Push(..));
    let mut node = root;
    for (depth, key) in path[..path.len() - 1].iter().enumerate() {
        let object = node
            .as_object_mut()
            .ok_or_else(|| not_object(&path[..depth]))?;
        if !object.contains_key(key) {
            if !create {
                return Ok(());
            }
            object.insert(key.clone(), Value::Object(serde_json::Map::new()));
        }
        node = object.get_mut(key).expect("present");
    }
    let object = node
        .as_object_mut()
        .ok_or_else(|| not_object(&path[..path.len() - 1]))?;
    match edit {
        JsonEdit::Set(_, value) => {
            object.insert(leaf.clone(), value.clone());
        }
        JsonEdit::Remove(_) => {
            object.remove(leaf);
        }
        JsonEdit::Push(_, value) => {
            let array = object
                .entry(leaf.clone())
                .or_insert_with(|| Value::Array(Vec::new()))
                .as_array_mut()
                .ok_or_else(|| format!("`{}` is not a list", path.join(".")))?;
            if !array.contains(value) {
                array.push(value.clone());
            }
        }
        JsonEdit::Pull(_, value) => {
            if let Some(found) = object.get_mut(leaf) {
                let array = found
                    .as_array_mut()
                    .ok_or_else(|| format!("`{}` is not a list", path.join(".")))?;
                array.retain(|item| item != value);
            }
        }
    }
    Ok(())
}

fn not_object(path: &[String]) -> String {
    if path.is_empty() {
        "the file is not a JSON object".into()
    } else {
        format!("`{}` is not an object", path.join("."))
    }
}

// ------------------------------------------------------------------ tree

#[derive(Debug)]
struct Node {
    start: usize,
    end: usize,
    kind: Kind,
}

#[derive(Debug)]
enum Kind {
    Object(Vec<Member>),
    Array(Vec<Node>),
    Scalar,
}

#[derive(Debug)]
struct Member {
    key: String,
    key_start: usize,
    value: Node,
}

struct Parser<'a> {
    s: &'a [u8],
    i: usize,
}

impl Parser<'_> {
    fn error(&self, what: &str) -> String {
        let line = self.s[..self.i.min(self.s.len())]
            .iter()
            .filter(|b| **b == b'\n')
            .count()
            + 1;
        format!("{what} on line {line}")
    }

    fn trivia(&mut self) -> Result<(), String> {
        loop {
            while self.i < self.s.len() && self.s[self.i].is_ascii_whitespace() {
                self.i += 1;
            }
            if self.s[self.i..].starts_with(b"//") {
                while self.i < self.s.len() && self.s[self.i] != b'\n' {
                    self.i += 1;
                }
            } else if self.s[self.i..].starts_with(b"/*") {
                let rest = &self.s[self.i + 2..];
                let close = rest
                    .windows(2)
                    .position(|w| w == b"*/")
                    .ok_or_else(|| self.error("unclosed comment"))?;
                self.i += close + 4;
            } else {
                return Ok(());
            }
        }
    }

    fn peek(&self) -> Option<u8> {
        self.s.get(self.i).copied()
    }

    fn string(&mut self) -> Result<String, String> {
        let start = self.i;
        self.i += 1;
        let mut escape = false;
        while self.i < self.s.len() {
            let b = self.s[self.i];
            self.i += 1;
            if escape {
                escape = false;
            } else if b == b'\\' {
                escape = true;
            } else if b == b'"' {
                let raw = std::str::from_utf8(&self.s[start..self.i])
                    .map_err(|_| self.error("invalid UTF-8"))?;
                return serde_json::from_str(raw).map_err(|_| self.error("invalid string"));
            }
        }
        Err(self.error("unclosed string"))
    }

    fn value(&mut self) -> Result<Node, String> {
        self.trivia()?;
        let start = self.i;
        match self.peek() {
            Some(b'{') => {
                self.i += 1;
                let mut members = Vec::new();
                loop {
                    self.trivia()?;
                    match self.peek() {
                        Some(b'}') => break,
                        Some(b'"') => {}
                        _ => return Err(self.error("expected a key or `}`")),
                    }
                    let key_start = self.i;
                    let key = self.string()?;
                    self.trivia()?;
                    if self.peek() != Some(b':') {
                        return Err(self.error("expected `:`"));
                    }
                    self.i += 1;
                    let value = self.value()?;
                    members.push(Member {
                        key,
                        key_start,
                        value,
                    });
                    self.trivia()?;
                    match self.peek() {
                        Some(b',') => self.i += 1,
                        Some(b'}') => break,
                        _ => return Err(self.error("expected `,` or `}`")),
                    }
                }
                self.i += 1;
                Ok(Node {
                    start,
                    end: self.i,
                    kind: Kind::Object(members),
                })
            }
            Some(b'[') => {
                self.i += 1;
                let mut items = Vec::new();
                loop {
                    self.trivia()?;
                    if self.peek() == Some(b']') {
                        break;
                    }
                    items.push(self.value()?);
                    self.trivia()?;
                    match self.peek() {
                        Some(b',') => self.i += 1,
                        Some(b']') => break,
                        _ => return Err(self.error("expected `,` or `]`")),
                    }
                }
                self.i += 1;
                Ok(Node {
                    start,
                    end: self.i,
                    kind: Kind::Array(items),
                })
            }
            Some(b'"') => {
                self.string()?;
                Ok(Node {
                    start,
                    end: self.i,
                    kind: Kind::Scalar,
                })
            }
            Some(_) => {
                while self.i < self.s.len()
                    && !matches!(self.s[self.i], b',' | b'}' | b']' | b'/')
                    && !self.s[self.i].is_ascii_whitespace()
                {
                    self.i += 1;
                }
                if self.i == start {
                    return Err(self.error("expected a value"));
                }
                Ok(Node {
                    start,
                    end: self.i,
                    kind: Kind::Scalar,
                })
            }
            None => Err(self.error("unexpected end of file")),
        }
    }
}

// ------------------------------------------------------------------ editing

struct Editor<'a> {
    text: &'a str,
    root: Node,
    unit: String,
    newline: &'static str,
}

/// An object member or array item: where its entry starts (the key, or the
/// value) and where its value ends.
#[derive(Clone, Copy)]
struct Entry {
    start: usize,
    end: usize,
}

impl<'a> Editor<'a> {
    fn new(text: &'a str) -> Result<Self, String> {
        let bom = if text.starts_with('\u{feff}') { 3 } else { 0 };
        let mut parser = Parser {
            s: text.as_bytes(),
            i: bom,
        };
        let root = parser.value()?;
        parser.trivia()?;
        if parser.i != text.len() {
            return Err(parser.error("unexpected text after the JSON value"));
        }
        if !matches!(root.kind, Kind::Object(_)) {
            return Err("the file is not a JSON object".into());
        }
        let unit = text
            .lines()
            .map(|line| {
                let trimmed = line.trim_start_matches([' ', '\t']);
                &line[..line.len() - trimmed.len()]
            })
            .find(|indent| !indent.is_empty())
            .unwrap_or("  ")
            .to_owned();
        let newline = if text.contains("\r\n") { "\r\n" } else { "\n" };
        Ok(Self {
            text,
            root,
            unit,
            newline,
        })
    }

    fn apply(&self, edit: &JsonEdit) -> Result<String, String> {
        match edit {
            JsonEdit::Set(path, value) => self.set(path, value),
            JsonEdit::Remove(path) => self.remove(path),
            JsonEdit::Push(path, value) => self.push(path, value),
            JsonEdit::Pull(path, value) => self.pull(path, value),
        }
    }

    /// The deepest existing object along `path[..len-1]`, and how many keys
    /// of the path it consumed.
    fn walk(&self, path: &[String]) -> Result<(&Node, usize), String> {
        let mut node = &self.root;
        for (depth, key) in path[..path.len() - 1].iter().enumerate() {
            let Kind::Object(members) = &node.kind else {
                return Err(not_object(&path[..depth]));
            };
            match members.iter().rev().find(|m| &m.key == key) {
                Some(member) => node = &member.value,
                None => return Ok((node, depth)),
            }
        }
        if !matches!(node.kind, Kind::Object(_)) {
            return Err(not_object(&path[..path.len() - 1]));
        }
        Ok((node, path.len() - 1))
    }

    fn set(&self, path: &[String], value: &Value) -> Result<String, String> {
        let (object, depth) = self.walk(path)?;
        let Kind::Object(members) = &object.kind else {
            unreachable!("walk returns objects")
        };
        if depth == path.len() - 1 {
            if let Some(member) = members.iter().rev().find(|m| m.key == path[depth]) {
                let indent = self.indent_at(member.key_start);
                return Ok(self.splice(
                    member.value.start,
                    member.value.end,
                    &self.render(value, &indent),
                ));
            }
        }
        // Build the missing parents around the value.
        let mut nested = value.clone();
        for key in path[depth + 1..].iter().rev() {
            let mut map = serde_json::Map::new();
            map.insert(key.clone(), nested);
            nested = Value::Object(map);
        }
        let key = &path[depth];
        Ok(self.insert(object, &|indent| {
            format!(
                "{}: {}",
                Value::String(key.clone()),
                self.render_at(&nested, indent)
            )
        }))
    }

    fn remove(&self, path: &[String]) -> Result<String, String> {
        let (object, depth) = self.walk(path)?;
        if depth != path.len() - 1 {
            return Ok(self.text.to_owned());
        }
        let Kind::Object(members) = &object.kind else {
            unreachable!("walk returns objects")
        };
        match members.iter().rposition(|m| m.key == path[depth]) {
            Some(index) => Ok(self.delete(object, &entries_of(object), index)),
            None => Ok(self.text.to_owned()),
        }
    }

    fn array_at<'n>(&self, object: &'n Node, key: &str) -> Option<&'n Node> {
        let Kind::Object(members) = &object.kind else {
            return None;
        };
        members
            .iter()
            .rev()
            .find(|m| m.key == key)
            .map(|m| &m.value)
    }

    fn push(&self, path: &[String], value: &Value) -> Result<String, String> {
        let (object, depth) = self.walk(path)?;
        if depth != path.len() - 1 {
            return self.set(path, &Value::Array(vec![value.clone()]));
        }
        let Some(array) = self.array_at(object, &path[depth]) else {
            return self.set(path, &Value::Array(vec![value.clone()]));
        };
        if !matches!(array.kind, Kind::Array(_)) {
            return Err(format!("`{}` is not a list", path.join(".")));
        }
        Ok(self.insert(array, &|indent| self.render_at(value, indent)))
    }

    fn pull(&self, path: &[String], value: &Value) -> Result<String, String> {
        let (object, depth) = self.walk(path)?;
        if depth != path.len() - 1 {
            return Ok(self.text.to_owned());
        }
        let Some(array) = self.array_at(object, &path[depth]) else {
            return Ok(self.text.to_owned());
        };
        let Kind::Array(items) = &array.kind else {
            return Err(format!("`{}` is not a list", path.join(".")));
        };
        // Remove one match per pass; `apply` re-runs until none remain.
        let index = items.iter().position(|item| {
            serde_json::from_str::<Value>(&inventory_core::strip_jsonc(
                &self.text[item.start..item.end],
            ))
            .is_ok_and(|parsed| &parsed == value)
        });
        let Some(index) = index else {
            return Ok(self.text.to_owned());
        };
        let removed = self.delete(array, &entries_of(array), index);
        // Further duplicates are removed by parsing the result again.
        let again = Editor::new(&removed)?;
        let rest = again.pull(path, value)?;
        Ok(rest)
    }

    // -------------------------------------------------------------- splicing

    fn splice(&self, start: usize, end: usize, with: &str) -> String {
        let mut out = String::with_capacity(self.text.len() + with.len());
        out.push_str(&self.text[..start]);
        out.push_str(with);
        out.push_str(&self.text[end..]);
        out
    }

    fn line_start(&self, pos: usize) -> usize {
        self.text[..pos].rfind('\n').map_or(0, |i| i + 1)
    }

    /// The whitespace before the first character on `pos`'s line.
    fn indent_at(&self, pos: usize) -> String {
        let line = &self.text[self.line_start(pos)..];
        let trimmed = line.trim_start_matches([' ', '\t']);
        line[..line.len() - trimmed.len()].to_owned()
    }

    fn only_whitespace_before(&self, pos: usize) -> bool {
        self.text[self.line_start(pos)..pos]
            .chars()
            .all(|c| c == ' ' || c == '\t')
    }

    /// The next significant byte at or after `pos` (skipping whitespace and comments).
    fn next_significant(&self, pos: usize) -> usize {
        let mut parser = Parser {
            s: self.text.as_bytes(),
            i: pos,
        };
        let _ = parser.trivia();
        parser.i
    }

    /// When only spaces and comments follow `pos` on its line, the position
    /// of that line's end (before `\r\n`/`\n`).
    fn trivia_to_line_end(&self, pos: usize) -> Option<usize> {
        let bytes = self.text.as_bytes();
        let mut i = pos;
        loop {
            while i < bytes.len() && (bytes[i] == b' ' || bytes[i] == b'\t') {
                i += 1;
            }
            if bytes[i..].starts_with(b"//") {
                while i < bytes.len() && bytes[i] != b'\n' {
                    i += 1;
                }
            } else if bytes[i..].starts_with(b"/*") {
                let close = bytes[i + 2..].windows(2).position(|w| w == b"*/")?;
                let comment = &bytes[i..i + close + 4];
                if comment.contains(&b'\n') {
                    return None;
                }
                i += close + 4;
                continue;
            }
            if i >= bytes.len() {
                return Some(i);
            }
            if bytes[i] == b'\n' {
                return Some(if i > 0 && bytes[i - 1] == b'\r' {
                    i - 1
                } else {
                    i
                });
            }
            if bytes[i] == b'\r' {
                return Some(i);
            }
            return None;
        }
    }

    /// Pretty at an indentation, or compact inside a one-line container.
    fn render_at(&self, value: &Value, indent: Option<&str>) -> String {
        match indent {
            Some(indent) => self.render(value, indent),
            None => value.to_string(),
        }
    }

    fn render(&self, value: &Value, indent: &str) -> String {
        if !value.is_object() && !value.is_array() {
            return value.to_string();
        }
        if value.as_object().is_some_and(|m| m.is_empty())
            || value.as_array().is_some_and(|a| a.is_empty())
        {
            return value.to_string();
        }
        let mut out = Vec::new();
        let formatter = serde_json::ser::PrettyFormatter::with_indent(self.unit.as_bytes());
        let mut serializer = serde_json::Serializer::with_formatter(&mut out, formatter);
        serde::Serialize::serialize(value, &mut serializer).expect("serializing a JSON value");
        let pretty = String::from_utf8(out).expect("serde_json writes UTF-8");
        pretty
            .lines()
            .enumerate()
            .map(|(i, line)| {
                if i == 0 {
                    line.to_owned()
                } else {
                    format!("{indent}{line}")
                }
            })
            .collect::<Vec<_>>()
            .join(self.newline)
    }

    /// Insert a new last entry into an object or array. `entry` renders the
    /// entry text for a given indentation.
    fn insert(&self, container: &Node, entry: &dyn Fn(Option<&str>) -> String) -> String {
        let entries = entries_of(container);
        let open = container.start;
        let close = container.end - 1;
        // A new or empty file is laid out over several lines.
        let multiline = self.text[open..container.end].contains('\n')
            || (entries.is_empty() && std::ptr::eq(container, &self.root));
        let nl = self.newline;
        let Some(last) = entries.last().copied() else {
            if !multiline {
                return self.splice(open + 1, close, &entry(None));
            }
            let outer = self.indent_at(open);
            let inner = format!("{outer}{}", self.unit);
            let interior = &self.text[open + 1..close];
            if interior.trim().is_empty() {
                return self.splice(
                    open + 1,
                    close,
                    &format!("{nl}{inner}{}{nl}{outer}", entry(Some(&inner))),
                );
            }
            // Keep comments that sit inside the empty container.
            let keep = interior.trim_end_matches([' ', '\t', '\r', '\n']);
            return self.splice(
                open + 1,
                close,
                &format!("{keep}{nl}{inner}{}{nl}{outer}", entry(Some(&inner))),
            );
        };
        let after = self.next_significant(last.end);
        let trailing_comma = self.text.as_bytes().get(after) == Some(&b',');
        if !multiline {
            return if trailing_comma {
                self.splice(after + 1, after + 1, &format!(" {},", entry(None)))
            } else {
                self.splice(last.end, last.end, &format!(", {}", entry(None)))
            };
        }
        let indent = if self.only_whitespace_before(last.start) {
            self.indent_at(last.start)
        } else {
            format!("{}{}", self.indent_at(open), self.unit)
        };
        let text = entry(Some(&indent));
        if trailing_comma {
            let at = self.trivia_to_line_end(after + 1).unwrap_or(after + 1);
            return self.splice(at, at, &format!("{nl}{indent}{text},"));
        }
        match self.trivia_to_line_end(last.end) {
            Some(line_end) => {
                let mut out = String::with_capacity(self.text.len() + text.len() + 8);
                out.push_str(&self.text[..last.end]);
                out.push(',');
                out.push_str(&self.text[last.end..line_end]);
                out.push_str(&format!("{nl}{indent}{text}"));
                out.push_str(&self.text[line_end..]);
                out
            }
            None => self.splice(last.end, last.end, &format!(",{nl}{indent}{text}")),
        }
    }

    /// Delete entry `index` of a container, keeping commas valid.
    fn delete(&self, container: &Node, entries: &[Entry], index: usize) -> String {
        let entry = entries[index];
        let after = self.next_significant(entry.end);
        let has_comma = self.text.as_bytes().get(after) == Some(&b',');
        let is_last = index + 1 == entries.len();
        let on_own_line = self.only_whitespace_before(entry.start);
        let comma_end = if has_comma { after + 1 } else { entry.end };
        let line_end = self.trivia_to_line_end(comma_end);

        // A `let` chain would need Rust 1.88; the workspace supports 1.85.
        if let Some(line_end) = line_end.filter(|_| on_own_line) {
            // Remove whole lines, from the entry's line start through its line end.
            let start = self.line_start(entry.start);
            let end = if self.text[line_end..].starts_with("\r\n") {
                line_end + 2
            } else if self.text[line_end..].starts_with('\n') {
                line_end + 1
            } else {
                line_end
            };
            let mut out = self.splice(start, end, "");
            if is_last && !has_comma && index > 0 {
                // The previous entry's comma would now trail; drop it.
                let previous = entries[index - 1];
                let comma = self.next_significant(previous.end);
                if self.text.as_bytes().get(comma) == Some(&b',') && comma < start {
                    out.replace_range(comma..comma + 1, "");
                }
            }
            if entries.len() == 1 {
                // Collapse a now-empty container to `{}` / `[]` when nothing
                // but whitespace is left inside it.
                let shift = end - start;
                let open = container.start;
                let close = container.end - 1 - shift;
                if out[open + 1..close].trim().is_empty() {
                    out.replace_range(open + 1..close, "");
                }
            }
            return out;
        }
        if !is_last {
            let next = entries[index + 1];
            return self.splice(entry.start, next.start, "");
        }
        if index > 0 {
            let previous = entries[index - 1];
            return self.splice(previous.end, entry.end, "");
        }
        self.splice(container.start + 1, container.end - 1, "")
    }
}

fn entries_of(container: &Node) -> Vec<Entry> {
    match &container.kind {
        Kind::Object(members) => members
            .iter()
            .map(|m| Entry {
                start: m.key_start,
                end: m.value.end,
            })
            .collect(),
        Kind::Array(items) => items
            .iter()
            .map(|n| Entry {
                start: n.start,
                end: n.end,
            })
            .collect(),
        Kind::Scalar => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn p(path: &[&str]) -> Vec<String> {
        path.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn appends_to_a_multiline_array_with_its_indentation() {
        let text = "{\n  // keep me\n  \"permissions\": {\n    \"deny\": [\n      \"Bash(rm:*)\"\n    ]\n  },\n  \"model\": \"x\"\n}\n";
        let out = apply(
            text,
            &JsonEdit::Push(p(&["permissions", "deny"]), json!("Skill(pdf)")),
        )
        .unwrap();
        assert_eq!(
            out,
            "{\n  // keep me\n  \"permissions\": {\n    \"deny\": [\n      \"Bash(rm:*)\",\n      \"Skill(pdf)\"\n    ]\n  },\n  \"model\": \"x\"\n}\n"
        );
        let back = apply(
            &out,
            &JsonEdit::Pull(p(&["permissions", "deny"]), json!("Skill(pdf)")),
        )
        .unwrap();
        assert_eq!(back, text);
    }

    #[test]
    fn creates_missing_parents_in_the_file_style() {
        let text = "{\n    \"model\": \"x\" // note\n}\n";
        let out = apply(
            text,
            &JsonEdit::Push(p(&["permissions", "deny"]), json!("Skill(pdf)")),
        )
        .unwrap();
        assert_eq!(
            out,
            "{\n    \"model\": \"x\", // note\n    \"permissions\": {\n        \"deny\": [\n            \"Skill(pdf)\"\n        ]\n    }\n}\n"
        );
    }

    #[test]
    fn removing_the_last_member_drops_the_dangling_comma() {
        let text = "{\n  \"a\": 1,\n  \"b\": {\n    \"x\": true,\n    \"enabled\": false\n  }\n}";
        let out = apply(text, &JsonEdit::Remove(p(&["b", "enabled"]))).unwrap();
        assert_eq!(out, "{\n  \"a\": 1,\n  \"b\": {\n    \"x\": true\n  }\n}");
        let again = apply(&out, &JsonEdit::Set(p(&["b", "enabled"]), json!(false))).unwrap();
        assert_eq!(again, text);
    }

    #[test]
    fn edits_inline_objects_and_empty_files() {
        let out = apply(
            r#"{"mcp":{"x":{"type":"local"}}}"#,
            &JsonEdit::Set(p(&["mcp", "x", "enabled"]), json!(false)),
        )
        .unwrap();
        assert_eq!(out, r#"{"mcp":{"x":{"type":"local", "enabled": false}}}"#);
        let empty = apply(
            "",
            &JsonEdit::Set(p(&["permission", "skill", "pdf"]), json!("deny")),
        )
        .unwrap();
        assert_eq!(
            empty,
            "{\n  \"permission\": {\n    \"skill\": {\n      \"pdf\": \"deny\"\n    }\n  }\n}\n"
        );
        let collapsed = apply(
            &empty,
            &JsonEdit::Remove(p(&["permission", "skill", "pdf"])),
        )
        .unwrap();
        // Emptied parents go too, back to an empty object.
        assert_eq!(collapsed, "{}\n");
    }

    #[test]
    fn keeps_trailing_commas_and_comments_in_jsonc() {
        let text =
            "{\n  \"mcp\": {\n    \"x\": {\n      \"command\": [\"a\"], // run\n    },\n  },\n}\n";
        let out = apply(
            text,
            &JsonEdit::Set(p(&["mcp", "x", "enabled"]), json!(false)),
        )
        .unwrap();
        assert_eq!(
            out,
            "{\n  \"mcp\": {\n    \"x\": {\n      \"command\": [\"a\"], // run\n      \"enabled\": false,\n    },\n  },\n}\n"
        );
    }

    #[test]
    fn refuses_broken_files_and_wrong_types() {
        assert!(apply("{\"a\": ", &JsonEdit::Remove(p(&["a"]))).is_err());
        assert!(
            apply(
                "{\"permissions\": []}",
                &JsonEdit::Push(p(&["permissions", "deny"]), json!("x"))
            )
            .is_err()
        );
        assert!(
            apply("{\"a\": 1}", &JsonEdit::Remove(p(&["missing", "x"]))).unwrap() == "{\"a\": 1}"
        );
    }

    #[test]
    fn one_line_files_stay_on_one_line() {
        let text = "{\"mcpServers\":{\"a\":{\"command\":\"a\"}}}\n";
        let out = apply(text, &JsonEdit::Push(p(&["mcp", "excluded"]), json!("a"))).unwrap();
        assert_eq!(
            out,
            "{\"mcpServers\":{\"a\":{\"command\":\"a\"}}, \"mcp\": {\"excluded\":[\"a\"]}}\n"
        );
        assert_eq!(
            apply(&out, &JsonEdit::Pull(p(&["mcp", "excluded"]), json!("a"))).unwrap(),
            text
        );
    }

    #[test]
    fn pull_removes_every_copy_and_crlf_is_kept() {
        let text = "{\r\n  \"d\": [\r\n    \"x\",\r\n    \"y\",\r\n    \"x\"\r\n  ]\r\n}\r\n";
        let out = apply(text, &JsonEdit::Pull(p(&["d"]), json!("x"))).unwrap();
        assert_eq!(out, "{\r\n  \"d\": [\r\n    \"y\"\r\n  ]\r\n}\r\n");
        let added = apply(&out, &JsonEdit::Push(p(&["d"]), json!("z"))).unwrap();
        assert_eq!(
            added,
            "{\r\n  \"d\": [\r\n    \"y\",\r\n    \"z\"\r\n  ]\r\n}\r\n"
        );
    }
}
