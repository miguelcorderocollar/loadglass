//! Skills & MCP desktop app (GPUI). Links `inventory-core` in-process and
//! shows the same read-only inventory as the Omarchy plugin.
//!
//! Usage: `skills-mcp-desktop [--kind skill|mcp|plugin|catalog|issue]
//!         [--owner yours|plugins|builtin|distro|inactive|all] [--timing]`

mod app;
mod logos;
mod model;
mod scan;
mod theme;

use app::{InventoryApp, Options};
use gpui::{
    App, Application, Bounds, TitlebarOptions, WindowBounds, WindowOptions, prelude::*, px, size,
};
use model::{Kind, Owner};
use std::time::Instant;

fn parse_args() -> Result<Options, String> {
    let mut options = Options {
        kind: Kind::Skill,
        owner: Owner::Mine,
        timing: false,
        process_start: Instant::now(),
    };
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--kind" => {
                options.kind = match args.next().as_deref() {
                    Some("skill" | "skills") => Kind::Skill,
                    Some("mcp") => Kind::Mcp,
                    Some("plugin" | "plugins") => Kind::Plugin,
                    Some("catalog" | "catalogs" | "marketplace") => Kind::Catalog,
                    Some("issue" | "issues" | "diagnostic") => Kind::Issue,
                    other => return Err(format!("unknown --kind {other:?}")),
                }
            }
            "--owner" => {
                options.owner = match args.next().as_deref() {
                    Some("yours" | "mine") => Owner::Mine,
                    Some("plugins" | "plugin") => Owner::Plugin,
                    Some("builtin" | "harness") => Owner::Harness,
                    Some("distro") => Owner::Distro,
                    Some("other" | "unknown") => Owner::Unknown,
                    Some("inactive") => Owner::Inactive,
                    Some("all") => Owner::All,
                    other => return Err(format!("unknown --owner {other:?}")),
                }
            }
            "--timing" => options.timing = true,
            "-h" | "--help" => {
                println!(
                    "skills-mcp-desktop [--kind skill|mcp|plugin|catalog|issue] \
                     [--owner yours|plugins|builtin|distro|inactive|all] [--timing]"
                );
                std::process::exit(0);
            }
            other => return Err(format!("unknown argument {other}")),
        }
    }
    if std::env::var_os("SKILLS_MCP_DESKTOP_TIMING").is_some() {
        options.timing = true;
    }
    Ok(options)
}

fn main() {
    let options = match parse_args() {
        Ok(options) => options,
        Err(message) => {
            eprintln!("skills-mcp-desktop: {message} (see --help)");
            std::process::exit(2);
        }
    };
    Application::new()
        .with_assets(logos::Assets)
        .run(move |cx: &mut App| {
            let bounds = Bounds::centered(None, size(px(1280.), px(860.)), cx);
            let window = cx.open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    titlebar: Some(TitlebarOptions {
                        title: Some("Skills & MCP".into()),
                        ..Default::default()
                    }),
                    app_id: Some("skills-mcp-desktop".into()),
                    window_min_size: Some(size(px(720.), px(480.))),
                    ..Default::default()
                },
                |window, cx| cx.new(|cx| InventoryApp::new(options, window, cx)),
            );
            if let Err(error) = window {
                eprintln!("skills-mcp-desktop: could not open a window: {error}");
                cx.quit();
                return;
            }
            cx.on_window_closed(|cx| {
                if cx.windows().is_empty() {
                    cx.quit();
                }
            })
            .detach();
            cx.activate(true);
        });
}
