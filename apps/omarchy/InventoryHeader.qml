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

  Flow {
    width: parent.width
    spacing: Style.space(6)

    Button {
      id: kindButton
      text: "Kind: " + modelRoot.kindFilter
      bordered: true
      foreground: header.foreground
      fontFamily: header.fontFamily
      fontSize: Style.font.caption
      onClicked: modelRoot.cycleKind()
    }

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
      tooltipText: modelRoot.facetHelp("status")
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
