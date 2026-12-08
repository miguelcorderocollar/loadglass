import QtQuick
import Quickshell.Io

// The hidden-agents preference (ADR-021) lives in the shared CLI config, so
// hiding an agent here hides it in the TUI and desktop app too. This asks
// `loadglass agents --json` for the list (installed agents first, detection
// taken from the current snapshot over stdin) and changes it only through
// `loadglass agents hide|unhide`. No shell; nothing is written by QML.
Item {
  id: root
  visible: false

  property string cliExecutable: "loadglass"
  property var snapshot: null

  // [{ id, name, detected, hidden }]
  property var rows: []
  property bool running: false
  // "list" while loading, "save" while a change is written.
  property string step: ""
  // The CLI's own error line, or a catalog key (with detail) for the
  // plugin's own messages.
  property string error: ""
  property string errorKey: ""
  property string errorDetail: ""
  property bool loaded: false
  // Emitted after a change was saved, so the panel rescans.
  signal changed()

  property int spinnerIndex: 0
  readonly property var spinnerFrames: ["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"]
  readonly property string spinner: spinnerFrames[spinnerIndex % spinnerFrames.length]
  readonly property int hiddenCount: rows.filter(function(row) { return row.hidden }).length

  Timer {
    interval: 80
    repeat: true
    running: root.running
    onTriggered: root.spinnerIndex = (root.spinnerIndex + 1) % root.spinnerFrames.length
  }

  function load() {
    if (process.running) { process.reload = true; return }
    root.start("list", [root.cliExecutable, "agents", "--json", "--input", "-", "--progress", "off"],
      root.snapshot ? JSON.stringify(root.snapshot) : "")
  }

  function setHidden(id, hide) {
    if (process.running) return
    root.start("save", [root.cliExecutable, "agents", hide ? "hide" : "unhide", String(id), "--json"], "")
  }

  function showAll() {
    if (process.running) return
    root.start("save", [root.cliExecutable, "agents", "unhide", "--all", "--json"], "")
  }

  function start(step, command, payload) {
    // Without a snapshot there is nothing to read detection from; the CLI
    // would scan instead, which the plugin never does behind a list.
    if (step === "list" && payload === "") return
    root.error = ""
    root.errorKey = ""
    root.step = step
    root.running = true
    process.payload = payload
    process.stdinEnabled = payload !== ""
    process.command = command
    process.running = true
  }

  Process {
    id: process
    property string payload: ""
    property bool reload: false

    stdout: StdioCollector { id: output }
    stderr: StdioCollector { id: errors }

    onStarted: {
      if (stdinEnabled) {
        write(payload)
        payload = ""
        stdinEnabled = false
      }
    }

    onExited: function(exitCode) {
      var step = root.step
      root.running = false
      root.step = ""
      if (exitCode !== 0) {
        var message = String(errors.text || "").trim().split("\n").pop()
        root.error = message.slice(0, 300)
        if (message === "") {
          root.errorKey = "agents.errorExit"
          root.errorDetail = String(exitCode)
        }
        return
      }
      var report = null
      try { report = JSON.parse(String(output.text || "{}")) } catch (parseError) { report = null }
      if (!report) {
        root.errorKey = "agents.errorParse"
        return
      }
      if (step === "list") {
        root.rows = Array.isArray(report.agents) ? report.agents : []
        root.loaded = true
      } else {
        // Reflect the saved list at once; the rescan brings the new snapshot.
        var hidden = Array.isArray(report.hiddenClients) ? report.hiddenClients : []
        root.rows = root.rows.map(function(row) {
          return { id: row.id, name: row.name, detected: row.detected, hidden: hidden.indexOf(row.id) >= 0 }
        })
        root.changed()
      }
      if (process.reload) {
        process.reload = false
        Qt.callLater(root.load)
      }
    }
  }
}
