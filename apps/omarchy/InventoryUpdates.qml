import QtQuick
import qs.Commons
import qs.Commons as Commons
import qs.Ui

// One quiet line above the skills list: the running update check with its
// step, its error with the cause, or "↑ N updates · Update all · Checked
// N min ago". Collapses to nothing when there is nothing to say.
Item {
  id: bar

  required property var modelRoot
  required property color foreground
  required property string fontFamily

  readonly property var strings: bar.modelRoot.strings
  readonly property bool onSkills: bar.modelRoot.effectiveKindFilter === "skill"
  readonly property bool running: bar.modelRoot.skillUpdatesRunning
  readonly property string error: bar.modelRoot.skillUpdatesError
  readonly property int count: bar.modelRoot.skillUpdateCount
  readonly property string checked: bar.modelRoot.skillUpdatesChecked
  // "2 sources couldn't be checked" and "Last check failed", beside the result they qualify.
  readonly property string failed: bar.modelRoot.skillUpdatesFailedSources
  readonly property bool cancelled: bar.modelRoot.skillCheckCancelled
  readonly property string mode: !bar.onSkills ? ""
    : bar.running ? "running"
    : bar.error !== "" ? "error"
    : bar.count > 0 ? "updates"
    : bar.modelRoot.skillCheckDone || bar.failed !== "" ? "current"
    : ""
  function suffix(parts) {
    return parts.filter(function(part) { return part !== "" }).map(function(part) { return " · " + part }).join("")
  }
  readonly property color mutedColor: Qt.alpha(bar.foreground, 0.62)

  visible: bar.mode !== ""
  height: visible ? Math.max(line.implicitHeight, actions.implicitHeight) + Style.space(6) : 0

  Rectangle {
    anchors.fill: parent
    radius: Style.cornerRadius
    color: Qt.alpha(bar.mode === "error" ? Commons.Color.urgent : Commons.Color.accent, 0.08)
    border.width: 1
    border.color: Qt.alpha(bar.mode === "error" ? Commons.Color.urgent : Commons.Color.accent, 0.25)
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
    color: bar.mode === "error" ? Commons.Color.urgent : bar.mode === "updates" ? Commons.Color.accent : bar.mutedColor
    text: {
      switch (bar.mode) {
      case "running": return bar.modelRoot.skillUpdatesSpinner + " " + bar.modelRoot.skillUpdatesProgress
      case "error": return "! " + bar.error
      case "updates":
        return (bar.cancelled ? bar.strings.t("updates.cancelled") + " · " : "")
          + "↑ " + bar.strings.tn("updates.available", bar.count).arg(Commons.I18n.formatNumber(bar.count))
          + bar.suffix([bar.failed, bar.checked])
      case "current":
        // A stopped check is plain news, not an error.
        if (bar.cancelled) return "■ " + bar.strings.t("updates.cancelled") + bar.suffix([bar.failed])
        return "✓ " + bar.strings.t("updates.none") + bar.suffix([bar.failed, bar.checked])
      default: return ""
      }
    }
  }

  Row {
    id: actions
    anchors.right: parent.right
    anchors.rightMargin: Style.space(4)
    anchors.verticalCenter: parent.verticalCenter
    spacing: Style.space(2)

    Button {
      visible: bar.mode === "updates"
      text: bar.strings.t("updates.updateAll")
      enabled: !bar.modelRoot.manageRunning
      foreground: bar.foreground
      fontFamily: bar.fontFamily
      fontSize: Style.font.caption
      tooltipText: "manage skills update --global: " + bar.strings.t("add.updateAllTooltip")
      onClicked: bar.modelRoot.updateAllSkills()
    }
    Button {
      visible: bar.mode === "running"
      text: bar.strings.t("updates.cancel")
      foreground: bar.foreground
      fontFamily: bar.fontFamily
      fontSize: Style.font.caption
      onClicked: bar.modelRoot.cancelSkillCheck()
    }
    Button {
      visible: bar.mode === "error"
      text: bar.strings.t("updates.retry")
      foreground: bar.foreground
      fontFamily: bar.fontFamily
      fontSize: Style.font.caption
      tooltipText: "manage skills check: " + bar.strings.t("add.checkUpdatesTooltip")
      onClicked: bar.modelRoot.checkSkillUpdates()
    }
  }
}
