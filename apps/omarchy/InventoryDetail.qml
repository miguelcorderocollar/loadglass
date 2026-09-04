import QtQuick
import QtQuick.Controls
import qs.Commons
import qs.Ui

// Inspector for the currently selected redacted record.
Item {
  id: detail

  required property var modelRoot
  required property color foreground
  required property color background
  required property string fontFamily

  function displayValue(value) {
    return value === undefined || value === null || String(value) === ""
      ? "—" : String(value)
  }

  implicitHeight: detailSurface.implicitHeight

  BorderSurface {
    id: detailSurface
    anchors.fill: parent
    implicitHeight: detailColumn.implicitHeight + Style.space(20)
    color: detail.background
    borderSpec: Border.flat(detail.foreground, 1)
    radius: Style.cornerRadius

    Column {
      id: detailColumn
      anchors.left: parent.left
      anchors.right: parent.right
      anchors.top: parent.top
      anchors.margins: Style.space(12)
      spacing: Style.space(4)

      Text {
        text: detail.modelRoot.selectedRecord ? detail.modelRoot.selectedRecord.name : "No matching records"
        color: detail.foreground
        font.family: detail.fontFamily
        font.pixelSize: Style.font.subtitle
        font.bold: true
        elide: Text.ElideRight
      }

      Text {
        text: detail.modelRoot.selectedRecord
          ? "kind: " + detail.modelRoot.selectedRecord.kind.toUpperCase()
            + "  ·  status: " + detail.displayValue(detail.modelRoot.selectedRecord.status)
          : "Try another search or clear a facet"
        color: detail.foreground
        opacity: 0.75
        font.family: detail.fontFamily
        font.pixelSize: Style.font.caption
      }

      InventoryField {
        width: parent.width
        visible: detail.modelRoot.selectedRecord !== null
        label: "Client"
        value: detail.displayValue(detail.modelRoot.selectedRecord
          ? detail.modelRoot.selectedRecord.client : "")
        foreground: detail.foreground
        fontFamily: detail.fontFamily
      }

      InventoryField {
        width: parent.width
        visible: detail.modelRoot.selectedRecord !== null
        label: "Scope"
        value: detail.displayValue(detail.modelRoot.selectedRecord
          ? detail.modelRoot.selectedRecord.scope : "")
        foreground: detail.foreground
        fontFamily: detail.fontFamily
      }

      InventoryField {
        width: parent.width
        visible: detail.modelRoot.selectedRecord !== null
        label: "Origin"
        value: detail.displayValue(detail.modelRoot.selectedRecord
          ? detail.modelRoot.selectedRecord.origin : "")
        foreground: detail.foreground
        fontFamily: detail.fontFamily
      }

      InventoryField {
        width: parent.width
        visible: detail.modelRoot.selectedRecord !== null
        label: "Workspace"
        value: detail.displayValue(detail.modelRoot.selectedRecord
          ? detail.modelRoot.selectedRecord.workspace : "")
        foreground: detail.foreground
        fontFamily: detail.fontFamily
      }

      InventoryField {
        width: parent.width
        visible: detail.modelRoot.selectedRecord !== null
        label: "Transport"
        value: detail.displayValue(detail.modelRoot.selectedRecord
          ? detail.modelRoot.selectedRecord.transport : "")
        foreground: detail.foreground
        fontFamily: detail.fontFamily
      }

      InventoryField {
        width: parent.width
        visible: detail.modelRoot.selectedRecord !== null
        label: "Path"
        value: detail.displayValue(detail.modelRoot.selectedRecord
          ? detail.modelRoot.selectedRecord.path : "")
        foreground: detail.foreground
        fontFamily: detail.fontFamily
      }

      Row {
        id: actionRow
        visible: detail.modelRoot.selectedRecord !== null
        width: parent.width
        height: Style.space(32)
        spacing: Style.space(6)

        Text {
          text: "Actions"
          color: detail.foreground
          opacity: 0.55
          font.family: detail.fontFamily
          font.pixelSize: Style.font.caption
          anchors.verticalCenter: parent.verticalCenter
        }

        Button {
          id: copyPathButton
          height: parent.height
          text: "Copy path"
          enabled: detail.modelRoot.selectedRecord !== null
            && detail.displayValue(detail.modelRoot.selectedRecord.path) !== "—"
          focusable: true
          bordered: true
          foreground: detail.foreground
          fontFamily: detail.fontFamily
          fontSize: Style.font.caption
          tooltipText: "Copy the selected source path"
          onClicked: detail.modelRoot.copySelectedPath()
        }

        Button {
          id: openPathButton
          height: parent.height
          text: "Open path"
          enabled: detail.modelRoot.selectedRecord !== null
            && detail.displayValue(detail.modelRoot.selectedRecord.path) !== "—"
          focusable: true
          bordered: true
          foreground: detail.foreground
          fontFamily: detail.fontFamily
          fontSize: Style.font.caption
          tooltipText: "Open the selected source path"
          onClicked: detail.modelRoot.openSelectedPath()
        }
      }

      Text {
        visible: detail.modelRoot.actionStatus !== ""
        text: detail.modelRoot.actionStatus
        color: detail.foreground
        opacity: 0.78
        font.family: detail.fontFamily
        font.pixelSize: Style.font.caption
      }

      Text {
        visible: detail.modelRoot.selectedRecord !== null && detail.modelRoot.selectedRecord.summary !== ""
        text: detail.modelRoot.selectedRecord ? detail.modelRoot.selectedRecord.summary : ""
        color: detail.foreground
        opacity: 0.85
        font.family: detail.fontFamily
        font.pixelSize: Style.font.bodySmall
        wrapMode: Text.WordWrap
        width: parent.width
      }
    }
  }
}
