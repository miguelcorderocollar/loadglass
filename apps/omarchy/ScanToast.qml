import QtQuick
import qs.Commons
import qs.Commons as Commons
import qs.Ui

// Scan status in the bottom-right corner. While a scan runs: a turning
// spinner, "Scanning…", the current step, a progress bar (indeterminate
// until the CLI says how many sources there are) and Cancel. After a failed
// rescan: the error, Rescan and ✕. A failed first scan keeps its error in
// the list instead, so this stays quiet then.
BorderSurface {
  id: toast

  required property var modelRoot
  property color foreground: Commons.Color.foreground
  property color background: Commons.Color.background
  property string fontFamily: Style.font.family
  property real maxWidth: 420

  readonly property bool scanning: modelRoot.scanning
  readonly property bool failed: !scanning && modelRoot.scanFailed && modelRoot.records.length > 0
    && modelRoot.lastError !== modelRoot.dismissedScanError
  // "12/40" from the CLI's progress: done and total.
  readonly property var counts: {
    var match = /^(\d+)\s*\/\s*(\d+)$/.exec(String(modelRoot.progressCount || "").trim())
    return match && Number(match[2]) > 0 ? { done: Number(match[1]), total: Number(match[2]) } : null
  }

  visible: scanning || failed
  width: toast.maxWidth
  height: content.implicitHeight + Style.space(20)
  radius: Style.cornerRadius
  color: Qt.rgba(toast.background.r, toast.background.g, toast.background.b, 0.97)
  borderSpec: Border.flat(toast.failed ? Commons.Color.urgent : Qt.alpha(toast.foreground, 0.22), Math.max(1, Style.space(1)))

  Column {
    id: content
    x: Style.space(12)
    y: Style.space(10)
    width: toast.width - Style.space(24)
    spacing: Style.space(8)

    Item {
      width: parent.width
      height: Math.max(titleRow.implicitHeight, actions.height)

      Row {
        id: titleRow
        anchors.left: parent.left
        anchors.right: actions.left
        anchors.rightMargin: Style.space(8)
        anchors.verticalCenter: parent.verticalCenter
        spacing: Style.space(8)

        Spinner {
          visible: toast.scanning
          anchors.verticalCenter: parent.verticalCenter
          color: Commons.Color.accent
        }
        GlyphIcon {
          visible: toast.failed
          anchors.verticalCenter: parent.verticalCenter
          glyph: "\u{F0028}" // md-alert-circle
          size: Style.space(14)
          color: Commons.Color.urgent
          fontFamily: toast.fontFamily
        }
        Text {
          anchors.verticalCenter: parent.verticalCenter
          width: titleRow.width - Style.space(22)
          textFormat: Text.PlainText
          text: toast.scanning ? toast.modelRoot.strings.t("footer.scanning") : toast.modelRoot.strings.t("scan.failedToast")
          color: toast.foreground
          font.family: toast.fontFamily
          font.pixelSize: Style.font.bodySmall
          font.bold: true
          elide: Text.ElideRight
        }
      }

      Row {
        id: actions
        anchors.right: parent.right
        anchors.verticalCenter: parent.verticalCenter
        spacing: Style.space(6)

        Button {
          visible: toast.scanning
          anchors.verticalCenter: parent.verticalCenter
          text: toast.modelRoot.strings.t("header.cancel")
          bordered: true
          foreground: toast.foreground
          fontFamily: toast.fontFamily
          fontSize: Style.font.caption
          tooltipText: toast.modelRoot.strings.t("header.cancelTooltip") + " (Esc)"
          onClicked: toast.modelRoot.cancelScan()
        }
        Button {
          visible: toast.failed
          anchors.verticalCenter: parent.verticalCenter
          text: toast.modelRoot.strings.t("header.rescan")
          bordered: true
          foreground: toast.foreground
          fontFamily: toast.fontFamily
          fontSize: Style.font.caption
          tooltipText: toast.modelRoot.strings.t("header.rescanTooltip") + " (r)"
          onClicked: toast.modelRoot.refresh()
        }
        Rectangle {
          visible: toast.failed
          anchors.verticalCenter: parent.verticalCenter
          width: Style.space(26)
          height: width
          radius: Style.cornerRadius
          color: dismissMouse.containsMouse ? Qt.alpha(toast.foreground, 0.08) : "transparent"
          GlyphIcon {
            anchors.centerIn: parent
            glyph: "\u{F0156}" // md-close
            size: Style.space(12)
            color: toast.foreground
            opacity: dismissMouse.containsMouse ? 1 : 0.6
            fontFamily: toast.fontFamily
          }
          MouseArea {
            id: dismissMouse
            anchors.fill: parent
            hoverEnabled: true
            cursorShape: Qt.PointingHandCursor
            onClicked: toast.modelRoot.dismissedScanError = toast.modelRoot.lastError
          }
          PanelToolTip { visible: dismissMouse.containsMouse; text: toast.modelRoot.strings.t("toast.dismiss") }
          Accessible.role: Accessible.Button
          Accessible.name: toast.modelRoot.strings.t("toast.dismiss")
        }
      }
    }

    // The current step, or the error in the CLI's words.
    Text {
      width: parent.width
      visible: text !== ""
      textFormat: Text.PlainText
      text: toast.scanning ? String(toast.modelRoot.progressMessage || "") : toast.modelRoot.lastError
      color: toast.foreground
      opacity: 0.7
      font.family: toast.fontFamily
      font.pixelSize: Style.font.caption
      elide: toast.scanning ? Text.ElideMiddle : Text.ElideRight
      wrapMode: toast.scanning ? Text.NoWrap : Text.WordWrap
      maximumLineCount: toast.scanning ? 1 : 3
    }

    // Progress: the share of sources read, or a sweeping bar until the
    // total is known.
    Item {
      id: track
      visible: toast.scanning
      width: parent.width
      height: Math.max(3, Style.space(3))
      clip: true

      Rectangle {
        anchors.fill: parent
        radius: height / 2
        color: Qt.alpha(toast.foreground, 0.1)
      }
      Rectangle {
        visible: !!toast.counts
        width: toast.counts ? track.width * Math.min(1, toast.counts.done / toast.counts.total) : 0
        height: parent.height
        radius: height / 2
        color: Commons.Color.accent
        Behavior on width { NumberAnimation { duration: Style.duration(160); easing.type: Easing.OutCubic } }
      }
      Rectangle {
        id: sweep
        visible: !toast.counts
        width: track.width * 0.3
        height: parent.height
        radius: height / 2
        color: Commons.Color.accent
      }
      // Timer-stepped, so it moves with reduced motion on too.
      Timer {
        interval: 30
        repeat: true
        running: toast.scanning && !toast.counts
        onTriggered: sweep.x = sweep.x > track.width ? -sweep.width : sweep.x + Math.max(2, track.width / 80)
      }
    }
  }
}
