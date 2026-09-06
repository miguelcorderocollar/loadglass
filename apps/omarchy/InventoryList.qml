import QtQuick
import qs.Commons

// Keyboard/mouse-selectable inventory rows. Keeping the delegate isolated
// prevents selection styling regressions from affecting the detail surface.
Item {
  id: inventoryList

  required property var modelRoot
  required property color foreground
  required property string fontFamily
  property Item keyCatcher: null
  // Omarchy exposes foundational palette roles rather than plugin-specific
  // semantic tokens. Blend the live accent and urgent roles so MCP remains
  // distinct from accent-based skills/plugins and urgent marketplace records.
  readonly property color mcpColor: Qt.rgba(
    Color.accent.r * 0.65 + Color.urgent.r * 0.35,
    Color.accent.g * 0.65 + Color.urgent.g * 0.35,
    Color.accent.b * 0.65 + Color.urgent.b * 0.35,
    Color.accent.a * 0.65 + Color.urgent.a * 0.35)

  function kindGlyph(kind) {
    switch (String(kind || "").toLowerCase()) {
    case "skill": return "✦"
    case "mcp": return "◆"
    case "plugin": return "◇"
    case "marketplace": return "▦"
    case "source": return "⌂"
    case "diagnostic": return "!"
    case "client": return "●"
    case "workspace": return "▰"
    default: return "·"
    }
  }

  function kindColor(kind) {
    switch (String(kind || "").toLowerCase()) {
    case "skill": return Color.accent
    case "mcp": return inventoryList.mcpColor
    case "plugin": return Qt.lighter(Color.accent, 1.25)
    case "marketplace": return Color.urgent
    case "source": return Color.muted
    case "diagnostic": return Color.urgent
    default: return Color.foreground
    }
  }

  function clientIcon(client) {
    switch (normalizedClient(client)) {
    case "copilot": return Qt.resolvedUrl("assets/clients/copilot.svg")
    case "cowork": return Qt.resolvedUrl("assets/clients/microsoft-copilot.svg")
    case "claude": return Qt.resolvedUrl("assets/clients/claude.svg")
    case "codex": return Qt.resolvedUrl("assets/clients/codex.svg")
    case "cursor": return Qt.resolvedUrl("assets/clients/cursor.svg")
    case "opencode": return Qt.resolvedUrl("assets/clients/opencode.svg")
    case "vscode": return Qt.resolvedUrl("assets/clients/vscode.svg")
    }
    return ""
  }

  function normalizedClient(client) {
    var value = String(client || "").toLowerCase().trim()
    if (value.indexOf("cowork") !== -1) return "cowork"
    if (value.indexOf("copilot") !== -1) return "copilot"
    if (value.indexOf("claude") !== -1) return "claude"
    if (value.indexOf("codex") !== -1) return "codex"
    if (value.indexOf("cursor") !== -1) return "cursor"
    if (value.indexOf("opencode") !== -1 || value === "open code") return "opencode"
    if (value.indexOf("vscode") !== -1 || value.indexOf("visual studio code") !== -1)
      return "vscode"
    return ""
  }

  function isSharedClient(client) {
    var value = String(client || "").toLowerCase().trim()
    return value === "shared"
      || value.indexOf("shared / neutral") !== -1
      || value.indexOf("shared / client-neutral") !== -1
  }

  function clientLabel(client) {
    var normalized = normalizedClient(client)
    if (isSharedClient(client)) return ""
    switch (normalized) {
    case "copilot": return "GitHub Copilot"
    case "cowork": return "Cowork"
    case "claude": return "Claude Code"
    case "codex": return "Codex"
    case "cursor": return "Cursor"
    case "opencode": return "OpenCode"
    case "vscode": return "Visual Studio Code"
    default: return String(client || "")
    }
  }

  function statusLabel(status) {
    switch (String(status || "").toLowerCase()) {
    case "present": return "found on disk"
    case "missing": return "source missing"
    case "inaccessible": return "access denied"
    case "available": return "loadable"
    case "effective": return "effective"
    case "configured": return "configured, not verified"
    case "partial": return "partial scan"
    case "invalid": return "invalid"
    case "disabled": return "disabled"
    case "unknown": return "unknown"
    default: return String(status || "")
    }
  }

  function clientIdentities(record) {
    var values = []
    var seen = {}
    var available = inventoryList.modelRoot.availableClientIds || {}
    var candidates = record && Array.isArray(record.clients) ? record.clients.slice(0) : []
    if (candidates.length === 0 && record && record.client) candidates.push(record.client)
    for (var c = 0; c < candidates.length; c++) {
      var normalized = normalizedClient(candidates[c])
      if (normalized !== "" && available[normalized] && !seen[normalized]) {
        seen[normalized] = true
        values.push(normalized)
      }
    }
    // Shared roots have no native owner. Show the installed client identities
    // observed elsewhere in the inventory instead of rendering "Shared".
    if (values.length === 0 && record && isSharedClient(record.client)) {
      var installed = Object.keys(available).sort()
      for (var i = 0; i < installed.length; i++) {
        if (!seen[installed[i]]) {
          seen[installed[i]] = true
          values.push(installed[i])
        }
      }
    }
    return values
  }

  ListView {
    id: recordList
    anchors.fill: parent
    clip: true
    model: {
      // Re-evaluate the JS-array model after the shared scanner publishes a
      // snapshot. Without an explicit revision dependency, the first scan
      // can leave ListView showing the pre-scan empty array until a filter
      // interaction causes a second evaluation.
      var revision = inventoryList.modelRoot.recordsRevision
      return inventoryList.modelRoot.visibleRecords
    }
    currentIndex: inventoryList.modelRoot.selectedIndex
    onCurrentIndexChanged: {
      if (currentIndex >= 0 && currentIndex < count)
        positionViewAtIndex(currentIndex, ListView.Contain)
    }

    delegate: Rectangle {
      id: recordDelegate
      required property var modelData
      required property int index
      width: recordList.width
      // Keep the list scannable while preserving a third line only when it
      // carries provenance that is useful for distinguishing sources.
      height: Style.space(provenanceText === "" ? 44 : 56)
      readonly property string metadataSuffixText: [
        modelData.scope ? "scope: " + modelData.scope : "",
        modelData.status ? "status: " + inventoryList.statusLabel(modelData.status) : "",
        modelData.workspace ? "workspace: " + modelData.workspace : ""
      ].filter(function(value) { return value !== "" }).join("  ·  ")
      readonly property var clientIdentities: inventoryList.clientIdentities(modelData)
      readonly property bool isSharedClient: inventoryList.isSharedClient(modelData.client)
      readonly property bool showClientStack: clientIdentities.length > 1
        || (isSharedClient && clientIdentities.length > 0)
      readonly property string provenanceText: [
        modelData.origin ? "origin: " + modelData.origin : "",
        modelData.transport ? "transport: " + modelData.transport : ""
      ].filter(function(value) { return value !== "" }).join("  ·  ")
      // Use the shell's resolved state color. A broken binding on this
      // Rectangle previously fell back to QML's opaque white default.
      color: index === inventoryList.modelRoot.selectedIndex
        ? Style.selectedFillFor(inventoryList.foreground, Color.accent)
        : "transparent"

      Rectangle {
        visible: index === inventoryList.modelRoot.selectedIndex
        width: Style.space(3)
        anchors.left: parent.left
        anchors.top: parent.top
        anchors.bottom: parent.bottom
        color: Color.accent
      }

      Column {
        anchors.fill: parent
        anchors.leftMargin: Style.space(12)
        anchors.rightMargin: Style.space(8)
        anchors.topMargin: Style.space(4)
        anchors.bottomMargin: Style.space(4)
        spacing: Style.space(2)

        Row {
          id: titleRow
          width: parent.width
          height: Style.space(16)
          spacing: Style.space(4)

          Text {
            id: kindGlyphText
            width: Style.space(16)
            text: inventoryList.kindGlyph(modelData.kind)
            color: inventoryList.kindColor(modelData.kind)
            font.family: inventoryList.fontFamily
            font.pixelSize: Style.font.bodySmall
            font.bold: true
            height: titleRow.height
            horizontalAlignment: Text.AlignHCenter
            verticalAlignment: Text.AlignVCenter
          }

          Text {
            id: kindLabel
            width: Style.space(64)
            text: String(modelData.kind).toUpperCase()
            color: inventoryList.kindColor(modelData.kind)
            font.family: inventoryList.fontFamily
            font.pixelSize: Style.font.caption
            font.bold: true
            height: titleRow.height
            elide: Text.ElideRight
            verticalAlignment: Text.AlignVCenter
          }

          Row {
            id: titleContent
            width: Math.max(0, titleRow.width - kindGlyphText.width - kindLabel.width
              - titleRow.spacing * 2)
            height: titleRow.height
            spacing: modelData.omarchyNative === true ? Style.space(4) : 0

            Image {
              id: omarchyBadge
              visible: modelData.omarchyNative === true
              width: visible ? Style.space(12) : 0
              height: Style.space(12)
              anchors.verticalCenter: titleContent.verticalCenter
              source: Qt.resolvedUrl("assets/omarchy.png")
              sourceSize.width: Math.round(width * Screen.devicePixelRatio)
              sourceSize.height: Math.round(height * Screen.devicePixelRatio)
              fillMode: Image.PreserveAspectFit
              smooth: true
              Accessible.name: "Omarchy"
              Accessible.description: modelData.omarchyNativeReason
                || "Verified from the Omarchy default skills root"
            }

            Text {
              width: Math.max(0, titleContent.width - omarchyBadge.width
                - titleContent.spacing)
              text: String(modelData.name || "Unnamed")
              color: inventoryList.foreground
              font.family: inventoryList.fontFamily
              font.pixelSize: Style.font.bodySmall
              font.bold: index === inventoryList.modelRoot.selectedIndex
              height: titleContent.height
              elide: Text.ElideRight
              verticalAlignment: Text.AlignVCenter
            }
          }
        }

        Row {
          id: metadataRow
          width: parent.width
          height: Math.max(Style.font.caption + Style.space(2), Style.space(16))
          clip: true

          Text {
            id: clientPrefix
            text: recordDelegate.modelData.client
              && (!recordDelegate.isSharedClient || recordDelegate.showClientStack)
              ? "client: " : ""
            color: inventoryList.foreground
            opacity: 0.68
            font.family: inventoryList.fontFamily
            font.pixelSize: Style.font.caption
            height: metadataRow.height
            verticalAlignment: Text.AlignVCenter
          }

          ClientLogoStack {
            id: metadataClientMarks
            identities: recordDelegate.clientIdentities
            iconForClient: inventoryList.clientIcon
            foreground: inventoryList.foreground
            fontFamily: inventoryList.fontFamily
            visible: recordDelegate.showClientStack
          }

          Image {
            id: clientImage
            visible: recordDelegate.modelData.client
              && !recordDelegate.showClientStack
              && recordDelegate.clientIdentities.length <= 1
              && inventoryList.clientIcon(recordDelegate.modelData.client) !== ""
            width: visible ? Style.font.caption : 0
            height: Style.font.caption
            anchors.verticalCenter: metadataRow.verticalCenter
            source: visible ? inventoryList.clientIcon(recordDelegate.modelData.client) : ""
            sourceSize.width: Math.round(width * Screen.devicePixelRatio)
            sourceSize.height: Math.round(height * Screen.devicePixelRatio)
            fillMode: Image.PreserveAspectFit
            smooth: true
          }

          Text {
            id: clientName
            text: recordDelegate.modelData.client
              && !recordDelegate.isSharedClient
              && !recordDelegate.showClientStack
              ? (clientImage.visible ? " " : "")
                + inventoryList.clientLabel(recordDelegate.modelData.client)
              : (recordDelegate.showClientStack && recordDelegate.metadataSuffixText !== ""
                ? "  ·  " : "")
            color: inventoryList.foreground
            opacity: 0.68
            font.family: inventoryList.fontFamily
            font.pixelSize: Style.font.caption
            height: metadataRow.height
            verticalAlignment: Text.AlignVCenter
          }

          Text {
            width: Math.max(0, metadataRow.width - clientPrefix.width
              - metadataClientMarks.width - clientImage.width - clientName.width)
            text: recordDelegate.metadataSuffixText
            color: inventoryList.foreground
            opacity: 0.68
            font.family: inventoryList.fontFamily
            font.pixelSize: Style.font.caption
            height: metadataRow.height
            verticalAlignment: Text.AlignVCenter
            elide: Text.ElideRight
          }
        }

        Text {
          visible: parent.parent.provenanceText !== ""
          width: parent.width
          text: parent.parent.provenanceText
          color: inventoryList.foreground
          opacity: 0.56
          font.family: inventoryList.fontFamily
          font.pixelSize: Style.font.caption
          elide: Text.ElideRight
        }
      }

      MouseArea {
        anchors.fill: parent
        onClicked: {
          inventoryList.modelRoot.selectedIndex = index
          inventoryList.modelRoot.touchBrowseState()
          if (inventoryList.keyCatcher) inventoryList.keyCatcher.forceActiveFocus()
        }
      }
    }
  }
}
