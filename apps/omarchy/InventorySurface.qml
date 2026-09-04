import QtQuick
import QtQuick.Controls
import qs.Commons
import qs.Ui

// Shared inventory surface used by both presentations. Keeping the browse,
// facet, and detail UI in one component prevents the centered window and the
// anchored popup from drifting apart as new inventory fields are added.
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

  function metricCount(kind) {
    return modelRoot.kindCount(kind)
  }

  function displayValue(value) {
    return value === undefined || value === null || String(value) === ""
      ? "—" : String(value)
  }

  function setSearch(value) {
    searchInput.text = String(value || "")
    searchInput.selectAll()
  }

  PanelKeyCatcher {
    id: keyCatcher
    anchors.fill: parent
    blocked: searchInput.activeFocus

    onMoveRequested: function(dx, dy) {
      if (dy !== 0) modelRoot.moveSelection(dy)
      else if (dx !== 0) modelRoot.cycleKind()
    }
    onActivateRequested: modelRoot.refresh()
    onCloseRequested: modelRoot.close()
    onDeleteRequested: modelRoot.clearFilters()
    onTextKey: function(text) {
      if (text === "/") {
        searchInput.forceActiveFocus()
        searchInput.selectAll()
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

        PanelHero {
          width: parent.width
          title: "Skills & MCP Visualizer"
          meta: modelRoot.statusText
          detail: modelRoot.snapshot ? modelRoot.totalCount(modelRoot.snapshot) + " records" : "—"
          foreground: surface.foreground
          fontFamily: surface.fontFamily
          iconComponent: Component {
            Text {
              text: "✦"
              color: surface.foreground
              font.family: surface.fontFamily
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
                foreground: surface.foreground
                fontFamily: surface.fontFamily
                fontSize: Style.font.bodySmall
                onClicked: modelRoot.cancelScan()
              }

              Button {
                text: modelRoot.scanning ? modelRoot.spinner + " Scanning" : "Refresh"
                bordered: true
                foreground: surface.foreground
                fontFamily: surface.fontFamily
                fontSize: Style.font.bodySmall
                onClicked: modelRoot.refresh()
              }
            }
          }
        }

        Row {
          visible: surface.expanded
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
              color: Qt.rgba(surface.foreground.r, surface.foreground.g, surface.foreground.b, 0.04)
              borderSpec: Border.flat(Qt.rgba(surface.foreground.r, surface.foreground.g, surface.foreground.b, 0.12), 1)
              radius: Style.cornerRadius

              Column {
                anchors.fill: parent
                anchors.margins: Style.space(10)
                spacing: Style.space(2)

                Text {
                  text: surface.metricCount(modelData.kind)
                  color: surface.foreground
                  font.family: surface.fontFamily
                  font.pixelSize: Style.font.title
                  font.bold: true
                }
                Text {
                  text: modelData.label
                  color: surface.foreground
                  opacity: 0.65
                  font.family: surface.fontFamily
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
            text: modelRoot.statusText
            color: surface.foreground
            opacity: modelRoot.lastError !== "" ? 1.0 : 0.72
            font.family: surface.fontFamily
            font.pixelSize: Style.font.caption
            elide: Text.ElideRight
            verticalAlignment: Text.AlignVCenter
          }

          Button {
            id: kindButton
            text: "Kind: " + modelRoot.kindFilter
            bordered: true
            foreground: surface.foreground
            fontFamily: surface.fontFamily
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
            foreground: surface.foreground
            fontFamily: surface.fontFamily
            fontSize: Style.font.caption
            onClicked: modelRoot.cycleFacet("client")
          }
          Button {
            text: "Scope: " + modelRoot.facetLabel("scope")
            bordered: true
            foreground: surface.foreground
            fontFamily: surface.fontFamily
            fontSize: Style.font.caption
            onClicked: modelRoot.cycleFacet("scope")
          }
          Button {
            text: "Origin: " + modelRoot.facetLabel("origin")
            bordered: true
            foreground: surface.foreground
            fontFamily: surface.fontFamily
            fontSize: Style.font.caption
            onClicked: modelRoot.cycleFacet("origin")
          }
          Button {
            text: "Status: " + modelRoot.facetLabel("status")
            bordered: true
            foreground: surface.foreground
            fontFamily: surface.fontFamily
            fontSize: Style.font.caption
            onClicked: modelRoot.cycleFacet("status")
          }
          Button {
            text: "Transport: " + modelRoot.facetLabel("transport")
            bordered: true
            foreground: surface.foreground
            fontFamily: surface.fontFamily
            fontSize: Style.font.caption
            onClicked: modelRoot.cycleFacet("transport")
          }
        }

        BorderSurface {
          width: parent.width
          implicitHeight: Style.space(38)
          color: surface.background
          borderSpec: Border.flat(surface.foreground, 1)
          radius: Style.cornerRadius

          Text {
            visible: searchInput.text === ""
            anchors.left: parent.left
            anchors.leftMargin: Style.space(10)
            anchors.verticalCenter: parent.verticalCenter
            text: "Search (/)"
            color: surface.foreground
            opacity: 0.5
            font.family: surface.fontFamily
            font.pixelSize: Style.font.bodySmall
          }

          TextInput {
            id: searchInput
            anchors.fill: parent
            anchors.leftMargin: Style.space(10)
            anchors.rightMargin: Style.space(10)
            verticalAlignment: TextInput.AlignVCenter
            color: surface.foreground
            font.family: surface.fontFamily
            font.pixelSize: Style.font.bodySmall
            clip: true
            onTextChanged: {
              modelRoot.searchText = text
              modelRoot.selectedIndex = 0
            }
            Keys.onEscapePressed: {
              modelRoot.clearSearch()
              keyCatcher.forceActiveFocus()
            }
          }
        }

        ListView {
          id: recordList
          width: parent.width
          height: surface.listHeight
          clip: true
          model: modelRoot.visibleRecords
          currentIndex: modelRoot.selectedIndex
          delegate: Rectangle {
            required property var modelData
            required property int index
            width: recordList.width
            height: Style.space(50)
            color: index === modelRoot.selectedIndex
              ? modelRoot.alpha(surface.foreground, 0.14) : "transparent"

            Column {
              anchors.fill: parent
              anchors.leftMargin: Style.space(8)
              anchors.rightMargin: Style.space(8)
              anchors.topMargin: Style.space(5)
              anchors.bottomMargin: Style.space(5)
              spacing: Style.space(2)

              Text {
                width: parent.width
                text: String(modelData.kind).toUpperCase() + "  ·  " + modelData.name
                color: surface.foreground
                font.family: surface.fontFamily
                font.pixelSize: Style.font.bodySmall
                font.bold: index === modelRoot.selectedIndex
                elide: Text.ElideRight
              }

              Text {
                width: parent.width
                text: [modelData.client, modelData.scope, modelData.status,
                  modelData.workspace].filter(function(value) {
                    return value !== undefined && String(value) !== ""
                  }).join("  ·  ")
                color: surface.foreground
                opacity: 0.68
                font.family: surface.fontFamily
                font.pixelSize: Style.font.caption
                elide: Text.ElideRight
              }
            }

            MouseArea {
              anchors.fill: parent
              onClicked: {
                modelRoot.selectedIndex = index
                keyCatcher.forceActiveFocus()
              }
            }
          }
        }

        BorderSurface {
          width: parent.width
          implicitHeight: detailColumn.implicitHeight + Style.space(20)
          color: surface.background
          borderSpec: Border.flat(surface.foreground, 1)
          radius: Style.cornerRadius

          Column {
            id: detailColumn
            anchors.left: parent.left
            anchors.right: parent.right
            anchors.top: parent.top
            anchors.margins: Style.space(12)
            spacing: Style.space(4)

            Text {
              text: modelRoot.selectedRecord ? modelRoot.selectedRecord.name : "No matching records"
              color: surface.foreground
              font.family: surface.fontFamily
              font.pixelSize: Style.font.subtitle
              font.bold: true
              elide: Text.ElideRight
            }

            Text {
              text: modelRoot.selectedRecord
                ? modelRoot.selectedRecord.kind.toUpperCase() + "  ·  " + displayValue(modelRoot.selectedRecord.status)
                : "Try another search or clear a facet"
              color: surface.foreground
              opacity: 0.75
              font.family: surface.fontFamily
              font.pixelSize: Style.font.caption
            }

            Text {
              visible: modelRoot.selectedRecord !== null
              text: modelRoot.selectedRecord
                ? [modelRoot.selectedRecord.client, modelRoot.selectedRecord.scope,
                  modelRoot.selectedRecord.origin].filter(function(value) {
                    return value !== undefined && String(value) !== ""
                  }).join("  ·  ") : ""
              color: surface.foreground
              opacity: 0.75
              font.family: surface.fontFamily
              font.pixelSize: Style.font.caption
              elide: Text.ElideRight
            }

            Text {
              visible: modelRoot.selectedRecord !== null
              text: modelRoot.selectedRecord ? modelRoot.selectedRecord.path : ""
              color: surface.foreground
              opacity: 0.65
              font.family: surface.fontFamily
              font.pixelSize: Style.font.caption
              elide: Text.ElideMiddle
            }

            Text {
              visible: modelRoot.selectedRecord !== null && modelRoot.selectedRecord.summary !== ""
              text: modelRoot.selectedRecord ? modelRoot.selectedRecord.summary : ""
              color: surface.foreground
              opacity: 0.85
              font.family: surface.fontFamily
              font.pixelSize: Style.font.bodySmall
              wrapMode: Text.WordWrap
              width: parent.width
            }
          }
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
