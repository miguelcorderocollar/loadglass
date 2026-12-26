//! Loadglass desktop app (GPUI). Links `inventory-core` in-process for
//! the inventory and runs manage actions through the
//! `loadglass` CLI (dry run first).
//!
//! See `--help` and apps/desktop/README.md.

mod app;
mod automations;
mod dedupe;
mod effective;
#[cfg(test)]
mod fixture;
mod i18n;
mod input;
mod logos;
mod manage;
mod model;
mod reader;
mod runner;
mod scan;
mod settings;
mod theme;
mod updates;
mod version;
mod zoom;

use app::{InventoryApp, Open, Options};
use gpui::{
    App, Application, Bounds, TitlebarOptions, WindowBounds, WindowOptions, prelude::*, px, size,
};
use model::{Kind, Owner};
use std::time::Instant;

const HELP: &str = "\
loadglass-desktop [options]

  --kind skill|mcp|plugin|automation|catalog|issue
                                           kind tab to open on
  --owner yours|account|plugins|builtin|distro|other|inactive|all
                                           owner tab to open on
  --client ID                              filter to one client (e.g. codex)
  --search TEXT                            start with this search
  --select ID_OR_NAME                      select this record after the scan
  --zoom FACTOR                            zoom, 0.6–2.0 (e.g. 1.3)
  --lang CODE                              UI language (en, de, es, fr, it, ja, ko, pt-BR, zh-CN)
  --theme ID                               theme for this run, not saved (auto, light,
                                           dark, porthole, paper, contrast, terminal)
  --open settings|install|add-mcp|update|remove|toggle|link|unlink|check|update-all|read|switch:CLIENT
                                           open a sheet or the reader, or start a manage
                                           action (dry run only) after the scan
  --prefill TEXT                           first field of the install/add-MCP form
  --cli PATH                               loadglass for manage
                                           (default: LOADGLASS_CLI, the bundled CLI
                                           on macOS, or loadglass on PATH)
  --settings                               same as --open settings
  --show-hidden                            ignore hidden agents (Settings > Agents shown)
  --home PATH                              scan this home instead of $HOME (like `loadglass scan --home`)
  --workspace PATH                         include this project; repeatable (like `loadglass scan --workspace`)
  --welcome                                show the first-run welcome (again)
  --welcome-step N                         open the welcome on step N (1-3), for captures
  --no-welcome                             do not show the welcome at launch
  --timing                                 print startup timings to stderr
  -h, --help                               this help";

/// `--show-hidden`: ignore the hidden-agents preference for this run.
static SHOW_HIDDEN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub(crate) fn show_hidden() -> bool {
    SHOW_HIDDEN.load(std::sync::atomic::Ordering::Relaxed)
}

/// A non-empty environment variable, falling back to its pre-rename name
/// (ADR-020: the `SKILLS_MCP_*` names keep working for one release).
pub(crate) fn env_compat(name: &str, legacy: &str) -> Option<String> {
    [name, legacy]
        .into_iter()
        .find_map(|key| std::env::var(key).ok().filter(|v| !v.is_empty()))
}

/// Prefer the macOS bundle's helper, then look for the current or legacy CLI on PATH.
fn default_cli() -> String {
    #[cfg(target_os = "macos")]
    if let Some(helper) = std::env::current_exe()
        .ok()
        .and_then(|exe| {
            let macos = exe.parent()?;
            let contents = macos.parent()?;
            macos
                .ends_with("Contents/MacOS")
                .then(|| contents.join("Helpers/loadglass"))
        })
        .filter(|helper| helper.is_file())
    {
        return helper.to_string_lossy().into_owned();
    }

    const NAMES: [&str; 2] = ["loadglass", "skills-mcp-visualizer"];
    let dirs: Vec<std::path::PathBuf> = std::env::var_os("PATH")
        .map(|path| std::env::split_paths(&path).collect())
        .unwrap_or_default();
    NAMES
        .into_iter()
        .find(|name| dirs.iter().any(|dir| dir.join(name).is_file()))
        .unwrap_or(NAMES[0])
        .to_owned()
}

fn parse_args() -> Result<Options, String> {
    let mut options = Options {
        kind: None,
        owner: None,
        client: None,
        search: None,
        select: None,
        zoom: None,
        open: None,
        prefill: None,
        cli: env_compat("LOADGLASS_CLI", "SKILLS_MCP_CLI").unwrap_or_else(default_cli),
        language: None,
        theme: None,
        welcome: None,
        no_welcome: false,
        timing: false,
        process_start: Instant::now(),
    };
    let mut args = std::env::args().skip(1);
    let mut target = scan::Target::default();
    let value = |flag: &str, args: &mut std::iter::Skip<std::env::Args>| {
        args.next().ok_or_else(|| format!("{flag} needs a value"))
    };
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--kind" => {
                let v = value("--kind", &mut args)?;
                options.kind = Some(Kind::parse(&v).ok_or(format!("unknown --kind {v:?}"))?);
            }
            "--owner" => {
                let v = value("--owner", &mut args)?;
                options.owner = Some(Owner::parse(&v).ok_or(format!("unknown --owner {v:?}"))?);
            }
            "--client" => options.client = Some(value("--client", &mut args)?),
            "--search" => options.search = Some(value("--search", &mut args)?),
            "--select" => options.select = Some(value("--select", &mut args)?),
            "--zoom" => {
                let v = value("--zoom", &mut args)?;
                let z: f32 = v
                    .parse()
                    .map_err(|_| format!("--zoom wants a number, got {v:?}"))?;
                options.zoom = Some(zoom::clamp(z));
            }
            "--lang" => options.language = Some(value("--lang", &mut args)?),
            "--theme" => {
                let raw = value("--theme", &mut args)?;
                options.theme = Some(
                    theme::ThemeId::parse(&raw)
                        .ok_or_else(|| format!("unknown --theme {raw:?}"))?,
                );
            }
            "--open" => {
                let v = value("--open", &mut args)?;
                options.open = Some(Open::parse(&v).ok_or(format!("unknown --open {v:?}"))?);
            }
            "--settings" => options.open = Some(Open::Settings),
            "--welcome" => options.welcome = Some(options.welcome.unwrap_or(1)),
            "--welcome-step" => {
                let v = value("--welcome-step", &mut args)?;
                let step: usize = v
                    .parse()
                    .ok()
                    .filter(|n| (1..=3).contains(n))
                    .ok_or(format!("--welcome-step wants 1, 2 or 3, got {v:?}"))?;
                options.welcome = Some(step);
            }
            "--no-welcome" => options.no_welcome = true,
            "--prefill" => options.prefill = Some(value("--prefill", &mut args)?),
            "--cli" => options.cli = value("--cli", &mut args)?,
            "--timing" => options.timing = true,
            "--home" => target.home = Some(value("--home", &mut args)?.into()),
            "--workspace" => target
                .workspaces
                .push(value("--workspace", &mut args)?.into()),
            "--show-hidden" => SHOW_HIDDEN.store(true, std::sync::atomic::Ordering::Relaxed),
            "-h" | "--help" => {
                println!("{HELP}");
                std::process::exit(0);
            }
            other => return Err(format!("unknown argument {other}")),
        }
    }
    scan::set_target(target);
    if env_compat("LOADGLASS_DESKTOP_TIMING", "SKILLS_MCP_DESKTOP_TIMING").is_some() {
        options.timing = true;
    }
    Ok(options)
}

fn main() {
    let options = match parse_args() {
        Ok(options) => options,
        Err(message) => {
            eprintln!("loadglass-desktop: {message} (see --help)");
            std::process::exit(2);
        }
    };
    Application::new()
        .with_assets(logos::Assets)
        .run(move |cx: &mut App| {
            input::bind_keys(cx);
            // Inter and IBM Plex Sans (OFL), so the themes look the same on
            // every system. A failure only means the system fallback font.
            if let Err(error) = cx.text_system().add_fonts(theme::bundled_fonts()) {
                eprintln!("loadglass-desktop: could not load the bundled fonts: {error}");
            }
            let bounds = Bounds::centered(None, size(px(1280.), px(860.)), cx);
            let window = cx.open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    titlebar: Some(TitlebarOptions {
                        title: Some("Loadglass".into()),
                        ..Default::default()
                    }),
                    app_id: Some("loadglass-desktop".into()),
                    window_min_size: Some(size(px(720.), px(480.))),
                    ..Default::default()
                },
                |window, cx| cx.new(|cx| InventoryApp::new(options, window, cx)),
            );
            if let Err(error) = window {
                eprintln!("loadglass-desktop: could not open a window: {error}");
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
