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
    case "mcp": return Color.foreground
    case "plugin": return Qt.lighter(Color.accent, 1.25)
    case "marketplace": return Color.urgent
    case "source": return Color.muted
    case "diagnostic": return Color.urgent
    default: return Color.foreground
    }
  }

  function clientIcon(client) {
    var value = String(client || "").toLowerCase()
    if (value.indexOf("copilot") !== -1) return Qt.resolvedUrl("assets/clients/copilot.svg")
    if (value.indexOf("claude") !== -1) return Qt.resolvedUrl("assets/clients/claude.svg")
    if (value.indexOf("codex") !== -1) return Qt.resolvedUrl("assets/clients/codex.svg")
    if (value.indexOf("cursor") !== -1) return Qt.resolvedUrl("assets/clients/cursor.svg")
    if (value.indexOf("opencode") !== -1) return Qt.resolvedUrl("assets/clients/opencode.svg")
    if (value.indexOf("vscode") !== -1 || value.indexOf("visual studio code") !== -1)
      return Qt.resolvedUrl("assets/clients/vscode.svg")
    return ""
  }

  ListView {
    id: recordList
    anchors.fill: parent
    clip: true
    model: inventoryList.modelRoot.visibleRecords
    currentIndex: inventoryList.modelRoot.selectedIndex
    onCurrentIndexChanged: {
      if (currentIndex >= 0 && currentIndex < count)
        positionViewAtIndex(currentIndex, ListView.Contain)
    }

    delegate: Rectangle {
      required property var modelData
      required property int index
      width: recordList.width
      // Keep the list scannable while preserving a third line only when it
      // carries provenance that is useful for distinguishing sources.
      height: Style.space(provenanceText === "" ? 44 : 56)
      readonly property string metadataText: [
        modelData.client ? "client: " + modelData.client : "",
        modelData.scope ? "scope: " + modelData.scope : "",
        modelData.status ? "status: " + modelData.status : "",
        modelData.workspace ? "workspace: " + modelData.workspace : ""
      ].filter(function(value) { return value !== "" }).join("  ·  ")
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
          spacing: Style.space(4)

          Image {
            id: clientLogo
            width: source === "" ? 0 : Style.space(18)
            height: Style.space(18)
            source: inventoryList.clientIcon(modelData.client)
            sourceSize.width: Math.round(width * Screen.devicePixelRatio)
            sourceSize.height: Math.round(height * Screen.devicePixelRatio)
            fillMode: Image.PreserveAspectFit
            smooth: true
            visible: source !== ""
          }

          Text {
            id: kindGlyphText
            width: Style.space(18)
            text: inventoryList.kindGlyph(modelData.kind)
            color: inventoryList.kindColor(modelData.kind)
            font.family: inventoryList.fontFamily
            font.pixelSize: Style.font.bodySmall
            font.bold: true
            horizontalAlignment: Text.AlignHCenter
          }

          Text {
            id: kindLabel
            width: Style.space(72)
            text: String(modelData.kind).toUpperCase()
            color: inventoryList.kindColor(modelData.kind)
            font.family: inventoryList.fontFamily
            font.pixelSize: Style.font.caption
            font.bold: true
            elide: Text.ElideRight
          }

          Text {
            width: Math.max(0, titleRow.width - clientLogo.width - kindGlyphText.width
              - kindLabel.width - titleRow.spacing * 3)
            text: String(modelData.name || "Unnamed")
            color: inventoryList.foreground
            font.family: inventoryList.fontFamily
            font.pixelSize: Style.font.bodySmall
            font.bold: index === inventoryList.modelRoot.selectedIndex
            elide: Text.ElideRight
          }
        }

        Text {
          width: parent.width
          text: parent.parent.metadataText
          color: inventoryList.foreground
          opacity: 0.68
          font.family: inventoryList.fontFamily
          font.pixelSize: Style.font.caption
          elide: Text.ElideRight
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
          if (inventoryList.keyCatcher) inventoryList.keyCatcher.forceActiveFocus()
        }
      }
    }
  }
}
