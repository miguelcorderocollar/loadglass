import QtQuick
import Quickshell.Io

// Runs the shared CLI's skill reader for one skill: `loadglass files <id>
// --json` for the tree and `loadglass read <id> [path] --json` for a file.
// The current snapshot goes over stdin (`--input -`), so nothing is
// rescanned; argv arrays, no shell. The CLI owns the bounds, confinement,
// and secret masking; this item only runs it and keeps the last answer.
Item {
  id: root
  visible: false

  property string cliExecutable: "loadglass"
  property var snapshot: null

  // The skill being read: its record id (unique in the snapshot) and name.
  property string skillId: ""
  property string skillName: ""
  // `--from <client>`, only after the CLI said the name is ambiguous.
  property string from: ""

  // Tree: idle | loading | ready | error.
  property string treeState: "idle"
  property var entries: []
  property bool treeTruncated: false
  property string rootPath: ""
  property var treeError: null

  // File: idle | loading | ready | error.
  property string path: ""
  property string fileState: "idle"
  property var file: null
  property var fileError: null
  property bool reveal: false

  property int spinnerIndex: 0
  readonly property var spinnerFrames: ["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"]
  readonly property string spinner: spinnerFrames[spinnerIndex % spinnerFrames.length]
  readonly property bool busy: treeState === "loading" || fileState === "loading"

  Timer {
    interval: 80
    repeat: true
    running: root.busy
    onTriggered: root.spinnerIndex = (root.spinnerIndex + 1) % root.spinnerFrames.length
  }

  // One serialized snapshot per scan, not one per click.
  property string payloadKey: ""
  property string payloadCache: ""
  function payload() {
    if (!root.snapshot) return ""
    var key = String(root.snapshot.scan ? root.snapshot.scan.completedAt || "" : "")
    if (key === "" || key !== root.payloadKey) {
      root.payloadCache = JSON.stringify(root.snapshot)
      root.payloadKey = key
    }
    return root.payloadCache
  }

  function baseArgs(verb) {
    var args = [root.cliExecutable, verb, root.skillId]
    return args
  }
  function tailArgs() {
    var args = ["--json"]
    if (root.from !== "") args.push("--from", root.from)
    if (root.snapshot) args.push("--input", "-")
    return args
  }

  // Open a skill: its tree and SKILL.md.
  function open(record) {
    if (!record) return
    var changed = String(record.id || "") !== root.skillId
    root.skillId = String(record.id || "")
    root.skillName = String(record.name || "")
    if (changed) {
      root.from = ""
      root.entries = []
      root.treeTruncated = false
      root.rootPath = ""
    }
    root.loadTree()
    root.read("SKILL.md", false)
  }

  function close() {
    root.skillId = ""
    root.skillName = ""
    root.from = ""
    root.treeState = "idle"
    root.fileState = "idle"
    root.entries = []
    root.file = null
    root.fileError = null
    root.treeError = null
    root.path = ""
    if (filesProcess.running) { filesProcess.pending = null; filesProcess.running = false }
    if (readProcess.running) { readProcess.pending = null; readProcess.running = false }
  }

  // Use the copy found under `client` (after an `ambiguous` answer).
  function useCopy(client) {
    root.from = String(client || "")
    root.loadTree()
    root.read(root.path !== "" ? root.path : "SKILL.md", false)
  }

  function loadTree() {
    if (root.skillId === "") return
    root.treeState = "loading"
    root.treeError = null
    root.start(filesProcess, root.baseArgs("files").concat(root.tailArgs()))
  }

  // Read `path` (relative to the skill folder). `reveal` shows secrets in
  // that file only; reading another file masks them again.
  function read(path, reveal) {
    if (root.skillId === "") return
    root.path = String(path || "SKILL.md")
    root.reveal = reveal === true
    root.fileState = "loading"
    root.fileError = null
    var args = root.baseArgs("read").concat([root.path]).concat(root.tailArgs())
    if (root.reveal) args.push("--reveal")
    root.start(readProcess, args)
  }

  function retry() {
    if (root.treeState === "error") root.loadTree()
    root.read(root.path !== "" ? root.path : "SKILL.md", root.reveal)
  }

  // A newer request replaces one still running: stop it and start the new
  // one when it has exited.
  function start(process, command) {
    var request = { command: command, payload: root.snapshot ? root.payload() : "" }
    if (process.running) {
      process.pending = request
      process.running = false
      return
    }
    process.launch(request)
  }

  // The CLI's error object (`{"error": {code, message, …}}` on stdout), or
  // its last stderr line, or the exit code.
  function errorFrom(exitCode, out, err) {
    try {
      var parsed = JSON.parse(String(out || ""))
      if (parsed && parsed.error && typeof parsed.error.code === "string") {
        var error = parsed.error
        var choices = []
        var match = /--from (.+)$/.exec(String(error.message || ""))
        if (error.code === "ambiguous" && match)
          choices = match[1].split("|").map(function(part) { return part.trim() })
            .filter(function(part) { return /^[a-z0-9-]{1,40}$/.test(part) })
        return { code: error.code, message: String(error.message || "").slice(0, 400),
          path: String(error.path || ""), target: String(error.target || ""), choices: choices }
      }
    } catch (parseError) { /* Not the CLI's JSON; use stderr. */ }
    var line = String(err || "").trim().split("\n").pop()
    return { code: exitCode === -1 ? "timeout" : line !== "" ? "cli" : "exit",
      message: line.slice(0, 400), detail: String(exitCode), path: "", target: "", choices: [] }
  }

  component ReaderProcess: Process {
    id: proc
    property var pending: null
    property string input: ""
    property bool timedOut: false
    signal done(int exitCode, string out, string err)
    stdout: StdioCollector { id: out }
    stderr: StdioCollector { id: err }

    function launch(request) {
      proc.timedOut = false
      proc.input = request.payload
      proc.stdinEnabled = request.payload !== ""
      proc.command = request.command
      proc.running = true
      guard.restart()
    }

    onStarted: {
      if (proc.stdinEnabled) {
        write(proc.input)
        proc.input = ""
        proc.stdinEnabled = false
      }
    }
    onExited: function(exitCode) {
      guard.stop()
      if (proc.pending) {
        var next = proc.pending
        proc.pending = null
        Qt.callLater(function() { proc.launch(next) })
        return
      }
      proc.done(proc.timedOut ? -1 : exitCode, String(out.text || ""), String(err.text || ""))
    }

    // A read never hangs the reader: stop it after 15 s and say so.
    property Timer guard: Timer {
      interval: 15000
      onTriggered: {
        proc.timedOut = true
        proc.running = false
      }
    }
  }

  ReaderProcess {
    id: filesProcess
    onDone: function(exitCode, out, err) {
      if (root.skillId === "") return
      if (exitCode === 0) {
        try {
          var parsed = JSON.parse(out)
          root.entries = parsed.entries || []
          root.treeTruncated = parsed.truncated === true
          root.rootPath = String(parsed.root || "")
          root.treeState = "ready"
          return
        } catch (parseError) {
          root.treeError = { code: "parse", message: "", path: "", target: "", choices: [] }
          root.treeState = "error"
          return
        }
      }
      root.treeError = root.errorFrom(exitCode, out, err)
      root.treeState = "error"
    }
  }

  ReaderProcess {
    id: readProcess
    onDone: function(exitCode, out, err) {
      if (root.skillId === "") return
      if (exitCode === 0) {
        try {
          root.file = JSON.parse(out)
          root.fileState = "ready"
          return
        } catch (parseError) {
          root.fileError = { code: "parse", message: "", path: root.path, target: "", choices: [] }
          root.fileState = "error"
          return
        }
      }
      root.file = null
      root.fileError = root.errorFrom(exitCode, out, err)
      root.fileState = "error"
    }
  }
}
