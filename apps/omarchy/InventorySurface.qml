import QtQuick
import qs.Commons
import qs.Commons as Commons
import qs.Ui
import "Keys.js" as KeyTable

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
  // With nothing to inspect, the empty state gets the whole width. The
  // first scan shows skeletons at the final layout instead.
  readonly property bool firstScan: modelRoot.scanning && modelRoot.records.length === 0
  readonly property bool inspecting: modelRoot.visibleRecords.length > 0 || firstScan

  function setSearch(value) {
    header.setSearch(value)
  }

  // Keyboard to the welcome while it is open, else the inventory.
  function focusKeys() {
    if (modelRoot.welcomeOpen) welcomeSheet.focusKeys()
    else keyCatcher.forceActiveFocus()
  }

  // The footer's keys, most useful first, only those that apply now. Read
  // from the same table as the key handler (Keys.js).
  readonly property var hintItems: {
    var m = surface.modelRoot
    var s = m.strings
    var record = m.selectedRecord
    var hasPath = !!record && String(record.path || "") !== ""
    var filtered = String(m.searchText || "") !== "" || m.clientFilter !== "" || m.scopeFilter !== ""
    var ids = []
    if (hasPath) ids.push("open")
    ids.push("move", "search", "kind")
    if (["skill", "mcp", "plugin"].indexOf(m.effectiveKindFilter) >= 0) ids.push("owner")
    if (record && m.menuItems(record).length > 0) ids.push("menu")
    if (m.pluginOf(record)) ids.push("plugin")
    ids.push("add", "rescan", "settings", "shortcuts")
    var items = ids.map(function(id) {
      var binding = KeyTable.byId(id)
      return { keys: binding.keys, label: s.t(binding.label) }
    })
    if (filtered) items.push({ keys: "esc", label: s.t("hint.clear") })
    else if (m.presentation !== "app") items.push({ keys: "esc", label: s.t("hint.close") })
    return items
  }

  function runAction(id) {
    var m = surface.modelRoot
    switch (id) {
    case "search":
      header.searchInput.forceActiveFocus()
      header.searchInput.selectAll()
      break
    case "rescan": m.refresh(); break
    case "kind": m.cycleKind(); break
    case "owner": m.cycleEvidenceMode(); break
    case "client": m.cycleFacet("client"); break
    case "scope": m.cycleFacet("scope"); break
    case "clearFilters": m.clearFilters(); break
    case "copy": m.copySelectedPath(); break
    case "open": m.openSelectedPath(); break
    case "terminal": m.openInTerminal(); break
    case "plugin": m.reveal(m.pluginOf(m.selectedRecord)); break
    case "add": m.openAddSheet(""); break
    case "settings": m.settingsSheetOpen = true; break
    case "shortcuts": m.shortcutsOpen = true; break
    case "menu": m.openActionsMenu(); break
    case "moveDown": m.moveSelection(1); break
    case "moveUp": m.moveSelection(-1); break
    }
  }

  PanelKeyCatcher {
    id: keyCatcher
    anchors.fill: parent
    blocked: header.searchInput.activeFocus || modelRoot.addSheetOpen || modelRoot.settingsSheetOpen
      || modelRoot.welcomeOpen || modelRoot.overlayOpen

    onMoveRequested: function(dx, dy) {
      if (dy !== 0) modelRoot.moveSelection(dy)
      else if (dx !== 0 && !modelRoot.pluginTreeKey(dx)) modelRoot.cycleKind(dx)
    }
    // Enter (and Space) act on the selected row: open its file, like e.
    onActivateRequested: modelRoot.activateSelected()
    onCloseRequested: modelRoot.dismiss()
    onTabRequested: function(direction) { modelRoot.cycleKind(direction) }
    onDeleteRequested: modelRoot.clearFilters()
    onTextKey: function(text) {
      // Tab arrives as text on some layouts; it cycles the kind like ←→.
      surface.runAction(text === "\t" ? "kind" : KeyTable.actionFor(text))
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

      InventoryUpdates {
        id: updatesBar
        anchors.top: header.bottom
        anchors.topMargin: visible ? Style.space(8) : 0
        anchors.left: parent.left
        anchors.right: parent.right
        modelRoot: surface.modelRoot
        foreground: surface.foreground
        fontFamily: surface.fontFamily
      }

      VersionNotice {
        id: versionBar
        anchors.top: updatesBar.bottom
        anchors.topMargin: visible ? Style.space(6) : 0
        anchors.left: parent.left
        anchors.right: parent.right
        modelRoot: surface.modelRoot
        foreground: surface.foreground
        fontFamily: surface.fontFamily
      }

      Item {
        id: body
        anchors.top: versionBar.bottom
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
          onMenuRequested: function(index, sceneX, sceneY) {
            var at = body.mapFromItem(null, sceneX, sceneY)
            surface.modelRoot.openActionsMenuAt(index, at.x, at.y)
          }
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
          keyCatcher: surface.keyCatcher
        }

        // The same ⋯ menu, opened by a right-click on a row, at the pointer
        // (kept inside the body).
        ActionsMenu {
          id: pointerMenu
          z: 40
          atPointer: true
          readonly property var at: surface.modelRoot.actionsMenuAt
          x: at ? Math.max(0, Math.min(at.x, body.width - width)) : 0
          y: at ? (at.y + height <= body.height ? at.y : Math.max(0, at.y - height)) : 0
          modelRoot: surface.modelRoot
          items: {
            surface.modelRoot.recordsRevision
            return surface.modelRoot.selectedRecord ? surface.modelRoot.menuItems(surface.modelRoot.selectedRecord) : []
          }
          foreground: surface.foreground
          background: surface.background
          fontFamily: surface.fontFamily
          keyCatcher: surface.keyCatcher
        }
      }

      Item {
        id: footer
        anchors.left: parent.left
        anchors.right: parent.right
        anchors.bottom: parent.bottom
        height: Math.max(statusText.implicitHeight, hints.visible ? hints.implicitHeight : 0)
        clip: true

        // Indeterminate progress line while a scan runs (a rescan keeps the
        // list on screen; this and the spinner show it is working).
        Item {
          id: progressTrack
          visible: surface.modelRoot.scanning
          anchors.left: parent.left
          anchors.right: parent.right
          anchors.top: parent.top
          height: Math.max(2, Style.space(2))
          clip: true
          Rectangle {
            id: progressBar
            width: progressTrack.width * 0.3
            height: parent.height
            radius: height / 2
            color: Commons.Color.accent
            opacity: 0.8
            NumberAnimation on x {
              running: progressTrack.visible && Style.duration(1200) > 0
              loops: Animation.Infinite
              from: -progressBar.width
              to: progressTrack.width
              duration: Style.duration(1200)
            }
          }
        }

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
          // The one key row; Settings > Keyboard turns it off.
          visible: surface.modelRoot.showKeyHints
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

    RemoveSheet {
      z: 15
      anchors.fill: parent
      modelRoot: surface.modelRoot
      foreground: surface.foreground
      background: surface.background
      fontFamily: surface.fontFamily
      iconForClient: list.clientIcon
      keyCatcher: keyCatcher
    }

    TogglesSheet {
      z: 15
      anchors.fill: parent
      modelRoot: surface.modelRoot
      foreground: surface.foreground
      background: surface.background
      fontFamily: surface.fontFamily
      iconForClient: list.clientIcon
      keyCatcher: keyCatcher
    }

    HowSheet {
      z: 15
      anchors.fill: parent
      modelRoot: surface.modelRoot
      foreground: surface.foreground
      background: surface.background
      fontFamily: surface.fontFamily
      keyCatcher: keyCatcher
    }

    ShortcutsSheet {
      z: 17
      anchors.fill: parent
      modelRoot: surface.modelRoot
      foreground: surface.foreground
      background: surface.background
      fontFamily: surface.fontFamily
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

    // Result of the last action; a spinner while a terminal is still open.
    ActionToast {
      z: 20
      anchors.right: parent.right
      anchors.rightMargin: surface.pad + Style.space(10)
      anchors.bottom: parent.bottom
      anchors.bottomMargin: surface.pad + Style.space(28)
      status: surface.modelRoot.actionStatus
      error: surface.modelRoot.actionStatusError
      running: surface.modelRoot.manageRunning || surface.modelRoot.pathActionRunning
      spinner: surface.modelRoot.actionSpinner
      foreground: surface.foreground
      background: surface.background
      fontFamily: surface.fontFamily
      maxWidth: parent.width - Style.space(24)
      maxTextWidth: Math.max(0, surface.width - Style.space(80))
    }
  }

  onVisibleChanged: {
    if (visible) Qt.callLater(function() { surface.focusKeys() })
  }
}
