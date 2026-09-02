use clap::{Args, Parser, Subcommand, ValueEnum};
use inventory_core::{
    HostContext, InventorySnapshot, ProgressEvent, ScanLimits, ScanOptions, SourceRecord,
    discover_sources, scan,
};
use serde::Serialize;
use std::collections::BTreeSet;
use std::fs;
use std::io::{self, Write};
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
    name = "skills-mcp",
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
    /// Write JSON to a file atomically. Without this flag JSON is written to stdout.
    #[arg(long, value_name = "PATH")]
    output: Option<PathBuf>,
    /// Human summary instead of the complete JSON snapshot.
    #[arg(long, value_enum, default_value_t = OutputFormat::Json)]
    format: OutputFormat,
    /// Progress stream; human and JSONL progress always go to stderr.
    #[arg(long, value_enum, default_value_t = ProgressFormat::Auto)]
    progress: ProgressFormat,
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
    };
    if let Err(error) = result {
        eprintln!("skills-mcp: {error}");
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
            path: source.path.display().to_string(),
            canonical_path: fs::canonicalize(&source.path)
                .ok()
                .map(|path| path.display().to_string()),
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
            println!("CLIENT\tSCOPE\tSTATUS\tPATH");
            for record in records {
                println!(
                    "{}\t{}\t{}\t{}",
                    record.client, record.scope, record.status, record.path
                );
            }
        }
    }
    Ok(())
}

fn run_scan(args: ScanArgs) -> Result<(), String> {
    let timeout_ms =
        parse_duration_ms(&args.timeout).map_err(|e| format!("invalid --timeout: {e}"))?;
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
        max_file_bytes: args.max_file_bytes,
        max_entries_per_source: args.max_entries,
        max_depth: args.max_depth,
        timeout_ms,
    };
    let mut options = build_options(&args.common, timeout_ms, args.progress, limits)?;
    options.cancellation = cancellation.clone();
    let snapshot = match scan(options) {
        Ok(snapshot) => snapshot,
        Err(_error) if cancellation.load(Ordering::Relaxed) => {
            eprintln!("skills-mcp: scan cancelled or timed out; no output was written");
            std::process::exit(EXIT_CANCELLED);
        }
        Err(error) => return Err(error.to_string()),
    };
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
