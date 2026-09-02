use clap::{Args, Parser, Subcommand, ValueEnum};
use inventory_core::{
    HostContext, InventorySnapshot, PRODUCER_NAME, ProgressEvent, SCHEMA_VERSION, ScanLimits,
    ScanOptions, SourceKind, SourceRecord, discover_sources, scan,
};
use serde::Serialize;
use std::collections::BTreeSet;
use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use std::thread;
use std::time::Duration;

const EXIT_FATAL: i32 = 1;
const EXIT_PARTIAL: i32 = 3;
const EXIT_CANCELLED: i32 = 4;

#[derive(Debug, Parser)]
#[command(
    name = "skills-mcp-visualizer",
    version,
    about = "Read-only Skills and MCP inventory for multiple agent clients"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Scan configured skills, MCP servers, plugins, and marketplaces.
    Scan(ScanArgs),
    /// Show the source paths the scanner will consider.
    Sources(SourcesArgs),
    /// Filter a saved snapshot, or run a scan and filter its result.
    Query(QueryArgs),
    /// Print the versioned snapshot schema.
    Schema,
}

#[derive(Debug, Args, Clone)]
struct CommonArgs {
    /// Override the home directory (useful for fixtures and sandboxed hosts).
    #[arg(long, value_name = "PATH")]
    home: Option<PathBuf>,
    /// Workspace root(s) to inspect. May be repeated.
    #[arg(long = "workspace", value_name = "PATH")]
    workspaces: Vec<PathBuf>,
    /// Restrict discovery to comma-separated clients (for example `codex,claude`).
    #[arg(long, value_name = "CLIENTS", value_delimiter = ',')]
    client: Vec<String>,
    /// Include machine-level system locations such as /etc and /usr/share.
    #[arg(long)]
    include_system: bool,
    /// Skip global/user locations and inspect workspaces only.
    #[arg(long)]
    no_global: bool,
}

#[derive(Debug, Args, Clone)]
struct SourcesArgs {
    #[command(flatten)]
    common: CommonArgs,
    /// Output JSON or a compact human-readable table.
    #[arg(long, value_enum, default_value_t = SourceOutputFormat::Json)]
    format: SourceOutputFormat,
}

#[derive(Debug, Args, Clone)]
struct ScanArgs {
    #[command(flatten)]
    common: CommonArgs,
    #[command(flatten)]
    controls: ScanControls,
    /// Progress stream; human and JSONL progress always go to stderr.
    #[arg(long, value_enum, default_value_t = ProgressFormat::Auto)]
    progress: ProgressFormat,
    /// Write JSON to a file atomically. Without this flag JSON is written to stdout.
    #[arg(long, value_name = "PATH")]
    output: Option<PathBuf>,
    /// Human summary instead of the complete JSON snapshot.
    #[arg(long, value_enum, default_value_t = OutputFormat::Json)]
    format: OutputFormat,
}

#[derive(Debug, Args, Clone)]
struct ScanControls {
    /// Stop after a duration such as `5s`, `30s`, or `2m`.
    #[arg(long, default_value = "30s")]
    timeout: String,
    /// Maximum bytes read from any single file.
    #[arg(long, default_value_t = 2_000_000)]
    max_file_bytes: u64,
    /// Maximum directory entries visited per source.
    #[arg(long, default_value_t = 20_000)]
    max_entries: usize,
    /// Maximum recursive directory depth.
    #[arg(long, default_value_t = 16)]
    max_depth: usize,
}

#[derive(Debug, Args, Clone)]
struct QueryArgs {
    #[command(flatten)]
    common: CommonArgs,
    #[command(flatten)]
    controls: ScanControls,
    /// Read an existing JSON snapshot instead of scanning. Use `-` for stdin.
    #[arg(long, value_name = "PATH")]
    input: Option<PathBuf>,
    /// Limit results to one inventory collection.
    #[arg(long, value_enum, default_value_t = QueryKind::All)]
    kind: QueryKind,
    /// Case-insensitive search across safe names, descriptions, paths, and metadata.
    #[arg(long, value_name = "TEXT")]
    search: Option<String>,
    /// Match exact stable IDs. May be repeated.
    #[arg(long = "id", value_name = "ID")]
    ids: Vec<String>,
    /// Match comma-separated status values.
    #[arg(long, value_name = "STATUS", value_delimiter = ',')]
    status: Vec<String>,
    /// Match comma-separated scopes such as `global,workspace`.
    #[arg(long, value_name = "SCOPE", value_delimiter = ',')]
    scope: Vec<String>,
    /// Match a workspace display name exactly (case-insensitive).
    #[arg(long, value_name = "NAME")]
    workspace_name: Option<String>,
    /// Match comma-separated origins such as `native,plugin,managed`.
    #[arg(long, value_name = "ORIGIN", value_delimiter = ',')]
    origin: Vec<String>,
    /// Match comma-separated MCP transports such as `stdio,http,sse`.
    #[arg(long, value_name = "TRANSPORT", value_delimiter = ',')]
    transport: Vec<String>,
    /// Output the filtered v3 snapshot or a compact table.
    #[arg(long, value_enum, default_value_t = QueryOutputFormat::Json)]
    format: QueryOutputFormat,
    /// Write the result to a file atomically. Without this flag output goes to stdout.
    #[arg(long, value_name = "PATH")]
    output: Option<PathBuf>,
    /// Progress stream when query must run a scan; always goes to stderr.
    #[arg(long, value_enum, default_value_t = ProgressFormat::Auto)]
    progress: ProgressFormat,
}

#[derive(Debug, Clone, Copy, ValueEnum, PartialEq, Eq)]
enum OutputFormat {
    Json,
    Summary,
}

#[derive(Debug, Clone, Copy, ValueEnum, PartialEq, Eq)]
enum SourceOutputFormat {
    Json,
    Table,
}

#[derive(Debug, Clone, Copy, ValueEnum, PartialEq, Eq)]
enum QueryKind {
    All,
    Sources,
    Skills,
    Mcps,
    Plugins,
    Marketplaces,
    Diagnostics,
}

#[derive(Debug, Clone, Copy, ValueEnum, PartialEq, Eq)]
enum QueryOutputFormat {
    Json,
    Table,
}

#[derive(Debug, Clone, Copy, ValueEnum, PartialEq, Eq)]
enum ProgressFormat {
    Auto,
    Human,
    Jsonl,
    Off,
}

fn main() {
    let cli = Cli::parse();
    let result = match cli.command {
        Command::Schema => print_schema(),
        Command::Sources(args) => run_sources(args),
        Command::Scan(args) => run_scan(args),
        Command::Query(args) => run_query(args),
    };
    if let Err(error) = result {
        eprintln!("skills-mcp-visualizer: {error}");
        std::process::exit(EXIT_FATAL);
    }
}

fn print_schema() -> Result<(), String> {
    print!(
        "{}",
        include_str!("../../../schemas/inventory-snapshot-v3.schema.json")
    );
    Ok(())
}

fn build_context(common: &CommonArgs) -> Result<HostContext, String> {
    let cwd = std::env::current_dir()
        .map_err(|error| format!("could not determine current directory: {error}"))?;
    let home = common.home.as_deref().map(|path| absolutize(path, &cwd));
    HostContext::from_env_with_home(home.as_deref()).map_err(|e| e.to_string())
}

fn build_options(
    common: &CommonArgs,
    timeout_ms: u64,
    progress: ProgressFormat,
    limits: ScanLimits,
) -> Result<ScanOptions, String> {
    let context = build_context(common)?;
    let mut options = ScanOptions::new(context);
    options.workspaces = common
        .workspaces
        .iter()
        .map(|p| absolutize(p, &options.context.cwd))
        .collect();
    options.include_global = !common.no_global;
    options.include_system = common.include_system;
    options.limits = ScanLimits {
        timeout_ms,
        ..limits
    };
    if !common.client.is_empty() {
        options.clients = Some(
            common
                .client
                .iter()
                .map(|client| client.to_ascii_lowercase())
                .collect::<BTreeSet<_>>(),
        );
    }
    if progress != ProgressFormat::Off {
        options.progress = Some(progress_callback(progress));
    }
    Ok(options)
}

fn run_sources(args: SourcesArgs) -> Result<(), String> {
    let context = build_context(&args.common)?;
    let mut options = ScanOptions::new(context);
    options.workspaces = args
        .common
        .workspaces
        .iter()
        .map(|p| absolutize(p, &options.context.cwd))
        .collect();
    options.include_global = !args.common.no_global;
    options.include_system = args.common.include_system;
    if !args.common.client.is_empty() {
        options.clients = Some(
            args.common
                .client
                .iter()
                .map(|client| client.to_ascii_lowercase())
                .collect(),
        );
    }
    let records: Vec<SourceRecord> = discover_sources(&options)
        .into_iter()
        .map(|source| SourceRecord {
            id: format!(
                "source-{}",
                simple_hash(&format!(
                    "{}|{}|{}",
                    source.client,
                    source.scope,
                    source.path.display()
                ))
            ),
            client: source.client,
            scope: source.scope,
            origin: source.origin,
            kind: source_kind_name(source.kind).into(),
            path: source.path.display().to_string(),
            canonical_path: fs::canonicalize(&source.path)
                .ok()
                .map(|path| path.display().to_string()),
            workspace_name: source.workspace_name,
            source_precedence: source.precedence,
            status: source_status(&source.path),
            hint: source.hint,
        })
        .collect();
    match args.format {
        SourceOutputFormat::Json => {
            let stdout = serde_json::to_string_pretty(&records).map_err(|e| e.to_string())?;
            println!("{stdout}");
        }
        SourceOutputFormat::Table => {
            println!("CLIENT\tKIND\tSCOPE\tSTATUS\tPRECEDENCE\tWORKSPACE\tPATH");
            for record in records {
                println!(
                    "{}\t{}\t{}\t{}\t{}\t{}\t{}",
                    record.client,
                    record.kind,
                    record.scope,
                    record.status,
                    record.source_precedence,
                    record.workspace_name.unwrap_or_default(),
                    record.path
                );
            }
        }
    }
    Ok(())
}

fn run_scan(args: ScanArgs) -> Result<(), String> {
    let snapshot = scan_for_cli(&args.common, &args.controls, args.progress)?;
    if args.format == OutputFormat::Summary {
        write_summary(&snapshot, args.output.as_deref())?;
    } else {
        write_json(&snapshot, args.output.as_deref())?;
    }
    if snapshot.scan.status == "partial" {
        std::process::exit(EXIT_PARTIAL);
    }
    Ok(())
}

fn scan_for_cli(
    common: &CommonArgs,
    controls: &ScanControls,
    progress: ProgressFormat,
) -> Result<InventorySnapshot, String> {
    let timeout_ms =
        parse_duration_ms(&controls.timeout).map_err(|e| format!("invalid --timeout: {e}"))?;
    let cancellation = Arc::new(AtomicBool::new(false));
    let signal_flag = cancellation.clone();
    ctrlc::set_handler(move || {
        signal_flag.store(true, Ordering::Relaxed);
    })
    .map_err(|e| format!("could not install Ctrl-C handler: {e}"))?;
    let timeout_flag = cancellation.clone();
    thread::spawn(move || {
        thread::sleep(Duration::from_millis(timeout_ms));
        timeout_flag.store(true, Ordering::Relaxed);
    });
    let limits = ScanLimits {
        max_file_bytes: controls.max_file_bytes,
        max_entries_per_source: controls.max_entries,
        max_depth: controls.max_depth,
        timeout_ms,
    };
    let mut options = build_options(common, timeout_ms, progress, limits)?;
    options.cancellation = cancellation.clone();
    let snapshot = match scan(options) {
        Ok(snapshot) => snapshot,
        Err(_error) if cancellation.load(Ordering::Relaxed) => {
            eprintln!("skills-mcp-visualizer: scan cancelled or timed out; no output was written");
            std::process::exit(EXIT_CANCELLED);
        }
        Err(error) => return Err(error.to_string()),
    };
    Ok(snapshot)
}

fn run_query(args: QueryArgs) -> Result<(), String> {
    let mut snapshot = if let Some(path) = args.input.as_deref() {
        read_snapshot(path)?
    } else {
        scan_for_cli(&args.common, &args.controls, args.progress)?
    };
    filter_snapshot(&mut snapshot, &args);
    match args.format {
        QueryOutputFormat::Json => write_json(&snapshot, args.output.as_deref())?,
        QueryOutputFormat::Table => write_query_table(&snapshot, args.output.as_deref())?,
    }
    if snapshot.scan.status == "partial" {
        std::process::exit(EXIT_PARTIAL);
    }
    Ok(())
}

fn read_snapshot(path: &Path) -> Result<InventorySnapshot, String> {
    let mut data = Vec::new();
    if path == Path::new("-") {
        io::stdin()
            .read_to_end(&mut data)
            .map_err(|e| format!("could not read snapshot from stdin: {e}"))?;
    } else {
        data = fs::read(path)
            .map_err(|e| format!("could not read snapshot {}: {e}", path.display()))?;
    }
    let snapshot: InventorySnapshot =
        serde_json::from_slice(&data).map_err(|e| format!("invalid inventory snapshot: {e}"))?;
    if snapshot.schema_version != SCHEMA_VERSION {
        return Err(format!(
            "unsupported snapshot schema {}; expected {}",
            snapshot.schema_version, SCHEMA_VERSION
        ));
    }
    if snapshot.producer.name != PRODUCER_NAME {
        return Err(format!(
            "unsupported snapshot producer {}; expected {}",
            snapshot.producer.name, PRODUCER_NAME
        ));
    }
    Ok(snapshot)
}

fn progress_callback(format: ProgressFormat) -> Arc<dyn Fn(ProgressEvent) + Send + Sync> {
    Arc::new(move |event| match format {
        ProgressFormat::Jsonl => {
            if let Ok(line) = serde_json::to_string(&event) {
                eprintln!("{line}");
            }
        }
        ProgressFormat::Human | ProgressFormat::Auto => {
            let path = event.path.as_deref().unwrap_or("");
            let message = event.message.as_deref().unwrap_or("");
            eprintln!("[{}] {} {} {}", event.phase, event.status, path, message);
        }
        ProgressFormat::Off => {}
    })
}

fn write_json(snapshot: &InventorySnapshot, output: Option<&Path>) -> Result<(), String> {
    let data = serde_json::to_vec_pretty(snapshot).map_err(|e| e.to_string())?;
    if let Some(path) = output {
        atomic_write(path, &data)
    } else {
        io::stdout()
            .write_all(&data)
            .and_then(|_| io::stdout().write_all(b"\n"))
            .map_err(|e| e.to_string())
    }
}

fn write_summary(snapshot: &InventorySnapshot, output: Option<&Path>) -> Result<(), String> {
    #[derive(Serialize)]
    struct Summary<'a> {
        status: &'a str,
        sources: usize,
        skills: usize,
        mcps: usize,
        plugins: usize,
        marketplaces: usize,
        diagnostics: usize,
    }
    let summary = Summary {
        status: &snapshot.scan.status,
        sources: snapshot.sources.len(),
        skills: snapshot.skills.len(),
        mcps: snapshot.mcps.len(),
        plugins: snapshot.plugins.len(),
        marketplaces: snapshot.marketplaces.len(),
        diagnostics: snapshot.diagnostics.len(),
    };
    let text = format!(
        "status: {}\nsources: {}\nskills: {}\nmcp servers: {}\nplugins: {}\nmarketplaces: {}\ndiagnostics: {}\n",
        summary.status,
        summary.sources,
        summary.skills,
        summary.mcps,
        summary.plugins,
        summary.marketplaces,
        summary.diagnostics
    );
    if let Some(path) = output {
        atomic_write(path, text.as_bytes())
    } else {
        print!("{text}");
        Ok(())
    }
}

fn filter_snapshot(snapshot: &mut InventorySnapshot, args: &QueryArgs) {
    let kind = args.kind;
    snapshot.sources.retain(|record| {
        kind_includes(kind, QueryKind::Sources)
            && matches_record(
                args,
                &QueryRecord {
                    id: &record.id,
                    clients: &[record.client.as_str()],
                    scope: &record.scope,
                    status: &record.status,
                    origin: Some(&record.origin),
                    workspace_name: record.workspace_name.as_deref(),
                    transport: None,
                    search_fields: &[
                        record.id.as_str(),
                        record.client.as_str(),
                        record.scope.as_str(),
                        record.origin.as_str(),
                        record.kind.as_str(),
                        record.path.as_str(),
                        record.hint.as_deref().unwrap_or_default(),
                    ],
                },
            )
    });
    snapshot.skills.retain(|record| {
        kind_includes(kind, QueryKind::Skills)
            && matches_record(
                args,
                &QueryRecord {
                    id: &record.id,
                    clients: &[
                        record.primary_client.as_str(),
                        &record.compatible_clients.join(" "),
                    ],
                    scope: &record.scope,
                    status: &record.status,
                    origin: Some(&record.origin),
                    workspace_name: record.workspace_name.as_deref(),
                    transport: None,
                    search_fields: &[
                        record.id.as_str(),
                        record.name.as_str(),
                        record.summary.as_str(),
                        record.primary_client.as_str(),
                        &record.compatible_clients.join(" "),
                        record.scope.as_str(),
                        record.status.as_str(),
                        record.path.as_str(),
                        record.canonical_path.as_str(),
                        record.workspace_name.as_deref().unwrap_or_default(),
                        record.origin.as_str(),
                        record.fingerprint.as_str(),
                    ],
                },
            )
    });
    snapshot.mcps.retain(|record| {
        kind_includes(kind, QueryKind::Mcps)
            && matches_record(
                args,
                &QueryRecord {
                    id: &record.id,
                    clients: &[record.client.as_str()],
                    scope: &record.scope,
                    status: &record.status,
                    origin: Some(&record.origin),
                    workspace_name: record.workspace_name.as_deref(),
                    transport: Some(&record.transport),
                    search_fields: &[
                        record.id.as_str(),
                        record.name.as_str(),
                        record.client.as_str(),
                        record.scope.as_str(),
                        record.status.as_str(),
                        record.transport.as_str(),
                        record.endpoint.as_str(),
                        record.path.as_str(),
                        record.workspace_name.as_deref().unwrap_or_default(),
                        record.environment_keys.join(" ").as_str(),
                        record.header_keys.join(" ").as_str(),
                        record.query_keys.join(" ").as_str(),
                        record.origin.as_str(),
                        record.fingerprint.as_str(),
                    ],
                },
            )
    });
    snapshot.plugins.retain(|record| {
        kind_includes(kind, QueryKind::Plugins)
            && matches_record(
                args,
                &QueryRecord {
                    id: &record.id,
                    clients: &[record.client.as_str()],
                    scope: &record.scope,
                    status: &record.status,
                    origin: Some(&record.origin),
                    workspace_name: None,
                    transport: None,
                    search_fields: &[
                        record.id.as_str(),
                        record.name.as_str(),
                        record.summary.as_deref().unwrap_or_default(),
                        record.version.as_deref().unwrap_or_default(),
                        record.client.as_str(),
                        record.scope.as_str(),
                        record.status.as_str(),
                        record.path.as_str(),
                        record.origin.as_str(),
                        record.fingerprint.as_str(),
                    ],
                },
            )
    });
    snapshot.marketplaces.retain(|record| {
        kind_includes(kind, QueryKind::Marketplaces)
            && matches_record(
                args,
                &QueryRecord {
                    id: &record.id,
                    clients: &[record.client.as_str()],
                    scope: &record.scope,
                    status: &record.status,
                    origin: Some(&record.origin),
                    workspace_name: None,
                    transport: None,
                    search_fields: &[
                        record.id.as_str(),
                        record.name.as_str(),
                        record.client.as_str(),
                        record.scope.as_str(),
                        record.status.as_str(),
                        record.path.as_str(),
                        record.origin.as_str(),
                        record.fingerprint.as_str(),
                    ],
                },
            )
    });
    snapshot.diagnostics.retain(|record| {
        kind_includes(kind, QueryKind::Diagnostics)
            && matches_record(
                args,
                &QueryRecord {
                    id: &record.id,
                    clients: &[record.client.as_deref().unwrap_or_default()],
                    scope: "",
                    status: &record.severity,
                    origin: None,
                    workspace_name: None,
                    transport: None,
                    search_fields: &[
                        record.id.as_str(),
                        record.severity.as_str(),
                        record.code.as_str(),
                        record.client.as_deref().unwrap_or_default(),
                        record.message.as_str(),
                        record.path.as_str(),
                        record.recovery.as_deref().unwrap_or_default(),
                    ],
                },
            )
    });
}

fn kind_includes(selected: QueryKind, candidate: QueryKind) -> bool {
    selected == QueryKind::All || selected == candidate
}

struct QueryRecord<'a> {
    id: &'a str,
    clients: &'a [&'a str],
    scope: &'a str,
    status: &'a str,
    origin: Option<&'a str>,
    workspace_name: Option<&'a str>,
    transport: Option<&'a str>,
    search_fields: &'a [&'a str],
}

fn matches_record(args: &QueryArgs, record: &QueryRecord<'_>) -> bool {
    if !args.ids.is_empty() && !args.ids.iter().any(|value| value == record.id) {
        return false;
    }
    if !matches_any(&args.common.client, record.clients) {
        return false;
    }
    if !matches_any(&args.scope, &[record.scope]) {
        return false;
    }
    if !matches_any(&args.status, &[record.status]) {
        return false;
    }
    if !matches_any(&args.origin, &[record.origin.unwrap_or_default()]) {
        return false;
    }
    if !matches_any(&args.transport, &[record.transport.unwrap_or_default()]) {
        return false;
    }
    if let Some(expected) = args.workspace_name.as_deref() {
        let matches_workspace = record
            .workspace_name
            .is_some_and(|actual| actual.eq_ignore_ascii_case(expected));
        if !matches_workspace {
            return false;
        }
    }
    matches_search(args.search.as_deref(), record.search_fields)
}

fn matches_any(filters: &[String], values: &[&str]) -> bool {
    filters.is_empty()
        || filters.iter().any(|filter| {
            values
                .iter()
                .any(|value| value.eq_ignore_ascii_case(filter))
        })
}

fn matches_search(search: Option<&str>, fields: &[&str]) -> bool {
    let Some(search) = search.map(str::trim).filter(|value| !value.is_empty()) else {
        return true;
    };
    let search = search.to_lowercase();
    fields
        .iter()
        .any(|field| field.to_lowercase().contains(&search))
}

fn write_query_table(snapshot: &InventorySnapshot, output: Option<&Path>) -> Result<(), String> {
    let mut text =
        String::from("KIND\tID\tNAME\tCLIENT\tSCOPE\tSTATUS\tTRANSPORT\tWORKSPACE\tORIGIN\tPATH\n");
    for source in &snapshot.sources {
        text.push_str(&query_table_row(QueryTableRow {
            kind: &source.kind,
            id: &source.id,
            name: source.hint.as_deref().unwrap_or_default(),
            client: &source.client,
            scope: &source.scope,
            status: &source.status,
            transport: "",
            workspace: source.workspace_name.as_deref().unwrap_or_default(),
            origin: &source.origin,
            path: &source.path,
        }));
    }
    for skill in &snapshot.skills {
        text.push_str(&query_table_row(QueryTableRow {
            kind: "skill",
            id: &skill.id,
            name: &skill.name,
            client: &skill.primary_client,
            scope: &skill.scope,
            status: &skill.status,
            transport: "",
            workspace: skill.workspace_name.as_deref().unwrap_or_default(),
            origin: &skill.origin,
            path: &skill.path,
        }));
    }
    for mcp in &snapshot.mcps {
        text.push_str(&query_table_row(QueryTableRow {
            kind: "mcp",
            id: &mcp.id,
            name: &mcp.name,
            client: &mcp.client,
            scope: &mcp.scope,
            status: &mcp.status,
            transport: &mcp.transport,
            workspace: mcp.workspace_name.as_deref().unwrap_or_default(),
            origin: &mcp.origin,
            path: &mcp.path,
        }));
    }
    for plugin in &snapshot.plugins {
        text.push_str(&query_table_row(QueryTableRow {
            kind: "plugin",
            id: &plugin.id,
            name: &plugin.name,
            client: &plugin.client,
            scope: &plugin.scope,
            status: &plugin.status,
            transport: "",
            workspace: "",
            origin: &plugin.origin,
            path: &plugin.path,
        }));
    }
    for marketplace in &snapshot.marketplaces {
        text.push_str(&query_table_row(QueryTableRow {
            kind: "marketplace",
            id: &marketplace.id,
            name: &marketplace.name,
            client: &marketplace.client,
            scope: &marketplace.scope,
            status: &marketplace.status,
            transport: "",
            workspace: "",
            origin: &marketplace.origin,
            path: &marketplace.path,
        }));
    }
    for diagnostic in &snapshot.diagnostics {
        text.push_str(&query_table_row(QueryTableRow {
            kind: "diagnostic",
            id: &diagnostic.id,
            name: &diagnostic.code,
            client: diagnostic.client.as_deref().unwrap_or_default(),
            scope: "",
            status: &diagnostic.severity,
            transport: "",
            workspace: "",
            origin: "",
            path: &diagnostic.path,
        }));
    }
    if let Some(path) = output {
        atomic_write(path, text.as_bytes())
    } else {
        print!("{text}");
        Ok(())
    }
}

struct QueryTableRow<'a> {
    kind: &'a str,
    id: &'a str,
    name: &'a str,
    client: &'a str,
    scope: &'a str,
    status: &'a str,
    transport: &'a str,
    workspace: &'a str,
    origin: &'a str,
    path: &'a str,
}

fn query_table_row(row: QueryTableRow<'_>) -> String {
    format!(
        "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\n",
        table_cell(row.kind),
        table_cell(row.id),
        table_cell(row.name),
        table_cell(row.client),
        table_cell(row.scope),
        table_cell(row.status),
        table_cell(row.transport),
        table_cell(row.workspace),
        table_cell(row.origin),
        table_cell(row.path),
    )
}

fn table_cell(value: &str) -> String {
    value.replace(['\t', '\r', '\n'], " ")
}

fn atomic_write(path: &Path, data: &[u8]) -> Result<(), String> {
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(parent).map_err(|e| format!("could not create output directory: {e}"))?;
    let temp = parent.join(format!(
        ".{}.tmp-{}",
        path.file_name()
            .and_then(|v| v.to_str())
            .unwrap_or("snapshot"),
        std::process::id()
    ));
    fs::write(&temp, data).map_err(|e| format!("could not write temporary output: {e}"))?;
    fs::rename(&temp, path).map_err(|e| {
        let _ = fs::remove_file(&temp);
        format!("could not atomically replace output: {e}")
    })
}

fn parse_duration_ms(value: &str) -> Result<u64, String> {
    let value = value.trim();
    let (number, multiplier) = if let Some(v) = value.strip_suffix("ms") {
        (v, 1)
    } else if let Some(v) = value.strip_suffix('s') {
        (v, 1_000)
    } else if let Some(v) = value.strip_suffix('m') {
        (v, 60_000)
    } else {
        return Err("use a suffix: ms, s, or m".into());
    };
    let number: u64 = number
        .trim()
        .parse()
        .map_err(|_| "duration must be a positive number".to_owned())?;
    if number == 0 {
        return Err("duration must be greater than zero".into());
    }
    number
        .checked_mul(multiplier)
        .ok_or_else(|| "duration is too large".into())
}

fn absolutize(path: &Path, cwd: &Path) -> PathBuf {
    if path.is_absolute() {
        path.to_path_buf()
    } else {
        cwd.join(path)
    }
}

fn source_kind_name(kind: SourceKind) -> &'static str {
    match kind {
        SourceKind::Skill => "skill",
        SourceKind::Mcp => "mcp",
        SourceKind::Plugin => "plugin",
        SourceKind::Marketplace => "marketplace",
    }
}

fn source_status(path: &Path) -> String {
    match fs::metadata(path) {
        Ok(m) if m.is_dir() || m.is_file() => "present".into(),
        Ok(_) => "unsupported".into(),
        Err(e) if e.kind() == io::ErrorKind::PermissionDenied => "inaccessible".into(),
        Err(_) => "missing".into(),
    }
}
fn simple_hash(value: &str) -> String {
    use std::hash::{Hash, Hasher};
    let mut state = std::collections::hash_map::DefaultHasher::new();
    value.hash(&mut state);
    format!("{:016x}", state.finish())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn query_filters_a_snapshot_without_changing_the_contract_shape() {
        let cli = Cli::try_parse_from([
            "skills-mcp-visualizer",
            "query",
            "--kind",
            "mcps",
            "--search",
            "fixture",
            "--transport",
            "http",
        ])
        .expect("query arguments should parse");
        let Command::Query(args) = cli.command else {
            panic!("expected query command");
        };
        let mut snapshot: InventorySnapshot = serde_json::from_str(
            r#"{
              "schemaVersion": 3,
              "producer": {"name":"skills-mcp","version":"0.1.0","os":"linux","arch":"x86_64"},
              "scan": {"status":"complete","startedAt":"2026-01-01T00:00:00Z","completedAt":"2026-01-01T00:00:01Z","cwd":"/tmp","workspaces":[],"limits":{"maxFileBytes":2000000,"maxEntriesPerSource":20000,"maxDepth":16,"timeoutMs":30000},"scannedSources":1},
              "sources": [],
              "skills": [{"id":"skill-fixture","name":"Fixture Skill","summary":"A fixture","primaryClient":"codex","compatibleClients":["codex"],"scope":"global","status":"available","path":"/tmp/SKILL.md","canonicalPath":"/tmp/SKILL.md","isSymlink":false,"origin":"native","sourcePrecedence":100,"fingerprint":"skill-fingerprint"}],
              "mcps": [{"id":"mcp-fixture","name":"Fixture MCP","client":"codex","scope":"global","status":"configured","transport":"http","endpoint":"https://example.test","path":"/tmp/mcp.json","environmentKeys":[],"headerKeys":[],"queryKeys":[],"hasSecretRisk":false,"origin":"native","sourcePrecedence":100,"fingerprint":"mcp-fingerprint"}],
              "plugins": [],
              "marketplaces": [],
              "diagnostics": []
            }"#,
        )
        .expect("test snapshot should decode");

        filter_snapshot(&mut snapshot, &args);

        assert!(snapshot.sources.is_empty());
        assert!(snapshot.skills.is_empty());
        assert_eq!(snapshot.mcps.len(), 1);
        assert!(snapshot.plugins.is_empty());
        assert!(snapshot.marketplaces.is_empty());
        assert!(snapshot.diagnostics.is_empty());
    }

    #[test]
    fn query_client_filter_matches_compatible_skill_clients() {
        let cli = Cli::try_parse_from([
            "skills-mcp-visualizer",
            "query",
            "--kind",
            "skills",
            "--client",
            "claude",
        ])
        .expect("query arguments should parse");
        let Command::Query(args) = cli.command else {
            panic!("expected query command");
        };
        assert!(matches_record(
            &args,
            &QueryRecord {
                id: "skill-1",
                clients: &["codex", "claude"],
                scope: "global",
                status: "available",
                origin: Some("native"),
                workspace_name: None,
                transport: None,
                search_fields: &["shared skill"],
            },
        ));
    }
}
