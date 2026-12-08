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

  // A text tab with a count and an accent underline when selected.
  component TabChip: Item {
    id: chip
    property string label: ""
    property int count: -1
    property bool selected: false
    property bool dim: false
    signal activated()

    implicitWidth: chipRow.implicitWidth + Style.space(16)
    implicitHeight: chipRow.implicitHeight + Style.space(12)
    opacity: dim && !selected ? 0.45 : 1

    Rectangle {
      anchors.fill: parent
      radius: Style.cornerRadius
      color: chip.selected ? Style.selectedFillFor(header.foreground, Commons.Color.accent, Commons.Color.urgent)
        : chipMouse.containsMouse ? Style.hoverFillFor(header.foreground, Commons.Color.accent, Commons.Color.urgent)
        : "transparent"
      Behavior on color { ColorAnimation { duration: Style.duration(120); easing.type: Easing.OutCubic } }
    }

    Row {
      id: chipRow
      anchors.centerIn: parent
      spacing: Style.space(6)

      Text {
        textFormat: Text.PlainText
        text: chip.label
        color: header.foreground
        opacity: chip.selected ? 1 : 0.7
        font.family: header.fontFamily
        font.pixelSize: Style.font.bodySmall
        font.bold: chip.selected
      }

      Text {
        visible: chip.count >= 0
        textFormat: Text.PlainText
        text: Commons.I18n.formatNumber(chip.count)
        color: chip.selected ? Commons.Color.accent : header.foreground
        opacity: chip.selected ? 1 : 0.45
        font.family: header.fontFamily
        font.pixelSize: Style.font.caption
        anchors.verticalCenter: parent.verticalCenter
      }
    }

    Rectangle {
      anchors.left: parent.left
      anchors.right: parent.right
      anchors.bottom: parent.bottom
      anchors.leftMargin: Style.space(6)
      anchors.rightMargin: Style.space(6)
      height: Math.max(2, Style.space(2))
      radius: height / 2
      color: Commons.Color.accent
      visible: chip.selected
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

      Text {
        id: searchGlyph
        anchors.left: parent.left
        anchors.leftMargin: Style.space(10)
        anchors.verticalCenter: parent.verticalCenter
        textFormat: Text.PlainText
        text: "⌕"
        color: header.foreground
        opacity: 0.5
        font.family: header.fontFamily
        font.pixelSize: Style.font.body
      }

      Text {
        visible: searchInput.text === ""
        anchors.left: searchGlyph.right
        anchors.leftMargin: Style.space(8)
        anchors.verticalCenter: parent.verticalCenter
        textFormat: Text.PlainText
        text: header.modelRoot.strings.t("header.searchPlaceholder") + "   /"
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

      Text {
        id: clearSearch
        visible: searchInput.text !== ""
        anchors.right: parent.right
        anchors.rightMargin: Style.space(10)
        anchors.verticalCenter: parent.verticalCenter
        textFormat: Text.PlainText
        text: "✕"
        color: header.foreground
        opacity: clearMouse.containsMouse ? 0.9 : 0.5
        font.family: header.fontFamily
        font.pixelSize: Style.font.caption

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
      anchors.right: refreshButton.left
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

    Button {
      id: refreshButton
      anchors.right: settingsButton.left
      anchors.rightMargin: Style.space(6)
      anchors.verticalCenter: parent.verticalCenter
      text: modelRoot.scanning ? modelRoot.spinner + "  " + modelRoot.strings.t("header.cancel")
        : modelRoot.strings.t("header.rescan")
      bordered: true
      foreground: header.foreground
      fontFamily: header.fontFamily
      fontSize: Style.font.caption
      tooltipText: modelRoot.scanning ? modelRoot.strings.t("header.cancelTooltip")
        : modelRoot.strings.t("header.rescanTooltip") + " (r)"
      onClicked: modelRoot.scanning ? modelRoot.cancelScan() : modelRoot.refresh()
    }
  }

  // Kind tabs on the left, owner tabs on the right.
  Item {
    width: parent.width
    height: kindRow.implicitHeight

    Row {
      id: kindRow
      anchors.left: parent.left
      spacing: Style.space(2)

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
      anchors.right: parent.right
      spacing: Style.space(2)
      // Catalogs and issues have no owner; the row stays, inert.
      readonly property bool applies: ["skill", "mcp", "plugin"].indexOf(header.modelRoot.effectiveKindFilter) >= 0
      opacity: applies ? 1 : 0.3
      enabled: applies

      Repeater {
        model: header.modelRoot.ownerTabs
        delegate: TabChip {
          required property var modelData
          readonly property int ownerCount: header.modelRoot.ownerCounts[modelData.id] || 0
          // "Other" only exists when something has an unknown owner.
          visible: modelData.id !== "unknown" || ownerCount > 0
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
    // Labelled chips need roughly 120px each.
    readonly property bool labelled: clientRow.width >= clients.length * Style.space(132) + Style.space(120)
    readonly property var scopes: header.modelRoot.scopeChoices || []

    function setFacet(facet, value) {
      header.modelRoot[facet + "Filter"] = header.modelRoot[facet + "Filter"] === value ? "" : value
      header.modelRoot.selectedIndex = 0
      header.modelRoot.touchBrowseState()
    }

    Flow {
      id: clientRow
      anchors.left: parent.left
      anchors.right: scopeRow.visible ? scopeRow.left : parent.right
      anchors.rightMargin: Style.space(12)
      spacing: Style.space(4)

      TabChip {
        label: header.modelRoot.strings.t("filter.allClients")
        selected: header.modelRoot.clientFilter === ""
        onActivated: filterBar.setFacet("client", "")
      }

      Repeater {
        model: filterBar.clients
        delegate: Item {
          id: clientChip
          required property var modelData
          readonly property string clientId: String(modelData)
          readonly property bool selected: header.modelRoot.clientFilter === clientId
          readonly property string label: header.modelRoot.clientLabel(clientId)
          implicitWidth: clientChipRow.implicitWidth + Style.space(12)
          implicitHeight: Style.space(30)

          Rectangle {
            anchors.fill: parent
            radius: Style.cornerRadius
            color: clientChip.selected ? Style.selectedFillFor(header.foreground, Commons.Color.accent, Commons.Color.urgent)
              : clientMouse.containsMouse ? Style.hoverFillFor(header.foreground, Commons.Color.accent, Commons.Color.urgent)
              : "transparent"
            Behavior on color { ColorAnimation { duration: Style.duration(120); easing.type: Easing.OutCubic } }
          }

          Rectangle {
            anchors.fill: parent
            radius: Style.cornerRadius
            color: "transparent"
            border.width: 1
            border.color: Commons.Color.accent
            visible: clientChip.selected
          }

          Row {
            id: clientChipRow
            anchors.centerIn: parent
            spacing: Style.space(6)

            ClientLogoStack {
              anchors.verticalCenter: parent.verticalCenter
              strings: header.modelRoot.strings
              identities: [clientChip.clientId]
              iconForClient: header.iconForClient
              foreground: header.foreground
              fontFamily: header.fontFamily
              markSize: Style.space(18)
              opacity: clientChip.selected || clientMouse.containsMouse || header.modelRoot.clientFilter === "" ? 1 : 0.55
            }

            // Names next to logos when the row has room (two Claude
            // clients share a logo); only the selected one otherwise.
            Text {
              visible: clientChip.selected || filterBar.labelled
              anchors.verticalCenter: parent.verticalCenter
              textFormat: Text.PlainText
              text: clientChip.label + (clientChip.selected ? "  ✕" : "")
              color: header.foreground
              opacity: clientChip.selected ? 1 : 0.7
              font.family: header.fontFamily
              font.pixelSize: Style.font.caption
              font.bold: clientChip.selected
            }
          }

          MouseArea {
            id: clientMouse
            anchors.fill: parent
            hoverEnabled: true
            cursorShape: Qt.PointingHandCursor
            onClicked: filterBar.setFacet("client", clientChip.clientId)
          }

          PanelToolTip {
            visible: clientMouse.containsMouse && !clientChip.selected
            text: header.modelRoot.strings.t("filter.clientTooltip").arg(clientChip.label) + " (c)"
          }

          Accessible.role: Accessible.Button
          Accessible.name: header.modelRoot.strings.t("a11y.filterBy").arg(clientChip.label)
          Accessible.checkable: true
          Accessible.checked: clientChip.selected
        }
      }
    }

    Row {
      id: scopeRow
      anchors.right: parent.right
      anchors.top: parent.top
      spacing: Style.space(2)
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
