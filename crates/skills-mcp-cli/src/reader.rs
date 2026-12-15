//! `loadglass files` and `loadglass read`: the skill reader for people and
//! for the Omarchy panel. Everything that touches the skill's files lives in
//! `inventory_core::reader`; this module only selects the skill and prints.

use crate::args::{FilesArgs, ReadArgs, SkillSelection};
use crate::human::{Style, load, out, scan_home};
use inventory_core::reader::{
    EntryKind, FileContent, FileTree, ReadOptions, SkillFile, SkillFolder, TextBody, TokenClass,
};
use serde::Serialize;
use std::io::Write;
use std::path::Path;

/// An error object on stdout (same shape as `show --json`), then exit 1.
#[derive(Serialize)]
struct JsonError<'a> {
    error: ErrorBody<'a>,
}

#[derive(Serialize)]
struct ErrorBody<'a> {
    code: &'a str,
    message: String,
    skill: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    path: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    target: Option<String>,
}

struct Failure {
    code: &'static str,
    message: String,
    path: Option<String>,
    target: Option<String>,
}

impl From<inventory_core::reader::ReaderError> for Failure {
    fn from(error: inventory_core::reader::ReaderError) -> Self {
        let value = serde_json::to_value(&error).unwrap_or_default();
        let text = |key: &str| value.get(key).and_then(|v| v.as_str()).map(str::to_owned);
        Self {
            code: error.code(),
            message: error.to_string(),
            path: text("path"),
            target: text("target"),
        }
    }
}

fn fail(json: bool, skill: &str, failure: Failure) -> Result<(), String> {
    if json {
        print_json(&JsonError {
            error: ErrorBody {
                code: failure.code,
                message: failure.message.clone(),
                skill,
                path: failure.path,
                target: failure.target,
            },
        })?;
    }
    Err(failure.message)
}

fn print_json<T: Serialize>(value: &T) -> Result<(), String> {
    let text = serde_json::to_string_pretty(value).map_err(|e| e.to_string())?;
    out!("{text}");
    Ok(())
}

/// Scan (or read `--input`), pick the one skill, and open its real folder.
fn open(selection: &SkillSelection) -> Result<SkillFolder, Failure> {
    let snapshot = load(
        selection.input.as_deref(),
        &selection.common,
        &selection.controls,
        selection.progress,
        &[],
        false,
    )
    .map_err(|message| Failure {
        code: "scan-failed",
        message,
        path: None,
        target: None,
    })?;
    let folder =
        crate::manage::skill_folder(&snapshot, &selection.skill, selection.from.as_deref())
            .map_err(|error| Failure {
                code: error.code,
                message: error.message,
                path: None,
                target: None,
            })?;
    let home = scan_home(&selection.common, &snapshot);
    let home = (!home.is_empty()).then(|| Path::new(&home).to_path_buf());
    Ok(SkillFolder::open_with_home(&folder, home.as_deref())?)
}

#[derive(Serialize)]
struct FilesOutput<'a> {
    skill: &'a str,
    #[serde(flatten)]
    tree: &'a FileTree,
}

pub(crate) fn run_files(args: FilesArgs) -> Result<(), String> {
    let skill = args.selection.skill.as_str();
    let tree = match open(&args.selection).and_then(|folder| Ok(folder.list_files()?)) {
        Ok(tree) => tree,
        Err(failure) => return fail(args.json, skill, failure),
    };
    if args.json {
        return print_json(&FilesOutput { skill, tree: &tree });
    }
    let style = Style::detect();
    out!("{}  {}", style.bold(skill), style.dim(&tree.root));
    for entry in &tree.entries {
        let indent = "  ".repeat(entry.depth + 1);
        let line = match &entry.kind {
            EntryKind::File { size } => {
                format!("{indent}{}  {}", entry.name, style.dim(&human_size(*size)))
            }
            EntryKind::Folder {
                depth_limited,
                error,
            } => {
                let note = match (error, depth_limited) {
                    (Some(error), _) => format!("  {}", style.warn(&format!("({error})"))),
                    (None, true) => format!(
                        "  {}",
                        style.dim(&format!(
                            "(deeper than {} levels, not listed)",
                            tree.max_depth
                        ))
                    ),
                    (None, false) => String::new(),
                };
                format!(
                    "{indent}{}{note}",
                    style.accent(&format!("{}/", entry.name))
                )
            }
            EntryKind::Link { target, inside } => {
                let note = if *inside {
                    style.dim("(link)")
                } else {
                    style.warn("(outside the skill folder, not followed)")
                };
                format!("{indent}{} -> {target}  {note}", entry.name)
            }
            EntryKind::Collapsed {
                count,
                count_capped,
            } => {
                let plus = if *count_capped { "+" } else { "" };
                format!(
                    "{indent}{}  {}",
                    style.accent(&format!("{}/", entry.name)),
                    style.dim(&format!("({count}{plus} entries, not listed)"))
                )
            }
        };
        out!("{line}");
    }
    if tree.truncated {
        out!(
            "{}",
            style.warn(&format!(
                "Stopped after {} entries; the folder holds more.",
                tree.max_entries
            ))
        );
    }
    Ok(())
}

#[derive(Serialize)]
struct ReadOutput<'a> {
    skill: &'a str,
    #[serde(flatten)]
    file: &'a SkillFile,
}

pub(crate) fn run_read(args: ReadArgs) -> Result<(), String> {
    let skill = args.selection.skill.as_str();
    let options = ReadOptions {
        reveal_secrets: args.reveal,
        highlight: !args.no_highlight,
    };
    let file = match open(&args.selection).and_then(|folder| Ok(folder.read(&args.path, &options)?))
    {
        Ok(file) => file,
        Err(failure) => return fail(args.json, skill, failure),
    };
    if args.json {
        return print_json(&ReadOutput { skill, file: &file });
    }
    let style = Style::detect();
    match &file.content {
        FileContent::Markdown { text, .. }
        | FileContent::Code { text, .. }
        | FileContent::Text { text } => print_text(&style, text, file.size),
        FileContent::Image {
            format,
            width,
            height,
            file: real,
        } => {
            let size = match (width, height) {
                (Some(w), Some(h)) => format!(", {w}×{h}"),
                _ => String::new(),
            };
            out!(
                "{}: {format} image{size}, {}",
                file.path,
                human_size(file.size)
            );
            out!("{}", style.dim(real));
        }
        FileContent::Binary { mime } => out!(
            "{}: binary ({mime}), {}; no preview",
            file.path,
            human_size(file.size)
        ),
        FileContent::TooLarge { mime, limit } => out!(
            "{}: {} ({mime}) is over the {} limit; not opened",
            file.path,
            human_size(file.size),
            human_size(*limit)
        ),
    }
    Ok(())
}

fn print_text(style: &Style, body: &TextBody, size: u64) {
    for line in &body.lines {
        let mut rendered = String::new();
        for span in &line.spans {
            let text = body.span_text(span);
            let code = if span.secret && !body.secrets_revealed {
                Some("2")
            } else {
                span.class.and_then(ansi)
            };
            match code {
                Some(code) => rendered.push_str(&style.paint(code, text)),
                None => rendered.push_str(text),
            }
        }
        out!("{rendered}");
    }
    if body.truncated {
        eprintln!(
            "loadglass: showing the first {} of {}; the rest is not read",
            human_size(body.text.len() as u64),
            human_size(size)
        );
    }
    if body.secret_count > 0 && !body.secrets_revealed {
        eprintln!(
            "loadglass: {} literal secret{} masked with `*`; add --reveal to show {}",
            body.secret_count,
            if body.secret_count == 1 { "" } else { "s" },
            if body.secret_count == 1 { "it" } else { "them" }
        );
    }
}

/// Terminal colours for token classes (only on a colour terminal).
fn ansi(class: TokenClass) -> Option<&'static str> {
    Some(match class {
        TokenClass::Keyword => "35",
        TokenClass::String => "32",
        TokenClass::Comment => "2",
        TokenClass::Number | TokenClass::Constant => "33",
        TokenClass::Function => "34",
        TokenClass::Type | TokenClass::Key => "36",
        TokenClass::Heading => "1;34",
        TokenClass::Link => "4;34",
        TokenClass::Emphasis => "3",
        TokenClass::Strong => "1",
        TokenClass::Code => "33",
        TokenClass::Operator | TokenClass::Punctuation => return None,
    })
}

fn human_size(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    let value = bytes as f64;
    if value < KB {
        format!("{bytes} B")
    } else if value < KB * KB {
        format!("{:.1} KB", value / KB)
    } else {
        format!("{:.1} MB", value / (KB * KB))
    }
}
