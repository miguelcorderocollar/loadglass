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

/// One-color UI icons for GPUI's `svg` element, which tints them with the
/// text color: `svg().path(logos::SEARCH)`.
pub const SEARCH: &str = "icons/search.svg";
pub const CLOCK: &str = "icons/clock.svg";
pub const CLOSE: &str = "icons/close.svg";
pub const SPINNER: &str = "icons/spinner.svg";
/// A plugin's skills (count badges, the contents list).
pub const SKILL: &str = "icons/skill.svg";
/// A plugin's MCP servers.
pub const MCP: &str = "icons/mcp.svg";
pub const CHEVRON: &str = "icons/chevron.svg";

fn icon(path: &str) -> Option<&'static [u8]> {
    Some(match path {
        SEARCH => include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/assets/icons/search.svg"
        )),
        CLOCK => include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/assets/icons/clock.svg"
        )),
        CLOSE => include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/assets/icons/close.svg"
        )),
        SPINNER => include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/assets/icons/spinner.svg"
        )),
        SKILL => include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/assets/icons/skill.svg"
        )),
        MCP => include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/assets/icons/mcp.svg")),
        CHEVRON => include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/assets/icons/chevron.svg"
        )),
        _ => return None,
    })
}

/// The porthole mark (a copy of `site/assets/loadglass.svg`).
pub fn brand() -> ImageSource {
    ImageSource::Resource(Resource::Embedded(BRAND.into()))
}

/// The SVG of a logo key (`logo` in the shared agent list,
/// `inventory_core::AGENTS`).
fn bytes_for(logo: &str) -> Option<&'static [u8]> {
    Some(match logo {
        "amp" => logo!("amp.svg"),
        "antigravity" => logo!("antigravity.svg"),
        "claude" => logo!("claude.svg"),
        "claude-desktop" => logo!("claude-desktop.svg"),
        "cline" => logo!("cline.svg"),
        "codex" => logo!("codex.svg"),
        "copilot" => logo!("copilot.svg"),
        "crush" => logo!("crush.svg"),
        "cursor" => logo!("cursor.svg"),
        "factory" => logo!("factory.svg"),
        "gemini" => logo!("gemini.svg"),
        "grok" => logo!("grok.svg"),
        "junie" => logo!("junie.svg"),
        "kilo-code" => logo!("kilo-code.svg"),
        "kiro" => logo!("kiro.svg"),
        "microsoft-copilot" => logo!("microsoft-copilot.svg"),
        "opencode" => logo!("opencode.svg"),
        "pi" => logo!("pi.svg"),
        "qwen" => logo!("qwen.svg"),
        "roo-code" => logo!("roo-code.svg"),
        "vscode" => logo!("vscode.svg"),
        "windsurf" => logo!("windsurf.svg"),
        "xai" => logo!("xai.svg"),
        "zed" => logo!("zed.svg"),
        _ => return None,
    })
}

/// The logo key of a client id.
fn logo_of(client: &str) -> Option<&'static str> {
    inventory_core::agent_for_name(client).map(|agent| agent.logo)
}

/// Served with their white ink recolored for light themes.
const INK_PREFIX: &str = "clients-ink/";
/// Ink for logos drawn in white for dark backgrounds.
const INK: &str = "#24283a";

/// Logos (by key) drawn only in white or near-white, invisible on a light
/// theme.
fn white_ink(logo: &str) -> bool {
    matches!(
        logo,
        "codex"
            | "copilot"
            | "cursor"
            | "pi"
            | "zed"
            | "windsurf"
            | "grok"
            | "xai"
            | "qwen"
            | "kilo-code"
            | "cline"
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
    let logo = logo_of(client)?;
    bytes_for(logo)?;
    let prefix = if light_background && white_ink(logo) {
        INK_PREFIX
    } else {
        PREFIX
    };
    Some(ImageSource::Resource(Resource::Embedded(
        format!("{prefix}{logo}.svg").into(),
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
        if let Some(bytes) = icon(path) {
            return Ok(Some(Cow::Borrowed(bytes)));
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
            let logo = logo_of(client).expect(client);
            assert!(white_ink(logo), "{client}");
            let svg = String::from_utf8(ink(bytes_for(logo).expect(client))).unwrap();
            assert!(svg.contains(INK), "{client} kept no ink");
            for white in WHITE_FILLS {
                assert!(!svg.contains(white), "{client} still has {white}");
            }
        }
        // Claude Desktop carries a monitor badge so it reads apart from Claude Code.
        assert_ne!(bytes_for("claude"), bytes_for("claude-desktop"));
        // Colored logos keep their own colors.
        assert!(!white_ink("claude") && !white_ink("vscode") && !white_ink("opencode"));
        // Every agent in the shared list has its logo here.
        for agent in inventory_core::AGENTS {
            assert!(bytes_for(agent.logo).is_some(), "{} has no logo", agent.id);
        }
        // Crush is pink on any theme; Amp and Roo Code are served.
        assert!(!white_ink("crush"));
        for client in ["crush", "amp", "roo-code"] {
            assert!(source(client, false).is_some(), "{client} has no logo");
        }
        // The UI icons are served.
        for path in [SEARCH, CLOCK, CLOSE, SPINNER] {
            assert!(Assets.load(path).unwrap().is_some(), "{path}");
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
