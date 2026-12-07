import QtQuick
import Quickshell.Io
import qs.Commons

// Handles copy/open actions for the selected inventory record. Commands use
// argv arrays, so no shell parses snapshot paths.
Item {
  id: root
  visible: false

  property var selectedRecord: null
  // CLI path from the service; the terminal UI is looked up next to it.
  property string cliExecutable: "skills-mcp-visualizer"
  readonly property string tuiExecutable: {
    var cli = String(root.cliExecutable || "")
    var slash = cli.lastIndexOf("/")
    return slash >= 0 ? cli.slice(0, slash + 1) + "skills-mcp-visualizer-tui" : "skills-mcp-visualizer-tui"
  }
  property var pendingTerminalArgs: []
  property string status: ""
  property bool statusError: false
  property string pendingPath: ""
  property bool running: false
  property int spinnerIndex: 0
  readonly property var spinnerFrames: ["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"]
  readonly property string spinner:
    spinnerFrames[spinnerIndex % spinnerFrames.length]

  Timer {
    id: spinnerTimer
    interval: 80
    repeat: true
    running: root.running
    onTriggered: root.spinnerIndex = (root.spinnerIndex + 1)
      % root.spinnerFrames.length
  }

  Timer {
    id: statusTimer
    interval: 2400
    repeat: false
    onTriggered: root.clearStatus()
  }

  Process {
    id: pathExistsProcess
    command: []
    onExited: function(exitCode) {
      if (exitCode !== 0) {
        root.finishOpen("Source path was not found. Refresh the inventory and try again.")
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
      root.finishOpen(exitCode === 0
        ? ""
        : "Could not open the source folder. Check that a file manager is available.")
    }
  }

  // `command -v` with the name as a positional argument: no shell parsing of
  // plugin or snapshot values.
  Process {
    id: tuiCheckProcess
    command: []
    onExited: function(exitCode) {
      if (exitCode !== 0) {
        root.running = false
        root.showError("Terminal UI not found. Install it with install.sh, or put skills-mcp-visualizer-tui on PATH.")
        return
      }
      // Detached: the terminal outlives this action, so do not wait on it.
      Util.execArgv(["uwsm-app", "--", "xdg-terminal-exec"].concat(root.pendingTerminalArgs))
      root.running = false
      root.showSuccess("Opened in a terminal")
    }
  }

  // Open the terminal UI focused on the selected record.
  function openInTerminal(kind, owner) {
    var record = root.selectedRecord
    if (root.running) return
    var args = [root.tuiExecutable, "--cli", root.cliExecutable]
    if (["skill", "mcp", "plugin"].indexOf(String(kind)) >= 0) args.push("--kind", String(kind))
    if (String(owner || "") !== "") args.push("--owner", String(owner))
    if (record && String(record.id || "") !== "") args.push("--select", String(record.id))
    root.clearStatus()
    root.pendingTerminalArgs = args
    root.running = true
    root.spinnerIndex = 0
    tuiCheckProcess.command = ["sh", "-c", "command -v -- \"$1\" >/dev/null", "sh", root.tuiExecutable]
    tuiCheckProcess.running = true
  }

  function showError(message) {
    root.status = String(message || "")
    root.statusError = true
    statusTimer.stop()
  }

  function showSuccess(message) {
    root.status = String(message || "")
    root.statusError = false
    statusTimer.restart()
  }

  function clearStatus() {
    statusTimer.stop()
    root.status = ""
    root.statusError = false
  }

  function selectedPath() {
    if (root.pendingOpenOverride !== "") {
      var override = root.pendingOpenOverride
      root.pendingOpenOverride = ""
      return override
    }
    return root.selectedRecord ? String(root.selectedRecord.path || "") : ""
  }

  function containingDirectory(path) {
    var value = String(path || "").replace(/\/+$/, "")
    var separator = value.lastIndexOf("/")
    return separator > 0 ? value.slice(0, separator) : "/"
  }

  function copySelectedPath() {
    var path = root.selectedPath()
    if (path === "") {
      root.showError("Selected record has no source path")
      return
    }
    root.clearStatus()
    Util.execArgv(["wl-copy", "--trim-newline", path])
    root.showSuccess("Copied source path")
  }

  // Copy any plugin-owned text (a config path or the disable instruction).
  function copyText(value, label) {
    var text = String(value || "")
    if (text === "") {
      root.showError("Nothing to copy")
      return
    }
    root.clearStatus()
    Util.execArgv(["wl-copy", "--trim-newline", text])
    root.showSuccess("Copied " + String(label || "text"))
  }

  function openPath(path) {
    root.pendingOpenOverride = String(path || "")
    root.openSelectedPath()
  }

  property string pendingOpenOverride: ""

  function openSelectedPath() {
    var path = root.selectedPath()
    if (path === "") {
      root.showError("Selected record has no source path")
      return
    }
    if (root.running) return
    root.clearStatus()
    root.pendingPath = path
    root.running = true
    root.spinnerIndex = 0
    pathExistsProcess.command = ["test", "-e", path]
    pathExistsProcess.running = true
  }

  function finishOpen(message) {
    root.running = false
    if (String(message || "") === "") root.showSuccess("Opened source folder")
    else root.showError(message)
  }
}
