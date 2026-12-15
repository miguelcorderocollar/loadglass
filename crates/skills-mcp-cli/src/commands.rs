use crate::args::{
    CommonArgs, OutputFormat, ProgressFormat, QueryArgs, QueryOutputFormat, ScanArgs, ScanControls,
    SchemaArgs, SchemaName, SourceOutputFormat, SourcesArgs,
};
use crate::config::apply_visibility;
use crate::output::{progress_callback, write_json, write_query_table, write_summary};
use crate::query::filter_snapshot;
use crate::util::{absolutize, parse_duration_ms, simple_hash, source_kind_name, source_status};
use inventory_core::{
    HostContext, InventorySnapshot, PRODUCER_NAME, SCHEMA_VERSION, ScanLimits, ScanOptions,
    SourceRecord, discover_sources, scan,
};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::{self, Read};
use std::path::Path;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use std::thread;
use std::time::Duration;

const EXIT_PARTIAL: i32 = 3;
const EXIT_CANCELLED: i32 = 4;

pub(crate) fn print_schema(args: SchemaArgs) -> Result<(), String> {
    print!(
        "{}",
        match args.name {
            SchemaName::Snapshot =>
                include_str!("../../../schemas/inventory-snapshot-v3.schema.json"),
            SchemaName::Reader => include_str!("../../../schemas/skill-reader-v1.schema.json"),
        }
    );
    Ok(())
}

pub(crate) fn build_context(common: &CommonArgs) -> Result<HostContext, String> {
    let cwd = std::env::current_dir()
        .map_err(|error| format!("could not determine current directory: {error}"))?;
    let home = common.home.as_deref().map(|path| absolutize(path, &cwd));
    if let Some(home) = home.as_deref() {
        inventory_core::scope_preferences_to_home(home);
    }
    HostContext::from_env_with_home(home.as_deref()).map_err(|e| e.to_string())
}

pub(crate) fn build_options(
    common: &CommonArgs,
    timeout_ms: u64,
    progress: ProgressFormat,
    limits: ScanLimits,
) -> Result<ScanOptions, String> {
    crate::validate::or_exit(crate::validate::common(common));
    let context = build_context(common)?;
    let mut options = ScanOptions::standard(
        context,
        &common.workspaces,
        common.include_system,
        timeout_ms,
    );
    options.skill_roots = common
        .skill_roots
        .iter()
        .map(|p| absolutize(p, &options.context.cwd))
        .collect();
    options.workspace_clients = parse_workspace_clients(common, &options.context.cwd)?;
    options.include_global = !common.no_global;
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

pub(crate) fn run_sources(args: SourcesArgs) -> Result<(), String> {
    crate::validate::or_exit(crate::validate::common(&args.common));
    let context = build_context(&args.common)?;
    let mut options = ScanOptions::new(context);
    options.workspaces = args
        .common
        .workspaces
        .iter()
        .map(|p| absolutize(p, &options.context.cwd))
        .collect();
    options.skill_roots = args
        .common
        .skill_roots
        .iter()
        .map(|p| absolutize(p, &options.context.cwd))
        .collect();
    options.workspace_clients = parse_workspace_clients(&args.common, &options.context.cwd)?;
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
    let hidden = crate::config::hidden_for(&args.common);
    let records: Vec<SourceRecord> = discover_sources(&options)
        .into_iter()
        .filter(|source| !hidden.contains(&source.client))
        .filter_map(|source| {
            let status = source_status(&source.path);
            if status == "missing" {
                return None;
            }
            Some(SourceRecord {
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
                status,
                hint: source.hint,
            })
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

fn parse_workspace_clients(
    common: &CommonArgs,
    cwd: &Path,
) -> Result<BTreeMap<std::path::PathBuf, BTreeSet<String>>, String> {
    let mut filters = BTreeMap::new();
    for value in &common.workspace_clients {
        let Some((path, clients)) = value.split_once('=') else {
            return Err(format!(
                "invalid --workspace-client {value:?}; expected PATH=CLIENT[,CLIENT]"
            ));
        };
        let clients = clients
            .split(',')
            .map(|client| client.trim().to_ascii_lowercase())
            .filter(|client| !client.is_empty())
            .collect::<BTreeSet<_>>();
        if clients.is_empty() {
            return Err(format!(
                "invalid --workspace-client {value:?}; provide at least one client"
            ));
        }
        let ids: Vec<String> = clients.iter().cloned().collect();
        crate::validate::or_exit(crate::validate::check_clients("--workspace-client", &ids));
        filters
            .entry(absolutize(Path::new(path), cwd))
            .or_insert_with(BTreeSet::new)
            .extend(clients);
    }
    Ok(filters)
}

pub(crate) fn run_scan(args: ScanArgs) -> Result<(), String> {
    let mut snapshot = scan_for_cli(&args.common, &args.controls, args.progress)?;
    if let Some(target) = &args.save_baseline {
        // The baseline is the complete scan; `diff` hides agents on both sides.
        crate::diff::save_baseline(&snapshot, target.as_deref())?;
        apply_visibility(&mut snapshot, &args.common, &[]);
        // `--output` still receives its own copy in the requested format.
        if let Some(output) = args.output.as_deref() {
            if args.format == OutputFormat::Summary {
                write_summary(&snapshot, Some(output))?;
            } else {
                write_json(&snapshot, Some(output))?;
            }
        }
    } else {
        apply_visibility(&mut snapshot, &args.common, &[]);
        if args.format == OutputFormat::Summary {
            write_summary(&snapshot, args.output.as_deref())?;
        } else {
            write_json(&snapshot, args.output.as_deref())?;
        }
    }
    if snapshot.scan.status == "partial" {
        std::process::exit(EXIT_PARTIAL);
    }
    Ok(())
}

pub(crate) fn scan_for_cli(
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
            eprintln!("loadglass: scan cancelled or timed out; no output was written");
            std::process::exit(EXIT_CANCELLED);
        }
        Err(error) => return Err(error.to_string()),
    };
    Ok(snapshot)
}

pub(crate) fn run_query(args: QueryArgs) -> Result<(), String> {
    crate::validate::or_exit(crate::validate::query(&args));
    let mut snapshot = if let Some(path) = args.input.as_deref() {
        read_snapshot(path)?
    } else {
        scan_for_cli(&args.common, &args.controls, args.progress)?
    };
    apply_visibility(&mut snapshot, &args.common, &[]);
    filter_snapshot(&mut snapshot, &args);
    match args.format {
        QueryOutputFormat::Json => write_json(&snapshot, args.output.as_deref())?,
        QueryOutputFormat::Table => {
            let snapshot = crate::util::clean_snapshot(snapshot.clone());
            let home = snapshot
                .scan
                .home
                .clone()
                .or_else(|| std::env::var("HOME").ok())
                .unwrap_or_default();
            write_query_table(&snapshot, &home, args.output.as_deref())?
        }
    }
    if snapshot.scan.status == "partial" {
        std::process::exit(EXIT_PARTIAL);
    }
    Ok(())
}

pub(crate) fn read_snapshot(path: &Path) -> Result<InventorySnapshot, String> {
    let mut data = Vec::new();
    if path == Path::new("-") {
        io::stdin()
            .read_to_end(&mut data)
            .map_err(|e| format!("could not read snapshot from stdin: {e}"))?;
    } else {
        data = fs::read(path)
            .map_err(|e| format!("could not read snapshot {}: {e}", path.display()))?;
    }
    let value: serde_json::Value =
        serde_json::from_slice(&data).map_err(|e| format!("invalid inventory snapshot: {e}"))?;
    // Judge the version before the shape: a newer or older schema reads as a
    // pile of unrelated "missing field" errors otherwise.
    match value.get("schemaVersion") {
        Some(version) if version.as_u64() == Some(u64::from(SCHEMA_VERSION)) => {}
        Some(version) => {
            let found = version.to_string();
            let hint = if version
                .as_u64()
                .is_some_and(|v| v > u64::from(SCHEMA_VERSION))
            {
                "it was written by a newer Loadglass; update this one"
            } else {
                "re-create it with `loadglass scan`"
            };
            return Err(format!(
                "unsupported snapshot schema {}; this Loadglass reads schema {SCHEMA_VERSION} ({hint})",
                crate::util::clean_text(&found)
            ));
        }
        None => return Err("invalid inventory snapshot: missing field `schemaVersion`".into()),
    }
    let snapshot: InventorySnapshot =
        serde_json::from_value(value).map_err(|e| format!("invalid inventory snapshot: {e}"))?;
    if snapshot.producer.name != PRODUCER_NAME {
        return Err(format!(
            "unsupported snapshot producer {}; expected {}",
            snapshot.producer.name, PRODUCER_NAME
        ));
    }
    Ok(snapshot)
}
