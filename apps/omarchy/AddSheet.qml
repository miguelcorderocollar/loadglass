import QtQuick
import qs.Commons
import qs.Commons as Commons
import qs.Ui

// Install a skill or add an MCP server. The sheet only collects input and
// validates it; the action opens a terminal running
// `loadglass manage …`, which prints the exact command, asks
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

  function selectAll(on) {
    var next = {}
    for (var i = 0; i < sheet.targets.length; i++) next[sheet.targets[i]] = on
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

      // "Install for", then Select all · None as quiet links.
      Row {
        spacing: Style.space(10)
        Text {
          textFormat: Text.PlainText
          text: sheet.mode === "mcp" ? sheet.strings.t("detail.addTo") : sheet.strings.t("add.installFor")
          color: sheet.foreground
          opacity: 0.6
          font.family: sheet.fontFamily
          font.pixelSize: Style.font.caption
        }
        Repeater {
          model: sheet.targets.length > 1 ? [{ id: "all", label: sheet.strings.t("add.selectAll") },
            { id: "none", label: sheet.strings.t("add.selectNone") }] : []
          delegate: Text {
            required property var modelData
            textFormat: Text.PlainText
            text: modelData.label
            color: Commons.Color.accent
            font.family: sheet.fontFamily
            font.pixelSize: Style.font.caption
            font.underline: linkMouse.containsMouse
            MouseArea {
              id: linkMouse
              anchors.fill: parent
              hoverEnabled: true
              cursorShape: Qt.PointingHandCursor
              onClicked: sheet.selectAll(modelData.id === "all")
            }
            Accessible.role: Accessible.Button
            Accessible.name: modelData.label
          }
        }
      }

      Flow {
        width: parent.width
        spacing: Style.space(8)

        // The whole chip is the toggle. Selected: accent border, tinted
        // fill, a check in a circle. Space or a click toggles it.
        Repeater {
          model: sheet.targets
          delegate: Item {
            id: pick
            required property var modelData
            readonly property string clientId: String(modelData)
            readonly property bool selected: sheet.chosen[clientId] === true
            implicitWidth: pickRow.implicitWidth + Style.space(22)
            implicitHeight: Style.space(36)
            activeFocusOnTab: true

            Keys.onSpacePressed: sheet.toggle(pick.clientId)
            Keys.onEscapePressed: sheet.close()
            Keys.onReturnPressed: sheet.submit()
            Keys.onEnterPressed: sheet.submit()

            Rectangle {
              anchors.fill: parent
              radius: Style.cornerRadius
              color: pick.selected ? Qt.alpha(Commons.Color.accent, 0.12)
                : pickMouse.containsMouse ? Qt.alpha(sheet.foreground, 0.05) : "transparent"
              border.width: pick.activeFocus ? 2 : pick.selected ? 1.5 : 1
              border.color: pick.selected || pick.activeFocus ? Commons.Color.accent : Qt.alpha(sheet.foreground, 0.2)
              Behavior on color { ColorAnimation { duration: Style.duration(120); easing.type: Easing.OutCubic } }
            }

            Row {
              id: pickRow
              anchors.centerIn: parent
              spacing: Style.space(8)

              // 16px check circle: filled with ✓ when selected, empty when not.
              Rectangle {
                anchors.verticalCenter: parent.verticalCenter
                width: Style.space(16)
                height: width
                radius: width / 2
                color: pick.selected ? Commons.Color.accent : "transparent"
                border.width: pick.selected ? 0 : 1.5
                border.color: Qt.alpha(sheet.foreground, 0.4)
                Text {
                  anchors.centerIn: parent
                  visible: pick.selected
                  textFormat: Text.PlainText
                  text: "✓"
                  color: sheet.background
                  font.family: sheet.fontFamily
                  font.pixelSize: Style.font.caption
                  font.bold: true
                }
              }
              AgentIcon {
                anchors.verticalCenter: parent.verticalCenter
                clientId: pick.clientId
                iconForClient: sheet.iconForClient
                foreground: sheet.foreground
                fontFamily: sheet.fontFamily
                label: sheet.modelRoot.clientLabel(pick.clientId)
                markSize: Style.space(16)
                hitSize: Style.space(18)
              }
              Text {
                anchors.verticalCenter: parent.verticalCenter
                textFormat: Text.PlainText
                text: sheet.modelRoot.clientLabel(pick.clientId)
                color: sheet.foreground
                opacity: pick.selected ? 1 : 0.6
                font.family: sheet.fontFamily
                font.pixelSize: Style.font.caption
                font.bold: pick.selected
              }
            }

            MouseArea {
              id: pickMouse
              anchors.fill: parent
              hoverEnabled: true
              cursorShape: Qt.PointingHandCursor
              onClicked: { pick.forceActiveFocus(); sheet.toggle(pick.clientId) }
            }

            Accessible.role: Accessible.CheckBox
            Accessible.name: sheet.modelRoot.clientLabel(pick.clientId)
            Accessible.checkable: true
            Accessible.checked: pick.selected
            Accessible.onPressAction: sheet.toggle(pick.clientId)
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

        // Not "Add": quiet text buttons on the left.
        Row {
          spacing: Style.space(4)
          visible: sheet.mode === "skill"
          anchors.verticalCenter: parent.verticalCenter

          Button {
            text: sheet.strings.t("add.checkUpdates")
            foreground: sheet.foreground
            fontFamily: sheet.fontFamily
            fontSize: Style.font.caption
            tooltipText: "manage skills check: " + sheet.strings.t("add.checkUpdatesTooltip")
            onClicked: { sheet.modelRoot.checkSkillUpdates(); sheet.close() }
          }
          Button {
            text: sheet.strings.t("add.updateAll")
            foreground: sheet.foreground
            fontFamily: sheet.fontFamily
            fontSize: Style.font.caption
            tooltipText: "manage skills update --global: " + sheet.strings.t("add.updateAllTooltip")
            onClicked: { sheet.modelRoot.updateAllSkills(); sheet.close() }
          }
        }

        // The primary action, filled.
        Button {
          id: submitButton
          anchors.right: parent.right
          text: sheet.mode === "mcp" ? sheet.strings.t("add.submitMcp") : sheet.strings.t("add.submitSkill")
          bordered: true
          foreground: sheet.background
          accent: Commons.Color.accent
          background: Commons.Color.accent
          fontFamily: sheet.fontFamily
          fontSize: Style.font.bodySmall
          enabled: !sheet.modelRoot.manageRunning
          opacity: enabled ? 1 : 0.5
          tooltipText: sheet.strings.t("add.submitTooltip") + " (↵)"
          onClicked: sheet.submit()
        }
      }
    }
  }
}
