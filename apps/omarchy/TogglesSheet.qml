import QtQuick
import qs.Commons
import qs.Commons as Commons
import qs.Ui

// One row per agent (or copy) for the selected record. "link": agents that
// do not read the skill yet, each with Add (manage link). "toggle": agents
// with a documented per-item switch, each with On/Off (manage …
// enable|disable --client). "keep": separate copies of a skill, each with
// Keep this one (manage dedupe --keep). Every action opens the manage
// terminal, which shows the plan and asks first.
SheetCard {
  id: sheet

  required property var modelRoot
  property var iconForClient: function() { return "" }

  readonly property var strings: modelRoot.strings
  readonly property var record: modelRoot.selectedRecord
  readonly property string mode: modelRoot.agentSheetMode
  readonly property var rows: {
    sheet.modelRoot.recordsRevision
    if (!sheet.open || !sheet.record) return []
    if (sheet.mode === "link") return sheet.modelRoot.linkTargets(sheet.record)
    if (sheet.mode === "keep") return sheet.modelRoot.keepableCopies(sheet.record)
    return sheet.modelRoot.switchClients(sheet.record)
  }

  open: modelRoot.agentSheetMode !== ""
  title: !record ? "" : mode === "link" ? strings.t("agents.linkTitle").arg(record.name)
    : mode === "keep" ? strings.t("agents.keepTitle").arg(record.name)
    : strings.t("agents.toggleTitle").arg(record.name)
  closeLabel: strings.t("sheet.close")
  cardWidth: Style.space(480)
  onCloseRequested: modelRoot.agentSheetMode = ""

  function act(row) {
    if (sheet.modelRoot.manageRunning || !sheet.record) return
    var record = sheet.record
    var mode = sheet.mode
    // Closing empties the rows, so act through locals afterwards.
    var model = sheet.modelRoot
    model.agentSheetMode = ""
    if (mode === "link") model.linkSkill(record, String(row))
    else if (mode === "keep") model.dedupeKeep(record, row)
    else model.toggleReader(record, String(row))
  }

  Column {
    width: parent.width
    spacing: Style.space(6)

    Text {
      width: parent.width
      textFormat: Text.PlainText
      text: sheet.mode === "link" ? sheet.strings.t("agents.linkIntro")
        : sheet.mode === "keep" ? sheet.strings.t("agents.keepIntro") : sheet.strings.t("agents.toggleIntro")
      color: sheet.foreground
      opacity: 0.6
      font.family: sheet.fontFamily
      font.pixelSize: Style.font.caption
      wrapMode: Text.WordWrap
    }

    Repeater {
      model: sheet.rows
      delegate: Item {
        id: agentRow
        required property var modelData
        readonly property bool isCopy: sheet.mode === "keep"
        readonly property string clientId: isCopy ? String(modelData.client || "") : String(modelData)
        readonly property bool isOff: sheet.mode === "toggle" && sheet.modelRoot.offFor(sheet.record, clientId)
        width: parent.width
        height: Style.space(40)
        activeFocusOnTab: true

        Keys.onReturnPressed: sheet.act(agentRow.modelData)
        Keys.onEnterPressed: sheet.act(agentRow.modelData)
        Keys.onSpacePressed: sheet.act(agentRow.modelData)

        Rectangle {
          anchors.fill: parent
          radius: Style.cornerRadius
          color: rowMouse.containsMouse ? Qt.alpha(sheet.foreground, 0.05) : "transparent"
          border.width: agentRow.activeFocus ? 2 : 1
          border.color: agentRow.activeFocus ? Commons.Color.accent : Qt.alpha(sheet.foreground, 0.12)
        }

        AgentIcon {
          id: icon
          x: Style.space(4)
          anchors.verticalCenter: parent.verticalCenter
          clientId: agentRow.clientId
          iconForClient: sheet.iconForClient
          foreground: sheet.foreground
          fontFamily: sheet.fontFamily
          label: sheet.modelRoot.clientLabel(agentRow.clientId)
          off: agentRow.isOff
          offWord: sheet.strings.t("detail.offWord")
          markSize: Style.space(18)
        }

        Column {
          anchors.left: icon.right
          anchors.leftMargin: Style.space(4)
          anchors.right: actionText.left
          anchors.rightMargin: Style.space(8)
          anchors.verticalCenter: parent.verticalCenter
          Text {
            width: parent.width
            textFormat: Text.PlainText
            text: agentRow.isCopy ? sheet.modelRoot.shortPath(agentRow.modelData.path)
              : sheet.modelRoot.clientLabel(agentRow.clientId)
            color: sheet.foreground
            font.family: sheet.fontFamily
            font.pixelSize: Style.font.bodySmall
            elide: Text.ElideRight
          }
          Text {
            width: parent.width
            visible: text !== ""
            textFormat: Text.PlainText
            text: sheet.mode === "link" ? sheet.modelRoot.skillDirOf(agentRow.clientId)
              : agentRow.isCopy ? sheet.modelRoot.clientLabel(agentRow.clientId)
              : agentRow.isOff ? sheet.strings.t("settings.off") : sheet.strings.t("settings.on")
            color: sheet.foreground
            opacity: 0.55
            font.family: sheet.fontFamily
            font.pixelSize: Style.font.caption
            elide: Text.ElideMiddle
          }
        }

        Text {
          id: actionText
          anchors.right: parent.right
          anchors.rightMargin: Style.space(12)
          anchors.verticalCenter: parent.verticalCenter
          textFormat: Text.PlainText
          text: sheet.mode === "link" ? sheet.strings.t("agents.add")
            : agentRow.isCopy ? sheet.strings.t("detail.keepThisCopy")
            : agentRow.isOff ? sheet.strings.t("agents.turnOn") : sheet.strings.t("agents.turnOff")
          color: Commons.Color.accent
          font.family: sheet.fontFamily
          font.pixelSize: Style.font.caption
          font.bold: true
        }

        MouseArea {
          id: rowMouse
          anchors.fill: parent
          hoverEnabled: true
          cursorShape: Qt.PointingHandCursor
          onClicked: sheet.act(agentRow.modelData)
        }

        PanelToolTip {
          visible: rowMouse.containsMouse
          text: sheet.mode === "link"
            ? sheet.strings.t("manage.linkTooltip").arg(sheet.modelRoot.skillDirOf(agentRow.clientId))
            : agentRow.isCopy ? sheet.strings.t("detail.keepThisCopyTooltip").arg(sheet.modelRoot.manageName(sheet.record))
            : sheet.strings.t("manage.asksFirst").arg(actionText.text)
        }

        Accessible.role: Accessible.Button
        Accessible.name: actionText.text + " " + (agentRow.isCopy ? agentRow.modelData.path
          : sheet.modelRoot.clientLabel(agentRow.clientId))
        Accessible.onPressAction: sheet.act(agentRow.modelData)
      }
    }

    Text {
      visible: sheet.rows.length === 0
      textFormat: Text.PlainText
      text: sheet.strings.t("agents.none")
      color: sheet.foreground
      opacity: 0.55
      font.family: sheet.fontFamily
      font.pixelSize: Style.font.caption
    }
  }
}
