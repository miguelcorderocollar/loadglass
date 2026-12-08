import QtQuick
import Quickshell.Io
import qs.Commons

// Handles copy/open actions for the selected inventory record. Commands use
// argv arrays, so no shell parses snapshot paths.
Item {
  id: root
  visible: false

  property var selectedRecord: null
  // The panel's Translations. Toasts are written when the action happens.
  property var strings: null
  function tr(key) { return root.strings ? root.strings.t(key) : key }
  // CLI path from the service; the terminal UI is looked up next to it.
  property string cliExecutable: "loadglass"
  readonly property string tuiExecutable: {
    var cli = String(root.cliExecutable || "")
    var slash = cli.lastIndexOf("/")
    return slash >= 0 ? cli.slice(0, slash + 1) + "loadglass-tui" : "loadglass-tui"
  }
  property var pendingTerminalArgs: []
  // A `manage` run in a terminal: the window stays open until the person
  // closes it, so the panel waits (with a spinner) and rescans afterwards.
  property bool manageRunning: false
  property string manageLabel: ""
  signal manageFinished()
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
    running: root.running || root.manageRunning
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
        root.finishOpen(root.tr("action.pathMissing"))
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
        : root.tr("action.openFailed"))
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
        root.showError(root.tr("action.tuiMissing"))
        return
      }
      // Detached: the terminal outlives this action, so do not wait on it.
      Util.execArgv(["uwsm-app", "--", "xdg-terminal-exec"].concat(root.pendingTerminalArgs))
      root.running = false
      root.showSuccess(root.tr("action.openedTerminal"))
    }
  }

  // Shows the dry-run plan, asks before running it, then executes and prints
  // the rescan diff. "$@" carries argv; nothing from the snapshot is parsed
  // by the shell.
  // The prompts arrive translated as $2..$4 and are printed with %s, never
  // as a format; the answer stays y/N in every language.
  readonly property string manageScript: [
    'cli=$1; ask=$2; done_=$3; none=$4; shift 4',
    'printf "\\033]0;Loadglass · manage\\007"',
    '"$cli" manage "$@" || { printf "\\n%s " "$done_"; read -r _; exit 1; }',
    'printf "\\n%s [y/N] " "$ask"; read -r answer',
    'case $answer in [yY]*) "$cli" manage "$@" --yes; status=$?;; *) printf "%s\\n" "$none"; status=0;; esac',
    'printf "\\n%s " "$done_"; read -r _',
    'exit $status'
  ].join("\n")

  Process {
    id: manageProcess
    command: []
    onExited: function(exitCode) {
      root.manageRunning = false
      if (exitCode === 0) root.showSuccess(root.tr("action.manageDone").arg(root.manageLabel))
      else root.showError(root.tr("action.manageFailed").arg(exitCode).arg(root.manageLabel))
      root.manageFinished()
    }
  }

  // `args` after `manage`, e.g. ["skills", "update", "pdf-tools", "--global"].
  // Callers pass only validated names and fixed flags.
  function manageInTerminal(args, label) {
    if (root.manageRunning) return
    // Flags come from a fixed list; values never start with `-` and carry
    // no control characters. argv reaches the CLI as "$@", never as code.
    var flags = ["--global", "--agent", "--name", "--to", "--from", "--skill", "--client"]
    var safe = (args || []).every(function(arg) {
      var value = String(arg)
      if (value.indexOf("-") === 0) return flags.indexOf(value) >= 0
      return /^[^\u0000-\u001f\u007f]{1,1000}$/.test(value)
    })
    if (!safe || args.length === 0) {
      root.showError(root.tr("action.unsafeArgs"))
      return
    }
    root.clearStatus()
    root.manageLabel = String(label || root.tr("manage.title"))
    root.manageRunning = true
    root.spinnerIndex = 0
    root.status = root.tr("action.manageWaiting").arg(root.manageLabel)
    manageProcess.command = ["uwsm-app", "--", "xdg-terminal-exec", "sh", "-c", root.manageScript,
      "smv-manage", root.cliExecutable, root.tr("terminal.runNow"), root.tr("terminal.pressEnter"),
      root.tr("terminal.nothingRun")].concat(args)
    manageProcess.running = true
  }

  // An agent's own terminal app (`codex`, `cursor-agent`) in a new
  // terminal, for the steps that only work inside it. Fixed names only.
  property string pendingProgram: ""
  Process {
    id: programCheckProcess
    command: []
    onExited: function(exitCode) {
      root.running = false
      if (exitCode !== 0) {
        root.showError(root.tr("action.agentMissing").arg(root.pendingProgram))
        return
      }
      Util.execArgv(["uwsm-app", "--", "xdg-terminal-exec", root.pendingProgram])
      root.showSuccess(root.tr("action.openedAgent").arg(root.pendingProgram))
    }
  }

  function openProgramInTerminal(program) {
    if (root.running || ["codex", "cursor-agent"].indexOf(String(program)) < 0) return
    root.clearStatus()
    root.pendingProgram = String(program)
    root.running = true
    root.spinnerIndex = 0
    programCheckProcess.command = ["sh", "-c", "command -v -- \"$1\" >/dev/null", "sh", root.pendingProgram]
    programCheckProcess.running = true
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
      root.showError(root.tr("action.noPath"))
      return
    }
    root.clearStatus()
    Util.execArgv(["wl-copy", "--trim-newline", path])
    root.showSuccess(root.tr("action.copiedPath"))
  }

  // Copy any plugin-owned text (a config path or the disable instruction).
  function copyText(value, label) {
    var text = String(value || "")
    if (text === "") {
      root.showError(root.tr("action.nothingToCopy"))
      return
    }
    root.clearStatus()
    Util.execArgv(["wl-copy", "--trim-newline", text])
    root.showSuccess(String(label || root.tr("action.copied")))
  }

  function openPath(path) {
    root.pendingOpenOverride = String(path || "")
    root.openSelectedPath()
  }

  property string pendingOpenOverride: ""

  function openSelectedPath() {
    var path = root.selectedPath()
    if (path === "") {
      root.showError(root.tr("action.noPath"))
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
    if (String(message || "") === "") root.showSuccess(root.tr("action.openedFolder"))
    else root.showError(message)
  }
}
