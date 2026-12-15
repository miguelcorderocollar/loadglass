use inventory_core::{ControlRecord, InventorySnapshot, SkillRecord};
use std::collections::{BTreeMap, BTreeSet};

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
    Overview,
    All,
    #[default]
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
    /// Primary kind tabs, in the plugin's order (number keys 1–5).
    pub const KINDS: [Self; 5] = [
        Self::Skills,
        Self::Mcps,
        Self::Plugins,
        Self::Marketplaces,
        Self::Diagnostics,
    ];

    /// Secondary views, reached from the `g` menu.
    pub const VIEWS: [Self; 5] = [
        Self::Overview,
        Self::All,
        Self::Sources,
        Self::Clients,
        Self::Workspaces,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Overview => "Overview",
            Self::All => "All records",
            Self::Skills => "Skills",
            Self::Mcps => "MCP",
            Self::Plugins => "Plugins",
            Self::Marketplaces => "Catalogs",
            Self::Sources => "Sources",
            Self::Clients => "Clients",
            Self::Workspaces => "Workspaces",
            Self::Diagnostics => "Issues",
        }
    }

    /// Number key for kind tabs, letter in the `g` menu for views.
    pub const fn key(self) -> char {
        match self {
            Self::Skills => '1',
            Self::Mcps => '2',
            Self::Plugins => '3',
            Self::Marketplaces => '4',
            Self::Diagnostics => '5',
            Self::Overview => 'o',
            Self::All => 'a',
            Self::Sources => 's',
            Self::Clients => 'c',
            Self::Workspaces => 'w',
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

    /// Record kind id listed by a kind tab.
    pub const fn kind_id(self) -> &'static str {
        match self {
            Self::Skills => "skill",
            Self::Mcps => "mcp",
            Self::Plugins => "plugin",
            Self::Marketplaces => "marketplace",
            Self::Diagnostics => "diagnostic",
            _ => "",
        }
    }

    pub fn is_kind(self) -> bool {
        Self::KINDS.contains(&self)
    }

    /// Whether the page lists records that carry an owner group.
    pub const fn has_owners(self) -> bool {
        matches!(self, Self::All | Self::Skills | Self::Mcps | Self::Plugins)
    }

    pub fn from_key(key: char) -> Option<Self> {
        Self::KINDS.into_iter().find(|page| page.key() == key)
    }

    pub fn from_view_key(key: char) -> Option<Self> {
        Self::VIEWS.into_iter().find(|page| page.key() == key)
    }

    /// Next kind tab; a secondary view returns to the first or last kind.
    pub fn next(self, delta: isize) -> Self {
        let Some(index) = Self::KINDS.iter().position(|page| *page == self) else {
            return if delta < 0 {
                Self::KINDS[Self::KINDS.len() - 1]
            } else {
                Self::KINDS[0]
            };
        };
        let next = (index as isize + delta).rem_euclid(Self::KINDS.len() as isize) as usize;
        Self::KINDS[next]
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

/// Owner groups, in display order. Ids, labels and titles match the CLI human
/// output (`group_of`) and the Omarchy plugin (`ownerOf`); see
/// docs/vocabulary.md.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum Owner {
    #[default]
    Mine,
    Account,
    Plugin,
    Harness,
    Distro,
    Unknown,
    Inactive,
    All,
}

impl Owner {
    pub const ALL: [Self; 8] = [
        Self::Mine,
        Self::Account,
        Self::Plugin,
        Self::Harness,
        Self::Distro,
        Self::Unknown,
        Self::Inactive,
        Self::All,
    ];

    pub const fn id(self) -> &'static str {
        match self {
            Self::Mine => "mine",
            Self::Account => "account",
            Self::Plugin => "plugin",
            Self::Harness => "harness",
            Self::Distro => "distro",
            Self::Unknown => "unknown",
            Self::Inactive => "inactive",
            Self::All => "all",
        }
    }

    /// Tab label, from the shared owner groups (`inventory_core::OWNER_GROUPS`).
    pub fn label(self) -> &'static str {
        match self {
            Self::All => "All",
            owner => owner.group().map_or("", |group| group.label),
        }
    }

    /// Section title, from the shared owner groups.
    pub fn title(self) -> &'static str {
        match self {
            Self::All => "Everything",
            owner => owner.group().map_or("", |group| group.title),
        }
    }

    fn group(self) -> Option<&'static inventory_core::OwnerGroup> {
        inventory_core::OWNER_GROUPS
            .iter()
            .find(|group| group.id == self.id())
    }

    /// Accepts group ids (`mine`), tab labels (`Yours`, `Built-in`) and the
    /// legacy evidence-mode names the plugin also migrates.
    pub fn parse(value: &str) -> Option<Self> {
        let value = value.trim().to_ascii_lowercase();
        match value.as_str() {
            "important" | "user" | "yours" => return Some(Self::Mine),
            "system" | "built-in" | "builtin" => return Some(Self::Harness),
            "catalog" => return Some(Self::Inactive),
            "other" => return Some(Self::Unknown),
            "plugins" | "from plugins" | "from-plugins" => return Some(Self::Plugin),
            _ => {}
        }
        Self::ALL.into_iter().find(|owner| owner.id() == value)
    }

    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|owner| owner.id() == id)
    }

    pub fn rank(id: &str) -> usize {
        Self::ALL
            .iter()
            .position(|owner| owner.id() == id)
            .unwrap_or(Self::ALL.len())
    }

    pub fn next(self, delta: isize) -> Self {
        let index = Self::ALL
            .iter()
            .position(|owner| *owner == self)
            .unwrap_or(0) as isize;
        Self::ALL[(index + delta).rem_euclid(Self::ALL.len() as isize) as usize]
    }

    pub fn matches(self, row: &Row) -> bool {
        if row.owner.is_empty() {
            return true;
        }
        match self {
            Self::All => row.owner != "inactive",
            owner => row.owner == owner.id(),
        }
    }
}

/// Kinds that carry ownership and control evidence.
pub fn has_owner(kind: &str) -> bool {
    matches!(kind, "skill" | "mcp" | "plugin")
}

/// Same mapping as `group_of` in the CLI and `ownerOf` in the plugin,
/// including the plugin's fallback for snapshots without `control`.
pub fn owner_of(
    kind: &str,
    control: Option<&ControlRecord>,
    origin: &str,
    is_installed: bool,
) -> &'static str {
    if !has_owner(kind) {
        return "";
    }
    if let Some(control) = control {
        // The scan's `control.group` (derived the same way for older
        // snapshots).
        return Owner::from_id(control.owner_group()).map_or("unknown", Owner::id);
    }
    let origin = origin.to_ascii_lowercase();
    if kind == "plugin" && !is_installed {
        return "inactive";
    }
    match origin.as_str() {
        "native" | "installer" | "shared" | "authorized" => "mine",
        "plugin" => "plugin",
        "managed" => "harness",
        "system" => "distro",
        _ => "unknown",
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Location {
    pub id: String,
    pub path: String,
    pub canonical_path: String,
    pub is_symlink: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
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
    pub installed: Option<bool>,
    pub marketplace: String,
    pub path: String,
    pub summary: String,
    /// Owner group id (`mine`, `plugin`, …); empty for kinds without owners.
    pub owner: String,
    /// `active`, `disabled`, `inactive`, or `installed`; empty when unknown.
    pub state: String,
    pub control: Option<ControlRecord>,
    /// Every client that reads this record (grouped skill copies included).
    pub clients: Vec<String>,
    /// Every path that reaches this record; one entry for ungrouped records.
    pub locations: Vec<Location>,
    pub endpoint: String,
    pub environment_keys: Vec<String>,
    pub has_secret_risk: bool,
    pub recovery: String,
    /// List section header, set by [`filter_rows`].
    pub section: String,
    /// Clients that read a shared copy (`~/.agents`), besides `clients`.
    pub compatible: Vec<String>,
    /// Clients this record was placed for that are not installed here
    /// (Omarchy seeds `~/.pi/agent/skills` whether or not Pi is installed).
    pub absent: Vec<String>,
    /// Estimated (always loaded, when used) tokens of a skill.
    pub context: Option<(u64, u64)>,
    /// Distinct loaded files sharing this skill name, and how they differ.
    pub copy_count: usize,
    pub drift: String,
    /// Lockfile provenance: where the `skills` CLI installed it from.
    pub lock_source: String,
    pub lock_file: String,
    pub lock_hash: String,
    /// `global` or `project` lock of the `skills` CLI.
    pub lock_scope: String,
    /// `updatedAt` / `installedAt` from the `skills` CLI lock (RFC 3339, as
    /// recorded); empty when the lock has none.
    pub lock_updated: String,
    pub lock_installed: String,
    /// What a plugin brings, as in the CLI's `plugin_contents`: `7 skills`,
    /// `1 MCP server`, then declared parts (`LSP servers`, `commands`…).
    pub parts: Vec<String>,
    /// Declared version of a skill or plugin; empty when none.
    pub version: String,
    /// 0 for a listed record; 1 for what an open plugin brings (Plugins).
    pub depth: u8,
}

/// What a plugin brings that has no row of its own (agents, commands,
/// hooks): its parts without the scanned skill and MCP server counts.
pub fn plugin_extras(row: &Row) -> Vec<String> {
    row.parts
        .iter()
        .filter(|part| !part.starts_with(|c: char| c.is_ascii_digit()))
        .cloned()
        .collect()
}

impl Row {
    fn matches_search(&self, query: &str) -> bool {
        if query.is_empty() {
            return true;
        }
        let installer = self
            .control
            .as_ref()
            .and_then(|control| control.installer.as_deref())
            .unwrap_or_default();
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
            self.marketplace.as_str(),
            self.path.as_str(),
            self.summary.as_str(),
            self.endpoint.as_str(),
            installer,
        ]
        .iter()
        .chain(
            self.clients
                .iter()
                .map(String::as_str)
                .collect::<Vec<_>>()
                .iter(),
        )
        .chain(
            self.locations
                .iter()
                .map(|location| location.path.as_str())
                .collect::<Vec<_>>()
                .iter(),
        )
        .any(|field| field.to_ascii_lowercase().contains(query))
    }

    fn matches_facets(&self, filters: &Filters) -> bool {
        filters.client.as_deref().is_none_or(|value| {
            self.client.eq_ignore_ascii_case(value)
                || self
                    .clients
                    .iter()
                    .chain(&self.compatible)
                    .any(|client| client.eq_ignore_ascii_case(value))
        }) && filters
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

    pub fn installer(&self) -> &str {
        self.control
            .as_ref()
            .and_then(|control| control.installer.as_deref())
            .unwrap_or_default()
    }

    pub fn plugin_id(&self) -> &str {
        self.control
            .as_ref()
            .and_then(|control| control.plugin_id.as_deref())
            .unwrap_or_default()
    }
}

fn state_of(control: Option<&ControlRecord>, status: &str, owner: &str) -> String {
    if let Some(control) = control {
        return control.state.clone();
    }
    if status == "disabled" {
        "disabled".into()
    } else if owner == "inactive" {
        "inactive".into()
    } else {
        "active".into()
    }
}

fn skill_group_key(skill: &SkillRecord) -> String {
    if let Some(content) = skill
        .content_fingerprint
        .as_deref()
        .filter(|v| !v.is_empty())
    {
        return format!("content:{content}");
    }
    if !skill.canonical_path.is_empty() {
        return format!("target:{}", skill.canonical_path);
    }
    format!("occurrence:{}", skill.id)
}

/// One row per distinct skill content, like the plugin: copies and symlinks
/// of the same `SKILL.md` become locations of one record. The occurrence with
/// the most specific owner (yours before distro before stale cache) leads.
fn skill_rows(skills: &[SkillRecord]) -> Vec<Row> {
    let mut order: Vec<String> = Vec::new();
    let mut groups: BTreeMap<String, Vec<&SkillRecord>> = BTreeMap::new();
    for skill in skills {
        let key = skill_group_key(skill);
        if !groups.contains_key(&key) {
            order.push(key.clone());
        }
        groups.entry(key).or_default().push(skill);
    }
    let owner =
        |skill: &SkillRecord| owner_of("skill", skill.control.as_ref(), &skill.origin, true);
    order
        .iter()
        .filter_map(|key| groups.get(key))
        .filter_map(|group| {
            let primary = group
                .iter()
                .copied()
                .min_by_key(|skill| Owner::rank(owner(skill)))?;
            let clients = group
                .iter()
                .map(|skill| skill.primary_client.clone())
                .filter(|client| !client.is_empty())
                .collect::<BTreeSet<_>>()
                .into_iter()
                .collect::<Vec<_>>();
            let mut locations = group
                .iter()
                .map(|skill| Location {
                    id: skill.id.clone(),
                    path: skill.path.clone(),
                    canonical_path: skill.canonical_path.clone(),
                    is_symlink: skill.is_symlink,
                })
                .collect::<Vec<_>>();
            locations.sort_by(|left, right| left.path.cmp(&right.path));
            locations.dedup_by(|left, right| left.path == right.path);
            let owner = owner(primary);
            let mut compatible = group
                .iter()
                .flat_map(|skill| skill.compatible_clients.iter().cloned())
                .filter(|client| !clients.contains(client))
                .collect::<Vec<_>>();
            compatible.sort();
            compatible.dedup();
            let lock = group
                .iter()
                .find_map(|skill| skill.lockfile_provenance.as_ref());
            Some(Row {
                kind: "skill".into(),
                id: primary.id.clone(),
                name: primary.name.clone(),
                client: primary.primary_client.clone(),
                scope: primary.scope.clone(),
                status: primary.status.clone(),
                origin: primary.origin.clone(),
                workspace: primary.workspace_name.clone().unwrap_or_default(),
                path: primary.path.clone(),
                summary: primary.summary.clone(),
                owner: owner.into(),
                state: state_of(primary.control.as_ref(), &primary.status, owner),
                control: primary.control.clone(),
                clients,
                locations,
                compatible,
                context: primary
                    .context_cost
                    .as_ref()
                    .map(|cost| (cost.always_on_tokens, cost.full_tokens)),
                copy_count: primary.group.as_ref().map_or(1, |g| g.copy_count),
                drift: primary
                    .group
                    .as_ref()
                    .map_or_else(|| "none".into(), |g| g.drift.clone()),
                lock_source: lock
                    .and_then(|l| l.source_url.clone().or_else(|| l.source.clone()))
                    .unwrap_or_default(),
                lock_file: lock.map(|l| l.lockfile_path.clone()).unwrap_or_default(),
                lock_hash: lock.and_then(|l| l.hash_status.clone()).unwrap_or_default(),
                lock_scope: lock.and_then(|l| l.lock_scope.clone()).unwrap_or_default(),
                lock_updated: lock.and_then(|l| l.updated_at.clone()).unwrap_or_default(),
                lock_installed: lock
                    .and_then(|l| l.installed_at.clone())
                    .unwrap_or_default(),
                version: primary.version.clone().unwrap_or_default(),
                ..Row::default()
            })
        })
        .collect()
}

fn single_location(id: &str, path: &str) -> Vec<Location> {
    if path.is_empty() {
        return Vec::new();
    }
    vec![Location {
        id: id.into(),
        path: path.into(),
        ..Location::default()
    }]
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
    rows.extend(skill_rows(&snapshot.skills));
    for mcp in &snapshot.mcps {
        let owner = owner_of("mcp", mcp.control.as_ref(), &mcp.origin, true);
        rows.push(Row {
            kind: "mcp".into(),
            id: mcp.id.clone(),
            name: mcp.name.clone(),
            client: mcp.client.clone(),
            scope: mcp.scope.clone(),
            status: mcp.status.clone(),
            origin: mcp.origin.clone(),
            workspace: mcp.workspace_name.clone().unwrap_or_default(),
            transport: mcp.transport.clone(),
            path: mcp.path.clone(),
            summary: mcp.endpoint.clone(),
            owner: owner.into(),
            state: state_of(mcp.control.as_ref(), &mcp.status, owner),
            control: mcp.control.clone(),
            clients: vec![mcp.client.clone()],
            locations: single_location(&mcp.id, &mcp.path),
            endpoint: mcp.endpoint.clone(),
            environment_keys: mcp.environment_keys.clone(),
            has_secret_risk: mcp.has_secret_risk,
            ..Row::default()
        });
    }
    let mut children: BTreeMap<&str, (usize, usize)> = BTreeMap::new();
    for id in snapshot
        .skills
        .iter()
        .filter_map(|skill| skill.control.as_ref()?.plugin_id.as_deref())
    {
        children.entry(id).or_default().0 += 1;
    }
    for id in snapshot
        .mcps
        .iter()
        .filter_map(|mcp| mcp.control.as_ref()?.plugin_id.as_deref())
    {
        children.entry(id).or_default().1 += 1;
    }
    for plugin in &snapshot.plugins {
        let (skills, mcps) = children
            .get(plugin.id.as_str())
            .copied()
            .unwrap_or_default();
        let owner = owner_of(
            "plugin",
            plugin.control.as_ref(),
            &plugin.origin,
            plugin.is_installed,
        );
        rows.push(Row {
            kind: "plugin".into(),
            id: plugin.id.clone(),
            name: plugin.name.clone(),
            client: plugin.client.clone(),
            scope: plugin.scope.clone(),
            status: plugin.status.clone(),
            origin: plugin.origin.clone(),
            workspace: plugin.workspace_name.clone().unwrap_or_default(),
            installed: Some(plugin.is_installed),
            marketplace: plugin.marketplace_name.clone().unwrap_or_default(),
            path: plugin.path.clone(),
            summary: plugin.summary.clone().unwrap_or_default(),
            owner: owner.into(),
            state: state_of(plugin.control.as_ref(), &plugin.status, owner),
            control: plugin.control.clone(),
            clients: vec![plugin.client.clone()],
            locations: single_location(&plugin.id, &plugin.path),
            parts: plugin_parts(skills, mcps, &plugin.capabilities),
            version: plugin.version.clone().unwrap_or_default(),
            ..Row::default()
        });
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
        if let Some(row) = rows.last_mut() {
            row.recovery = diagnostic.recovery.clone().unwrap_or_default();
        }
    }
    // Compatible clients that are not installed here get no mark and are
    // never a filter choice.
    let installed = installed_clients(snapshot);
    if !installed.is_empty() {
        for row in &mut rows {
            row.compatible.retain(|client| installed.contains(client));
            let (kept, absent): (Vec<String>, Vec<String>) =
                row.clients.drain(..).partition(|client| {
                    client.is_empty()
                        || client == "shared"
                        || client == "omarchy"
                        || installed.contains(client)
                });
            row.clients = kept;
            // A hidden agent (ADR-021) is neither marked nor "not installed".
            row.absent = absent
                .into_iter()
                .filter(|client| !snapshot.scan.hidden_clients.contains(client))
                .collect();
        }
    }
    rows
}

/// Clients installed on this machine: the snapshot's `detectedClients`, or
/// in older snapshots the clients of present sources. Never `shared`.
pub fn installed_clients(snapshot: &InventorySnapshot) -> BTreeSet<String> {
    if !snapshot.scan.detected_clients.is_empty() {
        return snapshot.scan.detected_clients.iter().cloned().collect();
    }
    snapshot
        .sources
        .iter()
        .filter(|source| source.status == "present" && source.client != "shared")
        .map(|source| source.client.clone())
        .collect()
}

fn plural(count: usize, noun: &str) -> String {
    if count == 1 {
        format!("1 {noun}")
    } else {
        format!("{count} {noun}s")
    }
}

/// What a plugin brings: scanned skills and MCP servers by count, then the
/// parts its folders or manifest declare that are not itemized. Mirrors the
/// CLI's `plugin_contents`; zero counts are left out.
pub fn plugin_parts(skills: usize, mcps: usize, capabilities: &[String]) -> Vec<String> {
    let mut parts = Vec::new();
    if skills > 0 {
        parts.push(plural(skills, "skill"));
    }
    if mcps > 0 {
        parts.push(plural(mcps, "MCP server"));
    }
    for capability in capabilities {
        if matches!(capability.as_str(), "Skills" | "MCP servers") {
            continue;
        }
        let label = if capability.starts_with("LSP") {
            capability.clone()
        } else {
            capability.to_lowercase()
        };
        if !parts.contains(&label) {
            parts.push(label);
        }
    }
    parts
}

pub fn rows_for_page(snapshot: &InventorySnapshot, page: Page) -> Vec<Row> {
    let rows = rows_for(snapshot);
    match page {
        Page::Overview => Vec::new(),
        Page::Clients => client_rows(&rows),
        Page::Workspaces => workspace_rows(&rows),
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
                installed: None,
                marketplace: String::new(),
                path: String::new(),
                summary: format!(
                    "{skills} skills · {mcps} MCP · {plugins} plugins · {diagnostics} diagnostics"
                ),
                ..Row::default()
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
                installed: None,
                marketplace: String::new(),
                path: String::new(),
                summary: format!("{skills} skills · {mcps} MCP configurations"),
                ..Row::default()
            }
        })
        .collect()
}

pub fn filter_rows(
    rows: &[Row],
    kind: KindFilter,
    owner: Owner,
    search: &str,
    filters: &Filters,
) -> Vec<Row> {
    let query = search.trim().to_ascii_lowercase();
    let mut visible = rows
        .iter()
        .filter(|row| {
            kind.matches(&row.kind)
                && owner.matches(row)
                && row.matches_search(&query)
                && row.matches_facets(filters)
        })
        .cloned()
        .collect::<Vec<_>>();
    for row in &mut visible {
        row.section = section_for(row, owner);
    }
    // Stable: keeps the kind order of the snapshot, then groups by owner and
    // section exactly like the plugin list.
    visible.sort_by(|left, right| {
        kind_rank(&left.kind)
            .cmp(&kind_rank(&right.kind))
            .then_with(|| Owner::rank(&left.owner).cmp(&Owner::rank(&right.owner)))
            .then_with(|| left.section.cmp(&right.section))
            .then_with(|| {
                if has_owner(&left.kind) {
                    left.name
                        .to_ascii_lowercase()
                        .cmp(&right.name.to_ascii_lowercase())
                } else {
                    std::cmp::Ordering::Equal
                }
            })
    });
    visible
}

fn kind_rank(kind: &str) -> usize {
    [
        "source",
        "skill",
        "mcp",
        "plugin",
        "marketplace",
        "diagnostic",
    ]
    .iter()
    .position(|value| *value == kind)
    .unwrap_or(usize::MAX)
}

/// Section header: owner groups when showing everything, and the plugin
/// name plus client when browsing plugin-provided or built-in records.
pub fn section_for(row: &Row, owner: Owner) -> String {
    if !has_owner(&row.kind) {
        return String::new();
    }
    match owner {
        Owner::All => Owner::from_id(&row.owner)
            .map(Owner::title)
            .unwrap_or_default()
            .into(),
        Owner::Plugin | Owner::Harness | Owner::Inactive
            if row.kind != "plugin" && !row.installer().is_empty() =>
        {
            let client = client_label(&row.client);
            let source = if row.plugin_id().is_empty() {
                client_label(row.installer())
            } else {
                format!("{} plugin", row.installer())
            };
            if source == client {
                client
            } else {
                format!("{source} · {client}")
            }
        }
        _ => String::new(),
    }
}

/// Per-owner counts for the owner tabs, over rows that carry an owner and
/// match the current search and facets (so the tabs show where matches are).
pub fn owner_counts(rows: &[Row], search: &str, filters: &Filters) -> Vec<(Owner, usize)> {
    let query = search.trim().to_ascii_lowercase();
    let matching = rows
        .iter()
        .filter(|row| {
            has_owner(&row.kind) && row.matches_search(&query) && row.matches_facets(filters)
        })
        .collect::<Vec<_>>();
    Owner::ALL
        .into_iter()
        .map(|owner| {
            let count = matching.iter().filter(|row| owner.matches(row)).count();
            (owner, count)
        })
        .collect()
}

/// Per-kind counts for the kind tabs. Owned kinds count the current owner
/// group; catalogs and issues have no owner. Search and facets apply.
pub fn kind_counts(
    records: &[Row],
    owner: Owner,
    search: &str,
    filters: &Filters,
) -> Vec<(Page, usize)> {
    let query = search.trim().to_ascii_lowercase();
    Page::KINDS
        .into_iter()
        .map(|page| {
            let count = records
                .iter()
                .filter(|row| {
                    row.kind == page.kind_id()
                        && (!has_owner(&row.kind) || owner.matches(row))
                        && row.matches_search(&query)
                        && row.matches_facets(filters)
                })
                .count();
            (page, count)
        })
        .collect()
}

/// Records actually in effect among `rows`: loaded by the chosen client when
/// an effective view is active, otherwise owned records whose state is
/// `active`. Rows without ownership (catalogs, issues) are not counted.
pub fn active_count(rows: &[Row], loaded: Option<&dyn Fn(&Row) -> bool>) -> usize {
    rows.iter()
        .filter(|row| has_owner(&row.kind))
        .filter(|row| match loaded {
            Some(loaded) => loaded(row),
            None => row.state.is_empty() || row.state == "active",
        })
        .count()
}

/// Estimated always-on context of the skills in `rows`, like the plugin
/// footer: " · ~1.2k tokens always loaded". Empty without estimates.
pub fn context_summary(rows: &[Row]) -> String {
    let tokens = rows
        .iter()
        .filter(|row| row.kind == "skill" && row.owner != "inactive")
        .filter_map(|row| row.context.map(|(always, _)| always))
        .collect::<Vec<_>>();
    if tokens.is_empty() {
        return String::new();
    }
    let total: u64 = tokens.iter().sum();
    let text = if total >= 1000 {
        let tenths = (total + 50) / 100;
        if tenths % 10 == 0 {
            format!("{}k", tenths / 10)
        } else {
            format!("{}.{}k", tenths / 10, tenths % 10)
        }
    } else {
        total.to_string()
    };
    format!(" · ~{text} tokens always loaded")
}

/// When a search finds nothing under the current kind and owner, where it
/// does match: "2 skills · 1 in other owner groups". Empty otherwise.
pub fn search_elsewhere(
    records: &[Row],
    kind: &str,
    owner: Owner,
    search: &str,
    filters: &Filters,
) -> String {
    let query = search.trim().to_ascii_lowercase();
    if query.is_empty() {
        return String::new();
    }
    let mut by_kind: BTreeMap<&str, usize> = BTreeMap::new();
    let mut other_owners = 0;
    for row in records {
        if !row.matches_search(&query) || !row.matches_facets(filters) {
            continue;
        }
        let owner_ok = !has_owner(&row.kind) || owner.matches(row);
        if row.kind != kind {
            if owner_ok {
                *by_kind.entry(row.kind.as_str()).or_default() += 1;
            }
        } else if !owner_ok {
            other_owners += 1;
        }
    }
    let mut parts = Vec::new();
    for (kind, noun) in [
        ("skill", "skill"),
        ("mcp", "MCP server"),
        ("plugin", "plugin"),
        ("marketplace", "catalog"),
        ("diagnostic", "issue"),
    ] {
        let count = by_kind.get(kind).copied().unwrap_or(0);
        if count > 0 {
            parts.push(format!(
                "{count} {noun}{}",
                if count == 1 { "" } else { "s" }
            ));
        }
    }
    if other_owners > 0 {
        parts.push(format!("{other_owners} in other owner groups"));
    }
    parts.join(" · ")
}

// ------------------------------------------------------------------ labels
// Wording shared with the plugin inspector (InventoryModel.qml).

/// Display name of a client, from the shared agent list
/// (`inventory_core::AGENTS`, also `scan.clients`).
pub fn client_label(value: &str) -> String {
    match value.to_ascii_lowercase().as_str() {
        "shared" | "omarchy" => "Shared".into(),
        id => inventory_core::agent_info(id).map_or_else(|| value.into(), |a| a.label.into()),
    }
}

pub fn kind_label(kind: &str) -> &str {
    match kind {
        "skill" => "Skill",
        "mcp" => "MCP server",
        "plugin" => "Plugin",
        "marketplace" => "Catalog",
        "diagnostic" => "Issue",
        other => other,
    }
}

pub fn state_label(state: &str) -> &'static str {
    match state {
        "active" => "Active",
        "disabled" => "Disabled",
        "inactive" => "Inactive",
        "installed" => "Installed",
        _ => "",
    }
}

pub fn owner_sentence(row: &Row) -> String {
    let Some(control) = &row.control else {
        return String::new();
    };
    let installer = control.installer.as_deref().unwrap_or_default();
    match control.installed_by.as_str() {
        "user" => match control.linked_from.as_deref() {
            Some(from) => format!("You, linked from {from}"),
            // No link, lock, or plugin explains a skill of yours: put there by hand.
            None if row.kind == "skill" && row.lock_source.is_empty() => "You, by hand".into(),
            None => "You".into(),
        },
        "skills-cli" if !row.lock_source.is_empty() => {
            format!("You, with the skills CLI ({})", row.lock_source)
        }
        "skills-cli" => "You, with the skills CLI".into(),
        "sync" => format!(
            "Synced from {}",
            if installer.is_empty() {
                "your account"
            } else {
                installer
            }
        ),
        "plugin" => format!("The {installer} plugin"),
        "harness" => {
            if control
                .plugin_id
                .as_deref()
                .is_some_and(|id| !id.is_empty())
            {
                format!("{}, built-in {installer} plugin", client_label(&row.client))
            } else if installer.is_empty() {
                "The client, built in".into()
            } else {
                format!("{}, built in", client_label(installer))
            }
        }
        "distro" => match installer {
            "omarchy" => "Omarchy".into(),
            "" => "Your distro".into(),
            other => other.into(),
        },
        _ => "Unknown: no lock entry, link, or plugin records it".into(),
    }
}

/// Home and scanned workspaces used to shorten displayed paths, like the
/// CLI's `short_path` and the plugin's `shortPath`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PathContext {
    pub home: String,
    pub workspaces: Vec<String>,
}

impl PathContext {
    pub fn new(home: &str, workspaces: &[String]) -> Self {
        Self {
            home: home.to_owned(),
            workspaces: workspaces.to_vec(),
        }
    }

    /// `~/rest` under the home, `<project>/rest` under a scanned workspace
    /// outside it, else the path unchanged. Whole components only.
    pub fn short(&self, path: &str) -> String {
        fn under<'a>(path: &'a str, root: &str) -> Option<&'a str> {
            let root = root.trim_end_matches('/');
            if root.is_empty() {
                return None;
            }
            match path.strip_prefix(root)? {
                "" => Some(""),
                rest if rest.starts_with('/') => Some(rest),
                _ => None,
            }
        }
        if let Some(rest) = under(path, &self.home) {
            return format!("~{rest}");
        }
        for workspace in &self.workspaces {
            if let Some(rest) = under(path, workspace) {
                let name = std::path::Path::new(workspace.trim_end_matches('/'))
                    .file_name()
                    .map(|name| name.to_string_lossy().into_owned())
                    .unwrap_or_default();
                return format!("{name}{rest}");
            }
        }
        path.to_owned()
    }

    /// [`Self::short`] plus long hash-like segments (plugin cache folders,
    /// commit ids) shortened in the middle: `3f9a1c…e2d0`.
    pub fn display(&self, path: &str) -> String {
        self.short(path)
            .split('/')
            .map(|segment| {
                let hashy = segment.len() >= 16
                    && segment.chars().all(|c| c.is_ascii_hexdigit() || c == '-')
                    && segment.chars().filter(char::is_ascii_digit).count() >= 3;
                if hashy {
                    format!("{}…{}", &segment[..6], &segment[segment.len() - 4..])
                } else {
                    segment.to_owned()
                }
            })
            .collect::<Vec<_>>()
            .join("/")
    }

    /// Free text (an MCP command line, a message, a fix hint) with every
    /// path under the home written as `~/…`. Only whole components match,
    /// so `/home/tester2` is left alone when the home is `/home/tester`.
    pub fn text(&self, text: &str) -> String {
        let home = self.home.trim_end_matches('/');
        if home.is_empty() || !text.contains(home) {
            return text.to_owned();
        }
        let ends_path = |c: Option<char>| {
            c.is_none_or(|c| c == '/' || !(c.is_alphanumeric() || matches!(c, '.' | '_' | '-')))
        };
        let mut out = String::with_capacity(text.len());
        let mut rest = text;
        while let Some(at) = rest.find(home) {
            let before = rest[..at].chars().last().or_else(|| out.chars().last());
            let after = rest[at + home.len()..].chars().next();
            let starts = before.is_none_or(|c| !(c.is_alphanumeric() || c == '/' || c == '.'));
            out.push_str(&rest[..at]);
            if starts && ends_path(after) {
                out.push('~');
            } else {
                out.push_str(home);
            }
            rest = &rest[at + home.len()..];
        }
        out.push_str(rest);
        out
    }

    /// The folder a skill copy lives in (`~/.claude/skills`), to tell copies
    /// with different content apart.
    pub fn copy_root(&self, path: &str) -> String {
        let value = self.display(path);
        match value.rfind("/skills/") {
            Some(marker) if marker > 0 => value[..marker + "/skills".len()].to_owned(),
            _ => value,
        }
    }
}

pub fn facet_values(rows: &[Row], facet: Facet) -> Vec<String> {
    if facet == Facet::Client {
        // Every client a row lists (native or a reader of a shared copy);
        // never one the record was only placed for (`absent`).
        let values = rows
            .iter()
            .flat_map(|row| {
                std::iter::once(&row.client)
                    .chain(&row.clients)
                    .chain(&row.compatible)
                    .filter(|client| !row.absent.contains(client))
            })
            .filter(|client| !client.is_empty() && *client != "shared" && *client != "omarchy")
            .cloned()
            .collect::<BTreeSet<_>>();
        return values.into_iter().collect();
    }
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
        installed: None,
        marketplace: String::new(),
        path: path.into(),
        summary: summary.into(),
        ..Row::default()
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plugin_parts_mirror_the_cli_and_skip_zero_counts() {
        let caps = ["Skills", "MCP servers", "LSP servers", "Commands", "Hooks"].map(String::from);
        assert_eq!(
            plugin_parts(7, 1, &caps),
            [
                "7 skills",
                "1 MCP server",
                "LSP servers",
                "commands",
                "hooks"
            ]
        );
        assert_eq!(plugin_parts(1, 0, &[]), ["1 skill"]);
        assert_eq!(
            plugin_parts(0, 0, &["LSP servers".to_owned()]),
            ["LSP servers"],
            "never 0 MCP servers"
        );
        assert!(plugin_parts(0, 0, &[]).is_empty());
    }

    #[test]
    fn every_registry_client_has_a_human_label() {
        for (id, label) in [
            ("claude-desktop", "Claude Desktop"),
            ("gemini-cli", "Gemini CLI"),
            ("cline-cli", "Cline"),
            ("factory-droid", "Factory Droid"),
            ("qwen-code", "Qwen Code"),
            ("kilo-code", "Kilo Code"),
            ("roo-code", "Roo Code"),
            ("antigravity", "Antigravity"),
        ] {
            assert_eq!(client_label(id), label);
        }
    }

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
            installed: None,
            marketplace: String::new(),
            path: "/tmp/item".into(),
            summary: String::new(),
            ..Row::default()
        }
    }

    #[test]
    fn filtering_is_case_insensitive_and_facet_aware() {
        let rows = vec![row("skill", "Deploy Helper"), row("mcp", "Database")];
        let filters = Filters {
            client: Some("CODEX".into()),
            ..Filters::default()
        };
        let result = filter_rows(&rows, KindFilter::Skill, Owner::All, "deploy", &filters);
        assert_eq!(result.len(), 1);
        assert_eq!(result[0].name, "Deploy Helper");
        assert_eq!(
            filter_rows(
                &rows,
                KindFilter::All,
                Owner::All,
                "DATABASE",
                &Filters::default()
            )
            .len(),
            1
        );
    }

    #[test]
    fn page_keys_and_facet_cycles_are_stable() {
        assert_eq!(Page::from_key('1'), Some(Page::Skills));
        assert_eq!(Page::from_key('5'), Some(Page::Diagnostics));
        assert_eq!(Page::from_view_key('s'), Some(Page::Sources));
        assert_eq!(Page::Skills.next(-1), Page::Diagnostics);
        assert_eq!(Page::Sources.next(1), Page::Skills);
        let rows = vec![row("skill", "One"), row("skill", "Two")];
        let mut filters = Filters::default();
        cycle_facet(&rows, &mut filters, Facet::Client);
        assert_eq!(filters.client.as_deref(), Some("codex"));
        cycle_facet(&rows, &mut filters, Facet::Client);
        assert!(filters.client.is_none());
    }

    #[test]
    fn only_installed_clients_get_marks_and_filter_choices() {
        let mut snapshot = crate::fixture::snapshot("complete");
        for skill in &mut snapshot.skills {
            skill.compatible_clients.push("amp".into());
        }
        // Older snapshots: no detectedClients and no sources, so nothing is
        // filtered out.
        let rows = rows_for_page(&snapshot, Page::Skills);
        assert!(facet_values(&rows, Facet::Client).contains(&"amp".to_string()));
        snapshot.scan.detected_clients = vec!["claude".into()];
        let rows = rows_for_page(&snapshot, Page::Skills);
        // Codex is not installed now: its copies say so instead of marking it.
        assert!(
            rows.iter()
                .all(|row| !row.clients.contains(&"codex".to_string()))
        );
        assert!(
            rows.iter()
                .any(|row| row.absent.contains(&"codex".to_string()))
        );
        assert!(
            rows.iter()
                .all(|row| !row.compatible.contains(&"amp".to_string()))
        );
        let clients = facet_values(&rows, Facet::Client);
        assert!(!clients.contains(&"amp".to_string()));
        assert!(!clients.contains(&"shared".to_string()));
        assert!(!clients.contains(&"codex".to_string()));
    }

    fn page_rows(page: Page) -> Vec<Row> {
        rows_for_page(&crate::fixture::snapshot("complete"), page)
    }

    #[test]
    fn owner_mapping_matches_cli_and_plugin() {
        let control = |by: &str, state: &str| ControlRecord {
            installed_by: by.into(),
            group: None,
            linked_from: None,
            installer: None,
            state: state.into(),
            enabled: None,
            can_disable: "yes".into(),
            can_remove: "yes".into(),
            how: None,
            config_path: None,
            plugin_id: None,
            disabled_for: None,
            manage_actions: Vec::new(),
            toggle_for: None,
        };
        for (by, owner) in [
            ("user", "mine"),
            ("skills-cli", "mine"),
            ("sync", "account"),
            ("plugin", "plugin"),
            ("harness", "harness"),
            ("distro", "distro"),
            ("mystery", "unknown"),
        ] {
            assert_eq!(
                owner_of("skill", Some(&control(by, "active")), "", true),
                owner
            );
        }
        assert_eq!(
            owner_of("mcp", Some(&control("user", "inactive")), "", true),
            "inactive"
        );
        // A skill of yours that nothing explains was put there by hand; an
        // MCP server of yours is just yours.
        let row = |kind: &str, lock: &str| Row {
            kind: kind.into(),
            lock_source: lock.into(),
            control: Some(control("user", "active")),
            ..Row::default()
        };
        assert_eq!(owner_sentence(&row("skill", "")), "You, by hand");
        assert_eq!(owner_sentence(&row("skill", "acme/skills")), "You");
        assert_eq!(owner_sentence(&row("mcp", "")), "You");
        // Older snapshots without control fall back to origin, like the plugin.
        assert_eq!(owner_of("skill", None, "managed", true), "harness");
        assert_eq!(owner_of("plugin", None, "native", false), "inactive");
        assert_eq!(owner_of("diagnostic", None, "", true), "");
        let labels = Owner::ALL.map(Owner::label);
        assert_eq!(
            labels,
            [
                "Yours",
                "Account",
                "From plugins",
                "Built-in",
                "Distro",
                "Other",
                "Inactive",
                "All"
            ]
        );
    }

    #[test]
    fn skill_copies_group_into_one_record_led_by_your_copy() {
        let rows = page_rows(Page::Skills);
        assert_eq!(rows.len(), 3, "deploy copies collapse into one row");
        let deploy = rows
            .iter()
            .find(|row| row.name == "deploy")
            .expect("deploy");
        assert_eq!(deploy.owner, "mine");
        assert_eq!(deploy.id, "skill:a1");
        assert_eq!(deploy.clients, ["claude", "codex"]);
        assert_eq!(deploy.locations.len(), 2);
        assert!(deploy.locations.iter().any(|l| l.is_symlink));
    }

    #[test]
    fn owner_filter_counts_and_default_tab() {
        let rows = page_rows(Page::Skills);
        let mine = filter_rows(
            &rows,
            KindFilter::Skill,
            Owner::default(),
            "",
            &Filters::default(),
        );
        assert_eq!(
            mine.iter().map(|r| r.name.as_str()).collect::<Vec<_>>(),
            ["deploy"]
        );
        let counts = owner_counts(&rows, "", &Filters::default())
            .into_iter()
            .map(|(owner, count)| (owner.label(), count))
            .collect::<Vec<_>>();
        assert_eq!(
            counts,
            [
                ("Yours", 1),
                ("Account", 0),
                ("From plugins", 0),
                ("Built-in", 1),
                ("Distro", 0),
                ("Other", 0),
                ("Inactive", 1),
                ("All", 2),
            ]
        );
        let all = filter_rows(
            &rows,
            KindFilter::Skill,
            Owner::All,
            "",
            &Filters::default(),
        );
        assert!(
            all.iter().all(|row| row.owner != "inactive"),
            "All hides inactive"
        );
        // Facet client matches any client that reads a grouped skill.
        let filters = Filters {
            client: Some("claude".into()),
            ..Filters::default()
        };
        assert_eq!(
            filter_rows(&rows, KindFilter::Skill, Owner::Mine, "", &filters).len(),
            1
        );
    }

    #[test]
    fn sections_follow_owner_then_plugin_and_client() {
        let rows = page_rows(Page::Skills);
        let all = filter_rows(
            &rows,
            KindFilter::Skill,
            Owner::All,
            "",
            &Filters::default(),
        );
        let sections = all
            .iter()
            .map(|row| row.section.as_str())
            .collect::<Vec<_>>();
        assert_eq!(sections, ["Installed by you", "Built into clients"]);
        let builtin = filter_rows(
            &rows,
            KindFilter::Skill,
            Owner::Harness,
            "",
            &Filters::default(),
        );
        assert_eq!(builtin[0].section, "Codex");
        let mcps = page_rows(Page::Mcps);
        let plugin = filter_rows(
            &mcps,
            KindFilter::Mcp,
            Owner::Plugin,
            "",
            &Filters::default(),
        );
        assert_eq!(plugin[0].section, "github plugin · Claude Code");
        let mine = filter_rows(
            &rows,
            KindFilter::Skill,
            Owner::Mine,
            "",
            &Filters::default(),
        );
        assert!(mine[0].section.is_empty());
    }

    #[test]
    fn short_path_only_shortens_whole_components() {
        let paths = PathContext::new("/home/tester", &["/w/acme-web".to_owned()]);
        assert_eq!(
            paths.short("/home/tester/.codex/config.toml"),
            "~/.codex/config.toml"
        );
        assert_eq!(paths.short("/home/testerx/a"), "/home/testerx/a");
        assert_eq!(paths.short("/w/acme-web/.mcp.json"), "acme-web/.mcp.json");
        assert_eq!(PathContext::default().short("/etc/a"), "/etc/a");
    }

    #[test]
    fn active_counter_counts_loaded_records_not_facets() {
        let rows = page_rows(Page::Skills);
        // deploy (yours, active) and imagegen (built-in, active) are on; the
        // stale cache copy is inactive.
        assert_eq!(active_count(&rows, None), 2);
        let mcps = page_rows(Page::Mcps);
        assert_eq!(active_count(&mcps, None), 0, "the github MCP is disabled");
        let only_deploy = |row: &Row| row.name == "deploy";
        assert_eq!(active_count(&rows, Some(&only_deploy)), 1);
        let diagnostics = page_rows(Page::Diagnostics);
        assert_eq!(
            active_count(&diagnostics, None),
            0,
            "issues are not records in effect"
        );
    }

    #[test]
    fn context_summary_matches_the_plugin_footer() {
        let rows = page_rows(Page::Skills);
        assert_eq!(context_summary(&rows), " · ~42 tokens always loaded");
        let mut big = rows[0].clone();
        big.context = Some((1250, 0));
        assert_eq!(context_summary(&[big]), " · ~1.3k tokens always loaded");
        assert_eq!(context_summary(&page_rows(Page::Mcps)), "");
    }

    #[test]
    fn search_elsewhere_names_other_kinds_and_owners() {
        let records = rows_for(&crate::fixture::snapshot("complete"));
        let filters = Filters::default();
        assert_eq!(
            search_elsewhere(&records, "mcp", Owner::Mine, "imagegen", &filters),
            ""
        );
        assert_eq!(
            search_elsewhere(&records, "mcp", Owner::Harness, "imagegen", &filters),
            "1 skill"
        );
        assert_eq!(
            search_elsewhere(&records, "skill", Owner::Mine, "imagegen", &filters),
            "1 in other owner groups"
        );
        assert_eq!(
            search_elsewhere(&records, "skill", Owner::Mine, "", &filters),
            ""
        );
    }

    #[test]
    fn display_path_shortens_home_and_hash_segments() {
        let paths = PathContext::new("/home/tester", &[]);
        assert_eq!(
            paths.display(
                "/home/tester/.claude/plugins/cache/m/3f9a1c7d2b8e4f60a1b2c3d4e5f6e2d0/skills/x/SKILL.md"
            ),
            "~/.claude/plugins/cache/m/3f9a1c…e2d0/skills/x/SKILL.md"
        );
        assert_eq!(
            paths.display("/home/tester/.agents/skills/deploy-helper-tool/SKILL.md"),
            "~/.agents/skills/deploy-helper-tool/SKILL.md"
        );
        assert_eq!(
            paths.copy_root("/home/tester/.claude/skills/deploy/SKILL.md"),
            "~/.claude/skills"
        );
    }

    #[test]
    fn free_text_shortens_the_home_in_commands_and_messages() {
        let paths = PathContext::new("/home/tester/", &[]);
        assert_eq!(
            paths.text("/home/tester/bin/server --root=/home/tester/data \"/home/tester\""),
            "~/bin/server --root=~/data \"~\""
        );
        assert_eq!(
            paths.text("node /home/tester2/x /opt/home/tester/y"),
            "node /home/tester2/x /opt/home/tester/y",
            "only whole components at a path start"
        );
        assert_eq!(PathContext::default().text("/home/a"), "/home/a");
    }
}
