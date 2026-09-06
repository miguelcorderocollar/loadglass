import QtQuick
import QtQuick.Layouts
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
  property bool multiline: false
  // Preferred width keeps values aligned across the inspector. The layout
  // falls back to a stacked presentation when the label and value cannot both
  // retain a useful amount of space.
  property int labelWidth: Style.space(88)
  readonly property int fieldGap: Style.space(8)
  readonly property int minimumValueWidth: Style.space(64)
  readonly property bool stacked: width > 0
    && width < Math.max(field.labelWidth, labelText.implicitWidth)
      + field.fieldGap + field.minimumValueWidth

  implicitHeight: visible ? fieldLayout.implicitHeight : 0
  height: implicitHeight

  GridLayout {
    id: fieldLayout
    width: field.width
    columns: field.stacked ? 1 : 2
    columnSpacing: field.fieldGap
    rowSpacing: Style.space(2)

    Text {
      id: labelText
      Layout.column: 0
      Layout.row: 0
      Layout.fillWidth: field.stacked
      Layout.minimumWidth: 0
      Layout.preferredWidth: field.stacked
        ? field.width
        : Math.max(field.labelWidth, labelText.implicitWidth)
      Layout.maximumWidth: field.stacked
        ? field.width
        : Math.max(field.labelWidth, labelText.implicitWidth)
      text: field.label
      color: field.foreground
      opacity: 0.55
      font.family: field.fontFamily
      font.pixelSize: Style.font.caption
      textFormat: Text.PlainText
      elide: Text.ElideRight
      Accessible.name: field.label
    }

    Text {
      id: valueText
      Layout.column: field.stacked ? 0 : 1
      Layout.row: field.stacked ? 1 : 0
      Layout.fillWidth: true
      Layout.minimumWidth: 0
      Layout.preferredWidth: field.stacked ? field.width : field.minimumValueWidth
      text: field.value
      color: field.foreground
      opacity: 0.82
      font.family: field.fontFamily
      font.pixelSize: Style.font.caption
      textFormat: Text.PlainText
      wrapMode: field.multiline || field.stacked ? Text.WrapAnywhere : Text.NoWrap
      maximumLineCount: field.multiline ? 12 : field.stacked ? 3 : 1
      elide: field.multiline || field.stacked ? Text.ElideRight : Text.ElideMiddle
      Accessible.name: field.value
      Accessible.description: field.label
    }
  }
}
