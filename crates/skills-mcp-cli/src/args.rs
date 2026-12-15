use clap::{Args, Parser, Subcommand, ValueEnum};
use std::path::PathBuf;

#[derive(Debug, Parser)]
#[command(
    name = "loadglass",
    version,
    about = "See which skills, MCP servers and plugins your AI coding agents load. Scans are read-only; only `manage --yes` changes anything"
)]
pub(crate) struct Cli {
    #[command(subcommand)]
    pub(crate) command: Command,
}

#[derive(Debug, Subcommand)]
pub(crate) enum Command {
    /// Scan configured skills, MCP servers, plugins, and marketplaces.
    Scan(ScanArgs),
    /// Show the source paths the scanner will consider.
    Sources(SourcesArgs),
    /// Filter a saved snapshot, or run a scan and filter its result.
    Query(Box<QueryArgs>),
    /// List skills, MCP servers, or plugins grouped by who installed them.
    #[command(alias = "list")]
    Ls(Box<LsArgs>),
    /// Show everything known about one skill, MCP server, or plugin.
    Show(Box<ShowArgs>),
    /// List the files in a skill's folder: bounded, read-only, `.git` hidden,
    /// `node_modules` collapsed, links listed and never followed.
    Files(Box<FilesArgs>),
    /// Read one file of a skill (`SKILL.md` by default), typed as markdown,
    /// code, text, image, binary, or too large. Secrets are masked.
    Read(Box<ReadArgs>),
    /// Report problems: diagnostics, literal secrets, drifted copies, stale caches.
    Doctor(Box<DoctorArgs>),
    /// Compare two snapshots, or a saved one with a fresh scan: added,
    /// removed, and changed records plus new and resolved diagnostics.
    Diff(Box<DiffArgs>),
    /// Opt-in management delegated to `npx skills` and `npx add-mcp`, plus a
    /// native skill link. Dry-run by default: prints the exact command and
    /// exits; only `--yes` executes, then rescans and prints what changed.
    Manage(Box<ManageArgs>),
    /// List the agents Loadglass knows, and hide the ones you do not use so
    /// no view shows them. Hiding is a saved preference shared by every
    /// surface; scans still read everything (`--show-hidden` shows it).
    Agents(Box<AgentsArgs>),
    /// Print a versioned JSON schema: the inventory snapshot (default), or
    /// the skill reader's `files`/`read --json` output.
    Schema(SchemaArgs),
    /// Print the CLI version and the snapshot schema version it writes.
    Version(VersionArgs),
    /// Tell you when a new Loadglass version is out (opt-in, off by
    /// default). Notify only: it shows the command that updates this
    /// install and never downloads or runs anything. Without flags it
    /// prints the saved state, offline.
    Update(Box<UpdateArgs>),
}

#[derive(Debug, Args, Clone)]
pub(crate) struct VersionArgs {
    /// `{"version": "...", "schemaVersion": N}`.
    #[arg(long)]
    pub(crate) json: bool,
}

#[derive(Debug, Args, Clone)]
pub(crate) struct UpdateArgs {
    /// Look for a new version now, if checks are on and the last check is a
    /// day old; otherwise print the cached result. Network failures are
    /// cached as "couldn't check" and still exit 0.
    #[arg(long)]
    pub(crate) check: bool,
    /// Turn the daily check on (saved in config.toml for every surface).
    #[arg(long, conflicts_with = "disable_check")]
    pub(crate) enable_check: bool,
    /// Turn the check off.
    #[arg(long)]
    pub(crate) disable_check: bool,
    /// Do not mention this version again (for example `0.3.0`).
    #[arg(long, value_name = "VERSION", conflicts_with = "unskip")]
    pub(crate) skip: Option<String>,
    /// Forget a skipped version.
    #[arg(long)]
    pub(crate) unskip: bool,
    /// Machine-readable state: `status`, `latestVersion`, `install.command`, ...
    #[arg(long)]
    pub(crate) json: bool,
    /// Keep the config and cache inside this home (fixtures, sandboxes).
    #[arg(long, value_name = "PATH")]
    pub(crate) home: Option<PathBuf>,
}

#[derive(Debug, Clone, Copy, ValueEnum, PartialEq, Eq, Default)]
pub(crate) enum LsKind {
    #[default]
    Skills,
    #[value(alias = "mcp")]
    Mcps,
    #[value(alias = "plugin")]
    Plugins,
}

#[derive(Debug, Args, Clone)]
pub(crate) struct LsArgs {
    /// What to list.
    #[arg(value_enum, default_value_t = LsKind::Skills)]
    pub(crate) kind: LsKind,
    #[command(flatten)]
    pub(crate) common: CommonArgs,
    #[command(flatten)]
    pub(crate) controls: ScanControls,
    /// Only show these owner groups: mine, account, plugins, harness, distro, unknown, inactive.
    #[arg(long, value_name = "GROUP", value_delimiter = ',')]
    pub(crate) owner: Vec<String>,
    /// Include inactive records (stale plugin caches, plugins not enabled).
    #[arg(long)]
    pub(crate) all: bool,
    /// List every plugin-provided skill instead of one line per plugin.
    #[arg(long)]
    pub(crate) expand: bool,
    /// Machine-readable grouped output.
    #[arg(long)]
    pub(crate) json: bool,
    /// Effective view: what this client loads (with --workspace, in that
    /// workspace), and why every other candidate does not win.
    #[arg(long = "for", value_name = "CLIENT")]
    pub(crate) for_client: Option<String>,
    /// Read an existing JSON snapshot instead of scanning. Use `-` for stdin.
    #[arg(long, value_name = "PATH")]
    pub(crate) input: Option<PathBuf>,
    /// Progress stream; `auto` shows a spinner on an interactive terminal.
    #[arg(long, value_enum, default_value_t = ProgressFormat::Auto)]
    pub(crate) progress: ProgressFormat,
}

#[derive(Debug, Args, Clone)]
pub(crate) struct ShowArgs {
    /// Name or stable ID. Exact matches win; otherwise names containing it.
    pub(crate) name: String,
    #[command(flatten)]
    pub(crate) common: CommonArgs,
    #[command(flatten)]
    pub(crate) controls: ScanControls,
    /// Include inactive records.
    #[arg(long)]
    pub(crate) all: bool,
    /// Machine-readable output with the full v3 records.
    #[arg(long)]
    pub(crate) json: bool,
    /// Read an existing JSON snapshot instead of scanning. Use `-` for stdin.
    #[arg(long, value_name = "PATH")]
    pub(crate) input: Option<PathBuf>,
    /// Progress stream; `auto` shows a spinner on an interactive terminal.
    #[arg(long, value_enum, default_value_t = ProgressFormat::Auto)]
    pub(crate) progress: ProgressFormat,
}

#[derive(Debug, Args, Clone)]
pub(crate) struct SchemaArgs {
    /// Which contract to print.
    #[arg(value_enum, default_value_t = SchemaName::Snapshot)]
    pub(crate) name: SchemaName,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub(crate) enum SchemaName {
    /// `inventory-snapshot-v3`: what `scan --format json` writes.
    Snapshot,
    /// `skill-reader-v1`: what `files --json` and `read --json` write.
    Reader,
}

#[derive(Debug, Args, Clone)]
pub(crate) struct SkillSelection {
    /// Skill name, folder name, or record id, as `ls` shows it.
    pub(crate) skill: String,
    /// When copies with different content exist, use the one found under
    /// this client (`shared` for `~/.agents/skills`).
    #[arg(long, value_name = "CLIENT")]
    pub(crate) from: Option<String>,
    #[command(flatten)]
    pub(crate) common: CommonArgs,
    #[command(flatten)]
    pub(crate) controls: ScanControls,
    /// Read an existing JSON snapshot instead of scanning. Use `-` for stdin.
    #[arg(long, value_name = "PATH")]
    pub(crate) input: Option<PathBuf>,
    /// Progress stream; `auto` shows a spinner on an interactive terminal.
    #[arg(long, value_enum, default_value_t = ProgressFormat::Auto)]
    pub(crate) progress: ProgressFormat,
}

#[derive(Debug, Args, Clone)]
pub(crate) struct FilesArgs {
    #[command(flatten)]
    pub(crate) selection: SkillSelection,
    /// Machine-readable output (`schemas/skill-reader-v1.schema.json`).
    #[arg(long)]
    pub(crate) json: bool,
}

#[derive(Debug, Args, Clone)]
pub(crate) struct ReadArgs {
    #[command(flatten)]
    pub(crate) selection: SkillSelection,
    /// File path relative to the skill folder, as `files` lists it.
    #[arg(default_value = "SKILL.md")]
    pub(crate) path: String,
    /// Machine-readable output (`schemas/skill-reader-v1.schema.json`).
    #[arg(long)]
    pub(crate) json: bool,
    /// Show literal secrets instead of masking them with `*`.
    #[arg(long)]
    pub(crate) reveal: bool,
    /// Skip syntax highlighting (no token classes).
    #[arg(long)]
    pub(crate) no_highlight: bool,
}

#[derive(Debug, Args, Clone)]
pub(crate) struct DoctorArgs {
    #[command(flatten)]
    pub(crate) common: CommonArgs,
    #[command(flatten)]
    pub(crate) controls: ScanControls,
    /// Machine-readable findings.
    #[arg(long)]
    pub(crate) json: bool,
    /// Read an existing JSON snapshot instead of scanning. Use `-` for stdin.
    #[arg(long, value_name = "PATH")]
    pub(crate) input: Option<PathBuf>,
    /// Progress stream; `auto` shows a spinner on an interactive terminal.
    #[arg(long, value_enum, default_value_t = ProgressFormat::Auto)]
    pub(crate) progress: ProgressFormat,
}

#[derive(Debug, Args, Clone)]
pub(crate) struct CommonArgs {
    /// Override the home directory (useful for fixtures and sandboxed hosts).
    #[arg(long, value_name = "PATH")]
    pub(crate) home: Option<PathBuf>,
    /// Workspace root(s) to inspect. May be repeated.
    #[arg(long = "workspace", value_name = "PATH")]
    pub(crate) workspaces: Vec<PathBuf>,
    /// Authorized Cowork skill root(s) to inspect. May be repeated.
    #[arg(long = "skill-root", value_name = "PATH")]
    pub(crate) skill_roots: Vec<PathBuf>,
    /// Limit one workspace to a comma-separated client set: PATH=codex,cursor.
    #[arg(long = "workspace-client", value_name = "PATH=CLIENTS")]
    pub(crate) workspace_clients: Vec<String>,
    /// Restrict discovery to comma-separated clients (for example `codex,claude`).
    #[arg(long, value_name = "CLIENTS", value_delimiter = ',')]
    pub(crate) client: Vec<String>,
    /// Include machine-level system locations such as /etc and /usr/share.
    #[arg(long)]
    pub(crate) include_system: bool,
    /// Skip global/user locations and inspect workspaces only.
    #[arg(long)]
    pub(crate) no_global: bool,
    /// Ignore the hidden-agents preference (`loadglass agents`) and show
    /// every agent. Agents named with `--client` or `--for` always show.
    #[arg(long)]
    pub(crate) show_hidden: bool,
}

#[derive(Debug, Args, Clone)]
#[command(args_conflicts_with_subcommands = true)]
pub(crate) struct AgentsArgs {
    #[command(subcommand)]
    pub(crate) action: Option<AgentsAction>,
    #[command(flatten)]
    pub(crate) list: AgentsListArgs,
}

#[derive(Debug, Subcommand, Clone)]
pub(crate) enum AgentsAction {
    /// Every agent, installed ones first, with whether it is hidden (default).
    List(AgentsListArgs),
    /// Hide agents from every view. Takes registry ids, comma-separated or repeated.
    Hide(AgentsChangeArgs),
    /// Show hidden agents again; `--all` shows every agent.
    Unhide(AgentsChangeArgs),
}

#[derive(Debug, Args, Clone)]
pub(crate) struct AgentsListArgs {
    #[command(flatten)]
    pub(crate) common: CommonArgs,
    #[command(flatten)]
    pub(crate) controls: ScanControls,
    /// Machine-readable list: `configPath`, `hiddenClients`, and `agents`
    /// rows with `id`, `name`, `detected`, and `hidden`.
    #[arg(long)]
    pub(crate) json: bool,
    /// Take installed agents from this snapshot (`-` for stdin) instead of
    /// scanning.
    #[arg(long, value_name = "PATH")]
    pub(crate) input: Option<PathBuf>,
    /// Progress stream; `auto` shows a spinner on an interactive terminal.
    #[arg(long, value_enum, default_value_t = ProgressFormat::Auto)]
    pub(crate) progress: ProgressFormat,
}

#[derive(Debug, Args, Clone)]
pub(crate) struct AgentsChangeArgs {
    /// Agent ids such as `cursor` or `gemini-cli` (see `loadglass agents`).
    #[arg(value_name = "ID", value_delimiter = ',')]
    pub(crate) ids: Vec<String>,
    /// With `unhide`: show every agent again.
    #[arg(long, conflicts_with = "ids")]
    pub(crate) all: bool,
    /// Print the saved `configPath` and `hiddenClients` as JSON.
    #[arg(long)]
    pub(crate) json: bool,
}

#[derive(Debug, Args, Clone)]
pub(crate) struct SourcesArgs {
    #[command(flatten)]
    pub(crate) common: CommonArgs,
    /// Output JSON or a compact human-readable table.
    #[arg(long, value_enum, default_value_t = SourceOutputFormat::Json)]
    pub(crate) format: SourceOutputFormat,
}

#[derive(Debug, Args, Clone)]
pub(crate) struct ScanArgs {
    #[command(flatten)]
    pub(crate) common: CommonArgs,
    #[command(flatten)]
    pub(crate) controls: ScanControls,
    /// Progress stream; human and JSONL progress always go to stderr.
    #[arg(long, value_enum, default_value_t = ProgressFormat::Auto)]
    pub(crate) progress: ProgressFormat,
    /// Write JSON to a file atomically. Without this flag JSON is written to stdout.
    #[arg(long, value_name = "PATH")]
    pub(crate) output: Option<PathBuf>,
    /// Human summary instead of the complete JSON snapshot.
    #[arg(long, value_enum, default_value_t = OutputFormat::Json)]
    pub(crate) format: OutputFormat,
    /// Save the snapshot as a baseline for `diff` instead of printing it.
    /// Defaults to `$XDG_STATE_HOME/loadglass/baseline.json`.
    #[arg(long, value_name = "PATH", num_args = 0..=1)]
    pub(crate) save_baseline: Option<Option<PathBuf>>,
}

#[derive(Debug, Args, Clone)]
pub(crate) struct DiffArgs {
    /// Older snapshot (`-` for stdin). Omit with `--baseline`.
    #[arg(value_name = "OLD.json")]
    pub(crate) old: Option<PathBuf>,
    /// Newer snapshot. Defaults to a fresh scan with the scan flags below.
    #[arg(value_name = "NEW.json")]
    pub(crate) new: Option<PathBuf>,
    /// Use the saved default baseline as OLD; a single path is then NEW.
    #[arg(long)]
    pub(crate) baseline: bool,
    #[command(flatten)]
    pub(crate) common: CommonArgs,
    #[command(flatten)]
    pub(crate) controls: ScanControls,
    /// Machine-readable, sorted diff.
    #[arg(long)]
    pub(crate) json: bool,
    /// Exit with status 1 when there are changes, like `git diff --exit-code`.
    #[arg(long)]
    pub(crate) exit_code: bool,
    /// Progress stream for the fresh scan; `auto` shows a spinner on a terminal.
    #[arg(long, value_enum, default_value_t = ProgressFormat::Auto)]
    pub(crate) progress: ProgressFormat,
}

#[derive(Debug, Args, Clone)]
pub(crate) struct ScanControls {
    /// Stop after a duration such as `5s`, `30s`, or `2m`.
    #[arg(long, default_value = "30s")]
    pub(crate) timeout: String,
    /// Maximum bytes read from any single file.
    #[arg(long, default_value_t = 2_000_000)]
    pub(crate) max_file_bytes: u64,
    /// Maximum directory entries visited per source.
    #[arg(long, default_value_t = 20_000)]
    pub(crate) max_entries: usize,
    /// Maximum recursive directory depth.
    #[arg(long, default_value_t = 16)]
    pub(crate) max_depth: usize,
}

#[derive(Debug, Args, Clone)]
pub(crate) struct QueryArgs {
    #[command(flatten)]
    pub(crate) common: CommonArgs,
    #[command(flatten)]
    pub(crate) controls: ScanControls,
    /// Read an existing JSON snapshot instead of scanning. Use `-` for stdin.
    #[arg(long, value_name = "PATH")]
    pub(crate) input: Option<PathBuf>,
    /// Limit results to one inventory collection.
    #[arg(long, value_enum, default_value_t = QueryKind::All)]
    pub(crate) kind: QueryKind,
    /// Case-insensitive search across safe names, descriptions, paths, and metadata.
    #[arg(long, value_name = "TEXT")]
    pub(crate) search: Option<String>,
    /// Match exact stable IDs. May be repeated.
    #[arg(long = "id", value_name = "ID")]
    pub(crate) ids: Vec<String>,
    /// Match comma-separated status values.
    #[arg(long, value_name = "STATUS", value_delimiter = ',')]
    pub(crate) status: Vec<String>,
    /// Match comma-separated scopes such as `global,workspace`.
    #[arg(long, value_name = "SCOPE", value_delimiter = ',')]
    pub(crate) scope: Vec<String>,
    /// Match a workspace display name exactly (case-insensitive).
    #[arg(long, value_name = "NAME")]
    pub(crate) workspace_name: Option<String>,
    /// Match comma-separated origins such as `native,plugin,managed`.
    #[arg(long, value_name = "ORIGIN", value_delimiter = ',')]
    pub(crate) origin: Vec<String>,
    /// Match who installed a record: `user,skills-cli,sync,plugin,harness,distro,unknown`.
    #[arg(long = "installed-by", value_name = "OWNER", value_delimiter = ',')]
    pub(crate) installed_by: Vec<String>,
    /// Match control state: `active,disabled,installed,inactive`.
    #[arg(long = "state", value_name = "STATE", value_delimiter = ',')]
    pub(crate) control_state: Vec<String>,
    /// Match comma-separated MCP transports such as `stdio,http,sse`.
    #[arg(long, value_name = "TRANSPORT", value_delimiter = ',')]
    pub(crate) transport: Vec<String>,
    /// Output the filtered v3 snapshot or a compact table.
    #[arg(long, value_enum, default_value_t = QueryOutputFormat::Json)]
    pub(crate) format: QueryOutputFormat,
    /// Write the result to a file atomically. Without this flag output goes to stdout.
    #[arg(long, value_name = "PATH")]
    pub(crate) output: Option<PathBuf>,
    /// Progress stream when query must run a scan; always goes to stderr.
    #[arg(long, value_enum, default_value_t = ProgressFormat::Auto)]
    pub(crate) progress: ProgressFormat,
    /// Select the evidence class: mine (installed by you), important
    /// (everything active except harness and distro items), system, catalog, or all.
    #[arg(long, value_enum, default_value_t = EvidenceMode::Important)]
    pub(crate) evidence: EvidenceMode,
}

#[derive(Debug, Clone, Copy, ValueEnum, PartialEq, Eq)]
pub(crate) enum OutputFormat {
    Json,
    Summary,
}

#[derive(Debug, Clone, Copy, ValueEnum, PartialEq, Eq)]
pub(crate) enum SourceOutputFormat {
    Json,
    Table,
}

#[derive(Debug, Clone, Copy, ValueEnum, PartialEq, Eq)]
pub(crate) enum QueryKind {
    All,
    Sources,
    Skills,
    Mcps,
    Plugins,
    Marketplaces,
    Diagnostics,
}

#[derive(Debug, Clone, Copy, ValueEnum, PartialEq, Eq)]
pub(crate) enum QueryOutputFormat {
    Json,
    Table,
}

#[derive(Debug, Clone, Copy, ValueEnum, PartialEq, Eq)]
pub(crate) enum EvidenceMode {
    /// Installed by you directly, through the `skills` CLI, or synced from your account.
    Mine,
    #[value(alias = "user")]
    Important,
    System,
    Catalog,
    All,
}

#[derive(Debug, Clone, Copy, ValueEnum, PartialEq, Eq)]
pub(crate) enum ProgressFormat {
    Auto,
    Human,
    Jsonl,
    Off,
}

#[derive(Debug, Args, Clone)]
pub(crate) struct ManageArgs {
    #[command(subcommand)]
    pub(crate) action: ManageAction,
    #[command(flatten)]
    pub(crate) options: ManageOptions,
}

/// Flags shared by every `manage` action; accepted before or after the action.
#[derive(Debug, Args, Clone)]
pub(crate) struct ManageOptions {
    /// Execute the plan. Without it, `manage` only prints what it would run.
    #[arg(long, short = 'y', global = true)]
    pub(crate) yes: bool,
    /// Print the plan (and, with --yes, the result and diff) as JSON on stdout.
    #[arg(long, global = true)]
    pub(crate) json: bool,
    /// Kill the delegated command after a duration such as `90s` or `5m`.
    #[arg(long, default_value = "120s", global = true)]
    pub(crate) timeout: String,
    /// Progress stream on stderr: plan, check-tool, run, rescan, diff, done/failed.
    #[arg(long, value_enum, default_value_t = ProgressFormat::Auto, global = true)]
    pub(crate) progress: ProgressFormat,
    /// Override the home directory used for the scan and for `link` targets.
    #[arg(long, value_name = "PATH", global = true)]
    pub(crate) home: Option<PathBuf>,
    /// Workspace root(s) to include in the before/after scan. May be repeated.
    #[arg(long = "workspace", value_name = "PATH", global = true)]
    pub(crate) workspaces: Vec<PathBuf>,
}

#[derive(Debug, Subcommand, Clone)]
pub(crate) enum ManageAction {
    /// Skills through the vercel-labs `skills` CLI (`npx skills`).
    #[command(subcommand)]
    Skills(ManageSkills),
    /// MCP servers through `add-mcp` (`npx add-mcp`).
    #[command(subcommand)]
    Mcp(ManageMcp),
    /// Installed plugins through each agent's own command (`claude plugin`,
    /// `copilot plugin`, `codex plugin`, `gemini extensions`). Agents without
    /// one (Cursor, VS Code) are refused with the exact steps to do it there.
    #[command(subcommand)]
    Plugin(ManagePlugin),
    /// Symlink an existing skill folder into another client's global skills
    /// directory. Never overwrites; undo by removing the link.
    Link {
        /// Skill name as shown by `ls`.
        skill: String,
        /// Target client id from the registry (for example `claude`, `codex`).
        #[arg(long, value_name = "CLIENT")]
        to: String,
        /// When copies with different content exist, link the one found
        /// under this client (`shared` for `~/.agents/skills`).
        #[arg(long, value_name = "CLIENT")]
        from: Option<String>,
    },
    /// Remove a symlink from a client's global skills directory (undo
    /// `link`). Only ever removes a symlink; a real folder is left alone.
    Unlink {
        /// Skill name as shown by `ls`.
        skill: String,
        /// Client whose skills directory holds the link (for example `codex`).
        #[arg(long, value_name = "CLIENT")]
        from: String,
    },
    /// Keep one copy of a skill and replace the other copies with a link
    /// to it. Each replaced folder is moved to a dated backup first, never
    /// deleted; `undo-dedupe` puts it back.
    Dedupe {
        /// Skill name as shown by `ls`.
        skill: String,
        /// The copy to keep: its folder or `SKILL.md` path, or its record id
        /// from `scan --format json`.
        #[arg(long, value_name = "PATH|ID")]
        keep: String,
    },
    /// Undo a `dedupe`: remove its links and move the backed-up folders
    /// back. Without an argument, undoes the most recent one.
    UndoDedupe {
        /// The backup folder (or its name) that `dedupe` printed.
        backup: Option<String>,
    },
}

#[derive(Debug, Subcommand, Clone)]
pub(crate) enum ManageSkills {
    /// Check installed skills for updates (`skills check`).
    Check,
    /// Update all skills, or one by name (`skills update`).
    Update {
        name: Option<String>,
        /// Update global skills only.
        #[arg(long)]
        global: bool,
    },
    /// Install skills from a source (`skills add`).
    Add {
        /// `owner/repo`, an https URL, or an existing local path.
        source: String,
        /// Install only this skill from the source. May be repeated.
        #[arg(long = "skill", value_name = "NAME")]
        skills: Vec<String>,
        /// Link to this client. May be repeated. Uses registry client ids.
        #[arg(long = "agent", value_name = "CLIENT")]
        agents: Vec<String>,
        /// Install globally (user-level) instead of into the project.
        #[arg(long)]
        global: bool,
    },
    /// Remove a skill the skills CLI installed (`skills remove`), or, with
    /// `--from`, one agent's copy with whatever owns it: unlink a link,
    /// `skills remove --agent` a skills-CLI install, or move a folder no tool
    /// owns to a backup (`undo-dedupe` restores it).
    Remove {
        name: String,
        /// Remove from the global scope.
        #[arg(long)]
        global: bool,
        /// Only this agent's copy (registry client id, or `shared` for
        /// `~/.agents/skills`).
        #[arg(long, value_name = "CLIENT")]
        from: Option<String>,
    },
    /// Turn a skill off for one agent only, in that agent's own config
    /// (Codex `[[skills.config]]`, Claude Code `skillOverrides`, ...).
    Disable {
        name: String,
        /// The agent (registry client id) to turn it off for.
        #[arg(long, value_name = "CLIENT")]
        client: String,
    },
    /// Turn a skill back on for one agent (undo `disable`).
    Enable {
        name: String,
        /// The agent (registry client id) to turn it on for.
        #[arg(long, value_name = "CLIENT")]
        client: String,
    },
}

#[derive(Debug, Subcommand, Clone)]
pub(crate) enum ManageMcp {
    /// Add an MCP server by https URL or npm package (`add-mcp`).
    Add {
        /// Remote https URL (no credentials or query string) or an npm package name.
        target: String,
        /// Server name; add-mcp infers one when omitted.
        #[arg(long, value_name = "NAME")]
        name: Option<String>,
        /// Install for this client. May be repeated. Uses registry client ids.
        #[arg(long = "agent", value_name = "CLIENT")]
        agents: Vec<String>,
        /// Install globally (user-level) instead of into the project.
        #[arg(long)]
        global: bool,
    },
    /// Remove an MCP server by name (`add-mcp remove`).
    Remove {
        name: String,
        /// Only from this client. May be repeated.
        #[arg(long = "agent", value_name = "CLIENT")]
        agents: Vec<String>,
        /// Remove from global configs instead of project-level ones.
        #[arg(long)]
        global: bool,
    },
    /// Turn an MCP server off for one agent without removing it, in that
    /// agent's own config (Codex `enabled = false`, Gemini `mcp.excluded`, ...).
    Disable {
        name: String,
        /// The agent (registry client id) whose server to turn off.
        #[arg(long, value_name = "CLIENT")]
        client: String,
        /// The config file that defines it, when the agent has several.
        #[arg(long, value_name = "PATH")]
        file: Option<PathBuf>,
    },
    /// Turn an MCP server back on for one agent (undo `disable`).
    Enable {
        name: String,
        /// The agent (registry client id) whose server to turn on.
        #[arg(long, value_name = "CLIENT")]
        client: String,
        /// The config file that defines it, when the agent has several.
        #[arg(long, value_name = "PATH")]
        file: Option<PathBuf>,
    },
}

#[derive(Debug, Subcommand, Clone)]
pub(crate) enum ManagePlugin {
    /// Uninstall a plugin, with everything it bundles (its skills and MCP servers).
    Remove(PluginTarget),
    /// Turn a plugin off without uninstalling it.
    Disable(PluginTarget),
    /// Turn a disabled plugin back on.
    Enable(PluginTarget),
}

impl ManagePlugin {
    pub(crate) fn parts(&self) -> (&'static str, &PluginTarget) {
        match self {
            Self::Remove(target) => ("remove", target),
            Self::Disable(target) => ("disable", target),
            Self::Enable(target) => ("enable", target),
        }
    }
}

#[derive(Debug, Args, Clone)]
pub(crate) struct PluginTarget {
    /// Plugin name as shown by `ls plugins`.
    pub(crate) name: String,
    /// The agent that installed it (registry id such as `claude`, `cursor`);
    /// required when several agents have a plugin with this name.
    #[arg(long, value_name = "CLIENT")]
    pub(crate) client: Option<String>,
}
