//! Syntax highlighting as semantic token classes, not colours.
//!
//! syntect parses with the Sublime Text grammars that two-face bundles
//! (syntect's defaults plus TOML, TypeScript, Dockerfile and others), using
//! the pure-Rust `fancy-regex` engine. Scopes are mapped to the small,
//! stable [`TokenClass`] set; each surface picks its own colours for them.

use super::{MAX_HIGHLIGHT_BYTES, TokenClass};
use std::collections::HashMap;
use std::ops::Range;
use std::sync::OnceLock;
use syntect::parsing::{ParseState, Scope, ScopeStack, SyntaxReference, SyntaxSet};

/// Files with a line longer than this are shown without highlighting:
/// minified code makes the grammars slow and the colours useless.
const MAX_HIGHLIGHT_LINE: usize = 16 * 1024;

fn syntaxes() -> &'static SyntaxSet {
    static SET: OnceLock<SyntaxSet> = OnceLock::new();
    SET.get_or_init(two_face::syntax::extra_newlines)
}

/// The grammar for a file: by extension, then by whole file name
/// (`Dockerfile`, `Makefile`), then by first line (`#!/usr/bin/env python3`).
pub(super) fn language_for(file_name: &str, first_line: &str) -> Option<&'static SyntaxReference> {
    let set = syntaxes();
    let extension = file_name
        .rsplit_once('.')
        .map(|(_, extension)| extension)
        .filter(|extension| !extension.is_empty());
    extension
        .and_then(|extension| {
            set.find_syntax_by_extension(extension)
                .or_else(|| set.find_syntax_by_extension(&extension.to_ascii_lowercase()))
        })
        .or_else(|| set.find_syntax_by_extension(file_name))
        .or_else(|| set.find_syntax_by_first_line(first_line))
        .filter(|syntax| syntax.name != "Plain Text")
}

/// The grammar's display name, such as `Python` or `TOML`.
pub(super) fn language_name(file_name: &str, first_line: &str) -> Option<String> {
    language_for(file_name, first_line).map(|syntax| syntax.name.clone())
}

/// Token ranges (absolute byte offsets into `text`) with their class.
/// Ranges without a class are left out. `None` when the grammar fails or a
/// line is too long to highlight usefully; the caller shows plain text.
pub(super) fn highlight(text: &str, file_name: &str) -> Option<Vec<(Range<usize>, TokenClass)>> {
    let first_line = text.lines().next().unwrap_or_default();
    highlight_with(text, language_for(file_name, first_line)?)
}

/// Highlight with a grammar chosen by name, such as `YAML` or `Markdown`.
pub(super) fn highlight_as(text: &str, name: &str) -> Option<Vec<(Range<usize>, TokenClass)>> {
    highlight_with(text, syntaxes().find_syntax_by_name(name)?)
}

fn highlight_with(text: &str, syntax: &SyntaxReference) -> Option<Vec<(Range<usize>, TokenClass)>> {
    if text.split('\n').any(|line| line.len() > MAX_HIGHLIGHT_LINE) {
        return None;
    }
    let set = syntaxes();
    let mut state = ParseState::new(syntax);
    let mut stack = ScopeStack::new();
    let mut classes = Classifier::default();
    let mut tokens: Vec<(Range<usize>, TokenClass)> = Vec::new();
    let mut push = |range: Range<usize>, class: Option<TokenClass>| {
        let Some(class) = class else { return };
        if range.is_empty() {
            return;
        }
        match tokens.last_mut() {
            Some((last, last_class)) if *last_class == class && last.end == range.start => {
                last.end = range.end;
            }
            _ => tokens.push((range, class)),
        }
    };
    let mut offset = 0;
    for line in text.split_inclusive('\n') {
        // The grammars cost about 6 ms per KB: past the budget, the rest of
        // the file stays plain so a reader opens in well under a second.
        if offset >= MAX_HIGHLIGHT_BYTES {
            break;
        }
        let ops = state.parse_line(line, set).ok()?;
        let mut position = 0;
        for (index, op) in ops {
            let index = index.min(line.len());
            if index > position {
                push(
                    offset + position..offset + index,
                    classes.classify(stack.as_slice()),
                );
                position = index;
            }
            stack.apply(&op).ok()?;
        }
        if position < line.len() {
            // The newline itself carries no class.
            let end = line.trim_end_matches(['\n', '\r']).len().max(position);
            push(
                offset + position..offset + end,
                classes.classify(stack.as_slice()),
            );
        }
        offset += line.len();
    }
    Some(tokens)
}

/// What one scope means on its own.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Atom {
    /// Wins over any scope inside it: a quote inside a string is the string.
    Outer(TokenClass),
    /// The innermost of these wins: `**` inside bold is punctuation.
    Inner(TokenClass),
    None,
}

#[derive(Default)]
struct Classifier {
    cache: HashMap<Scope, Atom>,
}

/// Outer classes in priority order: a string inside a mapping key is a key.
const OUTER_ORDER: [TokenClass; 5] = [
    TokenClass::Comment,
    TokenClass::Key,
    TokenClass::Heading,
    TokenClass::Link,
    TokenClass::String,
];

impl Classifier {
    fn atom(&mut self, scope: Scope) -> Atom {
        *self
            .cache
            .entry(scope)
            .or_insert_with(|| atom_for(&scope.build_string()))
    }

    fn classify(&mut self, stack: &[Scope]) -> Option<TokenClass> {
        let mut outer: Option<(usize, TokenClass)> = None;
        let mut inner = None;
        for scope in stack {
            match self.atom(*scope) {
                Atom::Outer(class) => {
                    let rank = OUTER_ORDER
                        .iter()
                        .position(|c| *c == class)
                        .unwrap_or(usize::MAX);
                    if outer.is_none_or(|(best, _)| rank < best) {
                        outer = Some((rank, class));
                    }
                }
                Atom::Inner(class) => inner = Some(class),
                Atom::None => {}
            }
        }
        outer.map(|(_, class)| class).or(inner)
    }
}

fn atom_for(scope: &str) -> Atom {
    let is = |prefix: &str| {
        scope == prefix
            || scope
                .strip_prefix(prefix)
                .is_some_and(|rest| rest.starts_with('.'))
    };
    use Atom::{Inner, Outer};
    use TokenClass as T;
    if is("comment") {
        Outer(T::Comment)
    } else if is("meta.mapping.key")
        || is("support.type.property-name")
        || is("entity.name.tag.yaml")
        || is("entity.other.attribute-name")
        || is("variable.other.key")
        || is("meta.tag.key")
        || is("keyword.other.definition.ini")
    {
        Outer(T::Key)
    } else if is("markup.heading") || is("entity.name.section") {
        Outer(T::Heading)
    } else if is("markup.underline.link") || is("meta.link") || is("string.other.link") {
        Outer(T::Link)
    } else if is("string") {
        Outer(T::String)
    } else if is("markup.raw") {
        Inner(T::Code)
    } else if is("markup.bold") {
        Inner(T::Strong)
    } else if is("markup.italic") {
        Inner(T::Emphasis)
    } else if is("constant.numeric") {
        Inner(T::Number)
    } else if is("constant") || is("variable.language") {
        Inner(T::Constant)
    } else if is("keyword.operator") {
        Inner(T::Operator)
    } else if is("keyword") || is("storage") || is("entity.name.tag") {
        Inner(T::Keyword)
    } else if is("entity.name.function")
        || is("support.function")
        || is("variable.function")
        || is("meta.function-call.identifier")
    {
        Inner(T::Function)
    } else if is("entity.name")
        || is("support.type")
        || is("support.class")
        || is("entity.other.inherited-class")
    {
        // `entity.name.type`, `.class`, `.struct`, `.enum`, `.interface`.
        Inner(T::Type)
    } else if is("punctuation") {
        Inner(T::Punctuation)
    } else {
        Atom::None
    }
}
