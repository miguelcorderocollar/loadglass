use clap::Parser;
use std::path::PathBuf;

#[derive(Debug, Parser)]
#[command(
    name = "skills-mcp-visualizer-tui",
    version,
    about = "Interactive terminal view of the Skills and MCP inventory"
)]
pub struct Args {
    /// Explicit path to the skills-mcp-visualizer executable.
    #[arg(long, value_name = "PATH", default_value = "skills-mcp-visualizer")]
    pub cli: String,
    /// Load a saved v3 snapshot through the CLI query contract.
    #[arg(long, value_name = "PATH")]
    pub input: Option<PathBuf>,
}
