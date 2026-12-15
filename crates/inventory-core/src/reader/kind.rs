//! Decide what a file is and build its typed content.

use super::{
    FileContent, FrontmatterBlock, Line, MAX_FILE_BYTES, MAX_TEXT_BYTES, ReadOptions, Span,
    TextBody, TokenClass, read_prefix,
};
use std::io;
use std::ops::Range;
use std::path::Path;

const IMAGE_FORMATS: [(&str, &str); 9] = [
    ("png", "png"),
    ("jpg", "jpeg"),
    ("jpeg", "jpeg"),
    ("gif", "gif"),
    ("webp", "webp"),
    ("bmp", "bmp"),
    ("ico", "ico"),
    ("svg", "svg"),
    ("svgz", "svg"),
];

/// Known binary formats by extension (no previews: fonts, PDFs, archives),
/// and the MIME type for everything else that turns out not to be text.
const MIME_TYPES: [(&str, &str); 26] = [
    ("ttf", "font/ttf"),
    ("otf", "font/otf"),
    ("woff", "font/woff"),
    ("woff2", "font/woff2"),
    ("pdf", "application/pdf"),
    ("zip", "application/zip"),
    ("gz", "application/gzip"),
    ("tgz", "application/gzip"),
    ("tar", "application/x-tar"),
    ("xz", "application/x-xz"),
    ("zst", "application/zstd"),
    ("7z", "application/x-7z-compressed"),
    ("wasm", "application/wasm"),
    ("so", "application/x-sharedlib"),
    ("dylib", "application/x-mach-binary"),
    ("dll", "application/vnd.microsoft.portable-executable"),
    ("exe", "application/vnd.microsoft.portable-executable"),
    ("mp3", "audio/mpeg"),
    ("wav", "audio/wav"),
    ("ogg", "audio/ogg"),
    ("mp4", "video/mp4"),
    ("webm", "video/webm"),
    ("mov", "video/quicktime"),
    (
        "docx",
        "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
    ),
    (
        "xlsx",
        "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
    ),
    ("pyc", "application/x-python-code"),
];

fn extension(file_name: &str) -> String {
    file_name
        .rsplit_once('.')
        .map(|(_, extension)| extension.to_ascii_lowercase())
        .unwrap_or_default()
}

fn mime_for(extension: &str) -> &'static str {
    if let Some((_, format)) = IMAGE_FORMATS.iter().find(|(ext, _)| *ext == extension) {
        return match *format {
            "png" => "image/png",
            "jpeg" => "image/jpeg",
            "gif" => "image/gif",
            "webp" => "image/webp",
            "bmp" => "image/bmp",
            "ico" => "image/vnd.microsoft.icon",
            _ => "image/svg+xml",
        };
    }
    MIME_TYPES
        .iter()
        .find(|(ext, _)| *ext == extension)
        .map_or("application/octet-stream", |(_, mime)| mime)
}

fn is_markdown(extension: &str) -> bool {
    matches!(extension, "md" | "markdown" | "mdx" | "mdown" | "mkd")
}

pub(super) fn read_content(
    file: &mut std::fs::File,
    path: &Path,
    file_name: &str,
    size: u64,
    options: &ReadOptions,
) -> io::Result<FileContent> {
    let extension = extension(file_name);
    if size > MAX_FILE_BYTES {
        return Ok(FileContent::TooLarge {
            mime: mime_for(&extension).into(),
            limit: MAX_FILE_BYTES,
        });
    }
    if let Some((_, format)) = IMAGE_FORMATS.iter().find(|(ext, _)| *ext == extension) {
        let (width, height) = if *format == "svg" {
            svg_size(&read_prefix(file, 64 * 1024)?)
        } else {
            imagesize::reader_size(std::io::BufReader::new(&mut *file))
                .ok()
                .and_then(|size| {
                    Some((
                        u32::try_from(size.width).ok()?,
                        u32::try_from(size.height).ok()?,
                    ))
                })
                .map_or((None, None), |(w, h)| (Some(w), Some(h)))
        };
        return Ok(FileContent::Image {
            format: (*format).into(),
            width,
            height,
            file: path.display().to_string(),
        });
    }
    if MIME_TYPES.iter().any(|(ext, _)| *ext == extension) {
        return Ok(FileContent::Binary {
            mime: mime_for(&extension).into(),
        });
    }
    let data = read_prefix(file, MAX_TEXT_BYTES)?;
    // `size` is the opened handle's length; a file that grows during the read
    // is still cut at the cap, and reports the length it had when opened.
    let truncated = size > MAX_TEXT_BYTES;
    let Some(text) = decode_text(data, truncated) else {
        return Ok(FileContent::Binary {
            mime: mime_for(&extension).into(),
        });
    };
    let markdown = is_markdown(&extension);
    let language = if markdown {
        None
    } else {
        language(file_name, &text)
    };
    let secrets = crate::secrets::secret_spans(&text);
    let text = if options.reveal_secrets {
        text
    } else {
        mask(text, &secrets)
    };
    // Parsed from the masked text, so a secret in a field stays masked.
    let frontmatter = markdown.then(|| frontmatter_block(&text)).flatten();
    let tokens = if !options.highlight {
        None
    } else if markdown {
        markdown_tokens(
            &text,
            frontmatter.as_ref().map_or(0, |block| block.body_start),
        )
    } else if language.is_some() {
        tokens(&text, file_name)
    } else {
        None
    };
    let body = TextBody {
        lines: split_lines(&text, tokens.as_deref().unwrap_or_default(), &secrets),
        highlighted: tokens.is_some(),
        secret_count: secrets.len(),
        secrets_revealed: options.reveal_secrets,
        truncated,
        text,
    };
    Ok(if markdown {
        FileContent::Markdown {
            frontmatter,
            text: body,
        }
    } else if let Some(language) = language {
        FileContent::Code {
            language,
            text: body,
        }
    } else {
        FileContent::Text { text: body }
    })
}

#[cfg(feature = "highlight")]
fn language(file_name: &str, text: &str) -> Option<String> {
    super::highlight::language_name(file_name, text.lines().next().unwrap_or_default())
}

#[cfg(not(feature = "highlight"))]
fn language(_file_name: &str, _text: &str) -> Option<String> {
    None
}

/// UTF-8 text without NUL bytes, or `None` for binary. A truncated read may
/// end inside a character: that tail is dropped, then the text is cut back to
/// its last line break so no half line is shown.
fn decode_text(mut data: Vec<u8>, truncated: bool) -> Option<String> {
    if data.contains(&0) {
        return None;
    }
    if truncated {
        match std::str::from_utf8(&data) {
            Ok(_) => {}
            Err(error) if error.error_len().is_none() => data.truncate(error.valid_up_to()),
            Err(_) => return None,
        }
        if let Some(last) = data.iter().rposition(|byte| *byte == b'\n') {
            data.truncate(last + 1);
        }
    }
    let mut text = String::from_utf8(data).ok()?;
    if text.starts_with('\u{feff}') {
        text.replace_range(..3, "");
    }
    Some(text)
}

fn frontmatter_block(text: &str) -> Option<FrontmatterBlock> {
    let parsed = crate::frontmatter::parse_frontmatter(text);
    if parsed.body_start == 0 && parsed.problem.is_none() {
        return None;
    }
    let body_start = parsed.body_start;
    Some(FrontmatterBlock {
        body_line: text[..body_start.min(text.len())].matches('\n').count(),
        fields: parsed.values,
        problem: parsed.problem,
        body_start,
    })
}

/// Fill secret spans with `*`: same byte length, all ASCII, so every other
/// offset stays valid.
fn mask(text: String, secrets: &[Range<usize>]) -> String {
    if secrets.is_empty() {
        return text;
    }
    let mut bytes = text.into_bytes();
    for span in secrets {
        bytes[span.clone()].fill(b'*');
    }
    String::from_utf8(bytes).expect("masking keeps UTF-8 valid")
}

/// The frontmatter block as YAML (its `---` lines as punctuation), the rest
/// as Markdown.
#[cfg(feature = "highlight")]
fn markdown_tokens(text: &str, body_start: usize) -> Option<Vec<(Range<usize>, TokenClass)>> {
    let mut tokens = Vec::new();
    if body_start > 0 {
        let block = &text[..body_start];
        let open = block.find('\n').map_or(block.len(), |end| end + 1);
        let close = block[..block.len().saturating_sub(1)]
            .rfind('\n')
            .map_or(open, |start| start + 1)
            .max(open);
        let fence = |range: Range<usize>| {
            let line = &text[range.clone()];
            range.start..range.start + line.trim_end().len()
        };
        tokens.push((fence(0..open), TokenClass::Punctuation));
        if let Some(yaml) = super::highlight::highlight_as(&text[open..close], "YAML") {
            tokens.extend(
                yaml.into_iter()
                    .map(|(range, class)| (range.start + open..range.end + open, class)),
            );
        }
        tokens.push((fence(close..body_start), TokenClass::Punctuation));
    }
    let body = super::highlight::highlight_as(&text[body_start..], "Markdown")?;
    tokens.extend(
        body.into_iter()
            .map(|(range, class)| (range.start + body_start..range.end + body_start, class)),
    );
    Some(tokens)
}

#[cfg(not(feature = "highlight"))]
fn markdown_tokens(_text: &str, _body_start: usize) -> Option<Vec<(Range<usize>, TokenClass)>> {
    None
}

#[cfg(feature = "highlight")]
fn tokens(text: &str, file_name: &str) -> Option<Vec<(Range<usize>, TokenClass)>> {
    super::highlight::highlight(text, file_name)
}

#[cfg(not(feature = "highlight"))]
fn tokens(_text: &str, _file_name: &str) -> Option<Vec<(Range<usize>, TokenClass)>> {
    None
}

/// Lines (without `\n` or `\r\n`) covered exactly by spans: cut at every
/// token and secret boundary.
fn split_lines(
    text: &str,
    tokens: &[(Range<usize>, TokenClass)],
    secrets: &[Range<usize>],
) -> Vec<Line> {
    let mut lines = Vec::new();
    let mut token_index = 0;
    let mut secret_index = 0;
    let mut offset = 0;
    let mut pieces = text.split('\n').peekable();
    while let Some(raw) = pieces.next() {
        // A trailing newline does not start another line.
        if raw.is_empty() && pieces.peek().is_none() && offset > 0 {
            break;
        }
        let start = offset;
        let end = start + raw.trim_end_matches('\r').len();
        offset += raw.len() + 1;
        let mut cuts = vec![start, end];
        while token_index < tokens.len() && tokens[token_index].0.end <= start {
            token_index += 1;
        }
        while secret_index < secrets.len() && secrets[secret_index].end <= start {
            secret_index += 1;
        }
        let line_tokens: Vec<&(Range<usize>, TokenClass)> = tokens[token_index..]
            .iter()
            .take_while(|(range, _)| range.start < end)
            .collect();
        let line_secrets: Vec<&Range<usize>> = secrets[secret_index..]
            .iter()
            .take_while(|range| range.start < end)
            .collect();
        for (range, _) in &line_tokens {
            cuts.push(range.start.clamp(start, end));
            cuts.push(range.end.clamp(start, end));
        }
        for range in &line_secrets {
            cuts.push(range.start.clamp(start, end));
            cuts.push(range.end.clamp(start, end));
        }
        cuts.sort_unstable();
        cuts.dedup();
        let mut spans: Vec<Span> = Vec::new();
        for pair in cuts.windows(2) {
            let range = pair[0]..pair[1];
            let class = line_tokens
                .iter()
                .find(|(token, _)| token.start <= range.start && range.end <= token.end)
                .map(|(_, class)| *class);
            let secret = line_secrets
                .iter()
                .any(|secret| secret.start <= range.start && range.end <= secret.end);
            match spans.last_mut() {
                Some(last) if last.class == class && last.secret == secret => {
                    last.range.end = range.end;
                }
                _ => spans.push(Span {
                    range,
                    class,
                    secret,
                }),
            }
        }
        lines.push(Line {
            range: start..end,
            spans,
        });
    }
    lines
}

/// `width`/`height` attributes on the root `<svg>`, else the `viewBox`.
fn svg_size(data: &[u8]) -> (Option<u32>, Option<u32>) {
    let text = String::from_utf8_lossy(data);
    let Some(start) = text.find("<svg") else {
        return (None, None);
    };
    let tag = &text[start..];
    let tag = &tag[..tag.find('>').unwrap_or(tag.len())];
    let attribute = |name: &str| -> Option<String> {
        let mut search = 0;
        while let Some(found) = tag[search..].find(name) {
            let at = search + found;
            search = at + name.len();
            let before = tag[..at].chars().last();
            if !before.is_some_and(char::is_whitespace) {
                continue;
            }
            let rest = tag[at + name.len()..]
                .trim_start()
                .strip_prefix('=')?
                .trim_start();
            let quote = rest.chars().next().filter(|c| matches!(c, '"' | '\''))?;
            let value = &rest[1..];
            return Some(value[..value.find(quote)?].to_owned());
        }
        None
    };
    let number = |value: &str| -> Option<u32> {
        let value = value.trim().trim_end_matches("px");
        let parsed: f64 = value.parse().ok()?;
        (parsed.is_finite() && parsed > 0.0 && parsed < f64::from(u32::MAX))
            .then(|| parsed.round() as u32)
    };
    let width = attribute("width").as_deref().and_then(number);
    let height = attribute("height").as_deref().and_then(number);
    if width.is_some() && height.is_some() {
        return (width, height);
    }
    let view_box: Vec<f64> = attribute("viewBox")
        .map(|value| {
            value
                .split(|c: char| c.is_whitespace() || c == ',')
                .filter(|part| !part.is_empty())
                .filter_map(|part| part.parse().ok())
                .collect()
        })
        .unwrap_or_default();
    match view_box.as_slice() {
        [_, _, w, h] => (
            width.or_else(|| number(&w.to_string())),
            height.or_else(|| number(&h.to_string())),
        ),
        _ => (width, height),
    }
}
