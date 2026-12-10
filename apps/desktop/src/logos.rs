//! Client logos: the Omarchy plugin's SVGs (`apps/omarchy/assets/clients`),
//! embedded at compile time and served through GPUI's `AssetSource`.
//!
//! They render in full color through the `img` element with an embedded
//! `Resource`. Two GPUI 0.2.2 traps avoided here: the `svg` element draws a
//! one-color mask, and `ImageSource::Image(Image::from_bytes(Svg, ..))`
//! skips the RGBA→BGRA swap (orange Claude logo comes out blue) and
//! rasterizes at 1× (blurry on HiDPI).

use anyhow::Result;
use gpui::{AssetSource, ImageSource, Resource, SharedString};
use std::borrow::Cow;

macro_rules! logo {
    ($file:literal) => {
        include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../omarchy/assets/clients/",
            $file
        ))
    };
}

const PREFIX: &str = "clients/";
const BRAND: &str = "brand/loadglass.svg";

/// The porthole mark (a copy of `site/assets/loadglass.svg`).
pub fn brand() -> ImageSource {
    ImageSource::Resource(Resource::Embedded(BRAND.into()))
}

/// Same mapping as `clientIcon` in `apps/omarchy/InventoryList.qml`.
fn bytes_for(client: &str) -> Option<&'static [u8]> {
    Some(match client {
        "copilot" => logo!("copilot.svg"),
        "cowork" => logo!("microsoft-copilot.svg"),
        "claude" => logo!("claude.svg"),
        "claude-desktop" => logo!("claude-desktop.svg"),
        "codex" => logo!("codex.svg"),
        "cursor" => logo!("cursor.svg"),
        "opencode" => logo!("opencode.svg"),
        "vscode" => logo!("vscode.svg"),
        "gemini-cli" => logo!("gemini.svg"),
        "pi" => logo!("pi.svg"),
        "windsurf" => logo!("windsurf.svg"),
        "grok-bot" => logo!("grok.svg"),
        "grok-build" => logo!("xai.svg"),
        "kiro-cli" => logo!("kiro.svg"),
        "zed" => logo!("zed.svg"),
        "cline-cli" => logo!("cline.svg"),
        "factory-droid" => logo!("factory.svg"),
        "qwen-code" => logo!("qwen.svg"),
        "junie" => logo!("junie.svg"),
        "kilo-code" => logo!("kilo-code.svg"),
        "antigravity" => logo!("antigravity.svg"),
        "crush" => logo!("crush.svg"),
        "amp" => logo!("amp.svg"),
        "roo-code" => logo!("roo-code.svg"),
        _ => return None,
    })
}

/// Served with their white ink recolored for light themes.
const INK_PREFIX: &str = "clients-ink/";
/// Ink for logos drawn in white for dark backgrounds.
const INK: &str = "#24283a";

/// Logos drawn only in white or near-white, invisible on a light theme.
fn white_ink(client: &str) -> bool {
    matches!(
        client,
        "codex"
            | "copilot"
            | "cursor"
            | "pi"
            | "zed"
            | "windsurf"
            | "grok-bot"
            | "grok-build"
            | "qwen-code"
            | "kilo-code"
            | "cline-cli"
            | "amp"
            | "roo-code"
    )
}

/// The white fills of the logos above, as they appear in the SVGs.
const WHITE_FILLS: [&str; 7] = [
    "\"#ffffff\"",
    "\"#fff\"",
    "\"white\"",
    "\"#f6f6f6\"",
    "\"#EDEDF0\"",
    "#edecec",
    "\"#FFFFFF\"",
];

fn ink(svg: &[u8]) -> Vec<u8> {
    let mut text = String::from_utf8_lossy(svg).into_owned();
    for white in WHITE_FILLS {
        let dark = if white.starts_with('"') {
            format!("\"{INK}\"")
        } else {
            INK.to_owned()
        };
        text = text.replace(white, &dark);
    }
    text.into_bytes()
}

/// The `img` source for a client's logo, or `None` when there is none.
/// On a light background, white-only logos are served in a dark ink.
pub fn source(client: &str, light_background: bool) -> Option<ImageSource> {
    bytes_for(client)?;
    let prefix = if light_background && white_ink(client) {
        INK_PREFIX
    } else {
        PREFIX
    };
    Some(ImageSource::Resource(Resource::Embedded(
        format!("{prefix}{client}.svg").into(),
    )))
}

pub struct Assets;

impl AssetSource for Assets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        if path == BRAND {
            return Ok(Some(Cow::Borrowed(include_bytes!(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/assets/loadglass.svg"
            )))));
        }
        if let Some(name) = path.strip_prefix(INK_PREFIX) {
            return Ok(name
                .strip_suffix(".svg")
                .and_then(bytes_for)
                .map(|svg| Cow::Owned(ink(svg))));
        }
        Ok(path
            .strip_prefix(PREFIX)
            .and_then(|name| name.strip_suffix(".svg"))
            .and_then(bytes_for)
            .map(Cow::Borrowed))
    }

    fn list(&self, _path: &str) -> Result<Vec<SharedString>> {
        Ok(Vec::new())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn white_logos_get_dark_ink() {
        for client in [
            "codex",
            "copilot",
            "cursor",
            "pi",
            "zed",
            "windsurf",
            "grok-bot",
            "grok-build",
            "qwen-code",
            "kilo-code",
            "cline-cli",
            "amp",
            "roo-code",
        ] {
            assert!(white_ink(client));
            let svg = String::from_utf8(ink(bytes_for(client).expect(client))).unwrap();
            assert!(svg.contains(INK), "{client} kept no ink");
            for white in WHITE_FILLS {
                assert!(!svg.contains(white), "{client} still has {white}");
            }
        }
        // Claude Desktop carries a monitor badge so it reads apart from Claude Code.
        assert_ne!(bytes_for("claude"), bytes_for("claude-desktop"));
        // Colored logos keep their own colors.
        assert!(!white_ink("claude") && !white_ink("vscode") && !white_ink("opencode"));
        // Crush is pink on any theme; Amp and Roo Code are served.
        assert!(!white_ink("crush"));
        for client in ["crush", "amp", "roo-code"] {
            assert!(source(client, false).is_some(), "{client} has no logo");
        }
        assert!(matches!(
            source("codex", true),
            Some(ImageSource::Resource(Resource::Embedded(p))) if p.starts_with(INK_PREFIX)
        ));
        assert!(matches!(
            source("codex", false),
            Some(ImageSource::Resource(Resource::Embedded(p))) if p.starts_with(PREFIX)
        ));
    }
}
