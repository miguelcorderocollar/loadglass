//! Snapshot → display records. Mirrors `apps/omarchy/InventoryModel.qml` so the
//! desktop app answers the same questions with the same words: who installed a
//! record, whether it is active, and how to turn it off.
//!
//! Everything here is pure (no GPUI) so it is unit-tested with `cargo test`.

use crate::automations::Automation;
use crate::i18n::{t, tf, tn};
use inventory_core::{ControlRecord, InventorySnapshot};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    Skill,
    Mcp,
    Plugin,
    /// A scheduled job on this Mac (`automations.rs`), not from the snapshot.
    Automation,
    Catalog,
    Issue,
}

impl Kind {
    /// The tabs. Automations come from launchd, so only macOS has them.
    #[cfg(not(target_os = "macos"))]
    pub const ALL: [Kind; 5] = [
        Kind::Skill,
        Kind::Mcp,
        Kind::Plugin,
        Kind::Catalog,
        Kind::Issue,
    ];
    #[cfg(target_os = "macos")]
    pub const ALL: [Kind; 6] = [
        Kind::Skill,
        Kind::Mcp,
        Kind::Plugin,
        Kind::Automation,
        Kind::Catalog,
        Kind::Issue,
    ];

    /// Stable id for settings and `--kind`.
    pub fn id(self) -> &'static str {
        match self {
            Kind::Skill => "skill",
            Kind::Mcp => "mcp",
            Kind::Plugin => "plugin",
            Kind::Automation => "automation",
            Kind::Catalog => "catalog",
            Kind::Issue => "issue",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        Some(match value.trim().to_lowercase().as_str() {
            "skill" | "skills" => Kind::Skill,
            "mcp" | "mcps" => Kind::Mcp,
            "plugin" | "plugins" => Kind::Plugin,
            "automation" | "automations" if cfg!(target_os = "macos") => Kind::Automation,
            "catalog" | "catalogs" | "marketplace" => Kind::Catalog,
            "issue" | "issues" | "diagnostic" => Kind::Issue,
            _ => return None,
        })
    }

    /// The plugin's catalog id (`kind.tab.<id>`, `count.<id>`).
    fn key(self) -> &'static str {
        match self {
            Kind::Catalog => "marketplace",
            Kind::Issue => "diagnostic",
            other => other.id(),
        }
    }

    pub fn tab_label(self) -> String {
        t(&format!("kind.tab.{}", self.key()))
    }

    pub fn label(self) -> String {
        t(&format!("kind.{}", self.key()))
    }

    /// "3 skills", "1 MCP server", in the UI language.
    pub fn count(self, n: usize) -> String {
        tn(&format!("count.{}", self.key()), n, &[])
    }

    /// Automations, catalogs and issues have no owner; the owner tabs do not apply.
    pub fn has_owner(self) -> bool {
        matches!(self, Kind::Skill | Kind::Mcp | Kind::Plugin)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Owner {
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
    /// Owner tabs in display order. `Unknown` ("Other") only shows when it
    /// has records.
    pub const TABS: [Owner; 8] = [
        Owner::Mine,
        Owner::Account,
        Owner::Plugin,
        Owner::Harness,
        Owner::Distro,
        Owner::Unknown,
        Owner::Inactive,
        Owner::All,
    ];

    /// Stable id for settings and `--owner` (the plugin's evidence modes).
    pub fn id(self) -> &'static str {
        match self {
            Owner::Mine => "mine",
            Owner::Account => "account",
            Owner::Plugin => "plugin",
            Owner::Harness => "harness",
            Owner::Distro => "distro",
            Owner::Unknown => "unknown",
            Owner::Inactive => "inactive",
            Owner::All => "all",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        Some(match value.trim().to_lowercase().as_str() {
            "yours" | "mine" => Owner::Mine,
            "account" => Owner::Account,
            "plugins" | "plugin" => Owner::Plugin,
            "builtin" | "built-in" | "harness" => Owner::Harness,
            "distro" => Owner::Distro,
            "other" | "unknown" => Owner::Unknown,
            "inactive" => Owner::Inactive,
            "all" => Owner::All,
            _ => return None,
        })
    }

    pub fn tab_label(self) -> String {
        t(&format!("owner.tab.{}", self.id()))
    }

    pub fn title(self) -> String {
        t(&format!("owner.title.{}", self.id()))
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
    /// The snapshot record id of this occurrence.
    pub id: String,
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
    /// `control.linkedFrom`: the folder a symlinked skill points into.
    pub linked_from: String,
    pub installer: String,
    pub state: String,
    pub can_disable: String,
    pub can_remove: String,
    pub how: String,
    pub config_path: String,
    pub plugin_id: String,
    /// Plugins: the `manage plugin` actions the agent has a command for.
    pub manage_actions: Vec<String>,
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
    /// `lockfileProvenance.lockScope` (`global`/`project`) and `.source`.
    pub lock_scope: String,
    pub lock_source: String,
    /// `lockfileProvenance.updatedAt` / `.installedAt` (RFC 3339); empty
    /// when the lock has none.
    pub lock_updated: String,
    pub lock_installed: String,
    /// Clients that read it through a shared root, over every occurrence.
    pub compatible: Vec<String>,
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
    /// The job behind an automation record.
    pub automation: Option<Automation>,
}

impl Record {
    pub(crate) fn new(kind: Kind, id: &str, name: &str, control: Option<&ControlRecord>) -> Self {
        let owner = match control {
            Some(c) => owner_of(kind, c),
            None => Owner::Unknown,
        };
        Record {
            kind,
            id: id.to_string(),
            name: if name.is_empty() {
                t("record.unnamed")
            } else {
                name.to_string()
            },
            client: String::new(),
            scope: String::new(),
            status: String::new(),
            owner,
            installed_by: control.map(|c| c.installed_by.clone()).unwrap_or_default(),
            linked_from: control
                .and_then(|c| c.linked_from.clone())
                .unwrap_or_default(),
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
            manage_actions: control
                .map(|c| c.manage_actions.clone())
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
            lock_scope: String::new(),
            lock_source: String::new(),
            lock_updated: String::new(),
            lock_installed: String::new(),
            compatible: Vec::new(),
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
            automation: None,
        }
    }

    /// An empty record for tests.
    #[cfg(test)]
    pub fn blank(kind: Kind, name: &str) -> Self {
        Record::new(kind, name, name, None)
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
    // The scan's `control.group` (derived the same way for older snapshots).
    Owner::parse(control.owner_group())
        .filter(|owner| *owner != Owner::All)
        .unwrap_or(Owner::Unknown)
}

/// The client id a raw client string maps to (`""` when it is not a client),
/// from the shared agent list (`inventory_core::AGENTS`).
pub fn normalized_client(client: &str) -> String {
    inventory_core::agent_for_name(client)
        .map(|agent| agent.id.to_owned())
        .unwrap_or_default()
}

/// Display name of a client, from the shared agent list.
pub fn client_label(value: &str) -> String {
    match value.to_lowercase().as_str() {
        "shared" | "omarchy" => t("client.shared"),
        id => inventory_core::agent_info(id).map_or_else(|| value.to_string(), |a| a.label.into()),
    }
}

pub fn state_label(state: &str) -> String {
    match state {
        "active" | "disabled" | "inactive" | "installed" => t(&format!("state.{state}")),
        _ => String::new(),
    }
}

pub fn owner_sentence(record: &Record) -> String {
    let installer = record.installer.as_str();
    match record.installed_by.as_str() {
        "user" if !record.linked_from.is_empty() => {
            tf("owner.by.userLinked", &[&record.linked_from])
        }
        // No link, lock, or plugin explains a skill of yours: put there by hand.
        "user" if record.kind == Kind::Skill && record.lock_source.is_empty() => {
            t("owner.by.userHand")
        }
        "user" => t("owner.by.user"),
        "skills-cli" if !record.lock_source.is_empty() => {
            tf("owner.by.skillsCliFrom", &[&record.lock_source])
        }
        "skills-cli" => t("owner.by.skillsCli"),
        "sync" if installer.is_empty() => t("owner.by.syncAccount"),
        "sync" => tf("owner.by.syncFrom", &[installer]),
        "plugin" => tf("owner.by.plugin", &[installer]),
        "harness" if !record.plugin_id.is_empty() => tf(
            "owner.by.harnessPlugin",
            &[&client_label(&record.client), installer],
        ),
        "harness" if !installer.is_empty() => tf("owner.by.harness", &[&client_label(installer)]),
        "harness" => t("owner.by.harnessClient"),
        "distro" if installer == "omarchy" => "Omarchy".into(),
        "distro" if !installer.is_empty() => installer.into(),
        "distro" => t("owner.by.distro"),
        _ => t("owner.by.unknown"),
    }
}

/// The app a person opens to change a plugin by hand (plugin contexts only;
/// links, MCP servers, and toggles name the client). `~/.cursor/plugins`
/// is shared by the Grok Build desktop app (formerly Cursor) and Grok Bot,
/// and the disk does not record which installed a plugin.
pub fn agent_app_name(client: &str) -> String {
    if client == "cursor" {
        inventory_core::agent_name("cursor").into()
    } else {
        client_label(client)
    }
}

pub fn remove_sentence(record: &Record) -> String {
    match record.can_remove.as_str() {
        "yes" => t("control.yes"),
        "via-plugin" => t("control.removeViaPlugin"),
        "via-owner" if record.installer == "omarchy" => {
            tf("control.returnsWithOwner", &["Omarchy"])
        }
        "via-owner" => t("control.returnsWithItsOwner"),
        "in-client" => tf("control.inClient", &[&agent_app_name(&record.client)]),
        _ => t("control.no"),
    }
}

/// What a plugin's one-line row shows besides its client icons: the name
/// and two count badges. The description, the marketplace and the folder
/// that tells same-named plugins apart are in the inspector; the client
/// is the icon at the end of the row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PluginRow {
    pub name: String,
    /// Skills the scan found in it (0: no badge).
    pub skills: usize,
    /// MCP servers the scan found in it (0: no badge).
    pub mcps: usize,
}

pub fn plugin_row(record: &Record) -> PluginRow {
    PluginRow {
        name: record.name.clone(),
        skills: record.child_skills,
        mcps: record.child_mcps,
    }
}

/// What a plugin brings that has no row of its own: commands, agents,
/// hooks, and skills or MCP servers it declares but the scan did not find.
pub fn plugin_extras(record: &Record) -> Vec<String> {
    let mut extras = Vec::new();
    if record.kind != Kind::Plugin {
        return extras;
    }
    for capability in &record.capabilities {
        let listed = match capability.as_str() {
            "Skills" => record.child_skills > 0,
            "MCP servers" => record.child_mcps > 0,
            _ => false,
        };
        if !listed && !extras.contains(capability) {
            extras.push(capability.clone());
        }
    }
    extras
}

/// The folder of a path that a client created as a temporary copy during
/// an atomic install (`name.staging-3a87a491-…`, also `.tmp-`, `.bak-`,
/// `.old-`). Same rule as the CLI's `doctor` (`human.rs::staging_root`).
pub fn staging_root(path: &str) -> Option<&str> {
    let mut end = 0;
    for segment in path.split('/') {
        end += segment.len();
        if is_staging_segment(segment) {
            return Some(&path[..end]);
        }
        end += 1;
    }
    None
}

fn is_staging_segment(segment: &str) -> bool {
    ["staging", "tmp", "bak", "old"].iter().any(|marker| {
        [".", "-"].iter().any(|sep| {
            let needle = format!("{sep}{marker}");
            segment.match_indices(&needle).any(|(at, _)| {
                if at == 0 {
                    return false;
                }
                let rest = &segment[at + needle.len()..];
                let rest = rest.strip_prefix(['-', '.']).unwrap_or(rest);
                let hex = rest.chars().take_while(|c| c.is_ascii_hexdigit()).count();
                hex >= 8 && rest.chars().all(|c| c.is_ascii_hexdigit() || c == '-')
            })
        })
    })
}

/// Everything the UI needs from one snapshot.
#[derive(Clone, Debug, Default)]
pub struct Inventory {
    pub records: Vec<Record>,
    /// Installed clients, sorted by label.
    pub clients: Vec<String>,
    /// Installed agents the user hid (`scan.hiddenClients`, ADR-021).
    pub hidden: Vec<String>,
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
            if let Some(lock) = group.iter().find_map(|s| s.lockfile_provenance.as_ref()) {
                record.lock_scope = lock.lock_scope.clone().unwrap_or_default();
                record.lock_source = lock.source.clone().unwrap_or_default();
                record.lock_updated = lock.updated_at.clone().unwrap_or_default();
                record.lock_installed = lock.installed_at.clone().unwrap_or_default();
            }
            let compatible: BTreeSet<String> = group
                .iter()
                .flat_map(|s| s.compatible_clients.iter().cloned())
                .filter(|c| !c.is_empty())
                .collect();
            record.compatible = compatible.into_iter().collect();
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
                    id: s.id.clone(),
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
                id: mcp.id.clone(),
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
            // The agent that loads it; the manifest's `compatibleClients`
            // only says which formats it also fits (a quiet detail line).
            record.clients = vec![plugin.client.clone()];
            record.compatible = plugin
                .compatible_clients
                .iter()
                .filter(|c| **c != plugin.client && !c.is_empty())
                .cloned()
                .collect();
            record.scope = plugin.scope.clone();
            record.status = plugin.status.clone();
            record.path = plugin.path.clone();
            record.summary = plugin.summary.clone().unwrap_or_default();
            record.version = plugin.version.clone().unwrap_or_default();
            record.marketplace_name = plugin.marketplace_name.clone().unwrap_or_default();
            record.capabilities = plugin.capabilities.clone();
            record.locations = vec![Location {
                id: plugin.id.clone(),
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
                record.summary = tn("record.pluginsListed", market.plugin_names.len(), &[]);
            }
            record.locations = vec![Location {
                id: market.id.clone(),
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
                    id: diagnostic.id.clone(),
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
            hidden: snapshot.scan.hidden_clients.clone(),
            home: snapshot.scan.home.clone().unwrap_or_default(),
            workspaces: snapshot.scan.workspaces.clone(),
            status: snapshot.scan.status.clone(),
        }
    }

    /// Adds the jobs found on this Mac, which the snapshot does not carry.
    pub fn with_automations(mut self, jobs: &[Automation]) -> Self {
        for job in jobs {
            let id = format!("automation:{}", job.label);
            let mut record = Record::new(Kind::Automation, &id, &job.name, None);
            record.owner = Owner::All;
            record.path = job.path.clone();
            record.summary = job.how.clone();
            record.state = if job.is_on() { "active" } else { "disabled" }.into();
            let mut record = record.finish();
            record.search_text +=
                &format!(" {} {} {}", job.label, job.runs_on(), job.schedule()).to_lowercase();
            record.automation = Some(job.clone());
            self.records.push(record);
        }
        self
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
            if !n.is_empty()
                && !self.clients.contains(&n)
                && !self.hidden.contains(&n)
                && !absent.contains(&n)
            {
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
                    record.owner.title()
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
                        tf("record.pluginNamed", &[&record.installer])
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
        let mut parts: Vec<String> = by_kind.iter().map(|(kind, n)| kind.count(*n)).collect();
        if other_owners > 0 {
            parts.push(tn("count.otherOwners", other_owners, &[]));
        }
        parts.join(" · ")
    }

    /// The skills and MCP servers a plugin brings, skills first.
    pub fn plugin_children(&self, plugin: &Record) -> Vec<usize> {
        if plugin.kind != Kind::Plugin || plugin.id.is_empty() {
            return Vec::new();
        }
        let mut children: Vec<usize> = (0..self.records.len())
            .filter(|&i| {
                let c = &self.records[i];
                c.plugin_id == plugin.id && matches!(c.kind, Kind::Skill | Kind::Mcp)
            })
            .collect();
        children.sort_by(|&a, &b| {
            let (a, b) = (&self.records[a], &self.records[b]);
            (a.kind != Kind::Skill)
                .cmp(&(b.kind != Kind::Skill))
                .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
        });
        children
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
                    tf("record.pluginNamed", &[&r.installer])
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
                    return tf("record.leftoverCopy", &[marker, &tail]);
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

/// The inspector's `Updated` value from the skills lock: the `updatedAt`
/// day in the language's date order, plus `installed …` when that was
/// another day. `None` when the lock records neither date.
pub fn updated_value(updated: &str, installed: &str) -> Option<String> {
    let installed = lock_day(installed);
    let updated = lock_day(updated).or(installed)?;
    Some(match installed {
        Some(day) if day != updated => tf(
            "detail.updatedInstalled",
            &[&local_date(updated), &local_date(day)],
        ),
        _ => local_date(updated),
    })
}

/// `2026-12-01T18:40:12.000Z` → `(2026, 12, 01)`, the day as the lock
/// records it.
fn lock_day(value: &str) -> Option<(&str, &str, &str)> {
    let day = value.trim().get(..10)?;
    let b = day.as_bytes();
    let digits = |r: std::ops::Range<usize>| b[r].iter().all(u8::is_ascii_digit);
    (digits(0..4) && b[4] == b'-' && digits(5..7) && b[7] == b'-' && digits(8..10))
        .then(|| (&day[..4], &day[5..7], &day[8..10]))
}

fn local_date((year, month, day): (&str, &str, &str)) -> String {
    tf("detail.dateFormat", &[year, month, day])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_plugin_shows_the_agent_that_loads_it_not_its_formats() {
        let mut value = crate::fixture::snapshot_json("complete");
        value["plugins"][0]["compatibleClients"] =
            serde_json::json!(["claude", "cursor", "vscode"]);
        let snapshot: InventorySnapshot = serde_json::from_value(value).expect("decodes");
        let inv = Inventory::from_snapshot(&snapshot);
        let plugin = inv
            .records
            .iter()
            .find(|r| r.kind == Kind::Plugin)
            .expect("plugin");
        assert_eq!(plugin.clients, ["claude"]);
        assert_eq!(plugin.compatible, ["cursor", "vscode"]);
    }

    #[test]
    fn updated_shows_the_lock_days_in_the_language_order() {
        crate::i18n::set_language("en");
        assert_eq!(
            updated_value("2026-12-01T18:40:12.000Z", "2026-11-02T09:15:00Z").as_deref(),
            Some("2026-12-01 · installed 2026-11-02")
        );
        assert_eq!(
            updated_value("2026-12-01T18:40:12Z", "2026-12-01T09:00:00Z").as_deref(),
            Some("2026-12-01")
        );
        assert_eq!(
            updated_value("", "2026-11-02T09:15:00Z").as_deref(),
            Some("2026-11-02")
        );
        assert_eq!(updated_value("", ""), None);
        assert_eq!(updated_value("soon", ""), None);
        // German puts the day first (the catalog's date order).
        assert_eq!(
            crate::i18n::Strings::new("de").t("detail.dateFormat"),
            "%3.%2.%1"
        );
    }

    #[test]
    fn staging_folders_get_a_short_label() {
        crate::i18n::set_language("en");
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
    fn staging_root_matches_the_cli() {
        let base = "/h/u/.codex/.tmp/bundled-marketplaces";
        let path = format!(
            "{base}/openai-bundled.staging-3a87a491-146d-45a5-8c1a-3ebf1012d77e/.agents/plugins/marketplace.json"
        );
        assert_eq!(
            staging_root(&path),
            Some(
                format!("{base}/openai-bundled.staging-3a87a491-146d-45a5-8c1a-3ebf1012d77e")
                    .as_str()
            )
        );
        assert_eq!(staging_root("/h/u/.claude/skills/old-notes/SKILL.md"), None);
        assert_eq!(staging_root("/h/u/x/cache.tmp-12ab/f.json"), None);
        assert_eq!(staging_root("/h/u/x/.tmp-0123abcd/f.json"), None);
        assert!(staging_root("/h/u/x/pkg-bak.0123abcdef/f.json").is_some());
    }

    #[test]
    fn records_carry_what_manage_and_the_inspector_need() {
        let inv = Inventory::from_snapshot(&crate::fixture::snapshot("partial"));
        let deploy = inv
            .records
            .iter()
            .find(|r| r.name == "deploy")
            .expect("deploy");
        // Two mounts of one file: one record, owned by its most specific copy.
        assert_eq!(deploy.owner, Owner::Mine);
        assert_eq!(deploy.lock_scope, "global");
        assert_eq!(deploy.lock_source, "acme/skills");
        assert_eq!(deploy.lock_updated, "2026-12-01T18:40:12.000Z");
        assert_eq!(deploy.lock_installed, "2026-11-02T09:15:00.000Z");
        assert_eq!(deploy.compatible, ["claude", "codex"]);
        let ids: Vec<&str> = deploy.locations.iter().map(|l| l.id.as_str()).collect();
        assert_eq!(ids, ["skill:a1", "skill:a2"]);
        let plugin = inv
            .records
            .iter()
            .find(|r| r.kind == Kind::Plugin)
            .expect("plugin");
        assert_eq!(plugin.child_mcps, 1);
        assert_eq!(inv.status, "partial");
    }

    #[test]
    fn plugin_rows_are_one_line_of_name_and_counts() {
        let inv = Inventory::from_snapshot(&crate::fixture::snapshot("partial"));
        let filter = Filter {
            kind: Kind::Plugin,
            owner: Owner::All,
            ..Default::default()
        };
        let rows = inv.visible(&filter);
        assert!(!rows.is_empty());
        // The list has one row per plugin: no rows for their contents.
        assert!(
            rows.iter()
                .all(|r| inv.records[r.index].kind == Kind::Plugin)
        );
        let plugin = inv
            .records
            .iter()
            .find(|r| r.kind == Kind::Plugin && r.child_skills + r.child_mcps > 0)
            .expect("a plugin with contents")
            .clone();
        let row = plugin_row(&plugin);
        assert_eq!(row.name, plugin.name);
        assert_eq!(row.skills, plugin.child_skills);
        assert_eq!(row.mcps, plugin.child_mcps);
        // The counts are what the inspector lists.
        let children = inv.plugin_children(&plugin);
        let skills = children
            .iter()
            .filter(|&&i| inv.records[i].kind == Kind::Skill)
            .count();
        assert_eq!(skills, row.skills);
        assert_eq!(children.len() - skills, row.mcps);
        for i in children {
            assert_eq!(inv.records[i].plugin_id, plugin.id);
        }
        // Contents found by the scan are listed, not extras.
        assert!(!plugin_extras(&plugin).iter().any(|c| c == "MCP servers"));
    }

    #[test]
    fn plugin_row_leaves_out_description_source_and_folder() {
        let mut plugin = Inventory::from_snapshot(&crate::fixture::snapshot("partial"))
            .records
            .into_iter()
            .find(|r| r.kind == Kind::Plugin)
            .expect("plugin");
        plugin.summary = "How to work with agents: a long description".into();
        plugin.marketplace_name = "personal-skills".into();
        plugin.disambiguator = ".codex".into();
        plugin.child_skills = 2;
        plugin.child_mcps = 0;
        assert_eq!(
            plugin_row(&plugin),
            PluginRow {
                name: plugin.name.clone(),
                skills: 2,
                mcps: 0,
            }
        );
    }

    #[test]
    fn hidden_agents_get_no_mark_and_are_not_called_not_installed() {
        let mut snapshot = crate::fixture::snapshot("partial");
        snapshot.scan.detected_clients = vec!["claude".into(), "codex".into()];
        let hidden = ["claude".to_owned()].into_iter().collect();
        inventory_core::hide_clients(&mut snapshot, &hidden);
        let inv = Inventory::from_snapshot(&snapshot);
        assert_eq!(inv.clients, ["codex"]);
        assert_eq!(inv.hidden, ["claude"]);
        for record in &inv.records {
            let (installed, absent) = inv.readers_of(record);
            assert!(!installed.contains(&"claude".to_owned()), "{}", record.name);
            assert!(!absent.contains(&"claude".to_owned()), "{}", record.name);
        }
    }

    #[test]
    fn kinds_and_owners_parse_their_ids() {
        for kind in Kind::ALL {
            assert_eq!(Kind::parse(kind.id()), Some(kind));
        }
        for owner in Owner::TABS {
            assert_eq!(Owner::parse(owner.id()), Some(owner));
        }
        assert_eq!(Owner::parse("Built-in"), Some(Owner::Harness));
        assert_eq!(Kind::parse("nope"), None);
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
        crate::i18n::set_language("en");
        assert_eq!(normalized_client("claude-desktop"), "claude-desktop");
        assert_eq!(normalized_client("Claude Code"), "claude");
        assert_eq!(normalized_client("shared"), "");
        assert_eq!(client_label("cursor"), "Grok Build (Cursor)");
        assert_eq!(agent_app_name("cursor"), "Grok Build or Grok Bot");
    }
}
