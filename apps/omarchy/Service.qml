import QtQuick
import Quickshell
import Quickshell.Io

// Shared scanner/cache owner. The shell keeps this service independent from
// the optional bar widget and on-demand panel, so moving or hiding the widget
// does not create another scan or lose the latest complete snapshot.
Item {
  id: root

  property var settings: ({})
  property var shell: null
  property string omarchyPath: Quickshell.env("OMARCHY_PATH") || ""
  property bool active: true
  property var snapshot: null
  property var lastCompleteSnapshot: null
  property bool scanning: false
  property bool queuedRefresh: false
  property bool cancelingScan: false
  property string lastError: ""
  property string progressPhase: "idle"
  property string progressMessage: ""
  property string stderrText: ""
  property int spinnerIndex: 0

  readonly property string cliExecutable: {
    var configured = String(settings && settings.cliPath || "").trim()
    var environment = String(Quickshell.env("SKILLS_MCP_VISUALIZER_CLI") || "").trim()
    return configured !== "" ? configured : environment !== "" ? environment : "skills-mcp-visualizer"
  }
  readonly property int refreshIntervalSec: Math.max(30, Math.min(3600,
    Number(settings && settings.refreshIntervalSec || 300) || 300))
  readonly property int timeoutSec: Math.max(5, Math.min(300,
    Number(settings && settings.timeoutSec || 30) || 30))
  readonly property bool notifyNewItems: String(settings && settings.notifyNewItems || "off").toLowerCase() === "on"
  readonly property bool notifyDiagnostics: String(settings && settings.notifyDiagnostics || "off").toLowerCase() === "on"
  readonly property var spinnerFrames: ["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"]
  readonly property string spinner: spinnerFrames[spinnerIndex % spinnerFrames.length]

  PersistentProperties {
    id: persisted
    reloadableId: "miguelcorderocollar.skills-mcp-visualizer"
    property bool baselineReady: false
    // Newline-delimited redacted identities only; this is bounded state, not
    // a historical inventory database.
    property string knownItemIds: ""
  }

  Timer {
    id: refreshTimer
    interval: root.refreshIntervalSec * 1000
    running: root.active
    repeat: true
    triggeredOnStart: true
    onTriggered: root.refresh()
  }

  Timer {
    id: spinnerTimer
    interval: 80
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

  function refresh() {
    if (!root.active) return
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
    scanProcess.command = [root.cliExecutable, "scan", "--include-system", "--timeout", root.timeoutSec + "s",
      "--format", "json", "--progress", "jsonl"]
    scanProcess.running = true
  }

  function cancel() {
    queuedRefresh = false
    if (scanProcess.running) {
      cancelingScan = true
      scanProcess.running = false
    }
  }

  function handleProgress(line) {
    var value = null
    try { value = JSON.parse(String(line || "")) } catch (error) { return }
    if (!value || typeof value !== "object") return
    progressPhase = String(value.phase || progressPhase)
    var status = String(value.status || "")
    var path = String(value.path || "")
    var message = String(value.message || "")
    var home = String(Quickshell.env("HOME") || "")
    var shortPath = home !== "" && path.indexOf(home) === 0 ? "~" + path.slice(home.length) : path
    if (progressPhase === "discover") {
      progressMessage = "Finding sources" + (message !== "" ? " · " + message : "")
    } else if (progressPhase === "scan") {
      var problem = status !== "" && status !== "present" && status !== "missing" ? " (" + status + ")" : ""
      progressMessage = "Reading sources" + (message !== "" ? " " + message : "")
        + (shortPath !== "" ? " · " + shortPath : "") + problem
    } else if (progressPhase === "complete") {
      progressMessage = "Building inventory…"
    } else {
      progressMessage = progressPhase + (status !== "" ? ": " + status : "")
        + (message !== "" ? " (" + message + ")" : "")
    }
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
      if (oldId !== "" && !unique[oldId]) { unique[oldId] = true; bounded.push(oldId) }
    }
    for (var j = 0; j < ids.length; j++) {
      if (ids[j] !== "" && !unique[ids[j]]) { unique[ids[j]] = true; bounded.push(ids[j]) }
    }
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

  function safeNotificationText(value) {
    return String(value || "Unnamed").replace(/[<>]/g, "")
      .replace(/[\r\n]+/g, " ").replace(/\s+/g, " ").trim().slice(0, 120)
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
      "summon", "miguelcorderocollar.skills-mcp-visualizer", JSON.stringify({ search: search })]
    Quickshell.execDetached(args)
  }

  onActiveChanged: if (!active) cancel()
}
