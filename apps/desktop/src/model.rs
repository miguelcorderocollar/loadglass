//! Snapshot → display records. Mirrors `apps/omarchy/InventoryModel.qml` so the
//! desktop app answers the same questions with the same words: who installed a
//! record, whether it is active, and how to turn it off.
//!
//! Everything here is pure (no GPUI) so it is unit-tested with `cargo test`.

use inventory_core::{ControlRecord, InventorySnapshot};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    Skill,
    Mcp,
    Plugin,
    Catalog,
    Issue,
}

impl Kind {
    pub const ALL: [Kind; 5] = [
        Kind::Skill,
        Kind::Mcp,
        Kind::Plugin,
        Kind::Catalog,
        Kind::Issue,
    ];

    pub fn tab_label(self) -> &'static str {
        match self {
            Kind::Skill => "Skills",
            Kind::Mcp => "MCP",
            Kind::Plugin => "Plugins",
            Kind::Catalog => "Catalogs",
            Kind::Issue => "Issues",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Kind::Skill => "Skill",
            Kind::Mcp => "MCP server",
            Kind::Plugin => "Plugin",
            Kind::Catalog => "Catalog",
            Kind::Issue => "Issue",
        }
    }

    /// Catalogs and issues have no owner; the owner tabs do not apply.
    pub fn has_owner(self) -> bool {
        matches!(self, Kind::Skill | Kind::Mcp | Kind::Plugin)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Owner {
    Mine,
    Plugin,
    Harness,
    Distro,
    Unknown,
    Inactive,
    All,
}

impl Owner {
    /// Owner tabs in display order. `Unknown` ("Other") only shows when it
    /// has records.
    pub const TABS: [Owner; 7] = [
        Owner::Mine,
        Owner::Plugin,
        Owner::Harness,
        Owner::Distro,
        Owner::Unknown,
        Owner::Inactive,
        Owner::All,
    ];

    pub fn tab_label(self) -> &'static str {
        match self {
            Owner::Mine => "Yours",
            Owner::Plugin => "From plugins",
            Owner::Harness => "Built-in",
            Owner::Distro => "Distro",
            Owner::Unknown => "Other",
            Owner::Inactive => "Inactive",
            Owner::All => "All",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Owner::Mine => "Installed by you",
            Owner::Plugin => "From plugins",
            Owner::Harness => "Built into clients",
            Owner::Distro => "From your distro",
            Owner::Unknown => "Unknown origin",
            Owner::Inactive => "Inactive: not loaded by any client",
            Owner::All => "Everything",
        }
    }

    fn rank(self) -> usize {
        Owner::TABS
            .iter()
            .position(|o| *o == self)
            .unwrap_or(Owner::TABS.len())
    }
}

#[derive(Clone, Debug, Default)]
pub struct Location {
    pub path: String,
    pub canonical_path: String,
    pub is_symlink: bool,
}

#[derive(Clone, Debug)]
pub struct Record {
    pub kind: Kind,
    pub id: String,
    pub name: String,
    pub client: String,
    pub scope: String,
    pub status: String,
    pub owner: Owner,
    pub installed_by: String,
    pub installer: String,
    pub state: String,
    pub can_disable: String,
    pub can_remove: String,
    pub how: String,
    pub config_path: String,
    pub plugin_id: String,
    pub capabilities: Vec<String>,
    pub transport: String,
    pub endpoint: String,
    pub path: String,
    pub summary: String,
    pub version: String,
    pub marketplace_name: String,
    pub has_secret_risk: bool,
    pub environment_keys: Vec<String>,
    pub recovery: String,
    /// Clients the record was placed for (may include absent ones).
    pub clients: Vec<String>,
    /// Installed clients that read it (skills only; empty otherwise).
    pub readers: Vec<String>,
    pub locations: Vec<Location>,
    pub copy_count: usize,
    pub drift: String,
    pub always_on_tokens: Option<u64>,
    pub full_tokens: Option<u64>,
    pub child_skills: usize,
    pub child_mcps: usize,
    pub disambiguator: String,
    pub search_text: String,
}

impl Record {
    fn new(kind: Kind, id: &str, name: &str, control: Option<&ControlRecord>) -> Self {
        let owner = match control {
            Some(c) => owner_of(kind, c),
            None => Owner::Unknown,
        };
        Record {
            kind,
            id: id.to_string(),
            name: if name.is_empty() {
                "Unnamed".into()
            } else {
                name.to_string()
            },
            client: String::new(),
            scope: String::new(),
            status: String::new(),
            owner,
            installed_by: control.map(|c| c.installed_by.clone()).unwrap_or_default(),
            installer: control
                .and_then(|c| c.installer.clone())
                .unwrap_or_default(),
            state: control.map(|c| c.state.clone()).unwrap_or_default(),
            can_disable: control
                .map(|c| c.can_disable.clone())
                .unwrap_or_else(|| "unknown".into()),
            can_remove: control.map(|c| c.can_remove.clone()).unwrap_or_default(),
            how: control.and_then(|c| c.how.clone()).unwrap_or_default(),
            config_path: control
                .and_then(|c| c.config_path.clone())
                .unwrap_or_default(),
            plugin_id: control
                .and_then(|c| c.plugin_id.clone())
                .unwrap_or_default(),
            capabilities: Vec::new(),
            transport: String::new(),
            endpoint: String::new(),
            path: String::new(),
            summary: String::new(),
            version: String::new(),
            marketplace_name: String::new(),
            has_secret_risk: false,
            environment_keys: Vec::new(),
            recovery: String::new(),
            clients: Vec::new(),
            readers: Vec::new(),
            locations: Vec::new(),
            copy_count: 1,
            drift: "none".into(),
            always_on_tokens: None,
            full_tokens: None,
            child_skills: 0,
            child_mcps: 0,
            disambiguator: String::new(),
            search_text: String::new(),
        }
    }

    pub fn is_active(&self) -> bool {
        !matches!(self.state.as_str(), "disabled" | "inactive")
    }

    fn finish(mut self) -> Self {
        if self.state.is_empty() {
            self.state = if self.status == "disabled" {
                "disabled".into()
            } else if self.owner == Owner::Inactive {
                "inactive".into()
            } else {
                "active".into()
            };
        }
        let locations: Vec<&str> = self.locations.iter().map(|l| l.path.as_str()).collect();
        self.search_text = [
            self.name.as_str(),
            self.summary.as_str(),
            self.client.as_str(),
            &self.clients.join(" "),
            self.installer.as_str(),
            self.path.as_str(),
            &locations.join(" "),
            self.endpoint.as_str(),
        ]
        .join(" ")
        .to_lowercase();
        self
    }
}

fn owner_of(kind: Kind, control: &ControlRecord) -> Owner {
    if !kind.has_owner() {
        return Owner::All;
    }
    if control.state == "inactive" {
        return Owner::Inactive;
    }
    match control.installed_by.as_str() {
        "user" | "skills-cli" | "sync" => Owner::Mine,
        "plugin" => Owner::Plugin,
        "harness" => Owner::Harness,
        "distro" => Owner::Distro,
        _ => Owner::Unknown,
    }
}

/// The client id a raw client string maps to (`""` when it is not a client).
pub fn normalized_client(client: &str) -> String {
    let value = client.trim().to_lowercase();
    if value != "shared" && value != "omarchy" && client_label(&value) != value && !value.is_empty()
    {
        return value;
    }
    for (needle, id) in [
        ("cowork", "cowork"),
        ("copilot", "copilot"),
        ("claude", "claude"),
        ("codex", "codex"),
        ("cursor", "cursor"),
        ("opencode", "opencode"),
        ("vscode", "vscode"),
    ] {
        if value.contains(needle) {
            return id.into();
        }
    }
    String::new()
}

pub fn client_label(value: &str) -> String {
    match value.to_lowercase().as_str() {
        "shared" | "omarchy" => "Shared",
        "copilot" => "GitHub Copilot",
        "claude" => "Claude Code",
        "codex" => "Codex",
        "cursor" => "Cursor / Grok Build",
        "opencode" => "OpenCode",
        "vscode" => "VS Code",
        "cowork" => "Cowork",
        "claude-desktop" => "Claude Desktop",
        "gemini-cli" => "Gemini CLI",
        "pi" => "Pi",
        "windsurf" => "Windsurf",
        "grok-build" => "Grok Build CLI",
        "grok-bot" => "Grok Bot",
        "kiro-cli" => "Kiro CLI",
        "zed" => "Zed",
        "cline-cli" => "Cline",
        "factory-droid" => "Factory Droid",
        "qwen-code" => "Qwen Code",
        "crush" => "Crush",
        "amp" => "Amp",
        "junie" => "Junie",
        "kilo-code" => "Kilo Code",
        "antigravity" => "Antigravity",
        "roo-code" => "Roo Code",
        _ => return value.to_string(),
    }
    .to_string()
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

pub fn owner_sentence(record: &Record) -> String {
    let installer = record.installer.as_str();
    match record.installed_by.as_str() {
        "user" => "You".into(),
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
        "harness" if !record.plugin_id.is_empty() => {
            format!(
                "{}, built-in {installer} plugin",
                client_label(&record.client)
            )
        }
        "harness" if !installer.is_empty() => format!("{}, built in", client_label(installer)),
        "harness" => "The client, built in".into(),
        "distro" if installer == "omarchy" => "Omarchy".into(),
        "distro" if !installer.is_empty() => installer.into(),
        "distro" => "Your distro".into(),
        _ => "Unknown".into(),
    }
}

pub fn disable_sentence(record: &Record) -> String {
    match record.can_disable.as_str() {
        "yes" => "Yes",
        "via-plugin" => "Only by disabling its plugin",
        "per-client" => "Per client",
        "no" => "No",
        _ => "Unknown: this client does not record an on/off switch",
    }
    .into()
}

pub fn remove_sentence(record: &Record) -> String {
    match record.can_remove.as_str() {
        "yes" => "Yes".into(),
        "via-plugin" => "Only by uninstalling its plugin".into(),
        "via-owner" => format!(
            "Comes back when {} updates",
            if record.installer == "omarchy" {
                "Omarchy"
            } else {
                "its owner"
            }
        ),
        _ => "No".into(),
    }
}

/// What a plugin brings, mirroring the plugin's `pluginParts`.
pub fn plugin_parts(record: &Record) -> Vec<String> {
    let mut parts = Vec::new();
    if record.kind != Kind::Plugin {
        return parts;
    }
    if record.child_skills > 0 {
        parts.push(plural(record.child_skills, "skill", "skills"));
    }
    if record.child_mcps > 0 {
        parts.push(plural(record.child_mcps, "MCP server", "MCP servers"));
    }
    for capability in &record.capabilities {
        if capability == "Skills" || capability == "MCP servers" {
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

fn plural(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

/// Everything the UI needs from one snapshot.
#[derive(Clone, Debug, Default)]
pub struct Inventory {
    pub records: Vec<Record>,
    /// Installed clients, sorted by label.
    pub clients: Vec<String>,
    pub home: String,
    pub workspaces: Vec<String>,
    pub status: String,
}

impl Inventory {
    pub fn from_snapshot(snapshot: &InventorySnapshot) -> Self {
        let mut detected: BTreeSet<String> = snapshot
            .scan
            .detected_clients
            .iter()
            .map(|c| normalized_client(c))
            .filter(|c| !c.is_empty())
            .collect();
        if detected.is_empty() {
            detected = snapshot
                .sources
                .iter()
                .filter(|s| s.status == "present")
                .map(|s| normalized_client(&s.client))
                .filter(|c| !c.is_empty())
                .collect();
        }
        let mut records = Vec::new();

        // Skills: one record per content group, owned by its most specific copy.
        let mut groups: BTreeMap<String, Vec<&inventory_core::SkillRecord>> = BTreeMap::new();
        let mut order = Vec::new();
        for skill in &snapshot.skills {
            let key = if let Some(content) = skill
                .content_fingerprint
                .as_deref()
                .filter(|c| !c.is_empty())
            {
                format!("content:{content}")
            } else if !skill.canonical_path.is_empty() {
                format!("target:{}", skill.canonical_path)
            } else {
                format!("occurrence:{}", skill.id)
            };
            if !groups.contains_key(&key) {
                order.push(key.clone());
            }
            groups.entry(key).or_default().push(skill);
        }
        for key in order {
            let group = &groups[&key];
            let rank = |s: &inventory_core::SkillRecord| {
                s.control
                    .as_ref()
                    .map(|c| owner_of(Kind::Skill, c))
                    .unwrap_or(Owner::Unknown)
                    .rank()
            };
            let mut primary = group[0];
            for candidate in &group[1..] {
                if rank(candidate) < rank(primary) {
                    primary = candidate;
                }
            }
            let mut record = Record::new(
                Kind::Skill,
                &primary.id,
                &primary.name,
                primary.control.as_ref(),
            );
            record.client = primary.primary_client.clone();
            record.scope = primary.scope.clone();
            record.status = primary.status.clone();
            record.path = primary.path.clone();
            record.summary = primary.summary.clone();
            record.version = primary.version.clone().unwrap_or_default();
            let clients: BTreeSet<String> = group
                .iter()
                .map(|s| s.primary_client.clone())
                .filter(|c| !c.is_empty())
                .collect();
            record.clients = clients.into_iter().collect();
            let mut readers = BTreeSet::new();
            for occurrence in group {
                for client in std::iter::once(&occurrence.primary_client)
                    .chain(occurrence.compatible_clients.iter())
                {
                    let n = normalized_client(client);
                    if !n.is_empty() && detected.contains(&n) {
                        readers.insert(n);
                    }
                }
            }
            let mut readers: Vec<String> = readers.into_iter().collect();
            readers.sort_by_key(|c| client_label(c));
            record.readers = readers;
            let mut seen = BTreeSet::new();
            let mut locations: Vec<Location> = group
                .iter()
                .filter(|s| seen.insert(s.path.clone()))
                .map(|s| Location {
                    path: s.path.clone(),
                    canonical_path: s.canonical_path.clone(),
                    is_symlink: s.is_symlink,
                })
                .collect();
            locations.sort_by(|a, b| a.path.cmp(&b.path));
            record.locations = locations;
            if let Some(g) = &primary.group {
                record.copy_count = g.copy_count.max(1);
                record.drift = g.drift.clone();
            }
            if let Some(cost) = &primary.context_cost {
                record.always_on_tokens = Some(cost.always_on_tokens);
                record.full_tokens = Some(cost.full_tokens);
            }
            records.push(record.finish());
        }

        for mcp in &snapshot.mcps {
            let mut record = Record::new(Kind::Mcp, &mcp.id, &mcp.name, mcp.control.as_ref());
            record.client = mcp.client.clone();
            record.clients = vec![mcp.client.clone()];
            record.scope = mcp.scope.clone();
            record.status = mcp.status.clone();
            record.transport = mcp.transport.clone();
            record.endpoint = mcp.endpoint.clone();
            record.path = mcp.path.clone();
            record.summary = mcp.endpoint.clone();
            record.has_secret_risk = mcp.has_secret_risk;
            record.environment_keys = mcp.environment_keys.clone();
            record.locations = vec![Location {
                path: mcp.path.clone(),
                ..Default::default()
            }];
            records.push(record.finish());
        }

        let plugin_start = records.len();
        for plugin in &snapshot.plugins {
            let mut record = Record::new(
                Kind::Plugin,
                &plugin.id,
                &plugin.name,
                plugin.control.as_ref(),
            );
            if plugin.control.is_none() && !plugin.is_installed {
                record.owner = Owner::Inactive;
            }
            record.client = plugin.client.clone();
            record.clients = if plugin.compatible_clients.is_empty() {
                vec![plugin.client.clone()]
            } else {
                plugin.compatible_clients.clone()
            };
            record.scope = plugin.scope.clone();
            record.status = plugin.status.clone();
            record.path = plugin.path.clone();
            record.summary = plugin.summary.clone().unwrap_or_default();
            record.version = plugin.version.clone().unwrap_or_default();
            record.marketplace_name = plugin.marketplace_name.clone().unwrap_or_default();
            record.capabilities = plugin.capabilities.clone();
            record.locations = vec![Location {
                path: plugin.path.clone(),
                ..Default::default()
            }];
            records.push(record.finish());
        }
        // Count what each plugin brings.
        let plugin_ids: BTreeMap<String, usize> = (plugin_start..records.len())
            .map(|i| (records[i].id.clone(), i))
            .collect();
        let mut counts: Vec<(usize, Kind)> = Vec::new();
        for record in &records[..plugin_start] {
            if let Some(&index) = plugin_ids.get(&record.plugin_id) {
                counts.push((index, record.kind));
            }
        }
        for (index, kind) in counts {
            match kind {
                Kind::Skill => records[index].child_skills += 1,
                Kind::Mcp => records[index].child_mcps += 1,
                _ => {}
            }
        }

        for market in &snapshot.marketplaces {
            let mut record = Record::new(Kind::Catalog, &market.id, &market.name, None);
            record.owner = Owner::All;
            record.client = market.client.clone();
            record.clients = vec![market.client.clone()];
            record.scope = market.scope.clone();
            record.status = market.status.clone();
            record.path = market.path.clone();
            record.version = market.version.clone().unwrap_or_default();
            if !market.plugin_names.is_empty() {
                record.summary = format!("{} plugins listed", market.plugin_names.len());
            }
            record.locations = vec![Location {
                path: market.path.clone(),
                ..Default::default()
            }];
            records.push(record.finish());
        }

        for diagnostic in &snapshot.diagnostics {
            let mut record = Record::new(Kind::Issue, &diagnostic.id, &diagnostic.code, None);
            record.owner = Owner::All;
            record.client = diagnostic.client.clone().unwrap_or_default();
            if !record.client.is_empty() {
                record.clients = vec![record.client.clone()];
            }
            record.status = diagnostic.severity.clone();
            record.path = diagnostic.path.clone();
            record.summary = diagnostic.message.clone();
            record.recovery = diagnostic.recovery.clone().unwrap_or_default();
            if !diagnostic.path.is_empty() {
                record.locations = vec![Location {
                    path: diagnostic.path.clone(),
                    ..Default::default()
                }];
            }
            record.state = "active".into();
            records.push(record.finish());
        }

        annotate_duplicates(&mut records);

        let mut clients: Vec<String> = detected.into_iter().collect();
        clients.sort_by_key(|c| client_label(c));
        Inventory {
            records,
            clients,
            home: snapshot.scan.home.clone().unwrap_or_default(),
            workspaces: snapshot.scan.workspaces.clone(),
            status: snapshot.scan.status.clone(),
        }
    }

    /// `~` for the home the scan resolved against; scanned projects outside
    /// it read as `<project>/rest`.
    pub fn short_path(&self, path: &str) -> String {
        let home = self.home.trim_end_matches('/');
        if !home.is_empty() {
            if let Some(rest) = path.strip_prefix(home) {
                if rest.starts_with('/') {
                    return format!("~{rest}");
                }
            }
        }
        for workspace in &self.workspaces {
            let workspace = workspace.trim_end_matches('/');
            if let Some(rest) = path.strip_prefix(workspace) {
                if !workspace.is_empty() && rest.starts_with('/') {
                    let name = workspace.rsplit('/').next().unwrap_or(workspace);
                    return format!("{name}{rest}");
                }
            }
        }
        path.to_string()
    }

    /// Installed clients for a record's icon stack.
    pub fn identities(&self, record: &Record) -> Vec<String> {
        let listed: Vec<String> = if !record.readers.is_empty() {
            record.readers.clone()
        } else if !record.clients.is_empty() {
            record.clients.clone()
        } else {
            vec![record.client.clone()]
        };
        let mut out: Vec<String> = Vec::new();
        let mut shared = false;
        for client in &listed {
            if client.eq_ignore_ascii_case("shared") {
                shared = true;
            }
            let n = normalized_client(client);
            if n.is_empty() || !self.clients.contains(&n) || out.contains(&n) {
                continue;
            }
            out.push(n);
        }
        if shared {
            for client in &self.clients {
                if !out.contains(client) {
                    out.push(client.clone());
                }
            }
        }
        out
    }

    /// Who reads a record: installed readers, then clients it was placed for
    /// that are not installed here.
    pub fn readers_of(&self, record: &Record) -> (Vec<String>, Vec<String>) {
        let installed = if record.readers.is_empty() {
            self.identities(record)
                .into_iter()
                .filter(|c| record.clients.iter().any(|r| normalized_client(r) == *c))
                .collect()
        } else {
            record.readers.clone()
        };
        let mut absent = Vec::new();
        for client in &record.clients {
            let n = normalized_client(client);
            if !n.is_empty() && !self.clients.contains(&n) && !absent.contains(&n) {
                absent.push(n);
            }
        }
        (installed, absent)
    }

    fn client_matches(&self, record: &Record, client: &str) -> bool {
        let listed = if !record.readers.is_empty() {
            &record.readers
        } else {
            &record.clients
        };
        if listed.is_empty() {
            return record.client.eq_ignore_ascii_case(client);
        }
        listed
            .iter()
            .any(|c| c.eq_ignore_ascii_case(client) || normalized_client(c) == client)
    }

    fn passes_filters(&self, record: &Record, filter: &Filter) -> bool {
        if let Some(client) = &filter.client {
            if !self.client_matches(record, client) {
                return false;
            }
        }
        let query = filter.query.trim().to_lowercase();
        query.is_empty() || record.search_text.contains(&query)
    }

    /// Tab counts answer "how many would I see there", so they honour the
    /// client filter and search, not just kind and owner.
    pub fn counts(&self, filter: &Filter) -> (BTreeMap<Kind, usize>, BTreeMap<Owner, usize>) {
        let mut kinds = BTreeMap::new();
        let mut owners = BTreeMap::new();
        for record in &self.records {
            if !self.passes_filters(record, filter) {
                continue;
            }
            if owner_matches(record, filter.owner) {
                *kinds.entry(record.kind).or_insert(0) += 1;
            }
            if record.kind == filter.kind {
                if record.kind.has_owner() {
                    *owners.entry(record.owner).or_insert(0) += 1;
                }
                if record.owner != Owner::Inactive {
                    *owners.entry(Owner::All).or_insert(0) += 1;
                }
            }
        }
        (kinds, owners)
    }

    /// Visible rows, sorted and sectioned like the plugin.
    pub fn visible(&self, filter: &Filter) -> Vec<Row> {
        let mut rows: Vec<Row> = self
            .records
            .iter()
            .enumerate()
            .filter(|(_, r)| {
                r.kind == filter.kind
                    && owner_matches(r, filter.owner)
                    && self.passes_filters(r, filter)
            })
            .map(|(index, record)| {
                let section = if !record.kind.has_owner() {
                    String::new()
                } else if filter.owner == Owner::All {
                    record.owner.title().to_string()
                } else if matches!(
                    filter.owner,
                    Owner::Plugin | Owner::Harness | Owner::Inactive
                ) && record.kind != Kind::Plugin
                    && !record.installer.is_empty()
                {
                    let client = client_label(&record.client);
                    let source = if record.plugin_id.is_empty() {
                        client_label(&record.installer)
                    } else {
                        format!("{} plugin", record.installer)
                    };
                    if source == client {
                        client
                    } else {
                        format!("{source} · {client}")
                    }
                } else {
                    String::new()
                };
                Row {
                    index,
                    section,
                    rank: record.owner.rank(),
                }
            })
            .collect();
        if let Some(first) = rows.first().map(|r| r.section.clone()) {
            if rows.iter().all(|r| r.section == first) {
                rows.iter_mut().for_each(|r| r.section.clear());
            }
        }
        rows.sort_by(|a, b| {
            let (ra, rb) = (&self.records[a.index], &self.records[b.index]);
            a.rank
                .cmp(&b.rank)
                .then_with(|| a.section.cmp(&b.section))
                .then_with(|| ra.name.to_lowercase().cmp(&rb.name.to_lowercase()))
        });
        rows
    }

    /// Where a search matches when the current tab has nothing.
    pub fn search_elsewhere(&self, filter: &Filter) -> String {
        if filter.query.trim().is_empty() {
            return String::new();
        }
        let mut by_kind: BTreeMap<Kind, usize> = BTreeMap::new();
        let mut other_owners = 0;
        for record in &self.records {
            if !self.passes_filters(record, filter) {
                continue;
            }
            if record.kind != filter.kind {
                if owner_matches(record, filter.owner) {
                    *by_kind.entry(record.kind).or_insert(0) += 1;
                }
            } else if !owner_matches(record, filter.owner) {
                other_owners += 1;
            }
        }
        let mut parts: Vec<String> = by_kind
            .iter()
            .map(|(kind, n)| {
                let noun = match kind {
                    Kind::Skill => "skill",
                    Kind::Mcp => "MCP server",
                    Kind::Plugin => "plugin",
                    Kind::Catalog => "catalog",
                    Kind::Issue => "issue",
                };
                format!("{n} {noun}{}", if *n == 1 { "" } else { "s" })
            })
            .collect();
        if other_owners > 0 {
            parts.push(format!("{other_owners} in other owner groups"));
        }
        parts.join(" · ")
    }

    /// Sum of always-loaded tokens over the given rows.
    pub fn always_on_tokens(&self, rows: &[Row]) -> u64 {
        rows.iter()
            .filter_map(|r| self.records[r.index].always_on_tokens)
            .sum()
    }
}

impl PartialOrd for Kind {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}
impl Ord for Kind {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        (*self as u8).cmp(&(*other as u8))
    }
}

pub fn owner_matches(record: &Record, owner: Owner) -> bool {
    if !record.kind.has_owner() {
        return true;
    }
    if owner == Owner::All {
        return record.owner != Owner::Inactive;
    }
    record.owner == owner
}

#[derive(Clone, Debug)]
pub struct Filter {
    pub kind: Kind,
    pub owner: Owner,
    pub client: Option<String>,
    pub query: String,
}

impl Default for Filter {
    fn default() -> Self {
        Filter {
            kind: Kind::Skill,
            owner: Owner::Mine,
            client: None,
            query: String::new(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct Row {
    pub index: usize,
    pub section: String,
    rank: usize,
}

/// Records of one kind that share a name get a short label that tells them
/// apart: the plugin, else the client, else the differing folder.
fn annotate_duplicates(records: &mut [Record]) {
    let mut groups: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    for (i, record) in records.iter().enumerate() {
        if matches!(record.kind, Kind::Skill | Kind::Issue) {
            continue;
        }
        let key = format!(
            "{:?}|{}",
            record.kind,
            record.name.to_lowercase().replace('_', "-")
        );
        groups.entry(key).or_default().push(i);
    }
    for group in groups.values().filter(|g| g.len() > 1) {
        let clients: BTreeSet<&str> = group.iter().map(|&i| records[i].client.as_str()).collect();
        let by_client = clients.len() == group.len();
        let paths: Vec<&str> = group.iter().map(|&i| records[i].path.as_str()).collect();
        let differing = differing_segments(&paths);
        let labels: Vec<String> = group
            .iter()
            .zip(differing)
            .map(|(&i, segment)| {
                let r = &records[i];
                if !r.plugin_id.is_empty() && !r.installer.is_empty() {
                    format!("{} plugin", r.installer)
                } else if by_client {
                    client_label(&r.client)
                } else {
                    folder_label(&segment, &r.name)
                }
            })
            .collect();
        for (&i, label) in group.iter().zip(labels) {
            records[i].disambiguator = label;
        }
    }
}

fn differing_segments(paths: &[&str]) -> Vec<String> {
    let split: Vec<Vec<&str>> = paths.iter().map(|p| p.split('/').collect()).collect();
    let shortest = split.iter().map(Vec::len).min().unwrap_or(0);
    let mut depth = 0;
    while depth < shortest && split.iter().all(|parts| parts[depth] == split[0][depth]) {
        depth += 1;
    }
    split
        .iter()
        .map(|parts| parts.get(depth).copied().unwrap_or("").to_string())
        .collect()
}

/// `<name>.staging-<uuid>` folders read as "leftover staging copy · 1234abcd".
fn folder_label(segment: &str, name: &str) -> String {
    for marker in ["staging", "tmp", "bak", "old"] {
        for sep in ['.', '-'] {
            let needle = format!("{sep}{marker}");
            if let Some(pos) = segment.to_lowercase().rfind(&needle) {
                let tail: String = segment[pos + needle.len()..]
                    .trim_start_matches(['-', '.'])
                    .chars()
                    .take_while(|c| c.is_ascii_hexdigit())
                    .take(8)
                    .collect();
                if tail.len() == 8 {
                    return format!("leftover {marker} copy · {tail}");
                }
            }
        }
    }
    if segment == name {
        String::new()
    } else {
        segment.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn staging_folders_get_a_short_label() {
        assert_eq!(
            folder_label(
                "openai-bundled.staging-80e67fd2-1111-2222-3333-444455556666",
                "openai-bundled"
            ),
            "leftover staging copy · 80e67fd2"
        );
        assert_eq!(folder_label("openai-bundled", "openai-bundled"), "");
    }

    #[test]
    fn short_path_uses_tilde_for_home() {
        let inv = Inventory {
            home: "/home/u".into(),
            ..Default::default()
        };
        assert_eq!(
            inv.short_path("/home/u/.codex/config.toml"),
            "~/.codex/config.toml"
        );
        assert_eq!(inv.short_path("/home/user2/x"), "/home/user2/x");
    }

    #[test]
    fn clients_normalize_like_the_plugin() {
        assert_eq!(normalized_client("claude-desktop"), "claude-desktop");
        assert_eq!(normalized_client("Claude Code"), "claude");
        assert_eq!(normalized_client("shared"), "");
        assert_eq!(client_label("cursor"), "Cursor / Grok Build");
    }
}
