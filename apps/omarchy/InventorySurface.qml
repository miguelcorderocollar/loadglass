import QtQuick
import qs.Commons
import qs.Commons as Commons
import qs.Ui
import "Keys.js" as KeyTable

// Shared browse surface for the popup and the window: header (search, kind
// and owner tabs), then the list and one pane beside it: the inspector, a
// plugin entry in the side slot, or the skill reader. Popup and narrow
// widths show one pane at a time. Scan progress, scan errors and action
// results are toasts in the bottom-right corner.
Item {
  id: surface

  required property var modelRoot
  property bool expanded: false
  property alias keyCatcher: keyCatcher

  readonly property color foreground: modelRoot.contentForeground
  readonly property color background: modelRoot.contentBackground
  readonly property string fontFamily: modelRoot.contentFontFamily
  readonly property int pad: expanded ? Style.space(22) : Style.space(4)
  // One pane at a time in the popup and in a narrow window; the default
  // 1100 px window shows the list and one pane beside it.
  readonly property bool onePane: !expanded || width < Style.space(860)
  // With nothing to inspect, the empty state gets the whole width. The
  // first scan shows skeletons at the final layout instead.
  readonly property bool firstScan: modelRoot.scanning && modelRoot.records.length === 0
  readonly property bool inspecting: modelRoot.visibleRecords.length > 0 || firstScan
  // What the pane beside the list shows.
  readonly property string paneKind: modelRoot.readerOpen ? "reader" : modelRoot.sideOpen ? "side" : "detail"
  // One pane: the list until something is opened.
  readonly property bool listShown: !onePane || (!modelRoot.readerOpen && !modelRoot.sideOpen && !modelRoot.detailOpen)
  readonly property bool paneShown: inspecting && (!onePane || !listShown)
  // Enter arrives as returnRequested then activateRequested; Space only
  // as the second.
  property bool enterPressed: false

  function setSearch(value) {
    header.setSearch(value)
  }

  // Keyboard to the welcome while it is open, else the inventory.
  function focusKeys() {
    if (modelRoot.welcomeOpen) welcomeSheet.focusKeys()
    else keyCatcher.forceActiveFocus()
  }

  // The key row's keys, most useful first, only those that apply now. Read
  // from the same table as the key handler (Keys.js).
  readonly property var hintItems: {
    var m = surface.modelRoot
    var s = m.strings
    var record = m.selectedRecord
    var ids = []
    if (m.readerOpen) {
      ids.push("prevFile", "nextFile")
      if (m.reader.file && m.reader.file.kind === "markdown") ids.push("source")
      ids.push("move", "shortcuts")
    } else {
      var hasPath = !!record && String(record.path || "") !== ""
      if (m.canRead(record)) ids.push("read")
      if (hasPath) ids.push("open")
      ids.push("move", "search", "kind")
      if (["skill", "mcp", "plugin"].indexOf(m.effectiveKindFilter) >= 0) ids.push("owner")
      if (record && m.menuItems(record).length > 0) ids.push("menu")
      if (m.pluginOf(record)) ids.push("plugin")
      ids.push("add", "rescan", "settings", "shortcuts")
    }
    var items = ids.map(function(id) {
      var binding = KeyTable.byId(id)
      return { keys: binding.keys, label: s.t(binding.label) }
    })
    var filtered = String(m.searchText || "") !== "" || m.clientFilter !== "" || m.scopeFilter !== ""
    if (m.readerOpen || m.sideOpen || m.contentsIndex >= 0 || (m.onePane && m.detailOpen))
      items.push({ keys: "esc", label: s.t("hint.back") })
    else if (filtered) items.push({ keys: "esc", label: s.t("hint.clear") })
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
    case "moveDown": surface.move(1); break
    case "moveUp": surface.move(-1); break
    case "prevFile": if (m.readerOpen) reader.stepFile(-1); break
    case "nextFile": if (m.readerOpen) reader.stepFile(1); break
    case "source": if (m.readerOpen) reader.toggleSource(); break
    }
  }

  // ↑↓: the list (the reader follows it); with the reader alone on
  // screen, its text.
  function move(dy) {
    var m = surface.modelRoot
    if (m.readerOpen && surface.onePane) reader.scrollBy(dy)
    else m.moveSelection(dy)
  }

  PanelKeyCatcher {
    id: keyCatcher
    anchors.fill: parent
    blocked: header.searchInput.activeFocus || modelRoot.addSheetOpen || modelRoot.settingsSheetOpen
      || modelRoot.welcomeOpen || modelRoot.overlayOpen

    onMoveRequested: function(dx, dy) {
      if (dy !== 0) surface.move(dy)
      else if (dx !== 0) modelRoot.sideways(dx)
    }
    onReturnRequested: surface.enterPressed = true
    // Enter acts on the selected row; Space reads a skill.
    onActivateRequested: {
      var space = !surface.enterPressed
      surface.enterPressed = false
      modelRoot.activateSelected(space)
    }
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
        anchors.topMargin: Style.space(12)
        anchors.left: parent.left
        anchors.right: parent.right
        anchors.bottom: hints.visible ? hints.top : parent.bottom
        anchors.bottomMargin: hints.visible ? Style.space(8) : 0

        // Beside the reader the list narrows, as on the desktop.
        readonly property real listWidth: surface.onePane || !surface.inspecting ? body.width
          : Math.round(body.width * (surface.paneKind === "reader" ? 0.4 : 0.48))
        readonly property real paneX: surface.onePane ? 0 : body.listWidth + Style.space(24)

        InventoryList {
          id: list
          visible: surface.listShown
          x: 0
          y: 0
          width: body.listWidth
          height: body.height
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
          visible: !surface.onePane && surface.inspecting
          x: body.listWidth + Style.space(11)
          width: 1
          height: body.height
          color: surface.foreground
          opacity: 0.12
        }

        InventoryDetail {
          id: detail
          visible: surface.paneShown && surface.paneKind === "detail"
          x: body.paneX
          width: body.width - x
          height: body.height
          modelRoot: surface.modelRoot
          foreground: surface.foreground
          background: surface.background
          fontFamily: surface.fontFamily
          iconForClient: list.clientIcon
          keyCatcher: surface.keyCatcher
          // One pane: ✕ goes back to the list.
          closable: surface.onePane
          onCloseRequested: surface.modelRoot.detailOpen = false
        }

        // A plugin's skill or MCP server, in the inspector's place.
        InventoryDetail {
          id: side
          visible: surface.paneShown && surface.paneKind === "side"
          x: body.paneX
          width: body.width - x
          height: body.height
          side: true
          record: surface.modelRoot.sideRecord
          modelRoot: surface.modelRoot
          foreground: surface.foreground
          background: surface.background
          fontFamily: surface.fontFamily
          iconForClient: list.clientIcon
          keyCatcher: surface.keyCatcher
          closable: true
          onCloseRequested: surface.modelRoot.closeSide()
        }

        InventoryReader {
          id: reader
          visible: surface.paneShown && surface.paneKind === "reader"
          x: body.paneX
          width: body.width - x
          height: body.height
          modelRoot: surface.modelRoot
          foreground: surface.foreground
          background: surface.background
          fontFamily: surface.fontFamily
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

      // Opt-in key row (Settings > Keyboard): one quiet line of the keys
      // that apply now. When it is narrow the tail is dropped with an
      // ellipsis rather than squeezing every pill.
      Row {
        id: hints
        visible: surface.modelRoot.showKeyHints
        anchors.left: parent.left
        anchors.bottom: parent.bottom
        spacing: Style.space(12)
        opacity: 0.85

        property var widths: []
        property int widthsRevision: 0
        readonly property real available: parent.width - toastColumn.reserved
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

    // The bottom-right corner: scan progress, a failed rescan, and the
    // result of the last action, newest at the bottom.
    Column {
      id: toastColumn
      z: 20
      anchors.right: parent.right
      anchors.rightMargin: surface.pad
      anchors.bottom: parent.bottom
      anchors.bottomMargin: surface.pad
      spacing: Style.space(8)
      // Width the key row leaves free while a toast is up.
      readonly property real reserved: visibleChildren.length > 0 ? width + Style.space(16) : 0

      ScanToast {
        modelRoot: surface.modelRoot
        foreground: surface.foreground
        background: surface.background
        fontFamily: surface.fontFamily
        maxWidth: Math.min(Style.space(420), surface.width - Style.space(48))
      }

      ActionToast {
        status: surface.modelRoot.actionStatus
        error: surface.modelRoot.actionStatusError
        running: surface.modelRoot.manageRunning || surface.modelRoot.pathActionRunning
        spinner: surface.modelRoot.actionSpinner
        foreground: surface.foreground
        background: surface.background
        fontFamily: surface.fontFamily
        maxWidth: surface.width - Style.space(48)
        maxTextWidth: Math.max(0, surface.width - Style.space(96))
      }
    }
  }

  onVisibleChanged: {
    if (visible) Qt.callLater(function() { surface.focusKeys() })
  }
}
