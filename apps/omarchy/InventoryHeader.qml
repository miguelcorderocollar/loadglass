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

  function facetValue(facet) {
    return String(modelRoot.facetLabel(facet) || "all")
  }

  function kindValue(value) {
    switch (String(value || "").toLowerCase()) {
    case "source": return "Source"
    case "skill": return "Skill"
    case "mcp": return "MCP server"
    case "plugin": return "Plugin"
    case "marketplace": return "Marketplace"
    case "diagnostic": return "Diagnostic"
    default: return String(value || "")
    }
  }

  function filterText(facet, label, allLabel) {
    var value = facetValue(facet)
    if (facet !== "kind" && value.toLowerCase() === "all") return "All " + allLabel
    return label + ": " + (facet === "kind" ? kindValue(value) : value)
  }

  function filterTooltip(facet, label, allLabel) {
    var value = facetValue(facet)
    var selection = facet !== "kind" && value.toLowerCase() === "all"
      ? "Showing all " + allLabel + "."
      : "Showing only " + label.toLowerCase() + ": "
        + (facet === "kind" ? kindValue(value) : value) + "."
    var help = modelRoot.facetHelp(facet)
    return selection + (help !== "" ? " " + help : "")
  }

  Component.onCompleted: searchInput.text = String(modelRoot.searchText || "")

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
      text: header.filterText("kind", "Type", "types")
      bordered: true
      foreground: header.foreground
      fontFamily: header.fontFamily
      fontSize: Style.font.caption
      tooltipText: header.filterTooltip("kind", "Type", "types")
      Accessible.name: "Filter by type"
      Accessible.description: header.filterTooltip("kind", "Type", "types")
      onClicked: modelRoot.cycleKind()
    }

    Button {
      text: modelRoot.evidenceModeLabel()
      bordered: true
      foreground: header.foreground
      fontFamily: header.fontFamily
      fontSize: Style.font.caption
      tooltipText: modelRoot.evidenceModeDescription()
      Accessible.name: "Evidence view: " + modelRoot.evidenceModeLabel()
      Accessible.description: modelRoot.evidenceModeDescription()
      onClicked: modelRoot.cycleEvidenceMode()
    }

    Button {
      text: header.filterText("client", "Client", "clients")
      bordered: true
      foreground: header.foreground
      fontFamily: header.fontFamily
      fontSize: Style.font.caption
      tooltipText: header.filterTooltip("client", "Client", "clients")
      Accessible.name: "Filter by client"
      Accessible.description: header.filterTooltip("client", "Client", "clients")
      onClicked: modelRoot.cycleFacet("client")
    }
    Button {
      text: header.filterText("scope", "Scope", "scopes")
      bordered: true
      foreground: header.foreground
      fontFamily: header.fontFamily
      fontSize: Style.font.caption
      tooltipText: header.filterTooltip("scope", "Scope", "scopes")
      Accessible.name: "Filter by scope"
      Accessible.description: header.filterTooltip("scope", "Scope", "scopes")
      onClicked: modelRoot.cycleFacet("scope")
    }

    Button {
      text: header.filterText("origin", "Origin", "origins")
      bordered: true
      foreground: header.foreground
      fontFamily: header.fontFamily
      fontSize: Style.font.caption
      tooltipText: header.filterTooltip("origin", "Origin", "origins")
      Accessible.name: "Filter by origin"
      Accessible.description: header.filterTooltip("origin", "Origin", "origins")
      onClicked: modelRoot.cycleFacet("origin")
    }

    Button {
      visible: modelRoot.activeFilterCount > 0 || modelRoot.searchText.trim() !== ""
        || modelRoot.evidenceModeOverride !== ""
      text: "Clear filters"
      bordered: true
      foreground: header.foreground
      fontFamily: header.fontFamily
      fontSize: Style.font.caption
      Accessible.name: "Clear filters"
      Accessible.description: "Reset search, filters, and the evidence view to defaults."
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
        modelRoot.touchBrowseState()
      }
      Keys.onEscapePressed: {
        modelRoot.clearSearch()
        if (header.keyCatcher) header.keyCatcher.forceActiveFocus()
      }
    }
  }
}
