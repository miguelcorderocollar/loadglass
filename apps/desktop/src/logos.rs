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

/// Same mapping as `clientIcon` in `apps/omarchy/InventoryList.qml`.
fn bytes_for(client: &str) -> Option<&'static [u8]> {
    Some(match client {
        "copilot" => logo!("copilot.svg"),
        "cowork" => logo!("microsoft-copilot.svg"),
        "claude" | "claude-desktop" => logo!("claude.svg"),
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
        _ => return None,
    })
}

/// The `img` source for a client's logo, or `None` when there is none.
pub fn source(client: &str) -> Option<ImageSource> {
    bytes_for(client)?;
    Some(ImageSource::Resource(Resource::Embedded(
        format!("{PREFIX}{client}.svg").into(),
    )))
}

pub struct Assets;

impl AssetSource for Assets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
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
