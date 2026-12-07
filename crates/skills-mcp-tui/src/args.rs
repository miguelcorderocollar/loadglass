use crate::model::{Owner, Page};
use crate::theme::ThemeChoice;
use clap::{Parser, ValueEnum};
use std::path::PathBuf;

#[derive(Debug, Parser)]
#[command(
    name = "loadglass-tui",
    version,
    about = "Interactive terminal view of the Skills and MCP inventory"
)]
pub struct Args {
    /// Explicit path to the loadglass executable. Default: `loadglass` on
    /// PATH, else the pre-rename `skills-mcp-visualizer`.
    #[arg(long, value_name = "PATH")]
    pub cli: Option<String>,
    /// Load a saved v3 snapshot through the CLI query contract.
    #[arg(long, value_name = "PATH")]
    pub input: Option<PathBuf>,
    /// Open on this record kind (default: skill).
    #[arg(long, value_enum, value_name = "KIND")]
    pub kind: Option<KindArg>,
    /// Open on this owner group: mine (Yours), plugin, harness (Built-in),
    /// distro, unknown (Other), inactive, or all. Default: mine.
    #[arg(long, value_name = "GROUP", value_parser = parse_owner)]
    pub owner: Option<Owner>,
    /// Start with this search text applied.
    #[arg(long, value_name = "TEXT")]
    pub search: Option<String>,
    /// Colours: `auto` uses the Omarchy theme when present, `ansi` the
    /// terminal palette. Also read from SMV_TUI_THEME. NO_COLOR always wins.
    #[arg(long, value_name = "auto|ansi", value_parser = parse_theme)]
    pub theme: Option<ThemeChoice>,
    /// Select this record (id or name) once the first snapshot loads.
    #[arg(long, value_name = "ID_OR_NAME")]
    pub select: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum KindArg {
    Skill,
    Mcp,
    Plugin,
}

impl KindArg {
    pub const fn page(self) -> Page {
        match self {
            Self::Skill => Page::Skills,
            Self::Mcp => Page::Mcps,
            Self::Plugin => Page::Plugins,
        }
    }
}

fn parse_theme(value: &str) -> Result<ThemeChoice, String> {
    ThemeChoice::parse(value)
        .ok_or_else(|| format!("unknown theme `{value}`; expected auto or ansi"))
}

fn parse_owner(value: &str) -> Result<Owner, String> {
    Owner::parse(value).ok_or_else(|| {
        format!(
            "unknown owner group `{value}`; expected one of: {}",
            Owner::ALL.map(Owner::id).join(", ")
        )
    })
}

/// Initial view requested on the command line (the plugin handoff).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Launch {
    pub page: Page,
    pub owner: Owner,
    pub search: String,
    pub select: Option<String>,
}

impl Args {
    pub fn launch(&self) -> Launch {
        Launch {
            page: self.kind.map_or(Page::Skills, KindArg::page),
            owner: self.owner.unwrap_or_default(),
            search: self.search.clone().unwrap_or_default(),
            select: self
                .select
                .clone()
                .map(|value| value.trim().to_owned())
                .filter(|value| !value.is_empty()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_open_skills_owned_by_you() {
        let args = Args::try_parse_from(["tui"]).expect("defaults parse");
        assert_eq!(
            args.launch(),
            Launch {
                page: Page::Skills,
                owner: Owner::Mine,
                search: String::new(),
                select: None,
            }
        );
    }

    #[test]
    fn handoff_args_focus_a_record() {
        let args = Args::try_parse_from([
            "tui", "--kind", "mcp", "--owner", "Built-in", "--search", "git", "--select", "mcp:abc",
        ])
        .expect("handoff args parse");
        let launch = args.launch();
        assert_eq!(launch.page, Page::Mcps);
        assert_eq!(launch.owner, Owner::Harness);
        assert_eq!(launch.search, "git");
        assert_eq!(launch.select.as_deref(), Some("mcp:abc"));
    }

    #[test]
    fn owner_accepts_ids_and_labels_and_rejects_unknown() {
        for (value, owner) in [
            ("mine", Owner::Mine),
            ("yours", Owner::Mine),
            ("plugin", Owner::Plugin),
            ("harness", Owner::Harness),
            ("distro", Owner::Distro),
            ("other", Owner::Unknown),
            ("inactive", Owner::Inactive),
            ("all", Owner::All),
        ] {
            let args = Args::try_parse_from(["tui", "--owner", value]).expect("owner should parse");
            assert_eq!(args.owner, Some(owner), "{value}");
        }
        assert!(Args::try_parse_from(["tui", "--owner", "nobody"]).is_err());
        assert!(Args::try_parse_from(["tui", "--kind", "marketplace"]).is_err());
        let args = Args::try_parse_from(["tui", "--theme", "ansi"]).expect("theme parses");
        assert_eq!(args.theme, Some(ThemeChoice::Ansi));
        assert!(Args::try_parse_from(["tui", "--theme", "neon"]).is_err());
    }
}
