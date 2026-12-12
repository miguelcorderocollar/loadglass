import QtQuick
import Quickshell
import qs.Commons
import qs.Commons as Commons
import qs.Ui

// One quiet line when a new Loadglass is out: "Loadglass 0.3.0 is
// available · What's new · Copy command · Skip this version". Only when
// the user turned checks on (Settings › Updates); collapses to nothing
// otherwise. No notification, no badge, no download.
Item {
  id: bar

  required property var modelRoot
  required property color foreground
  required property string fontFamily

  readonly property var strings: bar.modelRoot.strings
  readonly property var check: bar.modelRoot.versionCheck

  visible: !!bar.check && bar.check.available
  height: visible ? Math.max(line.implicitHeight, actions.implicitHeight) + Style.space(6) : 0

  Rectangle {
    anchors.fill: parent
    radius: Style.cornerRadius
    color: Qt.alpha(Commons.Color.accent, 0.06)
    border.width: 1
    border.color: Qt.alpha(Commons.Color.accent, 0.2)
  }

  Text {
    id: line
    anchors.left: parent.left
    anchors.leftMargin: Style.space(10)
    anchors.right: actions.left
    anchors.rightMargin: Style.space(8)
    anchors.verticalCenter: parent.verticalCenter
    textFormat: Text.PlainText
    elide: Text.ElideRight
    font.family: bar.fontFamily
    font.pixelSize: Style.font.caption
    color: Qt.alpha(bar.foreground, 0.8)
    text: bar.check ? "◒ " + bar.strings.t("version.available").arg(bar.check.latestVersion) : ""
  }

  Row {
    id: actions
    anchors.right: parent.right
    anchors.rightMargin: Style.space(4)
    anchors.verticalCenter: parent.verticalCenter
    spacing: Style.space(2)

    Button {
      visible: !!bar.check && bar.check.notesUrl !== ""
      text: bar.strings.t("version.whatsNew")
      foreground: bar.foreground
      fontFamily: bar.fontFamily
      fontSize: Style.font.caption
      onClicked: Quickshell.execDetached(["uwsm-app", "--", "xdg-open", bar.check.notesUrl])
    }
    Button {
      visible: !!bar.check && bar.check.commandText !== ""
      text: bar.strings.t("version.copyCommand")
      foreground: bar.foreground
      fontFamily: bar.fontFamily
      fontSize: Style.font.caption
      tooltipText: bar.check ? bar.check.commandText : ""
      onClicked: bar.modelRoot.copyText(bar.check.commandText, bar.strings.t("version.copied"))
    }
    Button {
      visible: !!bar.check && bar.check.commandText === "" && bar.check.downloadUrl !== ""
      text: bar.strings.t("version.download")
      foreground: bar.foreground
      fontFamily: bar.fontFamily
      fontSize: Style.font.caption
      onClicked: Quickshell.execDetached(["uwsm-app", "--", "xdg-open", bar.check.downloadUrl])
    }
    Button {
      text: bar.strings.t("version.skip")
      enabled: !!bar.check && !bar.check.running
      foreground: bar.foreground
      fontFamily: bar.fontFamily
      fontSize: Style.font.caption
      onClicked: bar.check.skip()
    }
  }
}
