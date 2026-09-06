use inventory_core::InventorySnapshot;
use std::collections::BTreeSet;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum KindFilter {
    #[default]
    All,
    Source,
    Skill,
    Mcp,
    Plugin,
    Marketplace,
    Diagnostic,
}

impl KindFilter {
    pub const fn label(self) -> &'static str {
        match self {
            Self::All => "all",
            Self::Source => "source",
            Self::Skill => "skill",
            Self::Mcp => "mcp",
            Self::Plugin => "plugin",
            Self::Marketplace => "marketplace",
            Self::Diagnostic => "diagnostic",
        }
    }

    pub fn matches(self, kind: &str) -> bool {
        matches!(self, Self::All) || self.label() == kind
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Page {
    #[default]
    Overview,
    All,
    Skills,
    Mcps,
    Plugins,
    Marketplaces,
    Sources,
    Clients,
    Workspaces,
    Diagnostics,
}

impl Page {
    pub const ALL: [Self; 10] = [
        Self::Overview,
        Self::All,
        Self::Skills,
        Self::Mcps,
        Self::Plugins,
        Self::Marketplaces,
        Self::Sources,
        Self::Clients,
        Self::Workspaces,
        Self::Diagnostics,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Overview => "Overview",
            Self::All => "All",
            Self::Skills => "Skills",
            Self::Mcps => "MCP",
            Self::Plugins => "Plugins",
            Self::Marketplaces => "Marketplaces",
            Self::Sources => "Sources",
            Self::Clients => "Clients",
            Self::Workspaces => "Workspaces",
            Self::Diagnostics => "Diagnostics",
        }
    }

    pub const fn key(self) -> char {
        match self {
            Self::Overview => '1',
            Self::All => '2',
            Self::Skills => '3',
            Self::Mcps => '4',
            Self::Plugins => '5',
            Self::Marketplaces => '6',
            Self::Sources => '7',
            Self::Clients => '8',
            Self::Workspaces => '9',
            Self::Diagnostics => '0',
        }
    }

    pub const fn kind(self) -> Option<KindFilter> {
        match self {
            Self::Overview | Self::Clients | Self::Workspaces => None,
            Self::All => Some(KindFilter::All),
            Self::Skills => Some(KindFilter::Skill),
            Self::Mcps => Some(KindFilter::Mcp),
            Self::Plugins => Some(KindFilter::Plugin),
            Self::Marketplaces => Some(KindFilter::Marketplace),
            Self::Sources => Some(KindFilter::Source),
            Self::Diagnostics => Some(KindFilter::Diagnostic),
        }
    }

    pub fn from_key(key: char) -> Option<Self> {
        Self::ALL.into_iter().find(|page| page.key() == key)
    }

    pub fn next(self, delta: isize) -> Self {
        let index = Self::ALL.iter().position(|page| *page == self).unwrap_or(0) as isize;
        let next = (index + delta).rem_euclid(Self::ALL.len() as isize) as usize;
        Self::ALL[next]
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Facet {
    Client,
    Scope,
    Origin,
    Status,
    Transport,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Filters {
    pub client: Option<String>,
    pub scope: Option<String>,
    pub origin: Option<String>,
    pub status: Option<String>,
    pub transport: Option<String>,
}

impl Filters {
    pub fn active_count(&self) -> usize {
        [
            self.client.as_ref(),
            self.scope.as_ref(),
            self.origin.as_ref(),
            self.status.as_ref(),
            self.transport.as_ref(),
        ]
        .into_iter()
        .flatten()
        .count()
    }

    pub fn clear(&mut self) {
        *self = Self::default();
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub kind: String,
    pub category: String,
    pub id: String,
    pub name: String,
    pub client: String,
    pub scope: String,
    pub status: String,
    pub origin: String,
    pub workspace: String,
    pub transport: String,
    pub path: String,
    pub summary: String,
}

impl Row {
    fn matches_search(&self, query: &str) -> bool {
        if query.is_empty() {
            return true;
        }
        [
            self.kind.as_str(),
            self.category.as_str(),
            self.id.as_str(),
            self.name.as_str(),
            self.client.as_str(),
            self.scope.as_str(),
            self.status.as_str(),
            self.origin.as_str(),
            self.workspace.as_str(),
            self.transport.as_str(),
            self.path.as_str(),
            self.summary.as_str(),
        ]
        .iter()
        .any(|field| field.to_ascii_lowercase().contains(query))
    }

    fn matches_facets(&self, filters: &Filters) -> bool {
        filters
            .client
            .as_deref()
            .is_none_or(|value| self.client.eq_ignore_ascii_case(value))
            && filters
                .scope
                .as_deref()
                .is_none_or(|value| self.scope.eq_ignore_ascii_case(value))
            && filters
                .origin
                .as_deref()
                .is_none_or(|value| self.origin.eq_ignore_ascii_case(value))
            && filters
                .status
                .as_deref()
                .is_none_or(|value| self.status.eq_ignore_ascii_case(value))
            && filters
                .transport
                .as_deref()
                .is_none_or(|value| self.transport.eq_ignore_ascii_case(value))
    }
}

pub fn rows_for(snapshot: &InventorySnapshot) -> Vec<Row> {
    let mut rows = Vec::new();
    for source in &snapshot.sources {
        push_row(
            &mut rows,
            "source",
            &source.kind,
            &source.id,
            source.hint.as_deref().unwrap_or("Unnamed source"),
            &source.client,
            &source.scope,
            &source.status,
            &source.origin,
            source.workspace_name.as_deref().unwrap_or_default(),
            "",
            &source.path,
            source.hint.as_deref().unwrap_or_default(),
        );
    }
    for skill in &snapshot.skills {
        push_row(
            &mut rows,
            "skill",
            "",
            &skill.id,
            &skill.name,
            &skill.primary_client,
            &skill.scope,
            &skill.status,
            &skill.origin,
            skill.workspace_name.as_deref().unwrap_or_default(),
            "",
            &skill.path,
            &skill.summary,
        );
    }
    for mcp in &snapshot.mcps {
        let summary = format!(
            "{}{}{}",
            mcp.endpoint,
            if mcp.environment_keys.is_empty() {
                ""
            } else {
                " · env keys: "
            },
            if mcp.environment_keys.is_empty() {
                String::new()
            } else {
                mcp.environment_keys.join(", ")
            }
        );
        push_row(
            &mut rows,
            "mcp",
            "",
            &mcp.id,
            &mcp.name,
            &mcp.client,
            &mcp.scope,
            &mcp.status,
            &mcp.origin,
            mcp.workspace_name.as_deref().unwrap_or_default(),
            &mcp.transport,
            &mcp.path,
            &summary,
        );
    }
    for plugin in &snapshot.plugins {
        push_row(
            &mut rows,
            "plugin",
            "",
            &plugin.id,
            &plugin.name,
            &plugin.client,
            &plugin.scope,
            &plugin.status,
            &plugin.origin,
            "",
            "",
            &plugin.path,
            plugin.summary.as_deref().unwrap_or_default(),
        );
    }
    for marketplace in &snapshot.marketplaces {
        push_row(
            &mut rows,
            "marketplace",
            "",
            &marketplace.id,
            &marketplace.name,
            &marketplace.client,
            &marketplace.scope,
            &marketplace.status,
            &marketplace.origin,
            "",
            "",
            &marketplace.path,
            "",
        );
    }
    for diagnostic in &snapshot.diagnostics {
        push_row(
            &mut rows,
            "diagnostic",
            "",
            &diagnostic.id,
            &diagnostic.code,
            diagnostic.client.as_deref().unwrap_or_default(),
            "",
            &diagnostic.severity,
            "",
            "",
            "",
            &diagnostic.path,
            &diagnostic.message,
        );
    }
    rows
}

pub fn rows_for_page(snapshot: &InventorySnapshot, page: Page) -> Vec<Row> {
    let rows = rows_for(snapshot);
    match page {
        Page::Overview => Vec::new(),
        Page::Clients => client_rows(&rows),
        Page::Workspaces => workspace_rows(&rows),
        // Source descriptors describe the folders and files that were checked,
        // not inventory artifacts. Keep them on the dedicated Sources page so
        // provenance remains inspectable without making containers look like
        // skills or MCP servers in the mixed inventory.
        Page::All => rows
            .into_iter()
            .filter(|row| row.kind != "source")
            .collect(),
        _ => rows
            .into_iter()
            .filter(|row| page.kind().is_none_or(|kind| kind.matches(&row.kind)))
            .collect(),
    }
}

fn client_rows(rows: &[Row]) -> Vec<Row> {
    let clients = rows
        .iter()
        .filter(|row| !row.client.is_empty())
        .map(|row| row.client.clone())
        .collect::<BTreeSet<_>>();
    clients
        .into_iter()
        .map(|client| {
            let matches = rows
                .iter()
                .filter(|row| row.client == client)
                .collect::<Vec<_>>();
            let skills = matches.iter().filter(|row| row.kind == "skill").count();
            let mcps = matches.iter().filter(|row| row.kind == "mcp").count();
            let plugins = matches.iter().filter(|row| row.kind == "plugin").count();
            let diagnostics = matches
                .iter()
                .filter(|row| row.kind == "diagnostic")
                .count();
            Row {
                kind: "client".into(),
                category: "coverage".into(),
                id: format!("client:{client}"),
                name: client.clone(),
                client,
                scope: "mixed".into(),
                status: format!("{} records", matches.len()),
                origin: "coverage".into(),
                workspace: String::new(),
                transport: String::new(),
                path: String::new(),
                summary: format!(
                    "{skills} skills · {mcps} MCP · {plugins} plugins · {diagnostics} diagnostics"
                ),
            }
        })
        .collect()
}

fn workspace_rows(rows: &[Row]) -> Vec<Row> {
    let workspaces = rows
        .iter()
        .filter(|row| !row.workspace.is_empty())
        .map(|row| row.workspace.clone())
        .collect::<BTreeSet<_>>();
    workspaces
        .into_iter()
        .map(|workspace| {
            let matches = rows
                .iter()
                .filter(|row| row.workspace == workspace)
                .collect::<Vec<_>>();
            let skills = matches.iter().filter(|row| row.kind == "skill").count();
            let mcps = matches.iter().filter(|row| row.kind == "mcp").count();
            let clients = matches
                .iter()
                .filter_map(|row| (!row.client.is_empty()).then_some(row.client.as_str()))
                .collect::<BTreeSet<_>>()
                .len();
            Row {
                kind: "workspace".into(),
                category: "coverage".into(),
                id: format!("workspace:{workspace}"),
                name: workspace.clone(),
                client: format!("{clients} clients"),
                scope: "workspace".into(),
                status: format!("{} records", matches.len()),
                origin: "coverage".into(),
                workspace,
                transport: String::new(),
                path: String::new(),
                summary: format!("{skills} skills · {mcps} MCP configurations"),
            }
        })
        .collect()
}

pub fn filter_rows(rows: &[Row], kind: KindFilter, search: &str, filters: &Filters) -> Vec<Row> {
    let query = search.trim().to_ascii_lowercase();
    rows.iter()
        .filter(|row| {
            kind.matches(&row.kind) && row.matches_search(&query) && row.matches_facets(filters)
        })
        .cloned()
        .collect()
}

pub fn facet_values(rows: &[Row], facet: Facet) -> Vec<String> {
    let mut values = rows
        .iter()
        .filter_map(|row| {
            let value = match facet {
                Facet::Client => &row.client,
                Facet::Scope => &row.scope,
                Facet::Origin => &row.origin,
                Facet::Status => &row.status,
                Facet::Transport => &row.transport,
            };
            (!value.is_empty()).then_some(value.clone())
        })
        .collect::<Vec<_>>();
    values.sort_by_key(|value| value.to_ascii_lowercase());
    values.dedup_by(|left, right| left.eq_ignore_ascii_case(right));
    values
}

pub fn cycle_facet(rows: &[Row], filters: &mut Filters, facet: Facet) {
    let values = facet_values(rows, facet);
    let slot = match facet {
        Facet::Client => &mut filters.client,
        Facet::Scope => &mut filters.scope,
        Facet::Origin => &mut filters.origin,
        Facet::Status => &mut filters.status,
        Facet::Transport => &mut filters.transport,
    };
    if values.is_empty() {
        *slot = None;
        return;
    }
    let current_index = slot.as_deref().and_then(|current| {
        values
            .iter()
            .position(|value| value.eq_ignore_ascii_case(current))
    });
    *slot = match current_index {
        None => values.first().cloned(),
        Some(index) if index + 1 < values.len() => values.get(index + 1).cloned(),
        Some(_) => None,
    };
}

#[allow(clippy::too_many_arguments)]
fn push_row(
    rows: &mut Vec<Row>,
    kind: &str,
    category: &str,
    id: &str,
    name: &str,
    client: &str,
    scope: &str,
    status: &str,
    origin: &str,
    workspace: &str,
    transport: &str,
    path: &str,
    summary: &str,
) {
    rows.push(Row {
        kind: kind.into(),
        category: category.into(),
        id: id.into(),
        name: name.into(),
        client: client.into(),
        scope: scope.into(),
        status: status.into(),
        origin: origin.into(),
        workspace: workspace.into(),
        transport: transport.into(),
        path: path.into(),
        summary: summary.into(),
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(kind: &str, name: &str) -> Row {
        Row {
            kind: kind.into(),
            category: String::new(),
            id: format!("{kind}-id"),
            name: name.into(),
            client: "codex".into(),
            scope: "global".into(),
            status: "available".into(),
            origin: "native".into(),
            workspace: String::new(),
            transport: String::new(),
            path: "/tmp/item".into(),
            summary: String::new(),
        }
    }

    #[test]
    fn filtering_is_case_insensitive_and_facet_aware() {
        let rows = vec![row("skill", "Deploy Helper"), row("mcp", "Database")];
        let filters = Filters {
            client: Some("CODEX".into()),
            ..Filters::default()
        };
        let result = filter_rows(&rows, KindFilter::Skill, "deploy", &filters);
        assert_eq!(result.len(), 1);
        assert_eq!(result[0].name, "Deploy Helper");
        assert_eq!(
            filter_rows(&rows, KindFilter::All, "DATABASE", &Filters::default()).len(),
            1
        );
    }

    #[test]
    fn page_keys_and_facet_cycles_are_stable() {
        assert_eq!(Page::from_key('3'), Some(Page::Skills));
        assert_eq!(Page::Overview.next(-1), Page::Diagnostics);
        let rows = vec![row("skill", "One"), row("skill", "Two")];
        let mut filters = Filters::default();
        cycle_facet(&rows, &mut filters, Facet::Client);
        assert_eq!(filters.client.as_deref(), Some("codex"));
        cycle_facet(&rows, &mut filters, Facet::Client);
        assert!(filters.client.is_none());
    }

    #[test]
    fn all_page_hides_source_containers_but_sources_page_keeps_them() {
        let snapshot: InventorySnapshot = serde_json::from_str(
            r#"{
              "schemaVersion": 3,
              "producer": {"name":"skills-mcp","version":"0.1.0","os":"linux","arch":"x86_64"},
              "scan": {"status":"complete","startedAt":"2026-01-01T00:00:00Z","completedAt":"2026-01-01T00:00:01Z","cwd":"/tmp","workspaces":[],"limits":{"maxFileBytes":2000000,"maxEntriesPerSource":20000,"maxDepth":16,"timeoutMs":30000},"scannedSources":1},
              "sources": [{"id":"source-1","client":"codex","scope":"global","origin":"installer","kind":"skill","path":"/tmp/.codex/skills","canonicalPath":"/tmp/.codex/skills","sourcePrecedence":100,"status":"present","hint":"Codex user skills"}],
              "skills": [{"id":"skill-1","name":"Deploy","summary":"Deploys apps","primaryClient":"codex","compatibleClients":["codex"],"scope":"global","status":"available","path":"/tmp/.codex/skills/deploy/SKILL.md","canonicalPath":"/tmp/.codex/skills/deploy/SKILL.md","isSymlink":false,"origin":"installer","sourcePrecedence":100,"fingerprint":"skill-fingerprint"}],
              "mcps": [], "plugins": [], "marketplaces": [], "diagnostics": []
            }"#,
        )
        .expect("test snapshot should decode");

        let all = rows_for_page(&snapshot, Page::All);
        assert_eq!(
            all.iter().map(|row| row.kind.as_str()).collect::<Vec<_>>(),
            ["skill"]
        );
        assert_eq!(all[0].name, "Deploy");

        let sources = rows_for_page(&snapshot, Page::Sources);
        assert_eq!(sources.len(), 1);
        assert_eq!(sources[0].name, "Codex user skills");
    }
}
