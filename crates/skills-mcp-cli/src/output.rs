use crate::args::ProgressFormat;
use crate::util::atomic_write;
use inventory_core::{ControlRecord, InventorySnapshot, ProgressEvent};
use serde::Serialize;
use std::io::{self, IsTerminal, Write};
use std::path::Path;
use std::sync::Arc;

pub(crate) fn progress_callback(
    format: ProgressFormat,
) -> Arc<dyn Fn(ProgressEvent) + Send + Sync> {
    Arc::new(move |event| match format {
        ProgressFormat::Jsonl => {
            if let Ok(line) = serde_json::to_string(&event) {
                eprintln!("{line}");
            }
        }
        ProgressFormat::Human => {
            let path = event.path.as_deref().unwrap_or("");
            let message = event.message.as_deref().unwrap_or("");
            eprintln!("[{}] {} {} {}", event.phase, event.status, path, message);
        }
        // Interactive terminals get one animated status line that is cleared
        // when the scan ends; pipes and files stay clean.
        ProgressFormat::Auto => {
            if !io::stderr().is_terminal() {
                return;
            }
            const FRAMES: [&str; 10] = ["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"];
            let frame = FRAMES[event.completed.unwrap_or(0) % FRAMES.len()];
            let done = event.phase == "scan" && event.path.is_none();
            let mut stderr = io::stderr();
            if done || event.status == "cancelled" {
                let _ = write!(stderr, "\r\x1b[2K");
            } else {
                let step = event.message.as_deref().unwrap_or("");
                let _ = write!(stderr, "\r\x1b[2K{frame} Scanning sources {step}");
            }
            let _ = stderr.flush();
        }
        ProgressFormat::Off => {}
    })
}

pub(crate) fn write_json(
    snapshot: &InventorySnapshot,
    output: Option<&Path>,
) -> Result<(), String> {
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

pub(crate) fn write_summary(
    snapshot: &InventorySnapshot,
    output: Option<&Path>,
) -> Result<(), String> {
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
    let mut owners = std::collections::BTreeMap::<&str, usize>::new();
    for skill in &snapshot.skills {
        let owner = skill.control.as_ref().map_or("unknown", |control| {
            if control.state == "inactive" {
                "inactive"
            } else {
                control.installed_by.as_str()
            }
        });
        *owners.entry(owner).or_default() += 1;
    }
    let mut text = text;
    if !owners.is_empty() {
        let parts: Vec<String> = owners
            .iter()
            .map(|(owner, count)| format!("{owner} {count}"))
            .collect();
        text.push_str(&format!("skills by owner: {}\n", parts.join(", ")));
    }
    if let Some(path) = output {
        atomic_write(path, text.as_bytes())
    } else {
        print!("{text}");
        Ok(())
    }
}

pub(crate) fn write_query_table(
    snapshot: &InventorySnapshot,
    home: &str,
    output: Option<&Path>,
) -> Result<(), String> {
    let tilde = |path: &str| crate::human::short_path(path, home, &snapshot.scan.workspaces);
    let mut text = String::from(
        "KIND\tID\tNAME\tCLIENT\tSCOPE\tSTATUS\tTRANSPORT\tWORKSPACE\tORIGIN\tINSTALLED\tMARKETPLACE\tPATH\tOWNER\tSTATE\n",
    );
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
            installed: "",
            marketplace: "",
            path: &tilde(&source.path),
            control: None,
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
            installed: "",
            marketplace: "",
            path: &tilde(&skill.path),
            control: skill.control.as_ref(),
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
            installed: "",
            marketplace: "",
            path: &tilde(&mcp.path),
            control: mcp.control.as_ref(),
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
            installed: if plugin.is_installed { "yes" } else { "no" },
            marketplace: plugin.marketplace_name.as_deref().unwrap_or_default(),
            path: &tilde(&plugin.path),
            control: plugin.control.as_ref(),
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
            installed: "",
            marketplace: "",
            path: &tilde(&marketplace.path),
            control: None,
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
            installed: "",
            marketplace: "",
            path: &tilde(&diagnostic.path),
            control: None,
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
    installed: &'a str,
    marketplace: &'a str,
    path: &'a str,
    control: Option<&'a ControlRecord>,
}

fn query_table_row(row: QueryTableRow<'_>) -> String {
    format!(
        "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\n",
        table_cell(row.kind),
        table_cell(row.id),
        table_cell(row.name),
        table_cell(row.client),
        table_cell(row.scope),
        table_cell(row.status),
        table_cell(row.transport),
        table_cell(row.workspace),
        table_cell(row.origin),
        table_cell(row.installed),
        table_cell(row.marketplace),
        table_cell(row.path),
        table_cell(row.control.map_or("", |c| c.installed_by.as_str())),
        table_cell(row.control.map_or("", |c| c.state.as_str())),
    )
}

pub(crate) fn table_cell(value: &str) -> String {
    crate::util::clean_text(value)
}
