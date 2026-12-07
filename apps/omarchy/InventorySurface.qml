import QtQuick
import QtQuick.Controls
import qs.Commons
import qs.Ui

// Shared browse surface for the popup and centered window presentations.
// Header, list, and detail are separate components so each can grow without
// turning this orchestration layer into another monolith.
Item {
  id: surface

  required property var modelRoot
  property bool expanded: false
  property alias keyCatcher: keyCatcher

  readonly property color foreground: modelRoot.contentForeground
  readonly property color background: modelRoot.contentBackground
  readonly property string fontFamily: modelRoot.contentFontFamily
  readonly property int contentSpacing: Style.space(expanded ? 18 : 10)
  readonly property int contentPadding: expanded ? Style.space(48) : 0
  // Reserve measured space for the header, inspector, and key-help footer so
  // the selected record is visible without first scrolling the whole panel.
  // The list remains independently scrollable when the user chooses a small
  // window or a verbose summary needs more room.
  readonly property int listHeight: {
    if (!expanded) return Style.space(200)
    var reserved = header.implicitHeight + detail.implicitHeight
      + footer.implicitHeight + contentPadding + contentSpacing * 3
    var available = height > 0 ? height - reserved : Style.space(360)
    return Math.max(Style.space(180), Math.min(Style.space(480), available))
  }

  function setSearch(value) {
    header.setSearch(value)
  }

  PanelKeyCatcher {
    id: keyCatcher
    anchors.fill: parent
    blocked: header.searchInput.activeFocus

    onMoveRequested: function(dx, dy) {
      if (dy !== 0) modelRoot.moveSelection(dy)
      else if (dx !== 0) modelRoot.cycleKind()
    }
    onActivateRequested: modelRoot.refresh()
    onCloseRequested: modelRoot.close()
    onDeleteRequested: modelRoot.clearFilters()
    onTextKey: function(text) {
      if (text === "/") {
        header.searchInput.forceActiveFocus()
        header.searchInput.selectAll()
      } else if (text === "r" || text === "R") {
        modelRoot.refresh()
      } else if (text === "f" || text === "F") {
        modelRoot.cycleKind()
      } else if (text === "c") {
        modelRoot.cycleFacet("client")
      } else if (text === "s") {
        modelRoot.cycleFacet("scope")
      } else if (text === "o") {
        modelRoot.cycleFacet("origin")
      } else if (text === "i" || text === "I") {
        modelRoot.cycleEvidenceMode()
      } else if (text === "x" || text === "X") {
        modelRoot.clearFilters()
      } else if (text === "y" || text === "Y") {
        modelRoot.copySelectedPath()
      } else if (text === "e" || text === "E") {
        modelRoot.openSelectedPath()
      }
    }

    ScrollView {
      id: scrollArea
      anchors.fill: parent
      anchors.margins: surface.expanded ? Style.space(24) : 0
      clip: true
      ScrollBar.horizontal.policy: ScrollBar.AlwaysOff

      Column {
        width: scrollArea.availableWidth
        spacing: surface.contentSpacing

        InventoryHeader {
          id: header
          width: parent.width
          modelRoot: surface.modelRoot
          foreground: surface.foreground
          background: surface.background
          fontFamily: surface.fontFamily
          expanded: surface.expanded
          keyCatcher: surface.keyCatcher
        }

        InventoryList {
          width: parent.width
          height: surface.listHeight
          modelRoot: surface.modelRoot
          foreground: surface.foreground
          fontFamily: surface.fontFamily
          keyCatcher: surface.keyCatcher
        }

        InventoryDetail {
          id: detail
          width: parent.width
          modelRoot: surface.modelRoot
          foreground: surface.foreground
          background: surface.background
          fontFamily: surface.fontFamily
        }

        Text {
          id: footer
          text: "↑/↓ navigate · Enter refresh · / search · i evidence · c/s/o facets · x clear · Esc close"
            + (surface.modelRoot.selectedRecord
              && String(surface.modelRoot.selectedRecord.path || "") !== ""
              ? " · y copy path · e open path" : "")
          color: surface.foreground
          opacity: 0.55
          font.family: surface.fontFamily
          font.pixelSize: Style.font.caption
          wrapMode: Text.WordWrap
          width: parent.width
        }
      }
    }

    BorderSurface {
      id: actionToast
      z: 20
      anchors.right: parent.right
      anchors.rightMargin: surface.expanded ? Style.space(24) : Style.space(14)
      anchors.bottom: parent.bottom
      anchors.bottomMargin: surface.expanded ? Style.space(24) : Style.space(14)
      visible: surface.modelRoot.actionStatus !== ""
      width: Math.min(parent.width - Style.space(24), toastRow.implicitWidth + Style.space(24))
      height: toastRow.implicitHeight + Style.space(12)
      radius: Style.cornerRadius
      property color toneColor: surface.modelRoot.actionStatusError
        ? Color.urgent
        : Color.flatColor("green", "#6fba7a")
      color: Util.alpha(toneColor, 0.16)
      borderSpec: Border.flat(toneColor, Math.max(1, Style.space(1)))

      Row {
        id: toastRow
        anchors.centerIn: parent
        spacing: Style.space(8)

        Text {
          textFormat: Text.PlainText
          text: surface.modelRoot.actionStatusError ? "!" : "✓"
          color: actionToast.toneColor
          font.family: surface.fontFamily
          font.pixelSize: Style.font.subtitle
          font.bold: true
        }

        Text {
          id: toastMessage
          textFormat: Text.PlainText
          text: surface.modelRoot.actionStatus
          color: actionToast.toneColor
          font.family: surface.fontFamily
          font.pixelSize: Style.font.caption
          elide: Text.ElideRight
          maximumLineCount: 1
          width: Math.min(implicitWidth, Math.max(0, surface.width - Style.space(80)))
        }
      }
    }
  }

  onVisibleChanged: {
    if (visible) Qt.callLater(function() { keyCatcher.forceActiveFocus() })
  }
}
