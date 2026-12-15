//! The skill reader: a bounded, read-only view of one skill's folder.
//!
//! Listing and reading files is a security boundary, so every surface goes
//! through this module (the desktop app in-process, the Omarchy panel through
//! `loadglass files` / `loadglass read --json`, the TUI in-process):
//!
//! - [`SkillFolder::open`] accepts a skill folder (or its `SKILL.md`), resolves
//!   it to its real path, and refuses a folder without `SKILL.md`: the file is
//!   mandatory, so such a folder is an invalid skill.
//! - [`SkillFolder::list_files`] walks the folder: at most
//!   [`MAX_TREE_ENTRIES`] entries and [`MAX_TREE_DEPTH`] levels, `.git`
//!   hidden, `node_modules` collapsed to a count, symlinks listed with their
//!   target and never followed.
//! - [`SkillFolder::read`] returns one typed file. Paths are canonicalized
//!   and must stay inside the folder. Text is capped at [`MAX_TEXT_BYTES`],
//!   files over [`MAX_FILE_BYTES`] return metadata only, text that is not
//!   UTF-8 is binary, and literal secrets are masked unless
//!   [`ReadOptions::reveal_secrets`] is set.
//!
//! Code carries semantic [`TokenClass`] spans (classes, never colours) when
//! the `highlight` feature is on (the default).

#[cfg(feature = "highlight")]
mod highlight;
mod kind;
#[cfg(test)]
mod tests;

use serde::ser::{SerializeMap, SerializeSeq};
use serde::{Serialize, Serializer};
use std::collections::BTreeMap;
use std::fmt;
use std::fs;
use std::io::{self, Read};
use std::ops::Range;
use std::path::{Component, Path, PathBuf};

/// The tree stops after this many entries (`truncated: true`).
pub const MAX_TREE_ENTRIES: usize = 2_000;
/// Folders deeper than this are listed but not opened (`depthLimited`).
pub const MAX_TREE_DEPTH: usize = 8;
/// Text beyond this many bytes is cut (`truncated: true`, `size` is the total).
pub const MAX_TEXT_BYTES: u64 = 512 * 1024;
/// Files larger than this are never opened: `too_large` with metadata only.
pub const MAX_FILE_BYTES: u64 = 20 * 1024 * 1024;
/// Only the first this-many bytes of a text get token classes; the rest of
/// the lines are returned without classes (`highlighted` stays true).
pub const MAX_HIGHLIGHT_BYTES: usize = 128 * 1024;
/// `node_modules` is counted up to this many entries, then `countCapped`.
const MAX_COLLAPSED_COUNT: usize = 10_000;
/// The file every skill must have, opened first by every surface.
pub const SKILL_FILE: &str = "SKILL.md";

/// A semantic token class. The set is small and part of the CLI JSON
/// contract; surfaces map each class to a colour from their own theme.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum TokenClass {
    Keyword,
    String,
    Comment,
    Number,
    Function,
    Type,
    Constant,
    Key,
    Operator,
    Punctuation,
    Heading,
    Link,
    Emphasis,
    Strong,
    Code,
}

impl TokenClass {
    /// Every class, in documentation order.
    pub const ALL: [TokenClass; 15] = [
        TokenClass::Keyword,
        TokenClass::String,
        TokenClass::Comment,
        TokenClass::Number,
        TokenClass::Function,
        TokenClass::Type,
        TokenClass::Constant,
        TokenClass::Key,
        TokenClass::Operator,
        TokenClass::Punctuation,
        TokenClass::Heading,
        TokenClass::Link,
        TokenClass::Emphasis,
        TokenClass::Strong,
        TokenClass::Code,
    ];

    /// The JSON name, such as `keyword`.
    pub fn as_str(self) -> &'static str {
        match self {
            TokenClass::Keyword => "keyword",
            TokenClass::String => "string",
            TokenClass::Comment => "comment",
            TokenClass::Number => "number",
            TokenClass::Function => "function",
            TokenClass::Type => "type",
            TokenClass::Constant => "constant",
            TokenClass::Key => "key",
            TokenClass::Operator => "operator",
            TokenClass::Punctuation => "punctuation",
            TokenClass::Heading => "heading",
            TokenClass::Link => "link",
            TokenClass::Emphasis => "emphasis",
            TokenClass::Strong => "strong",
            TokenClass::Code => "code",
        }
    }
}

/// Why a list or read failed. Every variant names what to do next; paths in
/// messages are relative to the skill folder or shortened to `~`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReaderError {
    /// The folder has no `SKILL.md`, so it is not a valid skill.
    InvalidSkill {
        folder: String,
    },
    /// The folder or file does not exist (any more).
    NotFound {
        path: String,
    },
    /// The path leaves the skill folder (`../`, an absolute path elsewhere,
    /// or a symlink whose target is outside). `target` is the link target.
    OutsideFolder {
        path: String,
        target: Option<String>,
    },
    /// The path is hidden from the reader (`.git`).
    Hidden {
        path: String,
    },
    /// The path is a folder, not a file.
    IsFolder {
        path: String,
    },
    PermissionDenied {
        path: String,
    },
    Io {
        path: String,
        message: String,
    },
}

impl ReaderError {
    /// A stable kebab-case code for `--json` and for surfaces to branch on.
    pub fn code(&self) -> &'static str {
        match self {
            ReaderError::InvalidSkill { .. } => "invalid-skill",
            ReaderError::NotFound { .. } => "not-found",
            ReaderError::OutsideFolder { .. } => "outside-folder",
            ReaderError::Hidden { .. } => "hidden",
            ReaderError::IsFolder { .. } => "is-folder",
            ReaderError::PermissionDenied { .. } => "permission-denied",
            ReaderError::Io { .. } => "io-error",
        }
    }
}

impl ReaderError {
    /// The file or folder the error is about, as shown in the message.
    pub fn path(&self) -> &str {
        match self {
            ReaderError::InvalidSkill { folder } => folder,
            ReaderError::NotFound { path }
            | ReaderError::OutsideFolder { path, .. }
            | ReaderError::Hidden { path }
            | ReaderError::IsFolder { path }
            | ReaderError::PermissionDenied { path }
            | ReaderError::Io { path, .. } => path,
        }
    }

    /// For `outside-folder` through a link: where the link points.
    pub fn target(&self) -> Option<&str> {
        match self {
            ReaderError::OutsideFolder { target, .. } => target.as_deref(),
            _ => None,
        }
    }
}

impl fmt::Display for ReaderError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ReaderError::InvalidSkill { folder } => write!(
                f,
                "invalid skill: {folder} has no {SKILL_FILE}; every skill needs one, so agents do not load this folder"
            ),
            ReaderError::NotFound { path } => {
                write!(
                    f,
                    "{path} was not found; it may have been moved or deleted since the scan"
                )
            }
            ReaderError::OutsideFolder {
                path,
                target: Some(target),
            } => write!(
                f,
                "{path} is a link to {target}, outside the skill folder; Loadglass does not follow it"
            ),
            ReaderError::OutsideFolder { path, target: None } => write!(
                f,
                "{path} is outside the skill folder; use a path relative to the folder, as `loadglass files` lists it"
            ),
            ReaderError::Hidden { path } => {
                write!(f, "{path} is inside .git, which the reader does not open")
            }
            ReaderError::IsFolder { path } => write!(
                f,
                "{path} is a folder; pick a file inside it from `loadglass files`"
            ),
            ReaderError::PermissionDenied { path } => write!(
                f,
                "permission denied reading {path}; check the file's owner and mode"
            ),
            ReaderError::Io { path, message } => write!(f, "could not read {path}: {message}"),
        }
    }
}

impl std::error::Error for ReaderError {}

impl Serialize for ReaderError {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(None)?;
        map.serialize_entry("code", self.code())?;
        map.serialize_entry("message", &self.to_string())?;
        map.serialize_entry("path", self.path())?;
        if let Some(target) = self.target() {
            map.serialize_entry("target", target)?;
        }
        map.end()
    }
}

/// How to read a file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReadOptions {
    /// Return literal secrets in the text. Off by default: secret spans are
    /// then filled with `*` (same byte length, so offsets stay valid).
    pub reveal_secrets: bool,
    /// Compute token classes for code and Markdown.
    pub highlight: bool,
}

impl Default for ReadOptions {
    fn default() -> Self {
        Self {
            reveal_secrets: false,
            highlight: true,
        }
    }
}

/// The folder listing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileTree {
    /// The skill's real folder, shortened to `~` when under the home.
    pub root: String,
    /// Depth-first, folders before files, `SKILL.md` first at the top.
    pub entries: Vec<TreeEntry>,
    /// The walk stopped at [`MAX_TREE_ENTRIES`].
    pub truncated: bool,
    pub max_entries: usize,
    pub max_depth: usize,
}

/// One entry of the folder listing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TreeEntry {
    /// Relative to the skill folder, `/`-separated: pass it to `read`.
    pub path: String,
    pub name: String,
    /// 0 for entries at the top of the folder.
    pub depth: usize,
    #[serde(flatten)]
    pub kind: EntryKind,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum EntryKind {
    File {
        size: u64,
    },
    #[serde(rename_all = "camelCase")]
    Folder {
        /// Deeper than [`MAX_TREE_DEPTH`]: listed, not opened.
        #[serde(skip_serializing_if = "std::ops::Not::not")]
        depth_limited: bool,
        /// Why the folder could not be listed, such as `permission denied`.
        #[serde(skip_serializing_if = "Option::is_none")]
        error: Option<String>,
    },
    /// A symlink, never followed by the walk. `inside` says whether its
    /// target resolves inside the skill folder (only then can it be read).
    Link {
        target: String,
        inside: bool,
    },
    /// `node_modules`: not listed, only counted.
    #[serde(rename_all = "camelCase")]
    Collapsed {
        count: usize,
        #[serde(skip_serializing_if = "std::ops::Not::not")]
        count_capped: bool,
    },
}

/// One file, typed by what it holds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SkillFile {
    /// Relative to the skill folder, `/`-separated.
    pub path: String,
    /// The whole file's size in bytes, even when the text is truncated.
    pub size: u64,
    #[serde(flatten)]
    pub content: FileContent,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum FileContent {
    /// Markdown, with its frontmatter block parsed out.
    Markdown {
        #[serde(skip_serializing_if = "Option::is_none")]
        frontmatter: Option<FrontmatterBlock>,
        #[serde(flatten)]
        text: TextBody,
    },
    /// Source code or structured text with a known grammar.
    Code {
        /// The grammar's name, such as `Python`, `TOML`, `Bourne Again Shell (bash)`.
        language: String,
        #[serde(flatten)]
        text: TextBody,
    },
    /// UTF-8 text without a known grammar.
    Text {
        #[serde(flatten)]
        text: TextBody,
    },
    /// An image the surface can load from `file`.
    Image {
        /// `png`, `jpeg`, `gif`, `webp`, `bmp`, `ico`, or `svg`.
        format: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        width: Option<u32>,
        #[serde(skip_serializing_if = "Option::is_none")]
        height: Option<u32>,
        /// The image's real absolute path, inside the skill folder.
        file: String,
    },
    /// Not text: fonts, PDFs, archives, or bytes that are not UTF-8.
    Binary { mime: String },
    /// Over [`MAX_FILE_BYTES`]: never opened.
    TooLarge { mime: String, limit: u64 },
}

impl FileContent {
    /// The JSON `kind`.
    pub fn kind(&self) -> &'static str {
        match self {
            FileContent::Markdown { .. } => "markdown",
            FileContent::Code { .. } => "code",
            FileContent::Text { .. } => "text",
            FileContent::Image { .. } => "image",
            FileContent::Binary { .. } => "binary",
            FileContent::TooLarge { .. } => "too_large",
        }
    }

    /// The text of a Markdown, code, or text file.
    pub fn text(&self) -> Option<&TextBody> {
        match self {
            FileContent::Markdown { text, .. }
            | FileContent::Code { text, .. }
            | FileContent::Text { text } => Some(text),
            _ => None,
        }
    }
}

/// A Markdown file's leading `---` block.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FrontmatterBlock {
    /// `name`, `description`, and `version`, when they parsed cleanly.
    pub fields: BTreeMap<String, String>,
    /// Why the block could not be read fully, if it could not.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub problem: Option<String>,
    /// Lines `0..body_line` are the block, including both `---` lines.
    pub body_line: usize,
    /// Byte offset in [`TextBody::text`] where the body starts.
    #[serde(skip)]
    pub body_start: usize,
}

/// Text split into lines of classed spans.
///
/// In Rust every offset is a byte offset into [`TextBody::text`]. The JSON
/// form carries no offsets: each line is an array of `{text, class?,
/// secret?}` segments that cover it exactly, so a surface in any language
/// only concatenates them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextBody {
    /// The (possibly truncated) text. Literal secrets are filled with `*`
    /// unless they were revealed.
    pub text: String,
    pub lines: Vec<Line>,
    /// Cut at [`MAX_TEXT_BYTES`]; the file's `size` is the whole length.
    pub truncated: bool,
    /// Token classes were computed (a grammar matched and parsed).
    pub highlighted: bool,
    /// How many literal secrets the text holds.
    pub secret_count: usize,
    /// Whether the secrets are in `text` (`reveal_secrets`) or masked.
    pub secrets_revealed: bool,
}

/// One line (without its line break), covered exactly by its spans.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    pub range: Range<usize>,
    pub spans: Vec<Span>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Span {
    pub range: Range<usize>,
    pub class: Option<TokenClass>,
    /// Part of a literal secret: masked with `*` unless revealed.
    pub secret: bool,
}

impl TextBody {
    /// The text of one line.
    pub fn line_text(&self, line: &Line) -> &str {
        &self.text[line.range.clone()]
    }

    /// The text of one span.
    pub fn span_text(&self, span: &Span) -> &str {
        &self.text[span.range.clone()]
    }
}

impl Serialize for TextBody {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        struct Segment<'a> {
            text: &'a str,
            span: &'a Span,
        }
        impl Serialize for Segment<'_> {
            fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                let mut map = serializer.serialize_map(None)?;
                map.serialize_entry("text", self.text)?;
                if let Some(class) = self.span.class {
                    map.serialize_entry("class", &class)?;
                }
                if self.span.secret {
                    map.serialize_entry("secret", &true)?;
                }
                map.end()
            }
        }
        struct Lines<'a>(&'a TextBody);
        impl Serialize for Lines<'_> {
            fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                let body = self.0;
                let mut lines = serializer.serialize_seq(Some(body.lines.len()))?;
                for line in &body.lines {
                    let segments: Vec<Segment<'_>> = line
                        .spans
                        .iter()
                        .map(|span| Segment {
                            text: body.span_text(span),
                            span,
                        })
                        .collect();
                    lines.serialize_element(&segments)?;
                }
                lines.end()
            }
        }
        let mut map = serializer.serialize_map(None)?;
        map.serialize_entry("truncated", &self.truncated)?;
        map.serialize_entry("highlighted", &self.highlighted)?;
        map.serialize_entry("secretCount", &self.secret_count)?;
        map.serialize_entry("secretsRevealed", &self.secrets_revealed)?;
        map.serialize_entry("lines", &Lines(self))?;
        map.end()
    }
}

/// A skill's real folder, ready to list and read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SkillFolder {
    root: PathBuf,
    home: Option<PathBuf>,
}

impl SkillFolder {
    /// Open a skill by its folder or its `SKILL.md` path. The folder is
    /// resolved to its real path (a skill folder that is a link is followed)
    /// and must hold a `SKILL.md` that leads to a file. A `SKILL.md` that is
    /// itself a link never moves the root to its target's folder.
    pub fn open(path: &Path) -> Result<Self, ReaderError> {
        Self::open_with_home(path, None)
    }

    /// Like [`SkillFolder::open`], shortening paths in messages to `~` under
    /// `home` (pass the scan's home, which may be a `--home` override).
    pub fn open_with_home(path: &Path, home: Option<&Path>) -> Result<Self, ReaderError> {
        let home = home.map(|home| fs::canonicalize(home).unwrap_or_else(|_| home.to_path_buf()));
        let shown = |path: &Path| tilde(path, home.as_deref());
        let folder = if path.file_name().is_some_and(|name| name == SKILL_FILE) && !path.is_dir() {
            path.parent().unwrap_or(path)
        } else {
            path
        };
        let root = fs::canonicalize(folder).map_err(|error| io_error(&error, shown(folder)))?;
        if !root.is_dir() {
            return Err(ReaderError::InvalidSkill {
                folder: shown(folder),
            });
        }
        // `SKILL.md` must lead to a file, since that is what an agent loads.
        // A link counts wherever it points, but the folder stays the root:
        // a `SKILL.md` that links outside is listed as a link and refused by
        // `read` like any other escaping link; it never widens the folder.
        let valid = fs::metadata(root.join(SKILL_FILE)).is_ok_and(|meta| meta.is_file());
        if !valid {
            return Err(ReaderError::InvalidSkill {
                folder: shown(&root),
            });
        }
        Ok(Self { root, home })
    }

    /// The skill's real (canonical) folder.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// A path for people: `~/…` under the home.
    pub fn display_path(&self, path: &Path) -> String {
        tilde(path, self.home.as_deref())
    }

    /// The bounded folder listing.
    pub fn list_files(&self) -> Result<FileTree, ReaderError> {
        let mut walk = Walk {
            root: &self.root,
            entries: Vec::new(),
            truncated: false,
        };
        walk.folder(&self.root, 0)
            .map_err(|error| io_error(&error, self.display_path(&self.root)))?;
        Ok(FileTree {
            root: self.display_path(&self.root),
            entries: walk.entries,
            truncated: walk.truncated,
            max_entries: MAX_TREE_ENTRIES,
            max_depth: MAX_TREE_DEPTH,
        })
    }

    /// Read `SKILL.md`, the file every surface opens first.
    pub fn read_skill_file(&self, options: &ReadOptions) -> Result<SkillFile, ReaderError> {
        self.read(SKILL_FILE, options)
    }

    /// Read one file. `path` is relative to the skill folder (as
    /// [`TreeEntry::path`] gives it); an absolute path is accepted only when
    /// it resolves inside the folder.
    pub fn read(&self, path: &str, options: &ReadOptions) -> Result<SkillFile, ReaderError> {
        let (real, relative) = self.resolve(path)?;
        // Open once and judge the handle, not the path: a link or pipe
        // swapped in after `resolve` cannot be followed or block the read.
        let mut file = open_no_follow(&real).map_err(|error| io_error(&error, relative.clone()))?;
        let metadata = file
            .metadata()
            .map_err(|error| io_error(&error, relative.clone()))?;
        if metadata.is_dir() {
            return Err(ReaderError::IsFolder { path: relative });
        }
        if !metadata.is_file() {
            // A pipe would block the read; a device is never skill content.
            return Err(ReaderError::Io {
                path: relative,
                message: "not a regular file (a pipe, socket, or device)".into(),
            });
        }
        if let Some(opened) = opened_path(&file) {
            if !opened.starts_with(&self.root) {
                return Err(ReaderError::OutsideFolder {
                    path: relative,
                    target: Some(self.display_path(&opened)),
                });
            }
        }
        let size = metadata.len();
        let file_name = real
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        let content = kind::read_content(&mut file, &real, &file_name, size, options)
            .map_err(|error| io_error(&error, relative.clone()))?;
        Ok(SkillFile {
            path: relative,
            size,
            content,
        })
    }

    /// Canonicalize `path` and check it stays inside the folder. Returns the
    /// real path and the relative path to show.
    fn resolve(&self, path: &str) -> Result<(PathBuf, String), ReaderError> {
        let requested = Path::new(path);
        let shown = || {
            if requested.is_absolute() {
                self.display_path(requested)
            } else {
                path.to_owned()
            }
        };
        if path.is_empty() {
            return Err(ReaderError::NotFound {
                path: "\"\"".into(),
            });
        }
        let joined = if requested.is_absolute() {
            requested.to_path_buf()
        } else {
            self.root.join(requested)
        };
        // Judge the path as written before following any link: `../x` that
        // happens to come back inside is still refused if it ever leaves.
        let lexical = lexical_normalize(&joined);
        if !lexical.starts_with(&self.root) {
            return Err(ReaderError::OutsideFolder {
                path: shown(),
                target: None,
            });
        }
        let relative_lexical = lexical
            .strip_prefix(&self.root)
            .map(slash_path)
            .unwrap_or_default();
        if relative_lexical.split('/').any(|part| part == ".git") {
            return Err(ReaderError::Hidden {
                path: relative_lexical,
            });
        }
        let real = match fs::canonicalize(&lexical) {
            Ok(real) => real,
            Err(error) => {
                // A dangling link: say where it points.
                if let Ok(target) = fs::read_link(&lexical) {
                    let target_path = lexical.parent().unwrap_or(&self.root).join(&target);
                    if !lexical_normalize(&target_path).starts_with(&self.root) {
                        return Err(ReaderError::OutsideFolder {
                            path: relative_lexical,
                            target: Some(self.display_path(&target)),
                        });
                    }
                }
                return Err(io_error(&error, relative_lexical));
            }
        };
        if !real.starts_with(&self.root) {
            // Name the link that leaves: the file itself, or a linked folder
            // on the way (`escape/private.txt` through `escape`).
            let mut link = self.root.clone();
            let mut found = None;
            for part in Path::new(&relative_lexical).components() {
                link.push(part);
                if let Ok(target) = fs::read_link(&link) {
                    found = Some((link.clone(), target));
                    break;
                }
            }
            let (path, target) = match found {
                Some((link, target)) => (
                    link.strip_prefix(&self.root)
                        .map(slash_path)
                        .unwrap_or(relative_lexical),
                    self.display_path(&target),
                ),
                None => (relative_lexical, self.display_path(&real)),
            };
            return Err(ReaderError::OutsideFolder {
                path,
                target: Some(target),
            });
        }
        let relative_real = real
            .strip_prefix(&self.root)
            .map(slash_path)
            .unwrap_or_default();
        if relative_real.split('/').any(|part| part == ".git") {
            return Err(ReaderError::Hidden {
                path: relative_lexical,
            });
        }
        Ok((real, relative_lexical))
    }
}

/// Open a skill and list its files in one call.
pub fn list_files(skill: &Path) -> Result<FileTree, ReaderError> {
    SkillFolder::open(skill)?.list_files()
}

/// Open a skill and read one file in one call.
pub fn read(skill: &Path, path: &str, options: &ReadOptions) -> Result<SkillFile, ReaderError> {
    SkillFolder::open(skill)?.read(path, options)
}

struct Walk<'a> {
    root: &'a Path,
    entries: Vec<TreeEntry>,
    truncated: bool,
}

impl Walk<'_> {
    fn push(&mut self, entry: TreeEntry) -> bool {
        if self.entries.len() >= MAX_TREE_ENTRIES {
            self.truncated = true;
            return false;
        }
        self.entries.push(entry);
        true
    }

    fn folder(&mut self, folder: &Path, depth: usize) -> io::Result<()> {
        let mut children: Vec<(String, PathBuf, fs::FileType)> = fs::read_dir(folder)?
            .filter_map(Result::ok)
            .filter_map(|entry| {
                let kind = entry.file_type().ok()?;
                Some((
                    entry.file_name().to_string_lossy().into_owned(),
                    entry.path(),
                    kind,
                ))
            })
            .filter(|(name, _, _)| name != ".git")
            .collect();
        // Folders first, then files; `SKILL.md` leads the top level.
        children.sort_by(|a, b| {
            let rank = |(name, _, kind): &(String, PathBuf, fs::FileType)| {
                (
                    !(depth == 0 && name == SKILL_FILE),
                    !kind.is_dir(),
                    name.to_lowercase(),
                )
            };
            rank(a).cmp(&rank(b)).then_with(|| a.0.cmp(&b.0))
        });
        for (name, path, file_type) in children {
            if self.truncated {
                return Ok(());
            }
            let relative = path
                .strip_prefix(self.root)
                .map(slash_path)
                .unwrap_or_default();
            let kind = if file_type.is_symlink() {
                let target = fs::read_link(&path).unwrap_or_default();
                let inside = fs::canonicalize(&path).is_ok_and(|real| real.starts_with(self.root));
                EntryKind::Link {
                    target: target.display().to_string(),
                    inside,
                }
            } else if file_type.is_dir() && name == "node_modules" {
                let (count, count_capped) = count_entries(&path);
                EntryKind::Collapsed {
                    count,
                    count_capped,
                }
            } else if file_type.is_dir() {
                let depth_limited = depth + 1 >= MAX_TREE_DEPTH;
                if !self.push(TreeEntry {
                    path: relative,
                    name,
                    depth,
                    kind: EntryKind::Folder {
                        depth_limited,
                        error: None,
                    },
                }) {
                    return Ok(());
                }
                let index = self.entries.len() - 1;
                if !depth_limited {
                    if let Err(error) = self.folder(&path, depth + 1) {
                        if let EntryKind::Folder { error: slot, .. } = &mut self.entries[index].kind
                        {
                            *slot = Some(describe_io(&error));
                        }
                    }
                }
                continue;
            } else {
                let size = fs::symlink_metadata(&path).map(|m| m.len()).unwrap_or(0);
                EntryKind::File { size }
            };
            if !self.push(TreeEntry {
                path: relative,
                name,
                depth,
                kind,
            }) {
                return Ok(());
            }
        }
        Ok(())
    }
}

/// Count everything under `folder` without following links, up to a cap.
fn count_entries(folder: &Path) -> (usize, bool) {
    let mut count = 0;
    let mut pending = vec![folder.to_path_buf()];
    while let Some(next) = pending.pop() {
        let Ok(entries) = fs::read_dir(&next) else {
            continue;
        };
        for entry in entries.filter_map(Result::ok) {
            count += 1;
            if count >= MAX_COLLAPSED_COUNT {
                return (count, true);
            }
            if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                pending.push(entry.path());
            }
        }
    }
    (count, false)
}

fn slash_path(path: &Path) -> String {
    path.components()
        .map(|part| part.as_os_str().to_string_lossy())
        .collect::<Vec<_>>()
        .join("/")
}

/// Resolve `.` and `..` without touching the filesystem.
fn lexical_normalize(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

/// `~/…` under the scan's home (a `--home` override) or, failing that, the
/// process's real `$HOME`; anything else in full.
fn tilde(path: &Path, home: Option<&Path>) -> String {
    let env_home = std::env::var_os("HOME").map(PathBuf::from);
    for home in [home.map(Path::to_path_buf), env_home]
        .into_iter()
        .flatten()
    {
        if home.as_os_str().is_empty() {
            continue;
        }
        if let Ok(rest) = path.strip_prefix(&home) {
            return if rest.as_os_str().is_empty() {
                "~".into()
            } else {
                format!("~/{}", slash_path(rest))
            };
        }
    }
    path.display().to_string()
}

fn describe_io(error: &io::Error) -> String {
    match error.kind() {
        io::ErrorKind::PermissionDenied => "permission denied".into(),
        io::ErrorKind::NotFound => "not found".into(),
        _ => error.to_string(),
    }
}

fn io_error(error: &io::Error, path: String) -> ReaderError {
    match error.kind() {
        io::ErrorKind::NotFound => ReaderError::NotFound { path },
        io::ErrorKind::PermissionDenied => ReaderError::PermissionDenied { path },
        _ => ReaderError::Io {
            path,
            message: error.to_string(),
        },
    }
}

/// Read at most `limit` bytes of `path`.
fn read_prefix(file: &mut fs::File, limit: u64) -> io::Result<Vec<u8>> {
    let mut data = Vec::new();
    file.take(limit).read_to_end(&mut data)?;
    Ok(data)
}

/// Open for reading without following a final symlink and without blocking
/// on a pipe. Elsewhere than Unix, a plain open (the path was resolved and
/// checked just before).
#[cfg(unix)]
fn open_no_follow(path: &Path) -> io::Result<fs::File> {
    use std::os::unix::fs::OpenOptionsExt;
    fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)
}

#[cfg(not(unix))]
fn open_no_follow(path: &Path) -> io::Result<fs::File> {
    fs::File::open(path)
}

/// Where the opened handle really is, when the platform can say: a folder on
/// the way swapped for a link after the check shows up here.
#[cfg(target_os = "linux")]
fn opened_path(file: &fs::File) -> Option<PathBuf> {
    use std::os::fd::AsRawFd;
    fs::read_link(format!("/proc/self/fd/{}", file.as_raw_fd())).ok()
}

#[cfg(target_os = "macos")]
fn opened_path(file: &fs::File) -> Option<PathBuf> {
    use std::os::fd::AsRawFd;
    use std::os::unix::ffi::OsStrExt;
    let mut buffer = vec![0u8; libc::PATH_MAX as usize];
    // SAFETY: F_GETPATH writes a NUL-terminated path of at most PATH_MAX
    // bytes into the buffer, which is that long.
    let result = unsafe { libc::fcntl(file.as_raw_fd(), libc::F_GETPATH, buffer.as_mut_ptr()) };
    if result == -1 {
        return None;
    }
    let end = buffer.iter().position(|byte| *byte == 0)?;
    Some(PathBuf::from(std::ffi::OsStr::from_bytes(&buffer[..end])))
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
fn opened_path(_file: &fs::File) -> Option<PathBuf> {
    None
}
