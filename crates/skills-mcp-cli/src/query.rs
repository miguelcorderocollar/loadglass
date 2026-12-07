use crate::args::{EvidenceMode, QueryArgs, QueryKind};
use inventory_core::{ControlRecord, InventorySnapshot};

pub(crate) fn filter_snapshot(snapshot: &mut InventorySnapshot, args: &QueryArgs) {
    filter_to_evidence(snapshot, args.evidence);
    let kind = args.kind;
    // Older snapshots may predate the availability rule. Do not re-expose
    // their synthetic missing-source rows through query or table output.
    snapshot
        .sources
        .retain(|record| !record.status.eq_ignore_ascii_case("missing"));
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
                    control: None,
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
        let mut clients = vec![record.primary_client.as_str()];
        clients.extend(record.compatible_clients.iter().map(String::as_str));
        let compatible_clients = record.compatible_clients.join(" ");
        kind_includes(kind, QueryKind::Skills)
            && matches_record(
                args,
                &QueryRecord {
                    id: &record.id,
                    clients: &clients,
                    scope: &record.scope,
                    status: &record.status,
                    origin: Some(&record.origin),
                    workspace_name: record.workspace_name.as_deref(),
                    transport: None,
                    control: record.control.as_ref(),
                    search_fields: &[
                        record.id.as_str(),
                        record.name.as_str(),
                        record.summary.as_str(),
                        record.primary_client.as_str(),
                        compatible_clients.as_str(),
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
                    control: record.control.as_ref(),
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
                    control: record.control.as_ref(),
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
                    control: None,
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
                    control: None,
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

fn filter_to_evidence(snapshot: &mut InventorySnapshot, mode: EvidenceMode) {
    // Query is the human-facing view over a complete snapshot. Keep the
    // complete scan output intact and select one evidence class only here.
    if mode == EvidenceMode::All {
        return;
    }

    snapshot.sources.retain(|record| match mode {
        EvidenceMode::Mine | EvidenceMode::Important => false,
        EvidenceMode::System => system_origin(&record.origin),
        EvidenceMode::Catalog => catalog_evidence("source", &record.origin, true),
        EvidenceMode::All => true,
    });
    snapshot.skills.retain(|record| match mode {
        EvidenceMode::Mine => mine(record.control.as_ref()),
        EvidenceMode::Important => important(&record.origin, record.control.as_ref()),
        EvidenceMode::System => system_origin(&record.origin),
        EvidenceMode::Catalog => catalog_evidence("skill", &record.origin, true),
        EvidenceMode::All => true,
    });
    snapshot.mcps.retain(|record| match mode {
        EvidenceMode::Mine => mine(record.control.as_ref()),
        EvidenceMode::Important => important(&record.origin, record.control.as_ref()),
        EvidenceMode::System => system_origin(&record.origin),
        EvidenceMode::Catalog => catalog_evidence("mcp", &record.origin, true),
        EvidenceMode::All => true,
    });
    snapshot.plugins.retain(|record| match mode {
        EvidenceMode::Mine => mine(record.control.as_ref()) && record.is_installed,
        EvidenceMode::Important => important(&record.origin, record.control.as_ref()),
        EvidenceMode::System => system_origin(&record.origin),
        EvidenceMode::Catalog => catalog_evidence("plugin", &record.origin, record.is_installed),
        EvidenceMode::All => true,
    });
    snapshot.marketplaces.retain(|record| match mode {
        EvidenceMode::Mine | EvidenceMode::Important => false,
        EvidenceMode::System => false,
        EvidenceMode::Catalog => catalog_evidence("marketplace", &record.origin, true),
        EvidenceMode::All => true,
    });
    // Diagnostics are actionable regardless of which evidence class they
    // describe, so every mode retains them.
}

fn catalog_evidence(kind: &str, origin: &str, is_installed: bool) -> bool {
    kind == "marketplace"
        || origin.eq_ignore_ascii_case("catalog")
        || origin.eq_ignore_ascii_case("marketplace")
        || (kind == "plugin" && !is_installed)
}

/// Records the user put on the machine themselves. Inactive (stale cache)
/// records never count.
fn mine(control: Option<&ControlRecord>) -> bool {
    control.is_some_and(|control| {
        control.state != "inactive"
            && matches!(
                control.installed_by.as_str(),
                "user" | "skills-cli" | "sync"
            )
    })
}

/// The default view: everything the user can act on. Prefer control
/// evidence; snapshots without it fall back to the legacy origin rule.
fn important(origin: &str, control: Option<&ControlRecord>) -> bool {
    match control {
        Some(control) => {
            control.state != "inactive"
                && !matches!(control.installed_by.as_str(), "harness" | "distro")
        }
        None => important_origin(origin),
    }
}

fn system_origin(origin: &str) -> bool {
    matches!(
        origin.to_ascii_lowercase().as_str(),
        "managed" | "system" | "builtin" | "built-in" | "runtime" | "runtime-only" | "remote"
    )
}

fn important_origin(origin: &str) -> bool {
    !matches!(
        origin.to_ascii_lowercase().as_str(),
        "managed"
            | "system"
            | "builtin"
            | "built-in"
            | "catalog"
            | "runtime"
            | "runtime-only"
            | "remote"
            | "marketplace"
    )
}

fn kind_includes(selected: QueryKind, candidate: QueryKind) -> bool {
    selected == QueryKind::All || selected == candidate
}

pub(crate) struct QueryRecord<'a> {
    pub(crate) id: &'a str,
    pub(crate) clients: &'a [&'a str],
    pub(crate) scope: &'a str,
    pub(crate) status: &'a str,
    pub(crate) origin: Option<&'a str>,
    pub(crate) workspace_name: Option<&'a str>,
    pub(crate) transport: Option<&'a str>,
    pub(crate) control: Option<&'a ControlRecord>,
    pub(crate) search_fields: &'a [&'a str],
}

pub(crate) fn matches_record(args: &QueryArgs, record: &QueryRecord<'_>) -> bool {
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
    let installed_by = record.control.map_or("", |c| c.installed_by.as_str());
    if !matches_any(&args.installed_by, &[installed_by]) {
        return false;
    }
    let state = record.control.map_or("", |c| c.state.as_str());
    if !matches_any(&args.control_state, &[state]) {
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
