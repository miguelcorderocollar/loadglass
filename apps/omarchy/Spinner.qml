import QtQuick
import qs.Commons
import qs.Commons as Commons

// A turning arc: the motion every loading and scanning state shows beside
// its text. Stepped by a timer, so it keeps moving with reduced motion on.
Item {
  id: spinner

  property color color: Commons.Color.accent
  property int size: Style.space(14)
  property bool running: visible

  implicitWidth: size
  implicitHeight: size

  Canvas {
    id: arc
    anchors.fill: parent
    antialiasing: true
    onPaint: {
      var ctx = getContext("2d")
      ctx.reset()
      var line = Math.max(1.5, spinner.size / 7)
      var radius = (Math.min(width, height) - line) / 2
      ctx.lineWidth = line
      ctx.lineCap = "round"
      ctx.strokeStyle = Qt.rgba(spinner.color.r, spinner.color.g, spinner.color.b, 0.22)
      ctx.beginPath()
      ctx.arc(width / 2, height / 2, radius, 0, Math.PI * 2)
      ctx.stroke()
      ctx.strokeStyle = spinner.color
      ctx.beginPath()
      ctx.arc(width / 2, height / 2, radius, -Math.PI / 2, Math.PI / 3)
      ctx.stroke()
    }
    Connections {
      target: spinner
      function onColorChanged() { arc.requestPaint() }
      function onSizeChanged() { arc.requestPaint() }
    }
  }

  Timer {
    interval: 50
    repeat: true
    running: spinner.running && spinner.visible
    onTriggered: arc.rotation = (arc.rotation + 24) % 360
  }

  Accessible.role: Accessible.Animation
}
