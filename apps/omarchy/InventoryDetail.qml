import QtQuick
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
          ? detail.modelRoot.selectedRecord.kind.toUpperCase() + "  ·  " + detail.displayValue(detail.modelRoot.selectedRecord.status)
          : "Try another search or clear a facet"
        color: detail.foreground
        opacity: 0.75
        font.family: detail.fontFamily
        font.pixelSize: Style.font.caption
      }

      Text {
        visible: detail.modelRoot.selectedRecord !== null
        text: detail.modelRoot.selectedRecord
          ? [detail.modelRoot.selectedRecord.client, detail.modelRoot.selectedRecord.scope,
            detail.modelRoot.selectedRecord.origin].filter(function(value) {
              return value !== undefined && String(value) !== ""
            }).join("  ·  ") : ""
        color: detail.foreground
        opacity: 0.75
        font.family: detail.fontFamily
        font.pixelSize: Style.font.caption
        elide: Text.ElideRight
      }

      Text {
        visible: detail.modelRoot.selectedRecord !== null
        text: detail.modelRoot.selectedRecord ? detail.modelRoot.selectedRecord.path : ""
        color: detail.foreground
        opacity: 0.65
        font.family: detail.fontFamily
        font.pixelSize: Style.font.caption
        elide: Text.ElideMiddle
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
