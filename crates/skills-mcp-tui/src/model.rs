use inventory_core::InventorySnapshot;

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

    pub const fn next(self) -> Self {
        match self {
            Self::All => Self::Source,
            Self::Source => Self::Skill,
            Self::Skill => Self::Mcp,
            Self::Mcp => Self::Plugin,
            Self::Plugin => Self::Marketplace,
            Self::Marketplace => Self::Diagnostic,
            Self::Diagnostic => Self::All,
        }
    }

    pub fn matches(self, kind: &str) -> bool {
        matches!(self, Self::All) || self.label() == kind
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub kind: String,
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
}

pub fn rows_for(snapshot: &InventorySnapshot) -> Vec<Row> {
    let mut rows = Vec::new();
    for source in &snapshot.sources {
        push_row(
            &mut rows,
            "source",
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
        push_row(
            &mut rows,
            "mcp",
            &mcp.id,
            &mcp.name,
            &mcp.client,
            &mcp.scope,
            &mcp.status,
            &mcp.origin,
            mcp.workspace_name.as_deref().unwrap_or_default(),
            &mcp.transport,
            &mcp.path,
            &mcp.endpoint,
        );
    }
    for plugin in &snapshot.plugins {
        push_row(
            &mut rows,
            "plugin",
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

pub fn filter_rows(rows: &[Row], kind: KindFilter, search: &str) -> Vec<Row> {
    let query = search.trim().to_ascii_lowercase();
    rows.iter()
        .filter(|row| kind.matches(&row.kind) && row.matches_search(&query))
        .cloned()
        .collect()
}

#[allow(clippy::too_many_arguments)]
fn push_row(
    rows: &mut Vec<Row>,
    kind: &str,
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
    fn filtering_is_case_insensitive_and_kind_aware() {
        let rows = vec![row("skill", "Deploy Helper"), row("mcp", "Database")];
        let result = filter_rows(&rows, KindFilter::Skill, "deploy");
        assert_eq!(result.len(), 1);
        assert_eq!(result[0].name, "Deploy Helper");
        assert!(filter_rows(&rows, KindFilter::All, "DATABASE").len() == 1);
    }
}
