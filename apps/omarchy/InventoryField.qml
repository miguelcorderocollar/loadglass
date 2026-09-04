import QtQuick
import qs.Commons

// A compact, consistently labeled evidence field for the selected record.
// Keeping this primitive separate makes the inspector easier to extend without
// reintroducing dense, unlabeled metadata lines.
Item {
  id: field

  required property string label
  required property string value
  required property color foreground
  required property string fontFamily
  property int labelWidth: Style.space(88)

  implicitHeight: visible ? Math.max(labelText.implicitHeight, valueText.implicitHeight) : 0
  height: implicitHeight

  Row {
    anchors.fill: parent
    spacing: Style.space(8)

    Text {
      id: labelText
      width: field.labelWidth
      text: field.label
      color: field.foreground
      opacity: 0.55
      font.family: field.fontFamily
      font.pixelSize: Style.font.caption
      elide: Text.ElideRight
    }

    Text {
      id: valueText
      width: Math.max(0, parent.width - labelText.width - parent.spacing)
      text: field.value
      color: field.foreground
      opacity: 0.82
      font.family: field.fontFamily
      font.pixelSize: Style.font.caption
      elide: Text.ElideMiddle
    }
  }
}
