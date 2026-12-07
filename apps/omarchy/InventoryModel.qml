import QtQuick

// Converts the shared snapshot into the records consumed by the panel. All
// list updates are explicit assignments so ListView sees the first completed
// scan without relying on nested JavaScript binding invalidation.
QtObject {
  id: root

  property var snapshot: null
  property string omarchyPath: ""
  property string searchText: ""
  property string kindFilter: "skill"
  property string clientFilter: ""
  property string scopeFilter: ""
  property string originFilter: ""
  property string defaultKindFilter: "skill"
  property string defaultEvidenceMode: "important"
  property string evidenceModeOverride: ""
  property int selectedIndex: 0

  readonly property var supportedKindFilters:
    ["skill", "mcp", "plugin", "marketplace", "diagnostic", "source"]
  readonly property string effectiveKindFilter: root.currentKindFilter()

  function currentKindFilter() {
    var configured = String(root.kindFilter || "").toLowerCase().trim()
    return root.supportedKindFilters.indexOf(configured) >= 0
      ? configured : root.defaultKindFilter
  }
  readonly property var supportedEvidenceModes:
    ["important", "system", "catalog", "all"]
  readonly property string effectiveEvidenceMode: root.currentEvidenceMode()

  function currentEvidenceMode() {
    var configured = String(root.evidenceModeOverride || "").toLowerCase().trim()
    if (configured === "user") configured = "important"
    if (root.supportedEvidenceModes.indexOf(configured) >= 0) return configured
    var fallback = String(root.defaultEvidenceMode || "important").toLowerCase().trim()
    return fallback === "user" || root.supportedEvidenceModes.indexOf(fallback) < 0
      ? "important" : fallback
  }

  property var records: []
  property var visibleRecords: []
  property var availableClientIds: ({})
  property int secondaryRecordCount: 0
  property int recordsRevision: 0

  readonly property var selectedRecord: visibleRecords.length > 0
    ? visibleRecords[Math.min(selectedIndex, visibleRecords.length - 1)]
    : null
  readonly property int activeFilterCount:
    (root.effectiveKindFilter !== root.defaultKindFilter ? 1 : 0)
    + (clientFilter !== "" ? 1 : 0)
    + (scopeFilter !== "" ? 1 : 0)
    + (originFilter !== "" ? 1 : 0)

  onSnapshotChanged: rebuildRecords()
  onOmarchyPathChanged: rebuildRecords()
  onSearchTextChanged: rebuildVisibleRecords()
  onKindFilterChanged: rebuildVisibleRecords()
  onClientFilterChanged: rebuildVisibleRecords()
  onScopeFilterChanged: rebuildVisibleRecords()
  onOriginFilterChanged: rebuildVisibleRecords()
  onDefaultKindFilterChanged: rebuildVisibleRecords()
  onDefaultEvidenceModeChanged: rebuildVisibleRecords()
  onEvidenceModeOverrideChanged: rebuildVisibleRecords()
  Component.onCompleted: rebuildRecords()

  function rebuildRecords() {
    var nextRecords = buildRecords(root.snapshot)
    root.records = nextRecords
    root.availableClientIds = observedClientIds(nextRecords)
    root.secondaryRecordCount = nextRecords.filter(function(record) {
      return !root.isUserInstalledRecord(record)
    }).length
    rebuildVisibleRecords()
  }

  function rebuildVisibleRecords() {
    root.visibleRecords = filterRecords(root.records)
    root.recordsRevision++
  }

  function clientLabel(value) {
    switch (String(value || "").toLowerCase()) {
    case "shared":
    case "omarchy": return "Shared / neutral"
    case "copilot": return "GitHub Copilot"
    case "claude": return "Claude Code"
    case "codex": return "Codex"
    case "cursor": return "Cursor"
    case "opencode": return "OpenCode"
    case "vscode": return "Visual Studio Code"
    case "cowork": return "Cowork"
    default: return String(value || "")
    }
  }

  // Keep the ownership policy in one place so a future control.installedBy
  // snapshot field can replace this origin-based fallback without view edits.
  function ownerGroup(record) {
    if (!record) return "Built-in"
    var installedBy = String(record.installedBy || "").toLowerCase()
    if (installedBy !== "") {
      if (installedBy === "user" || installedBy === "mine") return "Mine"
      if (installedBy === "plugin" || installedBy === "managed") return "Plugins"
      if (installedBy === "system" || installedBy === "builtin") return "Built-in"
    }
    var origin = String(record.origin || "").toLowerCase()
    if (["native", "installer", "shared"].indexOf(origin) !== -1) return "Mine"
    if (["plugin", "managed"].indexOf(origin) !== -1) return "Plugins"
    return "Built-in"
  }

  function identityLabel(record) {
    if (!record) return ""
    var client = String(record.client || "").toLowerCase()
    return client === "shared" || client === "omarchy" || client === ""
      ? "Shared / client-neutral" : clientLabel(client)
  }

  function duplicateWarning(record) {
    if (!record || record.duplicateKind !== "copy") return ""
    var count = Number(record.duplicateLocationCount || 0)
    return "Exact copy found in " + count
      + " locations. This row is shown once; see Locations below."
  }

  function omarchySkillsRoot() {
    var base = String(root.omarchyPath || "").trim().replace(/\/+$/, "")
    return (base === "" ? "/usr/share/omarchy" : base) + "/default/agents/skills"
  }

  function pathIsWithin(path, parent) {
    var child = String(path || "").replace(/\/+$/, "")
    var rootPath = String(parent || "").replace(/\/+$/, "")
    return child !== "" && rootPath !== ""
      && (child === rootPath || child.indexOf(rootPath + "/") === 0)
  }

  function omarchyNativeEvidence(kind, record, path) {
    if (String(kind || "").toLowerCase() !== "skill" || !record) return ""
    var discovered = String(path || record.path || "")
    var canonical = String(record.canonicalPath || path || "")
    var rootPath = root.omarchySkillsRoot()
    return pathIsWithin(discovered, rootPath) || pathIsWithin(canonical, rootPath)
      ? "Verified from the Omarchy default skills root"
      : ""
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
      if (label !== "" && !seen[label]) {
        seen[label] = true
        labels.push(label)
      }
    }
    if (labels.length === 0 && record.client && record.client !== "shared")
      labels.push(clientLabel(record.client))
    return labels.join(", ")
  }

  function isCodexPluginCacheRecord(record) {
    if (!record || root.normalizedClient(record.client) !== "codex") return false
    var path = String(record.path || record.canonicalPath || "").toLowerCase()
    return path.indexOf("/.codex/plugins/cache/") >= 0
  }

  function isCodexBundledRecord(record) {
    if (!root.isCodexPluginCacheRecord(record)) return false
    var path = String(record.path || record.canonicalPath || "").toLowerCase()
    var marker = "/.codex/plugins/cache/"
    var namespace = path.slice(path.indexOf(marker) + marker.length).split("/")[0]
    return ["openai-bundled", "openai-curated", "openai-curated-remote",
      "openai-primary-runtime"].indexOf(namespace) >= 0
  }

  function isUserInstalledRecord(record) {
    if (!record) return false
    var kind = String(record.kind || "").toLowerCase()
    var origin = String(record.origin || "").toLowerCase()
    if (kind === "source" || kind === "marketplace") return false
    if (kind === "plugin" && record.isInstalled === false) return false
    if (root.isCodexBundledRecord(record)) return false
    // Broad Codex plugin-root discovery can report a user-created cache entry
    // with managed provenance. Keep it while hiding known managed namespaces.
    if (origin === "managed" && root.isCodexPluginCacheRecord(record)) return true
    if (["managed", "system", "builtin", "built-in", "catalog", "runtime", "remote"]
        .indexOf(origin) >= 0)
      return false
    return true
  }

  function evidenceModeDescription() {
    var mode = root.currentEvidenceMode()
    if (mode === "important") {
      var hiddenSources = 0
      var hiddenBundled = 0
      var hiddenCatalogs = 0
      for (var i = 0; i < root.records.length; i++) {
        var record = root.records[i]
        if (root.isImportantEvidenceRecord(record)) continue
        var kind = String(record.kind || "").toLowerCase()
        var origin = String(record.origin || "").toLowerCase()
        if (kind === "source") hiddenSources++
        else if (kind === "marketplace" || (kind === "plugin" && record.isInstalled === false)
                 || origin === "marketplace" || origin === "catalog") hiddenCatalogs++
        else hiddenBundled++
      }
      var parts = []
      if (hiddenSources > 0)
        parts.push(hiddenSources + " source" + (hiddenSources === 1 ? "" : "s"))
      if (hiddenBundled > 0)
        parts.push(hiddenBundled + " bundled/system record"
          + (hiddenBundled === 1 ? "" : "s"))
      if (hiddenCatalogs > 0)
        parts.push(hiddenCatalogs + " catalog record"
          + (hiddenCatalogs === 1 ? "" : "s"))
      return parts.length > 0
        ? parts.join(", ") + " hidden. Click All evidence to include them."
        : "Showing important user and workspace evidence."
    }
    if (mode === "system")
      return "Showing bundled, system, and client-managed evidence."
    if (mode === "catalog")
      return "Showing marketplace and catalog evidence."
    return "Showing the complete local snapshot, including user, system, "
      + "managed, and catalog evidence."
  }

  function evidenceModeLabel() {
    switch (root.currentEvidenceMode()) {
    case "important": return "Important evidence"
    case "system": return "System / managed"
    case "catalog": return "Catalog evidence"
    case "all": return "All evidence"
    default: return "Important evidence"
    }
  }

  function isCatalogEvidence(record) {
    if (!record) return false
    var kind = String(record.kind || "").toLowerCase()
    var origin = String(record.origin || "").toLowerCase()
    return kind === "marketplace"
      || origin === "catalog"
      || origin === "marketplace"
      || (kind === "plugin" && record.isInstalled === false)
  }

  function isImportantEvidenceRecord(record) {
    if (!record) return false
    return String(record.kind || "").toLowerCase() === "diagnostic"
      || root.isUserInstalledRecord(record)
  }

  function isSystemEvidence(record) {
    if (!record || root.isCatalogEvidence(record)) return false
    if (String(record.kind || "").toLowerCase() === "diagnostic") return false
    return !root.isUserInstalledRecord(record)
  }

  function evidenceMatches(record) {
    switch (root.currentEvidenceMode()) {
    case "important": return root.isImportantEvidenceRecord(record)
    case "system": return root.isSystemEvidence(record)
    case "catalog": return root.isCatalogEvidence(record)
    case "all": return true
    default: return root.isImportantEvidenceRecord(record)
    }
  }

  function addRecord(target, kind, record, name, client, scope, status, origin,
                     workspace, transport, path, summary, clients) {
    var omarchyEvidence = root.omarchyNativeEvidence(kind, record, path)
    target.push({
      kind: kind,
      id: String(record.id || ""),
      name: String(name || "Unnamed"),
      client: String(client || ""),
      scope: String(scope || ""),
      status: String(status || ""),
      origin: String(origin || ""),
      ownerGroup: root.ownerGroup({ origin: origin, installedBy: record.installedBy }),
      workspace: String(workspace || ""),
      transport: String(transport || ""),
      path: String(path || ""),
      summary: String(summary || ""),
      isInstalled: record.isInstalled !== false,
      marketplaceName: String(record.marketplaceName || ""),
      clients: clients || (client ? [client] : []),
      canonicalPath: String(record.canonicalPath || ""),
      isSymlink: record.isSymlink === true,
      contentFingerprint: String(record.contentFingerprint || ""),
      duplicateKind: "",
      duplicateLocationCount: 0,
      locations: [],
      locationsText: "",
      omarchyNative: omarchyEvidence !== "",
      omarchyNativeReason: omarchyEvidence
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
      isSymlink: skill.isSymlink === true
    }
  }

  function skillLocationKey(location) {
    return [location.path, location.client, location.scope,
      location.origin, location.workspace].join("|")
  }

  function preferredSkill(skill) {
    var origin = String(skill.origin || "").toLowerCase()
    var secondary = ["managed", "system", "builtin", "built-in",
      "catalog", "runtime", "remote"]
    return secondary.indexOf(origin) >= 0 ? 1 : 0
  }

  function skillLocationsText(locations) {
    return locations.map(function(location) {
      var details = []
      if (location.client !== "") details.push(root.clientLabel(location.client))
      if (location.origin !== "") details.push(location.origin)
      if (location.isSymlink) details.push("symlink")
      return location.path
        + (details.length > 0 ? "  ·  " + details.join(" · ") : "")
    }).join("\n")
  }

  function decorateSkillRecord(record, locations) {
    var uniqueLocations = []
    var seen = {}
    for (var i = 0; i < locations.length; i++) {
      var location = locations[i]
      var key = skillLocationKey(location)
      if (!seen[key]) {
        seen[key] = true
        uniqueLocations.push(location)
      }
    }
    uniqueLocations.sort(function(left, right) {
      return left.path.localeCompare(right.path)
    })
    var canonicalPaths = {}
    var hasUnknownCanonical = false
    for (var c = 0; c < uniqueLocations.length; c++) {
      var canonical = String(uniqueLocations[c].canonicalPath || "")
      if (canonical === "") hasUnknownCanonical = true
      else canonicalPaths[canonical] = true
    }
    var canonicalCount = Object.keys(canonicalPaths).length
    record.locations = uniqueLocations
    record.locationsText = skillLocationsText(uniqueLocations)
    record.duplicateLocationCount = uniqueLocations.length
    if (uniqueLocations.length > 1)
      record.duplicateKind = canonicalCount === 1 && !hasUnknownCanonical
        ? "symlink" : "copy"
  }

  function observedClientIds(value) {
    var result = {}
    for (var i = 0; i < (value || []).length; i++) {
      var normalized = normalizedClient(value[i].client)
      if (normalized !== "") result[normalized] = true
    }
    return result
  }

  function normalizedClient(client) {
    var value = String(client || "").toLowerCase().trim()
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
    for (var i = 0; i < (value.sources || []).length; i++) {
      var source = value.sources[i]
      if (String(source.status || "").toLowerCase() === "missing") continue
      addRecord(result, "source", source,
        source.hint || source.path, source.client, source.scope, source.status,
        source.origin, source.workspaceName, "", source.path, source.hint)
    }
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
      var skillClients = [skill.primaryClient || ""]
        .concat(skill.compatibleClients || [])
      for (var sc = 0; sc < skillClients.length; sc++) {
        var client = String(skillClients[sc] || "")
        if (client !== "") group.clients[client] = true
      }
    }
    for (var g = 0; g < skillGroupOrder.length; g++) {
      var skillGroup = skillGroups[skillGroupOrder[g]]
      var primary = skillGroup.records[0]
      for (var candidate = 1; candidate < skillGroup.records.length; candidate++) {
        if (root.preferredSkill(skillGroup.records[candidate])
            < root.preferredSkill(primary)) primary = skillGroup.records[candidate]
      }
      var clients = Object.keys(skillGroup.clients)
      clients.sort()
      addRecord(result, "skill", primary, primary.name, primary.primaryClient,
        primary.scope, primary.status, primary.origin, primary.workspaceName,
        "", primary.path, primary.summary, clients)
      var aggregated = result[result.length - 1]
      var locations = skillGroup.records.map(root.skillLocation)
      root.decorateSkillRecord(aggregated, locations)
    }
    for (var m = 0; m < (value.mcps || []).length; m++) {
      var mcp = value.mcps[m]
      var endpoint = String(mcp.endpoint || "")
      var envKeys = (mcp.environmentKeys || []).join(", ")
      addRecord(result, "mcp", mcp, mcp.name, mcp.client, mcp.scope, mcp.status,
        mcp.origin, mcp.workspaceName, mcp.transport, mcp.path,
        endpoint + (envKeys !== "" ? " · env keys: " + envKeys : ""))
    }
    for (var p = 0; p < (value.plugins || []).length; p++) {
      var plugin = value.plugins[p]
      addRecord(result, "plugin", plugin, plugin.name, plugin.client, plugin.scope,
        plugin.status, plugin.origin, "", "", plugin.path, plugin.summary)
    }
    for (var a = 0; a < (value.marketplaces || []).length; a++) {
      var marketplace = value.marketplaces[a]
      addRecord(result, "marketplace", marketplace, marketplace.name,
        marketplace.client, marketplace.scope, marketplace.status,
        marketplace.origin, "", "", marketplace.path, "")
    }
    for (var d = 0; d < (value.diagnostics || []).length; d++) {
      var diagnostic = value.diagnostics[d]
      addRecord(result, "diagnostic", diagnostic, diagnostic.code,
        diagnostic.client, "", diagnostic.severity, "", "", "",
        diagnostic.path, diagnostic.message)
    }
    return result
  }

  function filterRecords(value) {
    var query = root.searchText.trim().toLowerCase()
    var filters = [
      ["client", root.clientFilter], ["scope", root.scopeFilter],
      ["origin", root.originFilter]
    ]
    return (value || []).filter(function(record) {
      if (!root.evidenceMatches(record)) return false
      if (record.kind !== root.currentKindFilter()) return false
      for (var i = 0; i < filters.length; i++) {
        if (filters[i][1] === "") continue
        if (filters[i][0] === "client") {
          var clients = record.clients || [record.client]
          var matchesClient = clients.some(function(client) {
            return String(client || "").toLowerCase()
              === filters[i][1].toLowerCase()
          })
          if (!matchesClient) return false
        } else if (String(record[filters[i][0]]).toLowerCase()
                   !== filters[i][1].toLowerCase()) {
          return false
        }
      }
      if (query === "") return true
      return [record.kind, record.id, record.name, record.client,
        (record.clients || []).join(" "), record.scope,
        record.origin, record.workspace, record.path,
        record.summary, record.locationsText, record.omarchyNativeReason]
        .join(" ").toLowerCase().indexOf(query) !== -1
    })
  }

  function facetValues(facet) {
    var seen = {}
    var result = []
    for (var i = 0; i < root.records.length; i++) {
      var record = root.records[i]
      if (record.kind !== root.currentKindFilter()
          || !root.evidenceMatches(record)) continue
      var values = facet === "client"
        ? (record.clients || [record.client])
        : [record[facet]]
      for (var v = 0; v < values.length; v++) {
        var value = String(values[v] || "")
        var key = value.toLowerCase()
        if (value !== "" && !seen[key]) {
          seen[key] = true
          result.push(value)
        }
      }
    }
    result.sort(function(left, right) { return left.localeCompare(right) })
    return result
  }

  function facetLabel(facet) {
    if (facet === "kind") return root.currentKindFilter()
    var value = root[facet + "Filter"]
    if (value === "") return "all"
    if (facet === "client") return root.clientLabel(value)
    return value
  }

  function facetHelp(facet) {
    if (facet === "scope")
      return "Scope describes where the evidence was found, such as a global or selected workspace location."
    if (facet === "client")
      return "Client identifies the native owner when known. Shared records use a neutral identity; supported clients are listed separately."
    return "Filter inventory evidence by " + facet + "."
  }
}
