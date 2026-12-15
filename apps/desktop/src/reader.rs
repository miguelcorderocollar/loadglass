//! The skill reader's logic, without a window: which folder a skill record
//! opens, loading it through `inventory_core::reader` (always off the UI
//! thread, see `app/reader_pane.rs`), the Markdown model the pane draws,
//! where a link in a file goes, and moving between files.
//!
//! The core owns the security boundary (confinement, caps, secrets); this
//! module only shapes its answers for the desktop.

use crate::i18n::{t, tf};
use crate::model::Record;
use inventory_core::reader::{
    EntryKind, FileContent, FileTree, ReadOptions, ReaderError, SkillFile, SkillFolder, TextBody,
    TokenClass,
};
use pulldown_cmark::{CodeBlockKind, Event, HeadingLevel, Options, Parser, Tag, TagEnd};
use std::ops::Range;
use std::path::{Path, PathBuf};

/// How the reader reads: secrets come back in the clear so the pane can
/// mask them itself and show one when it is clicked.
pub const READ: ReadOptions = ReadOptions {
    reveal_secrets: true,
    highlight: true,
};

/// The folder a skill record opens: the installed folder (the parent of
/// the record's `SKILL.md`, never its link target), a real folder before a
/// link to one, then by path. The same rule as `loadglass read`.
pub fn skill_folder(rec: &Record) -> Option<PathBuf> {
    std::iter::once(rec.path.as_str())
        .chain(rec.locations.iter().map(|l| l.path.as_str()))
        .filter(|p| !p.is_empty())
        .filter_map(|p| Path::new(p).parent().map(Path::to_path_buf))
        .min_by_key(|folder| (folder.is_symlink(), folder.clone()))
}

/// A skill opened in the reader: its folder and file tree.
#[derive(Clone, Debug)]
pub struct Opened {
    pub folder: SkillFolder,
    pub tree: FileTree,
}

/// Opens the skill folder and lists it. Blocking: run off the UI thread.
pub fn open(folder: &Path, home: Option<&Path>) -> Result<Opened, ReaderError> {
    let folder = SkillFolder::open_with_home(folder, home)?;
    let tree = folder.list_files()?;
    Ok(Opened { folder, tree })
}

/// One file, ready to draw.
#[derive(Clone, Debug)]
pub struct Loaded {
    pub file: SkillFile,
    /// A Markdown file's body, parsed with secrets masked and in the clear.
    pub markdown: Option<(Markdown, Markdown)>,
}

impl Loaded {
    pub fn new(file: SkillFile) -> Self {
        let markdown = match &file.content {
            FileContent::Markdown { frontmatter, text } => {
                let start = frontmatter.as_ref().map_or(0, |f| f.body_start);
                let start = start.min(text.text.len());
                Some((
                    Markdown::parse(&masked_text(text, start)),
                    Markdown::parse(&text.text[start..]),
                ))
            }
            _ => None,
        };
        Loaded { file, markdown }
    }

    pub fn text(&self) -> Option<&TextBody> {
        self.file.content.text()
    }
}

/// Reads one file. Blocking: run off the UI thread.
pub fn read(folder: &SkillFolder, path: &str) -> Result<Loaded, ReaderError> {
    folder.read(path, &READ).map(Loaded::new)
}

/// What the pane says when opening or reading fails: a headline (the
/// invalid-skill sentence, or "Could not open …"), and the core's detail.
pub fn describe(error: &ReaderError) -> (String, Option<String>) {
    match error {
        ReaderError::InvalidSkill { .. } => (t("desktop.reader.invalid"), None),
        other => (
            tf("desktop.reader.failed", &[other.path()]),
            Some(other.to_string()),
        ),
    }
}

// ------------------------------------------------------------------ files

/// The files the reader can show, in tree order: files and links that stay
/// inside the folder.
pub fn readable(tree: &FileTree) -> impl Iterator<Item = &str> {
    tree.entries.iter().filter_map(|e| match &e.kind {
        EntryKind::File { .. } | EntryKind::Link { inside: true, .. } => Some(e.path.as_str()),
        _ => None,
    })
}

/// The file before (`step < 0`) or after the current one; `None` at
/// either end.
pub fn step_file(tree: &FileTree, current: &str, step: isize) -> Option<String> {
    let files: Vec<&str> = readable(tree).collect();
    let at = files.iter().position(|p| *p == current);
    let next = match at {
        Some(i) => i as isize + step,
        None if step > 0 => 0,
        None => files.len() as isize - 1,
    };
    (0..files.len() as isize)
        .contains(&next)
        .then(|| files[next as usize].to_owned())
}

/// Where a link in `current` (a path relative to the skill folder) goes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LinkTarget {
    /// A web or mail link: the browser.
    External(String),
    /// Another file in the skill, relative to its folder: the reader.
    File(String),
    /// An anchor in the same file, or a scheme we do not open.
    Ignore,
}

pub fn resolve_link(current: &str, href: &str) -> LinkTarget {
    let href = href.trim();
    let lower = href.to_ascii_lowercase();
    if ["http://", "https://", "mailto:"]
        .iter()
        .any(|scheme| lower.starts_with(scheme))
    {
        return LinkTarget::External(href.to_owned());
    }
    if href.is_empty() || href.starts_with('#') || lower.contains("://") || lower.contains(':') {
        return LinkTarget::Ignore;
    }
    let href = href.split(['#', '?']).next().unwrap_or_default();
    let href = percent_decode(href);
    if href.starts_with('/') {
        // Absolute: the core refuses it unless it is inside the folder.
        return LinkTarget::File(href);
    }
    let mut parts: Vec<&str> = current.split('/').collect();
    parts.pop();
    let mut escaped = false;
    for part in href.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                if parts.pop().is_none() {
                    escaped = true;
                }
            }
            other => parts.push(other),
        }
    }
    if escaped {
        // Let the core say it leaves the folder.
        return LinkTarget::File(href);
    }
    LinkTarget::File(parts.join("/"))
}

fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).unwrap_or("");
            if let Ok(n) = u8::from_str_radix(hex, 16) {
                out.push(n);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8(out).unwrap_or_else(|_| text.to_owned())
}

// ----------------------------------------------------------- text and code

/// A masked secret is drawn as this many dots at most.
const MASK_MAX: usize = 16;
const MASK: char = '•';

/// The dots that stand for `secret`.
pub fn mask(secret: &str) -> String {
    std::iter::repeat_n(MASK, secret.chars().count().clamp(4, MASK_MAX)).collect()
}

/// `text[start..]` with every secret replaced by dots (for rendered
/// Markdown, which shows them all or none).
pub fn masked_text(body: &TextBody, start: usize) -> String {
    let mut out = String::with_capacity(body.text.len().saturating_sub(start));
    let mut at = start;
    for span in body.lines.iter().flat_map(|l| &l.spans) {
        if !span.secret || span.range.end <= start {
            continue;
        }
        let from = span.range.start.max(start);
        out.push_str(&body.text[at..from]);
        out.push_str(&mask(&body.text[from..span.range.end]));
        at = span.range.end;
    }
    out.push_str(&body.text[at.min(body.text.len())..]);
    out
}

/// One piece of a drawn line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Piece {
    /// Byte range in [`DrawnLine::text`].
    pub range: Range<usize>,
    pub class: Option<TokenClass>,
    /// `Some(index of the span in its line)` for a secret: masked unless
    /// that span was revealed.
    pub secret: Option<usize>,
    pub masked: bool,
}

/// A line as drawn: tabs expanded, secrets masked unless revealed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DrawnLine {
    pub text: String,
    pub pieces: Vec<Piece>,
}

/// Spaces per tab.
const TAB: &str = "    ";

pub fn draw_line(body: &TextBody, line: usize, revealed: impl Fn(usize) -> bool) -> DrawnLine {
    let mut text = String::new();
    let mut pieces = Vec::new();
    let Some(line) = body.lines.get(line) else {
        return DrawnLine { text, pieces };
    };
    for (index, span) in line.spans.iter().enumerate() {
        let raw = body.span_text(span);
        let start = text.len();
        let masked = span.secret && !revealed(index);
        if masked {
            text.push_str(&mask(raw));
        } else {
            text.push_str(&raw.replace('\t', TAB));
        }
        if text.len() > start {
            pieces.push(Piece {
                range: start..text.len(),
                class: span.class,
                secret: span.secret.then_some(index),
                masked,
            });
        }
    }
    DrawnLine { text, pieces }
}

/// The index of the longest line (in characters), for sizing a code view
/// that scrolls sideways.
pub fn widest_line(body: &TextBody) -> usize {
    body.lines
        .iter()
        .enumerate()
        .max_by_key(|(_, l)| {
            let text = body.line_text(l);
            text.chars().count() + text.matches('\t').count() * (TAB.len() - 1)
        })
        .map_or(0, |(i, _)| i)
}

/// A size for people: "512 KB", "1.4 MB".
pub fn human_size(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    let b = bytes as f64;
    if b < KB {
        format!("{bytes} B")
    } else if b < KB * KB {
        format!("{:.0} KB", b / KB)
    } else {
        format!("{:.1} MB", b / KB / KB)
    }
}

// --------------------------------------------------------------- Markdown

/// Inline styles, as flags.
pub const STRONG: u8 = 1;
pub const EMPHASIS: u8 = 2;
pub const CODE: u8 = 4;
pub const LINK: u8 = 8;
pub const STRIKE: u8 = 16;

/// Text with styled runs and links, for one `StyledText`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Inline {
    pub text: String,
    /// Byte ranges and their style flags; unstyled text has no run.
    pub runs: Vec<(Range<usize>, u8)>,
    pub links: Vec<(Range<usize>, String)>,
}

impl Inline {
    fn push(&mut self, text: &str, style: u8) {
        if text.is_empty() {
            return;
        }
        let start = self.text.len();
        self.text.push_str(text);
        if style != 0 {
            self.runs.push((start..self.text.len(), style));
        }
    }

    fn is_blank(&self) -> bool {
        self.text.trim().is_empty()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BlockKind {
    Heading(u8, Inline),
    Paragraph(Inline),
    /// A list item: its marker ("•", "3.", "☐") and first paragraph.
    Item(String, Inline),
    Code {
        language: String,
        text: String,
    },
    Rule,
    /// Rows of cells; the first row is the header.
    Table(Vec<Vec<Inline>>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Block {
    pub kind: BlockKind,
    /// List nesting.
    pub indent: usize,
    /// Inside a block quote.
    pub quote: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Markdown {
    pub blocks: Vec<Block>,
}

enum Open {
    None,
    Heading(u8),
    Paragraph,
    Item(String),
    Cell,
}

impl Markdown {
    pub fn parse(text: &str) -> Self {
        let options = Options::ENABLE_TABLES
            | Options::ENABLE_STRIKETHROUGH
            | Options::ENABLE_TASKLISTS
            | Options::ENABLE_GFM;
        let mut blocks = Vec::new();
        let mut inline = Inline::default();
        let mut open = Open::None;
        let mut style: Vec<u8> = Vec::new();
        let mut links: Vec<(usize, String)> = Vec::new();
        let mut lists: Vec<Option<u64>> = Vec::new();
        let mut quote = 0usize;
        let mut code: Option<(String, String)> = None;
        let mut table: Option<Vec<Vec<Inline>>> = None;
        let flags = |style: &[u8]| style.iter().fold(0, |a, b| a | b);

        macro_rules! flush {
            () => {{
                let taken = std::mem::take(&mut inline);
                let kind = match std::mem::replace(&mut open, Open::None) {
                    Open::Heading(level) => Some(BlockKind::Heading(level, taken)),
                    Open::Paragraph if !taken.is_blank() => Some(BlockKind::Paragraph(taken)),
                    Open::Item(marker) => Some(BlockKind::Item(marker, taken)),
                    Open::Cell => {
                        if let Some(row) = table.as_mut().and_then(|t| t.last_mut()) {
                            row.push(taken);
                        }
                        None
                    }
                    _ => None,
                };
                if let Some(kind) = kind {
                    blocks.push(Block {
                        kind,
                        indent: lists.len().saturating_sub(1),
                        quote: quote > 0,
                    });
                }
            }};
        }

        for event in Parser::new_ext(text, options) {
            if let Some((_, body)) = code.as_mut() {
                match event {
                    Event::Text(t) => body.push_str(&t),
                    Event::End(TagEnd::CodeBlock) => {
                        let (language, mut text) = code.take().unwrap_or_default();
                        if text.ends_with('\n') {
                            text.pop();
                        }
                        blocks.push(Block {
                            kind: BlockKind::Code { language, text },
                            indent: lists.len(),
                            quote: quote > 0,
                        });
                    }
                    _ => {}
                }
                continue;
            }
            match event {
                Event::Start(tag) => match tag {
                    Tag::Heading { level, .. } => {
                        flush!();
                        open = Open::Heading(heading_level(level));
                    }
                    Tag::Paragraph => {
                        // An item's first paragraph is the item's text.
                        let item_empty = matches!(open, Open::Item(_)) && inline.is_blank();
                        if !item_empty && !matches!(open, Open::Cell) {
                            flush!();
                            open = Open::Paragraph;
                        }
                    }
                    Tag::List(start) => {
                        flush!();
                        lists.push(start);
                    }
                    Tag::Item => {
                        flush!();
                        let marker = match lists.last_mut() {
                            Some(Some(n)) => {
                                let m = format!("{n}.");
                                *n += 1;
                                m
                            }
                            _ => "•".to_owned(),
                        };
                        open = Open::Item(marker);
                    }
                    Tag::BlockQuote(_) => {
                        flush!();
                        quote += 1;
                    }
                    Tag::CodeBlock(kind) => {
                        flush!();
                        let language = match kind {
                            CodeBlockKind::Fenced(info) => {
                                info.split_whitespace().next().unwrap_or("").to_owned()
                            }
                            CodeBlockKind::Indented => String::new(),
                        };
                        code = Some((language, String::new()));
                    }
                    Tag::Table(_) => {
                        flush!();
                        table = Some(Vec::new());
                    }
                    Tag::TableHead | Tag::TableRow => {
                        if let Some(rows) = table.as_mut() {
                            rows.push(Vec::new());
                        }
                    }
                    Tag::TableCell => {
                        inline = Inline::default();
                        open = Open::Cell;
                    }
                    Tag::Emphasis => style.push(EMPHASIS),
                    Tag::Strong => style.push(STRONG),
                    Tag::Strikethrough => style.push(STRIKE),
                    Tag::Link { dest_url, .. } => {
                        style.push(LINK);
                        links.push((inline.text.len(), dest_url.to_string()));
                    }
                    Tag::Image { dest_url, .. } => {
                        // Shown as its alt text, linking to the image.
                        style.push(LINK | EMPHASIS);
                        links.push((inline.text.len(), dest_url.to_string()));
                    }
                    _ => {}
                },
                Event::End(end) => match end {
                    TagEnd::Heading(_) | TagEnd::Paragraph => {
                        if !matches!(open, Open::Item(_) | Open::Cell) {
                            flush!();
                        }
                    }
                    TagEnd::Item => flush!(),
                    TagEnd::List(_) => {
                        flush!();
                        lists.pop();
                    }
                    TagEnd::BlockQuote(_) => {
                        flush!();
                        quote = quote.saturating_sub(1);
                    }
                    TagEnd::TableCell => flush!(),
                    TagEnd::Table => {
                        if let Some(rows) = table.take() {
                            blocks.push(Block {
                                kind: BlockKind::Table(rows),
                                indent: lists.len(),
                                quote: quote > 0,
                            });
                        }
                    }
                    TagEnd::Emphasis | TagEnd::Strong | TagEnd::Strikethrough => {
                        style.pop();
                    }
                    TagEnd::Link | TagEnd::Image => {
                        style.pop();
                        if let Some((start, url)) = links.pop() {
                            if start < inline.text.len() {
                                inline.links.push((start..inline.text.len(), url));
                            }
                        }
                    }
                    _ => {}
                },
                Event::Text(text) => {
                    if matches!(open, Open::None) {
                        open = Open::Paragraph;
                    }
                    inline.push(&text, flags(&style));
                }
                Event::Code(text) => {
                    if matches!(open, Open::None) {
                        open = Open::Paragraph;
                    }
                    inline.push(&text, flags(&style) | CODE);
                }
                Event::Html(text) | Event::InlineHtml(text) => {
                    if matches!(open, Open::None) {
                        open = Open::Paragraph;
                    }
                    inline.push(text.trim_end_matches('\n'), flags(&style) | CODE);
                }
                Event::SoftBreak => inline.push(" ", 0),
                Event::HardBreak => inline.push("\n", 0),
                Event::Rule => {
                    flush!();
                    blocks.push(Block {
                        kind: BlockKind::Rule,
                        indent: 0,
                        quote: quote > 0,
                    });
                }
                Event::TaskListMarker(done) => {
                    if let Open::Item(marker) = &mut open {
                        *marker = if done { "☑" } else { "☐" }.to_owned();
                    }
                }
                _ => {}
            }
        }
        flush!();
        Markdown { blocks }
    }
}

fn heading_level(level: HeadingLevel) -> u8 {
    match level {
        HeadingLevel::H1 => 1,
        HeadingLevel::H2 => 2,
        HeadingLevel::H3 => 3,
        HeadingLevel::H4 => 4,
        HeadingLevel::H5 => 5,
        HeadingLevel::H6 => 6,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Inventory, Kind};

    fn fixture_home() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/reader/home")
    }

    fn skill(name: &str) -> PathBuf {
        fixture_home().join(".claude/skills").join(name)
    }

    #[test]
    fn a_skill_opens_on_skill_md() {
        let opened = open(&skill("kitchen-sink"), Some(&fixture_home())).expect("opens");
        assert_eq!(opened.tree.entries[0].path, "SKILL.md");
        let first = readable(&opened.tree).next().expect("a file");
        assert_eq!(first, "SKILL.md");
        let loaded = read(&opened.folder, first).expect("reads");
        assert_eq!(loaded.file.path, "SKILL.md");
        let (masked, clear) = loaded.markdown.as_ref().expect("markdown");
        // The frontmatter is not part of the body.
        assert!(matches!(
            &clear.blocks[0].kind,
            BlockKind::Heading(1, inline) if inline.text == "Kitchen sink"
        ));
        // The example key is masked in one and in the clear in the other.
        let code = |md: &Markdown| {
            md.blocks
                .iter()
                .find_map(|b| match &b.kind {
                    BlockKind::Code { text, .. } => Some(text.clone()),
                    _ => None,
                })
                .expect("code block")
        };
        assert!(code(clear).contains("abc123def456ghi789"));
        assert!(!code(masked).contains("abc123def456ghi789"));
        assert!(code(masked).contains('•'));
    }

    #[test]
    fn a_folder_without_skill_md_is_an_invalid_skill() {
        let error = open(&skill("no-skill-md"), Some(&fixture_home())).expect_err("invalid");
        assert_eq!(error.code(), "invalid-skill");
        let (headline, detail) = describe(&error);
        assert_eq!(headline, "This skill is invalid: SKILL.md is missing");
        assert_eq!(detail, None);
        let missing = open(&skill("gone"), None).expect_err("missing");
        let (headline, detail) = describe(&missing);
        assert!(headline.starts_with("Could not open"), "{headline}");
        assert!(detail.is_some());
    }

    #[test]
    fn the_installed_folder_wins_over_a_link_to_it() {
        let dir = std::env::temp_dir().join(format!("lg-reader-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("z-real")).unwrap();
        std::fs::write(dir.join("z-real/SKILL.md"), "---\nname: x\n---\n").unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(dir.join("z-real"), dir.join("a-link")).unwrap();
        let inv = Inventory::from_snapshot(&crate::fixture::snapshot("partial"));
        let mut rec = inv
            .records
            .iter()
            .find(|r| r.kind == Kind::Skill)
            .expect("skill")
            .clone();
        rec.path = dir.join("a-link/SKILL.md").display().to_string();
        rec.locations.truncate(1);
        rec.locations[0].path = dir.join("z-real/SKILL.md").display().to_string();
        #[cfg(unix)]
        assert_eq!(skill_folder(&rec), Some(dir.join("z-real")));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn brackets_step_through_readable_files() {
        let opened = open(&skill("kitchen-sink"), None).expect("opens");
        let files: Vec<&str> = readable(&opened.tree).collect();
        assert!(files.len() > 3);
        assert_eq!(step_file(&opened.tree, "SKILL.md", -1), None);
        let second = step_file(&opened.tree, "SKILL.md", 1).expect("next");
        assert_eq!(second, files[1]);
        assert_eq!(
            step_file(&opened.tree, &second, -1).as_deref(),
            Some("SKILL.md")
        );
        let last = files[files.len() - 1];
        assert_eq!(step_file(&opened.tree, last, 1), None);
        // Folders, escaping links and node_modules are never stepped onto.
        assert!(!files.iter().any(|f| *f == "escape" || *f == "node_modules"));
    }

    #[test]
    fn links_open_in_the_reader_or_the_browser() {
        use LinkTarget::*;
        assert_eq!(
            resolve_link("SKILL.md", "reference/guide.md"),
            File("reference/guide.md".into())
        );
        assert_eq!(
            resolve_link("reference/guide.md", "../scripts/run.py#L3"),
            File("scripts/run.py".into())
        );
        assert_eq!(
            resolve_link("reference/guide.md", "./i18n.md"),
            File("reference/i18n.md".into())
        );
        assert_eq!(
            resolve_link("a.md", "my%20notes.md"),
            File("my notes.md".into())
        );
        assert_eq!(
            resolve_link("SKILL.md", "https://example.com/x"),
            External("https://example.com/x".into())
        );
        assert_eq!(resolve_link("SKILL.md", "#usage"), Ignore);
        assert_eq!(resolve_link("SKILL.md", "javascript:alert(1)"), Ignore);
        assert_eq!(resolve_link("SKILL.md", "file:///etc/passwd"), Ignore);
        // Leaving the folder is the core's to refuse.
        assert_eq!(
            resolve_link("SKILL.md", "../../secret"),
            File("../../secret".into())
        );
    }

    #[test]
    fn markdown_blocks() {
        let md = Markdown::parse(
            "# Title\n\nSome **bold** and `code` with [a link](x.md).\n\n\
             - one\n- [x] done\n  1. nested\n\n> quoted\n\n---\n\n\
             | a | b |\n|---|---|\n| 1 | 2 |\n\n```py\nprint(1)\n```\n",
        );
        let kinds: Vec<&BlockKind> = md.blocks.iter().map(|b| &b.kind).collect();
        assert!(matches!(kinds[0], BlockKind::Heading(1, i) if i.text == "Title"));
        let BlockKind::Paragraph(p) = kinds[1] else {
            panic!("paragraph: {kinds:?}")
        };
        assert_eq!(p.text, "Some bold and code with a link.");
        assert!(
            p.runs
                .iter()
                .any(|(r, s)| &p.text[r.clone()] == "bold" && *s == STRONG)
        );
        assert!(
            p.runs
                .iter()
                .any(|(r, s)| &p.text[r.clone()] == "code" && *s == CODE)
        );
        assert_eq!(p.links.len(), 1);
        assert_eq!(&p.text[p.links[0].0.clone()], "a link");
        assert_eq!(p.links[0].1, "x.md");
        assert!(matches!(kinds[2], BlockKind::Item(m, i) if m == "•" && i.text == "one"));
        assert!(matches!(kinds[3], BlockKind::Item(m, i) if m == "☑" && i.text == "done"));
        let nested = &md.blocks[4];
        assert!(matches!(&nested.kind, BlockKind::Item(m, i) if m == "1." && i.text == "nested"));
        assert_eq!(nested.indent, 1);
        assert!(md.blocks[5].quote);
        assert!(matches!(kinds[6], BlockKind::Rule));
        assert!(
            matches!(kinds[7], BlockKind::Table(rows) if rows.len() == 2 && rows[1][1].text == "2")
        );
        assert!(
            matches!(kinds[8], BlockKind::Code { language, text } if language == "py" && text == "print(1)")
        );
    }

    #[test]
    fn code_lines_mask_secrets_until_revealed() {
        let opened = open(&skill("kitchen-sink"), None).expect("opens");
        let loaded = read(&opened.folder, "SKILL.md").expect("reads");
        let body = loaded.text().expect("text");
        let (index, _) = body
            .lines
            .iter()
            .enumerate()
            .find(|(_, l)| l.spans.iter().any(|s| s.secret))
            .expect("a secret line");
        let masked = draw_line(body, index, |_| false);
        assert!(!masked.text.contains("abc123def456ghi789"));
        assert!(masked.pieces.iter().any(|p| p.masked && p.secret.is_some()));
        let shown = draw_line(body, index, |_| true);
        assert!(shown.text.contains("abc123def456ghi789"));
        assert!(!shown.pieces.iter().any(|p| p.masked));
    }

    #[test]
    fn sizes_read_like_people_write_them() {
        assert_eq!(human_size(900), "900 B");
        assert_eq!(human_size(512 * 1024), "512 KB");
        assert_eq!(human_size(25 * 1024 * 1024), "25.0 MB");
    }
}
