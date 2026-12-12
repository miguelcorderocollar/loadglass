import QtQuick
import Quickshell
import Quickshell.Io
import qs.Commons
import qs.Commons as Commons
import "Settings.js" as SettingsLib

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
  // Progress and errors are kept as parts and rendered through the plugin's
  // catalogs, so the text follows a language switch mid-scan. CLI detail
  // (stderr, paths, status words) is shown as the CLI wrote it.
  property string errorKey: ""
  property string errorDetail: ""
  readonly property string lastError: errorKey === "" ? ""
    : errorKey === "cli" ? errorDetail
    : errorKey === "scan.errorExit" || errorKey === "scan.errorStart" ? strings.t(errorKey).arg(errorDetail)
    : errorKey === "compat.cliTooOld" || errorKey === "compat.cliTooNew"
      ? strings.t(errorKey).arg(errorDetail).arg(root.schemaVersion).arg(root.updateCommand)
    : strings.t(errorKey)
  property string progressPhase: "idle"
  property string progressStep: ""
  property string progressCount: ""
  property string progressPath: ""
  property string progressStatus: ""
  readonly property string progressMessage: {
    if (progressStep === "") return ""
    var text
    if (progressStep === "start") text = strings.t("scan.starting")
    else if (progressStep === "discover")
      text = progressCount !== "" ? strings.t("scan.findingDetail").arg(progressCount) : strings.t("scan.finding")
    else if (progressStep === "scan")
      text = progressCount !== "" ? strings.t("scan.readingCount").arg(progressCount) : strings.t("scan.reading")
    else if (progressStep === "complete") text = strings.t("scan.building")
    else text = progressPhase
    if (progressPath !== "") text += " · " + progressPath
    if (progressStatus !== "") text += " (" + progressStatus + ")"
    return text
  }
  property string stderrText: ""
  // The snapshot schema this plugin reads; `loadglass version --json` and
  // every scan report the one the CLI writes.
  readonly property int schemaVersion: 3
  // Updates the CLI and this plugin together (install.sh replaces both).
  readonly property string updateCommand: "curl -fsSL https://raw.githubusercontent.com/miguelcorderocollar/loadglass/main/install.sh -o install.sh && sh install.sh"

  Commons.Translations {
    id: strings
    directory: Qt.resolvedUrl("i18n")
  }
  property int spinnerIndex: 0

  // Injected settings win; otherwise the plugin's bar entry in shell.json,
  // read through the scoped shell API so summons without a bar widget still
  // honor the user's configuration.
  readonly property var configEntry: configFile.entry

  ConfigEntry {
    id: configFile
    moduleName: "miguelcorderocollar.loadglass"
    fallbackBarConfig: root.shell ? root.shell.barConfig : null
  }
  function setting(name, fallback) { return SettingsLib.value(root.settings, root.configEntry, name, fallback) }

  readonly property string cliExecutable: {
    var configured = String(root.setting("cliPath", "") || "").trim()
    var environment = String(Quickshell.env("LOADGLASS_CLI") || Quickshell.env("SKILLS_MCP_VISUALIZER_CLI") || "").trim()
    return configured !== "" ? configured : environment !== "" ? environment : root.detectedCli
  }
  // Default CLI when neither cliPath nor an environment override is set:
  // `loadglass`, or the pre-rename `skills-mcp-visualizer` when only that is
  // on PATH. The old name is a compatibility fallback for one release (ADR-020).
  property string detectedCli: "loadglass"
  property bool cliProbed: false
  // No loadglass (or pre-rename name) on PATH and no override: the welcome
  // can say how to fix it instead of a bare exit code.
  property bool cliOnPath: true
  // The last scan could not start the CLI at all (wrong cliPath, not on PATH).
  property bool cliStartFailed: false
  readonly property bool cliMissing: root.cliStartFailed || (root.cliProbed && !root.cliOnPath
    && String(root.setting("cliPath", "") || "").trim() === ""
    && String(Quickshell.env("LOADGLASS_CLI") || Quickshell.env("SKILLS_MCP_VISUALIZER_CLI") || "").trim() === "")
  Process {
    id: cliProbe
    running: true
    command: ["sh", "-c", "command -v loadglass || command -v skills-mcp-visualizer || true"]
    stdout: StdioCollector { id: cliProbeOutput; waitForEnd: true }
    onExited: function(code) {
      var found = String(cliProbeOutput.text || "").trim()
      if (found !== "" && found.indexOf("/loadglass") < 0) root.detectedCli = "skills-mcp-visualizer"
      root.cliOnPath = found !== ""
      root.cliProbed = true
    }
  }
  // 0 turns background refresh off: the inventory then scans when it opens,
  // on Rescan, and once at startup.
  readonly property int refreshIntervalSec: {
    var raw = Number(root.setting("refreshIntervalSec", 300))
    if (isNaN(raw)) return 300
    return raw <= 0 ? 0 : Math.max(30, Math.min(3600, raw))
  }
  readonly property int timeoutSec: Math.max(5, Math.min(300,
    Number(root.setting("timeoutSec", 30)) || 30))
  readonly property bool notifyNewItems: SettingsLib.flag(root.setting("notifyNewItems", false), false)
  readonly property bool notifyDiagnostics: SettingsLib.flag(root.setting("notifyDiagnostics", false), false)
  readonly property var spinnerFrames: ["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"]
  readonly property string spinner: spinnerFrames[spinnerIndex % spinnerFrames.length]

  PersistentProperties {
    id: persisted
    reloadableId: "miguelcorderocollar.loadglass"
    property bool baselineReady: false
    // Newline-delimited redacted identities only; this is bounded state, not
    // a historical inventory database.
    property string knownItemIds: ""
  }

  Timer {
    id: refreshTimer
    interval: Math.max(30, root.refreshIntervalSec) * 1000
    running: root.active && root.refreshIntervalSec > 0
    repeat: true
    onTriggered: root.refresh()
  }

  // App-launcher entry: on by default, so the visualizer opens like any other
  // app. launcher-entry.sh writes (or removes) only its own marked .desktop
  // file. It runs once the shell has handed over settings, and on change.
  readonly property bool launcherEntry: SettingsLib.flag(root.setting("launcherEntry", true), true)
  readonly property string pluginDir: decodeURIComponent(String(Qt.resolvedUrl(".")).replace(/^file:\/\//, "")).replace(/\/+$/, "")
  property string launcherStatus: ""
  property var launcherApplied: null

  function syncLauncherEntry() {
    if (!root.shell || launcherProcess.running) return
    root.launcherApplied = root.launcherEntry
    launcherProcess.command = root.launcherEntry
      ? ["sh", root.pluginDir + "/launcher-entry.sh", "install", root.pluginDir]
      : ["sh", root.pluginDir + "/launcher-entry.sh", "remove"]
    launcherProcess.running = true
  }

  onLauncherEntryChanged: syncLauncherEntry()
  onShellChanged: Qt.callLater(syncLauncherEntry)

  Process {
    id: launcherProcess
    running: false
    stderr: StdioCollector { id: launcherErrors }
    onExited: function(code) {
      root.launcherStatus = code === 0 ? "" : String(launcherErrors.text || "").trim()
      if (code !== 0) console.warn("loadglass launcher entry:", root.launcherStatus)
      // The setting changed while the script ran: apply the latest value.
      if (root.launcherApplied !== root.launcherEntry) Qt.callLater(root.syncLauncherEntry)
    }
  }

  // One scan at startup, whether or not background refresh is on, once the
  // default CLI name is known.
  Timer {
    interval: 0
    running: root.active && root.cliProbed
    repeat: false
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

    // A command that cannot start (missing binary) logs "Process failed to
    // start" and stops running without `exited`; without this the scan
    // would spin forever.
    property bool startedSeen: false
    property bool exitSeen: false
    onStarted: startedSeen = true
    onRunningChanged: if (!running) Qt.callLater(function() {
      if (!scanProcess.exitSeen && !scanProcess.running && root.scanning) root.failToStart()
    })

    onExited: function(exitCode) {
      scanProcess.exitSeen = true
      root.cliStartFailed = false
      root.finishScan(exitCode, scanOutput.text || "")
    }
  }

  // The CLI never ran: stop the motion and say how to fix it.
  function failToStart() {
    cancelingScan = false
    scanning = false
    progressStep = ""
    spinnerTimer.stop()
    cliStartFailed = true
    errorDetail = String(root.cliExecutable)
    errorKey = "scan.errorStart"
    if (queuedRefresh) queuedRefresh = false
  }

  function refresh() {
    if (!root.active) return
    if (scanProcess.running) {
      queuedRefresh = true
      return
    }
    errorKey = ""
    errorDetail = ""
    stderrText = ""
    progressPhase = "discover"
    progressStep = "start"
    progressCount = ""
    progressPath = ""
    progressStatus = ""
    scanning = true
    scanProcess.startedSeen = false
    scanProcess.exitSeen = false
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
    // The CLI's message is a step count such as "3/19"; anything else is
    // shown as written.
    progressCount = message.slice(0, 80)
    progressPath = ""
    progressStatus = ""
    if (progressPhase === "discover") {
      progressStep = "discover"
    } else if (progressPhase === "scan") {
      progressStep = "scan"
      progressPath = shortPath
      progressStatus = status !== "" && status !== "present" && status !== "missing" ? status : ""
    } else if (progressPhase === "complete") {
      progressStep = "complete"
    } else {
      progressStep = "other"
      progressStatus = [status, message].filter(function(part) { return part !== "" }).join(", ")
    }
  }

  function finishScan(exitCode, output) {
    if (cancelingScan) {
      cancelingScan = false
      scanning = false
      progressStep = ""
      spinnerTimer.stop()
      return
    }
    var parsed = null
    try { parsed = JSON.parse(String(output || "")) } catch (error) { parsed = null }
    var compatible = parsed && parsed.schemaVersion === root.schemaVersion && parsed.producer
      && parsed.producer.name === "skills-mcp"
    var accepted = (exitCode === 0 || exitCode === 3) && compatible
    if (accepted) {
      if (exitCode === 0 || !lastCompleteSnapshot) snapshot = parsed
      else snapshot = lastCompleteSnapshot
      if (exitCode === 0) {
        lastCompleteSnapshot = parsed
        root.processCompletedSnapshot(parsed)
      }
      if (exitCode === 3) errorKey = "scan.errorPartial"
    } else if (parsed && typeof parsed.schemaVersion === "number" && parsed.schemaVersion !== root.schemaVersion) {
      // A CLI from another release than this plugin: say which side is
      // behind and how to update, instead of an empty panel.
      errorKey = parsed.schemaVersion < root.schemaVersion ? "compat.cliTooOld" : "compat.cliTooNew"
      errorDetail = String(parsed.schemaVersion)
    } else if (exitCode === 4) {
      errorKey = "scan.errorTimeout"
    } else {
      var detail = stderrText.trim()
      if (detail !== "") {
        // The CLI's own words, one line, bounded.
        errorDetail = detail.split("\n").slice(-1)[0].slice(0, 300)
        errorKey = "cli"
      } else {
        errorDetail = String(exitCode)
        errorKey = "scan.errorExit"
      }
    }
    scanning = false
    progressStep = ""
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
    return String(value || strings.t("record.unnamed")).replace(/[<>]/g, "")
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
      if (wanted[skillId]) names.push(safeNotificationText(skills[s].name))
    }
    for (var m = 0; m < mcps.length; m++) {
      var mcpId = "mcp:" + String(mcps[m].id || "")
      if (wanted[mcpId]) names.push(safeNotificationText(mcps[m].name))
    }
    var parts = []
    if (itemIds.length > 0)
      parts.push(strings.tn("notify.newItems", itemIds.length).arg(Commons.I18n.formatNumber(itemIds.length)))
    if (diagnosticIds.length > 0)
      parts.push(strings.tn("notify.newIssues", diagnosticIds.length).arg(Commons.I18n.formatNumber(diagnosticIds.length)))
    if (names.length > 0) {
      var preview = names.slice(0, 3)
      parts.push(names.length > preview.length
        ? strings.t("notify.namesAndMore").arg(preview.join(", "))
        : preview.join(", "))
    }
    var body = parts.join(" · ")
    var search = names.length > 0 ? names[0] : "diagnostic"
    // The toast draws its glyph unrotated, so the porthole is U+25D2 (circle
    // with its lower half filled) rather than the bar's turned Nerd Font icon.
    var args = [root.omarchyPath + "/bin/omarchy-notification-send",
      "--app-name", "loadglass", "--glyph", "\u25D2",
      strings.t("notify.title"), body, "--exec", "omarchy-shell", "shell",
      "summon", "miguelcorderocollar.loadglass", JSON.stringify({ search: search })]
    Quickshell.execDetached(args)
  }

  onActiveChanged: if (!active) cancel()

  // ---- IPC: `omarchy-shell miguelcorderocollar.loadglass <method> [arg]`.
  // It lives here because the service is loaded once and kept loaded; the
  // panel exists per bar and on demand. Every method goes through the shell's
  // own summon/hide/toggle, so it reaches the one shell-owned panel window
  // (never a second instance). Output is for scripts, so it stays English.
  readonly property string pluginId: "miguelcorderocollar.loadglass"
  readonly property var ipcKinds: ["skill", "mcp", "plugin", "marketplace", "diagnostic"]
  readonly property var ipcOwners: ["mine", "account", "plugin", "harness", "distro", "unknown", "inactive", "all"]

  function shellCall(method, payload) {
    if (!root.shell || typeof root.shell[method] !== "function")
      return "error: the shell has not handed this plugin its API yet; try again"
    var ok = payload === undefined ? root.shell[method](root.pluginId)
      : root.shell[method](root.pluginId, JSON.stringify(payload))
    return ok ? "ok" : "error: the shell refused " + method + " (is the plugin enabled?)"
  }

  // "kind [owner [client]]": validated like the summon payload in Panel.qml.
  // "-" keeps the current owner or client; "all" as the client clears it.
  function parseView(view) {
    var parts = String(view || "").trim().split(/[\s\/:,]+/).filter(function(part) { return part !== "" })
    if (parts.length === 0 || parts.length > 3)
      return { error: "error: expected \"kind [owner [client]]\", e.g. \"mcp all claude\"" }
    var payload = {}
    var kind = parts[0].toLowerCase()
    if (root.ipcKinds.indexOf(kind) < 0)
      return { error: "error: unknown kind \"" + kind.slice(0, 40) + "\"; use " + root.ipcKinds.join(", ") }
    payload.kind = kind
    if (parts.length > 1 && parts[1] !== "-") {
      var owner = parts[1].toLowerCase()
      if (root.ipcOwners.indexOf(owner) < 0)
        return { error: "error: unknown owner \"" + owner.slice(0, 40) + "\"; use " + root.ipcOwners.join(", ") + ", or -" }
      payload.owner = owner
    }
    if (parts.length > 2 && parts[2] !== "-") {
      var client = parts[2].toLowerCase()
      if (client === "all") client = ""
      else if (!/^[a-z0-9-]{1,40}$/.test(client))
        return { error: "error: a client id is lowercase letters, digits, and dashes (e.g. claude, codex), all, or -" }
      payload.client = client
    }
    return { payload: payload }
  }

  ShellIpc {
    // Only the shell's own service answers. A panel loaded outside the shell
    // builds a fallback Service with no shell API; it must not take the
    // target (the first handler for a target is the one that answers).
    target: root.shell ? root.pluginId : ""

    function toggle(): string { return root.shellCall("toggle", {}) }
    function open(): string { return root.shellCall("summon", {}) }
    function close(): string { return root.shellCall("hide") }
    function rescan(): string {
      if (!root.active) return "error: the scanner is not active"
      root.refresh()
      return "ok: scanning"
    }
    function search(text: string): string {
      var query = String(text || "").replace(/[\u0000-\u001f\u007f]/g, " ").slice(0, 200)
      return root.shellCall("summon", { search: query })
    }
    function show(view: string): string {
      var parsed = root.parseView(view)
      return parsed.error ? parsed.error : root.shellCall("summon", parsed.payload)
    }
    function settings(): string { return root.shellCall("summon", { settings: true }) }
    function welcome(): string { return root.shellCall("summon", { welcome: true }) }
  }
}
