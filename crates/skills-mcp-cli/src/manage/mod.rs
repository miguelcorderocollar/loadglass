//! `manage`: opt-in management delegated to upstream tools (ADR-018).
//!
//! Install, update, and remove are delegated to `npx skills`
//! (vercel-labs/skills) and `npx add-mcp` (neon add-mcp), and plugin
//! actions to each agent's own command (`claude plugin`, …); this module never
//! reimplements their logic and never edits client configuration itself. The
//! only native operation is `link`, which creates one symlink and never
//! overwrites anything.
//!
//! The exception is `skills|mcp disable|enable` (ADR-023, `toggle`), which
//! flips one agent's own documented per-item switch with a minimal, checked
//! edit of that agent's config file.
//!
//! Every action is a dry run unless `--yes` is passed: the plan prints the
//! exact argv (no shell is involved), a one-line explanation, and whether
//! running it touches the network. User-provided values are validated before
//! they can reach an argv.

mod check;
mod dedupe;
mod link;
mod plugin;
mod remove_from;
mod run;
pub(crate) mod toggle;

use crate::args::{CommonArgs, ManageAction, ManageArgs, ManageMcp, ManageSkills};
use crate::commands::build_context;
use inventory_core::{
    ControlRecord, HostContext, InventorySnapshot, SkillRecord, global_skill_dir, registry_clients,
};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

pub(crate) use dedupe::DedupePlan;
pub(crate) use link::LinkPlan;
pub(crate) use plugin::suggestion as plugin_suggestion;

/// Upstream packages, pinned to the major version whose flags were verified
/// (`skills` 1.10.1 and `add-mcp` 2.6.1, checked 2026-12-07).
pub(crate) const SKILLS_PACKAGE: &str = "skills@1";
pub(crate) const ADD_MCP_PACKAGE: &str = "add-mcp@2";

/// Environment set on every delegated command.
pub(crate) const CHILD_ENV: [(&str, &str); 2] = [("DISABLE_TELEMETRY", "1"), ("DO_NOT_TRACK", "1")];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Tool {
    Skills,
    AddMcp,
}

impl Tool {
    fn package(self) -> &'static str {
        match self {
            Tool::Skills => SKILLS_PACKAGE,
            Tool::AddMcp => ADD_MCP_PACKAGE,
        }
    }
    fn label(self) -> &'static str {
        match self {
            Tool::Skills => "skills CLI",
            Tool::AddMcp => "add-mcp",
        }
    }
    /// Registry client id → this tool's `--agent` id, from the shared agent
    /// catalog (`inventory_core::AGENTS`).
    fn agent(self, client: &str) -> Option<&'static str> {
        let agent = inventory_core::agent_info(client)?;
        match self {
            Tool::Skills => agent.skills_agent,
            Tool::AddMcp => agent.add_mcp_agent,
        }
    }
    fn supported(self) -> Vec<&'static str> {
        inventory_core::AGENTS
            .iter()
            .filter(|agent| self.agent(agent.id).is_some())
            .map(|agent| agent.id)
            .collect()
    }
}

/// A delegated command, fully resolved before anything runs.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CommandPlan {
    pub(crate) program: String,
    pub(crate) argv: Vec<String>,
    pub(crate) env: BTreeMap<String, String>,
    pub(crate) network: bool,
    /// Exit codes that mean "ran fine, with something to report" rather than failure.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub(crate) informational_exit_codes: Vec<i32>,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Plan {
    pub(crate) action: String,
    pub(crate) explanation: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) command: Option<CommandPlan>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) link: Option<LinkPlan>,
    /// `dedupe` and `undo-dedupe`: the copies to replace or restore.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) dedupe: Option<DedupePlan>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub(crate) notes: Vec<String>,
    /// Config files a per-agent switch changes (`skills|mcp disable|enable`).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub(crate) edits: Vec<toggle::EditPlan>,
    /// The command that reverses the plan, when there is one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) undo: Option<String>,
}

pub(crate) fn run_manage(args: ManageArgs) -> Result<(), String> {
    run::execute(args)
}

/// The same host context and scan scope `scan` would use.
pub(crate) fn common_args(args: &ManageArgs) -> CommonArgs {
    CommonArgs {
        home: args.options.home.clone(),
        workspaces: args.options.workspaces.clone(),
        skill_roots: Vec::new(),
        workspace_clients: Vec::new(),
        client: Vec::new(),
        include_system: false,
        no_global: false,
        show_hidden: true,
    }
}

// ---------------------------------------------------------------- registry

/// Client ids and global skill directories, resolved through the shared
/// registry for the given home. Nothing is read from disk.
pub(crate) struct Registry {
    clients: BTreeSet<String>,
    skill_dirs: BTreeMap<String, PathBuf>,
    /// Host context the paths were resolved for (absent in unit tests).
    pub(crate) context: Option<HostContext>,
    /// The scan's home, for `~/` in paths given by the user.
    pub(crate) home: PathBuf,
    /// Where `dedupe` keeps the folders it replaces.
    pub(crate) backups: PathBuf,
    /// `--home` as given, repeated in printed undo commands.
    pub(crate) home_arg: Option<PathBuf>,
}

/// ` --home <path>` when `--home` was given, so a printed command acts on
/// the same home; empty otherwise.
pub(crate) fn home_flag(home: Option<&Path>) -> String {
    home.map(|h| format!(" --home {}", quote(&h.display().to_string())))
        .unwrap_or_default()
}

impl Registry {
    pub(crate) fn load(common: &CommonArgs) -> Result<Self, String> {
        let context = build_context(common)?;
        let mut registry = Self::from_sources(
            registry_clients()
                .into_iter()
                .map(|client| (client.to_owned(), global_skill_dir(&context, client))),
        );
        // `--home` keeps backups inside that home, so a demo or test home
        // never writes to the real state directory.
        let state = std::env::var_os("XDG_STATE_HOME")
            .map(PathBuf::from)
            .filter(|path| common.home.is_none() && path.is_absolute())
            .unwrap_or_else(|| context.home.join(".local/state"));
        registry.backups = state.join("loadglass/backups");
        registry.home = context.home.clone();
        registry.home_arg = common.home.clone();
        registry.context = Some(context);
        Ok(registry)
    }

    fn from_sources(sources: impl Iterator<Item = (String, Option<PathBuf>)>) -> Self {
        let mut clients = BTreeSet::new();
        let mut skill_dirs = BTreeMap::new();
        for (client, dir) in sources {
            if let Some(dir) = dir {
                // The first entry is the client's primary location.
                skill_dirs.entry(client.clone()).or_insert(dir);
            }
            clients.insert(client);
        }
        Self {
            clients,
            skill_dirs,
            context: None,
            home: PathBuf::new(),
            backups: PathBuf::new(),
            home_arg: None,
        }
    }

    pub(crate) fn skill_dir(&self, client: &str) -> Option<&Path> {
        self.skill_dirs.get(client).map(PathBuf::as_path)
    }

    fn known(&self) -> String {
        self.clients
            .iter()
            .map(String::as_str)
            .collect::<Vec<_>>()
            .join(", ")
    }

    /// Validate a registry client id and translate it for `tool`.
    pub(crate) fn agent_for(&self, client: &str, tool: Tool) -> Result<&'static str, String> {
        let client = validate_client(self, client)?;
        tool.agent(client).ok_or_else(|| {
            let supported = tool.supported();
            format!(
                "client `{client}` has no {} agent; supported: {}",
                tool.label(),
                supported.join(", ")
            )
        })
    }
}

// ---------------------------------------------------------------- validation

fn reject_flag_like(kind: &str, value: &str) -> Result<(), String> {
    if value.starts_with('-') {
        return Err(format!(
            "{kind} `{value}` starts with `-`; values that look like options are refused"
        ));
    }
    if value.chars().any(char::is_control) {
        return Err(format!("{kind} contains control characters"));
    }
    Ok(())
}

/// Skill and server names: `^[A-Za-z0-9._-]{1,100}$`, not starting with `-`.
pub(crate) fn validate_name<'a>(kind: &str, value: &'a str) -> Result<&'a str, String> {
    reject_flag_like(kind, value)?;
    let valid = (1..=100).contains(&value.len())
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
        && value != "."
        && value != "..";
    if valid {
        Ok(value)
    } else {
        Err(format!(
            "invalid {kind} `{value}`; use 1-100 letters, digits, `.`, `_`, or `-`"
        ))
    }
}

pub(crate) fn validate_client<'a>(registry: &Registry, value: &'a str) -> Result<&'a str, String> {
    reject_flag_like("client", value)?;
    if registry.clients.contains(value) {
        Ok(value)
    } else {
        Err(format!(
            "unknown client `{value}`; known clients: {}",
            registry.known()
        ))
    }
}

/// `owner/repo`, an `https://` URL without credentials, or an existing local
/// path (returned absolute so the delegated tool cannot reinterpret it).
pub(crate) fn validate_source(value: &str, cwd: &Path) -> Result<String, String> {
    reject_flag_like("source", value)?;
    if value.chars().any(char::is_whitespace) {
        return Err(format!("source `{value}` contains whitespace"));
    }
    if let Some(rest) = value.strip_prefix("https://") {
        return validate_https(rest).map(|()| value.to_owned());
    }
    if value.contains("://") {
        return Err(format!(
            "source `{value}` uses an unsupported scheme; use https://, owner/repo, or a local path"
        ));
    }
    let local = crate::util::absolutize(Path::new(value), cwd);
    if local.exists() {
        return std::fs::canonicalize(&local)
            .map(|path| path.display().to_string())
            .map_err(|e| format!("could not resolve source path: {e}"));
    }
    let parts: Vec<_> = value.split('/').collect();
    let segment = |s: &str| {
        !s.is_empty()
            && s != "."
            && s != ".."
            && s.bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
    };
    if parts.len() == 2 && parts.iter().all(|s| segment(s)) {
        return Ok(value.to_owned());
    }
    Err(format!(
        "source `{value}` is not owner/repo, an https URL, or an existing local path"
    ))
}

fn validate_https(rest: &str) -> Result<(), String> {
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    if authority.is_empty() {
        return Err("https URL has no host".into());
    }
    if authority.contains('@') {
        return Err("URLs with embedded credentials are refused; configure credentials in the client instead".into());
    }
    if rest.contains('?') || rest.contains('#') {
        return Err(
            "URLs with a query string or fragment are refused because they often carry tokens; \
             run add-mcp yourself if the server needs one"
                .into(),
        );
    }
    Ok(())
}

/// add-mcp target: an https URL or an npm package name (optionally scoped and versioned).
pub(crate) fn validate_mcp_target(value: &str) -> Result<String, String> {
    reject_flag_like("target", value)?;
    if let Some(rest) = value.strip_prefix("https://") {
        validate_https(rest)?;
        return Ok(value.to_owned());
    }
    if value.contains("://") {
        return Err(format!(
            "target `{value}` must be an https URL or an npm package name"
        ));
    }
    let (scope, rest) = match value.strip_prefix('@') {
        Some(scoped) => match scoped.split_once('/') {
            Some((scope, rest)) => (Some(scope), rest),
            None => return Err(format!("target `{value}` is not a valid npm package name")),
        },
        None => (None, value),
    };
    let (name, version) = match rest.split_once('@') {
        Some((name, version)) => (name, Some(version)),
        None => (rest, None),
    };
    let npm_part = |s: &str| {
        !s.is_empty()
            && s.len() <= 214
            && s.bytes().all(|b| {
                b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'.' | b'_' | b'-')
            })
    };
    let version_ok = version.is_none_or(|v| {
        !v.is_empty()
            && v.bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-' | b'^' | b'~'))
    });
    if scope.is_none_or(npm_part) && npm_part(name) && version_ok {
        Ok(value.to_owned())
    } else {
        Err(format!(
            "target `{value}` must be an https URL or an npm package name"
        ))
    }
}

// ---------------------------------------------------------------- plans

fn npx(tool: Tool, args: Vec<String>) -> CommandPlan {
    let mut argv = vec!["--yes".to_owned(), tool.package().to_owned()];
    argv.extend(args);
    CommandPlan {
        program: "npx".into(),
        argv,
        env: CHILD_ENV
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect(),
        network: true,
        informational_exit_codes: Vec::new(),
    }
}

fn delegated(action: &str, explanation: String, command: CommandPlan) -> Plan {
    Plan {
        action: action.into(),
        explanation,
        command: Some(command),
        ..Plan::default()
    }
}

/// Resolve an action to a plan. Reads the snapshot only to refuse
/// ownership mismatches; never touches disk otherwise.
pub(crate) fn build_plan(
    action: &ManageAction,
    registry: &Registry,
    snapshot: Option<&InventorySnapshot>,
    cwd: &Path,
) -> Result<Plan, String> {
    let scanned = || snapshot.ok_or_else(|| "internal error: this action needs a scan".to_owned());
    let agents = |clients: &[String], tool: Tool| -> Result<Vec<String>, String> {
        let mut out = Vec::new();
        for client in clients {
            out.push("--agent".to_owned());
            out.push(registry.agent_for(client, tool)?.to_owned());
        }
        Ok(out)
    };
    let s = |v: &str| v.to_owned();
    match action {
        ManageAction::Skills(ManageSkills::Check) => {
            // Without `--global` skills@1 checks the project in the current
            // directory when it has a `skills-lock.json` ("No project skills
            // to update"), so the check always names the global scope.
            let mut command = npx(Tool::Skills, vec![s("check"), s("--global")]);
            command.informational_exit_codes = vec![1];
            Ok(delegated(
                "skills.check",
                "Check the global skills installed by the skills CLI for upstream updates; nothing is changed."
                    .into(),
                command,
            ))
        }
        ManageAction::Skills(ManageSkills::Update { name, global }) => {
            let mut args = vec![s("update")];
            if let Some(name) = name {
                let name = validate_name("skill name", name)?;
                // Same guard as `remove`: only names the skills CLI owns.
                let records = skills_named(scanned()?, name);
                if records.is_empty() {
                    return Err(format!(
                        "no skill named `{name}` in the current scan; check `loadglass ls`"
                    ));
                }
                if !records.iter().any(|r| owned_by_skills_cli(r)) {
                    return Err(ownership_refusal(name, records[0].control.as_ref())
                        .replacen("refusing to remove", "refusing to update", 1)
                        .replace("`npx skills remove`", "`npx skills update`"));
                }
                args.push(name.to_owned());
            }
            if *global {
                args.push(s("--global"));
            }
            args.push(s("--yes"));
            let target = name
                .as_deref()
                .map_or("every skill".to_owned(), |n| format!("`{n}`"));
            Ok(delegated(
                "skills.update",
                format!(
                    "Update {target} installed by the skills CLI to the latest upstream version."
                ),
                npx(Tool::Skills, args),
            ))
        }
        ManageAction::Skills(ManageSkills::Add {
            source,
            skills,
            agents: clients,
            global,
        }) => {
            let source = validate_source(source, cwd)?;
            let mut args = vec![s("add"), source.clone()];
            for skill in skills {
                args.push(s("--skill"));
                args.push(validate_name("skill name", skill)?.to_owned());
            }
            args.extend(agents(clients, Tool::Skills)?);
            if *global {
                args.push(s("--global"));
            }
            args.push(s("--yes"));
            let mut plan = delegated(
                "skills.add",
                format!(
                    "Install skills from `{source}` with the skills CLI ({}).",
                    if *global { "global" } else { "project" }
                ),
                npx(Tool::Skills, args),
            );
            if clients.is_empty() {
                plan.notes.push(
                    "No --agent given: the skills CLI picks its last-used or detected agents."
                        .into(),
                );
            }
            Ok(plan)
        }
        ManageAction::Skills(ManageSkills::Remove {
            name,
            global,
            from: Some(from),
        }) => remove_from::plan(name, from, *global, registry, scanned()?),
        ManageAction::Skills(ManageSkills::Remove {
            name,
            global,
            from: None,
        }) => {
            let name = validate_name("skill name", name)?;
            let records = skills_named(scanned()?, name);
            if records.is_empty() {
                return Err(format!(
                    "no skill named `{name}` in the current scan; check `loadglass ls`"
                ));
            }
            let owned: Vec<_> = records.iter().filter(|r| owned_by_skills_cli(r)).collect();
            if owned.is_empty() {
                return Err(ownership_refusal(name, records[0].control.as_ref()));
            }
            let mut args = vec![s("remove"), name.to_owned()];
            if *global {
                args.push(s("--global"));
            }
            args.push(s("--yes"));
            let mut plan = delegated(
                "skills.remove",
                format!("Remove `{name}` with the skills CLI from every agent it linked it to."),
                npx(Tool::Skills, args),
            );
            let lock_global = owned.iter().any(|r| {
                r.lockfile_provenance
                    .as_ref()
                    .and_then(|l| l.lock_scope.as_deref())
                    == Some("global")
            });
            if lock_global && !global {
                plan.notes.push(format!(
                    "`{name}` is in the skills CLI global lock; add --global to remove the global install."
                ));
            }
            Ok(plan)
        }
        ManageAction::Mcp(ManageMcp::Add {
            target,
            name,
            agents: clients,
            global,
        }) => {
            let target = validate_mcp_target(target)?;
            let mut args = vec![target.clone()];
            if let Some(name) = name {
                args.push(s("--name"));
                args.push(validate_name("server name", name)?.to_owned());
            }
            args.extend(agents(clients, Tool::AddMcp)?);
            if *global {
                args.push(s("--global"));
            }
            args.push(s("--yes"));
            let mut plan = delegated(
                "mcp.add",
                format!(
                    "Add the MCP server `{target}` with add-mcp; add-mcp edits each client's config."
                ),
                npx(Tool::AddMcp, args),
            );
            plan.notes.push(
                "Headers and environment values are not passed; add secrets in the client yourself."
                    .into(),
            );
            Ok(plan)
        }
        ManageAction::Mcp(ManageMcp::Remove {
            name,
            agents: clients,
            global,
        }) => {
            let name = validate_name("server name", name)?;
            let mut args = vec![s("remove"), name.to_owned()];
            args.extend(agents(clients, Tool::AddMcp)?);
            if *global {
                args.push(s("--global"));
            }
            args.push(s("--yes"));
            Ok(delegated(
                "mcp.remove",
                format!(
                    "Remove every MCP server matching `{name}` with add-mcp ({}).",
                    if *global {
                        "global configs"
                    } else {
                        "project configs"
                    }
                ),
                npx(Tool::AddMcp, args),
            ))
        }
        ManageAction::Skills(ManageSkills::Disable { name, client })
        | ManageAction::Skills(ManageSkills::Enable { name, client }) => {
            let enable = matches!(action, ManageAction::Skills(ManageSkills::Enable { .. }));
            toggle::plan(
                toggle::Item::Skill,
                name,
                client,
                enable,
                None,
                registry,
                scanned()?,
            )
        }
        ManageAction::Mcp(ManageMcp::Disable { name, client, file })
        | ManageAction::Mcp(ManageMcp::Enable { name, client, file }) => {
            let enable = matches!(action, ManageAction::Mcp(ManageMcp::Enable { .. }));
            let file = file.as_deref().map(|f| crate::util::absolutize(f, cwd));
            toggle::plan(
                toggle::Item::Mcp,
                name,
                client,
                enable,
                file.as_deref(),
                registry,
                scanned()?,
            )
        }
        ManageAction::Link { skill, to, from } => {
            link::plan(skill, to, from.as_deref(), registry, scanned()?)
        }
        ManageAction::Unlink { skill, from } => {
            link::plan_unlink(skill, from, registry, scanned()?)
        }
        ManageAction::Plugin(action) => plugin::plan(action, registry, scanned()?),
        ManageAction::Dedupe { skill, keep } => {
            dedupe::plan(skill, keep, registry, scanned()?, cwd)
        }
        ManageAction::UndoDedupe { backup } => dedupe::plan_undo(backup.as_deref(), registry, cwd),
    }
}

/// The folder that holds a skill's `SKILL.md`; upstream tools name skills by it.
pub(crate) fn folder_name(record: &SkillRecord) -> Option<&str> {
    Path::new(&record.canonical_path)
        .parent()
        .and_then(Path::file_name)
        .and_then(|n| n.to_str())
}

/// Active skills whose name or folder name is `name`.
pub(crate) fn skills_named<'a>(
    snapshot: &'a InventorySnapshot,
    name: &str,
) -> Vec<&'a SkillRecord> {
    snapshot
        .skills
        .iter()
        .filter(|r| r.name == name || folder_name(r) == Some(name))
        .filter(|r| r.control.as_ref().is_none_or(|c| c.state != "inactive"))
        .collect()
}

/// The records of the active skill `name` (its name, folder name, or record
/// id) that share one real folder. Copies whose `SKILL.md` resolves into
/// different folders are ambiguous: `from` picks the copy found under that
/// client (`shared` for `~/.agents/skills`). Shared by `manage link`,
/// `files`, and `read`, so every command selects a skill the same way.
fn select_skill<'a>(
    snapshot: &'a InventorySnapshot,
    name: &str,
    from: Option<&str>,
) -> Result<Vec<&'a SkillRecord>, SkillLookupError> {
    let mut named = skills_named(snapshot, name);
    if named.is_empty() {
        named = snapshot
            .skills
            .iter()
            .filter(|r| r.id == name)
            .filter(|r| r.control.as_ref().is_none_or(|c| c.state != "inactive"))
            .collect();
    }
    let chosen: Vec<&SkillRecord> = named
        .iter()
        .copied()
        .filter(|r| from.is_none_or(|from| r.primary_client == from))
        .filter(|r| Path::new(&r.canonical_path).parent().is_some())
        .collect();
    let folders: BTreeSet<&Path> = chosen
        .iter()
        .filter_map(|r| Path::new(&r.canonical_path).parent())
        .collect();
    match folders.len() {
        0 => match from {
            Some(from) if !named.is_empty() => Err(SkillLookupError {
                code: "not-found",
                message: format!(
                    "`{name}` has no copy under `{from}`; choose one with --from {}",
                    clients_of(&named).join(" | ")
                ),
            }),
            _ => Err(SkillLookupError {
                code: "not-found",
                message: format!(
                    "no active skill named `{name}` in the current scan; check `loadglass ls`"
                ),
            }),
        },
        1 => Ok(chosen),
        _ => Err(SkillLookupError {
            code: "ambiguous",
            message: format!(
                "`{name}` exists in {} different folders; choose one with --from {}",
                folders.len(),
                clients_of(&named).join(" | ")
            ),
        }),
    }
}

/// The folder `SKILL.md` really lives in: what `manage link` links to.
pub(crate) fn skill_folder(
    snapshot: &InventorySnapshot,
    name: &str,
    from: Option<&str>,
) -> Result<PathBuf, SkillLookupError> {
    let chosen = select_skill(snapshot, name, from)?;
    Ok(Path::new(&chosen[0].canonical_path)
        .parent()
        .expect("select_skill keeps records with a parent")
        .to_path_buf())
}

/// The folder the skill is installed in, as the agent finds it (the parent
/// of the scanned `SKILL.md` path, not of its link target). The reader opens
/// this folder and confines every read to it, so a `SKILL.md` that links
/// elsewhere cannot widen what `files` and `read` show.
pub(crate) fn installed_skill_folder(
    snapshot: &InventorySnapshot,
    name: &str,
    from: Option<&str>,
) -> Result<PathBuf, SkillLookupError> {
    let chosen = select_skill(snapshot, name, from)?;
    // Several installed folders can reach the same real one (a linked
    // `SKILL.md` and a linked folder). Pick the same one on every machine,
    // whatever order the scan found them in: a real folder before a link to
    // one, then by path.
    let folder = chosen
        .iter()
        .filter_map(|r| Path::new(&r.path).parent().map(Path::to_path_buf))
        .min_by_key(|folder| (folder.is_symlink(), folder.clone()))
        .unwrap_or_else(|| {
            Path::new(&chosen[0].canonical_path)
                .parent()
                .expect("select_skill keeps records with a parent")
                .to_path_buf()
        });
    Ok(folder)
}

/// Why [`skill_folder`] found no single skill: `not-found` or `ambiguous`.
#[derive(Debug)]
pub(crate) struct SkillLookupError {
    pub(crate) code: &'static str,
    pub(crate) message: String,
}

impl From<SkillLookupError> for String {
    fn from(error: SkillLookupError) -> Self {
        error.message
    }
}

fn clients_of(records: &[&SkillRecord]) -> Vec<String> {
    records
        .iter()
        .map(|r| r.primary_client.clone())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect()
}

pub(crate) fn owned_by_skills_cli(record: &SkillRecord) -> bool {
    record
        .control
        .as_ref()
        .is_some_and(|c| c.installer.as_deref() == Some("skills") || c.installed_by == "skills-cli")
}

fn ownership_refusal(name: &str, control: Option<&ControlRecord>) -> String {
    let owner = control.map_or("unknown".to_owned(), |c| match &c.installer {
        Some(installer) => format!("{} ({installer})", c.installed_by),
        None => c.installed_by.clone(),
    });
    let how = control
        .and_then(|c| c.how.as_deref())
        .map(|how| format!(" How to change it: {how}"))
        .unwrap_or_default();
    format!(
        "refusing to remove `{name}`: it was not installed by the skills CLI (installed by {owner}), \
         so `npx skills remove` cannot manage it.{how}"
    )
}

/// The `Manage:` suggestion `show` prints for a skill, when one applies.
pub(crate) fn suggestion(name: &str, records: &[&SkillRecord]) -> Option<String> {
    // Display names may contain spaces; fall back to the folder name.
    let name = validate_name("skill name", name)
        .ok()
        .or_else(|| records.iter().find_map(|r| folder_name(r)))
        .filter(|n| validate_name("skill name", n).is_ok())?;
    let owned = records.iter().find(|r| owned_by_skills_cli(r));
    Some(match owned {
        Some(record) => {
            let global = record
                .lockfile_provenance
                .as_ref()
                .and_then(|l| l.lock_scope.as_deref())
                == Some("global");
            let flag = if global { " --global" } else { "" };
            format!(
                "loadglass manage skills update {name}{flag} · \
                 loadglass manage skills remove {name}{flag}"
            )
        }
        None => format!("loadglass manage link {name} --to <CLIENT>"),
    })
    .map(|line| {
        let copies = records
            .iter()
            .filter_map(|r| r.group.as_ref())
            .any(|g| g.copy_count > 1);
        if copies {
            format!("{line} · loadglass manage dedupe {name} --keep <PATH>")
        } else {
            line
        }
    })
}

/// POSIX-quoted rendering of an argv, for display only; nothing is run through a shell.
pub(crate) fn shell_words(program: &str, argv: &[String]) -> String {
    std::iter::once(program)
        .chain(argv.iter().map(String::as_str))
        .map(quote)
        .collect::<Vec<_>>()
        .join(" ")
}

pub(crate) fn quote(word: &str) -> String {
    let plain = !word.is_empty()
        && word
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_./:@=^~,+".contains(&b));
    if plain {
        word.to_owned()
    } else {
        format!("'{}'", word.replace('\'', "'\\''"))
    }
}

#[cfg(test)]
mod tests;
