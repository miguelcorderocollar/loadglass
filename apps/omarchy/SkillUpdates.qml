import QtQuick
import Quickshell
import Quickshell.Io

// Skill update hints. The last `loadglass manage skills check` result is
// cached by the CLI ($XDG_CACHE_HOME/loadglass/skill-updates.json); this
// reads it on load, so the hints cost no network. Only "Check for
// updates" runs the check again: `manage skills check --yes --json` in the
// background, read-only, with its steps shown as it goes. No shell.
Item {
  id: root
  visible: false

  property string cliExecutable: "loadglass"

  // Skill names with an update, from the cache or the last check.
  property var names: ({})
  property string checkedAt: ""
  property int newInSources: 0
  // Sources the skills CLI could not check; their skills may be stale.
  property var failedSources: []
  // The cache holds the last good result and a note that a later check
  // failed (`lastFailure`).
  property bool lastFailed: false
  property bool running: false
  // The last check was stopped on request (not an error: it only reads).
  property bool cancelled: false
  // "plan", "check-tool", "run", "parse" while the check runs.
  property string step: ""
  // The tool's latest line ("Checking skills from source: …").
  property string detail: ""
  // The CLI's message (English detail), its stable `errorCode`
  // ("npx-missing", "timeout", "network", "lock-invalid", "tool-error",
  // "parse", "sources-failed") that the panel translates, or a catalog key
  // for the plugin's own messages, plus the last line of the tool's output.
  property string error: ""
  property string errorCode: ""
  property string errorKey: ""
  property string errorDetail: ""
  property string errorOutput: ""
  // Bumped each minute so "Checked N min ago" stays true.
  property int clock: 0
  // Emitted when a check finished, with or without an error.
  signal finished()

  readonly property var steps: ["plan", "check-tool", "run", "parse"]
  readonly property int stepNumber: Math.max(1, steps.indexOf(step) + 1)
  readonly property int count: Object.keys(names).length
  property int spinnerIndex: 0
  readonly property var spinnerFrames: ["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"]
  readonly property string spinner: spinnerFrames[spinnerIndex % spinnerFrames.length]

  readonly property string path: {
    // A relative XDG_CACHE_HOME is ignored, as the CLI does.
    var cacheHome = String(Quickshell.env("XDG_CACHE_HOME") || "")
    var home = String(Quickshell.env("HOME") || "")
    return (cacheHome.charAt(0) === "/" ? cacheHome : home + "/.cache") + "/loadglass/skill-updates.json"
  }

  Timer {
    interval: 80
    repeat: true
    running: root.running
    onTriggered: root.spinnerIndex = (root.spinnerIndex + 1) % root.spinnerFrames.length
  }

  Timer {
    interval: 60000
    repeat: true
    running: root.checkedAt !== ""
    onTriggered: root.clock++
  }

  function has(name) { return Object.prototype.hasOwnProperty.call(root.names, String(name)) }

  // Minutes since the last check, or -1 when there is none.
  function minutesAgo() {
    var tick = root.clock
    if (root.checkedAt === "") return -1
    var at = Date.parse(root.checkedAt)
    if (isNaN(at)) return -1
    return Math.max(0, Math.floor((Date.now() - at) / 60000))
  }

  // No cache, or one that cannot be read: no known updates.
  function clear() {
    root.names = ({})
    root.newInSources = 0
    root.failedSources = []
    root.lastFailed = false
    root.checkedAt = ""
  }

  // { checkedAt, updates: [{ name }], newInSources: [{ count }], failedSources?: [source],
  //   lastFailure?: { errorCode } }
  function apply(check) {
    if (!check || !Array.isArray(check.updates)) return false
    var next = {}
    for (var i = 0; i < check.updates.length; i++) {
      var name = check.updates[i] && check.updates[i].name
      if (typeof name === "string" && name !== "") next[name] = true
    }
    var fresh = 0
    var sources = Array.isArray(check.newInSources) ? check.newInSources : []
    for (var j = 0; j < sources.length; j++) fresh += Number(sources[j] && sources[j].count) || 0
    var failed = Array.isArray(check.failedSources) ? check.failedSources.filter(function(source) {
      return typeof source === "string" && source !== ""
    }) : []
    root.names = next
    root.newInSources = fresh
    root.failedSources = failed
    root.lastFailed = !!(check.lastFailure && typeof check.lastFailure === "object")
    root.checkedAt = String(check.checkedAt || "")
    return true
  }

  // After an update or remove the CLI prunes the cache; read it again.
  function reload() { cache.reload() }

  function check() {
    if (process.running) return
    root.error = ""
    root.errorCode = ""
    root.errorKey = ""
    root.errorDetail = ""
    root.errorOutput = ""
    root.cancelled = false
    root.detail = ""
    root.step = "plan"
    root.running = true
    process.lines = []
    process.command = [root.cliExecutable, "manage", "skills", "check", "--yes", "--json", "--progress", "jsonl"]
    process.running = true
  }

  function cancel() {
    if (process.running) process.signal(2)
  }

  FileView {
    id: cache
    path: root.path
    watchChanges: true
    blockLoading: false
    printErrors: false
    onFileChanged: cache.reload()
    onLoaded: {
      try {
        var text = cache.text()
        // The cache is a small file the CLI writes; refuse anything absurd.
        if (text.length > 4 * 1024 * 1024 || !root.apply(JSON.parse(text))) root.clear()
      } catch (parseError) {
        // A broken cache reads as "never checked".
        root.clear()
      }
    }
    // Missing (never checked, or removed): no stale badges.
    onLoadFailed: root.clear()
  }

  Process {
    id: process
    // The tool's last lines, for an error without a report.
    property var lines: []

    stdout: StdioCollector { id: output }

    // A command that never started (missing CLI) stops running without an
    // exit; clear the spinner and say why instead of spinning forever.
    onRunningChanged: {
      if (running || !root.running) return
      Qt.callLater(function() {
        if (process.running || !root.running) return
        root.running = false
        root.step = ""
        root.detail = ""
        root.errorKey = "updates.errorStart"
        root.errorDetail = root.cliExecutable
        root.finished()
      })
    }
    stderr: SplitParser {
      onRead: function(line) {
        var text = String(line || "").replace(/\x1b\[[0-9;?]*[A-Za-z]/g, "").trim()
        if (text === "") return
        var event = null
        if (text.charAt(0) === "{") {
          try { event = JSON.parse(text) } catch (parseError) { event = null }
        }
        if (event && typeof event.phase === "string") {
          if (root.steps.indexOf(event.phase) >= 0) {
            root.step = event.phase
            root.detail = String(event.message || "")
          }
          return
        }
        root.detail = text.slice(0, 200)
        var kept = process.lines.concat([text.slice(0, 300)])
        process.lines = kept.slice(-8)
      }
    }

    onExited: function(exitCode) {
      root.running = false
      root.step = ""
      root.detail = ""
      var report = null
      try { report = JSON.parse(String(output.text || "").trim()) } catch (parseError) { report = null }
      var result = report && report.result ? report.result : null
      var status = result && typeof result.status === "string" ? result.status : ""
      // "done" and "partial" (some sources could not be checked) are
      // results; a "failed" one can carry its check but is not an answer.
      if (result && result.check && (status === "done" || status === "partial") && root.apply(result.check)) {
        root.finished()
        return
      }
      if (result && result.status === "cancelled") {
        root.cancelled = true
        root.finished()
        return
      }
      root.errorCode = result && typeof result.errorCode === "string" ? result.errorCode : ""
      var message = result && typeof result.message === "string" ? result.message : ""
      if (message === "" && process.lines.length > 0) message = process.lines[process.lines.length - 1]
      if (message !== "") {
        root.error = message.slice(0, 300)
      } else if (exitCode !== 0) {
        root.errorKey = "updates.errorExit"
        root.errorDetail = String(exitCode)
      } else {
        root.errorKey = "updates.errorParse"
      }
      var tail = result && typeof result.output === "string" ? result.output.trim().split("\n").pop() : ""
      root.errorOutput = String(tail || "").slice(0, 200)
      root.finished()
    }
  }
}
