import QtQuick
import qs.Commons
import qs.Commons as Commons
import qs.Ui

// The status of the last action (copy, open, manage): green with a check
// when it worked, red with "!" when it did not, and an animated spinner in
// the accent color while a terminal or process is still running.
BorderSurface {
  id: toast

  property string status: ""
  property bool error: false
  property bool running: false
  property string spinner: ""
  property color foreground: Commons.Color.foreground
  property color background: Commons.Color.background
  property string fontFamily: Style.font.family
  property real maxWidth: 400
  property real maxTextWidth: 400

  visible: toast.status !== ""
  width: Math.min(toast.maxWidth, toastRow.implicitWidth + Style.space(24))
  height: toastRow.implicitHeight + Style.space(12)
  radius: Style.cornerRadius
  property color toneColor: toast.running ? Commons.Color.accent
    : toast.error ? Commons.Color.urgent
    : Commons.Color.flatColor("green", "#6fba7a")
  color: Qt.rgba(toast.background.r, toast.background.g, toast.background.b, 0.96)
  borderSpec: Border.flat(toneColor, Math.max(1, Style.space(1)))

  Row {
    id: toastRow
    anchors.centerIn: parent
    spacing: Style.space(8)

    Text {
      textFormat: Text.PlainText
      text: toast.running && toast.spinner !== "" ? toast.spinner : toast.error ? "!" : "✓"
      color: toast.toneColor
      font.family: toast.fontFamily
      font.pixelSize: Style.font.caption
      font.bold: true
    }

    Text {
      textFormat: Text.PlainText
      text: toast.status
      color: toast.foreground
      font.family: toast.fontFamily
      font.pixelSize: Style.font.caption
      elide: Text.ElideRight
      maximumLineCount: 1
      width: Math.min(implicitWidth, toast.maxTextWidth)
    }
  }
}
