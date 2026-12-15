import QtQuick
import qs.Commons
import qs.Commons as Commons
import qs.Ui

// Search, kind tabs, and owner tabs. Tabs show live counts so the panel
// answers "how much did I install?" before any row is read.
Column {
  id: header

  required property var modelRoot
  required property color foreground
  required property color background
  required property string fontFamily
  required property bool expanded
  property Item keyCatcher: null
  // Logo URL for a client id; the list owns the table.
  property var iconForClient: function() { return "" }
  property alias searchInput: searchInput

  spacing: Style.space(10)

  function setSearch(value) {
    searchInput.text = String(value || "")
    searchInput.selectAll()
  }

  Component.onCompleted: searchInput.text = String(modelRoot.searchText || "")

  // Every tab, chip and filter has this height, so kind and owner tabs
  // share one centre line.
  readonly property int tabHeight: Style.space(28)

  // A text tab with a count. Selected: an accent-tinted pill, a strong
  // label and an accent count; hover only tints the others.
  component TabChip: Item {
    id: chip
    property string label: ""
    property int count: -1
    property bool selected: false
    property bool dim: false
    signal activated()

    implicitWidth: chipRow.implicitWidth + Style.space(20)
    implicitHeight: header.tabHeight
    opacity: dim && !selected ? 0.45 : 1

    Rectangle {
      anchors.fill: parent
      radius: height / 2
      color: chip.selected ? Qt.alpha(Commons.Color.accent, 0.16)
        : chipMouse.containsMouse ? Qt.alpha(header.foreground, 0.07)
        : "transparent"
      border.width: chip.selected ? 1 : 0
      border.color: Qt.alpha(Commons.Color.accent, 0.45)
      Behavior on color { ColorAnimation { duration: Style.duration(120); easing.type: Easing.OutCubic } }
    }

    // Label and count on one baseline, the pair centred in the pill.
    Item {
      anchors.centerIn: parent
      width: chipRow.implicitWidth
      height: labelText.implicitHeight

      Row {
        id: chipRow
        spacing: Style.space(6)

        Text {
          id: labelText
          textFormat: Text.PlainText
          text: chip.label
          color: header.foreground
          opacity: chip.selected ? 1 : 0.72
          font.family: header.fontFamily
          font.pixelSize: Style.font.bodySmall
          font.bold: chip.selected
        }

        Text {
          visible: chip.count >= 0
          y: labelText.baselineOffset - baselineOffset
          textFormat: Text.PlainText
          text: Commons.I18n.formatNumber(chip.count)
          color: chip.selected ? Commons.Color.accent : header.foreground
          opacity: chip.selected ? 1 : 0.45
          font.family: header.fontFamily
          font.pixelSize: Style.font.caption
          font.bold: chip.selected
        }
      }
    }

    MouseArea {
      id: chipMouse
      anchors.fill: parent
      hoverEnabled: true
      cursorShape: Qt.PointingHandCursor
      onClicked: chip.activated()
    }

    Accessible.role: Accessible.PageTab
    Accessible.name: chip.count >= 0
      ? header.modelRoot.strings.t("a11y.tabCount").arg(Commons.I18n.formatNumber(chip.count)).arg(chip.label)
      : chip.label
    Accessible.selected: chip.selected
  }

  // Title, search, and refresh share one row.
  Item {
    width: parent.width
    height: Style.space(36)

    Row {
      id: titleRow
      anchors.left: parent.left
      anchors.verticalCenter: parent.verticalCenter
      spacing: Style.space(8)

      // The Loadglass porthole, as on the bar: md-circle_half_full turned a
      // quarter left, a round window filled to the load line.
      Text {
        textFormat: Text.PlainText
        text: "\u{F1396}"
        rotation: -90
        color: Commons.Color.accent
        font.family: header.fontFamily
        font.pixelSize: Style.font.subtitle
        anchors.verticalCenter: parent.verticalCenter
      }

      Text {
        textFormat: Text.PlainText
        text: "Loadglass"
        color: header.foreground
        font.family: header.fontFamily
        font.pixelSize: Style.font.subtitle
        font.bold: true
        anchors.verticalCenter: parent.verticalCenter
      }
    }

    BorderSurface {
      id: searchBox
      anchors.left: titleRow.right
      anchors.leftMargin: Style.space(16)
      anchors.right: addButton.left
      anchors.rightMargin: Style.space(8)
      anchors.verticalCenter: parent.verticalCenter
      height: Style.space(32)
      color: Qt.rgba(header.foreground.r, header.foreground.g, header.foreground.b, 0.04)
      borderSpec: Border.flat(searchInput.activeFocus
        ? Commons.Color.accent
        : Qt.rgba(header.foreground.r, header.foreground.g, header.foreground.b, 0.22), 1)
      opacity: 1
      radius: Style.cornerRadius

      // md-magnify, centred on its ink.
      GlyphIcon {
        id: searchGlyph
        anchors.left: parent.left
        anchors.leftMargin: Style.space(10)
        anchors.verticalCenter: parent.verticalCenter
        glyph: "\u{F0349}"
        size: Style.space(14)
        color: header.foreground
        opacity: 0.5
        fontFamily: header.fontFamily
      }

      Text {
        visible: searchInput.text === ""
        anchors.left: searchGlyph.right
        anchors.leftMargin: Style.space(8)
        anchors.verticalCenter: parent.verticalCenter
        textFormat: Text.PlainText
        // The `/` key only while the key row is on.
        text: header.modelRoot.strings.t("header.searchPlaceholder") + (header.modelRoot.showKeyHints ? "   /" : "")
        color: header.foreground
        opacity: 0.4
        font.family: header.fontFamily
        font.pixelSize: Style.font.bodySmall
      }

      TextInput {
        id: searchInput
        anchors.left: searchGlyph.right
        anchors.leftMargin: Style.space(8)
        anchors.right: clearSearch.visible ? clearSearch.left : parent.right
        anchors.rightMargin: Style.space(8)
        anchors.top: parent.top
        anchors.bottom: parent.bottom
        verticalAlignment: TextInput.AlignVCenter
        color: header.foreground
        selectionColor: Util.alpha(Commons.Color.accent, 0.35)
        font.family: header.fontFamily
        font.pixelSize: Style.font.bodySmall
        clip: true
        onTextChanged: {
          modelRoot.searchText = text
          modelRoot.selectedIndex = 0
          modelRoot.touchBrowseState()
        }
        Keys.onEscapePressed: {
          if (text !== "") modelRoot.clearSearch()
          if (header.keyCatcher) header.keyCatcher.forceActiveFocus()
        }
        Keys.onReturnPressed: if (header.keyCatcher) header.keyCatcher.forceActiveFocus()
        Keys.onDownPressed: if (header.keyCatcher) header.keyCatcher.forceActiveFocus()
      }

      GlyphIcon {
        id: clearSearch
        visible: searchInput.text !== ""
        anchors.right: parent.right
        anchors.rightMargin: Style.space(10)
        anchors.verticalCenter: parent.verticalCenter
        glyph: "\u{F0156}"
        size: Style.space(11)
        color: header.foreground
        opacity: clearMouse.containsMouse ? 0.9 : 0.5
        fontFamily: header.fontFamily

        MouseArea {
          id: clearMouse
          anchors.fill: parent
          anchors.margins: -Style.space(6)
          hoverEnabled: true
          cursorShape: Qt.PointingHandCursor
          onClicked: modelRoot.clearSearch()
        }
      }
    }

    Button {
      id: addButton
      anchors.right: scanButton.left
      anchors.rightMargin: Style.space(6)
      anchors.verticalCenter: parent.verticalCenter
      text: "+ " + header.modelRoot.strings.t("header.add")
      bordered: true
      foreground: header.foreground
      fontFamily: header.fontFamily
      fontSize: Style.font.caption
      tooltipText: header.modelRoot.strings.t("header.addTooltip") + " (a)"
      onClicked: modelRoot.openAddSheet("")
    }

    Button {
      id: settingsButton
      anchors.right: parent.right
      anchors.verticalCenter: parent.verticalCenter
      // md-cog, a Nerd Font glyph like the bar's own icons.
      text: "\u{F0493}"
      bordered: true
      foreground: header.foreground
      fontFamily: header.fontFamily
      fontSize: Style.font.caption
      tooltipText: header.modelRoot.strings.t("settings.title") + " (,)"
      Accessible.name: header.modelRoot.strings.t("settings.title")
      onClicked: modelRoot.settingsSheetOpen = true
    }

    // The last scan, as a clock and its time. Hover: when, what is always
    // loaded, what the filtered agent loads, partial-scan issues. Click (or
    // r) rescans. Amber after a partial scan, red after a failure; while a
    // scan runs, the spinner (Cancel is in the scan toast and on Esc).
    BorderSurface {
      id: scanButton
      anchors.right: settingsButton.left
      anchors.rightMargin: Style.space(6)
      anchors.verticalCenter: parent.verticalCenter
      height: settingsButton.height
      width: scanRow.implicitWidth + Style.space(18)
      radius: Style.cornerRadius
      readonly property color tone: header.modelRoot.scanFailed ? Commons.Color.urgent
        : header.modelRoot.scanPartial ? Commons.Color.warning : header.foreground
      color: scanMouse.containsMouse && !header.modelRoot.scanning ? Qt.alpha(header.foreground, 0.08) : "transparent"
      borderSpec: Border.flat(Qt.alpha(header.foreground, 0.22), 1)

      Row {
        id: scanRow
        anchors.centerIn: parent
        spacing: Style.space(6)

        Item {
          anchors.verticalCenter: parent.verticalCenter
          width: Style.space(14)
          height: width
          Spinner {
            anchors.centerIn: parent
            visible: header.modelRoot.scanning
            size: Style.space(13)
            color: Commons.Color.accent
          }
          GlyphIcon {
            anchors.centerIn: parent
            visible: !header.modelRoot.scanning
            glyph: "\u{F0150}" // md-clock-outline
            size: Style.space(14)
            color: scanButton.tone
            opacity: scanButton.tone === header.foreground ? 0.75 : 1
            fontFamily: header.fontFamily
          }
        }
        Text {
          anchors.verticalCenter: parent.verticalCenter
          visible: text !== ""
          textFormat: Text.PlainText
          text: header.modelRoot.lastScanTime
          color: header.foreground
          opacity: 0.8
          font.family: header.fontFamily
          font.pixelSize: Style.font.caption
        }
      }

      MouseArea {
        id: scanMouse
        anchors.fill: parent
        hoverEnabled: true
        cursorShape: header.modelRoot.scanning ? Qt.ArrowCursor : Qt.PointingHandCursor
        onClicked: if (!header.modelRoot.scanning) header.modelRoot.refresh()
      }
      PanelToolTip {
        visible: scanMouse.containsMouse
        text: header.modelRoot.scanning ? header.modelRoot.strings.t("footer.scanning") : header.modelRoot.scanTooltip
      }
      Accessible.role: Accessible.Button
      Accessible.name: header.modelRoot.strings.t("header.rescan")
    }
  }

  // Kind tabs on the left, owner tabs on the right, in one row. When the
  // row is too narrow the owner group moves to its own line as a group,
  // left-aligned under the kinds.
  Item {
    id: tabsBar
    width: parent.width
    readonly property bool wraps: kindRow.implicitWidth + ownerRow.implicitWidth + Style.space(24) > width
    height: wraps ? kindRow.implicitHeight + Style.space(6) + ownerRow.implicitHeight : header.tabHeight

    Row {
      id: kindRow
      anchors.left: parent.left
      anchors.top: parent.top
      spacing: Style.space(4)

      Repeater {
        model: header.modelRoot.kindTabs
        delegate: TabChip {
          required property var modelData
          readonly property int kindCount: header.modelRoot.kindCounts[modelData.id] || 0
          // Every kind stays in place so clicks and ←→ never land on a
          // moved tab; empty ones are dimmed instead of hidden.
          label: modelData.label
          count: kindCount
          selected: header.modelRoot.effectiveKindFilter === modelData.id
          dim: kindCount === 0
          onActivated: header.modelRoot.setKind(modelData.id)
        }
      }
    }

    Row {
      id: ownerRow
      x: tabsBar.wraps ? 0 : tabsBar.width - implicitWidth
      y: tabsBar.wraps ? kindRow.implicitHeight + Style.space(6) : 0
      spacing: Style.space(4)
      // Catalogs and issues have no owner; the row stays, inert.
      readonly property bool applies: ["skill", "mcp", "plugin"].indexOf(header.modelRoot.effectiveKindFilter) >= 0
      opacity: applies ? 1 : 0.3
      enabled: applies

      Repeater {
        model: header.modelRoot.ownerTabs
        delegate: TabChip {
          required property var modelData
          readonly property int ownerCount: header.modelRoot.ownerCounts[modelData.id] || 0
          // "Account" and "Other" only exist when something is in them.
          visible: (modelData.id !== "unknown" && modelData.id !== "account") || ownerCount > 0
          label: modelData.label
          count: ownerCount
          selected: header.modelRoot.effectiveEvidenceMode === modelData.id
          dim: ownerCount === 0
          onActivated: header.modelRoot.setOwner(modelData.id)
        }
      }
    }
  }

  // Filters you can see: one chip per installed client (logo, name on the
  // selected one) and a scope toggle when records come from more than one
  // scope. Clients that are only "compatible" never appear here.
  Item {
    id: filterBar
    width: parent.width
    height: Math.max(clientRow.implicitHeight, scopeRow.implicitHeight)

    readonly property var clients: header.modelRoot.clientChoices || []
    readonly property var scopes: header.modelRoot.scopeChoices || []

    function setFacet(facet, value) {
      header.modelRoot[facet + "Filter"] = header.modelRoot[facet + "Filter"] === value ? "" : value
      header.modelRoot.selectedIndex = 0
      header.modelRoot.touchBrowseState()
    }

    // One fixed-height row that never wraps.
    Row {
      id: clientRow
      anchors.left: parent.left
      spacing: Style.space(4)
      width: Math.min(implicitWidth, filterBar.width - (scopeRow.visible ? scopeRow.width + Style.space(12) : 0))
      clip: true

      TabChip {
        anchors.verticalCenter: parent.verticalCenter
        label: header.modelRoot.strings.t("filter.allClients")
        selected: header.modelRoot.clientFilter === ""
        onActivated: filterBar.setFacet("client", "")
      }

      // Agents as icons only, names in tooltips. The selected one gets a
      // tinted circle; clicking it again clears.
      Repeater {
        model: filterBar.clients
        delegate: AgentIcon {
          required property var modelData
          anchors.verticalCenter: parent.verticalCenter
          clientId: String(modelData)
          iconForClient: header.iconForClient
          foreground: header.foreground
          fontFamily: header.fontFamily
          label: header.modelRoot.clientLabel(clientId)
          selected: header.modelRoot.clientFilter === clientId
          clickable: true
          opacity: selected || hovered || header.modelRoot.clientFilter === "" ? 1 : 0.55
          note: selected ? header.modelRoot.strings.t("filter.clearClient") : ""
          onClicked: filterBar.setFacet("client", clientId)
        }
      }
    }

    Row {
      id: scopeRow
      anchors.right: parent.right
      anchors.verticalCenter: parent.verticalCenter
      spacing: Style.space(4)
      visible: filterBar.scopes.length > 1 || header.modelRoot.scopeFilter !== ""

      TabChip {
        label: header.modelRoot.strings.t("filter.anyScope")
        selected: header.modelRoot.scopeFilter === ""
        onActivated: filterBar.setFacet("scope", "")
      }

      Repeater {
        model: filterBar.scopes
        delegate: TabChip {
          required property var modelData
          label: header.modelRoot.scopeLabel(String(modelData))
          selected: header.modelRoot.scopeFilter === String(modelData)
          onActivated: filterBar.setFacet("scope", String(modelData))
        }
      }
    }
  }

  // What the chosen client loads, resolved by the CLI, with motion while
  // it runs and the CLI's own error when it fails.
  Text {
    width: parent.width
    visible: header.modelRoot.effectiveActive
    wrapMode: Text.WordWrap
    textFormat: Text.PlainText
    text: header.modelRoot.effectiveRunning
      ? header.modelRoot.effectiveSpinner + "  "
        + header.modelRoot.strings.t("filter.resolving").arg(header.modelRoot.facetLabel("client"))
      : header.modelRoot.effectiveError !== ""
        ? "! " + header.modelRoot.effectiveError
        : header.modelRoot.strings.tn("filter.loads", header.modelRoot.effectiveLoadedCount)
          .arg(Commons.I18n.formatNumber(header.modelRoot.effectiveLoadedCount))
          .arg(header.modelRoot.facetLabel("client"))
    color: header.modelRoot.effectiveError !== "" ? Commons.Color.urgent
      : header.modelRoot.effectiveRunning ? Commons.Color.accent : header.foreground
    opacity: header.modelRoot.effectiveError !== "" || header.modelRoot.effectiveRunning ? 1 : 0.6
    font.family: header.fontFamily
    font.pixelSize: Style.font.caption
  }
}
