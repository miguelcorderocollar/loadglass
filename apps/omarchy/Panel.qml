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
  property var snapshot: null
  property var lastCompleteSnapshot: null
  property bool scanning: false
  property bool queuedRefresh: false
  property string lastError: ""
  property string progressPhase: "idle"
  property string progressMessage: ""
  property string stderrText: ""
  property string searchText: ""
  property string kindFilter: "all"
  property int selectedIndex: 0
  property int spinnerIndex: 0

  readonly property string cliExecutable: {
    var configured = String(setting("cliPath", "") || "").trim()
    var environment = String(Quickshell.env("SKILLS_MCP_VISUALIZER_CLI") || "").trim()
    return configured !== "" ? configured : environment !== "" ? environment : "skills-mcp-visualizer"
  }
  readonly property int refreshIntervalSec: Math.max(30, Math.min(3600,
    Number(setting("refreshIntervalSec", 300)) || 300))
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

  Timer {
    id: refreshTimer
    interval: root.refreshIntervalSec * 1000
    running: true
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

  function open(payloadJson) {
    root.controller.show()
    root.refresh()
  }

  function openFromHotkey() {
    root.controller.show()
    root.refresh()
  }

  function close() {
    if (scanProcess.running) scanProcess.running = false
    root.controller.hide()
  }

  function closeForPopoutSwitch() { root.close() }

  function toggle() {
    if (root.opened) root.close()
    else root.open()
  }

  function switchPanel(direction) {
    if (root.bar && typeof root.bar.switchPanelFrom === "function")
      return root.bar.switchPanelFrom(root.hostWidget || root, direction)
    return false
  }

  function refresh() {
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
    scanProcess.command = [root.cliExecutable, "scan", "--format", "json", "--progress", "jsonl"]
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
    var parsed = null
    try { parsed = JSON.parse(String(output || "")) } catch (error) { parsed = null }
    var compatible = parsed && parsed.schemaVersion === 3 && parsed.producer
      && parsed.producer.name === "skills-mcp"
    var accepted = (exitCode === 0 || exitCode === 3) && compatible
    if (accepted) {
      if (exitCode === 0 || !lastCompleteSnapshot) snapshot = parsed
      else snapshot = lastCompleteSnapshot
      if (exitCode === 0) lastCompleteSnapshot = parsed
      if (exitCode === 3) lastError = "Partial scan; showing the last complete inventory"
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
      addRecord(result, "mcp", mcp, mcp.name, mcp.client, mcp.scope, mcp.status,
        mcp.origin, mcp.workspaceName, mcp.transport, mcp.path, mcp.endpoint)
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
    var kind = root.kindFilter
    return value.filter(function(record) {
      if (kind !== "all" && record.kind !== kind) return false
      if (query === "") return true
      return [record.kind, record.id, record.name, record.client, record.scope,
        record.status, record.origin, record.workspace, record.transport,
        record.path, record.summary].join(" ").toLowerCase().indexOf(query) !== -1
    })
  }

  function moveSelection(delta) {
    if (visibleRecords.length === 0) return
    selectedIndex = Math.max(0, Math.min(visibleRecords.length - 1, selectedIndex + delta))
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

  onVisibleRecordsChanged: {
    if (selectedIndex >= visibleRecords.length) selectedIndex = Math.max(0, visibleRecords.length - 1)
  }

  KeyboardPanel {
    id: panel
    anchorItem: root.anchorItem
    owner: root.hostWidget || root
    bar: root.bar
    open: root.opened
    centerOnBar: root.anchorItem === null
    focusTarget: keyCatcher
    contentWidth: panel.fittedContentWidth(Style.space(720))
    contentHeight: panel.fittedContentHeight(content.implicitHeight, Style.space(640))

    PanelKeyCatcher {
      id: keyCatcher
      anchors.fill: parent
      onMoveRequested: function(dx, dy) {
        if (dy !== 0) root.moveSelection(dy)
        else if (dx !== 0) root.cycleKind()
      }
      onActivateRequested: root.refresh()
      onCloseRequested: root.close()
      onTabRequested: function(direction) { root.switchPanel(direction) }
      onTextKey: function(text) {
        if (text === "/") {
          searchInput.forceActiveFocus()
          searchInput.selectAll()
        } else if (text === "r" || text === "R") {
          root.refresh()
        } else if (text === "f" || text === "F") {
          root.cycleKind()
        } else if (text === "c" || text === "C") {
          root.clearSearch()
        }
      }

      Column {
        id: content
        width: parent.width
        spacing: Style.space(10)

        Row {
          width: parent.width
          spacing: Style.space(10)

          Text {
            id: titleLabel
            text: "Skills & MCP Visualizer"
            color: root.contentForeground
            font.family: root.contentFontFamily
            font.pixelSize: Style.font.subtitle
            font.bold: true
          }

          Item { width: Math.max(0, parent.width - titleLabel.implicitWidth - refreshButton.implicitWidth - parent.spacing * 2) }

          Button {
            id: refreshButton
            text: root.scanning ? root.spinner + " Scanning" : "Refresh"
            bordered: true
            foreground: root.contentForeground
            fontFamily: root.contentFontFamily
            fontSize: Style.font.bodySmall
            onClicked: root.refresh()
          }
        }

        Row {
          width: parent.width
          spacing: Style.space(8)

          Text {
            id: statusText
            width: Math.max(0, parent.width - kindButton.implicitWidth - parent.spacing)
            text: root.statusText
            color: root.contentForeground
            opacity: root.lastError !== "" ? 1.0 : 0.75
            font.family: root.contentFontFamily
            font.pixelSize: Style.font.caption
            elide: Text.ElideRight
          }

          Button {
            id: kindButton
            text: "Kind: " + root.kindFilter
            bordered: true
            foreground: root.contentForeground
            fontFamily: root.contentFontFamily
            fontSize: Style.font.caption
            onClicked: root.cycleKind()
          }
        }

        BorderSurface {
          width: parent.width
          implicitHeight: Style.space(38)
          color: root.contentBackground
          borderSpec: Border.flat(root.contentForeground, 1)
          radius: Style.cornerRadius

          Text {
            visible: searchInput.text === ""
            anchors.left: parent.left
            anchors.leftMargin: Style.space(10)
            anchors.verticalCenter: parent.verticalCenter
            text: "Search (/)"
            color: root.contentForeground
            opacity: 0.5
            font.family: root.contentFontFamily
            font.pixelSize: Style.font.bodySmall
          }

          TextInput {
            id: searchInput
            anchors.fill: parent
            anchors.leftMargin: Style.space(10)
            anchors.rightMargin: Style.space(10)
            verticalAlignment: TextInput.AlignVCenter
            color: root.contentForeground
            font.family: root.contentFontFamily
            font.pixelSize: Style.font.bodySmall
            clip: true
            onTextChanged: {
              root.searchText = text
              root.selectedIndex = 0
            }
            Keys.onEscapePressed: {
              root.clearSearch()
              keyCatcher.forceActiveFocus()
            }
          }
        }

        ListView {
          id: recordList
          width: parent.width
          height: Style.space(280)
          clip: true
          model: root.visibleRecords
          currentIndex: root.selectedIndex
          delegate: Rectangle {
            required property var modelData
            required property int index
            width: recordList.width
            height: Style.space(38)
            color: index === root.selectedIndex ? root.alpha(root.contentForeground, 0.14) : "transparent"

            Row {
              anchors.fill: parent
              anchors.leftMargin: Style.space(8)
              anchors.rightMargin: Style.space(8)
              spacing: Style.space(8)

              Text {
                width: Style.space(86)
                text: String(modelData.kind).toUpperCase()
                color: root.contentForeground
                opacity: 0.65
                font.family: root.contentFontFamily
                font.pixelSize: Style.font.caption
                verticalAlignment: Text.AlignVCenter
              }

              Text {
                width: Math.max(0, parent.width - Style.space(250))
                text: modelData.name
                color: root.contentForeground
                font.family: root.contentFontFamily
                font.pixelSize: Style.font.bodySmall
                elide: Text.ElideRight
                verticalAlignment: Text.AlignVCenter
              }

              Text {
                width: Style.space(156)
                text: modelData.client + (modelData.status !== "" ? " · " + modelData.status : "")
                color: root.contentForeground
                opacity: 0.7
                font.family: root.contentFontFamily
                font.pixelSize: Style.font.caption
                elide: Text.ElideRight
                verticalAlignment: Text.AlignVCenter
              }
            }

            MouseArea {
              anchors.fill: parent
              onClicked: root.selectedIndex = index
            }
          }
        }

        BorderSurface {
          width: parent.width
          implicitHeight: detailColumn.implicitHeight + Style.space(20)
          color: root.contentBackground
          borderSpec: Border.flat(root.contentForeground, 1)
          radius: Style.cornerRadius

          Column {
            id: detailColumn
            anchors.left: parent.left
            anchors.right: parent.right
            anchors.top: parent.top
            anchors.margins: Style.space(10)
            spacing: Style.space(4)

            Text {
              text: root.selectedRecord ? root.selectedRecord.name : "No matching records"
              color: root.contentForeground
              font.family: root.contentFontFamily
              font.pixelSize: Style.font.subtitle
              font.bold: true
              elide: Text.ElideRight
            }

            Text {
              text: root.selectedRecord
                ? root.selectedRecord.kind.toUpperCase() + " · " + root.selectedRecord.status
                : "Try another search or press F to change kind"
              color: root.contentForeground
              opacity: 0.75
              font.family: root.contentFontFamily
              font.pixelSize: Style.font.caption
            }

            Text {
              visible: root.selectedRecord !== null
              text: root.selectedRecord
                ? root.selectedRecord.client + " · " + root.selectedRecord.scope
                  + (root.selectedRecord.workspace !== "" ? " · " + root.selectedRecord.workspace : "")
                : ""
              color: root.contentForeground
              opacity: 0.75
              font.family: root.contentFontFamily
              font.pixelSize: Style.font.caption
              elide: Text.ElideRight
            }

            Text {
              visible: root.selectedRecord !== null
              text: root.selectedRecord ? root.selectedRecord.path : ""
              color: root.contentForeground
              opacity: 0.65
              font.family: root.contentFontFamily
              font.pixelSize: Style.font.caption
              elide: Text.ElideMiddle
            }

            Text {
              visible: root.selectedRecord !== null && root.selectedRecord.summary !== ""
              text: root.selectedRecord ? root.selectedRecord.summary : ""
              color: root.contentForeground
              opacity: 0.85
              font.family: root.contentFontFamily
              font.pixelSize: Style.font.bodySmall
              wrapMode: Text.WordWrap
            }
          }
        }

        Text {
          text: "↑/↓ navigate · Enter refresh · / search · F kind · C clear · Esc close"
          color: root.contentForeground
          opacity: 0.55
          font.family: root.contentFontFamily
          font.pixelSize: Style.font.caption
        }
      }
    }
  }
}
