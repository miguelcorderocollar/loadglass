import QtQuick
import qs.Commons
import qs.Commons as Commons
import qs.Ui

// Shared browse surface for the popup and centered window presentations:
// header (search, kind and owner tabs), a list/inspector split, and a status
// footer that always shows scan motion and the relevant key hints.
Item {
  id: surface

  required property var modelRoot
  property bool expanded: false
  property alias keyCatcher: keyCatcher

  readonly property color foreground: modelRoot.contentForeground
  readonly property color background: modelRoot.contentBackground
  readonly property string fontFamily: modelRoot.contentFontFamily
  readonly property int pad: expanded ? Style.space(22) : Style.space(4)
  // Side-by-side list and inspector when there is room; stacked otherwise.
  readonly property bool split: width >= Style.space(700)
  // With nothing to inspect, the empty state gets the whole width.
  readonly property bool inspecting: modelRoot.visibleRecords.length > 0

  function setSearch(value) {
    header.setSearch(value)
  }

  // Keyboard to the welcome while it is open, else the inventory.
  function focusKeys() {
    if (modelRoot.welcomeOpen) welcomeSheet.focusKeys()
    else keyCatcher.forceActiveFocus()
  }

  // The footer's keys, most useful first, only those that apply now.
  readonly property var hintItems: {
    var m = surface.modelRoot
    var s = m.strings
    var record = m.selectedRecord
    var hasPath = !!record && String(record.path || "") !== ""
    var filtered = String(m.searchText || "") !== "" || m.clientFilter !== "" || m.scopeFilter !== ""
    var items = []
    if (hasPath) items.push({ keys: "↵", label: s.t("hint.open") })
    items.push({ keys: "↑↓", label: s.t("hint.move") })
    items.push({ keys: "/", label: s.t("hint.search") })
    items.push({ keys: "←→", label: s.t("hint.kind") })
    if (["skill", "mcp", "plugin"].indexOf(m.effectiveKindFilter) >= 0) items.push({ keys: "o", label: s.t("hint.owner") })
    if (hasPath) {
      items.push({ keys: "y", label: s.t("hint.copy") })
      items.push({ keys: "t", label: s.t("hint.terminal") })
    }
    if (m.pluginOf(record)) items.push({ keys: "p", label: s.t("hint.plugin") })
    items.push({ keys: "a", label: s.t("hint.add") })
    items.push({ keys: "r", label: s.t("hint.rescan") })
    items.push({ keys: ",", label: s.t("hint.settings") })
    if (filtered) items.push({ keys: "esc", label: s.t("hint.clear") })
    else if (m.presentation !== "app") items.push({ keys: "esc", label: s.t("hint.close") })
    return items
  }

  PanelKeyCatcher {
    id: keyCatcher
    anchors.fill: parent
    blocked: header.searchInput.activeFocus || modelRoot.addSheetOpen || modelRoot.settingsSheetOpen
      || modelRoot.welcomeOpen

    onMoveRequested: function(dx, dy) {
      if (dy !== 0) modelRoot.moveSelection(dy)
      else if (dx !== 0) modelRoot.cycleKind(dx)
    }
    // Enter (and Space) act on the selected row: open its file, like e.
    onActivateRequested: modelRoot.activateSelected()
    onCloseRequested: modelRoot.dismiss()
    onTabRequested: function(direction) { modelRoot.cycleKind(direction) }
    onDeleteRequested: modelRoot.clearFilters()
    onTextKey: function(text) {
      if (text === "/") {
        header.searchInput.forceActiveFocus()
        header.searchInput.selectAll()
      } else if (text === "r" || text === "R") {
        modelRoot.refresh()
      } else if (text === "f" || text === "F" || text === "\t") {
        modelRoot.cycleKind()
      } else if (text === "o" || text === "O" || text === "i" || text === "I") {
        modelRoot.cycleEvidenceMode()
      } else if (text === "c") {
        modelRoot.cycleFacet("client")
      } else if (text === "s") {
        modelRoot.cycleFacet("scope")
      } else if (text === "x" || text === "X") {
        modelRoot.clearFilters()
      } else if (text === "y" || text === "Y") {
        modelRoot.copySelectedPath()
      } else if (text === "e" || text === "E") {
        modelRoot.openSelectedPath()
      } else if (text === "t" || text === "T") {
        modelRoot.openInTerminal()
      } else if (text === "p" || text === "P") {
        modelRoot.reveal(modelRoot.pluginOf(modelRoot.selectedRecord))
      } else if (text === "a" || text === "A") {
        modelRoot.openAddSheet("")
      } else if (text === ",") {
        modelRoot.settingsSheetOpen = true
      } else if (text === "j") {
        modelRoot.moveSelection(1)
      } else if (text === "k") {
        modelRoot.moveSelection(-1)
      }
    }

    Item {
      anchors.fill: parent
      anchors.margins: surface.pad

      InventoryHeader {
        id: header
        anchors.top: parent.top
        anchors.left: parent.left
        anchors.right: parent.right
        modelRoot: surface.modelRoot
        foreground: surface.foreground
        background: surface.background
        fontFamily: surface.fontFamily
        expanded: surface.expanded
        keyCatcher: surface.keyCatcher
        iconForClient: list.clientIcon
      }

      Item {
        id: body
        anchors.top: header.bottom
        anchors.topMargin: Style.space(10)
        anchors.left: parent.left
        anchors.right: parent.right
        anchors.bottom: footer.top
        anchors.bottomMargin: Style.space(8)

        InventoryList {
          id: list
          x: 0
          y: 0
          width: surface.split && surface.inspecting ? Math.round(body.width * 0.48) : body.width
          height: surface.split || !surface.inspecting ? body.height : Math.round(body.height * 0.5)
          modelRoot: surface.modelRoot
          foreground: surface.foreground
          fontFamily: surface.fontFamily
          keyCatcher: surface.keyCatcher
        }

        Rectangle {
          id: divider
          visible: surface.split && surface.inspecting
          x: list.width + Style.space(10)
          width: 1
          height: body.height
          color: surface.foreground
          opacity: 0.12
        }

        InventoryDetail {
          id: detail
          visible: surface.inspecting
          x: surface.split ? divider.x + Style.space(14) : 0
          y: surface.split ? 0 : list.height + Style.space(10)
          width: surface.split ? body.width - x : body.width
          height: surface.split ? body.height : body.height - y
          modelRoot: surface.modelRoot
          foreground: surface.foreground
          background: surface.background
          fontFamily: surface.fontFamily
          iconForClient: list.clientIcon
        }
      }

      Item {
        id: footer
        anchors.left: parent.left
        anchors.right: parent.right
        anchors.bottom: parent.bottom
        height: Math.max(statusText.implicitHeight, hints.implicitHeight)
        clip: true

        Row {
          id: statusRow
          anchors.left: parent.left
          anchors.verticalCenter: parent.verticalCenter
          spacing: Style.space(6)

          Text {
            visible: surface.modelRoot.scanning
            textFormat: Text.PlainText
            text: surface.modelRoot.spinner
            color: Commons.Color.accent
            font.family: surface.fontFamily
            font.pixelSize: Style.font.caption
          }

          Text {
            id: statusText
            textFormat: Text.PlainText
            text: surface.modelRoot.footerStatus
            color: surface.modelRoot.lastError !== "" ? Commons.Color.urgent : surface.foreground
            opacity: surface.modelRoot.lastError !== "" ? 1 : 0.6
            font.family: surface.fontFamily
            font.pixelSize: Style.font.caption
            elide: Text.ElideRight
            width: Math.min(implicitWidth, footer.width * 0.5)
          }
        }

        // Keycap legend: only the keys that apply right now, most useful
        // first. When the footer is narrow the tail is dropped (with an
        // ellipsis) rather than squeezing every pill.
        Row {
          id: hints
          anchors.right: parent.right
          anchors.verticalCenter: parent.verticalCenter
          spacing: Style.space(12)

          property var widths: []
          property int widthsRevision: 0
          readonly property real available: footer.width - statusRow.width - Style.space(24)
          readonly property int fitCount: {
            hints.widthsRevision
            var used = 0
            var count = 0
            var list = surface.hintItems
            var more = moreHints.implicitWidth + hints.spacing
            for (var i = 0; i < list.length; i++) {
              var add = (hints.widths[i] || 0) + (count > 0 ? hints.spacing : 0)
              // Keep room for the ellipsis unless this is the last pill.
              var reserve = i < list.length - 1 ? more : 0
              if (used + add + reserve > hints.available) break
              used += add
              count++
            }
            return count
          }

          Repeater {
            model: surface.hintItems
            delegate: KeyCap {
              required property var modelData
              required property int index
              keys: modelData.keys
              label: modelData.label
              foreground: surface.foreground
              fontFamily: surface.fontFamily
              visible: index < hints.fitCount
              function report() {
                var next = hints.widths.slice()
                next[index] = implicitWidth
                hints.widths = next
                hints.widthsRevision++
              }
              onImplicitWidthChanged: report()
              Component.onCompleted: report()
            }
          }

          Text {
            id: moreHints
            visible: hints.fitCount < surface.hintItems.length && hints.fitCount > 0
            anchors.verticalCenter: parent.verticalCenter
            textFormat: Text.PlainText
            text: "…"
            color: surface.foreground
            opacity: 0.45
            font.family: surface.fontFamily
            font.pixelSize: Style.font.caption
          }
        }
      }
    }

    AddSheet {
      id: addSheet
      z: 15
      anchors.fill: parent
      modelRoot: surface.modelRoot
      foreground: surface.foreground
      background: surface.background
      fontFamily: surface.fontFamily
      iconForClient: list.clientIcon
      keyCatcher: keyCatcher
    }

    SettingsSheet {
      z: 15
      anchors.fill: parent
      modelRoot: surface.modelRoot
      iconForClient: list.clientIcon
      foreground: surface.foreground
      background: surface.background
      fontFamily: surface.fontFamily
      keyCatcher: keyCatcher
    }

    WelcomeSheet {
      id: welcomeSheet
      z: 16
      anchors.fill: parent
      modelRoot: surface.modelRoot
      foreground: surface.foreground
      background: surface.background
      fontFamily: surface.fontFamily
      iconForClient: list.clientIcon
      keyCatcher: keyCatcher
    }

    BorderSurface {
      id: actionToast
      z: 20
      anchors.right: parent.right
      anchors.rightMargin: surface.pad + Style.space(10)
      anchors.bottom: parent.bottom
      anchors.bottomMargin: surface.pad + Style.space(28)
      visible: surface.modelRoot.actionStatus !== ""
      width: Math.min(parent.width - Style.space(24), toastRow.implicitWidth + Style.space(24))
      height: toastRow.implicitHeight + Style.space(12)
      radius: Style.cornerRadius
      property color toneColor: surface.modelRoot.actionStatusError
        ? Commons.Color.urgent
        : Commons.Color.flatColor("green", "#6fba7a")
      color: Qt.rgba(surface.background.r, surface.background.g, surface.background.b, 0.96)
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
          font.pixelSize: Style.font.caption
          font.bold: true
        }

        Text {
          textFormat: Text.PlainText
          text: surface.modelRoot.actionStatus
          color: surface.foreground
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
    if (visible) Qt.callLater(function() { surface.focusKeys() })
  }
}
