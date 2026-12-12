import QtQuick
import Quickshell
import Quickshell.Io

// "Is there a new Loadglass?" (issue #103, Phase 0: notify only). The CLI
// owns the check: `loadglass update --check --json` contacts GitHub only
// when the user turned checks on, at most once a day, and otherwise answers
// from its cache ($XDG_CACHE_HOME/loadglass/update.json). This asks it on
// load and every few hours, and turns the check on or off, or skips a
// version, through the same command. Never a desktop notification.
Item {
  id: root
  visible: false

  property string cliExecutable: "loadglass"

  // The CLI's last `update --json` report.
  property var report: null
  property bool running: false
  // The CLI predates `loadglass update`.
  property bool unsupported: false
  property string errorKey: ""
  property string errorDetail: ""
  // A command asked for while another ran; runs next.
  property var pending: null

  readonly property bool enabled: !!root.report && root.report.enabled === true
  readonly property string status: root.report ? String(root.report.status || "") : ""
  readonly property string currentVersion: root.report ? String(root.report.currentVersion || "") : ""
  readonly property string latestVersion: root.report ? String(root.report.latestVersion || "") : ""
  readonly property string disabledReason: root.report ? String(root.report.disabledReason || "") : ""
  readonly property string explanation: root.report ? String(root.report.explanation || "").slice(0, 200) : ""
  readonly property string checkedAt: root.report ? String(root.report.checkedAt || "") : ""
  // Only this repository's release pages and downloads are ever opened,
  // by the CLI's rule (`safe_notes_url` / `safe_download_url`): a tag or
  // asset is [A-Za-z0-9._+-]+ and never "..", so no "%", "?", "#" or "/".
  readonly property string releasePages: "https://github.com/miguelcorderocollar/loadglass/releases/"
  readonly property var notesPattern: /^(latest|tag\/[A-Za-z0-9._+-]+)$/
  readonly property var downloadPattern: /^(latest|tag\/[A-Za-z0-9._+-]+|latest\/download\/[A-Za-z0-9._+-]+|download\/[A-Za-z0-9._+-]+\/[A-Za-z0-9._+-]+)$/
  function releaseUrl(url, pattern) {
    url = String(url || "")
    if (url.indexOf(root.releasePages) !== 0 || url.length > 300) return ""
    var rest = url.slice(root.releasePages.length)
    return pattern.test(rest) && rest.indexOf("..") < 0 ? url : ""
  }
  readonly property string notesUrl: root.releaseUrl(root.report ? root.report.notesUrl : "", root.notesPattern)
  readonly property var install: root.report && root.report.install ? root.report.install : ({})
  readonly property string command: String(root.install.command || "")
  readonly property string pluginCommand: String(root.install.pluginCommand || "")
  readonly property string downloadUrl: root.releaseUrl(root.install.url, root.downloadPattern)
  // Everything to paste, one command per line.
  readonly property string commandText: [root.command, root.pluginCommand]
    .filter(function(part) { return part !== "" }).join("\n")
  readonly property bool available: root.status === "available" && root.latestVersion !== ""

  property int spinnerIndex: 0
  readonly property var spinnerFrames: ["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"]
  readonly property string spinner: spinnerFrames[spinnerIndex % spinnerFrames.length]

  Timer {
    interval: 80
    repeat: true
    running: root.running
    onTriggered: root.spinnerIndex = (root.spinnerIndex + 1) % root.spinnerFrames.length
  }

  // The CLI throttles the network (once a day, an hour after no network);
  // asking more often only reads its cache.
  Timer {
    interval: 6 * 60 * 60 * 1000
    repeat: true
    running: true
    onTriggered: root.refresh()
  }

  Component.onCompleted: Qt.callLater(root.refresh)

  function refresh() { root.run(["update", "--check", "--json"]) }
  function setEnabled(on) {
    root.run(["update", on ? "--enable-check" : "--disable-check", "--check", "--json"])
  }
  function skip() {
    if (root.latestVersion === "") return
    root.run(["update", "--skip", root.latestVersion, "--json"])
  }

  function run(args) {
    if (process.running) {
      root.pending = args
      return
    }
    root.errorKey = ""
    root.errorDetail = ""
    root.running = true
    process.exitSeen = false
    process.command = [root.cliExecutable].concat(args)
    process.running = true
  }

  function next() {
    if (root.pending === null) return
    var args = root.pending
    root.pending = null
    Qt.callLater(function() { root.run(args) })
  }

  Process {
    id: process
    property bool exitSeen: false

    stdout: StdioCollector { id: output }
    stderr: StdioCollector { id: errors }

    // A CLI that cannot start stops running without `exited`.
    onRunningChanged: if (!running) Qt.callLater(function() {
      if (process.exitSeen || process.running || !root.running) return
      root.running = false
      root.errorKey = "version.errorStart"
      root.errorDetail = root.cliExecutable
      root.next()
    })

    onExited: function(exitCode) {
      process.exitSeen = true
      root.running = false
      if (exitCode !== 0) {
        var message = String(errors.text || "").trim()
        // clap: "error: unrecognized subcommand 'update'" from a CLI before 0.3.0.
        if (exitCode === 2 && /unrecognized subcommand|unexpected argument/.test(message)) {
          root.unsupported = true
        } else {
          root.errorKey = "version.errorExit"
          root.errorDetail = message !== "" ? message.split("\n").pop().slice(0, 200) : String(exitCode)
        }
        root.next()
        return
      }
      var parsed = null
      try { parsed = JSON.parse(String(output.text || "")) } catch (parseError) { parsed = null }
      if (parsed && typeof parsed === "object" && typeof parsed.status === "string") {
        root.unsupported = false
        root.report = parsed
      } else {
        root.errorKey = "version.errorParse"
      }
      root.next()
    }
  }
}
