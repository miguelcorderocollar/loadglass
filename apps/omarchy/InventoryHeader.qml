import QtQuick
import qs.Commons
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
      color: header.foreground
      opacity: chip.selected ? 0.10 : chipMouse.containsMouse ? 0.06 : 0
      Behavior on opacity { NumberAnimation { duration: Style.duration(120); easing.type: Easing.OutCubic } }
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
        text: String(chip.count)
        color: chip.selected ? Color.accent : header.foreground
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
      color: Color.accent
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
    Accessible.name: chip.label + (chip.count >= 0 ? ", " + chip.count : "")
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

      Text {
        textFormat: Text.PlainText
        text: "✦"
        color: Color.accent
        font.family: header.fontFamily
        font.pixelSize: Style.font.subtitle
        anchors.verticalCenter: parent.verticalCenter
      }

      Text {
        textFormat: Text.PlainText
        text: "Skills & MCP"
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
      anchors.right: refreshButton.left
      anchors.rightMargin: Style.space(8)
      anchors.verticalCenter: parent.verticalCenter
      height: Style.space(32)
      color: Qt.rgba(header.foreground.r, header.foreground.g, header.foreground.b, 0.04)
      borderSpec: Border.flat(searchInput.activeFocus
        ? Color.accent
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
        text: "Search names, descriptions, paths…   /"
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
        selectionColor: Util.alpha(Color.accent, 0.35)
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
      id: refreshButton
      anchors.right: parent.right
      anchors.verticalCenter: parent.verticalCenter
      text: modelRoot.scanning ? modelRoot.spinner + "  Cancel" : "Rescan"
      bordered: true
      foreground: header.foreground
      fontFamily: header.fontFamily
      fontSize: Style.font.caption
      tooltipText: modelRoot.scanning ? "Stop the running scan" : "Scan again (r)"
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
          visible: kindCount > 0 || modelData.id === "skill" || modelData.id === header.modelRoot.effectiveKindFilter
          label: modelData.label
          count: kindCount
          selected: header.modelRoot.effectiveKindFilter === modelData.id
          dim: modelData.id === "diagnostic" && kindCount === 0
          onActivated: header.modelRoot.setKind(modelData.id)
        }
      }
    }

    Row {
      id: ownerRow
      anchors.right: parent.right
      spacing: Style.space(2)
      visible: ["skill", "mcp", "plugin"].indexOf(header.modelRoot.effectiveKindFilter) >= 0

      Repeater {
        model: header.modelRoot.ownerTabs
        delegate: TabChip {
          required property var modelData
          readonly property int ownerCount: header.modelRoot.ownerCounts[modelData.id] || 0
          visible: ownerCount > 0 || modelData.id === "mine" || modelData.id === "all"
            || modelData.id === header.modelRoot.effectiveEvidenceMode
          label: modelData.label
          count: ownerCount
          selected: header.modelRoot.effectiveEvidenceMode === modelData.id
          dim: modelData.id === "inactive"
          onActivated: header.modelRoot.setOwner(modelData.id)
        }
      }
    }
  }

  // Active client/scope facets as removable chips, plus the effective-view
  // status when a client is chosen.
  Flow {
    width: parent.width
    spacing: Style.space(6)
    visible: header.modelRoot.clientFilter !== "" || header.modelRoot.scopeFilter !== ""

    Text {
      visible: header.modelRoot.effectiveActive
      height: implicitHeight + Style.space(8)
      verticalAlignment: Text.AlignVCenter
      textFormat: Text.PlainText
      text: header.modelRoot.effectiveRunning
        ? header.modelRoot.effectiveSpinner + "  Resolving what " + header.modelRoot.facetLabel("client") + " loads…"
        : header.modelRoot.effectiveError !== ""
          ? "! " + header.modelRoot.effectiveError
          : "What " + header.modelRoot.facetLabel("client") + " loads: "
            + header.modelRoot.effectiveLoadedCount + " loaded · disabled and shadowed copies are dimmed"
      color: header.modelRoot.effectiveError !== "" ? Color.urgent
        : header.modelRoot.effectiveRunning ? Color.accent : header.foreground
      opacity: header.modelRoot.effectiveError !== "" || header.modelRoot.effectiveRunning ? 1 : 0.6
      font.family: header.fontFamily
      font.pixelSize: Style.font.caption
    }

    Repeater {
      model: [
        { facet: "client", label: "Client", value: header.modelRoot.clientFilter },
        { facet: "scope", label: "Scope", value: header.modelRoot.scopeFilter }
      ]
      delegate: Button {
        required property var modelData
        visible: modelData.value !== ""
        text: modelData.label + ": " + header.modelRoot.facetLabel(modelData.facet) + "  ✕"
        bordered: true
        foreground: header.foreground
        fontFamily: header.fontFamily
        fontSize: Style.font.caption
        onClicked: {
          header.modelRoot[modelData.facet + "Filter"] = ""
          header.modelRoot.touchBrowseState()
        }
      }
    }
  }
}
