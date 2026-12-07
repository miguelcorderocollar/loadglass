import QtQuick
import qs.Commons

// A keyboard key drawn as a small pill (a keycap legend), with an optional
// label after it: [↵] open. Keys are never translated; labels are.
Row {
  id: cap

  required property string keys
  property string label: ""
  required property color foreground
  required property string fontFamily

  spacing: Style.space(5)

  Rectangle {
    anchors.verticalCenter: parent.verticalCenter
    width: Math.max(height, keyText.implicitWidth + Style.space(10))
    height: keyText.implicitHeight + Style.space(3)
    radius: Style.space(4)
    color: Qt.rgba(cap.foreground.r, cap.foreground.g, cap.foreground.b, 0.10)
    border.width: 1
    border.color: Qt.rgba(cap.foreground.r, cap.foreground.g, cap.foreground.b, 0.16)

    Text {
      id: keyText
      anchors.centerIn: parent
      textFormat: Text.PlainText
      text: cap.keys
      color: cap.foreground
      opacity: 0.85
      font.family: cap.fontFamily
      font.pixelSize: Style.font.caption
      font.bold: true
    }
  }

  Text {
    visible: cap.label !== ""
    anchors.verticalCenter: parent.verticalCenter
    textFormat: Text.PlainText
    text: cap.label
    color: cap.foreground
    opacity: 0.55
    font.family: cap.fontFamily
    font.pixelSize: Style.font.caption
  }

  Accessible.role: Accessible.StaticText
  Accessible.name: cap.label !== "" ? cap.keys + " " + cap.label : cap.keys
}
