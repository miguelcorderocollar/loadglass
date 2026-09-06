import QtQuick
import Quickshell
import Quickshell.Io
import qs.Commons
import qs.Ui

// Presentation-only panel. Scanning, scheduling, snapshot retention, and
// discovery notifications live in Service.qml; this file maps that state into
// the browse/filter/detail surface and the two window presentations. Browse
// state is persisted here because this is the shared owner for both surfaces.
Panel {
  id: root
  moduleName: "miguelcorderocollar.skills-mcp-visualizer"
  ipcTarget: "miguelcorderocollar.skills-mcp-visualizer"
  manageIpc: false

  property var anchorItem: null
  property var hostWidget: null
  property var shell: null
  property var service: null
  property string omarchyPath: Quickshell.env("OMARCHY_PATH") || ""
  property alias searchText: browsePersisted.searchText
  property alias kindFilter: browsePersisted.kindFilter
  property alias clientFilter: browsePersisted.clientFilter
  property alias scopeFilter: browsePersisted.scopeFilter
  property alias originFilter: browsePersisted.originFilter
  property alias statusFilter: browsePersisted.statusFilter
  property alias transportFilter: browsePersisted.transportFilter
  property int selectedIndex: 0
  property string browseStateDecision: "defaults"
  property double browseStateDecisionAgeMs: -1
  property bool windowRuleReady: false
  property bool pendingOpen: false
  property string pendingSearch: ""
  property string actionStatus: ""
  property bool actionStatusError: false
  property string pendingPath: ""
  property bool pathActionRunning: false
  property bool showAllEvidence: false
  property string evidenceModeOverride: ""
  property int actionSpinnerIndex: 0
  readonly property var actionSpinnerFrames: ["|", "/", "-", "\\"]
  readonly property string actionSpinner: actionSpinnerFrames[actionSpinnerIndex % actionSpinnerFrames.length]

  readonly property string presentation: {
    var configured = String(configuredSetting("presentation", "window") || "window").toLowerCase()
    return configured === "popup" ? "popup" : "window"
  }
  readonly property int windowWidth: Math.max(720, Math.min(1600,
    Number(configuredSetting("windowWidth", 1100)) || 1100))
  readonly property int windowHeight: Math.max(560, Math.min(1200,
    Number(configuredSetting("windowHeight", 900)) || 900))
  readonly property int popupWidth: Math.max(560, Math.min(960,
    Number(configuredSetting("popupWidth", 820)) || 820))
  readonly property int popupHeight: Math.max(440, Math.min(900,
    Number(configuredSetting("popupHeight", 700)) || 700))
  readonly property string browseStateRetention: {
    var configured = String(configuredSetting("browseStateRetention", "1 minute") || "")
      .toLowerCase().trim()
    if (configured === "never") return "never"
    if (configured === "always") return "always"
    if (configured === "5 minutes") return "5 minutes"
    if (configured === "15 minutes") return "15 minutes"
    return "1 minute"
  }
  readonly property string browseStateDebugText: {
    if (browseStateDecision === "defaults")
      return "Browse state: defaults (no prior activity)"
    var reason = browseStateDecision === "reset" && browseStateRetention === "never"
      ? " (restoration disabled)" : ""
    return "Browse state: " + browseStateDecision + " · last used "
      + formatBrowseStateAge(browseStateDecisionAgeMs) + " ago" + reason
  }
  // Keep the defaults as ordinary properties and resolve them explicitly.
  // Some Quickshell loader paths populate settings after declarative bindings
  // have already evaluated, which otherwise leaves the initial browse state
  // stuck at the property's QML default.
  property string defaultKindFilter: "skill"
  readonly property var supportedKindFilters:
    ["skill", "mcp", "plugin", "marketplace", "diagnostic", "source"]
  readonly property string effectiveKindFilter: {
    var configured = String(root.kindFilter || "").toLowerCase().trim()
    return root.supportedKindFilters.indexOf(configured) >= 0
      ? configured : root.defaultKindFilter
  }
  property bool defaultUserOnly: true
  readonly property bool hyprlandAvailable:
    String(Quickshell.env("HYPRLAND_INSTANCE_SIGNATURE") || "") !== ""
  readonly property var externalService: service
    || (root.shell && typeof root.shell.serviceFor === "function"
      ? root.shell.serviceFor(root.moduleName) : null)
    || (root.bar && root.bar.shell && typeof root.bar.shell.serviceFor === "function"
      ? root.bar.shell.serviceFor(root.moduleName) : null)

  // PersistentProperties survives QML reloads and backs the browse state on
  // disk. The timestamp is refreshed on every browse interaction and checked
  // when the panel is summoned, so a hidden keep-loaded panel does not keep
  // stale filters forever.
  PersistentProperties {
    id: browsePersisted
    reloadableId: "miguelcorderocollar.skills-mcp-visualizer-browse-state-v2"
    property string searchText: ""
    property string kindFilter: "skill"
    property string clientFilter: ""
    property string scopeFilter: ""
    property string originFilter: ""
    property string statusFilter: ""
    property string transportFilter: ""
    property double lastActivityAtMs: 0
  }

  // A standalone panel still works when loaded outside the normal shell host
  // (for example during plugin development). In the real shell this fallback
  // is inactive because the keep-loaded service is injected/shared instead.
  Service {
    id: localScanner
    active: !root.externalService
    settings: root.settings
    omarchyPath: root.omarchyPath
  }

  readonly property var scanner: root.externalService || localScanner
  readonly property var snapshot: scanner.snapshot
  readonly property var lastCompleteSnapshot: scanner.lastCompleteSnapshot
  readonly property bool scanning: scanner.scanning
  readonly property bool queuedRefresh: scanner.queuedRefresh
  readonly property string lastError: scanner.lastError
  readonly property string progressPhase: scanner.progressPhase
  readonly property string progressMessage: scanner.progressMessage
  readonly property string spinner: scanner.spinner
  readonly property string statusText: scanning
    ? (progressMessage !== "" ? progressMessage : "Scanning inventory…")
    : lastError !== ""
      ? lastError
      : snapshot
        ? (snapshot.scan && snapshot.scan.status === "partial"
          ? "Last scan completed with diagnostics"
          : "Last scan completed")
        : "No scan completed yet"
  property int recordsRevision: 0
  readonly property var records: {
    var revision = root.recordsRevision
    return buildRecords(snapshot)
  }
  readonly property var availableClientIds: observedClientIds(records)
  readonly property bool userOnly: root.evidenceModeOverride === "user"
    || root.evidenceModeOverride === "important"
    ? true
    : root.evidenceModeOverride === "all"
      ? false
      : root.defaultUserOnly
  readonly property var visibleRecords: {
    var revision = root.recordsRevision
    return filterRecords(records)
  }
  readonly property int secondaryRecordCount: records.filter(function(record) {
    return !root.isUserInstalledRecord(record)
  }).length
  readonly property var selectedRecord: visibleRecords.length > 0
    ? visibleRecords[Math.min(selectedIndex, visibleRecords.length - 1)]
    : null
  readonly property int activeFilterCount:
    (root.effectiveKindFilter !== root.defaultKindFilter ? 1 : 0)
    + (clientFilter !== "" ? 1 : 0)
    + (scopeFilter !== "" ? 1 : 0)
    + (originFilter !== "" ? 1 : 0)
    + (statusFilter !== "" ? 1 : 0)
    + (transportFilter !== "" ? 1 : 0)
  readonly property string label: scanning
    ? spinner + " Scan"
    : "AI"
  readonly property string tooltip: scanning
    ? "Scanning Skills & MCP inventory"
    : lastError !== ""
      ? "Skills & MCP: " + lastError
      : "Skills & MCP Visualizer"

  Connections {
    target: root.scanner
    function onSnapshotChanged() { root.recordsRevision++ }
  }

  function clientLabel(value) {
    switch (String(value || "").toLowerCase()) {
    case "omarchy": return "Omarchy"
    case "shared": return "Shared / neutral"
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

  function identityLabel(record) {
    if (!record) return ""
    var client = String(record.client || "")
    if (record.omarchyNative) return "Omarchy"
    return client === "shared" ? "Shared / client-neutral" : clientLabel(client)
  }

  function duplicateWarning(record) {
    if (!record || record.duplicateKind !== "copy") return ""
    var count = Number(record.duplicateLocationCount || 0)
    return "Exact copy found in " + count + " locations. This row is shown once; see Locations below."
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
      if (value === "shared" || value === "") continue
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
    if (root.isCodexBundledRecord(record)) return false
    // The CLI's broad Codex plugin-root discovery can report a user-created
    // cache entry with managed provenance. Keep it visible while the known
    // OpenAI-managed namespaces remain hidden by default.
    if (origin === "managed" && root.isCodexPluginCacheRecord(record)) return true
    if (["managed", "system", "builtin", "built-in", "catalog", "runtime", "remote"].indexOf(origin) >= 0)
      return false
    return true
  }

  function evidenceModeLabel() {
    return root.userOnly ? "User-installed only" : "All evidence"
  }

  function evidenceModeDescription() {
    if (root.userOnly) {
      var hiddenSources = 0
      var hiddenBundled = 0
      var hiddenCatalogs = 0
      for (var i = 0; i < root.records.length; i++) {
        var record = root.records[i]
        if (root.isUserInstalledRecord(record)) continue
        var kind = String(record.kind || "").toLowerCase()
        var origin = String(record.origin || "").toLowerCase()
        if (kind === "source") hiddenSources++
        else if (kind === "marketplace" || origin === "marketplace" || origin === "catalog") hiddenCatalogs++
        else hiddenBundled++
      }
      var parts = []
      if (hiddenSources > 0) parts.push(hiddenSources + " source" + (hiddenSources === 1 ? "" : "s"))
      if (hiddenBundled > 0) parts.push(hiddenBundled + " bundled/system record" + (hiddenBundled === 1 ? "" : "s"))
      if (hiddenCatalogs > 0) parts.push(hiddenCatalogs + " catalog record" + (hiddenCatalogs === 1 ? "" : "s"))
      return parts.length > 0
        ? parts.join(", ") + " hidden. Click All evidence to include them."
        : "Showing user-installed and workspace evidence."
    }
    return "Showing the complete local snapshot, including bundled sources, managed items, and catalog evidence."
  }

  function toggleEvidenceMode() {
    root.evidenceModeOverride = root.userOnly ? "all" : "user"
    root.showAllEvidence = root.evidenceModeOverride === "all"
    root.selectedIndex = 0
  }

  // The shell injects settings into bar widgets, but its generic panel loader
  // intentionally injects only the manifest/service. Resolve the same inline
  // bar entry here so on-demand summons honor presentation and dimension
  // settings even when the bar widget is hidden or not the active owner.
  function configuredSetting(name, fallback) {
    var direct = root.settings ? root.settings[name] : undefined
    if (direct !== undefined && direct !== null) return direct
    var config = root.shell ? root.shell.shellConfig : null
    if (!config || !config.bar || !config.bar.layout) return fallback
    var sections = ["left", "center", "right"]
    for (var s = 0; s < sections.length; s++) {
      var entries = config.bar.layout[sections[s]] || []
      for (var i = 0; i < entries.length; i++) {
        var entry = entries[i]
        if (entry && String(entry.id || "") === root.moduleName
            && entry[name] !== undefined && entry[name] !== null)
          return entry[name]
      }
    }
    var plugins = config.plugins || []
    for (var p = 0; p < plugins.length; p++) {
      var plugin = plugins[p]
      if (plugin && String(plugin.id || "") === root.moduleName
          && plugin[name] !== undefined && plugin[name] !== null)
        return plugin[name]
    }
    return fallback
  }

  function resolveDefaultKindFilter() {
    var configured = String(configuredSetting("defaultKind", "skill") || "skill")
      .toLowerCase().trim()
    var allowed = ["skill", "mcp", "plugin", "marketplace", "diagnostic"]
    return allowed.indexOf(configured) >= 0 ? configured : "skill"
  }

  function resolveDefaultUserOnly() {
    return String(configuredSetting("defaultEvidence", "user") || "user")
      .toLowerCase().trim() !== "all"
  }

  function applyConfiguredDefaults() {
    root.defaultKindFilter = root.resolveDefaultKindFilter()
    root.defaultUserOnly = root.resolveDefaultUserOnly()
  }

  function browseStateRetentionMs(value) {
    switch (String(value || "").toLowerCase().trim()) {
    case "never": return 0
    case "always": return -1
    case "5 minutes": return 5 * 60 * 1000
    case "15 minutes": return 15 * 60 * 1000
    default: return 60 * 1000
    }
  }

  function formatBrowseStateAge(ageMs) {
    var age = Number(ageMs)
    if (!isFinite(age) || age < 1000) return "less than a second"
    var seconds = Math.floor(age / 1000)
    if (seconds < 60) return seconds + (seconds === 1 ? " second" : " seconds")
    var minutes = Math.floor(seconds / 60)
    if (minutes < 60) return minutes + (minutes === 1 ? " minute" : " minutes")
    var hours = Math.floor(minutes / 60)
    return hours + (hours === 1 ? " hour" : " hours")
  }

  function resetBrowseState() {
    root.searchText = ""
    root.kindFilter = root.defaultKindFilter
    root.clientFilter = ""
    root.scopeFilter = ""
    root.originFilter = ""
    root.statusFilter = ""
    root.transportFilter = ""
    root.selectedIndex = 0
  }

  function touchBrowseState() {
    browsePersisted.lastActivityAtMs = Date.now()
  }

  function restoreBrowseStateIfNeeded() {
    // Older panel instances persisted an "all" type sentinel. It is no
    // longer a valid mode, so normalize it before evaluating retention.
    if (root.kindFilter !== root.effectiveKindFilter)
      root.kindFilter = root.effectiveKindFilter
    var nowMs = Date.now()
    var lastActivityMs = Number(browsePersisted.lastActivityAtMs)
    var hasTimestamp = isFinite(lastActivityMs) && lastActivityMs > 0
    if (!hasTimestamp) {
      root.browseStateDecision = "defaults"
      root.browseStateDecisionAgeMs = -1
      root.resetBrowseState()
    } else {
      var ageMs = Math.max(0, nowMs - lastActivityMs)
      var retentionMs = root.browseStateRetentionMs(root.browseStateRetention)
      root.browseStateDecisionAgeMs = ageMs
      if (retentionMs < 0 || (retentionMs > 0 && ageMs < retentionMs)) {
        root.browseStateDecision = "retained"
      } else {
        root.browseStateDecision = "reset"
        root.resetBrowseState()
      }
    }
    browsePersisted.lastActivityAtMs = nowMs
  }

  function anchorScreen() {
    var anchor = root.anchorItem
    var anchorWindow = anchor ? anchor.QsWindow : null
    return anchorWindow && anchorWindow.screen ? anchorWindow.screen : null
  }
  readonly property color contentForeground: root.bar ? root.bar.foreground : Color.foreground
  readonly property color contentBackground: root.bar ? root.bar.background : Color.background
  readonly property string contentFontFamily: root.bar ? root.bar.fontFamily : Style.font.family

  onSettingsChanged: {
    root.applyConfiguredDefaults()
    if (root.externalService) root.externalService.settings = root.settings
  }

  onShellChanged: root.applyConfiguredDefaults()
  onBarChanged: root.applyConfiguredDefaults()
  Component.onCompleted: root.applyConfiguredDefaults()

  // FloatingWindow is a normal desktop toplevel. On Hyprland it would
  // otherwise enter the current layout as a tiled org.quickshell window. Add
  // the rule before mapping it so the compositor can apply float + center from
  // the initial title, without touching the user's persistent config.
  Process {
    id: windowRuleProcess
    command: ["hyprctl", "eval",
      "hl.window_rule({ name = 'miguelcorderocollar-skills-mcp-visualizer-window', "
      + "match = { initial_title = '^Skills & MCP Visualizer$' }, float = true, center = true })"]
    running: false

    onExited: {
      root.windowRuleReady = true
      if (root.pendingOpen) {
        root.pendingOpen = false
        root.showPanel(root.pendingSearch)
      }
    }
  }

  Timer {
    id: actionSpinnerTimer
    interval: 120
    repeat: true
    running: root.pathActionRunning
    onTriggered: root.actionSpinnerIndex = (root.actionSpinnerIndex + 1)
      % root.actionSpinnerFrames.length
  }

  Process {
    id: pathExistsProcess
    command: []
    onExited: function(exitCode) {
      if (exitCode !== 0) {
        root.finishPathAction("Source path was not found. Refresh the inventory and try again.")
        return
      }
      pathDirectoryProcess.command = ["test", "-d", root.pendingPath]
      pathDirectoryProcess.running = true
    }
  }

  Process {
    id: pathDirectoryProcess
    command: []
    onExited: function(exitCode) {
      var target = exitCode === 0
        ? root.pendingPath
        : root.containingDirectory(root.pendingPath)
      pathOpenProcess.command = ["uwsm-app", "--", "xdg-open", Util.fileUrl(target)]
      pathOpenProcess.running = true
    }
  }

  Process {
    id: pathOpenProcess
    command: []
    onExited: function(exitCode) {
      root.finishPathAction(exitCode === 0
        ? ""
        : "Could not open the source folder. Check that a file manager is available.")
    }
  }

  function open(payloadJson) {
    var requestedSearch = ""
    if (payloadJson) {
      try {
        var payload = JSON.parse(String(payloadJson))
        if (payload && typeof payload.search === "string") requestedSearch = payload.search
      } catch (error) { /* Ignore malformed summon payloads. */ }
    }
    if (root.presentation === "window" && root.hyprlandAvailable && !root.windowRuleReady) {
      root.pendingSearch = requestedSearch
      root.pendingOpen = true
      if (!windowRuleProcess.running) windowRuleProcess.running = true
      return
    }
    root.showPanel(requestedSearch)
  }

  function showPanel(requestedSearch) {
    root.restoreBrowseStateIfNeeded()
    if (requestedSearch !== "") {
      root.searchText = requestedSearch
      root.touchBrowseState()
    }
    root.controller.show()
    root.refresh()
    Qt.callLater(function() {
      compactSurface.setSearch(root.searchText)
      windowContent.setSearch(root.searchText)
      if (compactSurface.visible) compactSurface.keyCatcher.forceActiveFocus()
      if (windowSurface.visible) windowContent.keyCatcher.forceActiveFocus()
    })
  }

  function openFromHotkey() { open("") }
  function close() { root.controller.hide() }
  function closeForPopoutSwitch() { root.close() }
  function toggle() { root.opened ? root.close() : root.open("") }
  function refresh() { root.scanner.refresh() }
  function cancelScan() { root.scanner.cancel() }

  function showActionError(message) {
    root.actionStatus = String(message || "")
    root.actionStatusError = true
    actionStatusTimer.stop()
  }

  function showActionSuccess(message) {
    root.actionStatus = String(message || "")
    root.actionStatusError = false
    actionStatusTimer.restart()
  }

  function clearActionStatus() {
    actionStatusTimer.stop()
    root.actionStatus = ""
    root.actionStatusError = false
  }

  function finishPathAction(message) {
    root.pathActionRunning = false
    if (String(message || "") === "") showActionSuccess("Opened source folder")
    else showActionError(message)
  }

  function selectedPath() {
    return root.selectedRecord ? String(root.selectedRecord.path || "") : ""
  }

  function containingDirectory(path) {
    var value = String(path || "").replace(/\/+$/, "")
    var separator = value.lastIndexOf("/")
    return separator > 0 ? value.slice(0, separator) : "/"
  }

  // Paths originate in the sanitized snapshot and are passed as argv values;
  // no shell parses them. Copying uses wl-copy's direct text argument and
  // opening goes through the user's desktop handler via uwsm-app.
  function copySelectedPath() {
    var path = root.selectedPath()
    if (path === "") {
      showActionError("Selected record has no source path")
      return
    }
    clearActionStatus()
    Util.execArgv(["wl-copy", "--trim-newline", path])
    showActionSuccess("Copied source path")
  }

  function openSelectedPath() {
    var path = root.selectedPath()
    if (path === "") {
      showActionError("Selected record has no source path")
      return
    }
    if (root.pathActionRunning) return
    clearActionStatus()
    root.pendingPath = path
    root.pathActionRunning = true
    root.actionSpinnerIndex = 0
    pathExistsProcess.command = ["test", "-e", path]
    pathExistsProcess.running = true
  }

  function switchPanel(direction) {
    if (root.bar && typeof root.bar.switchPanelFrom === "function")
      return root.bar.switchPanelFrom(root.hostWidget || root, direction)
    return false
  }

  // Generic panel summons do not have the bar button that normally anchors a
  // KeyboardPanel. Keep a tiny logical anchor so the popup can still use the
  // shell's screen-aware positioning instead of falling back to (0, 0).
  Item {
    id: popupAnchor
    width: 1
    height: 1
    visible: false
  }

  Timer {
    id: centerWindowTimer
    interval: 100
    repeat: false
    onTriggered: {
      if (root.opened && root.presentation === "window" && root.hyprlandAvailable)
        // Hyprland 0.55+ uses the Lua dispatcher form. The call is scoped to
        // the newly focused FloatingWindow and keeps the user-reserved area.
        Quickshell.execDetached(["hyprctl", "dispatch", "hl.dsp.window.center()"])
    }
  }

  Timer {
    id: actionStatusTimer
    interval: 2400
    repeat: false
    onTriggered: {
      root.actionStatus = ""
      root.actionStatusError = false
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
      workspace: String(workspace || ""),
      transport: String(transport || ""),
      path: String(path || ""),
      summary: String(summary || ""),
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
    // Keep a user/workspace occurrence as the representative when the same
    // skill also exists in the bundled/system roots. This keeps the normal
    // user-only view useful while locations still retain every occurrence.
    var origin = String(skill.origin || "").toLowerCase()
    var secondary = ["managed", "system", "builtin", "built-in", "catalog", "runtime", "remote"]
    return secondary.indexOf(origin) >= 0 ? 1 : 0
  }

  function skillLocationsText(locations) {
    return locations.map(function(location) {
      var details = []
      if (location.client !== "") details.push(root.clientLabel(location.client))
      if (location.origin !== "") details.push(location.origin)
      if (location.isSymlink) details.push("symlink")
      return location.path + (details.length > 0 ? "  ·  " + details.join(" · ") : "")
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
      record.duplicateKind = canonicalCount === 1 && !hasUnknownCanonical ? "symlink" : "copy"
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
    if (value.indexOf("vscode") !== -1 || value.indexOf("visual studio code") !== -1)
      return "vscode"
    return ""
  }

  function buildRecords(value) {
    var result = []
    if (!value) return result
    for (var i = 0; i < (value.sources || []).length; i++) {
      var source = value.sources[i]
      if (String(source.status || "").toLowerCase() === "missing") continue
      // A source describes the folder or config file that was checked. Its
      // underlying parser kind must not turn the container into a skill or
      // MCP item in the browse list.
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
            < root.preferredSkill(primary))
          primary = skillGroup.records[candidate]
      }
      var clients = Object.keys(skillGroup.clients)
      clients.sort()
      addRecord(result, "skill", primary, primary.name, primary.primaryClient, primary.scope,
        primary.status, primary.origin, primary.workspaceName, "", primary.path, primary.summary,
        clients)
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
      addRecord(result, "marketplace", marketplace, marketplace.name, marketplace.client,
        marketplace.scope, marketplace.status, marketplace.origin, "", "",
        marketplace.path, "")
    }
    for (var d = 0; d < (value.diagnostics || []).length; d++) {
      var diagnostic = value.diagnostics[d]
      addRecord(result, "diagnostic", diagnostic, diagnostic.code, diagnostic.client,
        "", diagnostic.severity, "", "", "", diagnostic.path, diagnostic.message)
    }
    return result
  }

  function filterRecords(value) {
    var query = root.searchText.trim().toLowerCase()
    var filters = [
      ["client", root.clientFilter], ["scope", root.scopeFilter],
      ["origin", root.originFilter], ["status", root.statusFilter],
      ["transport", root.transportFilter]
    ]
    return value.filter(function(record) {
      if (root.userOnly && !root.isUserInstalledRecord(record)) return false
      if (record.kind !== root.effectiveKindFilter) return false
      for (var i = 0; i < filters.length; i++) {
        if (filters[i][1] === "") continue
        if (filters[i][0] === "client") {
          var clients = record.clients || [record.client]
          var matchesClient = clients.some(function(client) {
            return String(client || "").toLowerCase() === filters[i][1].toLowerCase()
          })
          if (!matchesClient) return false
        } else if (String(record[filters[i][0]]).toLowerCase() !== filters[i][1].toLowerCase()) {
          return false
        }
      }
      if (query === "") return true
      return [record.kind, record.id, record.name, record.client,
        (record.clients || []).join(" "), record.scope,
        record.status, record.origin, record.workspace, record.transport,
        record.path, record.summary, record.locationsText,
        record.omarchyNativeReason].join(" ").toLowerCase().indexOf(query) !== -1
    })
  }

  function facetValues(facet) {
    var seen = {}
    var result = []
    for (var i = 0; i < records.length; i++) {
      if (records[i].kind !== root.effectiveKindFilter) continue
      var values = facet === "client"
        ? (records[i].clients || [records[i].client])
        : [records[i][facet]]
      for (var v = 0; v < values.length; v++) {
        var value = String(values[v] || "")
        var key = value.toLowerCase()
        if (value !== "" && !seen[key]) { seen[key] = true; result.push(value) }
      }
    }
    result.sort(function(left, right) { return left.localeCompare(right) })
    return result
  }

  function facetLabel(facet) {
    if (facet === "kind") return root.effectiveKindFilter
    var value = root[facet + "Filter"]
    if (value === "") return "all"
    if (facet === "status") return root.statusLabel(value)
    if (facet === "client") return root.clientLabel(value)
    return value
  }

  function statusLabel(value) {
    switch (String(value || "").toLowerCase()) {
    case "present": return "found on disk"
    case "missing": return "source missing"
    case "inaccessible": return "access denied"
    case "available": return "loadable"
    case "effective": return "effective"
    case "configured": return "configured, not verified"
    case "partial": return "partial scan"
    case "invalid": return "invalid"
    case "disabled": return "disabled"
    case "unknown": return "unknown"
    default: return String(value || "")
    }
  }

  function facetHelp(facet) {
    if (facet === "status")
      return "Found on disk means the source exists. Loadable means the scanner parsed the record. Neither is a runtime connection check."
    if (facet === "scope")
      return "Scope describes where the evidence was found, such as a global or selected workspace location."
    if (facet === "client")
      return "Client identifies the native owner when known. Shared records use a neutral identity; supported clients are listed separately."
    return "Filter inventory evidence by " + facet + "."
  }

  function cycleFacet(facet) {
    var values = facetValues(facet)
    var property = facet + "Filter"
    if (values.length === 0) {
      root[property] = ""
      root.touchBrowseState()
      return
    }
    var current = String(root[property] || "").toLowerCase()
    var index = -1
    for (var i = 0; i < values.length; i++) {
      if (values[i].toLowerCase() === current) { index = i; break }
    }
    root[property] = index >= 0 && index + 1 < values.length ? values[index + 1] : index < 0 ? values[0] : ""
    selectedIndex = 0
    root.touchBrowseState()
  }

  function cycleKind() {
    var kinds = root.supportedKindFilters
    var index = kinds.indexOf(root.effectiveKindFilter)
    kindFilter = kinds[(index + 1) % kinds.length]
    selectedIndex = 0
    root.touchBrowseState()
  }

  function moveSelection(delta) {
    if (visibleRecords.length === 0) {
      selectedIndex = 0
      return
    }
    selectedIndex = Math.max(0, Math.min(visibleRecords.length - 1,
      selectedIndex + Number(delta || 0)))
    root.touchBrowseState()
  }

  function clearSearch() {
    searchText = ""
    compactSurface.setSearch("")
    windowContent.setSearch("")
    selectedIndex = 0
    root.touchBrowseState()
  }

  function clearFilters() {
    kindFilter = root.defaultKindFilter
    clientFilter = ""
    scopeFilter = ""
    originFilter = ""
    statusFilter = ""
    transportFilter = ""
    evidenceModeOverride = ""
    showAllEvidence = false
    clearSearch()
  }

  onVisibleRecordsChanged: {
    if (selectedIndex >= visibleRecords.length) selectedIndex = Math.max(0, visibleRecords.length - 1)
  }

  KeyboardPanel {
    id: compactPanel
    anchorItem: root.anchorItem || popupAnchor
    owner: root.hostWidget || root
    bar: root.bar || (root.shell ? root.shell.bar : null)
    screen: null
    open: root.opened && root.presentation === "popup"
    centerOnBar: root.anchorItem === null
    focusTarget: compactSurface.keyCatcher
    contentWidth: compactPanel.fittedContentWidth(root.popupWidth)
    contentHeight: compactPanel.fittedContentHeight(root.popupHeight, root.popupHeight)

    InventorySurface {
      id: compactSurface
      anchors.fill: parent
      modelRoot: root
      expanded: false
    }
  }

  // Generic summons use a logical anchor with no QsWindow. Defer the screen
  // fallback until the model has an actual entry so startup does not assign
  // `undefined` to KeyboardPanel's typed screen property.
  Binding {
    target: compactPanel
    property: "screen"
    when: root.anchorScreen() !== null
    value: root.anchorScreen()
  }

  Binding {
    target: compactPanel
    property: "screen"
    when: root.anchorScreen() === null && Quickshell.screens.length > 0
    value: Quickshell.screens.length > 0 ? Quickshell.screens[0] : null
  }

  FloatingWindow {
    id: windowSurface
    title: "Skills & MCP Visualizer"
    color: root.contentBackground
    implicitWidth: root.windowWidth
    implicitHeight: root.windowHeight
    minimumSize: Qt.size(720, 560)
    visible: root.opened && root.presentation === "window"

    onVisibleChanged: {
      if (visible) centerWindowTimer.restart()
      if (!visible && root.opened)
        root.controller.hide()
    }

    InventorySurface {
      id: windowContent
      anchors.fill: parent
      modelRoot: root
      expanded: true
    }
  }
}
