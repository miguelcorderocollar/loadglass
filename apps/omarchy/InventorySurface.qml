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
  readonly property int listHeight: expanded
    ? Math.max(Style.space(320), height - Style.space(390))
    : Style.space(248)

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
      } else if (text === "v") {
        modelRoot.cycleFacet("status")
      } else if (text === "t") {
        modelRoot.cycleFacet("transport")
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
        spacing: Style.space(surface.expanded ? 18 : 10)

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
          width: parent.width
          modelRoot: surface.modelRoot
          foreground: surface.foreground
          background: surface.background
          fontFamily: surface.fontFamily
        }

        Text {
          text: "↑/↓ navigate · Enter refresh · / search · c/s/o/v/t facets · x clear · Esc close"
          color: surface.foreground
          opacity: 0.55
          font.family: surface.fontFamily
          font.pixelSize: Style.font.caption
          wrapMode: Text.WordWrap
          width: parent.width
        }
      }
    }
  }

  onVisibleChanged: {
    if (visible) Qt.callLater(function() { keyCatcher.forceActiveFocus() })
  }
}
