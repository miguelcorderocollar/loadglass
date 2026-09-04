import QtQuick
import QtQuick.Controls
import qs.Commons
import qs.Ui

// Browse controls and scan status. The model/controller contract is kept
// deliberately small so this component can evolve without growing Panel.qml.
Column {
  id: header

  required property var modelRoot
  required property color foreground
  required property color background
  required property string fontFamily
  required property bool expanded
  property Item keyCatcher: null
  property alias searchInput: searchInput

  spacing: Style.space(expanded ? 18 : 10)

  function setSearch(value) {
    searchInput.text = String(value || "")
    searchInput.selectAll()
  }

  PanelHero {
    width: parent.width
    title: "Skills & MCP Visualizer"
    meta: modelRoot.statusText
    detail: modelRoot.snapshot ? modelRoot.totalCount(modelRoot.snapshot) + " records" : "—"
    foreground: header.foreground
    fontFamily: header.fontFamily
    iconComponent: Component {
      Text {
        text: "✦"
        color: header.foreground
        font.family: header.fontFamily
        font.pixelSize: Style.font.display
        font.bold: true
      }
    }
    trailingControl: Component {
      Row {
        spacing: Style.space(6)

        Button {
          visible: modelRoot.scanning
          text: "Cancel"
          bordered: true
          foreground: header.foreground
          fontFamily: header.fontFamily
          fontSize: Style.font.bodySmall
          onClicked: modelRoot.cancelScan()
        }

        Button {
          text: modelRoot.scanning ? modelRoot.spinner + " Scanning" : "Refresh"
          bordered: true
          foreground: header.foreground
          fontFamily: header.fontFamily
          fontSize: Style.font.bodySmall
          onClicked: modelRoot.refresh()
        }
      }
    }
  }

  Row {
    visible: header.expanded
    width: parent.width
    spacing: Style.space(8)

    Repeater {
      model: [
        { label: "Skills", kind: "skill" },
        { label: "MCP", kind: "mcp" },
        { label: "Plugins", kind: "plugin" },
        { label: "Clients", kind: "client" }
      ]

      delegate: BorderSurface {
        required property var modelData
        width: (parent.width - Style.space(24)) / 4
        implicitHeight: Style.space(64)
        color: Qt.rgba(header.foreground.r, header.foreground.g, header.foreground.b, 0.04)
        borderSpec: Border.flat(Qt.rgba(header.foreground.r, header.foreground.g, header.foreground.b, 0.12), 1)
        radius: Style.cornerRadius

        Column {
          anchors.fill: parent
          anchors.margins: Style.space(10)
          spacing: Style.space(2)

          Text {
            text: modelRoot.kindCount(modelData.kind)
            color: header.foreground
            font.family: header.fontFamily
            font.pixelSize: Style.font.title
            font.bold: true
          }
          Text {
            text: modelData.label
            color: header.foreground
            opacity: 0.65
            font.family: header.fontFamily
            font.pixelSize: Style.font.caption
          }
        }
      }
    }
  }

  Row {
    width: parent.width
    spacing: Style.space(8)

    Text {
      width: Math.max(0, parent.width - kindButton.implicitWidth - parent.spacing)
      text: modelRoot.statusText + "  ·  " + modelRoot.visibleRecords.length + " shown"
      color: header.foreground
      opacity: modelRoot.lastError !== "" ? 1.0 : 0.72
      font.family: header.fontFamily
      font.pixelSize: Style.font.caption
      elide: Text.ElideRight
      verticalAlignment: Text.AlignVCenter
    }

    Button {
      id: kindButton
      text: "Kind: " + modelRoot.kindFilter
      bordered: true
      foreground: header.foreground
      fontFamily: header.fontFamily
      fontSize: Style.font.caption
      onClicked: modelRoot.cycleKind()
    }
  }

  Flow {
    width: parent.width
    spacing: Style.space(6)

    Button {
      text: "Client: " + modelRoot.facetLabel("client")
      bordered: true
      foreground: header.foreground
      fontFamily: header.fontFamily
      fontSize: Style.font.caption
      onClicked: modelRoot.cycleFacet("client")
    }
    Button {
      text: "Scope: " + modelRoot.facetLabel("scope")
      bordered: true
      foreground: header.foreground
      fontFamily: header.fontFamily
      fontSize: Style.font.caption
      onClicked: modelRoot.cycleFacet("scope")
    }
    Button {
      text: "Origin: " + modelRoot.facetLabel("origin")
      bordered: true
      foreground: header.foreground
      fontFamily: header.fontFamily
      fontSize: Style.font.caption
      onClicked: modelRoot.cycleFacet("origin")
    }
    Button {
      text: "Status: " + modelRoot.facetLabel("status")
      bordered: true
      foreground: header.foreground
      fontFamily: header.fontFamily
      fontSize: Style.font.caption
      onClicked: modelRoot.cycleFacet("status")
    }
    Button {
      text: "Transport: " + modelRoot.facetLabel("transport")
      bordered: true
      foreground: header.foreground
      fontFamily: header.fontFamily
      fontSize: Style.font.caption
      onClicked: modelRoot.cycleFacet("transport")
    }

    Button {
      visible: modelRoot.activeFilterCount > 0 || modelRoot.searchText.trim() !== ""
      text: "Clear filters"
      bordered: true
      foreground: header.foreground
      fontFamily: header.fontFamily
      fontSize: Style.font.caption
      onClicked: modelRoot.clearFilters()
    }
  }

  BorderSurface {
    width: parent.width
    implicitHeight: Style.space(38)
    color: header.background
    borderSpec: Border.flat(header.foreground, 1)
    radius: Style.cornerRadius

    Text {
      visible: searchInput.text === ""
      anchors.left: parent.left
      anchors.leftMargin: Style.space(10)
      anchors.verticalCenter: parent.verticalCenter
      text: "Search (/)"
      color: header.foreground
      opacity: 0.5
      font.family: header.fontFamily
      font.pixelSize: Style.font.bodySmall
    }

    TextInput {
      id: searchInput
      anchors.fill: parent
      anchors.leftMargin: Style.space(10)
      anchors.rightMargin: Style.space(10)
      verticalAlignment: TextInput.AlignVCenter
      color: header.foreground
      font.family: header.fontFamily
      font.pixelSize: Style.font.bodySmall
      clip: true
      onTextChanged: {
        modelRoot.searchText = text
        modelRoot.selectedIndex = 0
      }
      Keys.onEscapePressed: {
        modelRoot.clearSearch()
        if (header.keyCatcher) header.keyCatcher.forceActiveFocus()
      }
    }
  }
}
