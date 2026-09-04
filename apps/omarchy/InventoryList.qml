import QtQuick
import qs.Commons

// Keyboard/mouse-selectable inventory rows. Keeping the delegate isolated
// prevents selection styling regressions from affecting the detail surface.
Item {
  id: inventoryList

  required property var modelRoot
  required property color foreground
  required property string fontFamily
  property Item keyCatcher: null

  ListView {
    id: recordList
    anchors.fill: parent
    clip: true
    model: inventoryList.modelRoot.visibleRecords
    currentIndex: inventoryList.modelRoot.selectedIndex
    onCurrentIndexChanged: {
      if (currentIndex >= 0 && currentIndex < count)
        positionViewAtIndex(currentIndex, ListView.Contain)
    }

    delegate: Rectangle {
      required property var modelData
      required property int index
      width: recordList.width
      height: Style.space(50)
      // Use the shell's resolved state color. A broken binding on this
      // Rectangle previously fell back to QML's opaque white default.
      color: index === inventoryList.modelRoot.selectedIndex
        ? Style.selectedFillFor(inventoryList.foreground, Color.accent)
        : "transparent"

      Rectangle {
        visible: index === inventoryList.modelRoot.selectedIndex
        width: Style.space(3)
        anchors.left: parent.left
        anchors.top: parent.top
        anchors.bottom: parent.bottom
        color: Color.accent
      }

      Column {
        anchors.fill: parent
        anchors.leftMargin: Style.space(12)
        anchors.rightMargin: Style.space(8)
        anchors.topMargin: Style.space(5)
        anchors.bottomMargin: Style.space(5)
        spacing: Style.space(2)

        Text {
          width: parent.width
          text: String(modelData.kind).toUpperCase() + "  ·  " + modelData.name
          color: inventoryList.foreground
          font.family: inventoryList.fontFamily
          font.pixelSize: Style.font.bodySmall
          font.bold: index === inventoryList.modelRoot.selectedIndex
          elide: Text.ElideRight
        }

        Text {
          width: parent.width
          text: [modelData.client, modelData.scope, modelData.status,
            modelData.workspace].filter(function(value) {
              return value !== undefined && String(value) !== ""
            }).join("  ·  ")
          color: inventoryList.foreground
          opacity: 0.68
          font.family: inventoryList.fontFamily
          font.pixelSize: Style.font.caption
          elide: Text.ElideRight
        }
      }

      MouseArea {
        anchors.fill: parent
        onClicked: {
          inventoryList.modelRoot.selectedIndex = index
          if (inventoryList.keyCatcher) inventoryList.keyCatcher.forceActiveFocus()
        }
      }
    }
  }
}
