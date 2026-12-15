import QtQuick
import qs.Commons as Commons

// Converts the shared snapshot into the records consumed by the panel. All
// list updates are explicit assignments so ListView sees the first completed
// scan without relying on nested JavaScript binding invalidation.
//
// Ownership comes from the CLI's `control` object (who installed a record,
// whether it is active, and how it can be disabled). The panel groups by that
// owner: what you installed first, then plugin, built-in, and distro records.
QtObject {
  id: root

  property var snapshot: null
  // The panel's Translations (i18n/<code>.json). Labels go through tr()/trn()
  // inside bindings; labels stored on records are rebuilt on a language switch.
  property var strings: null
  function tr(key) { return root.strings ? root.strings.t(key) : key }
  function trn(key, count) {
    return root.strings ? root.strings.tn(key, count).arg(Commons.I18n.formatNumber(count)) : String(count)
  }
  property string omarchyPath: ""
  property string searchText: ""
  property string kindFilter: "skill"
  property string clientFilter: ""
  property string scopeFilter: ""
  property string originFilter: ""
  property string defaultKindFilter: "skill"
  property string defaultEvidenceMode: "mine"
  // Persisted owner filter. The property keeps its historical name so saved
  // browse state from older versions is migrated instead of discarded.
  property string evidenceModeOverride: ""
  property int selectedIndex: 0
  // Plugins whose contents show under them in the Plugins tab, by id. Kept
  // while the shell runs; never saved.
  property var expandedPlugins: ({})

  readonly property var supportedKindFilters: ["skill", "mcp", "plugin", "marketplace", "diagnostic"]
  readonly property var kindTabs: [
    { id: "skill", label: root.tr("kind.tab.skill") },
    { id: "mcp", label: root.tr("kind.tab.mcp") },
    { id: "plugin", label: root.tr("kind.tab.plugin") },
    { id: "marketplace", label: root.tr("kind.tab.marketplace") },
    { id: "diagnostic", label: root.tr("kind.tab.diagnostic") }
  ]
  readonly property var ownerTabs: [
    { id: "mine", label: root.tr("owner.tab.mine"), title: root.tr("owner.title.mine") },
    { id: "account", label: root.tr("owner.tab.account"), title: root.tr("owner.title.account") },
    { id: "plugin", label: root.tr("owner.tab.plugin"), title: root.tr("owner.title.plugin") },
    { id: "harness", label: root.tr("owner.tab.harness"), title: root.tr("owner.title.harness") },
    { id: "distro", label: root.tr("owner.tab.distro"), title: root.tr("owner.title.distro") },
    { id: "unknown", label: root.tr("owner.tab.unknown"), title: root.tr("owner.title.unknown") },
    { id: "inactive", label: root.tr("owner.tab.inactive"), title: root.tr("owner.title.inactive") },
    { id: "all", label: root.tr("owner.tab.all"), title: root.tr("owner.title.all") }
  ]
  readonly property var supportedEvidenceModes: ["mine", "account", "plugin", "harness", "distro", "unknown", "inactive", "all"]
  readonly property string effectiveKindFilter: root.currentKindFilter()
  readonly property string effectiveEvidenceMode: root.currentEvidenceMode()

  property var records: []
  property var visibleRecords: []
  // Clients installed on this machine (the snapshot's detectedClients, or
  // the clients of present sources in older snapshots). Icons and the
  // client filter only ever offer these.
  property var availableClientIds: ({})
  // The agent list the CLI ships in every snapshot (`scan.clients`): id →
  // { label, mark, logo, skillsTarget, mcpTarget }. The plugin keeps no
  // table of its own; older snapshots without it show ids.
  property var clientInfo: ({})
  // Agents the user hid (`loadglass agents hide`). The CLI already removed
  // their records; this keeps fallbacks from bringing their names back.
  property var hiddenClientIds: ({})
  // `ls --for <client>` rows keyed by record id once the CLI has resolved
  // the current client filter; null until then. With rows, the client
  // filter keeps what that client reads, shared roots included.
  property var effectiveRows: null
  // Filter choices for the header, refreshed with the visible records.
  property var clientChoices: []
  property var scopeChoices: []
  property var kindCounts: ({})
  property var ownerCounts: ({})
  // When a search finds nothing under the current kind and owner, where it
  // does match ("2 skills · 1 in other owner groups"); empty otherwise.
  property string searchElsewhere: ""
  // With an empty list: records the client/scope filters hide here.
  property int hiddenByFilters: 0
  property int secondaryRecordCount: 0
  property int mineCount: 0
  property int recordsRevision: 0

  readonly property var selectedRecord: visibleRecords.length > 0
    ? visibleRecords[Math.min(selectedIndex, visibleRecords.length - 1)]
    : null
  readonly property int activeFilterCount:
    (clientFilter !== "" ? 1 : 0) + (scopeFilter !== "" ? 1 : 0)

  onSnapshotChanged: rebuildRecords()
  onOmarchyPathChanged: rebuildRecords()
  onSearchTextChanged: rebuildVisibleRecords()
  onKindFilterChanged: rebuildVisibleRecords()
  onClientFilterChanged: rebuildVisibleRecords()
  onScopeFilterChanged: rebuildVisibleRecords()
  onOriginFilterChanged: rebuildVisibleRecords()
  onEffectiveRowsChanged: rebuildVisibleRecords()
  onDefaultKindFilterChanged: rebuildVisibleRecords()
  onDefaultEvidenceModeChanged: rebuildVisibleRecords()
  onEvidenceModeOverrideChanged: rebuildVisibleRecords()
  Component.onCompleted: rebuildRecords()

  function currentKindFilter() {
    var configured = String(root.kindFilter || "").toLowerCase().trim()
    return root.supportedKindFilters.indexOf(configured) >= 0
      ? configured : root.defaultKindFilter
  }

  // Older settings and saved state used evidence modes. Map them onto owners.
  function normalizeOwner(value) {
    var mode = String(value || "").toLowerCase().trim()
    if (mode === "important" || mode === "user") return "mine"
    if (mode === "system") return "harness"
    if (mode === "catalog") return "inactive"
    return root.supportedEvidenceModes.indexOf(mode) >= 0 ? mode : ""
  }

  function currentEvidenceMode() {
    var configured = root.normalizeOwner(root.evidenceModeOverride)
    if (configured !== "") return configured
    var fallback = root.normalizeOwner(root.defaultEvidenceMode)
    return fallback !== "" ? fallback : "mine"
  }

  function ownerTab(id) {
    for (var i = 0; i < root.ownerTabs.length; i++)
      if (root.ownerTabs[i].id === id) return root.ownerTabs[i]
    return root.ownerTabs[root.ownerTabs.length - 1]
  }

  function ownerRank(id) {
    for (var i = 0; i < root.ownerTabs.length; i++)
      if (root.ownerTabs[i].id === id) return i
    return root.ownerTabs.length
  }

  function rebuildRecords() {
    // Readers are filtered by installed clients, so resolve those first.
    var hidden = {}
    var hiddenList = root.snapshot && root.snapshot.scan && Array.isArray(root.snapshot.scan.hiddenClients)
      ? root.snapshot.scan.hiddenClients : []
    for (var h = 0; h < hiddenList.length; h++) hidden[String(hiddenList[h])] = true
    root.hiddenClientIds = hidden
    root.clientInfo = clientCatalog(root.snapshot)
    root.availableClientIds = detectedClientIds(root.snapshot, [])
    var nextRecords = buildRecords(root.snapshot)
    if (Object.keys(root.availableClientIds).length === 0)
      root.availableClientIds = observedClientIds(nextRecords)
    root.records = nextRecords
    var mine = 0
    var secondary = 0
    for (var i = 0; i < nextRecords.length; i++) {
      var record = nextRecords[i]
      if (record.kind !== "skill" && record.kind !== "mcp" && record.kind !== "plugin") continue
      if (record.owner === "mine") mine++
      else secondary++
    }
    root.mineCount = mine
    root.secondaryRecordCount = secondary
    rebuildVisibleRecords()
  }

  function rebuildVisibleRecords() {
    var kinds = {}
    var owners = {}
    var kind = root.currentKindFilter()
    var owner = root.currentEvidenceMode()
    // Tab counts answer "how many would I see there", so they honour the
    // client, scope, and search filters, not just kind and owner.
    for (var i = 0; i < root.records.length; i++) {
      var record = root.records[i]
      if (!root.passesFilters(record)) continue
      if (root.ownerMatches(record, owner)) kinds[record.kind] = (kinds[record.kind] || 0) + 1
      if (record.kind === kind) {
        owners[record.owner] = (owners[record.owner] || 0) + 1
        if (record.owner !== "inactive") owners.all = (owners.all || 0) + 1
      }
    }
    root.kindCounts = kinds
    root.ownerCounts = owners
    root.visibleRecords = filterRecords(root.records)
    root.clientChoices = facetValues("client")
    root.scopeChoices = facetValues("scope")
    root.searchElsewhere = root.visibleRecords.length === 0 ? searchElsewhereText(kind, owner) : ""
    root.hiddenByFilters = root.visibleRecords.length === 0 ? hiddenByFiltersCount(kind, owner) : 0
    root.recordsRevision++
  }

  // What a plugin brings: scanned skills and MCP servers by count, then the
  // parts its folders or manifest declare that are not itemized (LSP
  // servers, commands, agents, hooks). Mirrors the CLI's plugin_contents.
  function pluginParts(record) {
    if (!record || record.kind !== "plugin") return []
    var parts = []
    if (record.childSkills > 0) parts.push(root.trn("count.skill", record.childSkills))
    if (record.childMcps > 0) parts.push(root.trn("count.mcp", record.childMcps))
    var capabilities = record.capabilities || []
    for (var i = 0; i < capabilities.length; i++) {
      var capability = String(capabilities[i])
      if (capability === "Skills" || capability === "MCP servers") continue
      var label = capability.indexOf("LSP") === 0 ? capability : capability.toLowerCase()
      if (parts.indexOf(label) < 0) parts.push(label)
    }
    return parts
  }

  // ---- Plugin actions. Each runs the agent's own command through
  // `loadglass manage plugin …` (`claude plugin uninstall …`); the
  // scan lists only the actions that agent has a command for
  // (`control.manageActions`). Buttons: [{label, tooltip, args, danger}].
  function pluginActions(record) {
    var actions = []
    if (!record || record.kind !== "plugin" || record.owner === "inactive") return actions
    if (!/^[A-Za-z0-9._-]{1,100}$/.test(record.name) || !/^[a-z0-9-]{1,40}$/.test(record.client)) return actions
    var agent = root.clientLabel(record.client)
    var offered = record.manageActions || []
    // Toggles first; the destructive one last.
    var verbs = [
      { verb: "disable", label: "manage.disable", run: "manage.disableRun", tip: "manage.pluginDisableTooltip" },
      { verb: "enable", label: "manage.enable", run: "manage.enableRun", tip: "manage.pluginEnableTooltip" },
      { verb: "remove", label: "manage.remove", run: "manage.removeRun", tip: "manage.pluginRemoveTooltip" }
    ]
    for (var v = 0; v < verbs.length; v++) {
      var entry = verbs[v]
      if (offered.indexOf(entry.verb) < 0) continue
      actions.push({ label: root.tr(entry.label), danger: entry.verb === "remove",
        args: ["plugin", entry.verb, record.name, "--client", record.client],
        runLabel: root.tr(entry.run).arg(record.name),
        tooltip: root.tr(entry.tip).arg(agent) })
    }
    return actions
  }

  // Manual steps for plugin actions an agent has no command for:
  // { title, reason, steps, note, hideHow } or null. hideHow: the card
  // replaces the How card.
  function pluginSteps(record) {
    if (!record || record.kind !== "plugin" || record.owner === "inactive") return null
    var name = record.name
    var offered = record.manageActions || []
    if (record.client === "cursor" && (record.canRemove === "in-client" || record.canDisable === "in-client")) {
      return { title: root.tr("steps.removeIn").arg(root.agentAppName("cursor")),
        reason: root.tr("steps.noCommand").arg(root.agentAppName("cursor")),
        steps: [root.tr("steps.cursor.1"), root.tr("steps.cursor.2").arg(name), root.tr("steps.cursor.3")],
        note: root.tr("steps.cursor.note"), hideHow: true }
    }
    if (record.client === "codex" && record.canDisable === "yes" && offered.indexOf("disable") < 0) {
      return { title: root.tr("steps.toggleIn").arg("Codex"),
        reason: root.tr("steps.noToggleCommand").arg("Codex"),
        steps: [root.tr("steps.codex.1"), root.tr("steps.codex.2").arg(name)],
        note: "", hideHow: true }
    }
    return null
  }

  // Skills and MCP servers a plugin record contains, skills first.
  function pluginChildren(record) {
    if (!record || record.kind !== "plugin" || record.id === "") return []
    var children = []
    for (var i = 0; i < root.records.length; i++) {
      var candidate = root.records[i]
      if ((candidate.kind === "skill" || candidate.kind === "mcp") && candidate.pluginId === record.id)
        children.push(candidate)
    }
    children.sort(function(a, b) {
      return a.kind === b.kind ? a.name.localeCompare(b.name) : (a.kind === "skill" ? -1 : 1)
    })
    return children
  }

  // The plugin record a skill or MCP server came with, or null.
  function pluginOf(record) {
    if (!record || record.pluginId === "" || record.kind === "plugin") return null
    for (var i = 0; i < root.records.length; i++)
      if (root.records[i].kind === "plugin" && root.records[i].id === record.pluginId) return root.records[i]
    return null
  }

  function recordMatchesQuery(record, query) {
    return [record.name, record.summary, record.client, (record.clients || []).join(" "),
      record.installer, record.path, record.locationsText, record.endpoint]
      .join(" ").toLowerCase().indexOf(query) !== -1
  }

  function searchElsewhereText(kind, owner) {
    var query = root.searchText.trim().toLowerCase()
    if (query === "") return ""
    var byKind = {}
    var otherOwners = 0
    for (var i = 0; i < root.records.length; i++) {
      var record = root.records[i]
      if (!root.passesFilters(record)) continue
      if (record.kind !== kind) {
        if (root.ownerMatches(record, owner)) byKind[record.kind] = (byKind[record.kind] || 0) + 1
      } else if (!root.ownerMatches(record, owner)) otherOwners++
    }
    var parts = []
    var order = ["skill", "mcp", "plugin", "marketplace", "diagnostic"]
    var nouns = { skill: "count.skill", mcp: "count.mcp", plugin: "count.plugin",
      marketplace: "count.marketplace", diagnostic: "count.diagnostic" }
    for (var k = 0; k < order.length; k++) {
      var count = byKind[order[k]] || 0
      if (count > 0) parts.push(root.trn(nouns[order[k]], count))
    }
    if (otherOwners > 0) parts.push(root.trn("count.otherOwners", otherOwners))
    return parts.join(" · ")
  }

  // ---------------------------------------------------------------- labels

  function clientCatalog(value) {
    var list = value && value.scan && Array.isArray(value.scan.clients) ? value.scan.clients : []
    var result = {}
    for (var i = 0; i < list.length; i++) {
      var entry = list[i] || {}
      var id = String(entry.id || "").toLowerCase()
      if (!/^[a-z0-9-]{1,40}$/.test(id)) continue
      result[id] = {
        label: String(entry.label || id),
        mark: String(entry.mark || ""),
        // A file stem only, so a snapshot can never point outside assets/.
        logo: /^[a-z0-9-]{1,40}$/.test(String(entry.logo || "")) ? String(entry.logo) : "",
        skillsTarget: entry.skillsTarget === true,
        mcpTarget: entry.mcpTarget === true
      }
    }
    return result
  }

  function clientLabel(value) {
    var id = String(value || "").toLowerCase()
    if (id === "shared" || id === "omarchy") return root.tr("client.shared")
    var info = root.clientInfo[id]
    return info ? info.label : String(value || "")
  }

  // Scope words the CLI uses; anything else is shown as written.
  function scopeLabel(scope) {
    switch (String(scope || "")) {
    case "global": return root.tr("scope.global")
    case "workspace": return root.tr("scope.workspace")
    case "project": return root.tr("scope.project")
    case "user": return root.tr("scope.user")
    default: return String(scope || "")
    }
  }

  function kindLabel(kind) {
    switch (String(kind || "")) {
    case "skill": return root.tr("kind.skill")
    case "mcp": return root.tr("kind.mcp")
    case "plugin": return root.tr("kind.plugin")
    case "marketplace": return root.tr("kind.marketplace")
    case "diagnostic": return root.tr("kind.diagnostic")
    default: return String(kind || "")
    }
  }

  function identityLabel(record) {
    if (!record) return ""
    var client = String(record.client || "").toLowerCase()
    return client === "shared" || client === "omarchy" || client === ""
      ? root.tr("client.shared") : clientLabel(client)
  }

  function supportedClients(record) {
    if (!record) return ""
    var values = record.clients || []
    var labels = []
    var seen = {}
    for (var i = 0; i < values.length; i++) {
      var value = String(values[i] || "").toLowerCase()
      if (value === "shared" || value === "omarchy" || value === "") continue
      var label = clientLabel(value)
      // A folder placed for a client you do not have (Omarchy seeds
      // ~/.pi/agent/skills either way) says so instead of implying use.
      var normalized = normalizedClient(value)
      if (Object.keys(root.availableClientIds).length > 0 && normalized !== ""
          && !root.availableClientIds[normalized]) label = root.tr("client.notInstalled").arg(label)
      if (label !== "" && !seen[label]) {
        seen[label] = true
        labels.push(label)
      }
    }
    if (labels.length === 0 && record.client && record.client !== "shared")
      labels.push(clientLabel(record.client))
    return labels.join(", ")
  }

  // Short, human sentence for the owner shown in rows and the inspector.
  function ownerSentence(record) {
    if (!record) return ""
    var installer = String(record.installer || "")
    switch (record.installedBy) {
    case "user":
      if (record.linkedFrom) return root.tr("owner.by.userLinked").arg(record.linkedFrom)
      // No link, lock, or plugin explains a skill of yours: put there by hand.
      return record.kind === "skill" && !record.lockName ? root.tr("owner.by.userHand") : root.tr("owner.by.user")
    case "skills-cli":
      return record.lockName ? root.tr("owner.by.skillsCliFrom").arg(record.lockName) : root.tr("owner.by.skillsCli")
    case "sync": return installer !== "" ? root.tr("owner.by.syncFrom").arg(installer) : root.tr("owner.by.syncAccount")
    case "plugin": return root.tr("owner.by.plugin").arg(installer)
    case "harness":
      return record.pluginId !== ""
        ? root.tr("owner.by.harnessPlugin").arg(clientLabel(record.client)).arg(installer)
        : installer !== "" ? root.tr("owner.by.harness").arg(clientLabel(installer)) : root.tr("owner.by.harnessClient")
    case "distro": return installer === "omarchy" ? "Omarchy" : installer !== "" ? installer : root.tr("owner.by.distro")
    default: return root.tr("owner.by.unknown")
    }
  }

  function stateLabel(state) {
    switch (String(state || "")) {
    case "active": return root.tr("state.active")
    case "disabled": return root.tr("state.disabled")
    case "inactive": return root.tr("state.inactive")
    case "installed": return root.tr("state.installed")
    default: return ""
    }
  }

  function disableSentence(record) {
    if (!record) return ""
    switch (record.canDisable) {
    case "yes": return root.tr("control.yes")
    case "via-plugin": return root.tr("control.disableViaPlugin")
    case "per-client": return root.tr("control.perClient")
    case "in-client": return root.tr("control.inClient").arg(root.agentAppName(record.client))
    case "no": return root.tr("control.no")
    default: return root.tr("control.disableUnknown")
    }
  }

  function removeSentence(record) {
    if (!record) return ""
    switch (record.canRemove) {
    case "yes": return root.tr("control.yes")
    case "via-plugin": return root.tr("control.removeViaPlugin")
    case "in-client": return root.tr("control.inClient").arg(root.agentAppName(record.client))
    case "via-owner": return record.installer === "omarchy"
      ? root.tr("control.returnsWithOwner").arg("Omarchy") : root.tr("control.returnsWithItsOwner")
    default: return root.tr("control.no")
    }
  }

  // The app a person opens to change a plugin by hand. ~/.cursor/plugins is
  // shared by the Grok Build desktop app (formerly Cursor) and Grok Bot, and
  // the disk does not record which one installed a plugin.
  function agentAppName(client) {
    return String(client) === "cursor" ? "Grok Build or Grok Bot" : root.clientLabel(client)
  }

  function shortPath(path) {
    var value = String(path || "")
    // The home the scan resolved against (`--home` scans), else the shell's.
    var scanHome = root.snapshot && root.snapshot.scan ? String(root.snapshot.scan.home || "") : ""
    var home = (scanHome !== "" ? scanHome : String(root.homePath || "")).replace(/\/+$/, "")
    if (home !== "" && value.indexOf(home + "/") === 0) return "~" + value.slice(home.length)
    // Scanned projects outside the home read as <project>/rest.
    var workspaces = root.snapshot && root.snapshot.scan ? (root.snapshot.scan.workspaces || []) : []
    for (var i = 0; i < workspaces.length; i++) {
      var workspace = String(workspaces[i] || "").replace(/\/+$/, "")
      if (workspace !== "" && value.indexOf(workspace + "/") === 0)
        return workspace.slice(workspace.lastIndexOf("/") + 1) + value.slice(workspace.length)
    }
    return value
  }

  // The folder a skill copy lives in, e.g. "~/.claude/skills" or
  // "acme-web/.agents/skills", to tell drifted copies apart in the list.
  function copyRoot(path) {
    var value = shortPath(path)
    var marker = value.lastIndexOf("/skills/")
    return marker > 0 ? value.slice(0, marker + "/skills".length) : value
  }

  property string homePath: ""

  // ------------------------------------------------------------- ownership

  function ownerOf(kind, raw) {
    if (kind === "diagnostic") return "issue"
    if (kind === "marketplace" || kind === "source") return "catalog"
    var control = raw ? raw.control : null
    if (control) {
      // The CLI writes the owner group (`control.group`); older snapshots
      // get the same rule here.
      var group = String(control.group || "")
      if (root.supportedEvidenceModes.indexOf(group) >= 0 && group !== "all") return group
      if (control.state === "inactive") return "inactive"
      switch (String(control.installedBy || "")) {
      case "user":
      case "skills-cli": return "mine"
      case "sync": return "account"
      case "plugin": return "plugin"
      case "harness": return "harness"
      case "distro": return "distro"
      default: return "unknown"
      }
    }
    // Snapshots from older CLIs carry no control evidence. Fall back to the
    // historical origin classification so the panel keeps working.
    var origin = String(raw && raw.origin || "").toLowerCase()
    if (kind === "plugin" && raw && raw.isInstalled === false) return "inactive"
    if (["native", "installer", "shared", "authorized"].indexOf(origin) !== -1) return "mine"
    if (origin === "plugin") return "plugin"
    if (origin === "managed") return "harness"
    if (origin === "system") return "distro"
    return "unknown"
  }

  function ownerMatches(record, owner) {
    if (record.kind === "diagnostic" || record.kind === "marketplace") return true
    if (owner === "all") return record.owner !== "inactive"
    return record.owner === owner
  }

  function addRecord(target, kind, record, name, client, scope, status, origin,
                     workspace, transport, path, summary, clients) {
    var control = record && record.control ? record.control : null
    var owner = root.ownerOf(kind, record)
    target.push({
      kind: kind,
      id: String(record.id || ""),
      name: String(name || root.tr("record.unnamed")),
      client: String(client || ""),
      scope: String(scope || ""),
      status: String(status || ""),
      origin: String(origin || ""),
      owner: owner,
      ownerRank: root.ownerRank(owner),
      ownerTitle: root.ownerTab(owner).title,
      installedBy: control ? String(control.installedBy || "") : "",
      installer: control ? String(control.installer || "") : "",
      linkedFrom: control ? String(control.linkedFrom || "") : "",
      lockName: record.lockfileProvenance ? String(record.lockfileProvenance.source || "") : "",
      state: control ? String(control.state || "")
        : (String(status || "") === "disabled" ? "disabled" : owner === "inactive" ? "inactive" : "active"),
      canDisable: control ? String(control.canDisable || "") : "unknown",
      canRemove: control ? String(control.canRemove || "") : "",
      how: control ? String(control.how || "") : "",
      configPath: control ? String(control.configPath || "") : "",
      pluginId: control ? String(control.pluginId || "") : "",
      // Plugins: `manage plugin` actions the agent has a command for.
      manageActions: control && Array.isArray(control.manageActions) ? control.manageActions.map(String) : [],
      capabilities: Array.isArray(record.capabilities) ? record.capabilities.map(String) : [],
      workspace: String(workspace || ""),
      transport: String(transport || ""),
      path: String(path || ""),
      summary: String(summary || ""),
      version: String(record.version || ""),
      isInstalled: record.isInstalled !== false,
      marketplaceName: String(record.marketplaceName || ""),
      hasSecretRisk: record.hasSecretRisk === true,
      environmentKeys: record.environmentKeys || [],
      endpoint: String(record.endpoint || ""),
      severity: String(record.severity || ""),
      recovery: String(record.recovery || ""),
      lockSource: record.lockfileProvenance
        ? String(record.lockfileProvenance.sourceURL || record.lockfileProvenance.source || "") : "",
      lockScope: record.lockfileProvenance ? String(record.lockfileProvenance.lockScope || "") : "",
      // RFC 3339 from the skills lock; "" when it records none.
      lockUpdated: record.lockfileProvenance ? String(record.lockfileProvenance.updatedAt || "") : "",
      lockInstalled: record.lockfileProvenance ? String(record.lockfileProvenance.installedAt || "") : "",
      clients: clients || (client ? [client] : []),
      canonicalPath: String(record.canonicalPath || ""),
      isSymlink: record.isSymlink === true,
      contentFingerprint: String(record.contentFingerprint || ""),
      section: "",
      childSkills: 0,
      childMcps: 0,
      duplicateKind: "",
      copyCount: record.group ? Number(record.group.copyCount || 1) : 1,
      drift: record.group ? String(record.group.drift || "none") : "none",
      // Estimated by the CLI (characters / 4); -1 when the snapshot has none.
      // MCP servers never carry one: their tool lists are not known statically.
      alwaysOnTokens: record.contextCost ? Number(record.contextCost.alwaysOnTokens || 0) : -1,
      fullTokens: record.contextCost ? Number(record.contextCost.fullTokens || 0) : -1,
      duplicateLocationCount: 0,
      // Per-reader on/off switches (readerSwitches); empty when none.
      switches: ({}),
      offClients: [],
      locations: [],
      locationsText: "",
      formatClients: []
    })
  }

  function skillGroupKey(skill) {
    var content = String(skill.contentFingerprint || "")
    if (content !== "") return "content:" + content
    var canonical = String(skill.canonicalPath || "")
    if (canonical !== "") return "target:" + canonical
    return "occurrence:" + String(skill.id || "")
  }

  function skillLocation(skill) {
    return {
      path: String(skill.path || ""),
      canonicalPath: String(skill.canonicalPath || ""),
      client: String(skill.primaryClient || ""),
      scope: String(skill.scope || ""),
      origin: String(skill.origin || ""),
      workspace: String(skill.workspaceName || ""),
      isSymlink: skill.isSymlink === true,
      installedBy: String(skill.control && skill.control.installedBy || ""),
      // `manage dedupe` can keep this copy and link another to it.
      canKeep: !!(skill.group && skill.group.canKeep === true)
    }
  }

  function decorateSkillRecord(record, locations) {
    var unique = []
    var seen = {}
    for (var i = 0; i < locations.length; i++) {
      var key = locations[i].path
      if (!seen[key]) {
        seen[key] = true
        unique.push(locations[i])
      }
    }
    unique.sort(function(left, right) { return left.path.localeCompare(right.path) })
    var canonicalPaths = {}
    for (var c = 0; c < unique.length; c++)
      canonicalPaths[String(unique[c].canonicalPath || unique[c].path)] = true
    record.locations = unique
    record.locationsText = unique.map(function(location) { return location.path }).join("\n")
    record.duplicateLocationCount = unique.length
    if (unique.length > 1)
      record.duplicateKind = Object.keys(canonicalPaths).length === 1 ? "symlink" : "copy"
  }

  function detectedClientIds(value, records) {
    var result = {}
    var listed = value && value.scan && Array.isArray(value.scan.detectedClients)
      ? value.scan.detectedClients : null
    if (!listed) {
      listed = []
      var sources = value && Array.isArray(value.sources) ? value.sources : []
      for (var s = 0; s < sources.length; s++)
        if (String(sources[s].status || "") === "present") listed.push(sources[s].client)
    }
    for (var i = 0; i < listed.length; i++) {
      var normalized = normalizedClient(listed[i])
      if (normalized !== "") result[normalized] = true
    }
    return Object.keys(result).length > 0 ? result : observedClientIds(records || [])
  }

  // Installed clients that read any copy of a skill: native owners plus
  // the clients each copy's location is compatible with (shared ~/.agents
  // readers). Sorted by label.
  function skillReaders(occurrences) {
    var seen = {}
    for (var i = 0; i < occurrences.length; i++) {
      var listed = [occurrences[i].primaryClient].concat(occurrences[i].compatibleClients || [])
      for (var c = 0; c < listed.length; c++) {
        var normalized = normalizedClient(listed[c])
        if (normalized !== "" && root.availableClientIds[normalized]) seen[normalized] = true
      }
    }
    var result = Object.keys(seen)
    result.sort(function(left, right) { return root.clientLabel(left).localeCompare(root.clientLabel(right)) })
    return result
  }

  // Per-agent on/off switches (ADR-023) for one displayed record, from its
  // occurrences' `control.toggleFor` / `control.disabledFor`:
  // { client: { switchable, off, viaPlugin, file } }. A reader gets an entry
  // only when `manage skills|mcp disable|enable --client` can flip it
  // (switchable; off when a switchable copy is off for it), or when every
  // copy it reads is off because its plugin is (viaPlugin, not switchable).
  // `file` is the MCP config path to pass as --file when that agent defines
  // the name in several files; "" otherwise. `allMcps` is the snapshot's
  // MCP list (only used for MCP records).
  function readerSwitches(kind, occurrences, allMcps) {
    // Snapshot lists may reach QML as array-likes; absent stays null.
    var listOf = function(value) {
      return value !== undefined && value !== null && typeof value.length === "number"
        && typeof value !== "string" ? Array.prototype.slice.call(value) : null
    }
    var clientsOf = function(value) {
      var list = listOf(value) || []
      var result = []
      for (var i = 0; i < list.length; i++) {
        var normalized = normalizedClient(list[i])
        if (normalized !== "" && result.indexOf(normalized) < 0) result.push(normalized)
      }
      return result
    }
    // disabledFor names the agents that have it off, even while the record
    // stays active for others; older snapshots only say "disabled".
    var offFor = function(control, client) {
      return listOf(control.disabledFor) !== null
        ? clientsOf(control.disabledFor).indexOf(client) >= 0
        : String(control.state || "") === "disabled"
    }
    var result = {}
    var pluginOff = {}
    var loaded = {}
    for (var i = 0; i < occurrences.length; i++) {
      var occurrence = occurrences[i]
      var control = occurrence.control || {}
      if (root.ownerOf(kind, occurrence) === "inactive" || String(control.state || "") === "inactive") continue
      var toggles = clientsOf(control.toggleFor)
      for (var t = 0; t < toggles.length; t++) {
        var client = toggles[t]
        var entry = result[client] || { switchable: true, off: false, viaPlugin: false, file: "" }
        if (offFor(control, client)) entry.off = true
        if (kind === "mcp") {
          var defined = (allMcps || []).filter(function(other) {
            return String(other.name || "") === String(occurrence.name || "")
              && normalizedClient(other.client) === client
              && String(other.control && other.control.state || "") !== "inactive"
          })
          if (defined.length > 1) entry.file = String(occurrence.path || "")
        }
        result[client] = entry
      }
      var readers = clientsOf([kind === "mcp" ? occurrence.client : occurrence.primaryClient]
        .concat(occurrence.compatibleClients || []))
      for (var r = 0; r < readers.length; r++) {
        if (String(control.pluginId || "") !== "" && offFor(control, readers[r])) pluginOff[readers[r]] = true
        else if (!offFor(control, readers[r])) loaded[readers[r]] = true
      }
    }
    for (var off in pluginOff)
      if (!result[off] && !loaded[off]) result[off] = { switchable: false, off: true, viaPlugin: true, file: "" }
    return result
  }

  // Agents that have a record off while it is not loaded for them through
  // another copy, e.g. ["codex"]: drawn faded with "Off in Codex".
  function offClients(kind, occurrences) {
    var listOf = function(value) {
      return value !== undefined && value !== null && typeof value.length === "number"
        && typeof value !== "string" ? Array.prototype.slice.call(value) : null
    }
    var off = {}
    var loaded = {}
    for (var i = 0; i < occurrences.length; i++) {
      var occurrence = occurrences[i]
      var control = occurrence.control || {}
      if (root.ownerOf(kind, occurrence) === "inactive" || String(control.state || "") === "inactive") continue
      var named = listOf(control.disabledFor)
      var readers = [kind === "mcp" ? occurrence.client : occurrence.primaryClient]
        .concat(listOf(occurrence.compatibleClients) || [])
      for (var r = 0; r < readers.length; r++) {
        var client = normalizedClient(readers[r])
        if (client === "" || client === "shared") continue
        var isOff = named !== null
          ? named.map(normalizedClient).indexOf(client) >= 0
          : String(control.state || "") === "disabled"
        if (isOff) off[client] = true
        else loaded[client] = true
      }
    }
    return Object.keys(off).filter(function(client) { return !loaded[client] }).sort()
  }

  // Where `manage link` can put a skill: installed clients with a global
  // skills directory that do not already read it.
  function linkTargets(record) {
    if (!record || record.kind !== "skill" || record.owner === "inactive") return []
    var dirs = root.snapshot && root.snapshot.scan && root.snapshot.scan.clientSkillDirs
      ? root.snapshot.scan.clientSkillDirs : {}
    var readers = record.readers || []
    var result = Object.keys(dirs).filter(function(client) {
      return root.availableClientIds[client] && readers.indexOf(client) < 0
    })
    result.sort(function(left, right) { return root.clientLabel(left).localeCompare(root.clientLabel(right)) })
    return result
  }

  // Who reads a record, for the inspector: installed readers, and clients
  // it was placed for that are not installed here.
  function readersOf(record) {
    if (!record) return { installed: [], absent: [] }
    var installed = (record.readers || []).length > 0 ? record.readers.slice() : root.installedClients(record)
    var absent = []
    var listed = record.clients || []
    for (var i = 0; i < listed.length; i++) {
      var normalized = normalizedClient(listed[i])
      if (normalized !== "" && !root.availableClientIds[normalized] && !root.hiddenClientIds[normalized]
          && absent.indexOf(normalized) < 0)
        absent.push(normalized)
    }
    return { installed: installed, absent: absent }
  }

  // A record's clients that are installed here, in record order.
  function installedClients(record) {
    var result = []
    var listed = record && record.clients ? record.clients : []
    for (var i = 0; i < (listed.length || 0); i++) {
      var normalized = normalizedClient(listed[i])
      if (normalized !== "" && root.availableClientIds[normalized] && result.indexOf(normalized) < 0)
        result.push(normalized)
    }
    return result
  }

  function clientMatches(record, client) {
    if (root.effectiveRows && record.kind === root.currentKindFilter()
        && (record.kind === "skill" || record.kind === "mcp")) {
      var ids = record.occurrenceIds && record.occurrenceIds.length > 0 ? record.occurrenceIds : [record.id]
      for (var i = 0; i < ids.length; i++)
        if (root.effectiveRows[String(ids[i])]) return true
      return false
    }
    var listed = (record.readers || []).length > 0 ? record.readers : (record.clients || [record.client])
    return listed.some(function(entry) {
      return String(entry || "").toLowerCase() === client
    })
  }

  function observedClientIds(value) {
    var result = {}
    for (var i = 0; i < (value || []).length; i++) {
      var normalized = normalizedClient(value[i].client)
      if (normalized !== "" && !root.hiddenClientIds[normalized]) result[normalized] = true
    }
    return result
  }

  function normalizedClient(client) {
    var value = String(client || "").toLowerCase().trim()
    // Exact ids first, so `claude-desktop` stays apart from Claude Code.
    if (root.clientInfo[value]) return value
    // An older CLI sends no catalog: trust exact ids, never merge by substring.
    if (Object.keys(root.clientInfo).length === 0) return /^[a-z0-9-]{1,40}$/.test(value) ? value : ""
    if (value.indexOf("cowork") !== -1) return "cowork"
    if (value.indexOf("copilot") !== -1) return "copilot"
    if (value.indexOf("claude") !== -1) return "claude"
    if (value.indexOf("codex") !== -1) return "codex"
    if (value.indexOf("cursor") !== -1) return "cursor"
    if (value.indexOf("opencode") !== -1 || value === "open code") return "opencode"
    if (value.indexOf("vscode") !== -1
        || value.indexOf("visual studio code") !== -1) return "vscode"
    return ""
  }

  function buildRecords(value) {
    var result = []
    if (!value) return result
    var skillGroups = {}
    var skillGroupOrder = []
    for (var s = 0; s < (value.skills || []).length; s++) {
      var skill = value.skills[s]
      var groupKey = skillGroupKey(skill)
      if (!skillGroups[groupKey]) {
        skillGroups[groupKey] = { records: [], clients: {} }
        skillGroupOrder.push(groupKey)
      }
      var group = skillGroups[groupKey]
      group.records.push(skill)
      group.clients[String(skill.primaryClient || "")] = true
    }
    for (var g = 0; g < skillGroupOrder.length; g++) {
      var skillGroup = skillGroups[skillGroupOrder[g]]
      // Prefer the occurrence with the most specific owner: a copy you
      // installed beats a distro symlink, which beats a stale cache.
      var primary = skillGroup.records[0]
      for (var candidate = 1; candidate < skillGroup.records.length; candidate++) {
        var next = skillGroup.records[candidate]
        if (root.ownerRank(root.ownerOf("skill", next)) < root.ownerRank(root.ownerOf("skill", primary)))
          primary = next
      }
      var clients = Object.keys(skillGroup.clients).filter(function(client) { return client !== "" })
      clients.sort()
      addRecord(result, "skill", primary, primary.name, primary.primaryClient,
        primary.scope, primary.status, primary.origin, primary.workspaceName,
        "", primary.path, primary.summary, clients)
      root.decorateSkillRecord(result[result.length - 1], skillGroup.records.map(root.skillLocation))
      result[result.length - 1].readers = root.skillReaders(skillGroup.records)
      result[result.length - 1].occurrenceIds = skillGroup.records.map(function(skill) { return String(skill.id || "") })
      result[result.length - 1].switches = root.readerSwitches("skill", skillGroup.records, [])
      result[result.length - 1].offClients = root.offClients("skill", skillGroup.records)
    }
    for (var m = 0; m < (value.mcps || []).length; m++) {
      var mcp = value.mcps[m]
      addRecord(result, "mcp", mcp, mcp.name, mcp.client, mcp.scope, mcp.status,
        mcp.origin, mcp.workspaceName, mcp.transport, mcp.path, String(mcp.endpoint || ""))
      result[result.length - 1].switches = root.readerSwitches("mcp", [mcp], value.mcps || [])
      result[result.length - 1].offClients = root.offClients("mcp", [mcp])
    }
    var pluginIndex = {}
    for (var p = 0; p < (value.plugins || []).length; p++) {
      var plugin = value.plugins[p]
      addRecord(result, "plugin", plugin, plugin.name, plugin.client, plugin.scope,
        plugin.status, plugin.origin, "", "", plugin.path, plugin.summary, null)
      // Icons show the agent that loads it; the manifest's compatibleClients
      // only name formats it also fits (a quiet line in the detail view).
      result[result.length - 1].formatClients = (Array.isArray(plugin.compatibleClients)
        ? plugin.compatibleClients : []).map(String).filter(function(client) {
          return client !== "" && client !== String(plugin.client || "") })
      pluginIndex[String(plugin.id || "")] = result[result.length - 1]
    }
    for (var r = 0; r < result.length; r++) {
      var parent = pluginIndex[result[r].pluginId]
      if (!parent) continue
      if (result[r].kind === "skill") parent.childSkills++
      else if (result[r].kind === "mcp") parent.childMcps++
    }
    for (var a = 0; a < (value.marketplaces || []).length; a++) {
      var marketplace = value.marketplaces[a]
      addRecord(result, "marketplace", marketplace, marketplace.name,
        marketplace.client, marketplace.scope, marketplace.status,
        marketplace.origin, "", "", marketplace.path,
        (marketplace.pluginNames || []).length > 0
          ? root.trn("record.pluginsListed", (marketplace.pluginNames || []).length) : "")
    }
    for (var d = 0; d < (value.diagnostics || []).length; d++) {
      var diagnostic = value.diagnostics[d]
      addRecord(result, "diagnostic", diagnostic, diagnostic.code,
        diagnostic.client, "", diagnostic.severity, "", "", "",
        diagnostic.path, diagnostic.message)
    }
    root.annotateDuplicates(result)
    return result
  }

  // Records of one kind that share a name (two `vercel` MCP servers from
  // different plugins, `openai-bundled` catalogs in three Codex folders)
  // get a short `origin` label that tells them apart: the plugin, else the
  // client, else the folder.
  function annotateDuplicates(records) {
    var groups = {}
    for (var i = 0; i < records.length; i++) {
      var record = records[i]
      record.disambiguator = ""
      if (record.kind === "skill" || record.kind === "diagnostic") continue
      var key = record.kind + "|" + record.name.toLowerCase().replace(/_/g, "-")
      if (!groups[key]) groups[key] = []
      groups[key].push(record)
    }
    for (var name in groups) {
      var group = groups[name]
      if (group.length < 2) continue
      var clients = {}
      for (var g = 0; g < group.length; g++) clients[group[g].client] = true
      var byClient = Object.keys(clients).length === group.length
      var differing = root.differingSegments(group.map(function(entry) { return String(entry.path) }))
      for (var r = 0; r < group.length; r++) {
        var item = group[r]
        if (item.pluginId !== "" && item.installer !== "") item.disambiguator = root.tr("record.pluginNamed").arg(item.installer)
        else if (byClient) item.disambiguator = root.clientLabel(item.client)
        else item.disambiguator = root.folderLabel(differing[r], item.name)
      }
    }
  }

  // For paths that name the same thing, the first folder where they differ.
  function differingSegments(paths) {
    var split = paths.map(function(path) { return path.split("/") })
    var depth = 0
    var shortest = Math.min.apply(null, split.map(function(parts) { return parts.length }))
    while (depth < shortest && split.every(function(parts) { return parts[depth] === split[0][depth] }))
      depth++
    return split.map(function(parts) { return depth < parts.length ? parts[depth] : "" })
  }

  // A short, human label for a differing folder. Tools that install
  // atomically leave `<name>.staging-<uuid>` folders behind; call those what
  // they are and keep the uuid to eight characters. The folder that carries
  // the record's own name is the canonical copy and needs no label.
  function folderLabel(segment, name) {
    var staging = /^(.*)[.-](staging|tmp|bak|old)[-.]?([0-9a-f]{8})[0-9a-f-]*$/i.exec(segment)
    if (staging) return root.tr("record.leftoverCopy").arg(staging[2].toLowerCase()).arg(staging[3])
    if (segment === name) return ""
    return segment.replace(/([0-9a-f]{8})-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}/ig, "$1")
  }

  // Client, scope, and search: the filters that cut across tabs.
  function passesFilters(record) {
    var client = root.clientFilter.toLowerCase()
    var scope = root.scopeFilter.toLowerCase()
    var query = root.searchText.trim().toLowerCase()
    if (client !== "" && !root.clientMatches(record, client)) return false
    if (scope !== "" && String(record.scope).toLowerCase() !== scope) return false
    return query === "" || root.recordMatchesQuery(record, query)
  }

  function hiddenByFiltersCount(kind, owner) {
    if (root.clientFilter === "" && root.scopeFilter === "") return 0
    var query = root.searchText.trim().toLowerCase()
    var count = 0
    for (var i = 0; i < root.records.length; i++) {
      var record = root.records[i]
      if (record.kind === kind && root.ownerMatches(record, owner)
          && (query === "" || root.recordMatchesQuery(record, query))) count++
    }
    return count
  }

  function filterRecords(value) {
    var query = root.searchText.trim().toLowerCase()
    var kind = root.currentKindFilter()
    var owner = root.currentEvidenceMode()
    var client = root.clientFilter.toLowerCase()
    var scope = root.scopeFilter.toLowerCase()
    var visible = (value || []).filter(function(record) {
      if (record.kind !== kind) return false
      if (!root.ownerMatches(record, owner)) return false
      if (client !== "" && !root.clientMatches(record, client)) return false
      if (scope !== "" && String(record.scope).toLowerCase() !== scope) return false
      if (query === "") return true
      return root.recordMatchesQuery(record, query)
    })
    // Section headers: owner groups when showing everything, and plugin
    // names when browsing plugin-provided records.
    for (var i = 0; i < visible.length; i++) {
      var record = visible[i]
      if (owner === "all") record.section = record.ownerTitle
      else if ((owner === "plugin" || owner === "harness" || owner === "inactive")
               && record.kind !== "plugin" && record.installer !== "")
      {
        var clientName = root.clientLabel(record.client)
        var source = record.pluginId !== "" ? root.tr("record.pluginNamed").arg(record.installer) : root.clientLabel(record.installer)
        record.section = source === clientName ? clientName : source + " · " + clientName
      }
      else record.section = ""
    }
    // A lone header ("Everything" over every catalog) only repeats the tab.
    var single = visible.length > 0 && visible.every(function(entry) { return entry.section === visible[0].section })
    if (single) visible.forEach(function(entry) { entry.section = "" })
    visible.sort(function(left, right) {
      if (left.ownerRank !== right.ownerRank) return left.ownerRank - right.ownerRank
      if (left.section !== right.section) return left.section.localeCompare(right.section)
      return left.name.toLowerCase().localeCompare(right.name.toLowerCase())
    })
    return kind === "plugin" ? withPluginContents(visible) : visible
  }

  // Plugin rows followed, when open, by what they bring (depth 1). The
  // contents are copies, so a skill's own row elsewhere keeps its section.
  function withPluginContents(rows) {
    var result = []
    for (var i = 0; i < rows.length; i++) {
      var plugin = rows[i]
      plugin.depth = 0
      result.push(plugin)
      if (!root.expandedPlugins[plugin.id]) continue
      var children = root.pluginChildren(plugin)
      for (var c = 0; c < children.length; c++) {
        var child = Object.assign({}, children[c])
        child.depth = 1
        child.section = plugin.section
        child.parentPluginId = plugin.id
        result.push(child)
      }
    }
    return result
  }

  // What a plugin brings that has no row of its own: commands, agents,
  // hooks, and skills or MCP servers it declares but the scan did not find.
  function pluginExtras(record) {
    if (!record || record.kind !== "plugin") return []
    var extras = []
    var capabilities = record.capabilities || []
    for (var i = 0; i < capabilities.length; i++) {
      var capability = String(capabilities[i])
      var listed = capability === "Skills" ? record.childSkills > 0
        : capability === "MCP servers" ? record.childMcps > 0 : false
      if (!listed && extras.indexOf(capability) < 0) extras.push(capability)
    }
    return extras
  }

  // True when a plugin has something to show when opened.
  function pluginOpens(record) {
    return !!record && record.kind === "plugin" && (record.depth || 0) === 0
      && (record.childSkills + record.childMcps > 0 || root.pluginExtras(record).length > 0)
  }

  // Opens or closes a plugin (open: true, false, or undefined to toggle).
  // Returns the row index of the plugin afterwards, or -1.
  function setPluginOpen(id, open) {
    var next = Object.assign({}, root.expandedPlugins)
    var value = open === undefined ? !next[id] : !!open
    if (value) next[id] = true
    else delete next[id]
    root.expandedPlugins = next
    rebuildVisibleRecords()
    for (var i = 0; i < root.visibleRecords.length; i++) {
      var row = root.visibleRecords[i]
      if ((row.depth || 0) === 0 && row.id === id) return i
    }
    return -1
  }

  function facetValues(facet) {
    var seen = {}
    var result = []
    // Every installed client is a choice, even one with nothing under the
    // current tab: picking it shows an honest empty list, not a missing chip.
    if (facet === "client") {
      result = Object.keys(root.availableClientIds)
      result.sort(function(left, right) {
        return root.clientLabel(left).localeCompare(root.clientLabel(right))
      })
      return result
    }
    var kind = root.currentKindFilter()
    var owner = root.currentEvidenceMode()
    for (var i = 0; i < root.records.length; i++) {
      var record = root.records[i]
      if (record.kind !== kind || !root.ownerMatches(record, owner)) continue
      var values = facet === "client" ? (record.clients || [record.client]) : [record[facet]]
      for (var v = 0; v < values.length; v++) {
        var entry = String(values[v] || "")
        if (entry !== "" && !seen[entry.toLowerCase()]) {
          seen[entry.toLowerCase()] = true
          result.push(entry)
        }
      }
    }
    result.sort(function(left, right) { return left.localeCompare(right) })
    return result
  }

  function facetLabel(facet) {
    var value = root[facet + "Filter"]
    if (value === "") return root.tr("facet.all")
    if (facet === "client") return root.clientLabel(value)
    return value
  }

  function facetHelp(facet) {
    if (facet === "scope")
      return root.tr("facet.scopeHelp")
    if (facet === "client")
      return root.tr("facet.clientHelp")
    return ""
  }

  function evidenceModeLabel() {
    return root.ownerTab(root.currentEvidenceMode()).label
  }

  function evidenceModeDescription() {
    return root.ownerTab(root.currentEvidenceMode()).title
  }

  function isUserInstalledRecord(record) {
    return !!record && record.owner === "mine"
  }
}
