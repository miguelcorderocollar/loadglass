import QtQuick
import Quickshell.Io

// Asks the shared CLI what one client actually loads (`ls --for`), so the
// effective-view rules live in one place for every surface. The current
// snapshot is piped over stdin; nothing is rescanned and no shell is used.
Item {
  id: root
  visible: false

  property string cliExecutable: "skills-mcp-visualizer"
  property var snapshot: null
  // Client id (for example `claude`); empty turns the view off.
  property string client: ""
  // `skill` or `mcp`; other kinds have no per-name resolution.
  property string kind: "skill"

  readonly property bool active: client !== "" && (kind === "skill" || kind === "mcp")
  property var rowsById: ({})
  // Rows answer the current client and snapshot, not an earlier request.
  readonly property bool current: active && resolvedKey !== "" && resolvedKey === requestKey
  property int loadedCount: 0
  property bool running: false
  // The CLI's own error line, or a catalog key (with detail) for the
  // plugin's own messages; Panel.qml renders whichever is set.
  property string error: ""
  property string errorKey: ""
  property string errorDetail: ""
  property string resolvedKey: ""
  property int spinnerIndex: 0
  readonly property var spinnerFrames: ["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"]
  readonly property string spinner: spinnerFrames[spinnerIndex % spinnerFrames.length]

  Timer {
    interval: 80
    repeat: true
    running: root.running
    onTriggered: root.spinnerIndex = (root.spinnerIndex + 1) % root.spinnerFrames.length
  }

  readonly property string requestKey: active && snapshot
    ? client + "|" + kind + "|" + String(snapshot.scan ? snapshot.scan.completedAt || "" : "")
    : ""

  onRequestKeyChanged: Qt.callLater(root.resolve)

  function resolve() {
    if (!root.active || !root.snapshot) {
      root.rowsById = ({})
      root.loadedCount = 0
      root.error = ""
      root.errorKey = ""
      root.resolvedKey = ""
      return
    }
    if (root.requestKey === root.resolvedKey) return
    if (process.running) {
      // A newer request arrives while one runs; resolve again when it exits.
      process.stale = true
      return
    }
    root.error = ""
    root.errorKey = ""
    root.running = true
    process.key = root.requestKey
    process.payload = JSON.stringify(root.snapshot)
    process.command = [root.cliExecutable, "ls", root.kind === "mcp" ? "mcps" : "skills",
      "--for", root.client, "--json", "--all", "--input", "-", "--progress", "off"]
    process.stdinEnabled = true
    process.running = true
  }

  function statusFor(id) {
    var row = root.rowsById[String(id || "")]
    return row ? row.status : ""
  }

  function reasonFor(id) {
    var row = root.rowsById[String(id || "")]
    return row ? row.reason : ""
  }

  Process {
    id: process
    property string payload: ""
    property string key: ""
    property bool stale: false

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
      root.running = false
      if (exitCode !== 0) {
        var message = String(errors.text || "").trim().split("\n").pop()
        root.error = message.slice(0, 300)
        if (message === "") {
          root.errorKey = "effective.errorExit"
          root.errorDetail = String(exitCode)
        }
        root.rowsById = ({})
        root.loadedCount = 0
      } else {
        try {
          var rows = JSON.parse(String(output.text || "[]"))
          var map = {}
          var loaded = 0
          for (var i = 0; i < rows.length; i++) {
            map[String(rows[i].id)] = { status: String(rows[i].status || ""), reason: String(rows[i].reason || "") }
            if (rows[i].status === "effective") loaded++
          }
          root.rowsById = map
          root.loadedCount = loaded
          root.resolvedKey = process.key
        } catch (parseError) {
          root.errorKey = "effective.errorParse"
          root.rowsById = ({})
          root.loadedCount = 0
        }
      }
      if (process.stale) {
        process.stale = false
        Qt.callLater(root.resolve)
      }
    }
  }
}
