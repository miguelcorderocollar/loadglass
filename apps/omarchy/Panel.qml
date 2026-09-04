import QtQuick
import Quickshell
import Quickshell.Io
import qs.Commons
import qs.Ui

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
  property var snapshot: null
  property var lastCompleteSnapshot: null
  property bool scanning: false
  property bool queuedRefresh: false
  property bool closingFromHost: false
  property bool cancelingScan: false
  property string lastError: ""
  property string progressPhase: "idle"
  property string progressMessage: ""
  property string stderrText: ""
  property string searchText: ""
  property string kindFilter: "all"
  property string clientFilter: ""
  property string scopeFilter: ""
  property string originFilter: ""
  property string statusFilter: ""
  property string transportFilter: ""
  property int selectedIndex: 0
  property int spinnerIndex: 0

  readonly property string presentation: {
    var configured = String(setting("presentation", "window") || "window").toLowerCase()
    return configured === "popup" ? "popup" : "window"
  }
  readonly property int windowWidth: Math.max(720, Math.min(1600,
    Number(setting("windowWidth", 1100)) || 1100))
  readonly property int windowHeight: Math.max(560, Math.min(1200,
    Number(setting("windowHeight", 760)) || 760))
  readonly property int popupWidth: Math.max(560, Math.min(960,
    Number(setting("popupWidth", 820)) || 820))
  readonly property int popupHeight: Math.max(440, Math.min(900,
    Number(setting("popupHeight", 640)) || 640))
  readonly property bool notifyNewItems: String(setting("notifyNewItems", "off") || "off").toLowerCase() === "on"
  readonly property bool notifyDiagnostics: String(setting("notifyDiagnostics", "off") || "off").toLowerCase() === "on"
  readonly property var externalService: service
    || (root.shell && typeof root.shell.serviceFor === "function"
      ? root.shell.serviceFor(root.moduleName) : null)
    || (root.bar && root.bar.shell && typeof root.bar.shell.serviceFor === "function"
      ? root.bar.shell.serviceFor(root.moduleName) : null)

  // A standalone panel still works when loaded outside the normal shell host
  // (for example during plugin development). In the real shell this fallback
  // is inactive because the keep-loaded service is injected/shared instead.
  Service {
    id: localScanner
    active: !root.externalService
    settings: root.settings
    omarchyPath: root.omarchyPath
  }

  readonly property string cliExecutable: {
    var configured = String(setting("cliPath", "") || "").trim()
    var environment = String(Quickshell.env("SKILLS_MCP_VISUALIZER_CLI") || "").trim()
    return configured !== "" ? configured : environment !== "" ? environment : "skills-mcp-visualizer"
  }
  readonly property int refreshIntervalSec: Math.max(30, Math.min(3600,
    Number(setting("refreshIntervalSec", 300)) || 300))
  readonly property int timeoutSec: Math.max(5, Math.min(300,
    Number(setting("timeoutSec", 30)) || 30))
  readonly property var spinnerFrames: ["|", "/", "-", "\\"]
  readonly property string spinner: spinnerFrames[spinnerIndex % spinnerFrames.length]
  readonly property color contentForeground: root.bar ? root.bar.foreground : Color.foreground
  readonly property color contentBackground: root.bar ? root.bar.background : Color.background
  readonly property string contentFontFamily: root.bar ? root.bar.fontFamily : Style.font.family
  readonly property var records: buildRecords(snapshot)
  readonly property var visibleRecords: filterRecords(records)
  readonly property var selectedRecord: visibleRecords.length > 0
    ? visibleRecords[Math.min(selectedIndex, visibleRecords.length - 1)]
    : null
  readonly property string label: scanning
    ? spinner + " Scan"
    : snapshot
      ? "AI " + totalCount(snapshot)
      : "AI —"
  readonly property string tooltip: scanning
    ? "Scanning Skills & MCP inventory"
    : lastError !== ""
      ? "Skills & MCP: " + lastError
      : "Skills & MCP Visualizer"
  readonly property string statusText: scanning
    ? (progressMessage !== "" ? progressMessage : "Scanning inventory…")
    : lastError !== ""
      ? lastError
      : snapshot
        ? (snapshot.scan && snapshot.scan.status === "partial"
          ? "Last scan completed with diagnostics"
          : "Last scan completed")
        : "No scan completed yet"

  PersistentProperties {
    id: persisted
    reloadableId: "miguelcorderocollar.skills-mcp-visualizer"
    property bool baselineReady: false
    // Newline-delimited, redacted IDs only. Keep this bounded so a long-lived
    // shell cannot accumulate unbounded inventory history.
    property string knownItemIds: ""
  }

  Timer {
    id: refreshTimer
    interval: root.refreshIntervalSec * 1000
    running: !root.externalService
    repeat: true
    triggeredOnStart: true
    onTriggered: root.refresh()
  }

  Timer {
    id: spinnerTimer
    interval: 120
    repeat: true
    onTriggered: root.spinnerIndex = (root.spinnerIndex + 1) % root.spinnerFrames.length
  }

  Process {
    id: scanProcess
    running: false
    command: []

    stdout: StdioCollector {
      id: scanOutput
      waitForEnd: true
    }

    stderr: SplitParser {
      onRead: function(line) {
        root.stderrText += String(line) + "\n"
        root.handleProgress(line)
      }
    }

    onExited: function(exitCode) {
      root.finishScan(exitCode, scanOutput.text || "")
    }
  }

  function syncExternalService() {
    if (!root.externalService) return
    root.externalService.settings = root.settings
    snapshot = root.externalService.snapshot
    lastCompleteSnapshot = root.externalService.lastCompleteSnapshot
    scanning = root.externalService.scanning
    queuedRefresh = root.externalService.queuedRefresh
    lastError = root.externalService.lastError
    progressPhase = root.externalService.progressPhase
    progressMessage = root.externalService.progressMessage
  }

  Connections {
    target: root.externalService
    function onSnapshotChanged() { root.syncExternalService() }
    function onLastCompleteSnapshotChanged() { root.syncExternalService() }
    function onScanningChanged() { root.syncExternalService() }
    function onQueuedRefreshChanged() { root.syncExternalService() }
    function onLastErrorChanged() { root.syncExternalService() }
    function onProgressPhaseChanged() { root.syncExternalService() }
    function onProgressMessageChanged() { root.syncExternalService() }
  }

  onExternalServiceChanged: root.syncExternalService()
  onSettingsChanged: if (root.externalService) root.externalService.settings = root.settings

  function open(payloadJson) {
    closingFromHost = false
    var requestedSearch = ""
    if (payloadJson) {
      try {
        var payload = JSON.parse(String(payloadJson))
        if (payload && typeof payload.search === "string") requestedSearch = payload.search
      } catch (error) { /* Ignore malformed summon payloads. */ }
    }
    root.controller.show()
    root.refresh()
    Qt.callLater(function() {
      if (requestedSearch !== "") {
        compactSurface.setSearch(requestedSearch)
        windowContent.setSearch(requestedSearch)
      }
      if (compactSurface.visible) compactSurface.keyCatcher.forceActiveFocus()
      if (windowSurface.visible) windowSurface.keyCatcher.forceActiveFocus()
    })
  }

  function openFromHotkey() { open("") }

  function close() {
    closingFromHost = true
    if (!root.externalService && scanProcess.running) {
      cancelingScan = true
      scanProcess.running = false
    }
    root.controller.hide()
    closingFromHost = false
  }

  function closeForPopoutSwitch() { root.close() }

  function cancelScan() {
    if (root.externalService) {
      root.externalService.cancel()
      return
    }
    if (scanProcess.running) {
      cancelingScan = true
      scanProcess.running = false
    }
  }

  function toggle() {
    if (root.opened) root.close()
    else root.open("")
  }

  function switchPanel(direction) {
    if (root.bar && typeof root.bar.switchPanelFrom === "function")
      return root.bar.switchPanelFrom(root.hostWidget || root, direction)
    return false
  }

  function refresh() {
    if (root.externalService) {
      root.externalService.settings = root.settings
      root.externalService.refresh()
      return
    }
    if (scanProcess.running) {
      queuedRefresh = true
      return
    }
    lastError = ""
    stderrText = ""
    progressPhase = "discover"
    progressMessage = "Starting inventory scan"
    scanning = true
    spinnerTimer.start()
    scanProcess.command = [root.cliExecutable, "scan", "--timeout", root.timeoutSec + "s",
      "--format", "json", "--progress", "jsonl"]
    scanProcess.running = true
  }

  function handleProgress(line) {
    var value = null
    try { value = JSON.parse(String(line || "")) } catch (error) { return }
    if (!value || typeof value !== "object") return
    progressPhase = String(value.phase || progressPhase)
    var status = String(value.status || "")
    var path = String(value.path || "")
    var message = String(value.message || "")
    progressMessage = progressPhase + (status !== "" ? ": " + status : "")
      + (path !== "" ? " — " + path : "")
      + (message !== "" ? " (" + message + ")" : "")
  }

  function finishScan(exitCode, output) {
    if (cancelingScan) {
      cancelingScan = false
      scanning = false
      spinnerTimer.stop()
      return
    }
    var parsed = null
    try { parsed = JSON.parse(String(output || "")) } catch (error) { parsed = null }
    var compatible = parsed && parsed.schemaVersion === 3 && parsed.producer
      && parsed.producer.name === "skills-mcp"
    var accepted = (exitCode === 0 || exitCode === 3) && compatible
    if (accepted) {
      if (exitCode === 0 || !lastCompleteSnapshot) snapshot = parsed
      else snapshot = lastCompleteSnapshot
      if (exitCode === 0) {
        lastCompleteSnapshot = parsed
        root.processCompletedSnapshot(parsed)
      }
      if (exitCode === 3) lastError = "Partial scan; showing the last complete inventory"
    } else if (exitCode === 4) {
      lastError = "Scan timed out; last complete inventory retained"
    } else {
      var detail = stderrText.trim()
      lastError = detail !== "" ? detail.split("\n").slice(-1)[0]
        : "CLI scan failed (exit " + exitCode + ")"
    }
    scanning = false
    spinnerTimer.stop()
    if (queuedRefresh) {
      queuedRefresh = false
      Qt.callLater(root.refresh)
    }
  }

  function completedItemIds(value) {
    var ids = []
    if (!value) return ids
    var skills = value.skills || []
    var mcps = value.mcps || []
    for (var i = 0; i < skills.length; i++) ids.push("skill:" + String(skills[i].id || ""))
    for (var m = 0; m < mcps.length; m++) ids.push("mcp:" + String(mcps[m].id || ""))
    return ids.filter(function(id) { return id.slice(-1) !== ":" })
  }

  function completedDiagnosticIds(value) {
    var ids = []
    if (!value) return ids
    var diagnostics = value.diagnostics || []
    for (var i = 0; i < diagnostics.length; i++) {
      var id = String(diagnostics[i].id || "")
      if (id !== "") ids.push("diagnostic:" + id)
    }
    return ids
  }

  function rememberIds(ids) {
    var unique = {}
    var bounded = []
    var existing = String(persisted.knownItemIds || "").split("\n")
    for (var i = 0; i < existing.length; i++) {
      var oldId = existing[i].trim()
      if (oldId !== "" && !unique[oldId]) {
        unique[oldId] = true
        bounded.push(oldId)
      }
    }
    for (var j = 0; j < ids.length; j++) {
      if (ids[j] !== "" && !unique[ids[j]]) {
        unique[ids[j]] = true
        bounded.push(ids[j])
      }
    }
    // Retain the most recent 512 identities. This is a redacted cache, not a
    // historical inventory database.
    persisted.knownItemIds = bounded.slice(Math.max(0, bounded.length - 512)).join("\n")
  }

  function processCompletedSnapshot(value) {
    var current = completedItemIds(value)
    var diagnostics = completedDiagnosticIds(value)
    var known = {}
    var stored = String(persisted.knownItemIds || "").split("\n")
    for (var i = 0; i < stored.length; i++) {
      var id = stored[i].trim()
      if (id !== "") known[id] = true
    }

    // The first complete scan establishes a quiet baseline. Partial, failed,
    // cancelled, and schema-incompatible scans never reach this function.
    if (!persisted.baselineReady) {
      persisted.baselineReady = true
      rememberIds(current.concat(diagnostics))
      return
    }

    var newItems = current.filter(function(id) { return !known[id] })
    var newDiagnostics = diagnostics.filter(function(id) { return !known[id] })
    rememberIds(current.concat(diagnostics))
    if (!notifyNewItems && !notifyDiagnostics) return

    var notifyItems = notifyNewItems ? newItems : []
    var notifyDiagnosticsList = notifyDiagnostics ? newDiagnostics : []
    if (notifyItems.length === 0 && notifyDiagnosticsList.length === 0) return
    sendDiscoveryNotification(value, notifyItems, notifyDiagnosticsList)
  }

  function sendDiscoveryNotification(value, itemIds, diagnosticIds) {
    var skills = value && value.skills ? value.skills : []
    var mcps = value && value.mcps ? value.mcps : []
    var names = []
    var wanted = {}
    for (var i = 0; i < itemIds.length; i++) wanted[itemIds[i]] = true
    for (var s = 0; s < skills.length; s++) {
      var skillId = "skill:" + String(skills[s].id || "")
      if (wanted[skillId]) names.push(safeNotificationText(skills[s].name || "Unnamed skill"))
    }
    for (var m = 0; m < mcps.length; m++) {
      var mcpId = "mcp:" + String(mcps[m].id || "")
      if (wanted[mcpId]) names.push(safeNotificationText(mcps[m].name || "Unnamed MCP server"))
    }
    var parts = []
    if (itemIds.length > 0) parts.push(itemIds.length + " new skill/MCP item" + (itemIds.length === 1 ? "" : "s"))
    if (diagnosticIds.length > 0) parts.push(diagnosticIds.length + " new diagnostic" + (diagnosticIds.length === 1 ? "" : "s"))
    if (names.length > 0) {
      var preview = names.slice(0, 3)
      parts.push(preview.join(", ") + (names.length > preview.length ? " and more" : ""))
    }
    var body = parts.join(" · ")
    var search = names.length > 0 ? names[0] : "diagnostic"
    var args = [root.omarchyPath + "/bin/omarchy-notification-send",
      "--app-name", "skills-mcp-visualizer", "--glyph", "✦",
      "New Skills & MCP inventory", body, "--exec", "omarchy-shell", "shell",
      "summon", root.ipcTarget, JSON.stringify({ search: search })]
    Quickshell.execDetached(args)
  }

  function safeNotificationText(value) {
    return String(value || "Unnamed")
      .replace(/[<>]/g, "")
      .replace(/[\r\n]+/g, " ")
      .replace(/\s+/g, " ")
      .trim()
      .slice(0, 120)
  }

  function totalCount(value) {
    if (!value) return 0
    return (value.sources || []).length + (value.skills || []).length
      + (value.mcps || []).length + (value.plugins || []).length
      + (value.marketplaces || []).length + (value.diagnostics || []).length
  }

  function addRecord(target, kind, record, name, client, scope, status, origin,
                    workspace, transport, path, summary) {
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
      summary: String(summary || "")
    })
  }

  function buildRecords(value) {
    var result = []
    if (!value) return result
    for (var i = 0; i < (value.sources || []).length; i++) {
      var source = value.sources[i]
      addRecord(result, String(source.kind || "source"), source,
        source.hint || source.path, source.client, source.scope, source.status,
        source.origin, source.workspaceName, "", source.path, source.hint)
    }
    for (var s = 0; s < (value.skills || []).length; s++) {
      var skill = value.skills[s]
      addRecord(result, "skill", skill, skill.name, skill.primaryClient, skill.scope,
        skill.status, skill.origin, skill.workspaceName, "", skill.path, skill.summary)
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
      if (root.kindFilter !== "all" && record.kind !== root.kindFilter) return false
      for (var i = 0; i < filters.length; i++) {
        if (filters[i][1] !== "" && String(record[filters[i][0]]).toLowerCase() !== filters[i][1].toLowerCase())
          return false
      }
      if (query === "") return true
      return [record.kind, record.id, record.name, record.client, record.scope,
        record.status, record.origin, record.workspace, record.transport,
        record.path, record.summary].join(" ").toLowerCase().indexOf(query) !== -1
    })
  }

  function kindCount(kind) {
    if (kind === "client") {
      var clients = {}
      for (var c = 0; c < records.length; c++) if (records[c].client) clients[records[c].client] = true
      return Object.keys(clients).length
    }
    var count = 0
    for (var i = 0; i < records.length; i++) if (records[i].kind === kind) count++
    return count
  }

  function facetValues(facet) {
    var seen = {}
    var result = []
    for (var i = 0; i < records.length; i++) {
      var value = String(records[i][facet] || "")
      var key = value.toLowerCase()
      if (value !== "" && !seen[key]) {
        seen[key] = true
        result.push(value)
      }
    }
    result.sort(function(left, right) { return left.localeCompare(right) })
    return result
  }

  function facetLabel(facet) {
    var value = root[facet + "Filter"]
    return value === "" ? "all" : value
  }

  function cycleFacet(facet) {
    var values = facetValues(facet)
    var property = facet + "Filter"
    if (values.length === 0) { root[property] = ""; return }
    var current = String(root[property] || "").toLowerCase()
    var index = -1
    for (var i = 0; i < values.length; i++) {
      if (values[i].toLowerCase() === current) { index = i; break }
    }
    root[property] = index >= 0 && index + 1 < values.length ? values[index + 1] : index < 0 ? values[0] : ""
    selectedIndex = 0
  }

  function cycleKind() {
    var kinds = ["all", "source", "skill", "mcp", "plugin", "marketplace", "diagnostic"]
    var index = kinds.indexOf(kindFilter)
    kindFilter = kinds[(index + 1) % kinds.length]
    selectedIndex = 0
  }

  function clearSearch() {
    searchText = ""
    searchInput.text = ""
    selectedIndex = 0
  }

  function clearFilters() {
    kindFilter = "all"
    clientFilter = ""
    scopeFilter = ""
    originFilter = ""
    statusFilter = ""
    transportFilter = ""
    clearSearch()
  }

  onVisibleRecordsChanged: {
    if (selectedIndex >= visibleRecords.length) selectedIndex = Math.max(0, visibleRecords.length - 1)
  }

  KeyboardPanel {
    id: compactPanel
    anchorItem: root.anchorItem
    owner: root.hostWidget || root
    bar: root.bar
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

  FloatingWindow {
    id: windowSurface
    title: "Skills & MCP Visualizer"
    color: root.contentBackground
    implicitWidth: root.windowWidth
    implicitHeight: root.windowHeight
    minimumSize: Qt.size(720, 560)
    visible: root.opened && root.presentation === "window"

    onVisibleChanged: {
      if (!visible && root.opened && !root.closingFromHost)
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
