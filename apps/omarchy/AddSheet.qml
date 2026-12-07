import QtQuick
import qs.Commons
import qs.Commons as Commons
import qs.Ui

// Install a skill or add an MCP server. The sheet only collects input and
// validates it; the action opens a terminal running
// `skills-mcp-visualizer manage …`, which prints the exact command, asks
// before running it, and rescans afterwards.
Item {
  id: sheet

  required property var modelRoot
  required property color foreground
  required property color background
  required property string fontFamily
  property var iconForClient: function() { return "" }
  property Item keyCatcher: null

  readonly property var strings: modelRoot.strings
  readonly property bool open: modelRoot.addSheetOpen
  readonly property string mode: modelRoot.addSheetMode
  readonly property var targets: modelRoot.addTargets(mode)
  property var chosen: ({})
  property string error: ""

  visible: open || fade.running
  opacity: open ? 1 : 0
  Behavior on opacity { NumberAnimation { id: fade; duration: Style.duration(open ? 160 : 110); easing.type: Easing.OutCubic } }

  function reset() {
    var all = {}
    for (var i = 0; i < sheet.targets.length; i++) all[sheet.targets[i]] = true
    sheet.chosen = all
    sheet.error = ""
    sourceField.text = ""
    nameField.text = ""
  }

  function chosenList() {
    return sheet.targets.filter(function(client) { return sheet.chosen[client] === true })
  }

  function toggle(client) {
    var next = {}
    for (var key in sheet.chosen) next[key] = sheet.chosen[key]
    next[client] = !next[client]
    sheet.chosen = next
  }

  function close() {
    modelRoot.addSheetOpen = false
    if (sheet.keyCatcher) sheet.keyCatcher.forceActiveFocus()
  }

  function submit() {
    sheet.error = sheet.mode === "mcp"
      ? modelRoot.addMcpServer(sourceField.text, nameField.text, sheet.chosenList())
      : modelRoot.installSkill(sourceField.text, sheet.chosenList())
    if (sheet.error === "") sheet.close()
  }

  Component.onCompleted: if (open) reset()
  onOpenChanged: if (open) {
    reset()
    Qt.callLater(function() { sourceField.forceActiveFocus() })
  }
  onModeChanged: { reset(); if (open) sourceField.forceActiveFocus() }

  // Dim what is behind; a click outside the card closes it.
  Rectangle {
    anchors.fill: parent
    color: sheet.background
    opacity: 0.72
    MouseArea { anchors.fill: parent; onClicked: sheet.close() }
  }

  BorderSurface {
    id: card
    anchors.horizontalCenter: parent.horizontalCenter
    anchors.top: parent.top
    anchors.topMargin: Style.space(28)
    width: Math.min(parent.width - Style.space(32), Style.space(620))
    height: content.implicitHeight + Style.space(36)
    radius: Style.cornerRadius
    color: Qt.rgba(sheet.background.r, sheet.background.g, sheet.background.b, 1)
    borderSpec: Border.flat(Qt.rgba(sheet.foreground.r, sheet.foreground.g, sheet.foreground.b, 0.25), 1)
    scale: sheet.open ? 1 : 0.97
    Behavior on scale { NumberAnimation { duration: Style.duration(160); easing.type: Easing.Bezier; easing.bezierCurve: Style.easeOut } }

    MouseArea { anchors.fill: parent }  // Clicks inside never close the sheet.

    Column {
      id: content
      x: Style.space(18)
      y: Style.space(18)
      width: parent.width - Style.space(36)
      spacing: Style.space(12)

      Item {
        width: parent.width
        height: modeRow.implicitHeight

        Row {
          id: modeRow
          spacing: Style.space(6)

          Repeater {
            model: [{ id: "skill", label: sheet.strings.t("add.tabSkill") }, { id: "mcp", label: sheet.strings.t("add.tabMcp") }]
            // Tabs, styled like the kind tabs: text with an accent underline.
            delegate: Item {
              id: modeTab
              required property var modelData
              readonly property bool selected: sheet.mode === modelData.id
              implicitWidth: modeLabel.implicitWidth + Style.space(16)
              implicitHeight: modeLabel.implicitHeight + Style.space(12)

              Text {
                id: modeLabel
                anchors.centerIn: parent
                textFormat: Text.PlainText
                text: modeTab.modelData.label
                color: sheet.foreground
                opacity: modeTab.selected ? 1 : 0.6
                font.family: sheet.fontFamily
                font.pixelSize: Style.font.bodySmall
                font.bold: modeTab.selected
              }
              Rectangle {
                visible: modeTab.selected
                anchors.left: parent.left
                anchors.right: parent.right
                anchors.bottom: parent.bottom
                anchors.leftMargin: Style.space(6)
                anchors.rightMargin: Style.space(6)
                height: Math.max(2, Style.space(2))
                radius: height / 2
                color: Commons.Color.accent
              }
              MouseArea {
                anchors.fill: parent
                cursorShape: Qt.PointingHandCursor
                onClicked: sheet.modelRoot.addSheetMode = modeTab.modelData.id
              }
              Accessible.role: Accessible.PageTab
              Accessible.name: modeTab.modelData.label
              Accessible.selected: modeTab.selected
            }
          }
        }

        Button {
          anchors.right: parent.right
          anchors.verticalCenter: modeRow.verticalCenter
          text: "✕"
          foreground: sheet.foreground
          fontFamily: sheet.fontFamily
          fontSize: Style.font.caption
          tooltipText: sheet.strings.t("sheet.close") + " (Esc)"
          onClicked: sheet.close()
        }
      }

      Text {
        width: parent.width
        wrapMode: Text.WordWrap
        textFormat: Text.PlainText
        text: sheet.mode === "mcp" ? sheet.strings.t("add.mcpIntro") : sheet.strings.t("add.skillIntro")
        color: sheet.foreground
        opacity: 0.6
        font.family: sheet.fontFamily
        font.pixelSize: Style.font.caption
      }

      TextField {
        id: sourceField
        width: parent.width
        foreground: sheet.foreground
        font.family: sheet.fontFamily
        font.pixelSize: Style.font.bodySmall
        placeholderText: sheet.mode === "mcp"
          ? sheet.strings.t("add.mcpPlaceholder")
          : sheet.strings.t("add.skillPlaceholder")
        onTextChanged: sheet.error = ""
        onAccepted: sheet.submit()
        Keys.onEscapePressed: sheet.close()
      }

      TextField {
        id: nameField
        visible: sheet.mode === "mcp"
        width: parent.width
        foreground: sheet.foreground
        font.family: sheet.fontFamily
        font.pixelSize: Style.font.bodySmall
        placeholderText: sheet.strings.t("add.namePlaceholder")
        onTextChanged: sheet.error = ""
        onAccepted: sheet.submit()
        Keys.onEscapePressed: sheet.close()
      }

      Text {
        textFormat: Text.PlainText
        text: sheet.mode === "mcp" ? sheet.strings.t("detail.addTo") : sheet.strings.t("add.installFor")
        color: sheet.foreground
        opacity: 0.6
        font.family: sheet.fontFamily
        font.pixelSize: Style.font.caption
      }

      Flow {
        width: parent.width
        spacing: Style.space(6)

        Repeater {
          model: sheet.targets
          delegate: Item {
            id: pick
            required property var modelData
            readonly property string clientId: String(modelData)
            readonly property bool selected: sheet.chosen[clientId] === true
            implicitWidth: pickRow.implicitWidth + Style.space(14)
            implicitHeight: Style.space(28)

            Rectangle {
              anchors.fill: parent
              radius: Style.cornerRadius
              color: pick.selected ? Style.selectedFillFor(sheet.foreground, Commons.Color.accent, Commons.Color.urgent)
                : pickMouse.containsMouse ? Style.hoverFillFor(sheet.foreground, Commons.Color.accent, Commons.Color.urgent)
                : "transparent"
            }
            Rectangle {
              anchors.fill: parent
              radius: Style.cornerRadius
              color: "transparent"
              border.width: 1
              border.color: pick.selected ? Commons.Color.accent
                : Qt.rgba(sheet.foreground.r, sheet.foreground.g, sheet.foreground.b, 0.2)
            }

            Row {
              id: pickRow
              anchors.centerIn: parent
              spacing: Style.space(6)

              Text {
                anchors.verticalCenter: parent.verticalCenter
                textFormat: Text.PlainText
                text: pick.selected ? "✓" : " "
                color: Commons.Color.accent
                font.family: sheet.fontFamily
                font.pixelSize: Style.font.caption
                font.bold: true
              }
              ClientLogoStack {
                anchors.verticalCenter: parent.verticalCenter
                strings: sheet.strings
                identities: [pick.clientId]
                iconForClient: sheet.iconForClient
                foreground: sheet.foreground
                fontFamily: sheet.fontFamily
                markSize: Style.space(16)
                opacity: pick.selected ? 1 : 0.5
              }
              Text {
                anchors.verticalCenter: parent.verticalCenter
                textFormat: Text.PlainText
                text: sheet.modelRoot.clientLabel(pick.clientId)
                color: sheet.foreground
                opacity: pick.selected ? 1 : 0.6
                font.family: sheet.fontFamily
                font.pixelSize: Style.font.caption
              }
            }

            MouseArea {
              id: pickMouse
              anchors.fill: parent
              hoverEnabled: true
              cursorShape: Qt.PointingHandCursor
              onClicked: sheet.toggle(pick.clientId)
            }
          }
        }

        Text {
          visible: sheet.targets.length === 0
          textFormat: Text.PlainText
          text: sheet.strings.t("add.noTargets")
          color: Commons.Color.urgent
          font.family: sheet.fontFamily
          font.pixelSize: Style.font.caption
        }
      }

      Text {
        visible: sheet.error !== ""
        width: parent.width
        wrapMode: Text.WordWrap
        textFormat: Text.PlainText
        text: "! " + sheet.error
        color: Commons.Color.urgent
        font.family: sheet.fontFamily
        font.pixelSize: Style.font.caption
      }

      Item {
        width: parent.width
        height: submitButton.implicitHeight

        Row {
          spacing: Style.space(8)
          visible: sheet.mode === "skill"
          anchors.verticalCenter: parent.verticalCenter

          Button {
            text: sheet.strings.t("add.checkUpdates")
            bordered: true
            foreground: sheet.foreground
            fontFamily: sheet.fontFamily
            fontSize: Style.font.caption
            tooltipText: "manage skills check: " + sheet.strings.t("add.checkUpdatesTooltip")
            onClicked: { sheet.modelRoot.checkSkillUpdates(); sheet.close() }
          }
          Button {
            text: sheet.strings.t("add.updateAll")
            bordered: true
            foreground: sheet.foreground
            fontFamily: sheet.fontFamily
            fontSize: Style.font.caption
            tooltipText: "manage skills update --global: " + sheet.strings.t("add.updateAllTooltip")
            onClicked: { sheet.modelRoot.updateAllSkills(); sheet.close() }
          }
        }

        Button {
          id: submitButton
          anchors.right: parent.right
          text: (sheet.mode === "mcp" ? sheet.strings.t("add.submitMcp") : sheet.strings.t("add.submitSkill")) + "  ↵"
          bordered: true
          foreground: Commons.Color.accent
          fontFamily: sheet.fontFamily
          fontSize: Style.font.bodySmall
          enabled: !sheet.modelRoot.manageRunning
          tooltipText: sheet.strings.t("add.submitTooltip")
          onClicked: sheet.submit()
        }
      }
    }
  }
}
